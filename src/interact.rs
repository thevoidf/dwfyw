//! Things in the world the player can act on.
//!
//! What an object can do is decided by its components: anything `Choppable` can
//! be cut down, and anything with a `Pickup` can be carried off.

use crate::{
    Layer,
    inventory::{Inventory, Item},
    meshes::{LOG_LENGTH, LOG_RADIUS, TreeKind},
    player::{AxeImpact, Controls, Player, PlayerSystems},
    terrain,
    world::SharedAssets,
};
use avian3d::{math::*, prelude::*};
use bevy::prelude::*;
use std::f32::consts::FRAC_PI_2;

/// How far the player can reach from their eyes, in metres.
const REACH: f32 = 3.0;
const HITS_TO_FELL: u32 = 4;

pub fn plugin(app: &mut App) {
    app.init_resource::<Target>().add_message::<PickedUp>().add_systems(
        Update,
        (find_target, chop, pick_up, shake, fall)
            .chain()
            .after(PlayerSystems)
            .in_set(InteractSystems),
    );
}

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct InteractSystems;

/// What the player is looking at, if it is within reach.
#[derive(Resource, Default)]
pub struct Target(pub Option<Entity>);

#[derive(Component)]
pub struct Choppable {
    pub kind: TreeKind,
    pub hits_left: u32,
    height: f32,
}

impl Choppable {
    pub fn new(kind: TreeKind, height: f32) -> Self {
        Self { kind, hits_left: HITS_TO_FELL, height }
    }

    /// Taller trees give more wood.
    fn logs(&self) -> u32 {
        (self.height / 2.0).round().clamp(2.0, 6.0) as u32
    }
}

#[derive(Component)]
pub struct Pickup(pub Item);

#[derive(Message)]
pub struct PickedUp(pub Item);

/// A tree wobbling after being hit.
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

fn find_target(
    player: Single<(&Player, &Transform)>,
    camera: Single<&Transform, With<Camera3d>>,
    space: SpatialQuery,
    interactive: Query<(), Or<(With<Choppable>, With<Pickup>)>>,
    mut target: ResMut<Target>,
) {
    let (player, transform) = *player;
    let eye = Player::eye(transform);
    let forward = player.look() * Dir3::NEG_Z;
    // Aim along the crosshair, but start level with the player so that in third
    // person nothing between the camera and the character gets in the way.
    let start = camera.translation + forward * (eye - camera.translation).dot(*forward).max(0.0);
    let filter = SpatialQueryFilter::from_mask([Layer::World, Layer::Item]);
    target.0 = space
        .cast_ray(start.real(), forward, REACH, true, &filter)
        .map(|hit| hit.entity)
        .filter(|&entity| interactive.contains(entity));
}

fn chop(
    mut commands: Commands,
    mut impacts: MessageReader<AxeImpact>,
    target: Res<Target>,
    player: Single<&Transform, With<Player>>,
    mut trees: Query<(&mut Choppable, &Transform, Option<&Shaking>), Without<Player>>,
    assets: Res<SharedAssets>,
) {
    for _ in impacts.read() {
        let Some(entity) = target.0 else { continue };
        let Ok((mut tree, transform, shaking)) = trees.get_mut(entity) else {
            continue;
        };
        let away = (transform.translation - player.translation).with_y(0.0).normalize_or(Vec3::X);
        let axis = Vec3::Y.cross(away);
        let upright = shaking.map_or(transform.rotation, |s| s.rest);

        tree.hits_left = tree.hits_left.saturating_sub(1);
        if tree.hits_left > 0 {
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
            Name::new("Stump"),
            Mesh3d(assets.stump.clone()),
            MeshMaterial3d(assets.matte.clone()),
            Transform::from_translation(transform.translation).with_scale(transform.scale),
            RigidBody::Static,
            Collider::capsule_endpoints(0.3, Vec3::NEG_Y * 0.3, Vec3::Y * 0.08),
        ));
    }
}

fn shake(
    mut commands: Commands,
    mut trees: Query<(Entity, &mut Shaking, &mut Transform)>,
    time: Res<Time>,
) {
    for (entity, mut shaking, mut transform) in &mut trees {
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
    assets: Res<SharedAssets>,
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
            commands.spawn((
                Name::new("Log"),
                Pickup(Item::Wood),
                Mesh3d(assets.log.clone()),
                MeshMaterial3d(assets.matte.clone()),
                Transform::from_translation(position).with_rotation(
                    Quat::from_rotation_y(i as f32 * 1.7 % 0.7 - 0.35)
                        * Quat::from_rotation_arc(Vec3::Y, falling.direction),
                ),
                RigidBody::Dynamic,
                Collider::cylinder(LOG_RADIUS, LOG_LENGTH),
                CollisionLayers::new(Layer::Item, [Layer::World, Layer::Item]),
                // Rolling logs should come to rest, even on a slope.
                AngularDamping(3.0),
                LinearDamping(0.6),
            ));
        }
    }
}

fn pick_up(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    controls: Res<Controls>,
    mut target: ResMut<Target>,
    pickups: Query<&Pickup>,
    mut inventory: ResMut<Inventory>,
    mut picked_up: MessageWriter<PickedUp>,
) {
    if !controls.active() || !keys.just_pressed(KeyCode::KeyE) {
        return;
    }
    if let Some(entity) = target.0
        && let Ok(&Pickup(item)) = pickups.get(entity)
    {
        inventory.add(item, 1);
        picked_up.write(PickedUp(item));
        commands.entity(entity).despawn();
        target.0 = None;
    }
}
