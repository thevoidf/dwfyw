//! Bodies: how people look, move and are animated. Used by the player and by
//! everyone else.

use crate::{
    Layer,
    items::{Item, ItemModels},
    meshes::{IRON, MeshBuilder, Ring, ring},
    terrain::{Rng, keep_inside, smoothstep},
    textures::Materials,
};
use avian3d::{math::*, prelude::*};
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI};

pub const RADIUS: f32 = 0.32;
pub const HEIGHT: f32 = 1.8;
const JUMP_SPEED: f32 = 5.6;
const GRAVITY: f32 = 16.0;
/// Ground steeper than this (as the Y of its normal) can't be stood on.
const MIN_GROUND_NORMAL: f32 = 0.6;
/// The highest edge that can be walked onto. Lower than a bench.
const STEP_HEIGHT: f32 = 0.34;
/// The point in a swing, 0..1, when the weapon connects.
const SWING_IMPACT: f32 = 0.45;

pub fn plugin(app: &mut App) {
    app.add_message::<Strike>()
        .add_message::<Step>()
        .add_systems(FixedUpdate, walk)
        .add_systems(Update, (swing, animate, show_held).chain().in_set(BodySystems));
}

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct BodySystems;

/// Sent at the moment someone's swing would connect.
#[derive(Message)]
pub struct Strike(pub Entity);

/// Sent whenever someone puts a foot down.
#[derive(Message)]
pub struct Step(pub Entity);

#[derive(Component, Default)]
pub struct Character {
    pub yaw: f32,
    /// Where they want to go: a horizontal velocity.
    pub wish: Vec3,
    pub jump: bool,
    pub grounded: bool,
    /// Seconds into the current swing, and how long it takes.
    swing: Option<(f32, f32)>,
    stride: f32,
    pub dead: bool,
    /// Seconds left of holding out the left hand to cast something.
    pub gesture: f32,
}

impl Character {
    pub fn attack(&mut self, seconds: f32) {
        if self.swing.is_none() {
            self.swing = Some((0.0, seconds));
        }
    }

    pub fn swinging(&self) -> bool {
        self.swing.is_some()
    }

    pub fn stride(&self) -> f32 {
        self.stride
    }

    pub fn face(&mut self, direction: Vec3) {
        if direction.xz().length_squared() > 1e-4 {
            self.yaw = (-direction.x).atan2(-direction.z);
        }
    }

    pub fn forward(&self) -> Vec3 {
        Quat::from_rotation_y(self.yaw) * Vec3::NEG_Z
    }

    /// Swing progress for animation: raising goes to -1, the blow lands at 1.
    pub fn swing_amount(&self) -> f32 {
        let Some((at, total)) = self.swing else { return 0.0 };
        let t = at / total;
        if t < SWING_IMPACT {
            let t = t / SWING_IMPACT;
            if t < 0.55 { -smoothstep(0.0, 0.55, t) } else { -1.0 + 2.0 * smoothstep(0.55, 1.0, t) }
        } else {
            1.0 - smoothstep(SWING_IMPACT, 1.0, t)
        }
    }
}

#[derive(Component, Default)]
pub struct Held(pub Option<Item>);

#[derive(Component)]
pub struct Rig {
    pub body: Entity,
    head: Entity,
    arms: [Entity; 2],
    forearms: [Entity; 2],
    thighs: [Entity; 2],
    shins: [Entity; 2],
    hand: Entity,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hair {
    Short,
    Long,
    Bald,
    Hood,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outfit {
    Tunic,
    Leather,
    Apron,
    Robe,
    Mail,
}

#[derive(Clone, Debug)]
pub struct Look {
    pub skin: Vec3,
    pub hair_color: Vec3,
    pub hair: Hair,
    pub beard: bool,
    pub cloth: Vec3,
    pub outfit: Outfit,
    pub helm: bool,
}

pub const SKINS: [Vec3; 5] = [
    Vec3::new(0.56, 0.34, 0.24),
    Vec3::new(0.46, 0.26, 0.17),
    Vec3::new(0.33, 0.18, 0.11),
    Vec3::new(0.20, 0.10, 0.06),
    Vec3::new(0.10, 0.05, 0.032),
];
pub const HAIR_COLORS: [Vec3; 5] = [
    Vec3::new(0.022, 0.016, 0.012),
    Vec3::new(0.075, 0.038, 0.018),
    Vec3::new(0.200, 0.060, 0.020),
    Vec3::new(0.330, 0.220, 0.100),
    Vec3::new(0.300, 0.290, 0.270),
];
pub const CLOTHS: [Vec3; 6] = [
    Vec3::new(0.110, 0.125, 0.070),
    Vec3::new(0.170, 0.060, 0.045),
    Vec3::new(0.070, 0.095, 0.130),
    Vec3::new(0.220, 0.150, 0.070),
    Vec3::new(0.140, 0.120, 0.100),
    Vec3::new(0.065, 0.060, 0.058),
];

impl Look {
    pub fn random(rng: &mut Rng, outfit: Outfit) -> Self {
        let hair = match rng.index(8) {
            0..3 => Hair::Short,
            3..6 => Hair::Long,
            6 => Hair::Bald,
            _ => Hair::Hood,
        };
        Self {
            skin: SKINS[rng.index(SKINS.len())] * rng.range(0.85, 1.1),
            hair_color: HAIR_COLORS[rng.index(HAIR_COLORS.len())],
            hair,
            beard: rng.unit() < 0.4,
            cloth: CLOTHS[rng.index(CLOTHS.len())] * rng.range(0.7, 1.2),
            outfit,
            helm: false,
        }
    }
}

const LEATHER: Vec3 = Vec3::new(0.125, 0.075, 0.042);

fn torso(look: &Look) -> Mesh {
    let mut m = MeshBuilder::default();
    let c = look.cloth;
    let hem = match look.outfit {
        Outfit::Robe => ring(-0.80, 0.0, 0.25, 0.23, c * 0.6),
        Outfit::Mail => ring(-0.36, 0.0, 0.21, 0.17, c * 0.7),
        _ => ring(-0.30, 0.0, 0.205, 0.165, c * 0.7),
    };
    m.loft(
        &[
            hem,
            ring(-0.05, 0.0, 0.180, 0.135, c * 0.95),
            ring(0.10, 0.0, 0.158, 0.112, c),
            ring(0.28, -0.008, 0.188, 0.130, c),
            ring(0.40, 0.0, 0.205, 0.122, c * 1.05),
            ring(0.480, 0.008, 0.170, 0.092, c * 1.05),
            ring(0.535, 0.012, 0.070, 0.066, c * 0.85),
        ],
        16,
    );
    // Belt, buckle and pouch.
    m.loft(&[ring(0.055, 0.0, 0.172, 0.126, LEATHER), ring(0.105, 0.0, 0.168, 0.122, LEATHER)], 16);
    m.block(Vec3::new(0.0, 0.08, -0.125), Vec3::new(0.05, 0.045, 0.015), Quat::IDENTITY, IRON);
    m.ellipsoid(Vec3::new(-0.165, 0.0, -0.03), Vec3::new(0.035, 0.06, 0.05), LEATHER * 1.3);
    match look.outfit {
        Outfit::Leather | Outfit::Mail => {
            // A stiff vest with shoulder guards.
            let hide = if look.outfit == Outfit::Mail { IRON * 0.45 } else { LEATHER * 0.8 };
            m.loft(
                &[
                    ring(0.11, 0.0, 0.170, 0.124, hide),
                    ring(0.28, -0.008, 0.199, 0.142, hide),
                    ring(0.41, 0.0, 0.196, 0.132, hide * 1.1),
                    ring(0.47, 0.006, 0.150, 0.100, hide),
                ],
                16,
            );
            for x in [-1.0, 1.0] {
                m.ellipsoid(
                    Vec3::new(x * 0.225, 0.465, 0.0),
                    Vec3::new(0.085, 0.055, 0.090),
                    hide * 1.2,
                );
            }
            // Strap across the chest.
            let points = [
                Vec3::new(-0.16, 0.44, -0.10),
                Vec3::new(0.0, 0.28, -0.155),
                Vec3::new(0.15, 0.12, -0.10),
            ];
            m.limb(&points, &[0.018, 0.018, 0.018], 6, LEATHER * 1.5);
        }
        Outfit::Apron => {
            m.block(
                Vec3::new(0.0, 0.18, -0.142),
                Vec3::new(0.24, 0.36, 0.015),
                Quat::IDENTITY,
                LEATHER,
            );
            let tilt = Quat::from_rotation_x(0.10);
            m.block(Vec3::new(0.0, -0.20, -0.165), Vec3::new(0.32, 0.44, 0.015), tilt, LEATHER);
        }
        Outfit::Robe => {
            // A heavy mantle.
            m.loft(
                &[
                    ring(0.27, 0.0, 0.265, 0.180, c * 0.6),
                    ring(0.42, 0.0, 0.255, 0.155, c * 0.7),
                    ring(0.51, 0.01, 0.150, 0.105, c * 0.8),
                    ring(0.56, 0.015, 0.085, 0.080, c * 0.7),
                ],
                16,
            );
        }
        Outfit::Tunic => {}
    }
    m.build()
}

/// Origin at the base of the neck, face towards -Z.
fn head(look: &Look) -> Mesh {
    let mut m = MeshBuilder::default();
    let s = look.skin;
    m.loft(
        &[ring(-0.05, 0.012, 0.056, 0.056, s * 0.8), ring(0.09, 0.0, 0.050, 0.052, s * 0.75)],
        12,
    );
    m.loft(
        &[
            ring(0.052, -0.030, 0.030, 0.032, s * 0.9),
            ring(0.075, -0.018, 0.052, 0.062, s * 0.95),
            ring(0.115, -0.006, 0.064, 0.082, s),
            ring(0.160, 0.0, 0.071, 0.091, s * 1.02),
            ring(0.205, 0.004, 0.073, 0.095, s),
            ring(0.250, 0.008, 0.066, 0.086, s),
            ring(0.285, 0.010, 0.044, 0.058, s),
            ring(0.300, 0.010, 0.016, 0.022, s),
        ],
        16,
    );
    // Nose, mouth, ears.
    let nose = [
        Vec3::new(0.0, 0.188, -0.088),
        Vec3::new(0.0, 0.158, -0.104),
        Vec3::new(0.0, 0.142, -0.108),
    ];
    m.limb(&nose, &[0.007, 0.011, 0.013], 7, s * 1.03);
    m.ellipsoid(Vec3::new(0.0, 0.142, -0.103), Vec3::new(0.016, 0.009, 0.013), s * 1.0);
    m.ellipsoid(
        Vec3::new(0.0, 0.110, -0.082),
        Vec3::new(0.024, 0.006, 0.010),
        s * Vec3::new(0.8, 0.5, 0.5),
    );
    let hair = look.hair_color;
    for x in [-1.0, 1.0] {
        m.ellipsoid(Vec3::new(x * 0.074, 0.165, 0.012), Vec3::new(0.010, 0.027, 0.017), s * 0.9);
        // Eyes sit in shaded sockets under heavy brows.
        m.ellipsoid(Vec3::new(x * 0.029, 0.180, -0.083), Vec3::new(0.017, 0.011, 0.010), s * 0.55);
        m.ellipsoid(
            Vec3::new(x * 0.029, 0.179, -0.0865),
            Vec3::new(0.0115, 0.0065, 0.008),
            Vec3::new(0.5, 0.48, 0.44),
        );
        m.ellipsoid(
            Vec3::new(x * 0.028, 0.179, -0.0925),
            Vec3::new(0.0055, 0.0058, 0.0035),
            Vec3::new(0.03, 0.02, 0.015),
        );
        let brow = [Vec3::new(x * 0.012, 0.195, -0.093), Vec3::new(x * 0.045, 0.199, -0.081)];
        m.limb(&brow, &[0.006, 0.004], 5, hair.lerp(s, 0.2));
        m.ellipsoid(Vec3::new(x * 0.040, 0.150, -0.066), Vec3::new(0.020, 0.013, 0.018), s);
    }
    if look.beard {
        m.loft(
            &[
                ring(0.005, -0.055, 0.018, 0.016, hair),
                ring(0.045, -0.042, 0.050, 0.048, hair),
                ring(0.085, -0.024, 0.066, 0.066, hair * 1.1),
                ring(0.120, -0.004, 0.070, 0.068, hair),
            ],
            14,
        );
        let lip = [
            Vec3::new(-0.028, 0.118, -0.082),
            Vec3::new(0.0, 0.127, -0.096),
            Vec3::new(0.028, 0.118, -0.082),
        ];
        m.limb(&lip, &[0.005, 0.009, 0.005], 6, hair);
    }
    // Skull-shaped shells that leave the face free.
    let mut shell = |rings: &[(f32, f32, f32, f32)], color: Vec3| {
        let rings: Vec<Ring> =
            rings.iter().map(|&(y, z, rx, rz)| ring(y, z, rx, rz, color)).collect();
        m.loft(&rings, 16);
    };
    let hair_shown = if look.helm && look.hair != Hair::Long { Hair::Bald } else { look.hair };
    match hair_shown {
        Hair::Short => shell(
            &[
                (0.10, 0.052, 0.058, 0.046),
                (0.17, 0.034, 0.079, 0.074),
                (0.225, 0.016, 0.081, 0.094),
                (0.275, 0.010, 0.069, 0.088),
                (0.312, 0.012, 0.035, 0.046),
            ],
            hair,
        ),
        Hair::Long => shell(
            &[
                (-0.07, 0.070, 0.075, 0.030),
                (0.03, 0.062, 0.088, 0.045),
                (0.13, 0.046, 0.088, 0.066),
                (0.215, 0.018, 0.084, 0.095),
                (0.275, 0.010, 0.071, 0.090),
                (0.315, 0.012, 0.035, 0.046),
            ],
            hair,
        ),
        Hair::Hood => {
            shell(
                &[
                    (-0.06, 0.015, 0.115, 0.095),
                    (0.02, 0.030, 0.090, 0.080),
                    (0.14, 0.040, 0.098, 0.088),
                    (0.225, 0.028, 0.096, 0.112),
                    (0.29, 0.024, 0.078, 0.104),
                    (0.335, 0.030, 0.032, 0.050),
                ],
                look.cloth * 0.7,
            );
        }
        Hair::Bald => {}
    }
    if look.helm {
        helm(&mut m, Vec3::ZERO);
    }
    m.build()
}

/// A pointed helmet with a bar over the nose, for a head at `at`.
pub fn helm(m: &mut MeshBuilder, at: Vec3) {
    let rings = [
        (0.185, 0.0, 0.090, 0.112, 0.7),
        (0.205, 0.004, 0.092, 0.114, 1.0),
        (0.255, 0.006, 0.084, 0.104, 1.1),
        (0.305, 0.008, 0.058, 0.072, 1.15),
        (0.345, 0.010, 0.024, 0.030, 1.2),
        (0.362, 0.010, 0.004, 0.005, 1.2),
    ];
    let rings: Vec<Ring> = rings
        .iter()
        .map(|&(y, z, rx, rz, shade)| ring(y + at.y, z + at.z, rx, rz, IRON * 0.55 * shade))
        .collect();
    m.loft(&rings, 18);
    let nose = at + Vec3::new(0.0, 0.17, -0.116);
    m.block(nose, Vec3::new(0.018, 0.075, 0.007), Quat::from_rotation_x(-0.12), IRON * 0.6);
}

/// Changes what someone is wearing.
pub fn redress(commands: &mut Commands, meshes: &mut Assets<Mesh>, rig: &Rig, look: &Look) {
    commands.entity(rig.body).insert(Mesh3d(meshes.add(torso(look))));
    commands.entity(rig.head).insert(Mesh3d(meshes.add(head(look))));
}

fn limb_mesh(points: &[(f32, f32, f32)], color: Vec3) -> MeshBuilder {
    let mut m = MeshBuilder::default();
    // Listed from the top down, but lofts go upwards.
    let rings: Vec<Ring> = points
        .iter()
        .rev()
        .map(|&(y, r, shade)| ring(y, 0.0, r, r * 1.08, color * shade))
        .collect();
    m.loft(&rings, 12);
    m
}

fn upper_arm(look: &Look) -> Mesh {
    let mut m = limb_mesh(
        &[(-0.02, 0.060, 1.0), (-0.09, 0.060, 1.0), (-0.18, 0.052, 1.0), (-0.30, 0.046, 0.85)],
        look.cloth,
    );
    // The shoulder reaches into the torso, so that no gap shows as it turns.
    m.ellipsoid(Vec3::new(0.0, -0.01, 0.0), Vec3::new(0.068, 0.070, 0.072), look.cloth);
    m.build()
}

pub fn forearm(look: &Look) -> Mesh {
    let mut m =
        limb_mesh(&[(0.02, 0.046, 0.9), (-0.08, 0.050, 1.0), (-0.17, 0.040, 0.9)], look.cloth);
    let bracer =
        [ring(-0.225, 0.0, 0.034, 0.036, LEATHER), ring(-0.12, 0.0, 0.046, 0.049, LEATHER * 1.2)];
    m.loft(&bracer, 12);
    let s = look.skin;
    // A loose fist.
    m.ellipsoid(Vec3::new(0.0, -0.268, -0.004), Vec3::new(0.030, 0.046, 0.040), s);
    for i in 0..4 {
        let z = -0.030 + i as f32 * 0.018;
        m.limb(
            &[
                Vec3::new(-0.022, -0.275, z),
                Vec3::new(0.006, -0.312, z),
                Vec3::new(0.026, -0.283, z),
            ],
            &[0.0095, 0.010, 0.008],
            6,
            s * 0.95,
        );
    }
    m.build()
}

fn thigh(look: &Look) -> Mesh {
    let trousers = look.cloth.lerp(Vec3::splat(0.09), 0.65);
    limb_mesh(
        &[(0.03, 0.080, 1.0), (-0.12, 0.084, 1.0), (-0.32, 0.064, 0.95), (-0.45, 0.056, 0.85)],
        trousers,
    )
    .build()
}

fn shin(look: &Look) -> Mesh {
    let trousers = look.cloth.lerp(Vec3::splat(0.09), 0.65);
    let mut m = limb_mesh(&[(0.02, 0.055, 0.9), (-0.12, 0.060, 1.0)], trousers);
    m.loft(
        &[
            ring(-0.42, 0.0, 0.050, 0.060, LEATHER * 0.7),
            ring(-0.33, 0.0, 0.044, 0.050, LEATHER),
            ring(-0.18, 0.004, 0.062, 0.068, LEATHER * 1.1),
            ring(-0.10, 0.0, 0.066, 0.070, LEATHER * 1.3),
        ],
        12,
    );
    m.ellipsoid(Vec3::new(0.0, -0.425, -0.055), Vec3::new(0.052, 0.040, 0.130), LEATHER * 0.75);
    m.build()
}

/// Spawns a person standing on `feet`.
pub fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &Materials,
    look: &Look,
    feet: Vec3,
    yaw: f32,
    held: Option<Item>,
) -> Entity {
    let cloth = MeshMaterial3d(materials.cloth.clone());
    let skin = MeshMaterial3d(materials.plain.clone());
    let root = commands
        .spawn((
            Character { yaw, ..default() },
            Held(held),
            Transform::from_translation(feet + Vec3::Y * (HEIGHT * 0.5 + 0.03)),
            Visibility::default(),
            RigidBody::Kinematic,
            Collider::capsule(RADIUS, HEIGHT - RADIUS * 2.0),
            CollisionLayers::new(Layer::Person, Layer::World),
            TransformInterpolation,
            // `walk` moves the body itself.
            CustomPositionIntegration,
        ))
        .id();
    let at = |x: f32, y: f32| Transform::from_xyz(x, y, 0.0);
    let body = commands
        .spawn((
            Mesh3d(meshes.add(torso(look))),
            cloth.clone(),
            Transform::from_xyz(0.0, 0.05, 0.0).with_rotation(Quat::from_rotation_y(yaw)),
            ChildOf(root),
        ))
        .id();
    let face = meshes.add(head(look));
    let mut part =
        |mesh: &Handle<Mesh>, material: &MeshMaterial3d<StandardMaterial>, at, parent| {
            commands.spawn((Mesh3d(mesh.clone()), material.clone(), at, ChildOf(parent))).id()
        };
    let head = part(&face, &skin, at(0.0, 0.535), body);
    let upper = meshes.add(upper_arm(look));
    let lower = meshes.add(forearm(look));
    let arms = [-1.0, 1.0].map(|x| part(&upper, &cloth, at(x * 0.208, 0.425), body));
    let forearms = arms.map(|arm| part(&lower, &cloth, at(0.0, -0.285), arm));
    let (upper, lower) = (meshes.add(thigh(look)), meshes.add(shin(look)));
    let thighs = [-1.0, 1.0].map(|x| part(&upper, &cloth, at(x * 0.088, -0.03), body));
    let shins = thighs.map(|thigh| part(&lower, &cloth, at(0.0, -0.445), thigh));
    let hand = commands
        .spawn((
            Transform::from_xyz(0.0, -0.285, -0.01)
                .with_rotation(Quat::from_rotation_x(-FRAC_PI_2 * 0.9)),
            Visibility::default(),
            ChildOf(forearms[1]),
        ))
        .id();
    commands.entity(root).insert(Rig { body, head, arms, forearms, thighs, shins, hand });
    root
}

fn show_held(
    mut commands: Commands,
    changed: Query<(&Held, &Rig), Changed<Held>>,
    models: Res<ItemModels>,
) {
    for (held, rig) in &changed {
        let mut hand = commands.entity(rig.hand);
        match held.0 {
            Some(item) => hand.insert(models.get(item)),
            None => hand.remove::<(Mesh3d, MeshMaterial3d<StandardMaterial>)>(),
        };
    }
}

fn swing(
    mut people: Query<(Entity, &mut Character)>,
    mut strikes: MessageWriter<Strike>,
    time: Res<Time>,
) {
    for (entity, mut character) in &mut people {
        let Some((before, total)) = character.swing else { continue };
        let now = before + time.delta_secs();
        let impact = total * SWING_IMPACT;
        if before < impact && now >= impact && !character.dead {
            strikes.write(Strike(entity));
        }
        character.swing = (now < total).then_some((now, total));
    }
}

/// How far up the next step is, for someone with their feet at `feet` who walks
/// towards `way`. `slope` is the normal of the ground they stand on, or nothing
/// if they are on the edge of a step already.
fn step_ahead(
    space: &SpatialQuery,
    solid: &SpatialQueryFilter,
    feet: Vec3,
    way: Dir3,
    slope: Option<Vec3>,
) -> Option<f32> {
    let reach = RADIUS + 0.1;
    let knee = feet + Vec3::Y * (STEP_HEIGHT + 0.01);
    let mut way = way;
    if let Some(wall) = space.cast_ray(knee.real(), way, reach, true, solid) {
        // Past a door jamb the way goes on alongside it.
        way = Dir3::new(way.reject_from(wall.normal.f32()).with_y(0.0)).ok()?;
        if space.cast_ray(knee.real(), way, reach, true, solid).is_some() {
            return None;
        }
    }
    let hit = space.cast_ray(
        (knee + way * reach).real(),
        Dir3::NEG_Y,
        STEP_HEIGHT + 0.05,
        true,
        solid,
    )?;
    let rise = STEP_HEIGHT + 0.01 - hit.distance;
    // Ground that just keeps sloping up is not a step.
    let least = slope.map_or(-0.04, |n| 0.04 - n.xz().dot(way.xz()) / n.y * reach);
    (hit.normal.y > 0.9 && rise > least).then_some(rise)
}

fn walk(
    mut people: Query<(&mut Character, &mut Transform, &mut LinearVelocity, &Collider)>,
    mover: MoveAndSlide,
    space: SpatialQuery,
    time: Res<Time>,
) {
    let solid = SpatialQueryFilter::from_mask(Layer::World);
    let feet = Collider::sphere(RADIUS * 0.95);
    let dt = time.delta_secs();
    for (mut person, mut transform, mut velocity, collider) in &mut people {
        let jump = std::mem::take(&mut person.jump);
        let wish = if person.dead { Vec3::ZERO } else { person.wish };
        // Look for ground just below the feet, unless on the way up from a jump.
        let ground = (velocity.y < 1.0 || person.grounded)
            .then(|| {
                space.cast_shape(
                    &feet,
                    (transform.translation - Vec3::Y * (HEIGHT * 0.5 - RADIUS)).real(),
                    Quat::IDENTITY,
                    Dir3::NEG_Y,
                    &ShapeCastConfig::from_max_distance(0.15),
                    &solid,
                )
            })
            .flatten()
            .filter(|hit| hit.normal1.y > MIN_GROUND_NORMAL);
        let step = Dir3::new(wish.with_y(0.0))
            .ok()
            .filter(|_| ground.is_some() || person.grounded)
            .and_then(|way| {
                let feet = transform.translation - Vec3::Y * (HEIGHT * 0.5);
                step_ahead(&space, &solid, feet, way, ground.map(|hit| hit.normal1))
            });
        person.grounded = ground.is_some() || step.is_some();

        let flat = Vec3::new(velocity.x, 0.0, velocity.z);
        if jump && person.grounded {
            velocity.0 = flat.lerp(wish, 1.0 - (-12.0 * dt).exp()).with_y(JUMP_SPEED);
            person.grounded = false;
        } else if let Some(rise) = step {
            let flat = flat.lerp(wish, 1.0 - (-12.0 * dt).exp());
            velocity.0 = flat.with_y((rise / dt.max(0.001)).clamp(0.0, 2.6));
        } else if let Some(hit) = ground {
            let flat = flat.lerp(wish, 1.0 - (-12.0 * dt).exp());
            // Follow the slope, pressing lightly into it so that walking
            // downhill doesn't turn into a series of small hops.
            velocity.0 = flat.reject_from_normalized(hit.normal1) - hit.normal1;
        } else {
            // A little steering in the air.
            let flat = flat.lerp(wish, 1.0 - (-2.0 * dt).exp());
            velocity.0 = flat.with_y(velocity.y - GRAVITY * dt);
        }

        let moved = mover.move_and_slide(
            collider,
            transform.translation.real(),
            transform.rotation,
            velocity.0,
            time.delta(),
            &MoveAndSlideConfig::default(),
            &solid,
            |_| MoveAndSlideHitResponse::Accept,
        );
        let mut position = moved.position.f32();
        let kept = keep_inside(position.xz());
        (position.x, position.z) = (kept.x, kept.y);
        transform.translation = position;
        velocity.0 = moved.projected_velocity;
    }
}

fn animate(
    mut people: Query<(Entity, &mut Character, &LinearVelocity, &Rig)>,
    mut steps: MessageWriter<Step>,
    mut joints: Query<&mut Transform, Without<Character>>,
    time: Res<Time>,
) {
    let dt = time.delta_secs();
    let ease = 1.0 - (-14.0 * dt).exp();
    for (entity, mut person, velocity, rig) in &mut people {
        let mut turn = |entity: Entity, x: f32, z: f32| {
            if let Ok(mut joint) = joints.get_mut(entity) {
                let goal = Quat::from_euler(EulerRot::ZXY, z, x, 0.0);
                joint.rotation = joint.rotation.slerp(goal, ease);
            }
        };
        if person.dead {
            for (i, side) in [-1.0f32, 1.0].into_iter().enumerate() {
                turn(rig.arms[i], 0.5 + side * 0.3, side * 1.1);
                turn(rig.forearms[i], 0.5, 0.0);
                turn(rig.thighs[i], 0.25 - side * 0.2, side * 0.18);
                turn(rig.shins[i], -0.35, 0.0);
            }
            if let Ok(mut body) = joints.get_mut(rig.body) {
                let goal =
                    Quat::from_rotation_y(person.yaw) * Quat::from_rotation_x(FRAC_PI_2 * 0.97);
                let ease = 1.0 - (-6.0 * dt).exp();
                body.rotation = body.rotation.slerp(goal, ease);
                body.translation.y = body.translation.y.lerp(-0.76, ease);
            }
            continue;
        }
        let speed = velocity.xz().length();
        if person.grounded {
            let before = person.stride;
            person.stride += speed * dt * (2.3 - 0.09 * speed);
            // A foot comes down every half cycle.
            if (before / PI).floor() != (person.stride / PI).floor() && speed > 0.4 {
                steps.write(Step(entity));
            }
        }
        let reach = if person.grounded { (speed / 7.0).min(1.0).powf(0.7) * 0.85 } else { 0.4 };
        let (s, c) = person.stride.sin_cos();
        let blow = person.swing_amount();
        person.gesture = (person.gesture - dt).max(0.0);
        if person.gesture > 0.0 {
            turn(rig.arms[0], 1.5, 0.05);
            turn(rig.forearms[0], 0.1, 0.0);
        } else {
            turn(rig.arms[0], -s * reach * 0.8, -0.10);
            turn(rig.forearms[0], 0.25 + reach * 0.7, 0.0);
        }
        // The right arm goes up over the shoulder, then down and across.
        let (raise, across) =
            if blow < 0.0 { (-blow * 2.7, 0.15) } else { (blow * 0.9, -blow * 0.35) };
        let carry = if person.swinging() { 0.0 } else { s * reach * 0.6 };
        turn(rig.arms[1], carry + raise, 0.12 + across);
        turn(rig.forearms[1], 0.35 + reach * 0.5 - blow * 0.3, 0.0);
        turn(rig.thighs[0], s * reach, -0.03);
        turn(rig.thighs[1], -s * reach, 0.03);
        turn(rig.shins[0], -(c.max(0.0) * 1.3 * reach + 0.06), 0.0);
        turn(rig.shins[1], -((-c).max(0.0) * 1.3 * reach + 0.06), 0.0);
        // Everyone breathes and glances about a little.
        let idle = time.elapsed_secs() * 1.1 + rig.body.index_u32() as f32;
        turn(rig.head, (idle * 0.7).sin() * 0.05, 0.0);
        if let Ok(mut body) = joints.get_mut(rig.body) {
            let lean = -0.03 - 0.016 * speed - blow.max(0.0) * 0.22;
            let twist = person.yaw + blow * 0.35;
            let goal = Quat::from_rotation_y(twist) * Quat::from_rotation_x(lean);
            body.rotation = body.rotation.slerp(goal, 1.0 - (-18.0 * dt).exp());
            body.translation.y =
                0.05 + (person.stride * 2.0).cos() * 0.022 * reach + idle.sin() * 0.003;
        }
    }
}

/// The shortest turn from one heading to another.
pub fn angle_between(from: f32, to: f32) -> f32 {
    (to - from + PI).rem_euclid(PI * 2.0) - PI
}
