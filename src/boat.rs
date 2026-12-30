//! The boat by the jetty, and sailing it to the island and back.

use crate::{
    Layer, Life, Screen,
    buildings::Buildings,
    interact::{InteractSystems, Target},
    npc::{Npc, Side},
    people::{Character, HEIGHT, angle_between},
    player::{Controls, Notices, Player},
    terrain,
    textures::Materials,
    world::{self, WorldReset},
};
use avian3d::{math::*, prelude::*};
use bevy::prelude::*;
use std::f32::consts::{PI, TAU};

pub fn plugin(app: &mut App) {
    app.init_resource::<Voyage>()
        .add_systems(OnEnter(Screen::Menu), moor.after(WorldReset))
        .add_systems(OnEnter(Screen::Playing), |mut voyage: ResMut<Voyage>| {
            *voyage = Voyage::default();
        })
        .add_systems(FixedUpdate, sail)
        .add_systems(
            Update,
            (turn_along, look_for_land, get_in_or_out)
                .chain()
                .after(InteractSystems)
                .run_if(in_state(Screen::Playing)),
        );
}

const SPEED: f32 = 8.6;
/// How deep it lies in the water, with its keel at the origin.
const DRAUGHT: f32 = 0.42;
/// Water shallower than this stops it.
const SHALLOW: f32 = 0.55;
/// From the middle to the bow, and to the stern.
const LENGTH: f32 = 3.0;
/// Beyond this there is only more sea.
const SEA: [Vec2; 2] = [Vec2::new(-500.0, -372.0), Vec2::new(200.0, 372.0)];
/// How far somebody jumps to get ashore.
const LEAP: f32 = 9.0;

#[derive(Component, Default)]
pub struct Boat {
    /// Metres per second, backwards if below 0.
    pub speed: f32,
    yaw: f32,
}

/// Whether the player is out at sea.
#[derive(Resource, Default)]
pub struct Voyage {
    pub aboard: bool,
    /// Where they could get out.
    pub landing: Option<Vec3>,
    told: bool,
}

/// Sits on one of the benches.
#[derive(Component)]
pub struct Passenger(usize);

fn afloat(at: Vec2) -> Vec3 {
    Vec3::new(at.x, -DRAUGHT, at.y)
}

fn moor(mut commands: Commands, buildings: Res<Buildings>, materials: Res<Materials>) {
    let jetty = world::jetty();
    let place = (jetty * Vec3::new(2.5, 0.0, 6.6)).xz();
    let ahead = jetty.rotation * Vec3::Z;
    let yaw = ahead.x.atan2(ahead.z);
    let at = Transform::from_translation(afloat(place)).with_rotation(Quat::from_rotation_y(yaw));
    let boat = buildings.put(&mut commands, &materials, "sailboat", "Boat", at);
    commands.entity(boat).insert((
        Life,
        Boat { speed: 0.0, yaw },
        RigidBody::Kinematic,
        TransformInterpolation,
    ));
}

/// Whether a boat may go from one place to another. It can always leave a place
/// that is even worse.
fn clear(space: &SpatialQuery, boat: Entity, from: Transform, to: Transform) -> bool {
    let filter = SpatialQueryFilter::from_mask(Layer::World).with_excluded_entities([boat]);
    let hull = Collider::sphere(0.55);
    [LENGTH, 0.0, -LENGTH].into_iter().all(|along| {
        let [old, new] = [from, to].map(|t| t * Vec3::new(0.0, 0.0, along));
        let depth = |p: Vec3| -terrain::height(p.x, p.z);
        let inside = |p: Vec3| p.xz() == p.xz().clamp(SEA[0], SEA[1]);
        // Above the bottom, which is part of the world as well.
        let blocked = |p: Vec3| {
            let p = p.with_y(0.65).real();
            !space.shape_intersections(&hull, p, Quat::IDENTITY, &filter).is_empty()
        };
        (depth(new) > SHALLOW || depth(new) >= depth(old))
            && (inside(new) || !inside(old))
            && (!blocked(new) || blocked(old))
    })
}

#[allow(clippy::type_complexity)]
fn sail(
    boat: Single<(Entity, &mut Boat, &mut Transform), (Without<Character>, Without<Npc>)>,
    mut player: Query<(&mut Character, &mut Transform), (With<Player>, Without<Npc>)>,
    mut friends: Query<(&mut Character, &mut Transform, &Passenger), With<Npc>>,
    buildings: Res<Buildings>,
    voyage: Res<Voyage>,
    controls: Res<Controls>,
    keys: Res<ButtonInput<KeyCode>>,
    space: SpatialQuery,
    time: Res<Time>,
) {
    let (entity, mut boat, mut at) = boat.into_inner();
    let dt = time.delta_secs();
    let axis = |plus, minus| {
        if voyage.aboard && controls.active() {
            keys.pressed(plus) as i8 as f32 - keys.pressed(minus) as i8 as f32
        } else {
            0.0
        }
    };
    let ahead = axis(KeyCode::KeyW, KeyCode::KeyS);
    let goal = if ahead < 0.0 { -2.6 } else { ahead * SPEED };
    // It takes a while to get going, and longer to stop.
    let ease = if ahead == 0.0 { 0.35 } else { 0.6 };
    boat.speed += (goal - boat.speed) * (1.0 - (-ease * dt).exp());
    if goal == 0.0 && boat.speed.abs() < 0.05 {
        boat.speed = 0.0;
    }
    let helm = axis(KeyCode::KeyA, KeyCode::KeyD);
    let turn = helm * dt * (0.28 + 0.34 * (boat.speed.abs() / SPEED).min(1.0));

    let place = |yaw: f32, p: Vec2| {
        Transform::from_translation(afloat(p)).with_rotation(Quat::from_rotation_y(yaw))
    };
    let mut now = place(boat.yaw, at.translation.xz());
    if turn != 0.0 {
        let next = place(boat.yaw + turn, now.translation.xz());
        if clear(&space, entity, now, next) {
            boat.yaw = (boat.yaw + turn).rem_euclid(TAU);
            now = next;
        }
    }
    if boat.speed != 0.0 {
        let on = now.translation + now.rotation * Vec3::Z * boat.speed * dt;
        let next = place(boat.yaw, on.xz());
        if clear(&space, entity, now, next) {
            now = next;
        } else {
            boat.speed = 0.0;
        }
    }
    // It never lies quite still.
    let t = time.elapsed_secs();
    let rough = 0.4 + 0.6 * (boat.speed.abs() / SPEED);
    now.translation.y += (t * 1.1).sin() * 0.035 * rough;
    let heel = -helm * 0.05 * (boat.speed / SPEED);
    now.rotation *= Quat::from_rotation_x((t * 0.9).sin() * 0.022 * rough)
        * Quat::from_rotation_z((t * 0.7 + 1.0).sin() * 0.020 + heel);
    *at = now;

    // Everyone on board stays on their seat, whatever hits them.
    let seat = |spot: &str| buildings.spot("sailboat", spot, now).translation + Vec3::Y * 0.13;
    if voyage.aboard
        && let Ok((mut body, mut place)) = player.single_mut()
        && !body.dead
    {
        body.seated = true;
        place.translation = seat("helm");
    }
    for (mut body, mut place, bench) in &mut friends {
        if body.dead {
            continue;
        }
        body.seated = true;
        place.translation = seat(["bench0", "bench1", "bench2"][bench.0]);
        body.face(now.rotation * Vec3::Z);
    }
}

/// Whoever sits in the boat turns with it.
fn turn_along(
    boat: Single<&Transform, (With<Boat>, Without<Character>)>,
    mut player: Single<&mut Character, With<Player>>,
    voyage: Res<Voyage>,
    mut last: Local<f32>,
) {
    let ahead = boat.rotation * Vec3::Z;
    let yaw = ahead.x.atan2(ahead.z);
    let turned = angle_between(*last, yaw);
    *last = yaw;
    if voyage.aboard {
        player.yaw = (player.yaw + turned).rem_euclid(TAU);
    }
}

/// The nearest place around the boat with something to stand on.
fn landing(space: &SpatialQuery, boat: Entity, from: Vec3) -> Option<Vec3> {
    let filter = SpatialQueryFilter::from_mask(Layer::World).with_excluded_entities([boat]);
    let steps = (4..=(LEAP * 2.0) as usize).map(|i| i as f32 / 2.0);
    let mut around = steps.flat_map(|far| {
        (0..20).map(move |i| Vec2::from_angle(i as f32 * TAU / 20.0) * far + from.xz())
    });
    around.find_map(|p| {
        let above = Vec3::new(p.x, 3.4, p.y);
        let hit = space.cast_ray(above.real(), Dir3::NEG_Y, 5.0, true, &filter)?;
        let at = above - Vec3::Y * hit.distance.f32();
        let middle = at + Vec3::Y * (HEIGHT * 0.5 + 0.1);
        let room = space.shape_intersections(
            &Collider::capsule(0.3, HEIGHT - 0.7),
            middle.real(),
            Quat::IDENTITY,
            &filter,
        );
        let good = at.y > -0.35 && at.y < 2.2 && hit.normal.y > 0.8 && terrain::inside(p, 0.5);
        (good && room.is_empty()).then_some(at)
    })
}

fn look_for_land(
    boat: Single<(Entity, &Transform), With<Boat>>,
    space: SpatialQuery,
    mut voyage: ResMut<Voyage>,
    mut wait: Local<u32>,
) {
    *wait = (*wait + 1) % 10;
    if voyage.aboard && *wait == 0 {
        voyage.landing = landing(&space, boat.0, boat.1.translation);
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn get_in_or_out(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    controls: Res<Controls>,
    mut target: ResMut<Target>,
    boat: Single<(Entity, &Transform, &mut Boat), Without<Character>>,
    player: Single<
        (&mut Character, &mut Transform, &mut LinearVelocity),
        (With<Player>, Without<Npc>),
    >,
    mut npcs: Query<
        (Entity, &Npc, &mut Character, &mut Transform, Has<Passenger>),
        Without<Player>,
    >,
    mut voyage: ResMut<Voyage>,
    mut notices: ResMut<Notices>,
) {
    let (entity, place, mut boat) = boat.into_inner();
    let (mut body, mut at, mut velocity) = player.into_inner();
    // Those who aren't friends any more have to swim.
    for (who, npc, mut other, _, aboard) in &mut npcs {
        if aboard && (npc.side != Side::Friend || other.dead) {
            other.seated = false;
            commands.entity(who).remove::<Passenger>();
        }
    }
    if !controls.active() || body.dead || !keys.just_pressed(KeyCode::KeyE) {
        return;
    }
    if !voyage.aboard {
        if target.0 != Some(entity) || body.seated {
            return;
        }
        voyage.aboard = true;
        voyage.landing = None;
        body.seated = true;
        velocity.0 = Vec3::ZERO;
        body.face(place.rotation * Vec3::Z);
        target.0 = None;
        if !std::mem::replace(&mut voyage.told, true) {
            notices.push("W and S to sail, A and D to steer. There is an island in the west, and there are harbours far to the north and south");
        }
        let near = npcs.iter().filter(|(_, npc, body, there, _)| {
            npc.side == Side::Friend
                && npc.foe.is_none()
                && !body.dead
                && there.translation.distance(place.translation) < 14.0
        });
        let friends: Vec<Entity> = near.map(|n| n.0).take(3).collect();
        for (i, friend) in friends.into_iter().enumerate() {
            commands.entity(friend).insert(Passenger(i));
        }
        return;
    }
    // Someone in the way gets talked to first.
    if target.0.is_some_and(|t| npcs.contains(t)) {
        return;
    }
    let Some(shore) = voyage.landing else {
        notices.push("There's nothing to stand on here");
        return;
    };
    *voyage = Voyage { told: voyage.told, ..default() };
    boat.speed = 0.0;
    let up = Vec3::Y * (HEIGHT * 0.5 + 0.06);
    body.seated = false;
    body.grounded = false;
    velocity.0 = Vec3::ZERO;
    at.translation = shore + up;
    let inland = (shore - place.translation).with_y(0.0).normalize_or(Vec3::X);
    for (i, (who, _, mut other, mut there, _)) in npcs.iter_mut().filter(|n| n.4).enumerate() {
        let side = Quat::from_rotation_y([0.9, -0.9, PI][i % 3]) * inland;
        let p = shore + side * 0.9;
        // On the jetty they queue up behind each other instead.
        let dry = terrain::height(p.x, p.z);
        let feet = if dry > shore.y - 0.5 { p.with_y(dry.max(shore.y)) } else { shore };
        other.seated = false;
        other.grounded = false;
        there.translation = feet + up;
        commands.entity(who).remove::<Passenger>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_boat_floats_where_it_is_moored() {
        let jetty = world::jetty();
        for along in [-LENGTH, 0.0, LENGTH] {
            let p = jetty * Vec3::new(2.5, 0.0, 6.6 + along);
            let depth = -terrain::height(p.x, p.z);
            assert!(depth > DRAUGHT, "only {depth} m of water at {p}");
        }
    }

    #[test]
    fn there_is_a_way_to_the_other_harbours() {
        let from = world::jetty().translation.xz() - Vec2::X * 12.0;
        for jetty in crate::lands::jetties() {
            let to = (jetty * (Vec3::Z * 9.0)).xz();
            // Out to sea first, and then along the coast.
            let out = Vec2::new(-262.0, to.y);
            for [a, b] in
                [[from, Vec2::new(-262.0, from.y)], [Vec2::new(-262.0, from.y), out], [out, to]]
            {
                for i in 0..=a.distance(b) as usize {
                    let p = a.move_towards(b, i as f32);
                    assert!(terrain::height(p.x, p.y) < -SHALLOW, "shallow at {p}");
                    assert_eq!(p, p.clamp(SEA[0], SEA[1]));
                }
            }
        }
    }

    #[test]
    fn there_is_a_way_to_the_island() {
        let from = world::jetty().translation;
        let to = terrain::shore(terrain::ISLE.center, Vec2::X);
        for i in 0..100 {
            let p = (from.xz() - Vec2::X * 9.0).lerp(to + Vec2::X * 9.0, i as f32 / 99.0);
            assert!(terrain::height(p.x, p.y) < -SHALLOW, "shallow at {p}");
        }
    }
}
