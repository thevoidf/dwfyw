//! Animals: what they are like, how they move, and where they turn up. They
//! are sculpted by `art/beasts.py`, and think like everyone else in `npc.rs`.
//! Those that people ride are from `art/mounts.py`, and do as they are told by
//! `mount.rs`.

use crate::{
    Layer, Screen,
    body::{Joined, LEVELS, Level, Reader},
    items::{Item, Style, Weapon},
    mount::Mount,
    npc::{FIRST_PLACE_GROUP, FIRST_WILD_GROUP, Mind, Npc, Side, Spawner},
    people::{BodySystems, Character, Figure, Held, Size, Step},
    player::{Controls, Player},
    pose::SWING_IMPACT,
    story::Story,
    terrain::{self, Season, on_ground, smoothstep},
    textures::Materials,
};
use avian3d::{math::*, prelude::*};
use bevy::{
    camera::{
        primitives::Aabb,
        visibility::{NoAutoAabb, ViewVisibility},
    },
    mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    prelude::*,
};
use std::{
    collections::HashMap,
    f32::consts::{FRAC_PI_2, PI, TAU},
};

pub fn plugin(app: &mut App) {
    app.init_resource::<Wilds>()
        .add_systems(Startup, load)
        .add_systems(OnEnter(Screen::Playing), |mut wilds: ResMut<Wilds>| {
            *wilds = Wilds { off: wilds.off, ..default() };
        })
        .add_systems(
            Update,
            (animate.in_set(BodySystems), wander.run_if(in_state(Screen::Playing))),
        );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Species {
    Wolf,
    Fox,
    Lion,
    Deer,
    BlackWolf,
    Bear,
    Donkey,
    Horse,
    Dragon,
}

impl Species {
    pub const WILD: [Self; 6] =
        [Self::Wolf, Self::Fox, Self::Lion, Self::Deer, Self::BlackWolf, Self::Bear];
    /// Those that can be ridden.
    pub const MOUNTS: [Self; 3] = [Self::Donkey, Self::Horse, Self::Dragon];

    /// Whether they are after others, or others after them.
    pub fn hunts(self) -> bool {
        matches!(self, Self::Wolf | Self::Lion | Self::BlackWolf | Self::Bear)
    }

    pub fn name(self, male: bool) -> &'static str {
        match self {
            Self::Wolf => "Grey Wolf",
            Self::BlackWolf => "Black Wolf",
            Self::Bear => "Bear",
            Self::Fox => "Fox",
            Self::Lion => "Lion",
            Self::Deer if male => "Stag",
            Self::Deer => "Hind",
            Self::Donkey => "Donkey",
            Self::Horse => "Horse",
            Self::Dragon => "Dragon",
        }
    }

    pub fn health(self) -> f32 {
        match self {
            Self::Wolf | Self::BlackWolf => 38.0,
            Self::Bear => 135.0,
            Self::Fox => 14.0,
            Self::Lion => 115.0,
            Self::Deer => 40.0,
            Self::Donkey | Self::Horse => 90.0,
            Self::Dragon => 400.0,
        }
    }

    /// How fast they run. Somebody in a hurry makes 7 m/s.
    pub fn speed(self) -> f32 {
        match self {
            Self::Wolf | Self::BlackWolf => 6.2,
            Self::Bear => 5.8,
            Self::Fox => 6.8,
            Self::Lion => 6.5,
            Self::Deer => 8.5,
            Self::Donkey => 7.8,
            Self::Horse => 13.5,
            Self::Dragon => 8.0,
        }
    }

    pub fn claws(self) -> Option<Weapon> {
        let (damage, seconds, reach, push) = match self {
            Self::Wolf | Self::BlackWolf => (15.0, 0.70, 2.0, 2.0),
            Self::Bear => (34.0, 1.10, 2.4, 8.0),
            Self::Lion => (32.0, 0.95, 2.4, 7.0),
            _ => return None,
        };
        let style = Style::Swing;
        Some(Weapon { style, damage, chop: 0, mine: 0, seconds, reach, push, power: None })
    }

    /// What is left of them for whoever has a knife.
    pub fn gives(self, antlers: bool) -> Vec<(Item, u32)> {
        let meat = match self {
            Self::Wolf | Self::BlackWolf => 1,
            Self::Bear => 4,
            Self::Fox => 0,
            _ => 3,
        };
        let mut all = vec![(Item::Pelt(self), 1)];
        all.extend((meat > 0).then_some((Item::RawMeat, meat)));
        all.extend(antlers.then_some((Item::Antlers, 1)));
        all
    }

    pub fn size(self) -> Size {
        let (half, radius) = match self {
            Self::Wolf | Self::BlackWolf => (0.42, 0.26),
            Self::Bear => (0.56, 0.42),
            Self::Fox => (0.21, 0.15),
            Self::Lion => (0.56, 0.36),
            Self::Deer => (0.66, 0.30),
            // So high that nobody rides into a house.
            Self::Donkey => (1.05, 0.34),
            Self::Horse => (1.20, 0.40),
            Self::Dragon => (1.35, 0.75),
        };
        Size { half, radius }
    }

    /// Half as wide as the trunk, which is how high they lie when dead.
    fn girth(self) -> f32 {
        match self {
            Self::Wolf | Self::BlackWolf => 0.14,
            Self::Bear => 0.29,
            Self::Fox => 0.07,
            Self::Lion => 0.21,
            Self::Deer => 0.18,
            Self::Donkey => 0.21,
            Self::Horse => 0.27,
            Self::Dragon => 0.46,
        }
    }
}

/// The order of bones in `art/beasts.py`, and then in `art/mounts.py`. Only the
/// latter have wings.
const BONES: usize = 24;
const WINGLESS: usize = 20;
pub mod bone {
    pub const HIPS: usize = 0;
    pub const SPINE: usize = 1;
    pub const CHEST: usize = 2;
    pub const NECK: usize = 3;
    pub const HEAD: usize = 4;
    pub const JAW: usize = 5;
    pub const TAIL: usize = 6;
    /// The upper bone of each leg, which two more follow: front left, front
    /// right, hind left, hind right.
    pub const LEGS: [usize; 4] = [8, 11, 14, 17];
    /// The left and the right one, from the shoulder. The outer half follows.
    pub const WINGS: [usize; 2] = [20, 22];
}

struct Kind {
    parents: Vec<Option<usize>>,
    joints: Vec<Vec3>,
    binds: Handle<SkinnedMeshInverseBindposes>,
    /// Without antlers, and with them. Mounts always have everything.
    meshes: [[Handle<Mesh>; LEVELS]; 2],
}

#[derive(Resource)]
pub struct Beasts(HashMap<Species, Kind>);

type Sculpted = (Species, Vec<(Option<usize>, Vec3)>, Vec<Vec<Level>>);

fn read() -> Vec<Sculpted> {
    let mut all = open("beasts", WINGLESS, &Species::WILD);
    all.extend(open("mounts", BONES, &Species::MOUNTS));
    all
}

fn open(name: &str, bones: usize, herd: &[Species]) -> Vec<Sculpted> {
    let path = terrain::asset(&format!("{name}.bin"));
    let file = std::fs::read(&path).unwrap_or_else(|e| {
        panic!("can't read {}: {e}. Make it with art/{name}.py", path.display())
    });
    let mut r = Reader(&file);
    assert_eq!(&r.bytes::<4>(), b"BST1", "{name}.bin is not what it should be");
    assert_eq!([r.number(), r.number()], [bones, herd.len()]);
    herd.iter()
        .map(|&species| {
            assert_eq!(r.name(), format!("{species:?}").to_lowercase());
            let parts = r.number();
            let joints = (0..bones).map(|_| r.joint()).collect();
            (species, joints, (0..parts).map(|_| r.part().2).collect())
        })
        .collect()
}

fn load(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut binds: ResMut<Assets<SkinnedMeshInverseBindposes>>,
) {
    let kinds = read().into_iter().map(|(species, joints, parts)| {
        let mesh = |count: usize| {
            std::array::from_fn(|level| {
                let mut all = Joined::default();
                parts.iter().take(count).for_each(|part| all.whole(&part[level]));
                meshes.add(all.build(true))
            })
        };
        let inverse: Vec<Mat4> =
            joints.iter().map(|(_, at)| Mat4::from_translation(-*at)).collect();
        let kind = Kind {
            parents: joints.iter().map(|j| j.0).collect(),
            joints: joints.iter().map(|j| j.1).collect(),
            binds: binds.add(SkinnedMeshInverseBindposes::from(inverse)),
            meshes: [1, usize::MAX].map(mesh),
        };
        (species, kind)
    });
    let kinds = kinds.collect();
    commands.insert_resource(Beasts(kinds));
}

#[derive(Component)]
pub struct Frame {
    species: Species,
    body: Entity,
    joints: Vec<Entity>,
    pose: Pose,
}

impl Frame {
    /// What is drawn, and what moves with one of its bones.
    pub fn parts(&self, bone: usize) -> (Entity, Entity) {
        (self.body, self.joints[bone])
    }
}

/// Spawns an animal standing at `feet`.
pub fn spawn(
    commands: &mut Commands,
    materials: &Materials,
    species: Species,
    male: bool,
    feet: Vec3,
    yaw: f32,
) -> Entity {
    let size = species.size();
    let root = commands
        .spawn((
            Character::beast(yaw, size),
            Held(None),
            Transform::from_translation(feet + Vec3::Y * (size.half + 0.03))
                .with_rotation(Quat::from_rotation_y(yaw)),
            Visibility::default(),
            RigidBody::Kinematic,
            CollisionLayers::new(Layer::Person, Layer::World),
            TransformInterpolation,
            CustomPositionIntegration,
        ))
        .id();
    let mount = Species::MOUNTS.contains(&species);
    let material = if mount { &materials.mounts } else { &materials.beasts };
    let material = MeshMaterial3d(material.clone());
    commands.queue(move |world: &mut World| {
        let kind = &world.resource::<Beasts>().0[&species];
        let (parents, joints) = (kind.parents.clone(), kind.joints.clone());
        let whole = mount || male && species == Species::Deer;
        let levels = kind.meshes[whole as usize].clone();
        let inverse_bindposes = kind.binds.clone();
        // The trunk and the head can be hit.
        let at = |i: usize| joints[i] - Vec3::Y * size.half;
        let (hips, chest, head) = (at(bone::HIPS), at(bone::CHEST), at(bone::HEAD));
        let trunk = species.girth() * 1.25;
        let shape = Collider::compound(vec![
            (Vec3::ZERO.real(), Quat::IDENTITY, {
                Collider::capsule_endpoints(trunk, hips, chest)
            }),
            (Vec3::ZERO.real(), Quat::IDENTITY, {
                Collider::capsule_endpoints(trunk * 0.7, chest, head)
            }),
        ]);
        let wings = if species == Species::Dragon { 4.0 } else { 0.0 };
        let long = hips.z.abs().max(1.2 * joints[bone::JAW].z.abs()) + 0.6 + wings;
        let room = Vec3::new(long, joints[bone::HEAD].y + 0.9 + wings, long);
        let body = world
            .spawn((
                Mesh3d(levels[0].clone()),
                Figure::new(levels),
                material,
                Transform::default(),
                Aabb::from_min_max(-room, room),
                NoAutoAabb,
                ChildOf(root),
            ))
            .id();
        let mut all = vec![body; joints.len()];
        for i in 0..joints.len() {
            let (parent, at) = match parents[i] {
                Some(parent) => (all[parent], joints[i] - joints[parent]),
                None => (body, joints[i] - Vec3::Y * size.half),
            };
            let place = Transform::from_translation(at);
            all[i] = world.spawn((place, Visibility::default(), ChildOf(parent))).id();
        }
        world.entity_mut(body).insert(SkinnedMesh { inverse_bindposes, joints: all.clone() });
        let pose = Pose::default();
        world.entity_mut(root).insert((shape, Frame { species, body, joints: all, pose }));
    });
    root
}

// ------------------------------------------------------------------ moving

#[derive(Clone, Copy)]
struct Pose {
    /// How far the body is from where it is while standing.
    shift: Vec3,
    turn: [Quat; BONES],
    /// How far the wings are folded, 0..1. Their skin gathers then.
    fold: f32,
}

impl Default for Pose {
    fn default() -> Self {
        Self { shift: Vec3::ZERO, turn: [Quat::IDENTITY; BONES], fold: 0.0 }
    }
}

/// Lifts what points ahead, and swings forward what hangs down.
fn up(angle: f32) -> Quat {
    Quat::from_rotation_x(angle)
}

fn aside(angle: f32) -> Quat {
    Quat::from_rotation_y(angle)
}

impl Pose {
    fn blend(&mut self, other: &Self, share: f32) {
        self.shift = self.shift.lerp(other.shift, share);
        self.fold = self.fold.lerp(other.fold, share);
        for (turn, goal) in self.turn.iter_mut().zip(&other.turn) {
            *turn = turn.slerp(*goal, share);
        }
    }

    /// Standing, walking, trotting or galloping. `leg` is how long the legs are.
    fn moving(species: Species, leg: f32, stride: f32, speed: f32, idle: f32) -> Self {
        let mut pose = Self::default();
        let t = &mut pose.turn;
        let going = smoothstep(0.05, 0.6, speed);
        // In units of their own size, as small ones have to hurry more.
        let pace = speed / (leg * 9.8).sqrt();
        let trot = smoothstep(0.7, 1.1, pace) * (1.0 - smoothstep(1.7, 2.2, pace));
        let gallop = smoothstep(1.7, 2.2, pace);
        let walk = 1.0 - trot - gallop;
        // When each leg is ahead: front left, front right, hind left, hind right.
        let order = [0, 1, 2, 3].map(|i| {
            let w = [0.25, 0.75, 0.0, 0.5][i] * walk;
            let r = [0.5, 0.0, 0.0, 0.5][i] * trot;
            w + r + [0.55, 0.68, 0.0, 0.10][i] * gallop
        });
        let far = (0.36 + 0.10 * trot + 0.30 * gallop) * going;
        for (i, first) in bone::LEGS.into_iter().enumerate() {
            let phase = stride - order[i] * TAU;
            let swing = phase.cos() * far;
            let lift = (-phase.sin()).max(0.0) * going * (0.65 + 0.5 * gallop);
            if i < 2 {
                t[first] = up(swing + 0.10 * lift);
                t[first + 1] = up(0.55 * lift);
                t[first + 2] = up(-1.25 * lift);
            } else {
                t[first] = up(swing + 0.35 * lift);
                t[first + 1] = up(-0.85 * lift);
                t[first + 2] = up(0.75 * lift);
            }
        }
        // The back bends and stretches in a gallop.
        let bound = (stride - 0.3 * TAU).cos() * gallop;
        t[bone::HIPS] = up(-0.10 * bound);
        t[bone::SPINE] = up(0.17 * bound);
        t[bone::CHEST] = up(0.05 * bound);
        let nod = (stride * 2.0).sin() * 0.035 * going * (1.0 - gallop);
        let breath = (idle * 1.7).sin() * 0.012 * (1.0 - going);
        // Hunters carry their heads low.
        let low = if species.hunts() { -0.22 } else { 0.0 } * going;
        let look = (idle * 0.31).sin() * (idle * 0.17 + 1.0).sin();
        t[bone::NECK] = up(nod + breath + low - 0.12 * bound) * aside(0.35 * look * (1.0 - going));
        t[bone::HEAD] = up(-nod - low * 0.8) * aside(0.40 * look * (1.0 - going));
        // Deer put their heads down to eat, and look up again and again.
        let hungry = smoothstep(-0.1, 0.25, (idle * 0.23 + 2.0).sin() + 0.25 * (idle * 0.9).sin());
        let graze = hungry * (1.0 - going);
        match species {
            Species::Deer => {
                t[bone::NECK] *= up(-1.42 * graze);
                t[bone::HEAD] *= up(0.12 * graze);
                t[bone::CHEST] *= up(-0.16 * graze);
                t[bone::JAW] = up(-0.10 * graze * (idle * 7.0).sin().max(0.0));
            }
            Species::Fox => {
                t[bone::NECK] *= up(-0.55 * graze);
                t[bone::HEAD] *= up(0.1 * graze);
            }
            // These doze with their heads a little lower.
            Species::Donkey | Species::Horse => t[bone::NECK] *= up(-0.42 * graze),
            Species::Dragon => {
                t[bone::NECK] *= up(-0.25 * graze);
                t[bone::HEAD] *= up(0.20 * graze);
            }
            _ => t[bone::JAW] = up(-0.14 * smoothstep(1.5, 4.0, speed)),
        }
        let wag = (idle * 1.3).sin() * 0.16 + (stride).sin() * 0.10 * going;
        let raised = match species {
            Species::Deer => 1.6 * smoothstep(4.0, 7.0, speed),
            Species::Donkey | Species::Horse => 0.7 * smoothstep(5.0, 11.0, speed),
            Species::Dragon => 0.0,
            _ => -0.75 * smoothstep(1.0, 5.0, speed),
        };
        // It points back, so that lifting it is the other way round.
        t[bone::TAIL] = up(-raised.abs()) * aside(wag);
        t[bone::TAIL + 1] = aside(wag * 1.4);
        let rise = (stride * 2.0).cos() * 0.012 * trot + (stride - 0.9).cos() * 0.055 * gallop;
        // Legs that point away from below reach less far down.
        let sink = far * far * 0.17 * (1.0 - 0.6 * gallop);
        pose.shift = Vec3::Y * (rise - sink) * leg;
        if species == Species::Dragon {
            pose.fold_wings();
        }
        pose
    }

    /// Lays the wings along the flanks.
    fn fold_wings(&mut self) {
        // Which way the arm points, and the skin behind it.
        let lying = |arm: Vec3, skin: Vec3| {
            let arm = arm.normalize();
            let skin = skin.reject_from_normalized(arm).normalize();
            Quat::from_mat3(&Mat3::from_cols(arm, skin.cross(arm), skin))
        };
        let inner = lying(Vec3::new(0.30, 0.10, 0.95), Vec3::new(0.30, -1.0, 0.0));
        let outer = lying(Vec3::new(-0.08, -0.22, 0.97), Vec3::new(0.20, -1.0, 0.0));
        self.set_wings(inner, inner.inverse() * outer);
        self.fold = 1.0;
    }

    /// Turns the right wing, and the left one like it in a mirror.
    fn set_wings(&mut self, inner: Quat, outer: Quat) {
        let [left, right] = bone::WINGS;
        for (i, turn) in [inner, outer].into_iter().enumerate() {
            self.turn[right + i] = turn;
            self.turn[left + i] = Quat::from_xyzw(turn.x, -turn.y, -turn.z, turn.w);
        }
    }

    /// In the air. `beat` is how far along the wings are, and `effort` how hard
    /// they work, 0..1.
    fn flying(beat: f32, effort: f32, idle: f32) -> Self {
        let mut pose = Self::default();
        let t = &mut pose.turn;
        for (i, first) in bone::LEGS.into_iter().enumerate() {
            // Tucked in, and trailing behind.
            let (upper, lower, foot) =
                if i < 2 { (-0.75, 1.45, -1.35) } else { (-0.95, -0.35, -0.75) };
            t[first] = up(upper + 0.04 * (idle * 1.1 + i as f32).sin());
            t[first + 1] = up(lower);
            t[first + 2] = up(foot);
        }
        let (down, late) = (beat.sin(), (beat - 1.0).sin());
        t[bone::NECK] = up(-0.34 + 0.05 * effort * down);
        t[bone::HEAD] = up(0.26 - 0.05 * effort * down);
        t[bone::TAIL] = up(0.10 * (beat - 1.6).sin() * effort) * aside(0.10 * (idle * 0.7).sin());
        t[bone::TAIL + 1] = up(0.16 * (beat - 2.6).sin() * effort);
        let high = 0.10 + (0.12 + 0.46 * effort) * down;
        let tip = -0.06 + (0.08 + 0.48 * effort) * late;
        // The skin bends up at the back on the way down.
        let twist = -0.16 * effort * beat.cos();
        pose.set_wings(
            Quat::from_rotation_z(high) * up(twist),
            Quat::from_rotation_z(tip) * up(twist * 0.6),
        );
        pose.shift = Vec3::NEG_Y * 0.13 * effort * down;
        pose
    }

    /// A bite, a leap or a blow with a paw. `t` is how far along it is.
    fn striking(&mut self, species: Species, leg: f32, blow: usize, t: f32) {
        let back = smoothstep(0.0, SWING_IMPACT * 0.55, t) * (1.0 - smoothstep(0.2, 0.42, t));
        let hit =
            smoothstep(SWING_IMPACT * 0.5, SWING_IMPACT, t) * (1.0 - smoothstep(0.55, 1.0, t));
        let open = smoothstep(0.05, 0.25, t) * (1.0 - smoothstep(0.40, SWING_IMPACT + 0.03, t));
        let turn = &mut self.turn;
        turn[bone::JAW] *= up(-0.75 * open - 0.12 * hit);
        let [left, right, hind_left, hind_right] = bone::LEGS;
        for hind in [hind_left, hind_right] {
            turn[hind] *= up(-0.30 * back - 0.35 * hit);
            turn[hind + 1] *= up(-0.25 * back + 0.10 * hit);
        }
        match (species, blow % 3) {
            // With one paw, from the side.
            (Species::Lion | Species::Bear, 0 | 1) => {
                let side = if blow.is_multiple_of(3) { 1.0 } else { -1.0 };
                let paw = if side > 0.0 { right } else { left };
                turn[bone::SPINE] *= up(0.22 * back + 0.30 * hit) * aside(-0.18 * side * back);
                turn[bone::CHEST] *= up(0.12 * hit) * aside(side * (0.30 * hit - 0.15 * back));
                turn[paw] *= up(0.9 * back + 1.15 * hit)
                    * Quat::from_rotation_z(side * (0.65 * back - 0.55 * hit));
                turn[paw + 1] *= up(0.7 * back - 0.25 * hit);
                turn[paw + 2] *= up(-0.9 * back + 0.5 * hit);
                turn[bone::NECK] *= up(-0.20 * hit);
                self.shift += Vec3::new(0.0, 0.02 * hit, 0.10 * back - 0.35 * hit) * leg;
            }
            // Up on the hind legs and down on whoever is there.
            (Species::Lion | Species::Bear, _) | (_, 2) => {
                turn[bone::HIPS] *= up(0.42 * hit - 0.10 * back);
                for hind in [hind_left, hind_right] {
                    turn[hind] *= up(-0.42 * hit);
                }
                for paw in [left, right] {
                    turn[paw] *= up(1.05 * hit - 0.2 * back);
                    turn[paw + 1] *= up(0.25 * hit);
                    turn[paw + 2] *= up(-0.45 * hit);
                }
                turn[bone::NECK] *= up(-0.38 * hit);
                self.shift +=
                    Vec3::new(0.0, 0.10 * hit - 0.10 * back, 0.2 * back - 0.6 * hit) * leg;
            }
            // Straight for the leg, or tearing at it from one side.
            (_, n) => {
                let side = if n == 0 { 0.0 } else { 1.0 };
                turn[bone::NECK] *= up(0.30 * back - 0.30 * hit) * aside(0.5 * side * (back - hit));
                turn[bone::HEAD] *= up(0.20 * back + 0.25 * hit)
                    * Quat::from_rotation_z(0.6 * side * hit)
                    * aside(0.4 * side * (back - hit));
                turn[bone::CHEST] *= up(-0.14 * hit);
                for paw in [left, right] {
                    turn[paw] *= up(0.35 * hit - 0.15 * back);
                }
                self.shift +=
                    Vec3::new(0.0, -0.08 * back - 0.05 * hit, 0.18 * back - 0.5 * hit) * leg;
            }
        }
    }

    fn dead() -> Self {
        let mut pose = Self::default();
        let t = &mut pose.turn;
        for (i, first) in bone::LEGS.into_iter().enumerate() {
            let loose = [0.35, 0.10, -0.25, -0.05][i];
            t[first] = up(loose);
            t[first + 1] = up(if i < 2 { 0.25 } else { -0.15 });
            t[first + 2] = up(if i < 2 { -0.5 } else { 0.2 });
        }
        t[bone::NECK] = up(-0.45);
        t[bone::HEAD] = up(0.15);
        t[bone::JAW] = up(-0.18);
        pose
    }
}

/// A moment at which they look straight ahead, instead of dozing.
const AWAKE: f32 = 11.8;

/// How much the ground rises from the hind legs to the front ones.
pub fn slope(place: &Transform, leg: f32) -> f32 {
    let ahead = place.rotation * Vec3::NEG_Z * leg * 0.8;
    let [front, behind] = [ahead, -ahead].map(|d| {
        let p = place.translation + d;
        terrain::height(p.x, p.z)
    });
    ((front - behind) / (leg * 1.6)).atan().clamp(-0.6, 0.6)
}

#[allow(clippy::type_complexity)]
fn animate(
    mut beasts: Query<(
        Entity,
        &mut Character,
        &LinearVelocity,
        &Transform,
        &mut Frame,
        Option<&Mount>,
    )>,
    bodies: Query<(&ViewVisibility, &Figure)>,
    kinds: Option<Res<Beasts>>,
    mut steps: MessageWriter<Step>,
    mut joints: Query<&mut Transform, Without<Character>>,
    time: Res<Time>,
    mut frame: Local<u32>,
) {
    let Some(kinds) = kinds else { return };
    *frame = frame.wrapping_add(1);
    for (entity, mut beast, velocity, place, mut rig, mount) in &mut beasts {
        let species = rig.species;
        let kind = &kinds.0[&species];
        let leg = kind.joints[bone::LEGS[2]].y;
        let speed = velocity.xz().length();
        let mut dt = time.delta_secs();
        if beast.grounded && !beast.dead {
            let before = beast.stride;
            beast.stride += speed * dt * PI / (leg * (0.55 + 0.42 * speed / leg.sqrt()));
            if (before / PI).floor() != (beast.stride / PI).floor() && speed > 0.4 {
                steps.write(Step(entity));
            }
        }
        if let Ok((seen, figure)) = bodies.get(rig.body) {
            let every = if !seen.get() { 8 } else { [1, 1, 2][figure.shown] };
            if !(*frame + entity.index_u32()).is_multiple_of(every) {
                continue;
            }
            dt *= every as f32;
        }
        let ease = |speed: f32| 1.0 - (-speed * dt).exp();
        let Ok(mut body) = joints.get_mut(rig.body) else { continue };
        let half = species.size().half;
        let mut shown;
        if beast.dead {
            let side = if entity.index_u32().is_multiple_of(2) { 1.0 } else { -1.0 };
            let goal = Quat::from_rotation_z(side * FRAC_PI_2 * 0.97);
            if body.rotation.angle_between(goal) < 0.002 {
                continue;
            }
            body.rotation = body.rotation.slerp(goal, ease(6.5));
            body.translation.y = body.translation.y.lerp(species.girth() - half - 0.01, ease(6.5));
            rig.pose.blend(&Pose::dead(), ease(6.0));
            shown = rig.pose;
        } else {
            // They stand on slopes with all four feet.
            body.rotation = match mount {
                Some(mount) => mount.lean,
                None => {
                    let slope = if beast.grounded { slope(place, leg) } else { 0.0 };
                    body.rotation.slerp(up(slope), ease(8.0))
                }
            };
            body.translation.y = 0.0;
            let idle = time.elapsed_secs() + rig.body.index_u32() as f32 * 1.7;
            let goal = match mount {
                Some(mount) if mount.flying => Pose::flying(mount.beat, mount.effort, idle),
                // Nobody dozes with someone on their back.
                Some(mount) if mount.ridden => {
                    Pose::moving(species, leg, beast.stride, speed, AWAKE)
                }
                _ => Pose::moving(species, leg, beast.stride, speed, idle),
            };
            // Wings take their time to open and close.
            let quick =
                if mount.is_some_and(|m| m.species == Species::Dragon) { 7.0 } else { 14.0 };
            rig.pose.blend(&goal, ease(quick));
            shown = rig.pose;
            if let Some(t) = beast.swing() {
                shown.striking(species, leg, beast.blows(), t);
            }
        }
        for (i, &joint) in rig.joints.iter().enumerate() {
            if let Ok(mut joint) = joints.get_mut(joint) {
                joint.rotation = shown.turn[i];
                if i >= WINGLESS {
                    let outer = i % 2 == 1;
                    let length = if outer { 1.0 - 0.25 * shown.fold } else { 1.0 };
                    joint.scale =
                        Vec3::new(length, 1.0, 1.0 - 0.62 * shown.fold * (!outer) as u8 as f32);
                }
                if i == bone::HIPS {
                    joint.translation = kind.joints[i] - Vec3::Y * half + shown.shift;
                }
            }
        }
    }
}

// ------------------------------------------------------------------ turning up

/// Decides which animals are about.
#[derive(Resource)]
pub struct Wilds {
    /// Nothing turns up by itself. Used by playtests.
    pub off: bool,
    /// Set to make a particular kind come next.
    pub force: Option<Species>,
    wait: f32,
    /// Seconds until something dangerous may turn up.
    peace: f32,
    group: u32,
}

impl Wilds {
    /// No animals, unless they are asked for.
    pub fn empty() -> Self {
        Self { off: true, ..default() }
    }
}

impl Default for Wilds {
    fn default() -> Self {
        Self { off: false, force: None, wait: 4.0, peace: 110.0, group: FIRST_WILD_GROUP }
    }
}

const HERDS: usize = 3;

#[allow(clippy::too_many_arguments)]
fn wander(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut binds: ResMut<Assets<SkinnedMeshInverseBindposes>>,
    materials: Res<Materials>,
    mut story: ResMut<Story>,
    mut wilds: ResMut<Wilds>,
    controls: Res<Controls>,
    player: Single<(&Transform, &Character), With<Player>>,
    npcs: Query<(&Npc, &Character)>,
    time: Res<Time>,
) {
    if !controls.active() || (wilds.off && wilds.force.is_none()) {
        return;
    }
    wilds.wait -= time.delta_secs();
    wilds.peace -= time.delta_secs();
    let (at, forward) = (player.0.translation, player.1.forward());
    if (wilds.wait > 0.0 && wilds.force.is_none())
        || terrain::on_island(at.xz())
        || crate::realm::beyond(at.x)
    {
        return;
    }
    wilds.wait = 6.0;
    let wild = |npc: &Npc| (FIRST_WILD_GROUP..FIRST_PLACE_GROUP).contains(&npc.group);
    let mut herds: Vec<u32> =
        npcs.iter().filter(|(npc, body)| wild(npc) && !body.dead).map(|n| n.0.group).collect();
    herds.sort_unstable();
    herds.dedup();
    if herds.len() >= HERDS && wilds.force.is_none() {
        return;
    }
    let rng = &mut story.rng;
    let species = wilds.force.unwrap_or_else(|| {
        if wilds.peace < 0.0 && rng.unit() < 0.4 {
            hunter(Season::at(at.xz()), rng.unit())
        } else if rng.unit() < 0.62 {
            Species::Deer
        } else {
            Species::Fox
        }
    });
    let spot = (0..40).find_map(|_| {
        let way = Vec2::from_angle(rng.range(0.0, TAU));
        let p = at.xz() + way * rng.range(45.0, 65.0);
        // Not out of thin air in front of somebody's eyes.
        let seen = way.dot(forward.xz()) > 0.35;
        let good = terrain::inside(p, 8.0)
            && terrain::forest(p.x, p.y) > if Season::at(p).is_some() { 0.04 } else { 0.3 }
            && !terrain::on_ice(p.x, p.y)
            && terrain::built(p.x, p.y) == 0.0
            && terrain::height(p.x, p.y) > 0.5
            && terrain::normal(p.x, p.y).y > 0.85;
        (good && !seen).then_some(p)
    });
    let Some(spot) = spot else { return };
    if species.hunts() {
        wilds.peace = 180.0;
    }
    wilds.force = None;
    wilds.group += 1;
    let group = wilds.group;
    let count = match species {
        Species::Wolf | Species::BlackWolf => 1 + rng.index(3),
        Species::Deer => 2 + rng.index(3),
        _ => 1,
    };
    let mut spawner = Spawner {
        commands: &mut commands,
        meshes: &mut meshes,
        binds: &mut binds,
        materials: &materials,
        story: &mut story,
    };
    for i in 0..count {
        let out = Vec2::from_angle(i as f32 * 2.3) * if i == 0 { 0.0 } else { 3.0 };
        let p = spot + out;
        spawner.beast(species, i == 0, on_ground(p.x, p.y), group);
    }
}

/// Every land has its own.
fn hunter(season: Option<Season>, roll: f32) -> Species {
    match season {
        Some(Season::Spring) => Species::Wolf,
        Some(Season::Summer) => Species::Lion,
        Some(Season::Fall) => Species::BlackWolf,
        Some(Season::Winter) => Species::Bear,
        None if roll < 0.72 => Species::Wolf,
        None => Species::Lion,
    }
}

/// Whether an animal is just passing its time.
pub fn at_ease(npc: &Npc) -> bool {
    npc.foe.is_none() && !matches!(npc.mind, Mind::Flee(_)) && npc.side != Side::Friend
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_land_has_its_own_hunter() {
        let all = Season::ALL.map(|season| hunter(Some(season), 0.9));
        assert_eq!(all, [Species::Wolf, Species::Lion, Species::BlackWolf, Species::Bear]);
        assert!(all.iter().all(|species| species.hunts()));
        assert_eq!([0.1, 0.9].map(|roll| hunter(None, roll)), [Species::Wolf, Species::Lion]);
    }

    #[test]
    fn animals_have_all_their_bones() {
        for (species, joints, parts) in read() {
            let count = match species {
                Species::Deer | Species::Donkey | Species::Horse => 2,
                Species::Dragon => 3,
                _ => 1,
            };
            assert_eq!(parts.len(), count);
            for (i, (parent, at)) in joints.iter().enumerate() {
                assert!(parent.is_none_or(|p| p < i), "{species:?} {i}");
                assert!(at.y > 0.0 && at.y < 2.8, "{species:?} {i} is at {at}");
            }
            // The head is at the front, which is where they walk.
            assert!(joints[bone::HEAD].1.z < joints[bone::HIPS].1.z - 0.3);
            for part in &parts {
                assert_eq!(part.len(), LEVELS);
            }
            let size = species.size();
            assert!(size.half > size.radius, "{species:?} can't stand");
        }
    }

    #[test]
    fn feet_stay_near_the_ground() {
        for (species, joints, _) in read() {
            let leg = joints[bone::LEGS[2]].1.y;
            for speed in [0.0, 1.35, 3.0, species.speed()] {
                for i in 0..48 {
                    let pose =
                        Pose::moving(species, leg, i as f32 / 48.0 * TAU, speed, i as f32 * 0.4);
                    let mut places = [(Vec3::ZERO, Quat::IDENTITY); BONES];
                    let mut lowest = f32::MAX;
                    for (j, (parent, at)) in joints.iter().enumerate() {
                        let (from, turn, by) = match parent {
                            Some(p) => (places[*p].0, places[*p].1, *at - joints[*p].1),
                            None => (pose.shift, Quat::IDENTITY, *at),
                        };
                        places[j] = (from + turn * by, turn * pose.turn[j]);
                        lowest = lowest.min(places[j].0.y);
                    }
                    // The lowest joint is an ankle, or a wrist.
                    let rest = joints[bone::LEGS[0] + 2].1.y;
                    let off = (lowest - rest) / leg;
                    assert!((-0.16..0.32).contains(&off), "{species:?} at {speed}: {off}");
                }
            }
        }
    }
}
