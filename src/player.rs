//! The player: input, movement, camera and body animation.

use crate::{
    Layer, meshes,
    terrain::{self, WALK_LIMIT},
    world::SharedAssets,
};
use avian3d::{math::*, prelude::*};
use bevy::{
    anti_alias::taa::TemporalAntiAliasing,
    camera::Exposure,
    core_pipeline::tonemapping::Tonemapping,
    input::mouse::AccumulatedMouseMotion,
    light::{AtmosphereEnvironmentMapLight, NotShadowCaster},
    pbr::AtmosphereSettings,
    post_process::bloom::Bloom,
    prelude::*,
    window::{CursorGrabMode, CursorOptions},
};
use std::f32::consts::{FRAC_PI_2, PI};

const RADIUS: f32 = 0.35;
const HEIGHT: f32 = 1.8;
const EYE: Vec3 = Vec3::new(0.0, 0.74, 0.0);
const WALK_SPEED: f32 = 4.0;
const RUN_SPEED: f32 = 7.5;
const JUMP_SPEED: f32 = 5.6;
const GRAVITY: f32 = 16.0;
/// Ground steeper than this (as the Y of its normal) can't be stood on.
const MIN_GROUND_NORMAL: f32 = 0.6;
const MOUSE_SENSITIVITY: f32 = 0.0022;
const SWING_SECONDS: f32 = 0.6;
/// The point in a swing, 0..1, when the axe connects.
const SWING_IMPACT: f32 = 0.45;

pub fn plugin(app: &mut App) {
    app.init_resource::<Controls>()
        .init_resource::<View>()
        .add_message::<AxeImpact>()
        .add_systems(Startup, spawn_player)
        .add_systems(FixedUpdate, move_player)
        .add_systems(
            Update,
            (grab_cursor, toggle_view, look, swing, place_camera, animate_body)
                .chain()
                .in_set(PlayerSystems),
        );
}

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct PlayerSystems;

/// Whether keys and mouse currently steer the character.
#[derive(Resource, Default)]
pub struct Controls {
    /// The game has the mouse. Click to capture it, Esc to let go.
    pub captured: bool,
    pub inventory_open: bool,
}

impl Controls {
    pub fn active(&self) -> bool {
        self.captured && !self.inventory_open
    }
}

#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    #[default]
    FirstPerson,
    ThirdPerson,
}

#[derive(Component, Default)]
pub struct Player {
    pub yaw: f32,
    pub pitch: f32,
    pub grounded: bool,
    /// Seconds into the current axe swing.
    swing: Option<f32>,
    stride: f32,
}

impl Player {
    pub fn look(&self) -> Quat {
        Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0)
    }

    pub fn eye(transform: &Transform) -> Vec3 {
        transform.translation + EYE
    }

    /// How far the axe is swung: 0 at rest, 1 at the moment of impact.
    fn swing_amount(&self) -> f32 {
        let t = self.swing.map_or(0.0, |s| s / SWING_SECONDS);
        if t < SWING_IMPACT {
            // Wind up slightly, then strike.
            let t = t / SWING_IMPACT;
            t * t * (2.6 * t - 1.6)
        } else {
            1.0 - terrain::smoothstep(SWING_IMPACT, 1.0, t)
        }
    }
}

/// Sent at the moment the axe would hit something.
#[derive(Message)]
pub struct AxeImpact;

#[derive(Component)]
struct Body;

#[derive(Component)]
enum Limb {
    LeftArm,
    RightArm,
    LeftLeg,
    RightLeg,
}

/// The axe seen in first person.
#[derive(Component)]
struct HeldAxe;

fn spawn_player(
    mut commands: Commands,
    assets: Res<SharedAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let axe = Mesh3d(meshes.add(meshes::axe()));
    let matte = MeshMaterial3d(assets.matte.clone());
    // The blade is two-sided.
    let foliage = MeshMaterial3d(assets.foliage.clone());
    let body = meshes::body();
    let arm = Mesh3d(meshes.add(body.arm));
    let leg = Mesh3d(meshes.add(body.leg));

    commands.spawn((
        Name::new("Player"),
        Player::default(),
        Transform::from_xyz(0.0, terrain::height(0.0, 0.0) + HEIGHT * 0.5 + 0.1, 0.0),
        Visibility::default(),
        RigidBody::Kinematic,
        Collider::capsule(RADIUS, HEIGHT - RADIUS * 2.0),
        CollisionLayers::new(Layer::Player, Layer::World),
        TransformInterpolation,
        // `move_player` moves the body itself.
        CustomPositionIntegration,
        children![(
            Body,
            Transform::default(),
            Visibility::Hidden,
            children![
                (Mesh3d(meshes.add(body.torso)), matte.clone()),
                (Limb::LeftArm, arm.clone(), matte.clone(), Transform::from_xyz(-0.285, 0.50, 0.0)),
                (
                    Limb::RightArm,
                    arm,
                    matte.clone(),
                    Transform::from_xyz(0.285, 0.50, 0.0),
                    children![(
                        axe.clone(),
                        foliage.clone(),
                        Transform::from_xyz(0.0, -0.58, -0.02)
                            .with_rotation(Quat::from_rotation_x(-FRAC_PI_2)),
                    )],
                ),
                (Limb::LeftLeg, leg.clone(), matte.clone(), Transform::from_xyz(-0.11, -0.08, 0.0)),
                (Limb::RightLeg, leg, matte.clone(), Transform::from_xyz(0.11, -0.08, 0.0)),
            ],
        )],
    ));

    commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: 65f32.to_radians(),
            near: 0.05,
            ..default()
        }),
        AtmosphereSettings::default(),
        // Brighter than physically correct, to keep the shade readable.
        AtmosphereEnvironmentMapLight { intensity: 2.2, ..default() },
        Exposure { ev100: 13.0 },
        Tonemapping::AcesFitted,
        Bloom::NATURAL,
        Msaa::Off,
        TemporalAntiAliasing::default(),
        children![(HeldAxe, axe, foliage, Transform::default(), NotShadowCaster)],
    ));
}

fn grab_cursor(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut controls: ResMut<Controls>,
    mut cursor: Single<&mut CursorOptions>,
) {
    let capture = if keys.just_pressed(KeyCode::Escape) {
        false
    } else if mouse.just_pressed(MouseButton::Left) {
        true
    } else {
        return;
    };
    if controls.captured != capture {
        controls.captured = capture;
        cursor.visible = !capture;
        cursor.grab_mode = if capture { CursorGrabMode::Locked } else { CursorGrabMode::None };
    }
}

fn toggle_view(
    keys: Res<ButtonInput<KeyCode>>,
    controls: Res<Controls>,
    mut view: ResMut<View>,
    mut body: Single<&mut Visibility, (With<Body>, Without<HeldAxe>)>,
    mut axe: Single<&mut Visibility, (With<HeldAxe>, Without<Body>)>,
) {
    if controls.active() && keys.just_pressed(KeyCode::KeyV) {
        *view = match *view {
            View::FirstPerson => View::ThirdPerson,
            View::ThirdPerson => View::FirstPerson,
        };
        let shown = |visible| {
            if visible { Visibility::Inherited } else { Visibility::Hidden }
        };
        **body = shown(*view == View::ThirdPerson);
        **axe = shown(*view == View::FirstPerson);
    }
}

fn look(
    motion: Res<AccumulatedMouseMotion>,
    controls: Res<Controls>,
    mut player: Single<&mut Player>,
) {
    if controls.active() {
        player.yaw = (player.yaw - motion.delta.x * MOUSE_SENSITIVITY).rem_euclid(PI * 2.0);
        player.pitch = (player.pitch - motion.delta.y * MOUSE_SENSITIVITY).clamp(-1.5, 1.5);
    }
}

fn move_player(
    player: Single<(&mut Player, &mut Transform, &mut LinearVelocity, &Collider)>,
    keys: Res<ButtonInput<KeyCode>>,
    controls: Res<Controls>,
    mover: MoveAndSlide,
    space: SpatialQuery,
    time: Res<Time>,
) {
    let (mut player, mut transform, mut velocity, collider) = player.into_inner();
    let solid = SpatialQueryFilter::from_mask(Layer::World);
    let dt = time.delta_secs();

    let mut wish = Vec3::ZERO;
    let mut jump = false;
    let mut speed = WALK_SPEED;
    if controls.active() {
        let axis = |plus, minus| keys.pressed(plus) as i8 as f32 - keys.pressed(minus) as i8 as f32;
        wish.x = axis(KeyCode::KeyD, KeyCode::KeyA);
        wish.z = axis(KeyCode::KeyS, KeyCode::KeyW);
        jump = keys.pressed(KeyCode::Space);
        if keys.pressed(KeyCode::ShiftLeft) {
            speed = RUN_SPEED;
        }
    }
    let wish = Quat::from_rotation_y(player.yaw) * wish.normalize_or_zero() * speed;

    // Look for ground just below the feet, unless on the way up from a jump.
    let ground = (velocity.y < 1.0 || player.grounded)
        .then(|| {
            space.cast_shape(
                &Collider::sphere(RADIUS * 0.95),
                (transform.translation - Vec3::Y * (HEIGHT * 0.5 - RADIUS)).real(),
                Quat::IDENTITY,
                Dir3::NEG_Y,
                &ShapeCastConfig::from_max_distance(0.15),
                &solid,
            )
        })
        .flatten()
        .filter(|hit| hit.normal1.y > MIN_GROUND_NORMAL);
    player.grounded = ground.is_some();

    let flat = Vec3::new(velocity.x, 0.0, velocity.z);
    if let Some(hit) = ground {
        let flat = flat.lerp(wish, 1.0 - (-14.0 * dt).exp());
        if jump {
            velocity.0 = flat.with_y(JUMP_SPEED);
            player.grounded = false;
        } else {
            // Follow the slope, pressing lightly into it so that walking
            // downhill doesn't turn into a series of small hops.
            velocity.0 = flat.reject_from_normalized(hit.normal1) - hit.normal1;
        }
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
    position.x = position.x.clamp(-WALK_LIMIT, WALK_LIMIT);
    position.z = position.z.clamp(-WALK_LIMIT, WALK_LIMIT);
    transform.translation = position;
    velocity.0 = moved.projected_velocity;
}

fn swing(
    mouse: Res<ButtonInput<MouseButton>>,
    controls: Res<Controls>,
    time: Res<Time>,
    mut player: Single<&mut Player>,
    mut impacts: MessageWriter<AxeImpact>,
) {
    if let Some(before) = player.swing {
        let now = before + time.delta_secs();
        let impact = SWING_SECONDS * SWING_IMPACT;
        if before < impact && now >= impact {
            impacts.write(AxeImpact);
        }
        player.swing = (now < SWING_SECONDS).then_some(now);
    } else if controls.active() && mouse.pressed(MouseButton::Left) {
        player.swing = Some(0.0);
    }
}

fn place_camera(
    player: Single<(&Player, &Transform)>,
    mut camera: Single<&mut Transform, (With<Camera3d>, Without<Player>)>,
    mut axe: Single<&mut Transform, (With<HeldAxe>, Without<Camera3d>, Without<Player>)>,
    view: Res<View>,
    space: SpatialQuery,
) {
    let (player, transform) = *player;
    let eye = Player::eye(transform);
    camera.rotation = player.look();
    camera.translation = eye;
    if *view == View::ThirdPerson {
        // Over the right shoulder, moving closer if something is in the way.
        let offset = camera.rotation * Vec3::new(0.65, 0.25, 3.4);
        let (direction, distance) = Dir3::new_and_length(offset).unwrap();
        let free = space
            .cast_shape(
                &Collider::sphere(0.2),
                eye.real(),
                Quat::IDENTITY,
                direction,
                &ShapeCastConfig::from_max_distance(distance),
                &SpatialQueryFilter::from_mask(Layer::World),
            )
            .map_or(distance, |hit| hit.distance);
        camera.translation = eye + direction * free;
    }

    let amount = player.swing_amount();
    let bob =
        Vec3::new((player.stride * 0.5).sin() * 0.012, player.stride.sin().abs() * 0.012, 0.0);
    axe.translation = Vec3::new(0.30, -0.30, -0.55) + bob + Vec3::new(-0.20, 0.06, -0.12) * amount;
    axe.rotation =
        Quat::from_euler(EulerRot::YXZ, 0.35, -0.25 - 1.15 * amount, 0.10 + 0.45 * amount);
}

fn animate_body(
    player: Single<(&mut Player, &LinearVelocity)>,
    mut body: Single<&mut Transform, With<Body>>,
    mut limbs: Query<(&Limb, &mut Transform), Without<Body>>,
    time: Res<Time>,
) {
    let (mut player, velocity) = player.into_inner();
    body.rotation = Quat::from_rotation_y(player.yaw);
    let speed = velocity.xz().length();
    if player.grounded {
        player.stride += speed * time.delta_secs() * 2.1;
    }
    let reach = if player.grounded { (speed / RUN_SPEED).min(1.0) * 0.85 } else { 0.35 };
    let stride = player.stride.sin() * reach;
    for (limb, mut transform) in &mut limbs {
        let angle = match limb {
            Limb::LeftArm => -stride * 0.8,
            // Carries the axe, and raises it to strike.
            Limb::RightArm => 0.35 + stride * 0.35 + chop_pose(&player),
            Limb::LeftLeg => stride,
            Limb::RightLeg => -stride,
        };
        transform.rotation = Quat::from_rotation_x(angle);
    }
}

/// Extra right arm rotation while chopping: up over the shoulder, then down.
fn chop_pose(player: &Player) -> f32 {
    let Some(swing) = player.swing else {
        return 0.0;
    };
    let t = swing / SWING_SECONDS;
    if t < SWING_IMPACT {
        (t / SWING_IMPACT * PI).sin() * 1.6 + t / SWING_IMPACT * 0.7
    } else {
        0.7 * (1.0 - terrain::smoothstep(SWING_IMPACT, 1.0, t))
    }
}
