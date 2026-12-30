//! Acting on the world: hitting, chopping, mining, picking up and searching.
//!
//! What an object can do is decided by its components: anything `Choppable` can
//! be cut down, anything with a `Pickup` can be carried off, and so on.

use crate::{
    Layer, Life, Screen,
    boat::Boat,
    brew::Buffs,
    comfort::{Fireplace, Use},
    craft::{Plot, Till, Trade, Trades},
    items::{Inventory, Item, ItemModels, Style},
    meshes::{LOG_LENGTH, LOG_RADIUS, TreeKind},
    mount::{Mount, Riding},
    npc::{Npc, Role, Side},
    people::{BodySystems, Character, Held, Strike},
    player::{Controls, Notices, Panel, Player, PlayerSystems},
    portal::Portal,
    story::Story,
    terrain::{self, Rng},
    textures::Materials,
    unique::Power,
    world::{Models, Owned},
};
use avian3d::{math::*, prelude::*};
use bevy::{platform::collections::HashMap, prelude::*};
use std::f32::consts::FRAC_PI_2;

/// How far the player can reach from their eyes, in metres.
const REACH: f32 = 3.0;
/// The light of things that are better than one's own. 1 is as bright as the
/// screen gets.
const GLOW: LinearRgba = LinearRgba::rgb(0.005, 0.10, 0.015);
/// How near things have to be to light up.
const NOTICED: f32 = 12.0;

pub fn plugin(app: &mut App) {
    app.init_resource::<Target>()
        .init_resource::<Ailments>()
        .init_resource::<Looting>()
        .add_message::<Hurt>()
        .add_message::<Afflict>()
        .add_message::<Died>()
        .add_message::<Blocked>()
        .add_message::<Burst>()
        .add_systems(
            Update,
            (find_target, land_strikes, suffer, apply_damage, pick_up)
                .chain()
                .after(PlayerSystems)
                .after(BodySystems)
                .in_set(InteractSystems)
                .run_if(in_state(Screen::Playing)),
        )
        .add_systems(OnEnter(Screen::Playing), |mut ailments: ResMut<Ailments>| {
            ailments.0.clear();
        })
        .add_systems(Update, light_up.after(InteractSystems).run_if(in_state(Screen::Playing)))
        .add_systems(Update, (shake, fall, spray, fly).after(InteractSystems));
}

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct InteractSystems;

/// What the player is looking at, if it is within reach.
#[derive(Resource, Default)]
pub struct Target(pub Option<Entity>);

#[derive(Component)]
pub struct Health {
    pub now: f32,
    pub max: f32,
}

impl Health {
    pub fn full(max: f32) -> Self {
        Self { now: max, max }
    }

    pub fn heal(&mut self, amount: f32) {
        self.now = (self.now + amount).min(self.max);
    }
}

/// What does the hurting. The dead mind some things more than others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Harm {
    Blow,
    Fire,
    Poison,
    Holy,
}

#[derive(Message, Clone, Copy)]
pub struct Hurt {
    pub target: Entity,
    pub by: Entity,
    pub amount: f32,
    pub kind: Harm,
    /// How hard it throws them back.
    pub push: f32,
    /// What the weapon does besides.
    pub power: Option<Power>,
    /// It comes from an older wound, not from a new attack.
    pub lingering: bool,
}

impl Hurt {
    pub fn new(target: Entity, by: Entity, amount: f32) -> Self {
        Self { target, by, amount, kind: Harm::Blow, push: 3.0, power: None, lingering: false }
    }

    /// The share that is stopped by someone at `at` who holds up a weapon. It
    /// only helps against blows and arrows, and only from ahead.
    pub fn stopped(&self, body: &Character, at: Vec3, from: Option<Vec3>) -> f32 {
        let Some(from) = from.filter(|_| self.kind == Harm::Blow && !self.lingering) else {
            return 0.0;
        };
        let way = (from - at).with_y(0.0).normalize_or_zero();
        if way.dot(body.forward()) > 0.4 { body.stops() } else { 0.0 }
    }
}

/// Someone stopped most of a blow.
#[derive(Message)]
pub struct Blocked {
    pub who: Entity,
    /// With something harder than their arms.
    pub armed: bool,
}

/// Starts something that goes on hurting for a while.
#[derive(Message, Clone, Copy)]
pub struct Afflict {
    pub target: Entity,
    pub by: Entity,
    pub kind: Harm,
    pub per_second: f32,
    pub seconds: f32,
}

/// Everyone who is burning, bleeding or poisoned.
#[derive(Resource, Default)]
pub struct Ailments(Vec<Afflict>);

impl Ailments {
    pub fn of(&self, who: Entity) -> impl Iterator<Item = Harm> + '_ {
        self.0.iter().filter(move |a| a.target == who).map(|a| a.kind)
    }

    pub fn cure(&mut self, who: Entity) {
        self.0.retain(|a| a.target != who);
    }
}

const TICK: f32 = 0.5;

fn suffer(
    mut ailments: ResMut<Ailments>,
    mut new: MessageReader<Afflict>,
    mut hurt: MessageWriter<Hurt>,
    mut bursts: MessageWriter<Burst>,
    people: Query<(&Character, &Transform)>,
    time: Res<Time>,
    mut wait: Local<f32>,
) {
    for &a in new.read() {
        // The same thing twice doesn't hurt twice as much, only longer.
        match ailments.0.iter_mut().find(|b| b.target == a.target && b.kind == a.kind) {
            Some(b) => *b = Afflict { per_second: a.per_second.max(b.per_second), ..a },
            None => ailments.0.push(a),
        }
    }
    *wait -= time.delta_secs();
    if *wait > 0.0 {
        return;
    }
    *wait = TICK;
    ailments.0.retain_mut(|a| {
        let Some((_, at)) = people.get(a.target).ok().filter(|p| !p.0.dead) else { return false };
        a.seconds -= TICK;
        hurt.write(Hurt {
            kind: a.kind,
            push: 0.0,
            lingering: true,
            ..Hurt::new(a.target, a.by, a.per_second * TICK)
        });
        let color = match a.kind {
            Harm::Fire => Vec3::new(1.0, 0.32, 0.05),
            Harm::Poison => Vec3::new(0.12, 0.30, 0.05),
            Harm::Holy => Vec3::new(1.0, 0.86, 0.5),
            Harm::Blow => BLOOD,
        };
        bursts.write(Burst { at: at.translation, away: Vec3::Y * 0.6, color, count: 4 });
        a.seconds > 0.0
    });
}

#[derive(Message, Clone, Copy)]
pub struct Died {
    pub target: Entity,
    pub by: Entity,
}

/// Bits flying off something that was hit.
#[derive(Message)]
pub struct Burst {
    pub at: Vec3,
    pub away: Vec3,
    pub color: Vec3,
    pub count: u32,
}

pub const BLOOD: Vec3 = Vec3::new(0.22, 0.008, 0.006);

#[derive(Component)]
pub struct Choppable {
    pub kind: TreeKind,
    pub work_left: u32,
    height: f32,
}

impl Choppable {
    pub fn new(kind: TreeKind, height: f32) -> Self {
        Self { kind, work_left: 8, height }
    }

    /// Taller trees give more wood.
    fn logs(&self) -> u32 {
        (self.height / 2.5).round().clamp(2.0, 6.0) as u32
    }
}

#[derive(Component)]
pub struct Mineable {
    pub gives: Item,
    pub work_left: u32,
    count: u32,
}

impl Mineable {
    pub fn new(gives: Item, size: f32) -> Self {
        let count =
            if gives == Item::Stone { (size * 4.0) as u32 } else { 2 + (size * 2.0) as u32 };
        Self { gives, work_left: 4, count: count.max(2) }
    }
}

/// Something to be taken, and how many of it.
#[derive(Component)]
pub struct Pickup(pub Item, pub u32);

/// Lit up green, for being better than what the player has.
#[derive(Component)]
pub struct Lit;

/// Lights up the weapons and armour lying about that are worth having.
fn light_up(
    mut commands: Commands,
    bag: Res<Inventory>,
    player: Single<&Transform, With<Player>>,
    mut things: Query<(
        Entity,
        &Pickup,
        &GlobalTransform,
        &mut MeshMaterial3d<StandardMaterial>,
        Has<Lit>,
    )>,
    models: Res<ItemModels>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut glowing: Local<HashMap<AssetId<StandardMaterial>, Handle<StandardMaterial>>>,
) {
    for (entity, &Pickup(item, _), at, mut material, lit) in &mut things {
        let near = at.translation().distance(player.translation) < NOTICED;
        let wanted = near && bag.improved_by(item);
        if wanted == lit {
            continue;
        }
        let plain = models.get(item).1;
        if wanted {
            let glow = glowing.entry(plain.id()).or_insert_with(|| {
                let look = materials.get(&plain.0).cloned().unwrap_or_default();
                materials.add(StandardMaterial { emissive: GLOW, ..look })
            });
            material.0 = glow.clone();
            commands.entity(entity).insert(Lit);
        } else {
            *material = plain;
            commands.entity(entity).remove::<Lit>();
        }
    }
}

/// A container or body that can be searched.
#[derive(Component)]
pub struct Loot(pub Vec<(Item, u32)>);

/// Something wobbling after being hit.
#[derive(Component)]
struct Shaking {
    rest: Quat,
    axis: Vec3,
    age: f32,
}

/// A felled tree on its way down.
#[derive(Component)]
struct Falling {
    upright: Quat,
    axis: Vec3,
    direction: Vec3,
    angle: f32,
    speed: f32,
}

#[allow(clippy::type_complexity)]
fn find_target(
    player: Single<(Entity, &Player, &Character, &Transform)>,
    camera: Single<&Transform, With<Camera3d>>,
    space: SpatialQuery,
    interactive: Query<
        (),
        Or<(
            With<Choppable>,
            With<Mineable>,
            With<Pickup>,
            With<Loot>,
            With<Npc>,
            With<Use>,
            With<Fireplace>,
            With<Plot>,
            With<Boat>,
            With<Mount>,
            With<Portal>,
        )>,
    >,
    big: Query<(), Or<(With<Boat>, With<Mount>)>>,
    riding: Res<Riding>,
    mut target: ResMut<Target>,
) {
    // From the saddle nothing else is within reach.
    if riding.on.is_some() {
        target.0 = None;
        return;
    }
    let (entity, player, character, transform) = *player;
    let eye = Player::eye(transform);
    let forward = player.look(character) * Dir3::NEG_Z;
    // Aim along the crosshair, but start level with the player so that in third
    // person nothing between the camera and the character gets in the way.
    let start = camera.translation + forward * (eye - camera.translation).dot(*forward).max(0.0);
    let filter = SpatialQueryFilter::from_mask([Layer::World, Layer::Item, Layer::Person])
        .with_excluded_entities([entity]);
    // Getting into a boat or a saddle takes a jump, so it may be further away.
    target.0 = space
        .cast_ray(start.real(), forward, REACH + 2.0, true, &filter)
        .filter(|hit| hit.distance.f32() < REACH || big.contains(hit.entity))
        .map(|hit| hit.entity)
        .filter(|&entity| interactive.contains(entity));
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn land_strikes(
    mut commands: Commands,
    mut strikes: MessageReader<Strike>,
    mut hurt: MessageWriter<Hurt>,
    mut bursts: MessageWriter<Burst>,
    target: Res<Target>,
    people: Query<(Entity, &Transform, &Character, &Held, Has<Player>, Option<&Npc>)>,
    mut trees: Query<(&mut Choppable, &Transform, Option<&Shaking>), Without<Character>>,
    mut rocks: Query<(&mut Mineable, &Transform, Option<&Shaking>), Without<Character>>,
    models: Res<Models>,
    items: Res<ItemModels>,
    materials: Res<Materials>,
    mut notices: ResMut<Notices>,
    mut trades: ResMut<Trades>,
    mut till: MessageWriter<Till>,
    buffs: Res<Buffs>,
) {
    for &Strike(attacker) in strikes.read() {
        let Ok((_, from, character, held, is_player, npc)) = people.get(attacker) else { continue };
        let claws = npc.and_then(|npc| npc.claws);
        let weapon = claws.or(held.0.and_then(Item::weapon)).unwrap_or(crate::items::FISTS);
        let forward = character.forward();
        // Who is in front and close enough? Bystanders don't get hit by others' fights.
        let in_reach = |at: Vec3| {
            let d = at - from.translation;
            d.length() < weapon.reach && d.with_y(0.0).normalize_or_zero().dot(forward) > 0.55
        };
        let victim = if is_player {
            let aimed = target.0.filter(|&t| {
                let near = |p: Vec3| p.distance(from.translation) < weapon.reach + 0.3;
                people.get(t).is_ok_and(|p| !p.2.dead && near(p.1.translation))
            });
            aimed.or_else(|| {
                let busy = target.0.is_some_and(|t| trees.contains(t) || rocks.contains(t));
                people
                    .iter()
                    .filter(|p| !busy && p.0 != attacker && !p.2.dead && in_reach(p.1.translation))
                    // Swinging near a friend shouldn't hit them by accident.
                    .filter(|p| p.5.is_some_and(|npc| npc.foe.is_some()))
                    .min_by(|a, b| {
                        let d = |t: &Transform| t.translation.distance(from.translation);
                        d(a.1).total_cmp(&d(b.1))
                    })
                    .map(|p| p.0)
            })
        } else {
            npc.and_then(|npc| npc.foe).filter(|&foe| {
                people.get(foe).is_ok_and(|p| !p.2.dead && in_reach(p.1.translation))
            })
        };
        if let Some(victim) = victim {
            // The player gets a bit of mercy.
            let mut amount = weapon.damage * if is_player { buffs.might() } else { 0.55 };
            let unaware =
                people.get(victim).is_ok_and(|p| p.5.is_some_and(|npc| npc.foe.is_none()));
            if is_player && unaware && held.0.is_some_and(|item| item.plain() == Item::Dagger) {
                notices.push("They never saw it coming");
                amount *= 2.5;
            }
            let blow = |who| Hurt {
                push: weapon.push,
                power: weapon.power,
                ..Hurt::new(who, attacker, amount)
            };
            hurt.write(blow(victim));
            if is_player && weapon.style == Style::TwoHanded {
                // A long blade goes through everyone who is in the way.
                let others = people.iter().filter(|p| {
                    let foe = p.5.is_some_and(|npc| npc.foe == Some(attacker));
                    foe && p.0 != victim && !p.2.dead && in_reach(p.1.translation)
                });
                hurt.write_batch(others.take(2).map(|p| blow(p.0)));
            }
            continue;
        }
        if !is_player {
            continue;
        }
        let Some(entity) = target.0 else {
            if held.0 == Some(Item::Hoe) {
                till.write(Till(from.translation + forward * 1.5));
            }
            continue;
        };

        if let Ok((mut tree, transform, shaking)) = trees.get_mut(entity) {
            if weapon.chop == 0 {
                notices.push("You need an axe for that");
                continue;
            }
            let away = (transform.translation - from.translation).with_y(0.0).normalize_or(Vec3::X);
            let axis = Vec3::Y.cross(away);
            let upright = shaking.map_or(transform.rotation, |s| s.rest);
            let at = transform.translation.with_y(from.translation.y + 0.3) - away * 0.35;
            bursts.write(Burst { at, away: -away, color: Vec3::new(0.45, 0.28, 0.14), count: 10 });
            tree.work_left = tree
                .work_left
                .saturating_sub(weapon.chop + trades.level(Trade::Woodcutting) as u32 / 2);
            if tree.work_left > 0 {
                commands.entity(entity).insert(Shaking { rest: upright, axis, age: 0.0 });
                continue;
            }
            notices.0.extend(trades.practise(Trade::Woodcutting, 2.0).map(|text| (text, 0.0)));
            // It no longer blocks anything or can be hit once it starts to fall.
            commands.entity(entity).remove::<(Shaking, Collider, RigidBody)>().insert(Falling {
                upright,
                axis,
                direction: away,
                angle: 0.02,
                speed: 0.15,
            });
            commands.spawn((
                Life,
                Name::new("Stump"),
                Mesh3d(models.stump.clone()),
                MeshMaterial3d(materials.bark.clone()),
                Transform::from_translation(transform.translation).with_scale(transform.scale),
                RigidBody::Static,
                Collider::capsule_endpoints(0.3, Vec3::NEG_Y * 0.3, Vec3::Y * 0.1),
            ));
        } else if let Ok((mut rock, transform, shaking)) = rocks.get_mut(entity) {
            if weapon.mine == 0 {
                notices.push("You need a pickaxe for that");
                continue;
            }
            let away = (transform.translation - from.translation).normalize();
            let at = transform.translation - away * transform.scale.x * 0.8 + Vec3::Y * 0.3;
            bursts.write(Burst { at, away: -away, color: Vec3::new(0.32, 0.30, 0.27), count: 12 });
            rock.work_left = rock.work_left.saturating_sub(weapon.mine);
            if rock.work_left > 0 {
                let rest = shaking.map_or(transform.rotation, |s| s.rest);
                commands.entity(entity).insert(Shaking {
                    rest,
                    axis: Vec3::Y.cross(away),
                    age: 0.0,
                });
                continue;
            }
            commands.entity(entity).despawn();
            // Those who know rock waste less of it.
            let more = trades.level(Trade::Mining) as u32;
            notices.0.extend(trades.practise(Trade::Mining, 2.0).map(|text| (text, 0.0)));
            for i in 0..rock.count + more {
                let out = Vec2::from_angle(i as f32 * 2.4) * (0.25 + 0.12 * i as f32);
                let at = terrain::on_ground(
                    transform.translation.x + out.x,
                    transform.translation.z + out.y,
                );
                crate::world::spawn_item(
                    &mut commands,
                    &items,
                    rock.gives,
                    1,
                    Transform::from_translation(at),
                );
            }
        }
    }
}

fn apply_damage(
    mut commands: Commands,
    mut hurt: MessageReader<Hurt>,
    mut died: MessageWriter<Died>,
    mut afflict: MessageWriter<Afflict>,
    mut bursts: MessageWriter<Burst>,
    mut blocked: MessageWriter<Blocked>,
    mut people: Query<(
        &mut Health,
        &mut Character,
        &mut LinearVelocity,
        &Transform,
        Has<Player>,
        Option<&Npc>,
        &Held,
        Entity,
    )>,
    bag: Res<Inventory>,
    buffs: Res<Buffs>,
    mut blows: Local<u32>,
) {
    let mut all: Vec<Hurt> = hurt.read().copied().collect();
    let mut next = 0;
    while next < all.len() {
        let hit = all[next];
        let Hurt { target, by, amount, kind, push, power, lingering } = hit;
        next += 1;
        let from = people.get(by).map(|p| p.3.translation).ok();
        let Ok((mut health, mut character, mut velocity, at, is_player, npc, held, _)) =
            people.get_mut(target)
        else {
            continue;
        };
        if character.dead {
            continue;
        }
        if is_player && kind == Harm::Blow && !lingering && bag.warded(Power::Fading) {
            *blows += 1;
            if (*blows).is_multiple_of(4) {
                let color = Vec3::new(0.3, 0.9, 1.4);
                bursts.write(Burst { at: at.translation, away: Vec3::Y, color, count: 12 });
                continue;
            }
        }
        // Armour is no use against poison that is in you already.
        let taken = if is_player && !lingering {
            1.0 - (1.0 - bag.protection()) * buffs.frailty()
        } else {
            0.0
        };
        let undead = npc.is_some_and(|npc| npc.side == Side::Undead);
        let blessed = power == Some(Power::Blessed);
        let weakness = match kind {
            _ if !undead => 1.0,
            Harm::Holy => 2.2,
            Harm::Poison => 0.0,
            Harm::Fire => 1.3,
            Harm::Blow if blessed => 2.0,
            Harm::Blow => 1.0,
        };
        let stopped = hit.stopped(&character, at.translation, from);
        if stopped > 0.0 {
            blocked.write(Blocked { who: target, armed: held.0.is_some() });
        }
        let mut done = amount * (1.0 - taken) * weakness * (1.0 - stopped);
        if kind == Harm::Blow && !lingering && stopped == 0.0 {
            match power {
                Some(Power::Unmaking) => done += health.now.max(0.0) * 0.15,
                Some(Power::Freezing) => character.chill = 4.0,
                _ => {}
            }
        }
        health.now -= done;
        character.seated = false;
        if let Some(from) = from {
            let push = if power == Some(Power::Staggering) { push.max(9.0) } else { push };
            let push = push * (1.0 - stopped);
            velocity.0 += (at.translation - from).with_y(0.0).normalize_or_zero() * push;
            if push > 8.0 {
                character.grounded = false;
                velocity.y = velocity.y.max(3.4);
            }
        }
        if kind == Harm::Blow && !lingering {
            let away = from.map_or(Vec3::Y, |from| (at.translation - from).normalize_or(Vec3::Y));
            let color = match npc.map(|npc| npc.role) {
                Some(Role::Skeleton) => Vec3::new(0.55, 0.49, 0.37),
                Some(Role::Strange) => crate::realm::blood(),
                _ if undead => Vec3::new(0.05, 0.05, 0.03),
                _ => BLOOD,
            };
            let count = if stopped > 0.0 { 2 } else { 9 };
            bursts.write(Burst { at: at.translation + Vec3::Y * 0.35, away, color, count });
        }
        let after = match power {
            Some(Power::Burning) => Some((Harm::Fire, 4.0, 3.0)),
            Some(Power::Venomous) => Some((Harm::Poison, 4.0, 4.0)),
            Some(Power::Bleeding) if !undead => Some((Harm::Blow, 3.5, 4.0)),
            _ => None,
        };
        // What is on a blade does nothing unless it gets to someone.
        if let Some((kind, per_second, seconds)) = after.filter(|_| stopped == 0.0) {
            afflict.write(Afflict { target, by, kind, per_second, seconds });
        }
        if health.now <= 0.0 {
            character.dead = true;
            character.wish = Vec3::ZERO;
            // Bodies can be stepped over and searched, but don't block.
            commands.entity(target).insert(CollisionLayers::new(Layer::Item, Layer::World));
            died.write(Died { target, by });
        }
        if power == Some(Power::Leeching)
            && let Ok((mut health, ..)) = people.get_mut(by)
        {
            health.heal(done * 0.25);
        }
        if power == Some(Power::Storming)
            && !lingering
            && let Ok(from) = people.get(target).map(|p| p.3.translation)
        {
            // On to whoever is nearest, but never to a friend or a bystander.
            let next = people
                .iter()
                .filter(|p| p.5.is_some_and(|npc| npc.side != Side::Friend && npc.hostile()))
                .filter(|p| p.7 != target && p.7 != by && !p.1.dead)
                .map(|p| (p.7, p.3.translation))
                .filter(|p| p.1.distance(from) < 8.0)
                .min_by(|a, b| a.1.distance(from).total_cmp(&b.1.distance(from)));
            if let Some((next, at)) = next {
                let color = Vec3::new(0.7, 0.9, 1.6);
                for i in 0..6 {
                    let at = from.lerp(at, i as f32 / 5.0) + Vec3::Y * 0.3;
                    bursts.write(Burst { at, away: Vec3::Y, color, count: 4 });
                }
                all.push(Hurt { push: 1.0, lingering: true, ..Hurt::new(next, by, amount * 0.6) });
            }
        }
        if is_player
            && kind == Harm::Blow
            && !lingering
            && by != target
            && bag.warded(Power::Thorns)
        {
            all.push(Hurt { push: 0.0, lingering: true, ..Hurt::new(by, target, 5.0) });
        }
    }
}

fn shake(
    mut commands: Commands,
    mut things: Query<(Entity, &mut Shaking, &mut Transform)>,
    time: Res<Time>,
) {
    for (entity, mut shaking, mut transform) in &mut things {
        shaking.age += time.delta_secs();
        let sway = (shaking.age * 28.0).sin() * (-7.0 * shaking.age).exp() * 0.022;
        transform.rotation = Quat::from_axis_angle(shaking.axis, sway) * shaking.rest;
        if shaking.age > 0.8 {
            transform.rotation = shaking.rest;
            commands.entity(entity).remove::<Shaking>();
        }
    }
}

fn fall(
    mut commands: Commands,
    mut trees: Query<(Entity, &Choppable, &mut Falling, &mut Transform)>,
    mut bursts: MessageWriter<Burst>,
    items: Res<ItemModels>,
    time: Res<Time>,
) {
    for (entity, tree, mut falling, mut transform) in &mut trees {
        let dt = time.delta_secs();
        falling.speed += falling.angle.sin() * 2.6 * dt;
        falling.angle += falling.speed * dt;
        transform.rotation = Quat::from_axis_angle(falling.axis, falling.angle) * falling.upright;

        // It lands when the trunk meets the ground, which may slope.
        let base = transform.translation;
        let middle = base + transform.rotation * Vec3::Y * tree.height * 0.5;
        let landed = middle.y - 0.3 <= terrain::height(middle.x, middle.z);
        if !landed && falling.angle < FRAC_PI_2 * 1.3 {
            continue;
        }
        commands.entity(entity).despawn();
        for i in 0..tree.logs() {
            let along = base + falling.direction * (1.0 + i as f32 * (LOG_LENGTH + 0.25));
            let position = along.with_y(terrain::height(along.x, along.z) + 0.5);
            bursts.write(Burst {
                at: position,
                away: Vec3::Y,
                color: Vec3::new(0.16, 0.12, 0.07),
                count: 8,
            });
            commands.spawn((
                Life,
                Name::new("Log"),
                Pickup(Item::Wood, 1),
                items.get(Item::Wood),
                Transform::from_translation(position).with_rotation(
                    Quat::from_rotation_y(i as f32 * 1.7 % 0.7 - 0.35)
                        * Quat::from_rotation_arc(Vec3::Y, falling.direction),
                ),
                RigidBody::Dynamic,
                Collider::cylinder(LOG_RADIUS, LOG_LENGTH),
                CollisionLayers::new(Layer::Item, [Layer::World]),
                // Rolling logs should come to rest, even on a slope.
                AngularDamping(3.0),
                LinearDamping(0.6),
            ));
        }
    }
}

#[derive(Component)]
struct Debris {
    velocity: Vec3,
    age: f32,
}

fn spray(
    mut commands: Commands,
    mut bursts: MessageReader<Burst>,
    models: Res<Models>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut made: Local<Vec<(Vec3, Handle<StandardMaterial>)>>,
    mut seed: Local<u64>,
) {
    for burst in bursts.read() {
        *seed += 1;
        let mut rng = Rng::new(*seed);
        let known = made.iter().find(|(color, _)| *color == burst.color).map(|(_, m)| m.clone());
        let material = known.unwrap_or_else(|| {
            let [r, g, b] = burst.color.to_array();
            let material = materials.add(StandardMaterial {
                base_color: Color::linear_rgb(r, g, b),
                perceptual_roughness: 0.8,
                ..default()
            });
            made.push((burst.color, material.clone()));
            material
        });
        for _ in 0..burst.count {
            let velocity = burst.away * rng.range(0.5, 2.5) + rng.direction() * 1.6 + Vec3::Y * 1.4;
            commands.spawn((
                Life,
                Debris { velocity, age: 0.0 },
                Mesh3d(models.speck.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(burst.at)
                    .with_rotation(Quat::from_rotation_arc(Vec3::Y, rng.direction()))
                    .with_scale(Vec3::new(rng.range(0.01, 0.045), 0.012, rng.range(0.01, 0.03))),
            ));
        }
    }
}

fn fly(
    mut commands: Commands,
    mut debris: Query<(Entity, &mut Debris, &mut Transform)>,
    time: Res<Time>,
) {
    let dt = time.delta_secs();
    for (entity, mut bit, mut transform) in &mut debris {
        bit.age += dt;
        bit.velocity.y -= 12.0 * dt;
        transform.translation += bit.velocity * dt;
        transform.rotate_x(9.0 * dt);
        if bit.age > 0.9 {
            commands.entity(entity).despawn();
        }
    }
}

/// Whether someone looking `forward` can see a person at `there`.
fn sees(space: &SpatialQuery, at: Vec3, forward: Vec3, there: Vec3) -> bool {
    let d = there - at;
    let distance = d.length();
    let ahead = d.with_y(0.0).normalize_or_zero().dot(forward);
    let Ok(way) = Dir3::new(d) else { return true };
    let walls = SpatialQueryFilter::from_mask(Layer::World);
    distance < 14.0
        && (ahead > 0.1 || distance < 1.2)
        && space.cast_ray((at + Vec3::Y * 0.6).real(), way, distance, true, &walls).is_none()
}

/// What the player is searching.
#[derive(Resource, Default)]
pub struct Looting {
    pub from: Option<Entity>,
    pub row: usize,
    /// Someone has seen it already, so the rest makes it no worse.
    caught: bool,
    /// It was closed in this frame, and the same key mustn't open anything else.
    pub closed: bool,
}

/// Picking things up, and choosing what to take out of chests and pockets.
#[allow(clippy::too_many_arguments)]
fn pick_up(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut controls: ResMut<Controls>,
    mut looting: ResMut<Looting>,
    mut target: ResMut<Target>,
    pickups: Query<&Pickup>,
    mut loot: Query<(&mut Loot, &Transform)>,
    mut inventory: ResMut<Inventory>,
    mut notices: ResMut<Notices>,
    owned: Query<&Owned>,
    player: Single<(Entity, &Transform), With<Player>>,
    mut npcs: Query<(&mut Npc, &Character, &Transform)>,
    space: SpatialQuery,
    mut story: ResMut<Story>,
) {
    looting.closed = false;
    let me = player.1.translation;
    let mut taken = Vec::new();
    let from;
    if controls.panel == Panel::Loot {
        let found = looting.from.and_then(|entity| Some((entity, loot.get_mut(entity).ok()?)));
        let leave = keys.any_just_pressed([KeyCode::Tab, KeyCode::Escape]);
        let Some((entity, (mut loot, _))) =
            found.filter(|(_, (_, at))| !leave && at.translation.distance(me) < 4.5)
        else {
            controls.panel = Panel::None;
            looting.closed = true;
            return;
        };
        from = entity;
        let rows = loot.0.len().max(1);
        if keys.any_just_pressed([KeyCode::ArrowDown, KeyCode::KeyS]) {
            looting.row = (looting.row + 1) % rows;
        }
        if keys.any_just_pressed([KeyCode::ArrowUp, KeyCode::KeyW]) {
            looting.row = (looting.row + rows - 1) % rows;
        }
        looting.row = looting.row.min(rows - 1);
        if keys.just_pressed(KeyCode::KeyF) {
            taken = std::mem::take(&mut loot.0);
        } else if keys.any_just_pressed([KeyCode::KeyE, KeyCode::Enter]) && !loot.0.is_empty() {
            taken.push(loot.0.remove(looting.row));
            looting.row = looting.row.min(loot.0.len().saturating_sub(1));
        }
        if loot.0.is_empty() {
            controls.panel = Panel::None;
            looting.closed = true;
        }
    } else {
        if !controls.active() || !keys.just_pressed(KeyCode::KeyE) {
            return;
        }
        let Some(entity) = target.0 else { return };
        from = entity;
        if let Ok(&Pickup(item, count)) = pickups.get(entity) {
            taken.push((item, count));
            looting.caught = false;
            commands.entity(entity).despawn();
            target.0 = None;
        } else if let Ok((loot, _)) = loot.get(entity) {
            if loot.0.is_empty() {
                notices.push("Nothing left");
            } else {
                *looting = Looting { from: Some(entity), ..default() };
                controls.panel = Panel::Loot;
            }
        }
    }
    if taken.is_empty() {
        return;
    }
    if !looting.caught
        && let Ok(&owner) = owned.get(from)
        && !story.may_take(owner)
    {
        let witness = npcs.iter().find(|(npc, body, at)| {
            let theirs = match owner {
                Owned::Place(group) => npc.group == group,
                _ => npc.side == Side::Village,
            };
            theirs && !body.dead && sees(&space, at.translation, body.forward(), me)
        });
        if let Some(name) = witness.map(|w| w.0.name.clone()) {
            looting.caught = true;
            notices.push(format!("{name} saw you steal that"));
            if let Owned::Place(group) = owner {
                // Out in the woods there is no law, only them.
                for (mut npc, ..) in npcs.iter_mut().filter(|n| n.0.group == group) {
                    npc.enrage(player.0);
                }
            } else {
                story.crimes += 1;
            }
        }
    }
    for (item, count) in taken {
        inventory.add(item, count);
        notices.push(format!("+{}", item.many(count)));
    }
}
