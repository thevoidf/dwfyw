//! Spawns the land, sky, trees and grass.

use crate::{
    interact::Choppable,
    meshes::{self, MeshBuilder, TreeKind},
    terrain::{self, HALF_SIZE, Rng},
};
use avian3d::{math::*, prelude::*};
use bevy::{
    light::{
        Atmosphere, CascadeShadowConfigBuilder, NotShadowCaster, SunDisk,
        atmosphere::ScatteringMedium, light_consts::lux,
    },
    prelude::*,
};
use std::f32::consts::TAU;

pub fn plugin(app: &mut App) {
    app.insert_resource(GlobalAmbientLight::NONE)
        .add_systems(PreStartup, load_shared_assets)
        .add_systems(Startup, (spawn_sky, spawn_ground, spawn_trees, spawn_grass));
}

/// Meshes and materials used in more than one place.
#[derive(Resource)]
pub struct SharedAssets {
    /// White and rough, so that vertex colours show through unchanged.
    pub matte: Handle<StandardMaterial>,
    /// The same, but visible from both sides, for leaves and grass.
    pub foliage: Handle<StandardMaterial>,
    pub stump: Handle<Mesh>,
    pub log: Handle<Mesh>,
}

fn load_shared_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let matte = StandardMaterial { perceptual_roughness: 0.95, reflectance: 0.2, ..default() };
    commands.insert_resource(SharedAssets {
        foliage: materials.add(StandardMaterial { cull_mode: None, ..matte.clone() }),
        matte: materials.add(matte),
        stump: meshes.add(meshes::stump()),
        log: meshes.add(meshes::log()),
    });
}

fn spawn_sky(mut commands: Commands, mut media: ResMut<Assets<ScatteringMedium>>) {
    commands.spawn(Atmosphere::earth(media.add(ScatteringMedium::earth(256, 256))));
    // A low afternoon sun: warm light and long shadows.
    commands.spawn((
        DirectionalLight { illuminance: lux::RAW_SUNLIGHT, shadow_maps_enabled: true, ..default() },
        SunDisk::EARTH,
        CascadeShadowConfigBuilder {
            num_cascades: 3,
            first_cascade_far_bound: 12.0,
            maximum_distance: 110.0,
            ..default()
        }
        .build(),
        Transform::from_xyz(0.75, 0.55, 0.45).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn spawn_ground(
    mut commands: Commands,
    assets: Res<SharedAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let cells = (HALF_SIZE * 2.0) as u32;
    let row = cells + 1;
    let mut mesh = MeshBuilder::default();
    let mut points = Vec::new();
    let mut triangles = Vec::new();
    for z in 0..row {
        for x in 0..row {
            let (x, z) = (x as f32 - HALF_SIZE, z as f32 - HALF_SIZE);
            let p = Vec3::new(x, terrain::height(x, z), z);
            mesh.vertex(p, terrain::normal(x, z), terrain::ground_color(x, z));
            points.push(p.real());
        }
    }
    for z in 0..cells {
        for x in 0..cells {
            let a = z * row + x;
            for [i, j, k] in [[a, a + row, a + 1], [a + 1, a + row, a + row + 1]] {
                mesh.triangle(i, j, k);
                triangles.push([i, j, k]);
            }
        }
    }
    commands.spawn((
        Name::new("Ground"),
        Mesh3d(meshes.add(mesh.build())),
        MeshMaterial3d(assets.matte.clone()),
        RigidBody::Static,
        Collider::trimesh(points, triangles),
    ));
}

fn spawn_trees(
    mut commands: Commands,
    assets: Res<SharedAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    const VARIANTS: usize = 4;
    const SPACING: f32 = 5.0;
    let mut rng = Rng::new(7);
    let models = TreeKind::ALL.map(|kind| {
        [(); VARIANTS].map(|()| {
            let (mesh, height) = meshes::tree(kind, &mut rng);
            (meshes.add(mesh), height)
        })
    });

    let steps = (HALF_SIZE * 2.0 / SPACING) as i32;
    for i in 0..steps {
        for j in 0..steps {
            let x = -HALF_SIZE + (i as f32 + rng.range(0.15, 0.85)) * SPACING;
            let z = -HALF_SIZE + (j as f32 + rng.range(0.15, 0.85)) * SPACING;
            if rng.unit() > terrain::forest(x, z) {
                continue;
            }
            let kind = if rng.unit() < terrain::withered(x, z) * 0.85 + 0.03 {
                TreeKind::Withered
            } else if rng.unit() < terrain::autumn(x, z) * 0.85 + 0.04 {
                TreeKind::Maple
            } else if rng.unit() < 0.45 {
                TreeKind::Pine
            } else {
                TreeKind::Oak
            };
            let (mesh, height) = &models[kind as usize][rng.index(VARIANTS)];
            let scale = rng.range(0.85, 1.25);
            commands.spawn((
                Name::new(kind.name()),
                Choppable::new(kind, height * scale),
                Mesh3d(mesh.clone()),
                MeshMaterial3d(assets.foliage.clone()),
                Transform::from_xyz(x, terrain::height(x, z), z)
                    .with_rotation(Quat::from_rotation_y(rng.range(0.0, TAU)))
                    .with_scale(Vec3::splat(scale)),
                RigidBody::Static,
                Collider::capsule_endpoints(0.3, Vec3::ZERO, Vec3::Y * height * 0.6),
            ));
        }
    }
}

fn spawn_grass(
    mut commands: Commands,
    assets: Res<SharedAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    const CHUNK: f32 = 20.0;
    const TUFTS_PER_CHUNK: usize = 2400;
    let mut rng = Rng::new(99);
    let chunks = (HALF_SIZE * 2.0 / CHUNK) as i32;
    for i in 0..chunks {
        for j in 0..chunks {
            let corner = Vec2::new(i as f32, j as f32) * CHUNK - HALF_SIZE;
            let center = corner + CHUNK * 0.5;
            let mut mesh = MeshBuilder::default();
            for _ in 0..TUFTS_PER_CHUNK {
                let x = corner.x + rng.unit() * CHUNK;
                let z = corner.y + rng.unit() * CHUNK;
                let normal = terrain::normal(x, z);
                // Grass comes in drifts, and thins out in dead or steep places.
                let lush = terrain::fbm(Vec2::new(x, z) / 7.0, 55);
                let cover = (lush * 2.2 - 0.1) * (1.0 - 0.6 * terrain::withered(x, z));
                if normal.y < 0.8 || rng.unit() > cover {
                    continue;
                }
                let base = Vec3::new(x - center.x, terrain::height(x, z) - 0.03, z - center.y);
                let color = terrain::ground_color(x, z);
                for _ in 0..5 {
                    let angle = rng.range(0.0, TAU);
                    let out = Vec3::new(angle.cos(), 0.0, angle.sin());
                    let root = base + out * rng.range(0.0, 0.12);
                    let side = Vec3::new(-out.z, 0.0, out.x) * 0.018;
                    let tall = rng.range(0.16, 0.42) * (0.6 + lush * 0.7);
                    let tip = root + Vec3::Y * tall + out * tall * rng.range(0.15, 0.6);
                    let bright = rng.range(1.3, 2.0);
                    let a = mesh.vertex(root - side, normal, color * 0.8);
                    let b = mesh.vertex(root + side, normal, color * 0.8);
                    let c = mesh.vertex(tip, normal, color * bright);
                    mesh.triangle(a, b, c);
                }
            }
            commands.spawn((
                Name::new("Grass"),
                Mesh3d(meshes.add(mesh.build())),
                MeshMaterial3d(assets.foliage.clone()),
                Transform::from_xyz(center.x, 0.0, center.y),
                NotShadowCaster,
            ));
        }
    }
}
