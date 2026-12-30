//! Portals: one is open somewhere in the main world from the start. Every ten
//! minutes it closes, and another opens elsewhere.
//! Behind it is a smaller world that nobody has seen before and nobody will see
//! again. At its far end stand a chest and the way back. What such a world is
//! like is worked out in `realm.rs`.

use crate::{
    Layer, Life, Screen,
    buildings::Buildings,
    interact::{Choppable, InteractSystems, Loot, Mineable, Target},
    meshes::MeshBuilder,
    npc::{Mind, Npc, Side, Spawner},
    places::Places,
    player::{Controls, Notices, Player},
    realm::{self, BEYOND, CENTER, Colors, HALF, Realm},
    story::{Story, describe_place},
    terrain::{self, Rng, on_ground},
    textures::Materials,
    world::{Meadow, WorldReset},
};
use avian3d::{math::*, prelude::*};
use bevy::{
    camera::visibility::RenderLayers,
    ecs::{entity_disabling::Disabled, query::Allow, system::SystemParam},
    light::{
        Atmosphere, NotShadowCaster, NotShadowReceiver, SunDisk,
        atmosphere::{Falloff, PhaseFunction, ScatteringMedium, ScatteringTerm},
    },
    mesh::skinning::SkinnedMeshInverseBindposes,
    prelude::*,
};
use std::{f32::consts::TAU, sync::Arc};

pub fn plugin(app: &mut App) {
    app.init_resource::<Passage>()
        .add_systems(OnEnter(Screen::Menu), forget.after(WorldReset))
        .add_systems(OnEnter(Screen::Playing), |mut passage: ResMut<Passage>, story: Res<Story>| {
            let rng = story.rng.fork(0x90A1);
            *passage = Passage { heavens: passage.heavens.take(), rng, ..default() };
        })
        .add_systems(
            Update,
            (open, touch, travel).chain().after(InteractSystems).run_if(in_state(Screen::Playing)),
        )
        .add_systems(Update, (glimmer, hover));
}

/// Every so many seconds the open one closes, and another opens elsewhere.
const EVERY: f32 = 600.0;
/// How far from the last one that is, at least.
const APART: f32 = 120.0;
/// Friends this near come along.
const TOGETHER: f32 = 40.0;
/// Seconds it takes until everything is dark, stays so, and is light again.
const FADE: [f32; 3] = [0.5, 0.45, 0.8];
/// The group of everyone who lives behind a portal. Belongs to no place.
const DWELLERS: u32 = 900_000;
/// What the camera doesn't draw while the player is elsewhere.
const UNSEEN: usize = 7;

/// A way into another world, or back out of it.
#[derive(Component)]
pub struct Portal {
    /// What decides about the world behind it. Nothing for the way back.
    pub seed: Option<u64>,
    /// Seconds since it began to open, and since it began to close.
    age: f32,
    closing: Option<f32>,
}

/// Turns inside a portal.
#[derive(Component)]
struct Swirl(f32);

/// Hangs in the air.
#[derive(Component)]
struct Hover {
    at: Vec3,
    far: f32,
    phase: f32,
}

/// Where the player is, if not in the main world.
pub struct Visit {
    pub name: String,
    pub end: Vec3,
    /// Where they stepped through, and which way they looked.
    pub back: Vec3,
    yaw: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Into(u64),
    Back,
}

/// How the main world is lit, for when somebody comes back.
struct Heavens {
    medium: Handle<ScatteringMedium>,
    planet: GlobalTransform,
    sun: (Color, f32, Transform),
    around: EnvironmentMapLight,
}

#[derive(Resource)]
pub struct Passage {
    /// Seconds until the next one opens, and the open one closes.
    pub wait: f32,
    rng: Rng,
    /// Set to have one with this world behind it open at once.
    pub force: Option<u64>,
    pub inside: Option<Visit>,
    going: Option<(Way, f32, bool)>,
    heavens: Option<Heavens>,
}

impl Default for Passage {
    fn default() -> Self {
        Self {
            // The first one is there right away.
            wait: 0.0,
            rng: Rng::new(0),
            force: None,
            inside: None,
            going: None,
            heavens: None,
        }
    }
}

impl Passage {
    /// How little can be seen on the way through, 0..1.
    pub fn dark(&self) -> f32 {
        let Some((_, t, _)) = self.going else { return 0.0 };
        let [out, hold, back] = FADE;
        if t < out { t / out } else { 1.0 - ((t - out - hold) / back).clamp(0.0, 1.0) }
    }
}

/// Somewhere dry, open and level, all over the main world.
fn find_spot(rng: &mut Rng, away: Vec2, good: impl Fn(Vec2) -> bool) -> Option<Vec3> {
    (0..4000).find_map(|_| {
        let p = Vec2::new(rng.range(-490.0, 370.0), rng.range(-370.0, 370.0));
        let level = terrain::height(p.x, p.y);
        let flat = (0..8).all(|i| {
            let q = p + Vec2::from_angle(i as f32 * TAU / 8.0) * 2.2;
            (terrain::height(q.x, q.y) - level).abs() < 0.45
        });
        let (middle, half, bog) = terrain::BOG;
        let wet = level < 0.8 || ((p - middle) / half).length() < 1.4 && level < bog + 0.5;
        (terrain::inside(p, 14.0)
            && p.distance(away) > 45.0
            && !wet
            && flat
            && !terrain::on_ice(p.x, p.y)
            && terrain::built(p.x, p.y) == 0.0
            && terrain::crop(p.x, p.y).is_none()
            && good(p))
        .then(|| on_ground(p.x, p.y))
    })
}

/// Closes the portal when its time is up, and opens another one elsewhere.
#[allow(clippy::type_complexity)]
fn open(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    materials: Res<Materials>,
    mut passage: ResMut<Passage>,
    mut portals: Query<(&mut Portal, &Transform)>,
    mut notices: ResMut<Notices>,
    controls: Res<Controls>,
    player: Single<&Transform, With<Player>>,
    trees: Query<&Transform, (Or<(With<Choppable>, With<Mineable>)>, Allow<Disabled>)>,
    places: Res<Places>,
    time: Res<Time>,
) {
    if controls.active() {
        passage.wait -= time.delta_secs();
    }
    // Time goes on in the main world, but nobody would see it there.
    if !controls.active() || passage.inside.is_some() || passage.going.is_some() {
        return;
    }
    let me = player.translation;
    if passage.wait > 0.0 && passage.force.is_none() {
        return;
    }
    let mut last = None;
    for (mut portal, at) in &mut portals {
        last = Some(at.translation.xz());
        portal.closing.get_or_insert(0.0);
    }
    let good = |p: Vec2| {
        last.is_none_or(|last| last.distance(p) > APART)
            && places.all.iter().all(|place| place.at.xz().distance(p) > 15.0)
            && trees.iter().all(|t| t.translation.xz().distance_squared(p) > 6.5)
    };
    let Some(at) = find_spot(&mut passage.rng, me.xz(), good) else { return };
    let fresh = passage.rng.index(1 << 24) as u64;
    let seed = passage.force.take().unwrap_or(fresh);
    let yaw = passage.rng.range(0.0, TAU);
    let gate = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw));
    raise(&mut commands, &mut meshes, &materials, gate, Some(seed), Colors::new(seed));
    passage.wait = EVERY;
    notices.push(format!("A portal has opened, {}", describe_place(at)));
}

/// Builds a portal on the ground, open towards +Z.
fn raise(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &Materials,
    at: Transform,
    seed: Option<u64>,
    colors: Colors,
) -> Entity {
    let (wide, tall) = (1.15, 1.6);
    let middle = Vec3::Y * 1.75;
    let mut rng = Rng::new(seed.unwrap_or(5) ^ 0x51AB);
    // Light that winds inwards. The second one turns the other way.
    let mut swirl = |arms: f32, share: f32| {
        let mut m = MeshBuilder::default();
        const RINGS: u32 = 14;
        const SIDES: u32 = 48;
        for i in 0..=RINGS {
            let r = i as f32 / RINGS as f32;
            for j in 0..=SIDES {
                let a = j as f32 / SIDES as f32 * TAU;
                let wave = ((a * arms + r * 7.0).sin() * 0.5 + 0.5).powi(3);
                let color = colors.glow.lerp(colors.spark, r) * (0.10 + wave) * share;
                let color = color * (0.35 + 0.9 * r * r);
                m.vertex(Vec3::new(a.cos() * r, a.sin() * r, 0.0), Vec3::Z, color, Vec2::ZERO);
            }
        }
        for i in 0..RINGS {
            for j in 0..SIDES {
                let k = i * (SIDES + 1) + j;
                m.triangle(k, k + SIDES + 1, k + 1);
                m.triangle(k + 1, k + SIDES + 1, k + SIDES + 2);
            }
        }
        meshes.add(m.build_plain())
    };
    let swirls = [swirl(3.0, 0.75), swirl(5.0, 0.35)];
    // Splinters of stone around the edge, which something has pulled there.
    let (mut frame, mut rim) = (MeshBuilder::default(), MeshBuilder::default());
    let edge = |a: f32, r: f32| Vec3::new(a.cos() * wide, a.sin() * tall, 0.0) * r;
    for i in 0..22 {
        let a = i as f32 / 22.0 * TAU + rng.range(-0.08, 0.08);
        let turn = Quat::from_rotation_z(a) * Quat::from_axis_angle(rng.direction(), 0.5);
        let size = Vec3::new(rng.range(0.10, 0.26), rng.range(0.16, 0.38), rng.range(0.12, 0.28));
        frame.block(edge(a, rng.range(1.08, 1.20)), size, turn, colors.rock * rng.range(0.8, 1.6));
    }
    let hoop: Vec<Vec3> = (0..=40).map(|i| edge(i as f32 / 40.0 * TAU, 1.0)).collect();
    rim.limb(&hoop, &[0.045; 41], 6, colors.glow * 1.2);
    // Seen from everywhere, when nothing is in between.
    let mut beam = MeshBuilder::default();
    let heights = [2.8, 7.0, 30.0, 75.0, 130.0];
    // Several inside each other, so that it has no hard edge.
    for shell in 0..6u32 {
        let r = 0.12 + shell as f32 * 0.16;
        for (i, y) in heights.into_iter().enumerate() {
            for j in 0..=12 {
                let out = Vec2::from_angle(j as f32 / 12.0 * TAU);
                let color = colors.glow * [0.0, 0.055, 0.045, 0.02, 0.0][i];
                let normal = Vec3::new(out.x, 0.0, out.y);
                beam.vertex(normal * r + Vec3::Y * y, normal, color, Vec2::ZERO);
            }
        }
        for i in 0..4 {
            for j in 0..12 {
                let k = shell * 65 + i * 13 + j;
                beam.triangle(k, k + 13, k + 1);
                beam.triangle(k + 1, k + 13, k + 14);
            }
        }
    }
    let glow = Color::linear_rgb(colors.glow.x / 1.5, colors.glow.y / 1.5, colors.glow.z / 1.5);
    let root = commands
        .spawn((
            Life,
            Name::new("Portal"),
            Portal { seed, age: 0.0, closing: None },
            at.with_scale(Vec3::splat(0.01)),
            Visibility::default(),
        ))
        .id();
    commands.entity(root).with_children(|parts| {
        for (i, swirl) in swirls.into_iter().enumerate() {
            let place = Transform::from_translation(middle + Vec3::Z * (0.03 * i as f32 - 0.015))
                .with_scale(Vec3::new(wide, tall, 1.0));
            // Stretched after it has turned, or it would wobble.
            parts.spawn((place, Visibility::default())).with_children(|oval| {
                oval.spawn((
                    Swirl([0.7, -1.1][i]),
                    Mesh3d(swirl),
                    MeshMaterial3d(if i == 0 { &materials.light } else { &materials.haze }.clone()),
                    Transform::default(),
                    NotShadowCaster,
                ));
            });
        }
        parts.spawn((
            Mesh3d(meshes.add(frame.build())),
            MeshMaterial3d(materials.alien.clone()),
            Transform::from_translation(middle),
        ));
        parts.spawn((
            Mesh3d(meshes.add(rim.build_plain())),
            MeshMaterial3d(materials.light.clone()),
            Transform::from_translation(middle),
            NotShadowCaster,
        ));
        parts.spawn((
            Mesh3d(meshes.add(beam.build_plain())),
            MeshMaterial3d(materials.haze.clone()),
            Transform::default(),
            NotShadowCaster,
        ));
        parts.spawn((
            PointLight { color: glow, intensity: 1_500_000.0, range: 18.0, ..default() },
            Transform::from_translation(middle + Vec3::Z * 0.8),
        ));
    });
    root
}

/// Portals open and close by growing and shrinking, and never stand still.
fn glimmer(
    mut commands: Commands,
    mut portals: Query<(Entity, &mut Portal, &mut Transform), Without<Swirl>>,
    mut swirls: Query<(&Swirl, &mut Transform)>,
    time: Res<Time>,
) {
    let dt = time.delta_secs();
    for (swirl, mut at) in &mut swirls {
        at.rotate_z(swirl.0 * dt);
    }
    for (entity, mut portal, mut at) in &mut portals {
        portal.age += dt;
        let open = terrain::smoothstep(0.0, 1.2, portal.age);
        let mut size = open;
        if let Some(closing) = &mut portal.closing {
            *closing += dt;
            size *= 1.0 - terrain::smoothstep(0.0, 1.6, *closing);
            if *closing > 1.6 {
                commands.entity(entity).despawn();
                continue;
            }
        }
        let scale = Vec3::splat(size.max(0.01));
        if at.scale != scale {
            at.scale = scale;
        }
        // Once it is open, it can be stepped through.
        if portal.age > 1.2 && portal.age - dt <= 1.2 {
            commands.entity(entity).insert((
                Collider::compound(vec![(
                    RVector::new(0.0, 1.75, 0.0),
                    Quat::IDENTITY,
                    Collider::cuboid(2.3, 3.3, 0.3),
                )]),
                CollisionLayers::new(Layer::Item, LayerMask::NONE),
            ));
        }
    }
}

fn hover(mut things: Query<(&Hover, &mut Transform)>, time: Res<Time>) {
    let t = time.elapsed_secs();
    for (hover, mut at) in &mut things {
        at.translation = hover.at + Vec3::Y * (t * 0.35 + hover.phase).sin() * hover.far;
    }
}

fn touch(
    keys: Res<ButtonInput<KeyCode>>,
    controls: Res<Controls>,
    target: Res<Target>,
    portals: Query<&Portal>,
    mut passage: ResMut<Passage>,
) {
    if passage.going.is_some() || !controls.active() || !keys.just_pressed(KeyCode::KeyE) {
        return;
    }
    if let Some(portal) = target.0.and_then(|t| portals.get(t).ok())
        && portal.closing.is_none()
    {
        passage.going = Some((portal.seed.map_or(Way::Back, Way::Into), 0.0, false));
    }
}

/// Everything that the sky and the light are made of.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
struct Sky<'w, 's> {
    air: Single<'w, 's, (&'static mut Atmosphere, &'static mut GlobalTransform)>,
    media: ResMut<'w, Assets<ScatteringMedium>>,
    sun: Single<
        'w,
        's,
        (&'static mut DirectionalLight, &'static mut Transform),
        (With<SunDisk>, Without<Player>, Without<Npc>),
    >,
    around: Single<'w, 's, &'static mut EnvironmentMapLight, With<Camera3d>>,
    images: ResMut<'w, Assets<Image>>,
}

impl Sky<'_, '_> {
    fn now(&self) -> Heavens {
        let (light, sun) = &*self.sun;
        Heavens {
            medium: self.air.0.medium.clone(),
            planet: *self.air.1,
            sun: (light.color, light.illuminance, **sun),
            around: self.around.clone(),
        }
    }

    fn restore(&mut self, old: Heavens) {
        self.air.0.medium = old.medium;
        *self.air.1 = old.planet;
        let (light, sun) = &mut *self.sun;
        (light.color, light.illuminance, **sun) = old.sun;
        **self.around = old.around;
    }

    /// Paints it anew for a world behind a portal.
    fn change(&mut self, realm: &Realm, old: &Heavens) {
        let c = &realm.colors;
        let mut rng = Rng::new(realm.seed).fork(6);
        let thick = rng.range(0.7, 1.7);
        let medium = ScatteringMedium::new(
            256,
            256,
            [
                ScatteringTerm {
                    absorption: Vec3::ZERO,
                    scattering: c.sky * 17e-6 * thick,
                    falloff: Falloff::Exponential { scale: 8.0 / 60.0 },
                    phase: PhaseFunction::Rayleigh,
                },
                ScatteringTerm {
                    absorption: Vec3::splat(3.0e-6),
                    scattering: (c.sky * 0.4 + 0.6) * rng.range(0.3e-6, 2.2e-6),
                    falloff: Falloff::Exponential { scale: 1.2 / 60.0 },
                    phase: PhaseFunction::Mie { asymmetry: 0.7 },
                },
            ],
        );
        self.air.0.medium = self.media.add(medium);
        *self.air.1 =
            GlobalTransform::from_translation(Vec3::new(CENTER.x, 0.0, CENTER.y)) * old.planet;
        // Some of them never see more than dusk.
        let dim = rng.range(0.55, 1.0);
        let (light, sun) = &mut *self.sun;
        light.color = Color::linear_rgb(c.sun.x, c.sun.y, c.sun.z);
        light.illuminance = old.sun.1 * dim;
        let turn = Vec2::from_angle(rng.range(0.0, TAU));
        let high = rng.range(0.35, 1.3);
        **sun = Transform::from_xyz(turn.x, high, turn.y).looking_at(Vec3::ZERO, Vec3::Y);
        let shade = |color: Vec3| Color::linear_rgb(color.x, color.y, color.z);
        // Not as colourful as the sky is, or nothing else could be told apart.
        let above = c.sky * 0.22 + 0.42;
        let below = c.ground * 0.9 + 0.12;
        **self.around = EnvironmentMapLight {
            intensity: old.around.intensity * (0.45 + 0.75 * dim),
            ..EnvironmentMapLight::hemispherical_gradient(
                &mut self.images,
                shade(above),
                shade(above * 0.8 + 0.12),
                shade(below),
            )
        };
    }
}

/// What it takes to make a world.
#[derive(SystemParam)]
struct Loom<'w, 's> {
    commands: Commands<'w, 's>,
    meshes: ResMut<'w, Assets<Mesh>>,
    binds: ResMut<'w, Assets<SkinnedMeshInverseBindposes>>,
    standard: ResMut<'w, Assets<StandardMaterial>>,
    materials: Res<'w, Materials>,
    buildings: Res<'w, Buildings>,
    story: ResMut<'w, Story>,
    meadow: ResMut<'w, Meadow>,
}

impl Loom<'_, '_> {
    /// Everything in it, from one end to the other. `terrain.rs` has to know
    /// about it already.
    fn weave(&mut self, realm: &Realm) {
        let mut rng = Rng::new(realm.seed).fork(7);
        self.lay_ground(realm, &mut rng);
        self.plant(realm, &mut rng);
        self.furnish(realm);
        self.settle(realm, &mut rng);
    }

    fn lay_ground(&mut self, realm: &Realm, rng: &mut Rng) {
        let low = CENTER - HALF as f32;
        let row = HALF as u32 * 2 + 1;
        let quads = |cols: u32, row: u32| {
            (0..cols).flat_map(move |j| {
                (0..cols).flat_map(move |i| {
                    let a = j * row + i;
                    [[a, a + row, a + 1], [a + 1, a + row, a + row + 1]]
                })
            })
        };
        let points = (0..row * row).map(|i| {
            let p = low + Vec2::new((i % row) as f32, (i / row) as f32);
            on_ground(p.x, p.y).real()
        });
        self.commands.spawn((
            Life,
            Name::new("Strange Ground"),
            Transform::from_xyz(CENTER.x, 0.0, CENTER.y),
            Visibility::default(),
            RigidBody::Static,
            Collider::trimesh(
                points.map(|p| p - Vec3::new(CENTER.x, 0.0, CENTER.y).real()).collect(),
                quads(row - 1, row).collect(),
            ),
        ));
        let mut earth = self.standard.get(&self.materials.alien).unwrap().clone();
        earth.perceptual_roughness = rng.range(0.55, 0.95);
        let earth = self.standard.add(earth);
        const PIECE: u32 = 32;
        for piece in 0..(row - 1).pow(2) / PIECE.pow(2) {
            let across = (row - 1) / PIECE;
            let from = low + Vec2::new((piece % across) as f32, (piece / across) as f32) * 32.0;
            let mut mesh = MeshBuilder::default();
            for i in 0..(PIECE + 1).pow(2) {
                let off = Vec2::new((i % (PIECE + 1)) as f32, (i / (PIECE + 1)) as f32);
                let p = from + off;
                let at = on_ground(p.x, p.y) - Vec3::new(from.x, 0.0, from.y);
                let color = realm.paint(p.x, p.y);
                mesh.vertex(at, terrain::normal(p.x, p.y), color, off / 4.0);
            }
            for [a, b, c] in quads(PIECE, PIECE + 1) {
                mesh.triangle(a, b, c);
            }
            self.commands.spawn((
                Life,
                Name::new("Strange Ground"),
                Mesh3d(self.meshes.add(mesh.build())),
                MeshMaterial3d(earth.clone()),
                Transform::from_xyz(from.x, 0.0, from.y),
            ));
        }
        if realm.flooded {
            let c = realm.colors.water;
            let shines = rng.unit() < 0.4;
            let water = self.standard.add(StandardMaterial {
                base_color: Color::linear_rgba(c.x, c.y, c.z, 0.86),
                emissive: if shines { (realm.colors.glow * 0.12).into_linear() } else { default() },
                perceptual_roughness: 0.09,
                reflectance: 0.5,
                alpha_mode: AlphaMode::Blend,
                ..default()
            });
            self.commands.spawn((
                Life,
                Name::new("Strange Sea"),
                Mesh3d(self.meshes.add(Plane3d::new(Vec3::Y, Vec2::splat(6000.0)))),
                MeshMaterial3d(water),
                Transform::from_xyz(CENTER.x, 0.0, CENTER.y),
                NotShadowCaster,
                NotShadowReceiver,
            ));
        }
    }

    /// Something made of stone or flesh, and what glows on it.
    fn grow(&mut self, shape: &[Option<Handle<Mesh>>; 2], at: Transform) -> Entity {
        let root = self.commands.spawn((Life, Name::new("Growth"), at, Visibility::default())).id();
        let [solid, glow] = shape;
        if let Some(solid) = solid {
            let look = (Mesh3d(solid.clone()), MeshMaterial3d(self.materials.alien.clone()));
            self.commands.entity(root).insert(look);
        }
        if let Some(glow) = glow {
            self.commands.spawn((
                Mesh3d(glow.clone()),
                MeshMaterial3d(self.materials.light.clone()),
                Transform::default(),
                NotShadowCaster,
                ChildOf(root),
            ));
        }
        root
    }

    fn mesh(&mut self, solid: MeshBuilder, glow: MeshBuilder) -> [Option<Handle<Mesh>>; 2] {
        [
            (!solid.is_empty()).then(|| self.meshes.add(solid.build())),
            (!glow.is_empty()).then(|| self.meshes.add(glow.build_plain())),
        ]
    }

    fn plant(&mut self, realm: &Realm, rng: &mut Rng) {
        let flora = realm.flora();
        for i in 0..9 {
            let kind = &flora[rng.index(3)];
            let on_top = &kind[rng.index(kind.len())];
            let islet = realm.islet(rng, on_top);
            let shape = self.mesh(islet.solid, islet.glow);
            let out = Vec2::from_angle(i as f32 * 2.4 + rng.unit()) * rng.range(25.0, 150.0);
            let p = CENTER + out;
            let at = Vec3::new(p.x, rng.range(26.0, 62.0), p.y);
            let entity = self.grow(&shape, Transform::from_translation(at));
            let phase = rng.range(0.0, TAU);
            self.commands.entity(entity).insert(Hover { at, far: 0.8, phase });
        }
        let trunks: Vec<Vec<_>> =
            flora.iter().map(|kind| kind.iter().map(|g| g.trunk).collect()).collect();
        let shapes: Vec<Vec<_>> = flora
            .into_iter()
            .map(|kind| kind.into_iter().map(|g| self.mesh(g.solid, g.glow)).collect())
            .collect();
        let salt = rng.index(1 << 20) as u32;
        // Big ones first, and then many small ones in between.
        for (spacing, kinds, clear) in [(8.6, 0..3, 4.2), (4.3, 3..5, 1.9)] {
            let count = (2.0 * realm::WALK / spacing) as i32;
            for i in 0..count * count {
                let cell = Vec2::new((i % count) as f32, (i / count) as f32) + 0.5;
                let shift = Vec2::new(rng.range(-0.45, 0.45), rng.range(-0.45, 0.45));
                let p = CENTER + (cell + shift) * spacing - realm::WALK;
                // Each kind keeps to its own parts of the land.
                let kind = kinds.start
                    + (terrain::fbm(p / 26.0, salt) * 7.0 + rng.range(0.0, 0.8)) as usize
                        % kinds.len();
                let which = rng.index(3);
                let (turn, scale) = (rng.range(0.0, TAU), rng.range(0.7, 1.35));
                let there = terrain::fbm(p / 15.0, salt + 5) + rng.range(-0.2, 0.2) > 0.46;
                let spot = realm.spot(p.x, p.y);
                let fits = spot.height > if realm.flooded { 0.25 } else { -9.0 }
                    && spot.rock < 0.6
                    && p.distance(CENTER) < realm::WALK - 2.0
                    && p.distance(realm.start().xz()) > 6.0
                    && p.distance(realm.end().xz()) > 13.0;
                if !there || !fits || realm.off_path(p) < clear {
                    continue;
                }
                let at = Transform::from_translation(realm.on_ground(p))
                    .with_rotation(Quat::from_rotation_y(turn))
                    .with_scale(Vec3::splat(scale));
                let entity = self.grow(&shapes[kind][which], at);
                if let Some((r, h)) = trunks[kind][which] {
                    let post = Collider::capsule_endpoints(r, Vec3::ZERO, Vec3::Y * h.max(1.0));
                    self.commands.entity(entity).insert((RigidBody::Static, post));
                }
            }
        }
        // Lights that drift about.
        let mut mote = MeshBuilder::default();
        mote.ellipsoid(Vec3::ZERO, Vec3::splat(0.045), realm.colors.spark);
        let mote = self.mesh(default(), mote);
        for _ in 0..110 {
            let along = realm.path[rng.index(realm.path.len())].xz();
            let p = along + Vec2::from_angle(rng.range(0.0, TAU)) * rng.range(1.5, 16.0);
            let at = realm.on_ground(p).max(Vec3::new(f32::MIN, 0.0, f32::MIN));
            let at = at + Vec3::Y * rng.range(0.7, 4.0);
            let entity = self.grow(&mote, Transform::from_translation(at));
            let phase = rng.range(0.0, TAU);
            self.commands.entity(entity).insert(Hover { at, far: 0.5, phase });
        }
    }

    /// What stands at the far end.
    fn furnish(&mut self, realm: &Realm) {
        let (end, out) = (realm.end(), way_out(realm));
        let c = &realm.colors;
        let mut rng = Rng::new(realm.seed).fork(8);
        let facing = Quat::from_rotation_arc(Vec3::Z, -out);
        // Tall stones around, open towards the path.
        let (mut stones, mut lines) = (MeshBuilder::default(), MeshBuilder::default());
        let mut solids = Vec::new();
        for i in 0..9 {
            let a = (i as f32 - 4.0) * 0.56;
            let way = Quat::from_rotation_y(a) * out;
            let p = (end + way * 12.0).xz();
            let foot = realm.on_ground(p) - end;
            let tall = rng.range(4.5, 7.5);
            let turn = Quat::from_rotation_arc(Vec3::Z, -way)
                * Quat::from_rotation_x(rng.range(-0.10, 0.16));
            let size = Vec3::new(1.3, tall, 0.7);
            let middle = foot + turn * Vec3::Y * (tall * 0.5 - 0.5);
            stones.block(middle, size, turn, c.rock.lerp(c.path, 0.35));
            solids.push((middle.real(), turn, Collider::cuboid(size.x, size.y, size.z)));
            for k in 0..3 {
                let y = (k as f32 - 0.6) * tall * 0.2;
                let mark = Vec3::new(rng.range(0.25, 0.8), 0.07, 0.03);
                lines.block(middle + turn * Vec3::new(0.0, y, 0.36), mark, turn, c.glow * 0.8);
            }
        }
        // The chest is on a step, so that nobody overlooks it.
        let step = out * 3.4;
        stones.block(step + Vec3::Y * 0.02, Vec3::new(2.4, 0.4, 1.7), facing, c.path);
        solids.push(((step + Vec3::Y * 0.02).real(), facing, Collider::cuboid(2.4, 0.4, 1.7)));
        let shape = self.mesh(stones, lines);
        let ring = self.grow(&shape, Transform::from_translation(end));
        self.commands.entity(ring).insert((RigidBody::Static, Collider::compound(solids)));
        let at = Transform::from_translation(end + step + Vec3::Y * 0.22).with_rotation(facing);
        let name = "Chest from Elsewhere";
        let chest = self.buildings.put(&mut self.commands, &self.materials, "chest", name, at);
        self.commands.entity(chest).insert((Life, Loot(realm::hoard(&mut rng))));
        let gate = realm.on_ground((end + out * 8.0).xz());
        let gate = Transform::from_translation(gate).with_rotation(facing);
        // It has the light of the world it leads to.
        let home = Colors {
            glow: Vec3::new(0.35, 0.9, 1.5),
            spark: Vec3::new(1.5, 1.2, 0.6),
            ..realm.colors
        };
        raise(&mut self.commands, &mut self.meshes, &self.materials, gate, None, home);
        self.meadow.mow(end.xz(), 9.0);
    }

    /// Those who live there, in small packs along the way.
    fn settle(&mut self, realm: &Realm, rng: &mut Rng) {
        let breeds: Vec<_> = realm
            .breeds()
            .into_iter()
            .map(|mut breed| {
                let parts = [&mut breed.head, &mut breed.back].map(std::mem::take);
                let parts =
                    parts.map(|m| (!m.is_empty()).then(|| self.meshes.add(m.build_plain())));
                // Their own colours, on the skin of what they are made after.
                let person = matches!(breed.build, realm::Build::Person(_));
                let skin = if person { &self.materials.people } else { &self.materials.beasts };
                let mut skin = self.standard.get(skin).unwrap().clone();
                skin.base_color = Color::linear_rgb(breed.tint.x, breed.tint.y, breed.tint.z);
                skin.emissive = breed.shine.into_linear();
                (breed, self.standard.add(skin), parts)
            })
            .collect();
        let mut spawner = Spawner {
            commands: &mut self.commands,
            meshes: &mut self.meshes,
            binds: &mut self.binds,
            materials: &self.materials,
            story: &mut self.story,
        };
        let count = realm.path.len() as f32;
        for (pack, along) in [0.20, 0.37, 0.53, 0.68, 0.83].into_iter().enumerate() {
            let which = rng.index(3);
            let (breed, skin, parts) = &breeds[which];
            let middle = realm.path[(along * count) as usize].xz();
            // Of the big ones there are fewer.
            let many = 1 + rng.index(if breed.health > 65.0 { 2 } else { 3 });
            for _ in 0..many {
                let p = middle + Vec2::from_angle(rng.range(0.0, TAU)) * rng.range(1.5, 4.0);
                let group = DWELLERS + pack as u32;
                spawner.strange(
                    breed,
                    skin,
                    parts,
                    &self.materials.light,
                    realm.on_ground(p),
                    group,
                );
            }
        }
        let (guardian, skin, parts) = &breeds[3];
        let at = realm.end() - way_out(realm) * 1.5;
        let group = DWELLERS + 9;
        let entity = spawner.strange(guardian, skin, parts, &self.materials.light, at, group);
        crate::npc::post(spawner.commands, entity, at - way_out(realm) * 9.0);
    }
}

trait IntoLinear {
    fn into_linear(self) -> LinearRgba;
}

impl IntoLinear for Vec3 {
    fn into_linear(self) -> LinearRgba {
        LinearRgba::rgb(self.x, self.y, self.z)
    }
}

/// From the last bend of the path straight on.
fn way_out(realm: &Realm) -> Vec3 {
    let path = &realm.path;
    let from = path[path.len().saturating_sub(14)];
    (realm.end() - from).with_y(0.0).normalize_or(Vec3::X)
}

/// Takes the player through, once it is dark.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn travel(
    mut loom: Loom,
    mut sky: Sky,
    mut passage: ResMut<Passage>,
    mut notices: ResMut<Notices>,
    player: Single<
        (Entity, &mut Player, &mut crate::people::Character, &mut Transform, &mut LinearVelocity),
        Without<Npc>,
    >,
    mut friends: Query<
        (Entity, &mut Npc, &crate::people::Character, &mut Transform),
        Without<Player>,
    >,
    things: Query<
        (Entity, &GlobalTransform),
        (With<Life>, Without<ChildOf>, Without<Player>, Without<Npc>, Without<Atmosphere>),
    >,
    drawn: Query<
        (Entity, &GlobalTransform),
        (With<Mesh3d>, Without<Atmosphere>, Without<RenderLayers>),
    >,
    unseen: Query<Entity, (With<RenderLayers>, With<Mesh3d>, Allow<Disabled>)>,
    (camera, children): (Single<Entity, With<Camera3d>>, Query<&Children>),
    time: Res<Time<bevy::time::Real>>,
) {
    let Some((way, t, done)) = &mut passage.going else { return };
    let (me, mut eyes, mut body, mut place, mut velocity) = player.into_inner();
    *t += time.delta_secs().min(0.05);
    let (way, t, done) = (*way, *t, std::mem::replace(done, *t >= FADE[0]));
    if t < FADE[0] {
        return;
    }
    // Until the ground is there, nobody falls.
    velocity.0 = Vec3::ZERO;
    if t > FADE.iter().sum() || body.dead {
        passage.going = None;
        return;
    }
    if done {
        return;
    }
    let came = place.translation;
    let (feet, yaw) = match way {
        Way::Into(seed) => {
            let realm = Arc::new(Realm::new(seed));
            let heavens = passage.heavens.take().unwrap_or_else(|| sky.now());
            sky.change(&realm, &heavens);
            passage.heavens = Some(heavens);
            let (start, end) = (realm.start(), realm.end());
            let ahead = realm.path[12] - start;
            let yaw = (-ahead.x).atan2(-ahead.z);
            // The other world is far away, but not far enough to be invisible.
            for (entity, at) in &drawn {
                if at.translation().x < BEYOND {
                    loom.commands.entity(entity).try_insert(RenderLayers::layer(UNSEEN));
                }
            }
            for (entity, _) in things.iter().filter(|t| t.1.translation().distance(came) < 6.0) {
                loom.commands.entity(entity).entry::<Portal>().and_modify(|mut portal| {
                    portal.closing = Some(0.0);
                });
            }
            realm::enter(Some(realm.clone()));
            loom.weave(&realm);
            let behind = Transform::from_translation(start).looking_to(ahead.with_y(0.0), Vec3::Y);
            let gate = raise(
                &mut loom.commands,
                &mut loom.meshes,
                &loom.materials,
                behind.with_translation(realm.on_ground((start - behind.forward() * 1.6).xz())),
                None,
                realm.colors,
            );
            loom.commands.entity(gate).entry::<Portal>().and_modify(|mut portal| {
                (portal.age, portal.closing) = (1.5, Some(-1.5));
            });
            loom.story.note(format!(
                "I stepped through a portal, and came out in a place that I will call {}. The portal closed behind me.",
                realm.name
            ));
            notices.push(realm.name.clone());
            notices.push("The portal closes behind you. There must be another way out");
            let back = came - Vec3::Y * body.size.half;
            passage.inside = Some(Visit { name: realm.name.clone(), end, back, yaw: body.yaw });
            (start, yaw)
        }
        Way::Back => {
            let Some(visit) = passage.inside.take() else { return };
            for (entity, at) in &things {
                if at.translation().x > BEYOND {
                    loom.commands.entity(entity).despawn();
                }
            }
            loom.meadow.forget_beyond();
            for entity in &unseen {
                loom.commands.entity(entity).remove::<RenderLayers>();
            }
            if let Some(old) = passage.heavens.take() {
                sky.restore(old);
            }
            loom.story.note(format!("I found the way back out of {}.", visit.name));
            notices.push("You are back where you came from");
            (visit.back, visit.yaw)
        }
    };
    // Whoever travels with the player comes along, side by side.
    let into = way != Way::Back;
    // Nor does the camera lose sight of them, or of the player's own hands.
    let mut kept = vec![me, *camera];
    let right = Quat::from_rotation_y(yaw) * Vec3::X;
    let mut count = 0;
    for (entity, mut npc, friend, mut at) in &mut friends {
        let along = npc.side == Side::Friend
            && npc.mind == Mind::Follow
            && !friend.dead
            && (at.translation.distance(came) < TOGETHER || !into && at.translation.x > BEYOND);
        if along {
            count += 1;
            kept.push(entity);
            let side = if count % 2 == 0 { 1.0 } else { -1.0 };
            let p = feet + right * side * (0.6 + 0.5 * count as f32);
            // The ground on the way back is only known to `terrain.rs` later.
            at.translation =
                Vec3::new(p.x, terrain::height(p.x, p.z), p.z) + Vec3::Y * (friend.size.half + 0.1);
            npc.foe = None;
        } else if !into && at.translation.x > BEYOND {
            loom.commands.entity(entity).despawn();
        }
    }
    for part in kept.into_iter().flat_map(|root| children.iter_descendants(root)) {
        loom.commands.entity(part).try_remove::<RenderLayers>();
    }
    if !into {
        realm::enter(None);
    }
    place.translation = feet + Vec3::Y * (body.size.half + 0.1);
    body.yaw = yaw;
    body.seated = false;
    body.grounded = false;
    eyes.pitch = 0.0;
    loom.commands.entity(me).insert(LinearVelocity::ZERO);
}

/// Everything is as it was when a new life begins.
fn forget(
    mut commands: Commands,
    mut passage: ResMut<Passage>,
    mut sky: Sky,
    unseen: Query<Entity, (With<RenderLayers>, With<Mesh3d>, Allow<Disabled>)>,
) {
    if let Some(old) = passage.heavens.take() {
        sky.restore(old);
    }
    (passage.inside, passage.going) = (None, None);
    for entity in &unseen {
        commands.entity(entity).try_remove::<RenderLayers>();
    }
    realm::enter(None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::Season;

    #[test]
    fn portals_open_all_over_the_main_world() {
        let mut rng = Rng::new(8);
        let mut seen = [0; 6];
        for _ in 0..400 {
            let away = Vec2::new(rng.range(-250.0, 300.0), rng.range(-300.0, 300.0));
            let at = find_spot(&mut rng, away, |_| true).expect("there is always room");
            assert!(at.y > 0.5 && at.x < 384.0 && at.xz().distance(away) > 45.0);
            assert!(terrain::normal(at.x, at.z).y > 0.9);
            let land = Season::at(at.xz()).map(|s| s as usize);
            seen[land.unwrap_or(4 + terrain::on_island(at.xz()) as usize)] += 1;
        }
        assert!(seen.iter().all(|&count| count > 5), "{seen:?}");
    }
}
