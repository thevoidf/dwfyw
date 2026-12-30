//! Every material in the game. Walls, roofs and the ground use textures made
//! by `art/surfaces.py`. The others are computed here: mostly grey, to be
//! multiplied by the vertex colour, so that one texture serves many colours.

use crate::{
    magic::School,
    terrain::{self, COVERS, LAND, Rng, YEAR, smoothstep},
};
use bevy::{
    asset::RenderAssetUsages,
    image::{
        CompressedImageFormats, ImageAddressMode, ImageFilterMode, ImageSampler,
        ImageSamplerDescriptor, ImageType,
    },
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
    shader::ShaderRef,
};
use std::f32::consts::TAU;

const SIZE: usize = 256;

/// Every material in the game.
#[derive(Resource, Clone)]
pub struct Materials {
    pub ground: Handle<GroundMaterial>,
    pub water: Handle<WaterMaterial>,
    pub bark: Handle<StandardMaterial>,
    pub oak: Handle<StandardMaterial>,
    /// Natural rock.
    pub stone: Handle<StandardMaterial>,
    pub rubble: Handle<StandardMaterial>,
    pub ashlar: Handle<StandardMaterial>,
    pub plaster: Handle<StandardMaterial>,
    pub thatch: Handle<StandardMaterial>,
    pub tiles: Handle<StandardMaterial>,
    pub cloth: Handle<StandardMaterial>,
    /// Bodies and everything worn on them.
    pub people: Handle<StandardMaterial>,
    pub beasts: Handle<StandardMaterial>,
    /// Those that people ride.
    pub mounts: Handle<StandardMaterial>,
    pub metal: Handle<StandardMaterial>,
    pub plain: Handle<StandardMaterial>,
    pub leaves: Handle<StandardMaterial>,
    pub needles: Handle<StandardMaterial>,
    pub grass: Handle<StandardMaterial>,
    pub fire: Handle<StandardMaterial>,
    /// Poison and holy light, which glow as fire does.
    spells: [Handle<StandardMaterial>; 2],
    pub soil: Handle<StandardMaterial>,
    /// Thatch and tiles with snow on them.
    snowed: [Handle<StandardMaterial>; 2],
    /// On the lake in the land of winter.
    pub ice: Handle<StandardMaterial>,
    /// The black water of the bog.
    pub bog: Handle<StandardMaterial>,
    /// The ground behind portals, and all that grows there.
    pub alien: Handle<StandardMaterial>,
    /// Shines as brightly as its vertices say, by itself. The second one can be
    /// seen through.
    pub light: Handle<StandardMaterial>,
    pub haze: Handle<StandardMaterial>,
    /// Weapons and armour from there, with light in their cracks.
    pub strange: [Handle<StandardMaterial>; crate::unique::TINGES as usize],
}

impl Materials {
    pub fn magic(&self, school: School) -> &Handle<StandardMaterial> {
        match school {
            School::Fire => &self.fire,
            School::Poison => &self.spells[0],
            School::Holy | School::Heal => &self.spells[1],
        }
    }

    /// What a part of a building is made of where it snows, if that differs.
    pub fn under_snow(&self, name: &str) -> Option<&Handle<StandardMaterial>> {
        match name {
            "thatch" => Some(&self.snowed[0]),
            "tiles" => Some(&self.snowed[1]),
            _ => None,
        }
    }

    /// The material for a part of a building, by its name in `art/kit.py`.
    pub fn named(&self, name: &str) -> &Handle<StandardMaterial> {
        match name {
            "oak" => &self.oak,
            "rock" => &self.stone,
            "rubble" => &self.rubble,
            "ashlar" => &self.ashlar,
            "plaster" => &self.plaster,
            "thatch" => &self.thatch,
            "tiles" => &self.tiles,
            "cloth" => &self.cloth,
            "iron" => &self.metal,
            "straw" => &self.plain,
            _ => panic!("no material called {name}"),
        }
    }
}

/// Turf, leaves, road, rock and sand, blended by what `land.bin` says is where.
pub type GroundMaterial = ExtendedMaterial<StandardMaterial, Ground>;

#[derive(Asset, AsBindGroup, Reflect, Clone)]
pub struct Ground {
    #[texture(100, dimension = "2d_array")]
    #[sampler(101)]
    colors: Handle<Image>,
    #[texture(102, dimension = "2d_array")]
    normals: Handle<Image>,
    /// Leaves, road, rock, sand.
    #[texture(103)]
    #[sampler(104)]
    cover: Handle<Image>,
    /// Autumn, withered, forest, lush.
    #[texture(105)]
    mood: Handle<Image>,
    /// Spring, summer, fall, winter.
    #[texture(106)]
    year: Handle<Image>,
}

impl MaterialExtension for Ground {
    fn fragment_shader() -> ShaderRef {
        "shaders/ground.wesl".into()
    }
}

pub type WaterMaterial = ExtendedMaterial<StandardMaterial, Water>;

#[derive(Asset, AsBindGroup, Reflect, Clone)]
pub struct Water {
    /// How deep it is everywhere, up to 8 m.
    #[texture(100)]
    #[sampler(101)]
    depth: Handle<Image>,
}

impl MaterialExtension for Water {
    fn fragment_shader() -> ShaderRef {
        "shaders/water.wesl".into()
    }
}

const REPEAT: ImageSamplerDescriptor = ImageSamplerDescriptor {
    address_mode_u: ImageAddressMode::Repeat,
    address_mode_v: ImageAddressMode::Repeat,
    address_mode_w: ImageAddressMode::Repeat,
    mag_filter: ImageFilterMode::Linear,
    min_filter: ImageFilterMode::Linear,
    mipmap_filter: ImageFilterMode::Linear,
    anisotropy_clamp: 8,
    label: None,
    lod_min_clamp: 0.0,
    lod_max_clamp: 32.0,
    compare: None,
    border_color: None,
};

/// The pixels of a picture from `assets/textures`, followed by those of ever
/// smaller copies for seeing it from afar.
fn picture(name: &str) -> (u32, Vec<u8>) {
    let path = terrain::asset(&format!("textures/{name}.png"));
    let file = std::fs::read(&path).unwrap_or_else(|e| {
        panic!("can't read {}: {e}. Make it with a script in art/", path.display())
    });
    let image = Image::from_buffer(
        &file,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        false,
        ImageSampler::Default,
        RenderAssetUsages::RENDER_WORLD,
    )
    .unwrap_or_else(|e| panic!("{} is damaged: {e}", path.display()));
    let size = image.width();
    let mut data = image.data.unwrap();
    let (mut from, mut side) = (0, size as usize);
    while side > 1 {
        let half = side / 2;
        data.reserve(half * half * 4);
        for y in 0..half {
            for x in 0..half {
                let i = from + (y * 2 * side + x * 2) * 4;
                for c in 0..4 {
                    let at = |k: usize| data[i + k * 4 + c] as u32;
                    let mean = (at(0) + at(1) + at(side) + at(side + 1) + 2) / 4;
                    data.push(mean as u8);
                }
            }
        }
        from += side * side * 4;
        side = half;
    }
    (size, data)
}

/// One picture, or several the same size in layers.
fn layered(pictures: &[(u32, Vec<u8>)], srgb: bool) -> Image {
    let size = pictures[0].0;
    let layers = pictures.len() as u32;
    let extent = Extent3d { width: size, height: size, depth_or_array_layers: layers };
    let format = if srgb { TextureFormat::Rgba8UnormSrgb } else { TextureFormat::Rgba8Unorm };
    let mut image =
        Image::new_uninit(extent, TextureDimension::D2, format, RenderAssetUsages::RENDER_WORLD);
    image.data = Some(pictures.iter().flat_map(|p| p.1.iter().copied()).collect());
    image.texture_descriptor.mip_level_count = size.ilog2() + 1;
    image.sampler = ImageSampler::Descriptor(REPEAT);
    image
}

/// Something known for every point of the map, to be looked up by shaders.
fn chart<const N: usize>(
    size: [usize; 2],
    format: TextureFormat,
    at: impl Fn(usize) -> [u8; N],
) -> Image {
    let extent =
        Extent3d { width: size[0] as u32, height: size[1] as u32, depth_or_array_layers: 1 };
    let data = (0..size[0] * size[1]).flat_map(at).collect();
    let mut image =
        Image::new(extent, TextureDimension::D2, data, format, RenderAssetUsages::RENDER_WORLD);
    image.sampler = ImageSampler::linear();
    image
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
    image.sampler = ImageSampler::Descriptor(REPEAT);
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

pub fn create(
    images: &mut Assets<Image>,
    materials: &mut Assets<StandardMaterial>,
    grounds: &mut Assets<GroundMaterial>,
    waters: &mut Assets<WaterMaterial>,
) -> Materials {
    const GROUND: [&str; 5] = ["turf", "leaves", "road", "rock", "sand"];
    const WALLS: [&str; 7] = ["oak", "rock", "rubble", "ashlar", "plaster", "thatch", "tiles"];
    // Reading them takes a while, so do it all at once.
    let load = |names: &'static [&'static str]| {
        std::thread::scope(|scope| {
            let jobs: Vec<_> = names
                .iter()
                .map(|name| {
                    ["color", "normal"]
                        .map(|k| scope.spawn(move || picture(&format!("{name}_{k}"))))
                })
                .collect();
            let done = jobs.into_iter().map(|job| job.map(|j| j.join().unwrap()));
            done.map(|[color, normal]| (color, normal)).unzip::<_, _, Vec<_>, Vec<_>>()
        })
    };
    let (colors, normals) = load(&GROUND);
    let ground = Ground {
        colors: images.add(layered(&colors, true)),
        normals: images.add(layered(&normals, false)),
        cover: images.add(chart(COVERS, TextureFormat::Rgba8Unorm, |i| {
            let c = LAND.covers[i];
            [c[0], c[1], c[2], c[3]]
        })),
        mood: images.add(chart(COVERS, TextureFormat::Rgba8Unorm, |i| {
            let c = LAND.covers[i];
            [c[4], c[5], c[6], c[7]]
        })),
        year: images.add(chart(YEAR, TextureFormat::Rgba8Unorm, |i| LAND.year[i])),
    };
    let depth = images.add(chart(COVERS, TextureFormat::R8Unorm, |i| {
        let x = (i % COVERS[0]) as f32 / 2.0 + terrain::CORNER.x;
        let z = (i / COVERS[0]) as f32 / 2.0 + terrain::CORNER.y;
        [(-terrain::height(x, z) / 8.0 * 255.0).clamp(0.0, 255.0) as u8]
    }));
    let (colors, normals) = load(&WALLS);
    let mut walls = colors.into_iter().zip(normals).zip(WALLS).map(|((color, normal), name)| {
        materials.add(StandardMaterial {
            base_color_texture: Some(images.add(layered(&[color], true))),
            normal_map_texture: Some(images.add(layered(&[normal], false))),
            perceptual_roughness: if name == "tiles" { 0.8 } else { 0.93 },
            reflectance: 0.3,
            ..default()
        })
    });
    let [oak, stone, rubble, ashlar, plaster, thatch, tiles] =
        std::array::from_fn(|_| walls.next().unwrap());
    drop(walls);
    let snowed = [&thatch, &tiles].map(|roof| {
        let normal_map_texture = materials.get(roof).and_then(|m| m.normal_map_texture.clone());
        materials.add(StandardMaterial {
            // The parts themselves are tinted like straw or clay.
            base_color: Color::linear_rgb(1.05, 1.35, 1.95),
            normal_map_texture,
            perceptual_roughness: 0.75,
            reflectance: 0.3,
            ..default()
        })
    });
    let bodies = std::thread::scope(|scope| {
        let jobs = ["people", "beasts", "mounts"].map(|who| {
            ["color", "normal", "rough"]
                .map(|kind| scope.spawn(move || picture(&format!("{who}_{kind}"))))
        });
        jobs.map(|job| job.map(|job| job.join().unwrap()))
    });
    let [people, beasts, mounts] = bodies.map(|pictures| {
        let [color, normal, rough] = pictures.map(Some);
        let mut only = |picture: Option<_>, srgb| picture.map(|p| images.add(layered(&[p], srgb)));
        materials.add(StandardMaterial {
            base_color_texture: only(color, true),
            normal_map_texture: only(normal, false),
            metallic_roughness_texture: only(rough, false),
            metallic: 1.0,
            perceptual_roughness: 1.0,
            reflectance: 0.4,
            ..default()
        })
    });
    let bark = surface(images, 5.0, |u, v| {
        // Deep vertical furrows, broken up by cracks.
        let warp = tiling_fbm(u, v, (4, 4), 3, 30) * 0.10;
        let ridges = tiling_fbm((u + warp).fract(), v, (22, 5), 4, 31);
        let furrow = smoothstep(0.28, 0.66, ridges);
        let patch = tiling_fbm(u, v, (3, 3), 3, 37);
        (furrow, 0.48 + 0.42 * furrow + 0.3 * (patch - 0.5))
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
    let mut cloth = cloth;
    cloth.cull_mode = None;
    // Cracks run through it, and snow has blown over it.
    let mut ice = surface(images, 0.7, |u, v| {
        let bend = tiling_fbm(u, v, (4, 4), 3, 170) * 0.35;
        let split = tiling_fbm((u + bend).fract(), (v + bend).fract(), (5, 5), 2, 171);
        let crack = 1.0 - smoothstep(0.0, 0.022, (split - 0.5).abs());
        let drift = smoothstep(0.50, 0.72, tiling_fbm(u, v, (3, 3), 4, 172));
        (0.5 - 0.4 * crack + 0.2 * drift, 0.50 + 0.42 * crack.max(drift * 0.8))
    });
    ice.base_color = Color::linear_rgb(0.42, 0.62, 0.74);
    ice.perceptual_roughness = 0.22;
    ice.reflectance = 0.5;
    ice.uv_transform = bevy::math::Affine2::from_scale(Vec2::new(8.0, 5.0));
    let alien = surface(images, 2.2, |u, v| {
        // Skin, or stone, with veins under it.
        let bend = tiling_fbm(u, v, (4, 4), 3, 210) * 0.3;
        let vein = tiling_fbm((u + bend).fract(), (v + bend).fract(), (6, 6), 2, 211);
        let vein = 1.0 - smoothstep(0.0, 0.03, (vein - 0.5).abs());
        let grain = tiling_fbm(u, v, (24, 24), 4, 212);
        (0.7 * grain + 0.10 * vein, 0.55 + 0.50 * grain + 0.10 * vein)
    });
    let alien = StandardMaterial { cull_mode: None, perceptual_roughness: 0.7, ..alien };
    let cracks = (0..SIZE * SIZE)
        .map(|i| {
            let (u, v) = ((i % SIZE) as f32 / SIZE as f32, (i / SIZE) as f32 / SIZE as f32);
            let bend = tiling_fbm(u, v, (5, 5), 3, 220) * 0.3;
            let split = tiling_fbm((u + bend).fract(), (v + bend).fract(), (7, 7), 2, 221);
            let c = 1.0 - smoothstep(0.004, 0.035, (split - 0.5).abs());
            [c, c, c, 1.0]
        })
        .collect();
    let cracks = images.add(image(cracks, false, false));
    let strange =
        [(0.1, 0.9, 1.0), (0.9, 0.2, 1.0), (0.35, 1.0, 0.25), (1.0, 0.45, 0.1)].map(|(r, g, b)| {
            materials.add(StandardMaterial {
                emissive: LinearRgba::rgb(r, g, b) * 3.0,
                emissive_texture: Some(cracks.clone()),
                metallic: 0.6,
                perceptual_roughness: 0.35,
                cull_mode: None,
                ..default()
            })
        });
    let light = StandardMaterial { unlit: true, cull_mode: None, ..default() };
    let haze = StandardMaterial { alpha_mode: AlphaMode::Add, ..light.clone() };
    let leaves = foliage(images, false);
    let needles = foliage(images, true);
    let plain = StandardMaterial {
        perceptual_roughness: 0.9,
        reflectance: 0.2,
        cull_mode: None,
        ..default()
    };

    Materials {
        people,
        beasts,
        mounts,
        ground: grounds.add(GroundMaterial {
            base: StandardMaterial { perceptual_roughness: 0.95, reflectance: 0.2, ..default() },
            extension: ground,
        }),
        water: waters.add(WaterMaterial {
            base: StandardMaterial {
                perceptual_roughness: 0.12,
                reflectance: 0.35,
                alpha_mode: AlphaMode::Blend,
                ..default()
            },
            extension: Water { depth },
        }),
        bark: materials.add(bark),
        alien: materials.add(alien),
        light: materials.add(light),
        haze: materials.add(haze),
        strange,
        oak,
        stone,
        rubble,
        ashlar,
        plaster,
        thatch,
        tiles,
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
        spells: [(160.0, 900.0, 60.0), (2100.0, 1700.0, 900.0)].map(|(r, g, b)| {
            materials.add(StandardMaterial {
                base_color: Color::BLACK,
                emissive: LinearRgba::rgb(r, g, b),
                ..default()
            })
        }),
        snowed,
        ice: materials.add(ice),
        bog: materials.add(StandardMaterial {
            base_color: Color::linear_rgba(0.012, 0.014, 0.008, 0.93),
            perceptual_roughness: 0.09,
            reflectance: 0.4,
            alpha_mode: AlphaMode::Blend,
            ..default()
        }),
        soil: materials.add(StandardMaterial {
            perceptual_roughness: 1.0,
            reflectance: 0.1,
            ..default()
        }),
    }
}
