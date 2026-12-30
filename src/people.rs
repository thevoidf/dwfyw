//! Bodies: how people look, move and are animated. Used by the player and by
//! everyone else.

use crate::{
    Layer,
    body::{self, BONES, LEVELS, MIDDLE, PALM, Skeleton, bone},
    items::{Cut, Item, ItemModels, Style},
    player::Player,
    pose::{Fighting, Gait, Pose, SWING_IMPACT, Stance, fallen, loose_grip},
    terrain::{self, Rng, keep_inside},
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
use std::f32::consts::{FRAC_PI_2, PI};

pub const RADIUS: f32 = 0.32;
pub const HEIGHT: f32 = 1.8;
const JUMP_SPEED: f32 = 5.6;
const GRAVITY: f32 = 16.0;
/// Ground steeper than this (as the Y of its normal) can't be stood on.
const MIN_GROUND_NORMAL: f32 = 0.6;
/// The highest edge that can be walked onto. Lower than a bench.
const STEP_HEIGHT: f32 = 0.34;
/// How far away the simpler versions of a body take over.
const FAR: [f32; LEVELS - 1] = [11.0, 32.0];
/// Seconds that someone keeps their weapon up after a blow.
const ALERT: f32 = 2.5;
/// Seconds it takes to raise a weapon against a blow.
const GUARD: f32 = 0.14;

pub fn plugin(app: &mut App) {
    app.add_message::<Strike>()
        .add_message::<Step>()
        .add_systems(FixedUpdate, walk)
        .add_systems(Update, (swing, animate, simplify, show_held).chain().in_set(BodySystems));
}

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct BodySystems;

/// Sent at the moment someone's swing would connect.
#[derive(Message)]
pub struct Strike(pub Entity);

/// Sent whenever someone puts a foot down.
#[derive(Message)]
pub struct Step(pub Entity);

/// How much room someone takes.
#[derive(Clone, Copy, Debug)]
pub struct Size {
    /// From their feet to their middle.
    pub half: f32,
    pub radius: f32,
}

impl Default for Size {
    fn default() -> Self {
        Self { half: HEIGHT * 0.5, radius: RADIUS }
    }
}

#[derive(Component, Default)]
pub struct Character {
    pub size: Size,
    /// Goes on all fours, and turns with all of its body.
    pub beast: bool,
    pub yaw: f32,
    /// Where they want to go: a horizontal velocity.
    pub wish: Vec3,
    pub jump: bool,
    pub grounded: bool,
    /// Seconds into the current swing, and how long it takes.
    swing: Option<(f32, f32)>,
    /// Counts their blows, which take turns.
    blow: usize,
    fighting: Fighting,
    /// Seconds left of holding their weapon up.
    alert: f32,
    pub stride: f32,
    pub dead: bool,
    /// Seconds left of holding out the left hand to cast something.
    pub gesture: f32,
    /// How their weapon is used.
    pub style: Style,
    /// How far a bow is drawn, 0..1.
    pub draw: f32,
    /// Wants to stop blows with whatever they hold.
    pub blocking: bool,
    /// How far they have raised it to do that, 0..1.
    guard: f32,
    /// Sitting on something. They don't walk or fall then.
    pub seated: bool,
    /// Which way what they ride is turned. Only their head turns freely then.
    pub riding: Option<Quat>,
    /// Walks with stiff arms, as the dead do.
    pub undead: bool,
    /// Seconds left of being half frozen.
    pub chill: f32,
}

impl Character {
    /// Something on four legs.
    pub fn beast(yaw: f32, size: Size) -> Self {
        Self { yaw, size, beast: true, ..default() }
    }

    pub fn attack(&mut self, seconds: f32) {
        if self.swing.is_none() && self.style.ammo().is_none() {
            self.swing = Some((0.0, seconds));
            self.blow = self.blow.wrapping_add(1);
            self.alert = seconds + ALERT;
        }
    }

    /// How far their blow has come, 0..1.
    pub fn swing(&self) -> Option<f32> {
        self.swing.map(|(at, total)| at / total)
    }

    /// The share of a blow from ahead that doesn't get through.
    pub fn stops(&self) -> f32 {
        let up = self.guard > 0.5 && !self.swinging() && self.gesture <= 0.0 && !self.dead;
        if up && self.style.ammo().is_none() { self.fighting.stops() } else { 0.0 }
    }

    /// How many blows there were before this one.
    pub fn blows(&self) -> usize {
        self.blow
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

    /// Which of their blows this is.
    pub fn blow(&self) -> usize {
        self.blow % self.fighting.blows()
    }

    /// How they hold their arms, if it isn't just hanging down.
    pub fn stance(&self) -> Option<Stance> {
        if self.gesture > 0.0 {
            Some(Stance::casting())
        } else if self.draw > 0.0 {
            Some(Stance::shooting(self.style, self.draw))
        } else if self.swinging()
            || (self.alert > 0.0 || self.guard > 0.0) && self.style.ammo().is_none()
        {
            let t = self.swing.map(|(at, total)| at / total);
            let mut stance = Stance::new(self.fighting, self.blow, t);
            if !self.swinging() {
                stance.raise(self.fighting, self.guard);
            }
            Some(stance)
        } else {
            None
        }
    }

    /// What their hands do while they wait to fight.
    pub fn waiting(&self) -> Stance {
        if self.style.ammo().is_some() {
            return Stance::shooting(self.style, 0.0);
        }
        Stance::new(self.fighting, self.blow, None)
    }
}

#[derive(Component, Default)]
pub struct Held(pub Option<Item>);

#[derive(Component)]
pub struct Rig {
    pub body: Entity,
    joints: [Entity; BONES],
    /// What they hold hangs from this.
    pub hand: Entity,
    pub bones: Skeleton,
    pose: Pose,
    /// How much of a fighting stance they are in, 0..1.
    ready: f32,
}

impl Rig {
    /// What moves with one of their bones.
    pub fn joint(&self, bone: usize) -> Entity {
        self.joints[bone]
    }
}

/// Someone's body in all its versions, from close by to far away.
#[derive(Component)]
pub struct Figure {
    levels: [Handle<Mesh>; LEVELS],
    pub shown: usize,
}

impl Figure {
    pub fn new(levels: [Handle<Mesh>; LEVELS]) -> Self {
        Self { levels, shown: 0 }
    }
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
    /// Good cloth, with fur and gold on it.
    Noble,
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
    pub undead: bool,
    /// The colour of their hood, if it isn't that of the rest.
    pub hood: Option<Vec3>,
    pub barefoot: bool,
    pub woman: bool,
    /// Nothing else is left of them.
    pub bones: bool,
    /// Without any clothes over those.
    pub bare: bool,
    /// The colour of the cloth around their head, as sailors wear it.
    pub kerchief: Option<Vec3>,
    /// Decides about their features and build.
    pub face: u32,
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
    /// Nobody in particular.
    pub fn plain(outfit: Outfit) -> Self {
        Self {
            skin: SKINS[0],
            hair_color: HAIR_COLORS[1],
            hair: Hair::Short,
            beard: false,
            cloth: CLOTHS[0],
            outfit,
            helm: false,
            undead: false,
            hood: None,
            barefoot: false,
            woman: false,
            bones: false,
            bare: false,
            kerchief: None,
            face: 0,
        }
    }

    pub fn random(rng: &mut Rng, outfit: Outfit, woman: bool) -> Self {
        let hair = match rng.index(8) {
            0..3 => Hair::Short,
            3..6 => Hair::Long,
            6 if !woman => Hair::Bald,
            _ => Hair::Hood,
        };
        Self {
            skin: SKINS[rng.index(SKINS.len())] * rng.range(0.85, 1.1),
            hair_color: HAIR_COLORS[rng.index(HAIR_COLORS.len())],
            hair,
            beard: rng.unit() < 0.55 && !woman,
            cloth: CLOTHS[rng.index(CLOTHS.len())] * rng.range(0.7, 1.2),
            woman,
            face: rng.index(1 << 20) as u32,
            ..Self::plain(outfit)
        }
    }
}

impl From<Cut> for Outfit {
    fn from(cut: Cut) -> Self {
        match cut {
            Cut::Apron => Self::Apron,
            Cut::Robe => Self::Robe,
            Cut::Noble => Self::Noble,
            _ => Self::Tunic,
        }
    }
}

fn figure(meshes: &mut Assets<Mesh>, look: &Look) -> Figure {
    Figure::new(body::whole(look).map(|mesh| meshes.add(mesh)))
}

/// Changes what someone is wearing.
pub fn redress(commands: &mut Commands, meshes: &mut Assets<Mesh>, rig: &Rig, look: &Look) {
    let figure = figure(meshes, look);
    commands.entity(rig.body).insert((Mesh3d(figure.levels[0].clone()), figure));
}

/// The middle of a body, compared to that of what collides.
const STANDS: f32 = MIDDLE - HEIGHT * 0.5;

/// Spawns a person standing on `feet`.
pub fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    binds: &mut Assets<SkinnedMeshInverseBindposes>,
    materials: &Materials,
    look: &Look,
    feet: Vec3,
    yaw: f32,
    held: Option<Item>,
) -> Entity {
    let root = commands
        .spawn((
            Character { yaw, undead: look.undead, ..default() },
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
    let bones = Skeleton::new(look);
    let figure = figure(meshes, look);
    let body = commands
        .spawn((
            Mesh3d(figure.levels[0].clone()),
            figure,
            MeshMaterial3d(materials.people.clone()),
            Transform::from_xyz(0.0, STANDS, 0.0).with_rotation(Quat::from_rotation_y(yaw)),
            // Room for everything they do with their arms and legs.
            Aabb::from_min_max(Vec3::new(-0.95, -1.0, -0.95), Vec3::new(0.95, 1.3, 0.95)),
            NoAutoAabb,
            ChildOf(root),
        ))
        .id();
    let mut joints = [body; BONES];
    for i in 0..BONES {
        let (parent, at) = match bones.parents[i] {
            Some(parent) => (joints[parent], bones.offsets[i]),
            None => (body, bones.offsets[i] - Vec3::Y * MIDDLE),
        };
        joints[i] = commands
            .spawn((Transform::from_translation(at), Visibility::default(), ChildOf(parent)))
            .id();
    }
    let inverse_bindposes = binds.add(SkinnedMeshInverseBindposes::from(bones.binds.clone()));
    commands.entity(body).insert(SkinnedMesh { inverse_bindposes, joints: joints.to_vec() });
    let hand = commands
        .spawn((
            Transform::from_translation(PALM).with_rotation(loose_grip()),
            Visibility::default(),
            ChildOf(joints[bone::ARMS[1] + 2]),
        ))
        .id();
    let pose = Pose::default();
    commands.entity(root).insert(Rig { body, joints, hand, bones, pose, ready: 0.0 });
    root
}

fn show_held(
    mut commands: Commands,
    mut changed: Query<(&Held, &Rig, &mut Character), Changed<Held>>,
    models: Res<ItemModels>,
) {
    for (held, rig, mut character) in &mut changed {
        character.style = held.0.and_then(Item::weapon).map_or(Style::Swing, |w| w.style);
        character.fighting = Fighting::with(held.0, character.undead);
        character.swing = None;
        character.alert = 0.0;
        character.guard = 0.0;
        let mut hand = commands.entity(rig.hand);
        match held.0.and_then(|item| models.in_hand(item)) {
            Some(model) => hand.insert(model),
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
    radius: f32,
) -> Option<f32> {
    let reach = radius + 0.1;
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

pub fn walk(
    mut people: Query<(&mut Character, &mut Transform, &mut LinearVelocity, &Collider)>,
    mover: MoveAndSlide,
    space: SpatialQuery,
    time: Res<Time>,
) {
    let solid = SpatialQueryFilter::from_mask(Layer::World);
    let dt = time.delta_secs();
    for (mut person, mut transform, mut velocity, collider) in &mut people {
        let jump = std::mem::take(&mut person.jump);
        if person.chill > 0.0 {
            person.chill -= dt;
        }
        let Size { half, radius } = person.size;
        if person.beast && !person.dead {
            let goal = Quat::from_rotation_y(person.yaw);
            transform.rotation = transform.rotation.slerp(goal, 1.0 - (-9.0 * dt).exp());
        }
        if person.seated && !person.dead {
            velocity.0 = Vec3::ZERO;
            continue;
        }
        // Most people are standing about somewhere, and need no working out.
        let still = person.wish == Vec3::ZERO && velocity.xz().length_squared() < 1e-3;
        if person.grounded && still && !jump && velocity.y.abs() < 1.1 {
            velocity.0 = Vec3::ZERO;
            continue;
        }
        let wish = if person.dead { Vec3::ZERO } else { person.wish };
        let wish = if person.chill > 0.0 { wish * 0.4 } else { wish };
        // What is longer than it is wide would get stuck on everything.
        let upright;
        let (collider, rotation) = if person.beast {
            upright = Collider::capsule(radius, (half * 2.0 - radius * 2.0).max(0.02));
            (&upright, Quat::IDENTITY)
        } else {
            (collider, transform.rotation)
        };
        // Look for ground just below the feet, unless on the way up from a jump.
        let ground = (velocity.y < 1.0 || person.grounded)
            .then(|| {
                space.cast_shape(
                    &Collider::sphere(radius * 0.95),
                    (transform.translation - Vec3::Y * (half - radius)).real(),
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
                let feet = transform.translation - Vec3::Y * half;
                step_ahead(&space, &solid, feet, way, ground.map(|hit| hit.normal1), radius)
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
            rotation,
            velocity.0,
            time.delta(),
            &MoveAndSlideConfig::default(),
            &solid,
            |_| MoveAndSlideHitResponse::Accept,
        );
        let mut position = moved.position.f32();
        let from = transform.translation.xz();
        let on_foot = position.y - half < terrain::height(from.x, from.y) + 0.3;
        let kept = keep_inside(from, position.xz(), on_foot);
        (position.x, position.z) = (kept.x, kept.y);
        transform.translation = position;
        velocity.0 = moved.projected_velocity;
    }
}

/// Shows a simpler body from further away.
fn simplify(
    camera: Single<&GlobalTransform, With<Camera3d>>,
    mut figures: Query<(&mut Figure, &mut Mesh3d, &GlobalTransform)>,
) {
    let eye = camera.translation();
    for (mut figure, mut mesh, at) in &mut figures {
        let far = at.translation().distance(eye);
        // Whoever stands right at the edge shouldn't change all the time.
        let level = FAR
            .iter()
            .enumerate()
            .filter(|&(i, &edge)| far > if figure.shown > i { edge * 0.92 } else { edge })
            .count();
        if level != figure.shown {
            figure.shown = level;
            mesh.0 = figure.levels[level].clone();
        }
    }
}

#[allow(clippy::type_complexity)]
fn animate(
    mut people: Query<(Entity, &mut Character, &LinearVelocity, &mut Rig, Has<Player>)>,
    bodies: Query<(&ViewVisibility, &Figure)>,
    mut steps: MessageWriter<Step>,
    mut joints: Query<&mut Transform, Without<Character>>,
    time: Res<Time>,
    mut frame: Local<u32>,
) {
    let dt = time.delta_secs();
    *frame = frame.wrapping_add(1);
    for (entity, mut person, velocity, mut rig, player) in &mut people {
        let rig = &mut *rig;
        let speed = velocity.xz().length();
        let ahead = person.forward();
        let way = Vec2::new(
            velocity.xz().dot(Vec2::new(-ahead.z, ahead.x)),
            velocity.xz().dot(ahead.xz()),
        ) / speed.max(0.01);
        if person.grounded && !person.dead {
            let before = person.stride;
            // Walking backwards, everything goes the other way.
            let back = if way.y < -0.3 { -1.0 } else { 1.0 };
            person.stride += back * speed * dt * (2.3 - 0.09 * speed);
            // A foot comes down every half cycle.
            if (before / PI).floor() != (person.stride / PI).floor() && speed > 0.4 {
                steps.write(Step(entity));
            }
        }
        person.gesture = (person.gesture - dt).max(0.0);
        person.alert = (person.alert - dt).max(0.0);
        let raise = if person.blocking && !person.swinging() { dt } else { -dt };
        person.guard = (person.guard + raise / GUARD).clamp(0.0, 1.0);

        // Whoever is out of sight or far away doesn't need as much care.
        let mut dt = dt;
        if let Ok((seen, figure)) = bodies.get(rig.body)
            && !player
        {
            let every = if !seen.get() { 8 } else { [1, 1, 3][figure.shown] };
            if !(*frame + entity.index_u32()).is_multiple_of(every) {
                continue;
            }
            dt *= every as f32;
        }
        let ease = |speed: f32| 1.0 - (-speed * dt).exp();
        let Ok(mut body) = joints.get_mut(rig.body) else { continue };
        if person.dead {
            let on_the_back = entity.index_u32().is_multiple_of(2);
            let fall = if on_the_back { FRAC_PI_2 * 0.98 } else { -FRAC_PI_2 * 0.98 };
            let goal = Quat::from_rotation_y(person.yaw) * Quat::from_rotation_x(fall);
            if body.rotation.angle_between(goal) < 0.002 && rig.ready == 0.0 {
                continue;
            }
            body.rotation = body.rotation.slerp(goal, ease(6.0));
            body.translation.y = body.translation.y.lerp(-0.765, ease(6.0));
            rig.ready = 0.0;
            rig.pose.blend(&fallen(on_the_back), ease(7.0));
        } else {
            body.rotation = match person.riding {
                Some(turn) => turn,
                None => body.rotation.slerp(Quat::from_rotation_y(person.yaw), ease(18.0)),
            };
            let astride = person.riding.map(|turn| {
                let ahead = turn * Vec3::NEG_Z;
                angle_between((-ahead.x).atan2(-ahead.z), person.yaw)
            });
            body.translation.y = STANDS;
            let gait = Gait {
                stride: person.stride,
                speed,
                way,
                grounded: person.grounded,
                seated: person.seated,
                astride,
                undead: person.undead,
                idle: time.elapsed_secs() * 1.1 + rig.body.index_u32() as f32,
            };
            // The stance is kept apart from the rest, so that blows stay as
            // quick as they should be.
            let stance = person.stance();
            let goal = if stance.is_some() { 1.0 } else { 0.0 };
            rig.ready += (goal - rig.ready) * ease(if stance.is_some() { 16.0 } else { 6.0 });
            rig.pose.blend(&gait.pose(), ease(14.0));
            if rig.ready < 0.01 {
                rig.ready = 0.0;
            }
        }
        let mut shown = rig.pose;
        if rig.ready > 0.0 {
            let stance = person.stance().unwrap_or_else(|| person.waiting());
            let mut fighting = rig.pose;
            let still = if person.seated { 0.0 } else { 1.0 - (speed / 2.5).min(1.0) };
            stance.apply(&mut fighting, &rig.bones, still);
            shown.blend(&fighting, rig.ready);
        }
        for (i, &joint) in rig.joints.iter().enumerate() {
            if let Ok(mut joint) = joints.get_mut(joint) {
                joint.rotation = shown.turn[i];
                if i == bone::PELVIS {
                    joint.translation = rig.bones.offsets[i] - Vec3::Y * MIDDLE + shown.shift;
                }
            }
        }
        if let Ok(mut hand) = joints.get_mut(rig.hand) {
            hand.rotation = shown.grip;
        }
    }
}

/// The shortest turn from one heading to another.
pub fn angle_between(from: f32, to: f32) -> f32 {
    (to - from + PI).rem_euclid(PI * 2.0) - PI
}
