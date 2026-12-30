//! Animals to ride: a donkey and a horse near the village, and a dragon by the
//! castle. They are `Character`s without an `Npc`, so nobody hunts them, and
//! nothing can hurt them. They wait wherever they are left.

use crate::{
    Layer, Life, Screen,
    beast::{self, Species},
    interact::{InteractSystems, Target},
    npc::Npc,
    people::{self, Character, HEIGHT, angle_between},
    player::{Controls, Notices, Player},
    terrain::{self, on_ground},
    textures::Materials,
    world::WorldReset,
};
use avian3d::{math::*, prelude::*};
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

pub fn plugin(app: &mut App) {
    app.init_resource::<Riding>()
        .add_message::<Voice>()
        .add_systems(OnEnter(Screen::Menu), stable.after(WorldReset))
        .add_systems(OnEnter(Screen::Playing), |mut riding: ResMut<Riding>| {
            *riding = Riding::default();
        })
        .add_systems(
            FixedUpdate,
            (drive.before(people::walk), (fly, sit).chain().after(people::walk)),
        )
        .add_systems(
            Update,
            get_on_or_off.after(InteractSystems).run_if(in_state(Screen::Playing)),
        );
}

/// Where they wait when a life begins, and which way they look.
pub const STABLE: [(Species, Vec2, f32); 3] = [
    (Species::Donkey, Vec2::new(-133.5, -7.5), 2.6),
    (Species::Horse, Vec2::new(-138.0, -7.0), 3.5),
    // Outside the walls, beside the road to the gate.
    (Species::Dragon, Vec2::new(141.0, 15.0), 1.1),
];

/// How far a flight may go, and how high.
const SKY: [Vec3; 2] = [Vec3::new(-495.0, 0.0, -368.0), Vec3::new(368.0, 85.0, 368.0)];
/// Rises and sinks this fast, in metres per second.
const CLIMB: f32 = 9.0;
/// Metres above the water that a dragon stays.
const SPRAY: f32 = 0.7;

#[derive(Component)]
pub struct Mount {
    pub species: Species,
    pub ridden: bool,
    pub flying: bool,
    /// How the body is tilted, by a slope or in flight.
    pub lean: Quat,
    /// How far along the beat of the wings is, and how hard they work, 0..1.
    pub beat: f32,
    pub effort: f32,
    /// Metres per second that it has worked up to on the ground.
    pace: f32,
    /// How it moves through the air.
    air: Vec3,
    /// Seconds since it took off.
    aloft: f32,
}

/// What the player rides.
#[derive(Resource, Default)]
pub struct Riding {
    pub on: Option<Entity>,
    /// They have been told how to, on the ground and in the air.
    told: [bool; 2],
}

/// What can be heard of them besides their feet.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    Flap,
    Roar,
}

/// How fast they go, unhurried and hurried. On foot that is 3.8 and 7.
pub fn gaits(species: Species, flying: bool) -> [f32; 2] {
    match species {
        Species::Donkey => [4.8, 8.0],
        Species::Dragon if flying => [17.0, 27.0],
        Species::Dragon => [4.0, 8.0],
        _ => [7.5, 13.5],
    }
}

/// Where the rider's hips are, from the middle of what stands on the ground.
fn saddle(species: Species) -> Vec3 {
    let at = match species {
        Species::Donkey => Vec3::new(0.0, 1.29, -0.02),
        Species::Dragon => Vec3::new(0.0, 2.21, -0.74),
        _ => Vec3::new(0.0, 1.65, -0.02),
    };
    at - Vec3::Y * species.size().half
}

/// How much further back the camera has to be to see all of them.
pub fn camera_offset(species: Species) -> Vec3 {
    match species {
        Species::Donkey => Vec3::new(0.7, 0.35, 3.9),
        Species::Dragon => Vec3::new(0.0, 1.9, 9.5),
        _ => Vec3::new(0.8, 0.45, 4.6),
    }
}

fn stable(mut commands: Commands, materials: Res<Materials>) {
    for (species, at, yaw) in STABLE {
        let feet = on_ground(at.x, at.y);
        let entity = beast::spawn(&mut commands, &materials, species, true, feet, yaw);
        commands.entity(entity).insert((
            Life,
            Name::new(species.name(true)),
            Mount {
                species,
                ridden: false,
                flying: false,
                lean: Quat::IDENTITY,
                beat: 0.0,
                effort: 0.0,
                pace: 0.0,
                air: Vec3::ZERO,
                aloft: 0.0,
            },
        ));
    }
}

/// What the rider asks for: ahead and to the right, -1..1, up, and to hurry.
fn reins(keys: &ButtonInput<KeyCode>, controls: &Controls) -> (Vec2, f32, bool) {
    if !controls.active() {
        return (Vec2::ZERO, 0.0, false);
    }
    let axis = |plus, minus| keys.pressed(plus) as i8 as f32 - keys.pressed(minus) as i8 as f32;
    (
        Vec2::new(axis(KeyCode::KeyD, KeyCode::KeyA), axis(KeyCode::KeyW, KeyCode::KeyS)),
        axis(KeyCode::Space, KeyCode::ControlLeft),
        keys.pressed(KeyCode::ShiftLeft),
    )
}

/// Says where mounts on the ground want to go.
fn drive(
    mut mounts: Query<(Entity, &mut Mount, &mut Character, &Transform), Without<Player>>,
    player: Query<&Character, With<Player>>,
    riding: Res<Riding>,
    controls: Res<Controls>,
    keys: Res<ButtonInput<KeyCode>>,
    mut voices: MessageWriter<Voice>,
    time: Res<Time>,
) {
    let dt = time.delta_secs();
    for (entity, mut mount, mut body, place) in &mut mounts {
        let rider = player.single().ok().filter(|me| riding.on == Some(entity) && !me.dead);
        mount.ridden = rider.is_some();
        if mount.flying {
            continue;
        }
        let slope = if body.grounded { beast::slope(place, 1.25) } else { 0.0 };
        let level = Quat::from_rotation_x(slope);
        mount.lean = mount.lean.slerp(level, 1.0 - (-8.0 * dt).exp());
        body.wish = Vec3::ZERO;
        let Some(rider) = rider else {
            mount.pace = 0.0;
            continue;
        };
        let (way, up, hurry) = reins(&keys, &controls);
        if up > 0.0 && mount.species == Species::Dragon {
            mount.flying = true;
            mount.aloft = 0.0;
            mount.air = body.forward() * mount.pace + Vec3::Y * CLIMB * 0.8;
            body.seated = true;
            body.grounded = false;
            voices.write(Voice::Roar);
            continue;
        }
        body.jump = up > 0.0;
        let speeds = gaits(mount.species, false);
        let mut goal = 0.0;
        if way.y < 0.0 && way.x == 0.0 {
            goal = -1.7;
        } else if way != Vec2::ZERO {
            // It turns to where the rider looks, or to one side of that.
            let aside = if way.y > 0.0 { FRAC_PI_4 } else { FRAC_PI_2 };
            let turn = angle_between(body.yaw, rider.yaw - way.x * aside);
            let quick = 3.4 - 0.10 * mount.pace.max(0.0);
            body.yaw = (body.yaw + turn.clamp(-quick * dt, quick * dt)).rem_euclid(TAU);
            goal = speeds[hurry as usize] * turn.cos().max(0.12);
        }
        // Heavy animals take a while to get going, and less to stop.
        let ease = if goal.abs() < mount.pace.abs() { 3.0 } else { 1.7 };
        mount.pace += (goal - mount.pace) * (1.0 - (-ease * dt).exp());
        if goal == 0.0 && mount.pace.abs() < 0.15 {
            mount.pace = 0.0;
        }
        body.wish = body.forward() * mount.pace;
    }
}

/// Moves those that are in the air.
fn fly(
    mut mounts: Query<
        (&mut Mount, &mut Character, &mut Transform, &mut LinearVelocity),
        Without<Player>,
    >,
    player: Query<(&Player, &Character)>,
    controls: Res<Controls>,
    keys: Res<ButtonInput<KeyCode>>,
    mover: MoveAndSlide,
    space: SpatialQuery,
    mut voices: MessageWriter<Voice>,
    time: Res<Time>,
) {
    let dt = time.delta_secs();
    let solid = SpatialQueryFilter::from_mask(Layer::World);
    for (mut mount, mut body, mut place, mut velocity) in &mut mounts {
        if !mount.flying {
            continue;
        }
        let rider = player.single().ok().filter(|_| mount.ridden);
        let (way, up, hurry) =
            if rider.is_some() { reins(&keys, &controls) } else { (Vec2::ZERO, -1.0, false) };
        let (yaw, pitch) = rider.map_or((body.yaw, 0.0), |(me, look)| (look.yaw, me.pitch));
        // A glance up or down doesn't change the course.
        let pitch = pitch.signum() * (pitch.abs() - 0.10).max(0.0);
        let turn = angle_between(body.yaw, yaw);
        body.yaw = (body.yaw + turn * (1.0 - (-2.2 * dt).exp())).rem_euclid(TAU);
        let ahead = body.forward();
        let speed = if way.y > 0.0 { gaits(mount.species, true)[hurry as usize] } else { 0.0 };
        let mut goal = (ahead * pitch.cos() + Vec3::Y * pitch.sin()) * speed;
        goal += ahead * way.y.min(0.0) * 4.0 + ahead.cross(Vec3::Y) * way.x * 6.0;
        goal.y += up * CLIMB;
        mount.air = mount.air.lerp(goal, 1.0 - (-1.7 * dt).exp());

        let size = mount.species.size();
        let moved = mover.move_and_slide(
            &Collider::sphere(size.radius),
            place.translation.real(),
            Quat::IDENTITY,
            mount.air,
            time.delta(),
            &MoveAndSlideConfig::default(),
            &solid,
            |_| MoveAndSlideHitResponse::Accept,
        );
        mount.air = moved.projected_velocity;
        let mut at = moved.position.f32();
        let bottom = terrain::height(at.x, at.z);
        let low = (bottom + size.half).max(size.half + if bottom < -0.3 { SPRAY } else { 0.0 });
        let kept = at.clamp(SKY[0].with_y(low), SKY[1].with_y(SKY[1].y.max(low)));
        for axis in 0..3 {
            if kept[axis] != at[axis] {
                mount.air[axis] = 0.0;
            }
        }
        at = kept;
        place.translation = at;
        velocity.0 = mount.air;

        // Into the turn, and up or down with the nose.
        let level = mount.air.xz().length();
        let nose = mount.air.y.atan2(level + 9.0).clamp(-0.7, 0.7);
        let roll = (turn * 0.75).clamp(-0.6, 0.6) * (level / 12.0).min(1.0);
        let lean = Quat::from_rotation_x(nose) * Quat::from_rotation_z(roll);
        mount.lean = mount.lean.slerp(lean, 1.0 - (-3.5 * dt).exp());
        // Going down it only glides.
        let work = (0.62 + 0.09 * mount.air.y - 0.012 * level).clamp(0.12, 1.0);
        mount.effort += (work - mount.effort) * (1.0 - (-2.5 * dt).exp());
        let before = mount.beat;
        mount.beat += dt * (3.4 + 2.6 * mount.effort);
        if (before / TAU).floor() != (mount.beat / TAU).floor() && mount.effort > 0.3 {
            voices.write(Voice::Flap);
        }
        mount.aloft += dt;

        // It comes down wherever there is something to stand on.
        let below = space.cast_shape(
            &Collider::sphere(size.radius * 0.95),
            (at - Vec3::Y * (size.half - size.radius)).real(),
            Quat::IDENTITY,
            Dir3::NEG_Y,
            &ShapeCastConfig::from_max_distance(0.3),
            &solid,
        );
        let firm = below.is_some_and(|hit| hit.normal1.y > 0.7);
        if firm && up <= 0.0 && mount.aloft > 0.7 && mount.air.y < 1.0 && bottom > -0.3 {
            mount.flying = false;
            mount.pace = level.min(gaits(mount.species, false)[1]);
            body.seated = false;
            body.grounded = true;
            velocity.0 = velocity.0.with_y(0.0);
        }
    }
}

/// Keeps the rider in the saddle, whatever hits them.
fn sit(
    mounts: Query<(&Mount, &Transform), Without<Player>>,
    mut player: Query<(&mut Character, &mut Transform), With<Player>>,
    riding: Res<Riding>,
) {
    let Some((mount, place)) = riding.on.and_then(|on| mounts.get(on).ok()) else { return };
    let Ok((mut body, mut at)) = player.single_mut() else { return };
    if body.dead {
        body.riding = None;
        return;
    }
    let turn = place.rotation * mount.lean;
    body.seated = true;
    body.riding = Some(turn);
    at.translation = place.translation + turn * saddle(mount.species);
}

/// Somewhere to stand next to a mount, on its left if possible.
fn beside(space: &SpatialQuery, species: Species, place: &Transform) -> Vec3 {
    let filter = SpatialQueryFilter::from_mask(Layer::World);
    let size = species.size();
    let feet = place.translation.y - size.half;
    let body = Collider::capsule(0.3, HEIGHT - 0.7);
    let free = [0.65, 1.3, 2.2].into_iter().flat_map(|far| (0..8).map(move |i| (far, i))).find_map(
        |(far, i)| {
            let turn = Quat::from_rotation_y(i as f32 * PI / 4.0);
            let from =
                place.translation + place.rotation * turn * Vec3::NEG_X * (size.radius + far);
            let hit = space.cast_ray(from.real(), Dir3::NEG_Y, size.half + 1.2, true, &filter)?;
            let at = from - Vec3::Y * hit.distance.f32();
            let middle = at + Vec3::Y * (HEIGHT * 0.5 + 0.12);
            let room = space.shape_intersections(&body, middle.real(), Quat::IDENTITY, &filter);
            // Nobody gets off through a wall.
            let way = middle - place.translation;
            let open = Dir3::new(way).is_ok_and(|to| {
                space.cast_ray(place.translation.real(), to, way.length(), true, &filter).is_none()
            });
            let good = (at.y - feet).abs() < 1.1
                && at.y > -0.35
                && hit.normal.y > 0.7
                && terrain::inside(at.xz(), 0.2);
            (good && open && room.is_empty()).then_some(at)
        },
    );
    // Between rocks or on a steep bank there is still the room that the mount
    // takes up, since people walk through animals.
    free.unwrap_or(place.translation.with_y(feet))
}

fn get_on_or_off(
    keys: Res<ButtonInput<KeyCode>>,
    controls: Res<Controls>,
    mut target: ResMut<Target>,
    mounts: Query<(&Mount, &Transform), Without<Player>>,
    player: Single<
        (&mut Character, &mut Transform, &mut LinearVelocity),
        (With<Player>, Without<Npc>),
    >,
    mut riding: ResMut<Riding>,
    mut notices: ResMut<Notices>,
    space: SpatialQuery,
) {
    let (mut body, mut at, mut velocity) = player.into_inner();
    if !controls.active() || body.dead || !keys.just_pressed(KeyCode::KeyE) {
        return;
    }
    if let Some((mount, place)) = riding.on.and_then(|on| mounts.get(on).ok()) {
        if mount.flying {
            notices.push("Not up here. Left Ctrl flies down");
            return;
        }
        let spot = beside(&space, mount.species, place);
        riding.on = None;
        body.seated = false;
        body.riding = None;
        body.grounded = false;
        velocity.0 = Vec3::ZERO;
        at.translation = spot + Vec3::Y * (HEIGHT * 0.5 + 0.06);
        return;
    }
    let Some((entity, (mount, place))) = target.0.and_then(|t| Some((t, mounts.get(t).ok()?)))
    else {
        return;
    };
    if body.seated {
        return;
    }
    riding.on = Some(entity);
    target.0 = None;
    body.seated = true;
    velocity.0 = Vec3::ZERO;
    body.face(place.rotation * Vec3::NEG_Z);
    let flies = mount.species == Species::Dragon;
    if !std::mem::replace(&mut riding.told[flies as usize], true) {
        notices.push(if flies {
            "Space flies up and Left Ctrl down. W flies where you look, faster with Shift. Land to get off with E"
        } else {
            "W rides where you look, faster with Shift. Space jumps, and E gets off"
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mount_is_faster_than_the_last() {
        let [donkey, horse, ground, sky] = [
            gaits(Species::Donkey, false),
            gaits(Species::Horse, false),
            gaits(Species::Dragon, false),
            gaits(Species::Dragon, true),
        ];
        for i in 0..2 {
            assert!([3.8, 7.0][i] < donkey[i], "it is quicker to walk");
            assert!(donkey[i] < horse[i] && horse[i] < sky[i] && ground[i] < horse[i]);
        }
    }

    #[test]
    fn they_wait_on_open_and_level_ground() {
        for (species, at, _) in STABLE {
            assert!(terrain::normal(at.x, at.y).y > 0.93, "{species:?} stands on a slope");
            assert!(terrain::forest(at.x, at.y) < 0.35, "{species:?} is in the woods");
            assert!(!crate::world::indoors(at.x, at.y));
        }
        let [donkey, horse, dragon] = STABLE.map(|s| s.1);
        assert!(donkey.distance(terrain::START) < 14.0 && horse.distance(terrain::START) < 14.0);
        let far = dragon.distance(terrain::CITY.center);
        assert!((48.0..75.0).contains(&far), "{far} m from the middle of the city");
    }
}
