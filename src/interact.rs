//! Acting on the world: hitting, chopping, mining, picking up and searching.
//!
//! What an object can do is decided by its components: anything `Choppable` can
//! be cut down, anything with a `Pickup` can be carried off, and so on.

use crate::{
    Layer, Life, Screen,
    items::{Inventory, Item, ItemModels},
    meshes::{LOG_LENGTH, LOG_RADIUS, TreeKind},
    npc::{Npc, Side},
    people::{BodySystems, Character, Held, Strike},
    player::{Controls, Notices, Player, PlayerSystems},
    story::Story,
    terrain::{self, Rng},
    textures::Materials,
    world::{Models, Owned},
};
use avian3d::{math::*, prelude::*};
use bevy::prelude::*;
use std::f32::consts::FRAC_PI_2;

/// How far the player can reach from their eyes, in metres.
const REACH: f32 = 3.0;
const MELEE_REACH: f32 = 2.4;

pub fn plugin(app: &mut App) {
    app.init_resource::<Target>()
        .add_message::<Hurt>()
        .add_message::<Died>()
        .add_message::<Burst>()
        .add_systems(
            Update,
            (find_target, land_strikes, apply_damage, pick_up)
                .chain()
                .after(PlayerSystems)
                .after(BodySystems)
                .in_set(InteractSystems)
                .run_if(in_state(Screen::Playing)),
        )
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

#[derive(Message, Clone, Copy)]
pub struct Hurt {
    pub target: Entity,
    pub by: Entity,
    pub amount: f32,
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

#[derive(Component)]
pub struct Pickup(pub Item);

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
        Or<(With<Choppable>, With<Mineable>, With<Pickup>, With<Loot>, With<Npc>)>,
    >,
    mut target: ResMut<Target>,
) {
    let (entity, player, character, transform) = *player;
    let eye = Player::eye(transform);
    let forward = player.look(character) * Dir3::NEG_Z;
    // Aim along the crosshair, but start level with the player so that in third
    // person nothing between the camera and the character gets in the way.
    let start = camera.translation + forward * (eye - camera.translation).dot(*forward).max(0.0);
    let filter = SpatialQueryFilter::from_mask([Layer::World, Layer::Item, Layer::Person])
        .with_excluded_entities([entity]);
    target.0 = space
        .cast_ray(start.real(), forward, REACH, true, &filter)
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
) {
    for &Strike(attacker) in strikes.read() {
        let Ok((_, from, character, held, is_player, npc)) = people.get(attacker) else { continue };
        let weapon = held.0.and_then(Item::weapon).unwrap_or(crate::items::FISTS);
        let forward = character.forward();
        // Who is in front and close enough? Bystanders don't get hit by others' fights.
        let in_reach = |at: Vec3| {
            let d = at - from.translation;
            d.length() < MELEE_REACH && d.with_y(0.0).normalize_or_zero().dot(forward) > 0.55
        };
        let victim = if is_player {
            let aimed = target.0.filter(|&t| people.get(t).is_ok_and(|p| !p.2.dead));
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
            let at = people.get(victim).unwrap().1.translation;
            // The player gets a bit of mercy.
            let amount = weapon.damage * if is_player { 1.0 } else { 0.55 };
            hurt.write(Hurt { target: victim, by: attacker, amount });
            bursts.write(Burst { at: at + Vec3::Y * 0.35, away: forward, color: BLOOD, count: 9 });
            continue;
        }
        if !is_player {
            continue;
        }
        let Some(entity) = target.0 else { continue };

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
            tree.work_left = tree.work_left.saturating_sub(weapon.chop);
            if tree.work_left > 0 {
                commands.entity(entity).insert(Shaking { rest: upright, axis, age: 0.0 });
                continue;
            }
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
            for i in 0..rock.count {
                let out = Vec2::from_angle(i as f32 * 2.4) * (0.25 + 0.12 * i as f32);
                let at = terrain::on_ground(
                    transform.translation.x + out.x,
                    transform.translation.z + out.y,
                );
                crate::world::spawn_item(
                    &mut commands,
                    &items,
                    rock.gives,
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
    mut people: Query<(&mut Health, &mut Character, &mut LinearVelocity, &Transform, Has<Player>)>,
    bag: Res<Inventory>,
) {
    for &Hurt { target, by, amount } in hurt.read() {
        let from = people.get(by).map(|p| p.3.translation).ok();
        let Ok((mut health, mut character, mut velocity, at, is_player)) = people.get_mut(target)
        else {
            continue;
        };
        if character.dead {
            continue;
        }
        let taken = if is_player { bag.protection() } else { 0.0 };
        health.now -= amount * (1.0 - taken);
        if let Some(from) = from {
            velocity.0 += (at.translation - from).with_y(0.0).normalize_or_zero() * 3.0;
        }
        if health.now <= 0.0 {
            character.dead = true;
            character.wish = Vec3::ZERO;
            // Bodies can be stepped over and searched, but don't block.
            commands.entity(target).insert(CollisionLayers::new(Layer::Item, Layer::World));
            died.write(Died { target, by });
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
                Pickup(Item::Wood),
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

#[allow(clippy::too_many_arguments)]
fn pick_up(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    controls: Res<Controls>,
    mut target: ResMut<Target>,
    pickups: Query<&Pickup>,
    mut loot: Query<&mut Loot>,
    mut inventory: ResMut<Inventory>,
    mut notices: ResMut<Notices>,
    owned: Query<&Owned>,
    player: Single<(Entity, &Transform), With<Player>>,
    npcs: Query<(&Npc, &Character, &Transform)>,
    space: SpatialQuery,
    mut story: ResMut<Story>,
) {
    if !controls.active() || !keys.just_pressed(KeyCode::KeyE) {
        return;
    }
    let Some(entity) = target.0 else { return };
    if let Ok(&Pickup(item)) = pickups.get(entity) {
        inventory.add(item, 1);
        notices.push(format!("+1 {}", item.name()));
        if owned.get(entity).is_ok_and(|owner| !story.may_take(*owner)) {
            let me = player.1.translation;
            let witness = npcs.iter().find(|(npc, body, at)| {
                npc.side == Side::Village
                    && !body.dead
                    && sees(&space, at.translation, body.forward(), me)
            });
            if let Some((npc, ..)) = witness {
                story.crimes += 1;
                notices.push(format!("{} saw you steal that", npc.name));
            }
        }
        commands.entity(entity).despawn();
        target.0 = None;
    } else if let Ok(mut loot) = loot.get_mut(entity) {
        if loot.0.is_empty() {
            notices.push("Nothing left");
        }
        for (item, count) in loot.0.drain(..) {
            inventory.add(item, count);
            notices.push(format!("+{count} {}", item.name()));
        }
    }
}
