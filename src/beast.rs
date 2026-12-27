//! Animals: what they are like, how they move, and where they turn up. They
//! are sculpted by `art/beasts.py`, and think like everyone else in `npc.rs`.

use crate::{
    Layer, Screen,
    body::{Joined, LEVELS, Level, Reader},
    items::{Item, Style, Weapon},
    npc::{FIRST_PLACE_GROUP, FIRST_WILD_GROUP, Mind, Npc, Side, Spawner},
    people::{BodySystems, Character, Figure, Held, Size, Step},
    player::{Controls, Player},
    pose::SWING_IMPACT,
    story::Story,
    terrain::{self, on_ground, smoothstep},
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
}

impl Species {
    pub const ALL: [Self; 4] = [Self::Wolf, Self::Fox, Self::Lion, Self::Deer];

    /// Whether they are after others, or others after them.
    pub fn hunts(self) -> bool {
        matches!(self, Self::Wolf | Self::Lion)
    }

    pub fn name(self, male: bool) -> &'static str {
        match self {
            Self::Wolf => "Wolf",
            Self::Fox => "Fox",
            Self::Lion => "Lion",
            Self::Deer if male => "Stag",
            Self::Deer => "Hind",
        }
    }

    pub fn health(self) -> f32 {
        match self {
            Self::Wolf => 38.0,
            Self::Fox => 14.0,
            Self::Lion => 115.0,
            Self::Deer => 40.0,
        }
    }

    /// How fast they run. Somebody in a hurry makes 7 m/s.
    pub fn speed(self) -> f32 {
        match self {
            Self::Wolf => 6.2,
            Self::Fox => 6.8,
            Self::Lion => 6.5,
            Self::Deer => 8.5,
        }
    }

    pub fn claws(self) -> Option<Weapon> {
        let (damage, seconds, reach, push) = match self {
            Self::Wolf => (15.0, 0.70, 2.0, 2.0),
            Self::Lion => (32.0, 0.95, 2.4, 7.0),
            _ => return None,
        };
        let style = Style::Swing;
        Some(Weapon { style, damage, chop: 0, mine: 0, seconds, reach, push, power: None })
    }

    /// What is left of them for whoever has a knife.
    pub fn gives(self, antlers: bool) -> Vec<(Item, u32)> {
        let meat = match self {
            Self::Wolf => 1,
            Self::Fox => 0,
            Self::Lion => 3,
            Self::Deer => 3,
        };
        let mut all = vec![(Item::Pelt(self), 1)];
        all.extend((meat > 0).then_some((Item::RawMeat, meat)));
        all.extend(antlers.then_some((Item::Antlers, 1)));
        all
    }

    fn size(self) -> Size {
        let (half, radius) = match self {
            Self::Wolf => (0.42, 0.26),
            Self::Fox => (0.21, 0.15),
            Self::Lion => (0.56, 0.36),
            Self::Deer => (0.66, 0.30),
        };
        Size { half, radius }
    }

    /// Half as wide as the trunk, which is how high they lie when dead.
    fn girth(self) -> f32 {
        match self {
            Self::Wolf => 0.14,
            Self::Fox => 0.07,
            Self::Lion => 0.21,
            Self::Deer => 0.18,
        }
    }
}

/// The order of bones in `art/beasts.py`.
const BONES: usize = 20;
mod bone {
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
}

struct Kind {
    parents: [Option<usize>; BONES],
    joints: [Vec3; BONES],
    binds: Handle<SkinnedMeshInverseBindposes>,
    /// Without antlers, and with them.
    meshes: [[Handle<Mesh>; LEVELS]; 2],
}

#[derive(Resource)]
pub struct Beasts(HashMap<Species, Kind>);

type Sculpted = (Species, Vec<(Option<usize>, Vec3)>, Vec<Vec<Level>>);

fn read() -> Vec<Sculpted> {
    let path = terrain::asset("beasts.bin");
    let file = std::fs::read(&path).unwrap_or_else(|e| {
        panic!("can't read {}: {e}. Make it with art/beasts.py", path.display())
    });
    let mut r = Reader(&file);
    assert_eq!(&r.bytes::<4>(), b"BST1", "beasts.bin is not what it should be");
    assert_eq!([r.number(), r.number()], [BONES, Species::ALL.len()]);
    Species::ALL
        .map(|species| {
            assert_eq!(r.name(), format!("{species:?}").to_lowercase());
            let parts = r.number();
            let joints = (0..BONES).map(|_| r.joint()).collect();
            (species, joints, (0..parts).map(|_| r.part().2).collect())
        })
        .into()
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
            parents: std::array::from_fn(|i| joints[i].0),
            joints: std::array::from_fn(|i| joints[i].1),
            binds: binds.add(SkinnedMeshInverseBindposes::from(inverse)),
            meshes: [1, 2].map(mesh),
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
    joints: [Entity; BONES],
    pose: Pose,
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
    let material = MeshMaterial3d(materials.beasts.clone());
    commands.queue(move |world: &mut World| {
        let kind = &world.resource::<Beasts>().0[&species];
        let (parents, joints) = (kind.parents, kind.joints);
        let levels = kind.meshes[(male && species == Species::Deer) as usize].clone();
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
        let long = hips.z.abs().max(1.2 * joints[bone::JAW].z.abs()) + 0.6;
        let room = Vec3::new(long, joints[bone::HEAD].y + 0.9, long);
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
        let mut all = [body; BONES];
        for i in 0..BONES {
            let (parent, at) = match parents[i] {
                Some(parent) => (all[parent], joints[i] - joints[parent]),
                None => (body, joints[i] - Vec3::Y * size.half),
            };
            let place = Transform::from_translation(at);
            all[i] = world.spawn((place, Visibility::default(), ChildOf(parent))).id();
        }
        world.entity_mut(body).insert(SkinnedMesh { inverse_bindposes, joints: all.to_vec() });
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
}

impl Default for Pose {
    fn default() -> Self {
        Self { shift: Vec3::ZERO, turn: [Quat::IDENTITY; BONES] }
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
            _ => t[bone::JAW] = up(-0.14 * smoothstep(1.5, 4.0, speed)),
        }
        let wag = (idle * 1.3).sin() * 0.16 + (stride).sin() * 0.10 * going;
        let raised = match species {
            Species::Deer => 1.6 * smoothstep(4.0, 7.0, speed),
            _ => -0.75 * smoothstep(1.0, 5.0, speed),
        };
        // It points back, so that lifting it is the other way round.
        t[bone::TAIL] = up(-raised.abs()) * aside(wag);
        t[bone::TAIL + 1] = aside(wag * 1.4);
        let rise = (stride * 2.0).cos() * 0.012 * trot + (stride - 0.9).cos() * 0.055 * gallop;
        // Legs that point away from below reach less far down.
        let sink = far * far * 0.17 * (1.0 - 0.6 * gallop);
        pose.shift = Vec3::Y * (rise - sink) * leg;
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
            (Species::Lion, 0 | 1) => {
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
            (Species::Lion, _) | (_, 2) => {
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

#[allow(clippy::type_complexity)]
fn animate(
    mut beasts: Query<(Entity, &mut Character, &LinearVelocity, &Transform, &mut Frame)>,
    bodies: Query<(&ViewVisibility, &Figure)>,
    kinds: Option<Res<Beasts>>,
    mut steps: MessageWriter<Step>,
    mut joints: Query<&mut Transform, Without<Character>>,
    time: Res<Time>,
    mut frame: Local<u32>,
) {
    let Some(kinds) = kinds else { return };
    *frame = frame.wrapping_add(1);
    for (entity, mut beast, velocity, place, mut rig) in &mut beasts {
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
            let ahead = place.rotation * Vec3::NEG_Z * leg * 0.8;
            let [front, behind] = [ahead, -ahead].map(|d| {
                let p = place.translation + d;
                terrain::height(p.x, p.z)
            });
            let slope = ((front - behind) / (leg * 1.6)).atan().clamp(-0.6, 0.6);
            let slope = if beast.grounded { slope } else { 0.0 };
            body.rotation = body.rotation.slerp(up(slope), ease(8.0));
            body.translation.y = 0.0;
            let idle = time.elapsed_secs() + rig.body.index_u32() as f32 * 1.7;
            rig.pose.blend(&Pose::moving(species, leg, beast.stride, speed, idle), ease(14.0));
            shown = rig.pose;
            if let Some(t) = beast.swing() {
                shown.striking(species, leg, beast.blows(), t);
            }
        }
        for (i, &joint) in rig.joints.iter().enumerate() {
            if let Ok(mut joint) = joints.get_mut(joint) {
                joint.rotation = shown.turn[i];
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
    if (wilds.wait > 0.0 && wilds.force.is_none()) || terrain::on_island(at.xz()) {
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
            if rng.unit() < 0.72 { Species::Wolf } else { Species::Lion }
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
            && terrain::forest(p.x, p.y) > 0.3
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
        Species::Wolf => 1 + rng.index(3),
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

/// Whether an animal is just passing its time.
pub fn at_ease(npc: &Npc) -> bool {
    npc.foe.is_none() && !matches!(npc.mind, Mind::Flee(_)) && npc.side != Side::Friend
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animals_have_all_their_bones() {
        for (species, joints, parts) in read() {
            assert_eq!(parts.len(), if species == Species::Deer { 2 } else { 1 });
            for (i, (parent, at)) in joints.iter().enumerate() {
                assert!(parent.is_none_or(|p| p < i), "{species:?} {i}");
                assert!(at.y > 0.0 && at.y < 2.0, "{species:?} {i} is at {at}");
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
