//! Spawns the land and what stands on it. The land and buildings are the same
//! in every game. Everything living or loose is put out afresh each time.

use crate::{
    Layer, Life, Screen,
    buildings::{self, Structure},
    interact::{Choppable, Loot, Mineable, Pickup},
    items::{Item, ItemModels, Station},
    meshes::{self, MeshBuilder, TreeKind},
    story::Story,
    terrain::{self, CAMP, HALF_SIZE, RUIN, Rng, VILLAGE, on_ground},
    textures::{self, Materials},
};
use avian3d::{math::*, prelude::*};
use bevy::{
    camera::visibility::VisibilityRange,
    light::{
        Atmosphere, CascadeShadowConfigBuilder, NotShadowCaster, SunDisk,
        atmosphere::ScatteringMedium, light_consts::lux,
    },
    prelude::*,
};
use std::f32::consts::{PI, TAU};

pub fn plugin(app: &mut App) {
    app.insert_resource(GlobalAmbientLight::NONE)
        .add_systems(PreStartup, create_assets)
        .add_systems(Startup, (spawn_sky, spawn_ground, spawn_grass, build_village, build_outposts))
        .add_systems(
            OnEnter(Screen::Menu),
            (clear_life, (spawn_trees, spawn_rocks, scatter_items, stock_places))
                .chain()
                .in_set(WorldReset),
        )
        .add_systems(Update, flicker);
}

/// When a new playthrough's world is laid out. The story is ready by then.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorldReset;

#[derive(Resource)]
pub struct Models {
    trees: Vec<(TreeKind, Vec<TreeHandles>)>,
    rocks: Vec<Handle<Mesh>>,
    ores: Vec<Handle<Mesh>>,
    pub stump: Handle<Mesh>,
    flames: Handle<Mesh>,
    /// A small bit of debris.
    pub speck: Handle<Mesh>,
}

struct TreeHandles {
    wood: Handle<Mesh>,
    leaves: Option<Handle<Mesh>>,
    height: f32,
}

/// A fire or forge that things can be made at.
#[derive(Component)]
pub struct Workplace(pub Station);

#[derive(Component)]
struct Flicker(f32);

fn create_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut standard: ResMut<Assets<StandardMaterial>>,
) {
    let materials = textures::create(&mut images, &mut standard);
    commands.insert_resource(ItemModels::new(&mut meshes, &materials));
    let mut rng = Rng::new(7);
    let trees = TreeKind::ALL
        .map(|kind| {
            let variants = (0..4).map(|_| {
                let model = meshes::tree(kind, &mut rng);
                TreeHandles {
                    wood: meshes.add(model.wood),
                    leaves: model.leaves.map(|m| meshes.add(m)),
                    height: model.height,
                }
            });
            (kind, variants.collect())
        })
        .into();
    let rust = Vec3::new(0.42, 0.17, 0.07);
    let speck = Mesh::from(Cuboid::from_length(1.0));
    commands.insert_resource(Models {
        trees,
        rocks: (1..4).map(|i| meshes.add(meshes::rock(i, None))).collect(),
        ores: (11..13).map(|i| meshes.add(meshes::rock(i, Some(rust)))).collect(),
        stump: meshes.add(meshes::stump()),
        flames: meshes.add(meshes::flames()),
        speck: meshes.add(speck),
    });
    commands.insert_resource(materials);
}

fn clear_life(mut commands: Commands, life: Query<Entity, With<Life>>) {
    for entity in &life {
        commands.entity(entity).try_despawn();
    }
}

fn spawn_sky(mut commands: Commands, mut media: ResMut<Assets<ScatteringMedium>>) {
    // A planet this small has air this much denser, which puts a soft haze
    // between the trees at the distances that matter here.
    const SHRINK: f32 = 45.0;
    let sky = Atmosphere::earth(media.add(ScatteringMedium::earth(256, 256)));
    let center = Vec3::NEG_Y * sky.inner_radius / SHRINK;
    let planet = Transform::from_translation(center).with_scale(Vec3::splat(1.0 / SHRINK));
    commands.spawn((sky, GlobalTransform::from(planet)));
    // A low afternoon sun: warm light and long shadows.
    commands.spawn((
        DirectionalLight { illuminance: lux::RAW_SUNLIGHT, shadow_maps_enabled: true, ..default() },
        SunDisk::EARTH,
        CascadeShadowConfigBuilder {
            num_cascades: 2,
            first_cascade_far_bound: 14.0,
            maximum_distance: 75.0,
            ..default()
        }
        .build(),
        Transform::from_xyz(0.75, 0.46, 0.55).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn spawn_ground(
    mut commands: Commands,
    materials: Res<Materials>,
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
            let p = on_ground(x, z);
            let uv = Vec2::new(x, z) / 2.7;
            mesh.vertex(p, terrain::normal(x, z), terrain::ground_color(x, z) * 1.25, uv);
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
        MeshMaterial3d(materials.ground.clone()),
        RigidBody::Static,
        Collider::trimesh(points, triangles),
    ));
}

fn spawn_trees(mut commands: Commands, materials: Res<Materials>, models: Res<Models>) {
    const SPACING: f32 = 5.4;
    let mut rng = Rng::new(7);
    let steps = (HALF_SIZE * 2.0 / SPACING) as i32;
    for i in 0..steps {
        for j in 0..steps {
            let x = -HALF_SIZE + (i as f32 + rng.range(0.1, 0.9)) * SPACING;
            let z = -HALF_SIZE + (j as f32 + rng.range(0.1, 0.9)) * SPACING;
            if rng.unit() > terrain::forest(x, z) {
                continue;
            }
            let kind = if rng.unit() < terrain::withered(x, z) * 0.85 + 0.05 {
                TreeKind::Withered
            } else if rng.unit() < terrain::autumn(x, z) * 0.85 + 0.04 {
                TreeKind::Maple
            } else if rng.unit() < 0.5 {
                TreeKind::Pine
            } else {
                TreeKind::Oak
            };
            let (_, variants) = &models.trees[kind as usize];
            let model = &variants[rng.index(variants.len())];
            let scale = rng.range(0.75, 1.25);
            let tree = commands
                .spawn((
                    Life,
                    Name::new(kind.name()),
                    Choppable::new(kind, model.height * scale),
                    Mesh3d(model.wood.clone()),
                    MeshMaterial3d(materials.bark.clone()),
                    Transform::from_translation(on_ground(x, z))
                        .with_rotation(Quat::from_rotation_y(rng.range(0.0, TAU)))
                        .with_scale(Vec3::splat(scale)),
                    RigidBody::Static,
                    Collider::capsule_endpoints(0.33, Vec3::ZERO, Vec3::Y * model.height * 0.6),
                ))
                .id();
            if let Some(leaves) = &model.leaves {
                let material =
                    if kind == TreeKind::Pine { &materials.needles } else { &materials.leaves };
                commands.spawn((
                    Mesh3d(leaves.clone()),
                    MeshMaterial3d(material.clone()),
                    ChildOf(tree),
                ));
            }
        }
    }
}

fn spawn_rocks(
    mut commands: Commands,
    materials: Res<Materials>,
    models: Res<Models>,
    mut story: ResMut<Story>,
) {
    let rng = &mut story.rng;
    let mut placed = 0;
    while placed < 75 {
        // The first few are ore, one of them always close to the start.
        let ore = placed < 18;
        let reach = if placed == 0 { 20.0 } else { 90.0 };
        let (x, z) = (rng.range(-reach, reach), rng.range(-reach, reach));
        let near = Vec2::new(x, z).length() < 7.0;
        let built = [&VILLAGE, &RUIN, &CAMP].iter().any(|s| s.cover(x, z) > 0.3);
        // Rock shows through more on the slopes.
        let hilly = placed == 0 || rng.unit() < 0.25 + (1.0 - terrain::normal(x, z).y) * 6.0;
        if near || built || !hilly || terrain::path_distance(x, z) < 2.5 {
            continue;
        }
        placed += 1;
        let scale = if ore { rng.range(0.65, 0.9) } else { rng.range(0.5, 1.7) };
        let shapes = if ore { &models.ores } else { &models.rocks };
        let squash = Vec3::new(1.0, rng.range(0.6, 0.85), rng.range(0.75, 1.1));
        commands.spawn((
            Life,
            Name::new(if ore { "Iron Vein" } else { "Boulder" }),
            Mineable::new(if ore { Item::IronOre } else { Item::Stone }, scale),
            Mesh3d(shapes[rng.index(shapes.len())].clone()),
            MeshMaterial3d(materials.stone.clone()),
            Transform::from_translation(on_ground(x, z) + Vec3::Y * scale * 0.25)
                .with_rotation(Quat::from_rotation_y(rng.range(0.0, TAU)))
                .with_scale(squash * scale),
            RigidBody::Static,
            Collider::sphere(0.82),
        ));
    }
}

/// Puts an item in the world, ready to be picked up.
pub fn spawn_item(
    commands: &mut Commands,
    models: &ItemModels,
    item: Item,
    at: Transform,
) -> Entity {
    commands
        .spawn((
            Life,
            Name::new(item.name()),
            Pickup(item),
            models.get(item),
            at,
            // Larger than it looks, so that small things are easy to aim at.
            Collider::sphere(if item == Item::Coin { 0.12 } else { 0.2 }),
            CollisionLayers::new(Layer::Item, LayerMask::NONE),
        ))
        .id()
}

fn scatter_items(mut commands: Commands, models: Res<ItemModels>, mut story: ResMut<Story>) {
    let rng = &mut story.rng;
    let mut scatter = |item: Item, count: usize, fits: &dyn Fn(f32, f32) -> bool| {
        let mut left = count;
        while left > 0 {
            let (x, z) = (rng.range(-84.0, 84.0), rng.range(-84.0, 84.0));
            if VILLAGE.cover(x, z) > 0.5 || !fits(x, z) {
                continue;
            }
            left -= 1;
            // They grow in small groups.
            for _ in 0..1 + rng.index(3) {
                let at = on_ground(x + rng.range(-1.2, 1.2), z + rng.range(-1.2, 1.2));
                let turn = Quat::from_rotation_y(rng.range(0.0, TAU));
                let scale = Vec3::splat(rng.range(0.9, 1.4));
                spawn_item(
                    &mut commands,
                    &models,
                    item,
                    Transform { translation: at, rotation: turn, scale },
                );
            }
        }
    };
    let wooded = |x: f32, z: f32| terrain::forest(x, z) > 0.4;
    let green = |x: f32, z: f32| terrain::autumn(x, z) < 0.5 && terrain::withered(x, z) < 0.3;
    scatter(Item::Mushroom, 34, &|x, z| wooded(x, z) && !green(x, z));
    scatter(Item::Berries, 22, &|x, z| wooded(x, z) && green(x, z));
    scatter(Item::Herb, 34, &green);
    scatter(Item::Flower, 34, &|x, z| !wooded(x, z) && green(x, z));
    scatter(Item::Stone, 45, &|_, _| true);
}

fn spawn_grass(
    mut commands: Commands,
    materials: Res<Materials>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    const CHUNK: f32 = 12.5;
    const TUFTS_PER_CHUNK: usize = 1500;
    let mut rng = Rng::new(99);
    let chunks = (HALF_SIZE * 2.0 / CHUNK) as i32;
    for i in 0..chunks {
        for j in 0..chunks {
            let corner = Vec2::new(i as f32, j as f32) * CHUNK - HALF_SIZE;
            let center = corner + CHUNK * 0.5;
            let level = terrain::height(center.x, center.y);
            let mut mesh = MeshBuilder::default();
            for _ in 0..TUFTS_PER_CHUNK {
                let x = corner.x + rng.unit() * CHUNK;
                let z = corner.y + rng.unit() * CHUNK;
                let normal = terrain::normal(x, z);
                // Grass comes in drifts, and thins out in dead or trodden places.
                let lush = terrain::fbm(Vec2::new(x, z) / 7.0, 55);
                let cover = (lush * 2.3 - 0.05)
                    * (1.0 - 0.55 * terrain::withered(x, z))
                    * (1.0 - terrain::trodden(x, z)).powi(2);
                if normal.y < 0.8 || rng.unit() > cover || indoors(x, z) {
                    continue;
                }
                let base = on_ground(x, z) - Vec3::new(center.x, level + 0.03, center.y);
                let color = terrain::ground_color(x, z);
                for _ in 0..5 {
                    let angle = rng.range(0.0, TAU);
                    let out = Vec3::new(angle.cos(), 0.0, angle.sin());
                    let root = base + out * rng.range(0.0, 0.14);
                    let side = Vec3::new(-out.z, 0.0, out.x) * 0.013;
                    let tall = rng.range(0.14, 0.48) * (0.55 + lush * 0.8);
                    let tip = root + Vec3::Y * tall + out * tall * rng.range(0.2, 0.8);
                    // Some blades have dried out.
                    let dry = if rng.unit() < 0.2 { Vec3::new(1.5, 1.1, 0.8) } else { Vec3::ONE };
                    let bright = rng.range(1.0, 1.7);
                    let a = mesh.vertex(root - side, normal, color * 0.6, Vec2::ZERO);
                    let b = mesh.vertex(root + side, normal, color * 0.6, Vec2::ZERO);
                    let c = mesh.vertex(tip, normal, color * dry * bright, Vec2::ZERO);
                    mesh.triangle(a, b, c);
                }
            }
            if mesh.is_empty() {
                continue;
            }
            commands.spawn((
                Name::new("Grass"),
                Mesh3d(meshes.add(mesh.build_plain())),
                MeshMaterial3d(materials.grass.clone()),
                Transform::from_xyz(center.x, level, center.y),
                NotShadowCaster,
                VisibilityRange { start_margin: 0.0..0.0, end_margin: 50.0..65.0, use_aabb: false },
            ));
        }
    }
}

struct Plot {
    /// Position relative to the village centre.
    at: Vec2,
    width: f32,
    depth: f32,
}

const HOUSES: [Plot; 5] = [
    Plot { at: Vec2::new(2.0, -15.5), width: 6.6, depth: 5.6 },
    Plot { at: Vec2::new(-10.5, -11.5), width: 4.8, depth: 4.6 },
    Plot { at: Vec2::new(15.0, -5.5), width: 5.2, depth: 5.0 },
    Plot { at: Vec2::new(12.0, 10.5), width: 4.8, depth: 4.8 },
    Plot { at: Vec2::new(-9.5, 13.0), width: 5.0, depth: 4.4 },
];
const SMITHY: Vec2 = Vec2::new(1.5, 14.5);
/// Where the village gathers around a fire.
pub const COMMONS: Vec2 = Vec2::new(-3.5, 2.0);

fn in_village(at: Vec2) -> Vec3 {
    let p = VILLAGE.center + at;
    on_ground(p.x, p.y)
}

/// A spot in the village, turned so that +Z faces the middle.
fn facing_center(at: Vec2) -> Transform {
    Transform::from_translation(in_village(at))
        .with_rotation(Quat::from_rotation_y((-at.x).atan2(-at.y)))
}

/// Whether a point is under one of the village's roofs.
fn indoors(x: f32, z: f32) -> bool {
    if !VILLAGE.contains(Vec3::new(x, 0.0, z)) {
        return false;
    }
    let smithy = Plot { at: SMITHY, width: 5.0, depth: 4.2 };
    HOUSES.iter().chain([&smithy]).any(|plot| {
        let home = facing_center(plot.at);
        let p = home.rotation.inverse() * (Vec3::new(x, 0.0, z) - home.translation);
        p.x.abs() < plot.width / 2.0 + 0.3 && p.z.abs() < plot.depth / 2.0 + 0.3
    })
}

/// Just outside the door of each house. The first is the inn, and the second
/// is the elder's.
pub fn doorsteps() -> Vec<Vec3> {
    let step = |p: &Plot| facing_center(p.at) * Vec3::new(0.0, 0.0, p.depth / 2.0 + 1.6);
    HOUSES.iter().map(step).collect()
}

/// Where the smith stands.
pub fn anvil() -> Vec3 {
    facing_center(SMITHY) * Vec3::new(0.7, 0.1, 1.0)
}

pub fn chief_seat() -> Vec3 {
    camp() * Vec3::new(0.0, 0.0, -3.2)
}

/// The camp, turned so that +Z faces the way in.
fn camp() -> Transform {
    let d = Vec2::new(-22.0, 22.0) - CAMP.center;
    Transform::from_translation(CAMP.ground()).with_rotation(Quat::from_rotation_y(d.x.atan2(d.y)))
}

fn ruin() -> Transform {
    let d = Vec2::new(-20.0, -12.0) - RUIN.center;
    Transform::from_translation(RUIN.ground()).with_rotation(Quat::from_rotation_y(d.x.atan2(d.y)))
}

pub fn ruin_inside(x: f32, z: f32) -> Vec3 {
    ruin() * Vec3::new(x, 0.0, z)
}

fn fire(
    commands: &mut Commands,
    models: &Models,
    materials: &Materials,
    at: Vec3,
    scale: f32,
    station: Station,
) {
    commands.spawn((
        Name::new("Fire"),
        Workplace(station),
        Flicker(at.x),
        Mesh3d(models.flames.clone()),
        MeshMaterial3d(materials.fire.clone()),
        Transform::from_translation(at).with_scale(Vec3::splat(scale)),
        NotShadowCaster,
        children![(
            PointLight {
                color: Color::srgb(1.0, 0.55, 0.22),
                intensity: 900_000.0,
                range: 16.0,
                ..default()
            },
            Transform::from_xyz(0.0, 0.7, 0.0),
        )],
    ));
}

fn flicker(
    mut fires: Query<(&Flicker, &mut Transform, &Children)>,
    mut lights: Query<&mut PointLight>,
    time: Res<Time>,
) {
    for (flicker, mut transform, children) in &mut fires {
        let t = time.elapsed_secs() * 9.0 + flicker.0;
        let wobble = (t.sin() + (t * 1.7).sin() + (t * 3.1).cos()) / 3.0;
        transform.scale.y = transform.scale.x * (1.0 + wobble * 0.22);
        transform.rotation = Quat::from_rotation_y(t * 0.12) * Quat::from_rotation_x(wobble * 0.06);
        for child in children {
            if let Ok(mut light) = lights.get_mut(*child) {
                light.intensity = 900_000.0 * (1.0 + wobble * 0.25);
            }
        }
    }
}

fn build_village(
    mut commands: Commands,
    materials: Res<Materials>,
    models: Res<Models>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let mut rng = Rng::new(31);
    let mut put = |structure: Structure, name, at: Transform| {
        structure.spawn(&mut commands, &mut meshes, &materials, name, at);
    };
    for (i, plot) in HOUSES.iter().enumerate() {
        let name = ["Inn", "Elder's House", "House", "House", "House"][i];
        put(buildings::house(plot.width, plot.depth, &mut rng), name, facing_center(plot.at));
    }
    put(buildings::smithy(&mut rng), "Smithy", facing_center(SMITHY));
    put(buildings::well(), "Well", Transform::from_translation(in_village(Vec2::new(5.0, 1.0))));
    put(
        buildings::cart(),
        "Cart",
        Transform::from_translation(in_village(Vec2::new(-14.5, 5.5)))
            .with_rotation(Quat::from_rotation_y(0.7)),
    );
    put(buildings::fire_pit(), "Fire Pit", Transform::from_translation(in_village(COMMONS)));
    for (angle, r) in [(0.4f32, 2.2), (2.3, 2.3), (4.4, 2.2)] {
        let at = in_village(COMMONS + Vec2::from_angle(angle) * r);
        let turn = Quat::from_rotation_y(PI / 2.0 - angle);
        put(buildings::log_seat(), "Log", Transform::from_translation(at).with_rotation(turn));
    }
    for (x, z) in [(17.5, 3.5), (18.0, 6.2), (-15.5, -4.0)] {
        put(buildings::hay(), "Hay", Transform::from_translation(in_village(Vec2::new(x, z))));
    }
    for (x, z) in
        [(6.3, -13.0), (7.1, -13.4), (6.9, -12.4), (-2.6, 15.8), (15.2, 7.2), (-6.9, 10.6)]
    {
        put(
            buildings::barrel(),
            "Barrel",
            Transform::from_translation(in_village(Vec2::new(x, z))),
        );
    }
    for (x, z, size) in [
        (-2.7, -12.7, 0.7),
        (-3.5, -12.6, 0.55),
        (12.3, -9.0, 0.7),
        (4.9, 14.2, 0.6),
        (-13.0, 4.0, 0.6),
    ] {
        let turn = Quat::from_rotation_y(rng.range(0.0, 1.5));
        put(
            buildings::crate_box(size),
            "Crate",
            Transform::from_translation(in_village(Vec2::new(x, z))).with_rotation(turn),
        );
    }
    // A fence around the outside, broken where the path comes in.
    for i in 0..20 {
        let angle = i as f32 / 20.0 * TAU;
        if (angle - PI).abs() < 0.35 || i % 7 == 3 {
            continue;
        }
        let at = in_village(Vec2::from_angle(angle) * 21.5);
        let turn = Quat::from_rotation_y(PI / 2.0 - angle);
        put(
            buildings::fence(6.4, &mut rng),
            "Fence",
            Transform::from_translation(at).with_rotation(turn),
        );
    }
    // A candle on every table.
    for plot in &HOUSES {
        let table = buildings::house_table(plot.width) + Vec3::new(0.2, 0.0, 0.62);
        commands.spawn((
            Name::new("Candle"),
            Flicker(plot.at.x),
            Mesh3d(models.flames.clone()),
            MeshMaterial3d(materials.fire.clone()),
            Transform::from_translation(facing_center(plot.at) * table)
                .with_scale(Vec3::splat(0.12)),
            NotShadowCaster,
            children![(
                PointLight {
                    color: Color::srgb(1.0, 0.62, 0.30),
                    intensity: 900_000.0,
                    range: 7.0,
                    ..default()
                },
                Transform::from_xyz(-3.0, 7.0, 0.0),
            )],
        ));
    }
    fire(&mut commands, &models, &materials, in_village(COMMONS), 1.1, Station::Fire);
    fire(
        &mut commands,
        &models,
        &materials,
        facing_center(SMITHY) * buildings::SMITHY_FIRE,
        0.9,
        Station::Forge,
    );
}

fn build_outposts(
    mut commands: Commands,
    materials: Res<Materials>,
    models: Res<Models>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let mut rng = Rng::new(57);
    let mut put = |structure: Structure, name, at: Transform| {
        structure.spawn(&mut commands, &mut meshes, &materials, name, at);
    };
    put(buildings::ruin(&mut rng), "Old Ruin", ruin());
    put(buildings::fire_pit(), "Fire Pit", Transform::from_translation(ruin_inside(0.8, 0.8)));

    let camp = camp();
    put(buildings::fire_pit(), "Fire Pit", camp);
    for angle in [-2.0f32, -PI, 2.0] {
        // Tents open towards the fire.
        let at = Vec3::new(angle.sin(), 0.0, angle.cos()) * 6.3;
        let local =
            Transform::from_translation(at).with_rotation(Quat::from_rotation_y(angle + PI));
        put(buildings::tent(&mut rng), "Tent", camp * local);
    }
    for i in 2..15 {
        let angle = i as f32 / 16.0 * TAU;
        let at = Vec3::new(angle.sin(), 0.0, angle.cos()) * 10.3;
        let local = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(angle));
        put(buildings::palisade(4.15, &mut rng), "Palisade", camp * local);
    }
    for (x, z) in [(3.1, 3.4), (3.9, 3.0)] {
        let at = camp * Transform::from_xyz(x, 0.0, z);
        put(buildings::barrel(), "Barrel", at);
    }
    let seat = Transform::from_xyz(-2.1, 0.0, 0.3).with_rotation(Quat::from_rotation_y(1.5));
    put(buildings::log_seat(), "Log", camp * seat);
    fire(&mut commands, &models, &materials, ruin_inside(0.8, 0.8), 0.7, Station::Fire);
    fire(&mut commands, &models, &materials, camp.translation, 1.2, Station::Fire);
}

/// Fills tables, crates and chests.
fn stock_places(
    mut commands: Commands,
    models: Res<ItemModels>,
    materials: Res<Materials>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut story: ResMut<Story>,
) {
    let mut items = Vec::new();
    for plot in &HOUSES {
        let home = facing_center(plot.at);
        let table = buildings::house_table(plot.width);
        for z in [-0.45, -0.1, 0.35] {
            let item =
                [Item::Mug, Item::Bread, Item::Apple, Item::Pot, Item::Stew, Item::Mug, Item::Coin]
                    [story.rng.index(7)];
            items.push((item, home * (table + Vec3::Z * z)));
        }
    }
    let smithy = facing_center(SMITHY);
    for (z, item) in [(-0.4, Item::IronIngot), (0.0, Item::Mug), (0.35, Item::IronOre)] {
        items.push((item, smithy * (buildings::SMITHY_TABLE + Vec3::Z * z)));
    }
    for (item, at) in items {
        spawn_item(&mut commands, &models, item, Transform::from_translation(at));
    }

    // The chest behind the chief holds what they took from the village.
    let relic = story.relic;
    let gold = 40 + story.rng.index(50) as u32;
    let old = [(Item::Dagger, 1), (Item::IronIngot, 2), (Item::Bandage, 3)][story.rng.index(3)];
    let chests = [
        (
            "Bandits' Chest",
            camp() * Transform::from_xyz(1.7, 0.0, -4.6).with_rotation(Quat::from_rotation_y(-0.3)),
            vec![(relic, 1), (Item::Coin, gold)],
        ),
        ("Old Chest", ruin() * Transform::from_xyz(3.4, 0.0, -2.5), vec![old, (Item::Coin, 12)]),
    ];
    for (name, at, things) in chests {
        let chest = buildings::chest().spawn(&mut commands, &mut meshes, &materials, name, at);
        commands.entity(chest).insert((Life, Loot(things)));
    }
}
