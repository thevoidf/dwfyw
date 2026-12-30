// The sea: waves that roll in, clear in the shallows, with foam on the beach.

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{globals, view},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var depths: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var smoothly: sampler;

const MAP: vec2<f32> = vec2<f32>(896.0, 768.0);
const CORNER: vec2<f32> = vec2<f32>(-512.0, -384.0);

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.547);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x),
               mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

// Slope of a few crossing waves.
fn swell(p: vec2<f32>, t: f32, fine: f32) -> vec2<f32> {
    var slope = vec2(0.0);
    let bend = (noise(p * 0.09 + t * 0.03) - 0.5) * 5.0;
    slope += vec2(1.0, 0.18) * cos(p.x * 0.42 + p.y * 0.08 - t * 0.9 + bend) * 0.050;
    slope += vec2(0.8, -0.5) * cos(p.x * 0.95 - p.y * 0.6 - t * 1.4 + bend * 1.7) * 0.040;
    slope += vec2(0.5, 0.9) * cos(p.x * 1.7 + p.y * 2.6 - t * 2.1 + bend * 2.3) * 0.030 * fine;
    let e = 0.12;
    let q = p * 2.4 + vec2(-t * 0.7, t * 0.35);
    let n = noise(q);
    slope += (vec2(noise(q + vec2(e, 0.0)), noise(q + vec2(0.0, e))) - n) / e * 0.055 * fine;
    return slope;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    let p = in.world_position.xz;
    let t = globals.time;
    let at = ((p - CORNER) * 2.0 + 0.5) / (MAP * 2.0 + 1.0);
    // It is deep everywhere off the map, also below the hills at its edge.
    let off = max(CORNER - p, p - CORNER - MAP);
    let beyond = smoothstep(0.0, 6.0, max(off.x, off.y));
    let depth = mix(textureSampleLevel(depths, smoothly, at, 0.0).r * 8.0, 8.0, beyond);
    let far = distance(view.world_position.xyz, in.world_position.xyz);
    let slope = swell(p, t, 1.0 - smoothstep(20.0, 120.0, far));
    pbr.N = normalize(vec3(-slope.x, 1.0, -slope.y));

    let shallow = vec3(0.045, 0.120, 0.105);
    let deep = vec3(0.008, 0.030, 0.042);
    var color = mix(shallow, deep, smoothstep(0.2, 4.0, depth));
    // Lines of foam that run up the beach and break up as they go.
    let ragged = noise(p * 1.6 + vec2(t * 0.25, 0.0)) * 0.6 + noise(p * 5.0) * 0.4;
    let run = fract(depth * 0.75 + t * 0.11 + noise(p * 0.12) * 0.8);
    let line = smoothstep(0.80, 0.97, run) * (1.0 - smoothstep(0.97, 1.0, run));
    let close = 1.0 - smoothstep(0.25, 1.7, depth);
    var foam = line * close * smoothstep(0.35, 0.6, ragged);
    foam = max(foam, (1.0 - smoothstep(0.02, 0.14 + 0.10 * sin(t * 0.7 + p.y * 0.2), depth)) * smoothstep(0.3, 0.55, ragged));
    color = mix(color, vec3(0.72, 0.74, 0.72), foam);
    pbr.material.perceptual_roughness = mix(0.2, 0.8, foam);
    let alpha = max(smoothstep(-0.05, 1.5, depth) * 0.95, foam * 0.85);
    pbr.material.base_color = vec4(color, alpha);

    var out: FragmentOutput;
    // The sun's glint is brighter than a frame can hold, which would spoil all of it.
    out.color = clamp(apply_pbr_lighting(pbr), vec4(0.0), vec4(6.0, 6.0, 6.0, 1.0));
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
