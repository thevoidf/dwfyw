//! Spawns the land and what stands on it. The land and buildings are the same
//! in every game. Everything living or loose is put out afresh each time.

use crate::{
    Layer, Life, Screen,
    afar::{Afar, OfLife},
    buildings::Buildings,
    comfort::Fireplace,
    graphics::Graphics,
    interact::{Choppable, Loot, Mineable, Pickup},
    items::{Item, ItemModels, Station},
    lands,
    magic::{School, Spell},
    meshes::{self, MeshBuilder, TreeKind},
    story::Story,
    terrain::{
        self, BOG, CAMP, CITY, CORNER, Crop, FORSAKEN, INNS, ISLE, LAKE, MIDDLE, MILLS, RUIN, Rng,
        START, Season, TALL, VILLAGE, WIDE, on_ground,
    },
    textures::{self, GroundMaterial, Materials, WaterMaterial},
    unique::{Grade, treasure},
};
use avian3d::{math::*, prelude::*};
use bevy::{
    camera::visibility::VisibilityRange,
    light::{
        Atmosphere, NotShadowCaster, NotShadowReceiver, SunDisk, atmosphere::ScatteringMedium,
        light_consts::lux,
    },
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
};
use std::{
    collections::HashMap,
    f32::consts::{PI, TAU},
};

pub fn plugin(app: &mut App) {
    app.add_plugins((
        MaterialPlugin::<GroundMaterial>::default(),
        MaterialPlugin::<WaterMaterial>::default(),
    ))
    .insert_resource(GlobalAmbientLight::NONE)
    .init_resource::<Meadow>()
    .add_systems(PreStartup, create_assets)
    .add_systems(Startup, (spawn_sky, spawn_ground, spawn_sea))
    .add_systems(OnExit(Screen::Loading), (build_village, build_road, build_outposts, build_city))
    .add_systems(
        OnEnter(Screen::Menu),
        (clear_life, (spawn_trees, spawn_rocks, scatter_items, stock_places))
            .chain()
            .in_set(WorldReset),
    )
    .add_systems(Update, (flicker, turn_sails, grow_grass));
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
    pub flames: Handle<Mesh>,
    /// A small bit of debris.
    pub speck: Handle<Mesh>,
}

struct TreeHandles {
    wood: Handle<Mesh>,
    /// From close by, and from far away.
    leaves: Option<[Handle<Mesh>; 2]>,
    sketch: [MeshBuilder; 2],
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
    mut grounds: ResMut<Assets<GroundMaterial>>,
    mut waters: ResMut<Assets<WaterMaterial>>,
) {
    let materials = textures::create(&mut images, &mut standard, &mut grounds, &mut waters);
    commands.insert_resource(ItemModels::new(&mut meshes, &materials));
    let mut rng = Rng::new(7);
    let trees = TreeKind::ALL
        .map(|kind| {
            let variants = (0..4).map(|_| {
                let model = meshes::tree(kind, &mut rng);
                TreeHandles {
                    wood: meshes.add(model.wood),
                    leaves: model
                        .leaves
                        .zip(model.far_leaves)
                        .map(|(a, b)| [a, b].map(|m| meshes.add(m))),
                    sketch: model.sketch,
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

fn clear_life(
    mut commands: Commands,
    life: Query<Entity, OfLife>,
    mut meadow: ResMut<Meadow>,
    mut afar: ResMut<Afar>,
) {
    meadow.recover();
    afar.clear();
    for entity in &life {
        commands.entity(entity).try_despawn();
    }
}

fn spawn_sky(
    mut commands: Commands,
    mut media: ResMut<Assets<ScatteringMedium>>,
    graphics: Res<Graphics>,
) {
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
        graphics.shadows(),
        Transform::from_xyz(0.75, 0.46, 0.55).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn spawn_ground(
    mut commands: Commands,
    materials: Res<Materials>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let row = WIDE as u32 + 1;
    let spot = |i: usize, j: usize| (i as f32 + CORNER.x, j as f32 + CORNER.y);
    let quads = |cols: u32, rows: u32, row: u32| {
        (0..rows).flat_map(move |j| {
            (0..cols).flat_map(move |i| {
                let a = j * row + i;
                [[a, a + row, a + 1], [a + 1, a + row, a + row + 1]]
            })
        })
    };
    // One piece to walk on, and many to draw, so that most can be left out.
    let points = (0..=TALL).flat_map(|j| (0..=WIDE).map(move |i| spot(i, j)));
    let points = points.map(|(x, z)| on_ground(x, z).real()).collect();
    commands.spawn((
        Name::new("Ground"),
        Transform::default(),
        Visibility::default(),
        RigidBody::Static,
        Collider::trimesh(points, quads(WIDE as u32, TALL as u32, row).collect()),
    ));
    const PIECE: usize = 32;
    for top in (0..TALL).step_by(PIECE) {
        for left in (0..WIDE).step_by(PIECE) {
            let mut mesh = MeshBuilder::default();
            let (x0, z0) = spot(left, top);
            for j in 0..=PIECE {
                for i in 0..=PIECE {
                    let (x, z) = spot(left + i, top + j);
                    let p = on_ground(x, z) - Vec3::new(x0, 0.0, z0);
                    mesh.vertex(p, terrain::normal(x, z), Vec3::ONE, Vec2::new(x, z));
                }
            }
            for [i, j, k] in quads(PIECE as u32, PIECE as u32, PIECE as u32 + 1) {
                mesh.triangle(i, j, k);
            }
            commands.spawn((
                Name::new("Ground"),
                Mesh3d(meshes.add(mesh.build())),
                MeshMaterial3d(materials.ground.clone()),
                Transform::from_xyz(x0, 0.0, z0),
            ));
        }
    }
}

fn spawn_sea(mut commands: Commands, materials: Res<Materials>, mut meshes: ResMut<Assets<Mesh>>) {
    // Reaches the horizon even from the back of a dragon, but only a little way
    // in under the beaches.
    let far = 12000.0;
    let parts = [
        [Vec2::new(-far, -far), Vec2::new(-150.0, far)],
        [Vec2::new(-150.0, CORNER.y), Vec2::new(112.0, -215.0)],
        [Vec2::new(-150.0, 290.0), Vec2::new(far, far)],
        // Behind the hills, where only those who fly can see it.
        [Vec2::new(-150.0, -far), Vec2::new(far, CORNER.y)],
        [Vec2::new(-CORNER.x - 128.0, CORNER.y), Vec2::new(far, 290.0)],
    ];
    let mut flat = |[low, high]: [Vec2; 2]| meshes.add(Plane3d::new(Vec3::Y, (high - low) / 2.0));
    for part in parts {
        let middle = (part[0] + part[1]) / 2.0;
        commands.spawn((
            Name::new("Sea"),
            Mesh3d(flat(part)),
            MeshMaterial3d(materials.water.clone()),
            Transform::from_xyz(middle.x, 0.0, middle.y),
            NotShadowCaster,
            NotShadowReceiver,
        ));
    }
    // The frozen lake, and the pools of the bog.
    for (name, (at, half, level), material) in
        [("Ice", LAKE, &materials.ice), ("Bog", BOG, &materials.bog)]
    {
        let half = half * 1.3;
        commands.spawn((
            Name::new(name),
            Mesh3d(flat([-half, half])),
            MeshMaterial3d(material.clone()),
            Transform::from_xyz(at.x, level + 0.03, at.y),
            NotShadowCaster,
        ));
    }
}

/// The leaves of a tree as they look from close by, or from far away.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaves {
    Near,
    Far,
}

/// Which trees grow somewhere.
fn species(rng: &mut Rng, x: f32, z: f32) -> TreeKind {
    let mut roll = rng.unit();
    for season in Season::ALL {
        roll -= season.share(x, z);
        if roll < 0.0 {
            let dead = rng.unit() < terrain::withered(x, z) * 0.85;
            let other = rng.unit();
            return match season {
                _ if dead => TreeKind::Withered,
                Season::Spring if other < 0.50 => TreeKind::Blossom,
                Season::Spring if other < 0.88 => TreeKind::Oak,
                Season::Summer if other < 0.42 => TreeKind::Cypress,
                Season::Summer if other < 0.92 => TreeKind::Oak,
                Season::Fall if other < 0.84 => TreeKind::Maple,
                Season::Winter if other < 0.86 => TreeKind::Fir,
                Season::Winter => TreeKind::Withered,
                _ => TreeKind::Pine,
            };
        }
    }
    if rng.unit() < terrain::withered(x, z) * 0.85 + 0.05 {
        TreeKind::Withered
    } else if rng.unit() < terrain::autumn(x, z) * 0.85 + 0.04 {
        TreeKind::Maple
    } else if rng.unit() < 0.5 {
        TreeKind::Pine
    } else {
        TreeKind::Oak
    }
}

fn spawn_trees(
    mut commands: Commands,
    materials: Res<Materials>,
    models: Res<Models>,
    graphics: Res<Graphics>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut afar: ResMut<Afar>,
) {
    // The forest is the same in every life, and so is how it looks from afar.
    let sketched = afar.has_stand_ins();
    let mut sketches: HashMap<IVec2, [MeshBuilder; 2]> = default();
    const SPACING: f32 = 5.4;
    let mut plant = |rng: &mut Rng, kind: TreeKind, x: f32, z: f32| {
        let (_, variants) = &models.trees[kind as usize];
        let model = &variants[rng.index(variants.len())];
        let scale = rng.range(0.75, 1.25);
        let turn = Quat::from_rotation_y(rng.range(0.0, TAU));
        // The roads out of the middle are younger than its woods.
        if terrain::trodden(x, z) > 0.6 {
            return;
        }
        let at = Transform::from_translation(on_ground(x, z))
            .with_rotation(turn)
            .with_scale(Vec3::splat(scale));
        if !sketched {
            let sketch = sketches.entry(Afar::square(Vec2::new(x, z))).or_default();
            sketch[0].stamp(&model.sketch[0], at);
            sketch[1].stamp(&model.sketch[1], at);
        }
        let tree = commands
            .spawn((
                Life,
                Name::new(kind.name()),
                Choppable::new(kind, model.height * scale),
                Mesh3d(model.wood.clone()),
                MeshMaterial3d(materials.bark.clone()),
                at,
                RigidBody::Static,
                Collider::capsule_endpoints(0.33, Vec3::ZERO, Vec3::Y * model.height * 0.6),
            ))
            .id();
        afar.add(Vec2::new(x, z), tree);
        if let Some(leaves) = &model.leaves {
            let material = if kind.conifer() { &materials.needles } else { &materials.leaves };
            for (mesh, kind) in leaves.iter().zip([Leaves::Near, Leaves::Far]) {
                commands.spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    kind,
                    graphics.leaves(kind),
                    ChildOf(tree),
                ));
            }
        }
    };
    let mut rng = Rng::new(7);
    // The middle of the mainland first, then the island, and then the rest.
    let grid = |low: Vec2, high: Vec2| {
        let count = ((high - low) / SPACING).as_ivec2();
        (0..count.x).flat_map(move |i| (0..count.y).map(move |j| (low, i, j)))
    };
    let [low, high] = MIDDLE;
    let island = Vec2::new(CORNER.x, low.y);
    let mut spots = |rng: &mut Rng, from: Vec2, to: Vec2, all: bool| {
        for (from, i, j) in grid(from, to) {
            let x = (i as f32 + rng.range(0.1, 0.9)) * SPACING + from.x;
            let z = (j as f32 + rng.range(0.1, 0.9)) * SPACING + from.y;
            let done = x < high.x && z.abs() < high.y;
            if rng.unit() > terrain::forest(x, z) || (all && done) {
                continue;
            }
            let kind = species(rng, x, z);
            plant(rng, kind, x, z);
        }
    };
    spots(&mut rng, low, high, false);
    spots(&mut rng, island, Vec2::new(-300.0, high.y), false);
    spots(
        &mut rng,
        Vec2::new(-280.0, CORNER.y),
        CORNER + Vec2::new(WIDE as f32, TALL as f32),
        true,
    );
    for (square, parts) in sketches {
        let looks = [&materials.plain, &materials.leaves];
        for (part, material) in parts.into_iter().zip(looks).filter(|p| !p.0.is_empty()) {
            let sketch = commands.spawn((
                Name::new("Distant Trees"),
                Mesh3d(meshes.add(part.build_plain())),
                MeshMaterial3d(material.clone()),
                Visibility::Hidden,
                NotShadowCaster,
            ));
            afar.stand_in(square, sketch.id());
        }
    }
}

fn spawn_rocks(
    mut commands: Commands,
    materials: Res<Materials>,
    models: Res<Models>,
    mut story: ResMut<Story>,
    mut afar: ResMut<Afar>,
) {
    let mut outer = story.rng.fork(3);
    let rng = &mut story.rng;
    let mut placed = 0;
    let mut put = |rng: &mut Rng, p: Vec2, ore: bool| {
        let scale = if ore { rng.range(0.65, 0.9) } else { rng.range(0.5, 1.7) };
        let shapes = if ore { &models.ores } else { &models.rocks };
        let squash = Vec3::new(1.0, rng.range(0.6, 0.85), rng.range(0.75, 1.1));
        let rock = commands.spawn((
            Life,
            Name::new(if ore { "Iron Vein" } else { "Boulder" }),
            Mineable::new(if ore { Item::IronOre } else { Item::Stone }, scale),
            Mesh3d(shapes[rng.index(shapes.len())].clone()),
            MeshMaterial3d(materials.stone.clone()),
            Transform::from_translation(on_ground(p.x, p.y) + Vec3::Y * scale * 0.25)
                .with_rotation(Quat::from_rotation_y(rng.range(0.0, TAU)))
                .with_scale(squash * scale),
            RigidBody::Static,
            Collider::sphere(0.82),
        ));
        afar.add(p, rock.id());
    };
    while placed < 205 {
        // The first few are ore, one of them always close to the start.
        let ore = placed < 40;
        let p = if placed == 0 {
            START + Vec2::new(rng.range(-20.0, 20.0), rng.range(-20.0, 20.0))
        } else if placed < 170 {
            Vec2::new(rng.range(-200.0, 236.0), rng.range(-108.0, 108.0))
        } else {
            ISLE.center + Vec2::new(rng.range(-68.0, 68.0), rng.range(-60.0, 60.0))
        };
        let (x, z) = (p.x, p.y);
        let near = p.distance(START) < 7.0;
        let built = terrain::built(x, z) > 0.3 || terrain::height(x, z) < 0.4;
        // Rock shows through more on the slopes.
        let hilly = placed == 0 || rng.unit() < 0.25 + (1.0 - terrain::normal(x, z).y) * 6.0;
        let wrecked = p.distance(wreck().translation.xz()) < 8.0;
        if near || built || wrecked || !hilly || terrain::trodden(x, z) > 0.1 {
            continue;
        }
        placed += 1;
        put(rng, p, ore);
    }
    // As much for each of the four lands.
    for season in Season::ALL {
        let [low, high] = season.bounds();
        let mut left = 62;
        while left > 0 {
            // Miners have settled where the ore is.
            let ore = left <= 16;
            let p = if season == Season::Winter && left <= 7 {
                terrain::MINE.center + Vec2::from_angle(outer.range(0.0, TAU)) * 13.0
            } else {
                Vec2::new(outer.range(low.x, high.x), outer.range(low.y, high.y))
            };
            let (x, z) = (p.x, p.y);
            let taken = terrain::built(x, z) > 0.9 || terrain::trodden(x, z) > 0.1;
            let wet = terrain::height(x, z) < 0.8 || terrain::on_ice(x, z);
            let hilly = outer.unit() < 0.3 + (1.0 - terrain::normal(x, z).y) * 6.0;
            if !taken && !wet && hilly && season.share(x, z) > 0.6 {
                put(&mut outer, p, ore);
                left -= 1;
            }
        }
    }
}

/// Puts some of an item in the world, ready to be picked up.
pub fn spawn_item(
    commands: &mut Commands,
    models: &ItemModels,
    item: Item,
    count: u32,
    at: Transform,
) -> Entity {
    commands
        .spawn((
            Life,
            Name::new(item.name()),
            Pickup(item, count),
            models.get(item),
            at,
            // Larger than it looks, so that small things are easy to aim at.
            Collider::sphere(if item == Item::Coin { 0.12 } else { 0.2 }),
            CollisionLayers::new(Layer::Item, LayerMask::NONE),
        ))
        .id()
}

/// Belongs to someone, who won't like to see it taken.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owned {
    Smith,
    Church,
    Household,
    /// The people of a place in the woods, by their group.
    Place(u32),
}

fn scatter_items(
    mut commands: Commands,
    models: Res<ItemModels>,
    mut story: ResMut<Story>,
    mut afar: ResMut<Afar>,
) {
    let mut outer = story.rng.fork(4);
    let rng = &mut story.rng;
    let mainland = [Vec2::new(-195.0, -105.0), Vec2::new(236.0, 105.0)];
    let island = [ISLE.center - 68.0, ISLE.center + 68.0];
    let mut scatter_with = |rng: &mut Rng,
                            [low, high]: [Vec2; 2],
                            item: Item,
                            count: usize,
                            fits: &dyn Fn(f32, f32) -> bool| {
        let mut left = count;
        while left > 0 {
            let (x, z) = (rng.range(low.x, high.x), rng.range(low.y, high.y));
            if terrain::built(x, z) > 0.5 || terrain::height(x, z) < 0.5 || !fits(x, z) {
                continue;
            }
            left -= 1;
            // They grow in small groups.
            for _ in 0..1 + rng.index(3) {
                let at = on_ground(x + rng.range(-1.2, 1.2), z + rng.range(-1.2, 1.2));
                let turn = Quat::from_rotation_y(rng.range(0.0, TAU));
                let scale = Vec3::splat(rng.range(0.9, 1.4));
                let at = Transform { translation: at, rotation: turn, scale };
                let thing = spawn_item(&mut commands, &models, item, 1, at);
                afar.add(at.translation.xz(), thing);
            }
        }
    };
    for season in Season::ALL {
        let (some, many) = (40, 62);
        let table = match season {
            Season::Spring => [(Item::Flower, many), (Item::Herb, many), (Item::Berries, some)],
            Season::Summer => [(Item::Herb, many), (Item::Flower, some), (Item::Berries, many)],
            Season::Fall => [(Item::Mushroom, many), (Item::Berries, some), (Item::Herb, many)],
            Season::Winter => [(Item::Berries, many), (Item::Herb, some), (Item::Mushroom, many)],
        };
        let own = |x: f32, z: f32| {
            season.share(x, z) > 0.6 && !terrain::on_ice(x, z) && terrain::crop(x, z).is_none()
        };
        for (item, count) in table.into_iter().chain([(Item::Stone, some)]) {
            scatter_with(&mut outer, season.bounds(), item, count, &own);
        }
        let wooded = |x: f32, z: f32| own(x, z) && terrain::forest(x, z) > 0.25;
        scatter_with(&mut outer, season.bounds(), Item::Wood, some, &wooded);
    }
    let mut scatter = |land: [Vec2; 2], item, count, fits: &dyn Fn(f32, f32) -> bool| {
        scatter_with(rng, land, item, count, fits);
    };
    let wooded = |x: f32, z: f32| terrain::forest(x, z) > 0.4;
    let green = |x: f32, z: f32| terrain::autumn(x, z) < 0.5 && terrain::withered(x, z) < 0.3;
    scatter(mainland, Item::Mushroom, 75, &|x, z| wooded(x, z) && !green(x, z));
    scatter(mainland, Item::Berries, 50, &|x, z| wooded(x, z) && green(x, z));
    scatter(mainland, Item::Herb, 80, &green);
    scatter(mainland, Item::Flower, 90, &|x, z| !wooded(x, z) && green(x, z));
    scatter(mainland, Item::Stone, 110, &|_, _| true);
    // Fallen branches, for a first club or axe.
    scatter(mainland, Item::Wood, 60, &|x, z| terrain::forest(x, z) > 0.25);
    // Driftwood, and what grows on the island.
    scatter(island, Item::Wood, 16, &|x, z| terrain::sandy(x, z) > 0.5);
    scatter(island, Item::Stone, 14, &|_, _| true);
    scatter(island, Item::Herb, 16, &green);
    scatter(island, Item::Berries, 9, &|x, z| terrain::sandy(x, z) < 0.2);
    scatter(island, Item::Mushroom, 8, &|x, z| terrain::withered(x, z) > 0.3);
}

/// The grass around the camera. There is too much to have all of it at once,
/// so it is grown as it comes into view, and forgotten afterwards.
#[derive(Resource, Default)]
pub struct Meadow {
    patches: HashMap<IVec2, Patch>,
    /// Round places where somebody has cleared the ground.
    bare: Vec<(Vec2, f32)>,
    /// How many tufts there are in a square.
    tufts: usize,
}

#[derive(Default)]
struct Patch {
    growing: Option<Task<Option<Mesh>>>,
    grown: Option<Entity>,
}

impl Meadow {
    /// Takes the grass away around a point, for good.
    pub fn mow(&mut self, at: Vec2, radius: f32) {
        self.bare.push((at, radius));
        let low = ((at - radius) / PATCH).floor().as_ivec2();
        let high = ((at + radius) / PATCH).floor().as_ivec2();
        for x in low.x..=high.x {
            for z in low.y..=high.y {
                self.sow(IVec2::new(x, z));
            }
        }
    }

    /// The next world behind a portal has grass of its own.
    pub fn forget_beyond(&mut self) {
        self.bare.retain(|(at, _)| !crate::realm::beyond(at.x));
    }

    /// Everything is overgrown again.
    fn recover(&mut self) {
        if self.bare.is_empty() {
            return;
        }
        self.bare.clear();
        let cells: Vec<IVec2> = self.patches.keys().copied().collect();
        cells.into_iter().for_each(|cell| self.sow(cell));
    }

    /// Grows a square anew, if it is there. The old grass stays until then.
    fn sow(&mut self, cell: IVec2) {
        if let Some(patch) = self.patches.get_mut(&cell) {
            patch.growing = Some(sprout(cell, &self.bare, self.tufts));
        }
    }
}

fn sprout(cell: IVec2, bare: &[(Vec2, f32)], tufts: usize) -> Task<Option<Mesh>> {
    let middle = (cell.as_vec2() + 0.5) * PATCH;
    let near = |b: &&(Vec2, f32)| b.0.distance(middle) < b.1 + PATCH;
    let bare: Vec<(Vec2, f32)> = bare.iter().filter(near).copied().collect();
    AsyncComputeTaskPool::get().spawn(async move { grass(cell, &bare, tufts) })
}

const PATCH: f32 = 12.0;

fn grow_grass(
    mut commands: Commands,
    mut meadow: ResMut<Meadow>,
    camera: Single<&Transform, With<Camera3d>>,
    materials: Res<Materials>,
    mut meshes: ResMut<Assets<Mesh>>,
    graphics: Res<Graphics>,
) {
    let (far, tufts) = graphics.grass();
    if meadow.tufts != tufts {
        // Starts over with more or less of it.
        meadow.tufts = tufts;
        for (_, patch) in meadow.patches.drain() {
            patch.grown.into_iter().for_each(|old| commands.entity(old).despawn());
        }
    }
    let eye = camera.translation.xz();
    let center = |cell: IVec2| (cell.as_vec2() + 0.5) * PATCH;
    let here = (eye / PATCH).floor().as_ivec2();
    let reach = (far / PATCH) as i32 + 1;
    for x in -reach..=reach {
        for z in -reach..=reach {
            let cell = here + IVec2::new(x, z);
            let near = center(cell).distance(eye) < far + PATCH;
            if near && !meadow.patches.contains_key(&cell) {
                let growing = Some(sprout(cell, &meadow.bare, meadow.tufts));
                meadow.patches.insert(cell, Patch { growing, grown: None });
            }
        }
    }
    meadow.patches.retain(|&cell, patch| {
        let p = center(cell);
        if p.distance(eye) > far + PATCH * 3.0 {
            if let Some(entity) = patch.grown {
                commands.entity(entity).despawn();
            }
            return false;
        }
        if let Some(task) = &mut patch.growing
            && let Some(mesh) = block_on(poll_once(task))
        {
            patch.growing = None;
            if let Some(old) = patch.grown.take() {
                commands.entity(old).despawn();
            }
            patch.grown = mesh.map(|mesh| {
                commands
                    .spawn((
                        Name::new("Grass"),
                        Mesh3d(meshes.add(mesh)),
                        MeshMaterial3d(materials.grass.clone()),
                        Transform::from_translation(on_ground(p.x, p.y)),
                        NotShadowCaster,
                        VisibilityRange {
                            start_margin: 0.0..0.0,
                            end_margin: far * 0.7..far,
                            use_aabb: false,
                        },
                    ))
                    .id()
            });
        }
        true
    });
}

/// One square of grass, always the same for the same place.
fn grass(cell: IVec2, bare: &[(Vec2, f32)], tufts: usize) -> Option<Mesh> {
    let mut rng = Rng::new(((cell.x as u64) << 32) ^ (cell.y as u32 as u64) ^ 0x6A55);
    let corner = cell.as_vec2() * PATCH;
    let middle = on_ground(corner.x + PATCH / 2.0, corner.y + PATCH / 2.0);
    let mut mesh = MeshBuilder::default();
    for _ in 0..tufts {
        let (x, z) = (corner.x + rng.unit() * PATCH, corner.y + rng.unit() * PATCH);
        if let Some((crop, along)) = terrain::crop(x, z) {
            sow_crop(&mut mesh, &mut rng, crop, along, on_ground(x, z) - middle);
            continue;
        }
        let grassy = terrain::grassy(x, z);
        if rng.unit() > grassy || indoors(x, z) {
            continue;
        }
        let cleared = bare.iter().any(|(at, r)| at.distance(Vec2::new(x, z)) < *r);
        let normal = terrain::normal(x, z);
        let base = on_ground(x, z) - middle - Vec3::Y * 0.03;
        let color = terrain::grass_color(x, z);
        for _ in 0..5 {
            let angle = rng.range(0.0, TAU);
            let out = Vec3::new(angle.cos(), 0.0, angle.sin());
            let root = base + out * rng.range(0.0, 0.14);
            let side = Vec3::new(-out.z, 0.0, out.x) * 0.012;
            let tall = rng.range(0.12, 0.46) * (0.5 + grassy * 0.7);
            let tip = root + Vec3::Y * tall + out * tall * rng.range(0.2, 0.8);
            // Some blades have dried out.
            let dry = if rng.unit() < 0.2 { Vec3::new(1.5, 1.1, 0.8) } else { Vec3::ONE };
            let bright = rng.range(0.9, 1.6);
            if cleared {
                continue;
            }
            let a = mesh.vertex(root - side, normal, color * 0.55, Vec2::ZERO);
            let b = mesh.vertex(root + side, normal, color * 0.55, Vec2::ZERO);
            let c = mesh.vertex(tip, normal, color * dry * bright, Vec2::ZERO);
            mesh.triangle(a, b, c);
        }
    }
    (!mesh.is_empty()).then(|| mesh.build_plain())
}

/// A bit of what is grown in a field. Everything but wheat stands in rows.
fn sow_crop(m: &mut MeshBuilder, rng: &mut Rng, crop: Crop, along: Vec2, at: Vec3) {
    let row = |gap: f32, wide: f32| (along.y.rem_euclid(gap) - gap / 2.0).abs() < wide;
    let mut blade = |rng: &mut Rng, root: Vec3, tip: Vec3, wide: f32, low: Vec3, high: Vec3| {
        let side = Vec3::new(rng.range(-1.0, 1.0), 0.0, rng.range(-1.0, 1.0)).normalize_or(Vec3::X);
        let normal = Vec3::new(0.0, 1.0, 0.0);
        let a = m.vertex(root - side * wide, normal, low, Vec2::ZERO);
        let b = m.vertex(root + side * wide, normal, low, Vec2::ZERO);
        let c = m.vertex(tip, normal, high, Vec2::ZERO);
        m.triangle(a, b, c);
    };
    let bright = rng.range(0.8, 1.25);
    match crop {
        Crop::Wheat => {
            for _ in 0..4 {
                let root = at + Vec3::new(rng.range(-0.14, 0.14), -0.03, rng.range(-0.14, 0.14));
                let bend = Vec3::new(rng.range(-0.1, 0.16), rng.range(0.62, 0.92), 0.05);
                let (stalk, ear) = (Vec3::new(0.20, 0.15, 0.05), Vec3::new(0.52, 0.36, 0.11));
                blade(rng, root, root + bend, 0.017, stalk * bright, ear * bright);
            }
        }
        Crop::Lavender if row(1.7, 0.42) => {
            for _ in 0..5 {
                let out = Vec3::new(
                    rng.range(-0.22, 0.22),
                    rng.range(0.34, 0.58),
                    rng.range(-0.22, 0.22),
                );
                let (stalk, flower) = (Vec3::new(0.10, 0.12, 0.07), Vec3::new(0.27, 0.13, 0.46));
                blade(rng, at - Vec3::Y * 0.03, at + out, 0.030, stalk, flower * bright);
            }
        }
        Crop::Vines if row(2.8, 0.30) => {
            for _ in 0..7 {
                let from = at
                    + Vec3::new(rng.range(-0.2, 0.2), rng.range(0.30, 1.35), rng.range(-0.2, 0.2));
                let leaf = Vec3::new(0.095, 0.155, 0.035) * bright * (0.5 + 0.5 * (from.y - at.y));
                let to = from + rng.direction() * 0.24;
                blade(rng, from, to, 0.10, leaf * 0.8, leaf * 1.3);
            }
            if rng.unit() < 0.10 {
                let wood = Vec3::new(0.12, 0.085, 0.055);
                blade(rng, at - Vec3::Y * 0.1, at + Vec3::Y * 1.5, 0.05, wood, wood);
            }
        }
        _ => {}
    }
}

/// Turned so that +Z, the front of every building, faces this way.
pub fn facing(at: Vec2, way: Vec2) -> Transform {
    Transform::from_translation(on_ground(at.x, at.y))
        .with_rotation(Quat::from_rotation_y(way.x.atan2(way.y)))
}

/// The village's homes, relative to its middle. The first is the elder's.
const COTTAGES: [(&str, Vec2); 6] = [
    ("cottage2", Vec2::new(-19.0, -12.0)),
    ("cottage1", Vec2::new(11.0, -16.0)),
    ("cottage3", Vec2::new(23.0, -10.5)),
    ("cottage3", Vec2::new(-21.0, 13.0)),
    ("cottage1", Vec2::new(-5.0, 21.0)),
    ("cottage2", Vec2::new(22.0, 16.0)),
];
const CHURCH: Vec2 = Vec2::new(-3.0, -21.0);
const SMITHY: Vec2 = Vec2::new(9.5, 14.0);
/// Where the village gathers around a fire.
pub const COMMONS: Vec2 = Vec2::new(-6.0, 7.5);

fn in_village(at: Vec2, facing_way: Vec2) -> Transform {
    facing(VILLAGE.center + at, facing_way)
}

pub fn cottage(i: usize) -> (&'static str, Transform) {
    let (model, at) = COTTAGES[i];
    (model, in_village(at, Vec2::new(0.0, 2.0) - at))
}

pub fn church() -> Transform {
    in_village(CHURCH, Vec2::Y)
}

pub fn smithy() -> Transform {
    in_village(SMITHY, Vec2::NEG_Y)
}

pub fn inn(i: usize) -> Transform {
    facing(INNS[i].center, if i == 0 { Vec2::NEG_Y } else { Vec2::Y })
}

pub fn mill(i: usize) -> Transform {
    facing(MILLS[i].center, Vec2::new(-1.0, if i == 0 { 0.7 } else { -0.7 }))
}

pub fn forsaken(i: usize) -> Transform {
    facing(FORSAKEN[i].center, if i == 0 { Vec2::Y } else { Vec2::NEG_Y })
}

pub fn keep() -> Transform {
    facing(CITY.center + Vec2::new(24.0, 0.0), Vec2::NEG_X)
}

pub fn gatehouse() -> Transform {
    facing(CITY.center - Vec2::new(43.0, 0.0), Vec2::NEG_X)
}

pub fn village_stall() -> Transform {
    in_village(Vec2::new(9.0, -6.0), Vec2::new(-0.2, 1.0))
}

/// The landing stage, with its far end over the water.
pub fn jetty() -> Transform {
    let mut at = facing(terrain::shore(Vec2::new(-180.0, 14.0), Vec2::NEG_X), Vec2::NEG_X);
    at.translation.y = 0.35;
    at
}

/// What is left of a ship, on the northern beach of the island.
pub fn wreck() -> Transform {
    let way = Vec2::new(0.62, -0.78);
    let at = terrain::shore(ISLE.center, way) - way * 2.5;
    let lean = Quat::from_rotation_z(-0.10) * Quat::from_rotation_x(0.05);
    let mut at = facing(at, Vec2::new(0.9, 0.5));
    at.rotation *= lean;
    at.translation.y -= 0.12;
    at
}

/// Where merchants sell in the city.
pub fn city_stalls() -> [Transform; 4] {
    [
        (9.0, -7.5, Vec2::Y),
        (9.0, 7.5, Vec2::NEG_Y),
        (-24.0, 16.2, Vec2::NEG_Y),
        (-2.0, -16.2, Vec2::Y),
    ]
    .map(|(x, z, way)| facing(CITY.center + Vec2::new(x, z), way))
}

/// The camp, turned so that +Z faces the way in.
pub fn camp() -> Transform {
    facing(CAMP.center, Vec2::new(-84.0, 34.0) - CAMP.center)
}

pub fn ruin() -> Transform {
    facing(RUIN.center, Vec2::new(-82.0, -26.0) - RUIN.center)
}

/// Houses inside the walls: model, position from the middle of the city, and
/// which way they face.
fn town() -> impl Iterator<Item = (&'static str, Vec2, Vec2)> {
    let street = (0..12).map(|i| {
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let model = ["town1", "town3", "town2", "town1", "town3", "town2"][(i * 5 / 2) % 6];
        (model, Vec2::new(-29.0 + (i / 2) as f32 * 6.3, side * 8.2), Vec2::new(0.0, -side))
    });
    let lanes = (0..10).map(|i| {
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let model = ["town2", "town3", "town1"][(i * 7 / 2) % 3];
        (model, Vec2::new(-20.0 + (i / 2) as f32 * 7.2, side * 24.5), Vec2::new(0.0, -side))
    });
    street.chain(lanes)
}

/// Where every house of the middle is, and how wide and deep. The keep isn't
/// one of them.
pub fn houses() -> Vec<(Transform, Vec2)> {
    let mut all = vec![
        (smithy(), Vec2::new(5.8, 4.8)),
        (church(), Vec2::new(6.4, 10.8)),
        (ruin(), Vec2::splat(7.0)),
    ];
    all.extend((0..COTTAGES.len()).map(|i| (cottage(i).1, Vec2::new(6.4, 6.0))));
    all.extend((0..INNS.len()).map(|i| (inn(i), Vec2::new(9.6, 7.8))));
    all.extend((0..MILLS.len()).map(|i| (mill(i), Vec2::splat(5.0))));
    all.extend((0..FORSAKEN.len()).map(|i| (forsaken(i), Vec2::new(6.0, 5.4))));
    all.extend(town().map(|(_, at, way)| (facing(CITY.center + at, way), Vec2::new(5.8, 7.4))));
    all
}

/// Whether a point is under a roof, where no grass grows.
pub fn indoors(x: f32, z: f32) -> bool {
    let p = Vec3::new(x, 0.0, z);
    let under = |home: Transform, wide: f32, deep: f32| {
        let q = home.rotation.inverse() * (p - home.translation.with_y(0.0));
        q.x.abs() < wide / 2.0 && q.z.abs() < deep / 2.0
    };
    if VILLAGE.contains(p) {
        return (0..COTTAGES.len()).any(|i| under(cottage(i).1, 6.4, 6.0))
            || under(smithy(), 5.8, 4.8)
            || under(church(), 6.4, 10.8);
    }
    INNS.iter().enumerate().any(|(i, s)| s.contains(p) && under(inn(i), 9.6, 7.8))
        || FORSAKEN.iter().enumerate().any(|(i, s)| s.contains(p) && under(forsaken(i), 6.0, 5.4))
        || CITY.contains(p) && under(keep(), 17.0, 19.0)
        || lands::under_roof(x, z)
}

/// Just outside the door of each home in the village.
pub fn doorsteps() -> Vec<Vec3> {
    (0..COTTAGES.len()).map(|i| cottage(i).1 * Vec3::new(0.0, 0.0, 4.4)).collect()
}

pub fn chief_seat() -> Vec3 {
    camp() * Vec3::new(0.0, 0.0, -3.4)
}

pub fn ruin_inside(x: f32, z: f32) -> Vec3 {
    ruin() * Vec3::new(x, 0.0, z)
}

/// `fuel` is how many seconds it burns. It is hidden while there is none.
pub fn fire(
    commands: &mut Commands,
    models: &Models,
    materials: &Materials,
    at: Vec3,
    scale: f32,
    station: Station,
    fuel: f32,
) -> Entity {
    let flames = (
        Flicker(at.x),
        Mesh3d(models.flames.clone()),
        MeshMaterial3d(materials.fire.clone()),
        Transform::from_scale(Vec3::splat(scale)),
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
    );
    commands
        .spawn((
            Name::new("Fire"),
            Workplace(station),
            Fireplace { fuel },
            Transform::from_translation(at),
            Visibility::default(),
            Collider::sphere(0.42),
            CollisionLayers::new(Layer::Item, LayerMask::NONE),
            children![flames],
        ))
        .id()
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

/// The sails of a mill.
#[derive(Component)]
pub struct Sails;

fn turn_sails(mut sails: Query<&mut Transform, With<Sails>>, time: Res<Time>) {
    for mut sail in &mut sails {
        // The wind comes and goes.
        let wind = 0.45 + 0.18 * (time.elapsed_secs() * 0.13).sin();
        sail.rotate_local_z(wind * time.delta_secs());
    }
}

/// What is needed to put up buildings.
pub struct Builder<'a, 'w, 's> {
    pub commands: Commands<'w, 's>,
    pub buildings: &'a Buildings,
    pub models: &'a Models,
    pub materials: &'a Materials,
}

impl Builder<'_, '_, '_> {
    pub fn put(&mut self, model: &str, title: &'static str, at: Transform) -> Entity {
        self.buildings.put(&mut self.commands, self.materials, model, title, at)
    }

    fn fire(&mut self, at: Vec3, scale: f32, station: Station, fuel: f32) {
        fire(&mut self.commands, self.models, self.materials, at, scale, station, fuel);
    }

    /// A fire at one of a building's marked places.
    pub fn hearth(&mut self, model: &str, spot: &str, at: Transform, scale: f32, station: Station) {
        let at = self.buildings.spot(model, spot, at).translation;
        self.fire(at, scale, station, f32::INFINITY);
    }

    /// One that has to be lit, unless someone was here before.
    pub fn cold_hearth(&mut self, model: &str, at: Transform) {
        let at = self.buildings.spot(model, "hearth", at).translation;
        self.fire(at, 0.55, Station::Fire, 0.0);
    }

    pub fn campfire(&mut self, at: Vec3) {
        self.put("fire_pit", "Fire Pit", Transform::from_translation(at));
        self.fire(at + Vec3::Y * 0.08, 1.0, Station::Fire, f32::INFINITY);
    }
}

fn build_village(
    commands: Commands,
    buildings: Res<Buildings>,
    materials: Res<Materials>,
    models: Res<Models>,
) {
    let mut b = Builder { commands, buildings: &buildings, models: &models, materials: &materials };
    let mut rng = Rng::new(31);
    let north = Vec2::NEG_Y;
    for i in 0..COTTAGES.len() {
        let (model, at) = cottage(i);
        b.put(model, if i == 0 { "Elder's House" } else { "Cottage" }, at);
        b.cold_hearth(model, at);
    }
    b.put("church", "Church", church());
    b.put("smithy", "Smithy", smithy());
    b.hearth("smithy", "forge", smithy(), 0.7, Station::Forge);
    b.put("well", "Well", in_village(Vec2::new(2.0, -7.0), Vec2::new(0.4, 1.0)));
    b.put("shrine", "Stone Cross", in_village(Vec2::new(-10.0, -7.0), Vec2::Y));
    b.put("stall", "Stall", village_stall());
    b.put("cart", "Cart", in_village(Vec2::new(-14.5, 5.5), Vec2::new(0.7, 1.0)));
    b.put("cart", "Cart", in_village(Vec2::new(17.0, -3.5), Vec2::new(1.0, 0.2)));
    b.campfire(in_village(COMMONS, north).translation);
    for (angle, r) in [(0.4f32, 1.9), (2.3, 2.0), (4.4, 1.9)] {
        let out = Vec2::from_angle(angle);
        b.put("log_seat", "Log", in_village(COMMONS + out * r, out));
    }
    for (x, z) in [(17.5, 4.5), (20.8, 5.6), (-15.5, -2.5), (-27.0, 4.5)] {
        b.put("hay", "Hay", in_village(Vec2::new(x, z), Vec2::from_angle(x * z)));
    }
    for (x, z) in [
        (14.0, 12.5),
        (14.6, 13.3),
        (-14.6, -8.4),
        (6.8, -17.3),
        (6.2, -16.6),
        (-9.0, 18.0),
        (26.2, 13.4),
        (12.2, -5.6),
    ] {
        b.put("barrel", "Barrel", in_village(Vec2::new(x, z), Vec2::from_angle(x)));
    }
    for (x, z) in
        [(-15.6, -8.0), (15.6, -13.4), (11.0, -3.8), (14.9, 16.5), (-1.0, 18.3), (-16.4, 14.8)]
    {
        let turn = Vec2::from_angle(rng.range(0.0, TAU));
        b.put("crate", "Crate", in_village(Vec2::new(x, z), turn));
    }
    // Woven fences around the outside, open where the road runs through and
    // towards the sea.
    for i in 0..76 {
        let angle = i as f32 / 76.0 * TAU;
        let out = Vec2::from_angle(angle);
        let road = out.y.abs() < 0.17;
        let shore = out.x < -0.5 && out.y > -0.2;
        if !road && !shore && i % 19 != 7 {
            b.put("hurdle", "Fence", in_village(out * 29.5, out));
        }
    }
    b.put("signpost", "Signpost", facing(Vec2::new(-131.0, 7.5), Vec2::new(-0.3, 1.0)));

    // The landing stage, and boats drawn up on the beach.
    let shore = |z: f32| terrain::shore(Vec2::new(-180.0, z), Vec2::NEG_X).x;
    b.put("jetty", "Jetty", jetty());
    for (z, turn, roll) in [(22.0f32, 0.3f32, 0.24), (27.5, -0.2, -0.2), (-3.0, 0.15, 0.26)] {
        let mut boat = facing(Vec2::new(shore(z) + 3.2, z), Vec2::new(-1.0, turn));
        boat.rotation *= Quat::from_rotation_x(0.08) * Quat::from_rotation_z(roll);
        b.put("boat", "Fishing Boat", boat);
    }
}

/// Lights an inn, and puts out what stands in front of it.
pub fn furnish_inn(b: &mut Builder, candle: &Handle<Mesh>, at: Transform) {
    b.hearth("inn", "hearth", at, 0.8, Station::Fire);
    for table in ["table0", "table1"] {
        let top = b.buildings.spot("inn", table, at) * Vec3::new(0.0, 0.0, 0.1);
        b.commands.spawn((
            Name::new("Candle"),
            Flicker(top.x),
            Mesh3d(candle.clone()),
            MeshMaterial3d(b.materials.fire.clone()),
            Transform::from_translation(top).with_scale(Vec3::splat(0.12)),
            NotShadowCaster,
            children![(
                PointLight {
                    color: Color::srgb(1.0, 0.62, 0.30),
                    intensity: 900_000.0,
                    range: 8.0,
                    ..default()
                },
                Transform::from_xyz(0.0, 6.0, 0.0),
            )],
        ));
    }
    for (x, z) in [(3.5, 5.0), (4.2, 5.3), (-3.6, 5.1)] {
        b.put("barrel", "Barrel", at * Transform::from_xyz(x, 0.0, z));
    }
    b.put("cart", "Cart", at * Transform::from_xyz(-7.4, 0.0, 2.0));
    b.put("hay", "Hay", at * Transform::from_xyz(7.6, 0.0, -1.5));
}

fn build_road(
    commands: Commands,
    buildings: Res<Buildings>,
    materials: Res<Materials>,
    models: Res<Models>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let mut b = Builder { commands, buildings: &buildings, models: &models, materials: &materials };
    let candle = meshes.add(meshes::flames());
    for i in 0..2 {
        let at = inn(i);
        b.put("inn", ["The Forest Inn", "The Meadow Inn"][i], at);
        furnish_inn(&mut b, &candle, at);

        let at = mill(i);
        b.put("mill", "Windmill", at);
        let sails = b.put("sails", "Sails", buildings.spot("mill", "sails", at));
        b.commands.entity(sails).insert(Sails);

        b.put("abandoned", "Forsaken House", forsaken(i));
        b.cold_hearth("abandoned", forsaken(i));
    }
    b.put("shrine", "Stone Cross", facing(Vec2::new(-38.0, -13.5), Vec2::Y));
    b.put("signpost", "Signpost", facing(Vec2::new(-88.0, 7.0), Vec2::new(0.4, 1.0)));
    b.put("signpost", "Signpost", facing(Vec2::new(72.0, 5.5), Vec2::new(0.0, 1.0)));
}

fn build_outposts(
    commands: Commands,
    buildings: Res<Buildings>,
    materials: Res<Materials>,
    models: Res<Models>,
) {
    let mut b = Builder { commands, buildings: &buildings, models: &models, materials: &materials };
    b.put("ruin", "Old Chapel", ruin());
    b.campfire(buildings.spot("ruin", "fire", ruin()).translation);

    b.put("wreck", "Wreck", wreck());
    for (x, z, model) in [(3.4, -2.2, "barrel"), (-3.6, 1.4, "crate"), (4.3, 3.1, "barrel")] {
        let at = wreck() * Vec3::new(x, 0.0, z);
        b.put(model, "Flotsam", facing(at.xz(), Vec2::new(z, x)));
    }

    let camp = camp();
    b.campfire(camp.translation);
    for angle in [-2.0f32, -PI, 2.0] {
        // Tents open towards the fire.
        let at = Vec3::new(angle.sin(), 0.0, angle.cos()) * 6.6;
        let turn = Quat::from_rotation_y(angle + PI);
        b.put("tent", "Tent", camp * Transform::from_translation(at).with_rotation(turn));
    }
    for i in 2..17 {
        let angle = i as f32 / 18.0 * TAU;
        let at = Vec3::new(angle.sin(), 0.0, angle.cos()) * 11.4;
        let turn = Quat::from_rotation_y(angle);
        b.put("stakes", "Palisade", camp * Transform::from_translation(at).with_rotation(turn));
    }
    for (x, z) in [(3.1, 3.4), (3.9, 3.0)] {
        b.put("barrel", "Barrel", camp * Transform::from_xyz(x, 0.0, z));
    }
    b.put("crate", "Crate", camp * Transform::from_xyz(-4.4, 0.0, 3.0));
    let seat = Transform::from_xyz(-2.1, 0.0, 0.3).with_rotation(Quat::from_rotation_y(1.5));
    b.put("log_seat", "Log", camp * seat);
}

fn build_city(
    commands: Commands,
    buildings: Res<Buildings>,
    materials: Res<Materials>,
    models: Res<Models>,
) {
    let mut b = Builder { commands, buildings: &buildings, models: &models, materials: &materials };
    b.put("gatehouse", "City Gate", gatehouse());
    // The wall runs from one side of the gate round to the other.
    const LENGTHS: usize = 26;
    let start = PI + 0.165;
    let each = (TAU - 0.33) / LENGTHS as f32;
    for i in 0..LENGTHS {
        let out = Vec2::from_angle(start + (i as f32 + 0.5) * each);
        let mut at = facing(CITY.center + out * 42.7, out);
        at.scale.x = 43.0 * 2.0 * (each / 2.0).tan() / 10.0;
        b.put("city_wall", "City Wall", at);
        if i % 4 == 3 && i + 1 < LENGTHS {
            let out = Vec2::from_angle(start + (i + 1) as f32 * each);
            b.put("tower", "Tower", facing(CITY.center + out * 43.0, out));
        }
    }
    for (model, at, way) in town() {
        b.put(model, "Town House", facing(CITY.center + at, way));
    }
    let keep = keep();
    b.put("keep", "The King's Keep", keep);
    for spot in ["fire0", "fire1"] {
        b.hearth("keep", spot, keep, 0.75, Station::Fire);
    }
    let square = |x: f32, z: f32, way: Vec2| facing(CITY.center + Vec2::new(x, z), way);
    b.put("shrine", "Stone Cross", square(9.5, 0.0, Vec2::NEG_X));
    b.put("well", "Well", square(8.5, 13.5, Vec2::X));
    for at in city_stalls() {
        b.put("stall", "Stall", at);
    }
    for (x, z) in [(-36.5, 6.5), (-36.0, 7.4), (8.0, -14.0), (13.0, 15.0), (12.3, 15.4)] {
        b.put("barrel", "Barrel", square(x, z, Vec2::X));
    }
    for (x, z) in [(-35.4, 6.3), (12.5, -13.5), (6.0, 15.5)] {
        b.put("crate", "Crate", square(x, z, Vec2::new(1.0, x)));
    }
    b.put("cart", "Cart", square(-34.0, -8.0, Vec2::new(0.3, 1.0)));
    b.put("hay", "Hay", square(-31.0, 17.5, Vec2::X));
}

/// Fills tables, shelves and chests.
fn stock_places(
    mut commands: Commands,
    models: Res<ItemModels>,
    materials: Res<Materials>,
    buildings: Res<Buildings>,
    mut story: ResMut<Story>,
) {
    let mut items = Vec::new();
    let household = Some(Owned::Household);
    let mut lay = |rng: &mut Rng, model, spot, at, things: &[Item], owner| {
        let top = buildings.spot(model, spot, at);
        for (i, z) in [-0.45, -0.1, 0.35].into_iter().enumerate() {
            let item = if things.len() == 3 { things[i] } else { things[rng.index(things.len())] };
            let at = Transform::from_translation(top * Vec3::new(rng.range(-0.12, 0.12), 0.0, z));
            items.push((item, at, owner));
        }
    };
    let supper =
        [Item::Mug, Item::Bread, Item::Apple, Item::Pot, Item::Stew, Item::Mug, Item::Coin];
    let rng = &mut story.rng;
    for i in 0..COTTAGES.len() {
        let (model, at) = cottage(i);
        lay(rng, model, "table", at, &supper, household);
    }
    for i in 0..2 {
        for spot in ["table0", "table1", "counter"] {
            lay(rng, "inn", spot, inn(i), &supper, household);
        }
        lay(
            rng,
            "abandoned",
            "table",
            forsaken(i),
            &[Item::Mug, Item::Pot, Item::Mushroom, Item::Coin],
            None,
        );
    }
    for spot in ["table0", "table1"] {
        lay(rng, "keep", spot, keep(), &supper, household);
    }
    lay(
        rng,
        "smithy",
        "table",
        smithy(),
        &[Item::IronIngot, Item::Arrow, Item::IronOre],
        Some(Owned::Smith),
    );
    // Arms on the smith's rack and stand, and books in the church.
    let mut set = |item, model, spot, at, offset, turn, owner| {
        let place = buildings.spot(model, spot, at);
        items.push((
            item,
            place * Transform::from_translation(offset).with_rotation(turn),
            Some(owner),
        ));
    };
    let lean = Quat::from_rotation_x(-0.12);
    for (i, item) in [Item::IronSword, Item::Spear, Item::Bow, Item::Axe].into_iter().enumerate() {
        let along = Vec3::new(0.0, 0.0, i as f32 * 0.24 - 0.36);
        let lift = if matches!(item, Item::Spear | Item::Bow) { 0.02 } else { 0.0 };
        let along = along + Vec3::Y * lift;
        set(item, "smithy", "rack", smithy(), along, lean, Owned::Smith);
    }
    let flat = Quat::IDENTITY;
    set(Item::Gambeson, "smithy", "armour", smithy(), Vec3::NEG_Y * 0.36, flat, Owned::Smith);
    let aside = Vec3::new(0.0, 0.42, 0.0);
    set(Item::IronHelm, "smithy", "armour", smithy(), aside, flat, Owned::Smith);
    let [fire, poison, holy] =
        School::THROWN.map(|school| Spell::roll(rng, Some(school), Grade::Worn));
    // The one that everybody comes for.
    set(Item::Book(story.heal), "church", "lectern", church(), Vec3::ZERO, flat, Owned::Church);
    for (spell, x) in [(poison, -0.6), (fire, 0.0), (holy, 0.6)] {
        let turn = Quat::from_rotation_y(x * 0.6);
        let at = Vec3::new(x, 0.0, 0.05);
        set(Item::Book(spell), "church", "altar", church(), at, turn, Owned::Church);
    }
    for (item, at, owner) in items {
        let count = if item == Item::Arrow { 12 } else { 1 };
        let item = spawn_item(&mut commands, &models, item, count, at);
        if let Some(owner) = owner {
            commands.entity(item).insert(owner);
        }
    }

    // The chest behind the chief holds what they took from the village.
    let relic = story.relic;
    let gold = 40 + story.rng.index(50) as u32;
    let old = [(Item::Dagger, 1), (Item::IronIngot, 2), (Item::Bandage, 3)][story.rng.index(3)];
    let best = treasure(&mut story.rng, 0.9);
    let some = treasure(&mut story.rng, 0.4);
    let camp_chest =
        camp() * Transform::from_xyz(1.9, 0.0, -4.6).with_rotation(Quat::from_rotation_y(-0.3));
    let old_chest = buildings.spot("ruin", "chest", ruin());
    let chests = [
        ("Bandits' Chest", camp_chest, [vec![(relic, 1), (Item::Coin, gold)], best].concat()),
        ("Old Chest", old_chest, [vec![old], some].concat()),
    ];
    for (name, at, things) in chests {
        let chest = buildings.put(&mut commands, &materials, "chest", name, at);
        commands.entity(chest).insert((Life, Loot(things)));
    }
}
