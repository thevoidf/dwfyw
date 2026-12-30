// The ground: turf, with leaves, road, rock and sand laid over it. Where two
// meet, whatever stands higher shows, so that leaves lie between the blades
// and pebbles poke out of the grass.

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::view,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var colors: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var tiled: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var normals: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var cover: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var smoothly: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var mood: texture_2d<f32>;
// How much it is spring, summer, fall and winter, every four metres.
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var year: texture_2d<f32>;

const MAP: vec2<f32> = vec2<f32>(896.0, 768.0);
const CORNER: vec2<f32> = vec2<f32>(-512.0, -384.0);

struct Layer {
    color: vec3<f32>,
    height: f32,
    // Tilt towards +X and +Z.
    tilt: vec2<f32>,
};

fn look_up(layer: i32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> Layer {
    let c = textureSampleGrad(colors, tiled, uv, layer, dx, dy);
    let n = textureSampleGrad(normals, tiled, uv, layer, dx, dy).xy * 2.0 - 1.0;
    return Layer(c.rgb, c.a, vec2(n.x, -n.y));
}

fn lay(under: Layer, over: Layer, amount: f32) -> Layer {
    let edge = 4.0 * amount * (1.0 - amount);
    let t = smoothstep(0.32, 0.68, amount + (over.height - under.height) * 0.55 * edge);
    return Layer(mix(under.color, over.color, t), mix(under.height, over.height, t), mix(under.tilt, over.tilt, t));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    let p = in.world_position.xz;
    let dx = dpdx(p);
    let dy = dpdy(p);
    // Half a texel in, since the grid's points are the middles of texels.
    let at = ((p - CORNER) * 2.0 + 0.5) / (MAP * 2.0 + 1.0);
    let what = textureSampleLevel(cover, smoothly, at, 0.0);
    let how = textureSampleLevel(mood, smoothly, at, 0.0);
    let season = textureSampleLevel(year, smoothly, ((p - CORNER) / 4.0 + 0.5) / (MAP / 4.0 + 1.0), 0.0);
    let steep = 1.0 - smoothstep(0.72, 0.86, pbr.world_normal.y);

    // Turf, with a larger copy turned askew mixed in to hide the repeats.
    let skew = mat2x2<f32>(0.79, 0.61, -0.61, 0.79) * 0.31;
    var ground = look_up(0, p / 2.0, dx / 2.0, dy / 2.0);
    let wide = textureSampleGrad(colors, tiled, skew * p / 2.0, 0, skew * dx / 2.0, skew * dy / 2.0);
    ground.color = ground.color * (0.45 + 7.0 * wide.g);
    // Dry grass keeps its light and shade, but not its green.
    let light = dot(ground.color, vec3(0.30, 0.59, 0.11));
    var turf = mix(ground.color, light * vec3(0.95, 1.12, 0.36), 0.35);
    turf = mix(turf, light * vec3(0.80, 1.38, 0.30), season.r * 0.55);
    turf = mix(turf, light * vec3(1.62, 1.28, 0.46), season.g * 0.60);
    turf = mix(turf, light * vec3(1.75, 1.25, 0.50), how.r * 0.75);
    turf = mix(turf, light * vec3(1.45, 1.22, 0.82), how.g * 0.85);
    ground.color = turf * (0.85 + 0.5 * how.a) * 1.35;

    if what.r > 0.01 {
        var leaves = look_up(1, p / 2.0, dx / 2.0, dy / 2.0);
        leaves.color *= mix(vec3(0.62, 0.66, 0.62), vec3(1.0), how.r) * (0.75 + 0.5 * how.a);
        ground = lay(ground, leaves, what.r);
    }
    if what.g > 0.01 {
        var road = look_up(2, p / 2.0, dx / 2.0, dy / 2.0);
        let wear = textureSampleGrad(colors, tiled, skew * p / 2.6, 2, skew * dx / 2.6, skew * dy / 2.6);
        road.color *= 0.55 + 5.0 * wear.g;
        ground = lay(ground, road, what.g);
    }
    if what.a > 0.01 {
        var sand = look_up(4, p / 2.0, dx / 2.0, dy / 2.0);
        // Dark and wet where the waves reach.
        let wet = 1.0 - smoothstep(0.15, 0.55, in.world_position.y);
        sand.color *= mix(1.0, 0.48, wet);
        pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 0.35, wet * what.a);
        ground = lay(ground, sand, what.a);
    }
    let stony = max(what.b, steep);
    if stony > 0.01 {
        // Cliffs are painted from the side they face.
        let face = pow(abs(pbr.world_normal), vec3(5.0));
        let share = face / (face.x + face.y + face.z);
        let q = in.world_position.xyz / 3.6;
        let qx = dpdx(q);
        let qy = dpdy(q);
        var rock = look_up(3, q.xz, qx.xz, qy.xz);
        if share.y < 0.95 {
            let a = look_up(3, vec2(q.z, -q.y), vec2(qx.z, -qx.y), vec2(qy.z, -qy.y));
            let b = look_up(3, vec2(q.x, -q.y), vec2(qx.x, -qx.y), vec2(qy.x, -qy.y));
            rock.color = rock.color * share.y + a.color * share.x + b.color * share.z;
            rock.height = rock.height * share.y + a.height * share.x + b.height * share.z;
            rock.tilt = rock.tilt * share.y + vec2(0.0, a.tilt.x) * share.x + vec2(b.tilt.x, 0.0) * share.z;
        }
        let vast = textureSampleGrad(colors, tiled, q.xz * 0.13, 3, qx.xz * 0.13, qy.xz * 0.13);
        rock.color *= 0.55 + 2.0 * vast.g;
        // Moss where it is not too steep.
        let moss = smoothstep(0.55, 0.8, pbr.world_normal.y) * smoothstep(0.25, 0.6, how.a);
        rock.color = mix(rock.color, rock.color * vec3(0.55, 0.75, 0.30), moss * 0.7);
        ground = lay(ground, rock, stony);
    }

    // Snow lies wherever it can hold on, thinner where people walk.
    let snow = smoothstep(0.25, 0.6, season.a + (how.a - 0.5) * 0.35)
        * (1.0 - 0.72 * what.g) * smoothstep(0.60, 0.80, pbr.world_normal.y + (how.a - 0.5) * 0.12);
    if snow > 0.01 {
        let drift = textureSampleGrad(colors, tiled, skew * p / 3.1, 4, skew * dx / 3.1, skew * dy / 3.1);
        let grain = textureSampleGrad(normals, tiled, p / 2.6, 4, dx / 2.6, dy / 2.6).xy * 2.0 - 1.0;
        let white = vec3(0.60, 0.66, 0.76) * (0.88 + 0.22 * drift.a);
        ground = lay(ground, Layer(white, 0.62, vec2(grain.x, -grain.y) * 0.45), snow);
        pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 0.72, snow);
    }

    let far = distance(view.world_position.xyz, in.world_position.xyz);
    let bump = mix(1.0, 0.45, smoothstep(8.0, 60.0, far));
    pbr.N = normalize(pbr.world_normal + vec3(ground.tilt.x, 0.0, ground.tilt.y) * bump);
    pbr.material.base_color = vec4(ground.color, 1.0);
    // Dips and hollows get less light from the sky.
    pbr.diffuse_occlusion *= 0.55 + 0.45 * smoothstep(0.1, 0.6, ground.height);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
