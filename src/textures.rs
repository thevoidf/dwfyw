//! Surface textures, computed at startup. Colour textures are mostly grey and
//! get multiplied by the vertex colour, so one texture serves many colours.

use crate::terrain::{Rng, smoothstep};
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use std::f32::consts::TAU;

const SIZE: usize = 256;

/// Every material in the game.
#[derive(Resource, Clone)]
pub struct Materials {
    pub ground: Handle<StandardMaterial>,
    pub bark: Handle<StandardMaterial>,
    pub planks: Handle<StandardMaterial>,
    /// Natural rock, and blocks laid by people.
    pub stone: Handle<StandardMaterial>,
    pub masonry: Handle<StandardMaterial>,
    pub plaster: Handle<StandardMaterial>,
    pub thatch: Handle<StandardMaterial>,
    pub cloth: Handle<StandardMaterial>,
    pub metal: Handle<StandardMaterial>,
    pub plain: Handle<StandardMaterial>,
    pub leaves: Handle<StandardMaterial>,
    pub needles: Handle<StandardMaterial>,
    pub grass: Handle<StandardMaterial>,
    pub fire: Handle<StandardMaterial>,
}

/// Value noise that repeats every `cells` cells, so textures tile.
fn tiling_noise(u: f32, v: f32, cells: (u32, u32), seed: u32) -> f32 {
    let (x, y) = (u * cells.0 as f32, v * cells.1 as f32);
    let (fx, fy) = (x.fract(), y.fract());
    let (fx, fy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let at = |dx: u32, dy: u32| {
        let cx = (x as u32 + dx) % cells.0;
        let cy = (y as u32 + dy) % cells.1;
        Rng::new(((seed as u64) << 40) | ((cx as u64) << 20) | cy as u64).unit()
    };
    at(0, 0).lerp(at(1, 0), fx).lerp(at(0, 1).lerp(at(1, 1), fx), fy)
}

fn tiling_fbm(u: f32, v: f32, cells: (u32, u32), octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut total, mut amplitude) = (0.0, 0.0, 1.0);
    for i in 0..octaves {
        let cells = (cells.0 << i, cells.1 << i);
        sum += amplitude * tiling_noise(u, v, cells, seed + i);
        total += amplitude;
        amplitude *= 0.55;
    }
    sum / total
}

/// Builds an image with mipmaps. `keep_cover` stops cut-out leaves from
/// thinning out in the distance.
fn image(mut level: Vec<[f32; 4]>, srgb: bool, keep_cover: bool) -> Image {
    let mut data = Vec::new();
    let mut size = SIZE;
    let mut levels = 0;
    loop {
        for p in &level {
            data.extend(p.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8));
        }
        levels += 1;
        if size == 1 {
            break;
        }
        let half = size / 2;
        let mut next = Vec::with_capacity(half * half);
        for y in 0..half {
            for x in 0..half {
                let mut sum = [0.0; 4];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let p = level[(y * 2 + dy) * size + x * 2 + dx];
                    for c in 0..4 {
                        sum[c] += p[c] * 0.25;
                    }
                }
                if keep_cover {
                    sum[3] = (sum[3] * 1.18).min(1.0);
                }
                next.push(sum);
            }
        }
        level = next;
        size = half;
    }
    let extent = Extent3d { width: SIZE as u32, height: SIZE as u32, depth_or_array_layers: 1 };
    let format = if srgb { TextureFormat::Rgba8UnormSrgb } else { TextureFormat::Rgba8Unorm };
    let mut image =
        Image::new_uninit(extent, TextureDimension::D2, format, RenderAssetUsages::RENDER_WORLD);
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = levels;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    });
    image
}

/// Makes a rough material from a function giving (height, brightness) at a point.
fn surface(
    images: &mut Assets<Image>,
    bumpiness: f32,
    at: impl Fn(f32, f32) -> (f32, f32),
) -> StandardMaterial {
    let grid: Vec<(f32, f32)> = (0..SIZE * SIZE)
        .map(|i| at((i % SIZE) as f32 / SIZE as f32, (i / SIZE) as f32 / SIZE as f32))
        .collect();
    let height = |x: usize, y: usize| grid[(y % SIZE) * SIZE + x % SIZE].0;
    let color = grid.iter().map(|&(_, b)| [b, b, b, 1.0]).collect();
    let normal = (0..SIZE * SIZE)
        .map(|i| {
            let (x, y) = (i % SIZE, i / SIZE);
            let dx = height(x + SIZE - 1, y) - height(x + 1, y);
            let dy = height(x, y + SIZE - 1) - height(x, y + 1);
            let n = Vec3::new(dx * bumpiness, dy * bumpiness, 1.0).normalize() * 0.5 + 0.5;
            [n.x, n.y, n.z, 1.0]
        })
        .collect();
    StandardMaterial {
        base_color_texture: Some(images.add(image(color, true, false))),
        normal_map_texture: Some(images.add(image(normal, false, false))),
        perceptual_roughness: 0.93,
        reflectance: 0.25,
        ..default()
    }
}

/// A twig full of leaves with a see-through background.
fn foliage(images: &mut Assets<Image>, needles: bool) -> StandardMaterial {
    let mut rng = Rng::new(if needles { 5 } else { 4 });
    let mut pixels = vec![[0.55, 0.55, 0.55, 0.0]; SIZE * SIZE];
    let count = if needles { 170 } else { 46 };
    for i in 0..count {
        let t = i as f32 / count as f32;
        let (base, angle, length, width);
        if needles {
            // Needles along a central stem and its side shoots.
            let shoot = i % 5;
            let along = Vec2::from_angle([0.0, 0.7, -0.7, 0.45, -0.45][shoot]);
            let from = Vec2::new([0.03, 0.22, 0.22, 0.50, 0.50][shoot], 0.5);
            let reach = [0.85, 0.42, 0.42, 0.36, 0.36][shoot];
            base = from + along * reach * rng.unit();
            let side = if rng.unit() < 0.5 { 1.0 } else { -1.0 };
            angle = along.to_angle() + side * rng.range(0.35, 0.8);
            length = rng.range(0.09, 0.15);
            width = 0.011;
        } else {
            let around = rng.range(0.0, TAU);
            base = Vec2::splat(0.5) + Vec2::from_angle(around) * rng.range(0.02, 0.34);
            angle = around + rng.range(-0.9, 0.9);
            length = rng.range(0.11, 0.17);
            width = length * rng.range(0.24, 0.34);
        }
        let shade = (0.45 + 0.4 * t) * rng.range(0.8, 1.2);
        let (dir, middle) =
            (Vec2::from_angle(angle), base + Vec2::from_angle(angle) * length * 0.5);
        for (i, pixel) in pixels.iter_mut().enumerate() {
            let p = Vec2::new((i % SIZE) as f32, (i / SIZE) as f32) / SIZE as f32 - middle;
            let (s, w) = (p.dot(dir) / (length * 0.5), p.dot(dir.perp()));
            // A pointed oval, slightly ragged, with a darker middle rib.
            let edge = width * (1.0 - s * s).max(0.0) * (1.0 + 0.12 * (s * 23.0).sin());
            if s.abs() < 1.0 && w.abs() < edge {
                let rib = if !needles && w.abs() < 0.0035 { 0.72 } else { 1.0 };
                let c = shade * rib * (0.88 + 0.12 * (w / edge));
                *pixel = [c, c, c, 1.0];
            }
        }
    }
    StandardMaterial {
        base_color_texture: Some(images.add(image(pixels, true, true))),
        alpha_mode: AlphaMode::Mask(0.4),
        cull_mode: None,
        perceptual_roughness: 0.85,
        reflectance: 0.2,
        ..default()
    }
}

pub fn create(images: &mut Assets<Image>, materials: &mut Assets<StandardMaterial>) -> Materials {
    let ground = surface(images, 3.5, |u, v| {
        let clods = tiling_fbm(u, v, (9, 9), 5, 1);
        let grit = tiling_noise(u, v, (90, 90), 8);
        let lumps = tiling_fbm(u, v, (30, 30), 2, 14).powi(2);
        (clods + grit * 0.12 + lumps * 0.25, 0.55 + 0.55 * clods + 0.18 * grit)
    });
    let bark = surface(images, 5.0, |u, v| {
        // Deep vertical furrows, broken up by cracks.
        let warp = tiling_fbm(u, v, (4, 4), 3, 30) * 0.10;
        let ridges = tiling_fbm((u + warp).fract(), v, (22, 5), 4, 31);
        let furrow = smoothstep(0.28, 0.66, ridges);
        let patch = tiling_fbm(u, v, (3, 3), 3, 37);
        (furrow, 0.48 + 0.42 * furrow + 0.3 * (patch - 0.5))
    });
    let planks = surface(images, 3.0, |u, v| {
        // Four boards across, grain running along V.
        let board = (v * 4.0) as u32;
        let across = (v * 4.0).fract();
        let gap = smoothstep(0.0, 0.05, across) * smoothstep(1.0, 0.95, across);
        let grain = tiling_fbm(u, v, (3, 44), 3, 50 + board);
        let tone = Rng::new(board as u64 + 3).range(0.8, 1.05);
        (gap * 1.2 + grain * 0.5, (0.45 + 0.55 * grain) * tone * (0.35 + 0.65 * gap))
    });
    let stone = surface(images, 4.5, |u, v| {
        let rough = tiling_fbm(u, v, (6, 6), 6, 70);
        let pits = tiling_fbm(u, v, (24, 24), 3, 77);
        (rough + pits * 0.3, 0.40 + 0.62 * rough + 0.25 * (pits - 0.5))
    });
    let masonry = surface(images, 3.2, |u, v| {
        // Rows of rough blocks, no two quite alike.
        let warp = |seed| (tiling_fbm(u, v, (7, 7), 3, seed) - 0.5) * 0.035;
        let (x, y) = ((u + warp(81)).rem_euclid(1.0), (v + warp(85)).rem_euclid(1.0));
        let row = (y * 6.0) as u64;
        let mut rng = Rng::new(row + 90);
        let x = (x + rng.unit()).fract() * 4.0;
        let (block, across) = (x as u64, x.fract());
        let mut rng = Rng::new(row * 31 + block + 500);
        let edge = (across.min(1.0 - across) / 4.0)
            .min((y * 6.0).fract().min(1.0 - (y * 6.0).fract()) / 6.0);
        let face = smoothstep(0.004, 0.020, edge);
        let rough = tiling_fbm(u, v, (14, 14), 5, 70);
        let height = face * rng.range(0.8, 1.2) + rough * 0.5;
        (height, (0.42 + 0.5 * rough) * rng.range(0.8, 1.12) * (0.5 + 0.5 * face))
    });
    let plaster = surface(images, 1.6, |u, v| {
        let lumps = tiling_fbm(u, v, (7, 7), 5, 90);
        let stain = tiling_fbm(u, v, (2, 3), 4, 95);
        (lumps, 0.58 + 0.25 * lumps + 0.45 * (stain - 0.45))
    });
    let thatch = surface(images, 4.0, |u, v| {
        let straw = tiling_fbm(u, v, (70, 5), 3, 110);
        let layer = (v * 4.0 + tiling_noise(u, v, (20, 1), 4) * 0.35).fract();
        (straw + layer * 0.8, (0.35 + 0.75 * straw) * (0.55 + 0.45 * layer))
    });
    let cloth = surface(images, 1.2, |u, v| {
        let weave = ((u * TAU * 40.0).sin() * (v * TAU * 40.0).sin()) * 0.5 + 0.5;
        let wear = tiling_fbm(u, v, (5, 5), 5, 130);
        (weave * 0.10 + wear, 0.66 + 0.03 * weave + 0.42 * (wear - 0.2))
    });
    let mut metal = surface(images, 0.8, |u, v| {
        let wear = tiling_fbm(u, v, (10, 10), 5, 150);
        (wear, 0.62 + 0.5 * wear)
    });
    metal.metallic = 0.75;
    metal.perceptual_roughness = 0.5;
    metal.reflectance = 0.5;
    metal.cull_mode = None;
    let mut thatch = thatch;
    thatch.cull_mode = None;
    let mut cloth = cloth;
    cloth.cull_mode = None;
    let leaves = foliage(images, false);
    let needles = foliage(images, true);
    let plain = StandardMaterial {
        perceptual_roughness: 0.9,
        reflectance: 0.2,
        cull_mode: None,
        ..default()
    };

    Materials {
        ground: materials.add(ground),
        bark: materials.add(bark),
        planks: materials.add(planks),
        stone: materials.add(stone),
        masonry: materials.add(masonry),
        plaster: materials.add(plaster),
        thatch: materials.add(thatch),
        cloth: materials.add(cloth),
        metal: materials.add(metal),
        grass: materials.add(plain.clone()),
        plain: materials.add(plain),
        leaves: materials.add(leaves),
        needles: materials.add(needles),
        fire: materials.add(StandardMaterial {
            base_color: Color::BLACK,
            emissive: LinearRgba::rgb(2600.0, 620.0, 70.0),
            ..default()
        }),
    }
}
