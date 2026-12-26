//! The player: input, camera and first-person hands.

use crate::{
    Layer, Life, Screen,
    interact::{Died, Health, Hurt},
    items::{Inventory, Item, ItemModels},
    npc::Npc,
    people::{self, BodySystems, Character, Held, Look, Outfit, Rig},
    story::{Background, Story},
    terrain,
    textures::Materials,
};
use avian3d::{math::*, prelude::*};
use bevy::{
    anti_alias::taa::TemporalAntiAliasing,
    camera::Exposure,
    core_pipeline::tonemapping::Tonemapping,
    input::mouse::AccumulatedMouseMotion,
    light::{NotShadowCaster, ShadowFilteringMethod},
    pbr::AtmosphereSettings,
    post_process::bloom::Bloom,
    prelude::*,
    window::{CursorGrabMode, CursorOptions},
};
use std::f32::consts::PI;

const EYE: Vec3 = Vec3::new(0.0, 0.74, 0.0);
const WALK_SPEED: f32 = 3.8;
const RUN_SPEED: f32 = 7.0;
const MOUSE_SENSITIVITY: f32 = 0.0022;

pub fn plugin(app: &mut App) {
    app.init_resource::<Controls>()
        .init_resource::<View>()
        .init_resource::<Notices>()
        .init_resource::<Inventory>()
        .add_systems(Startup, spawn_camera)
        .add_systems(OnEnter(Screen::Playing), begin)
        .add_systems(
            Update,
            (
                (grab_cursor, toggle_view, look, steer, hold_equipped)
                    .chain()
                    .in_set(PlayerSystems)
                    .before(BodySystems)
                    .run_if(in_state(Screen::Playing)),
                place_camera
                    .after(PlayerSystems)
                    .before(crate::interact::InteractSystems)
                    .run_if(in_state(Screen::Playing)),
                (show_first_person_item, feel_pain, pause, dress),
                die.run_if(in_state(Screen::Playing)),
            ),
        );
}

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct PlayerSystems;

/// Screens that open over the game and take over the keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Panel {
    #[default]
    None,
    Items,
    Craft,
    Journal,
    Talk,
}

/// Whether keys and mouse currently steer the character.
#[derive(Resource, Default)]
pub struct Controls {
    /// The game has the mouse. Click to capture it, Esc to let go.
    pub captured: bool,
    pub panel: Panel,
}

impl Controls {
    pub fn active(&self) -> bool {
        self.captured && self.panel == Panel::None
    }
}

/// Short messages at the bottom of the screen.
#[derive(Resource, Default)]
pub struct Notices(pub Vec<(String, f32)>);

impl Notices {
    pub fn push(&mut self, text: impl Into<String>) {
        let text = text.into();
        if self.0.last().is_none_or(|last| last.0 != text) || text.starts_with('+') {
            self.0.push((text, 0.0));
        }
    }
}

#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    #[default]
    FirstPerson,
    ThirdPerson,
}

/// Who the player has chosen to be.
#[derive(Resource, Clone)]
pub struct Identity {
    pub name: String,
    pub look: Look,
    pub background: Background,
}

#[derive(Component, Default)]
pub struct Player {
    pub pitch: f32,
}

impl Player {
    pub fn look(&self, character: &Character) -> Quat {
        Quat::from_euler(EulerRot::YXZ, character.yaw, self.pitch, 0.0)
    }

    pub fn eye(transform: &Transform) -> Vec3 {
        transform.translation + EYE
    }
}

/// The forearm seen in first person, and the hand that holds things.
#[derive(Component)]
struct ViewArm;

#[derive(Component)]
struct ViewHand;

/// How hurt the player looks, 0..1. Fades quickly.
#[derive(Resource, Default)]
pub struct Pain(pub f32);

fn spawn_camera(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    commands.init_resource::<Pain>();
    commands.spawn((
        Camera3d::default(),
        SpatialListener::new(0.2),
        Projection::Perspective(PerspectiveProjection {
            fov: 65f32.to_radians(),
            near: 0.05,
            ..default()
        }),
        AtmosphereSettings { aerial_view_lut_max_distance: 300.0, ..default() },
        // Light from the sky and off the ground. The sun never moves, so this
        // doesn't have to be worked out from the real sky every frame, which
        // would take longer than drawing everything else.
        EnvironmentMapLight {
            intensity: 11500.0,
            ..EnvironmentMapLight::hemispherical_gradient(
                &mut images,
                Color::srgb(0.69, 0.75, 0.85),
                Color::srgb(0.74, 0.73, 0.70),
                Color::srgb(0.36, 0.31, 0.25),
            )
        },
        Exposure { ev100: 13.1 },
        Tonemapping::AcesFitted,
        Bloom::NATURAL,
        Msaa::Off,
        TemporalAntiAliasing::default(),
        // Looks the same as the softer default here, and saves a millisecond.
        ShadowFilteringMethod::Hardware2x2,
    ));
}

#[allow(clippy::too_many_arguments)]
fn begin(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    materials: Res<Materials>,
    identity: Res<Identity>,
    camera: Single<Entity, With<Camera3d>>,
    mut story: ResMut<Story>,
    mut inventory: ResMut<Inventory>,
    mut view: ResMut<View>,
    mut notices: ResMut<Notices>,
    mut controls: ResMut<Controls>,
) {
    *view = View::FirstPerson;
    // Everyone starts with nothing but the clothes they wear.
    *inventory = Inventory::default();
    controls.panel = Panel::None;
    notices.0.clear();
    story.player = identity.name.clone();
    let player = people::spawn(
        &mut commands,
        &mut meshes,
        &materials,
        &identity.look,
        terrain::on_ground(terrain::START.x, terrain::START.y),
        PI / 2.0,
        inventory.equipped,
    );
    commands.entity(player).insert((
        Life,
        Name::new("Player"),
        Player::default(),
        Health::full(100.0),
    ));
    let arm = commands
        .spawn((
            Life,
            ViewArm,
            Mesh3d(meshes.add(people::forearm(&identity.look))),
            MeshMaterial3d(materials.cloth.clone()),
            Transform::default(),
            NotShadowCaster,
            ChildOf(*camera),
        ))
        .id();
    commands.spawn((
        ViewHand,
        Transform::from_xyz(0.0, -0.285, -0.01).with_rotation(Quat::from_rotation_x(-PI / 2.0)),
        Visibility::default(),
        NotShadowCaster,
        ChildOf(arm),
    ));
    let (village, elder) = (story.village.clone(), story.elder.clone());
    story.note(format!(
        "I am {}. {} Now I own the clothes I'm wearing. The road ends at the sea, in a village called {village}. They say its elder, {elder}, is looking for someone who isn't afraid of the woods.",
        identity.name,
        identity.background.describe()
    ));
    notices.push(format!("The road west leads to {village}"));
}

fn grab_cursor(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut controls: ResMut<Controls>,
    mut cursor: Single<&mut CursorOptions>,
) {
    let capture = if keys.just_pressed(KeyCode::Escape) && controls.panel == Panel::None {
        false
    } else if mouse.just_pressed(MouseButton::Left) {
        true
    } else {
        return;
    };
    if controls.captured != capture {
        controls.captured = capture;
        set_cursor(&mut cursor, capture);
    }
}

pub fn set_cursor(cursor: &mut CursorOptions, captured: bool) {
    cursor.visible = !captured;
    cursor.grab_mode = if captured { CursorGrabMode::Locked } else { CursorGrabMode::None };
}

/// The world waits while the player reads, talks or is away.
fn pause(controls: Res<Controls>, screen: Res<State<Screen>>, mut time: ResMut<Time<Virtual>>) {
    let paused = *screen.get() == Screen::Playing && !controls.active();
    if paused != time.is_paused() {
        if paused { time.pause() } else { time.unpause() }
    }
}

fn toggle_view(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    controls: Res<Controls>,
    mut view: ResMut<View>,
    player: Single<Ref<Rig>, With<Player>>,
    arm: Single<Entity, With<ViewArm>>,
) {
    if controls.active() && keys.just_pressed(KeyCode::KeyV) {
        *view = match *view {
            View::FirstPerson => View::ThirdPerson,
            View::ThirdPerson => View::FirstPerson,
        };
    }
    if view.is_changed() || player.is_added() {
        let shown = |visible| {
            if visible { Visibility::Inherited } else { Visibility::Hidden }
        };
        commands.entity(player.body).insert(shown(*view == View::ThirdPerson));
        commands.entity(*arm).insert(shown(*view == View::FirstPerson));
    }
}

fn look(
    motion: Res<AccumulatedMouseMotion>,
    controls: Res<Controls>,
    player: Single<(&mut Player, &mut Character)>,
) {
    let (mut player, mut character) = player.into_inner();
    if controls.active() && !character.dead {
        character.yaw = (character.yaw - motion.delta.x * MOUSE_SENSITIVITY).rem_euclid(PI * 2.0);
        player.pitch = (player.pitch - motion.delta.y * MOUSE_SENSITIVITY).clamp(-1.5, 1.5);
    }
}

fn steer(
    mut character: Single<&mut Character, With<Player>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    controls: Res<Controls>,
    inventory: Res<Inventory>,
) {
    character.wish = Vec3::ZERO;
    if !controls.active() {
        return;
    }
    let axis = |plus, minus| keys.pressed(plus) as i8 as f32 - keys.pressed(minus) as i8 as f32;
    let wish =
        Vec3::new(axis(KeyCode::KeyD, KeyCode::KeyA), 0.0, axis(KeyCode::KeyS, KeyCode::KeyW));
    // Carrying too much slows you down.
    let burden = 1.0 - 0.5 * terrain::smoothstep(60.0, 120.0, inventory.weight());
    let speed = if keys.pressed(KeyCode::ShiftLeft) { RUN_SPEED } else { WALK_SPEED } * burden;
    character.wish = Quat::from_rotation_y(character.yaw) * wish.normalize_or_zero() * speed;
    character.jump = keys.pressed(KeyCode::Space);
    if mouse.pressed(MouseButton::Left) {
        character.attack(inventory.weapon().seconds);
    }
}

fn hold_equipped(inventory: Res<Inventory>, mut held: Single<&mut Held, With<Player>>) {
    if held.0 != inventory.equipped {
        held.0 = inventory.equipped;
    }
}

fn show_first_person_item(
    mut commands: Commands,
    held: Query<&Held, (With<Player>, Changed<Held>)>,
    hand: Query<Entity, With<ViewHand>>,
    models: Res<ItemModels>,
) {
    let (Ok(held), Ok(hand)) = (held.single(), hand.single()) else { return };
    match held.0 {
        Some(item) => commands.entity(hand).insert(models.get(item)),
        None => commands.entity(hand).remove::<(Mesh3d, MeshMaterial3d<StandardMaterial>)>(),
    };
}

/// Shows the armour the player has put on.
fn dress(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    bag: Res<Inventory>,
    identity: Res<Identity>,
    rig: Query<Ref<Rig>, With<Player>>,
    mut shown: Local<Vec<Item>>,
) {
    let Ok(rig) = rig.single() else { return };
    if rig.is_added() {
        shown.clear();
    }
    if *shown == bag.worn {
        return;
    }
    *shown = bag.worn.clone();
    let mut look = identity.look.clone();
    look.helm = shown.contains(&Item::IronHelm);
    if shown.contains(&Item::MailHauberk) {
        look.outfit = Outfit::Mail;
    } else if shown.contains(&Item::Gambeson) {
        look.outfit = Outfit::Leather;
    }
    people::redress(&mut commands, &mut meshes, &rig, &look);
}

#[allow(clippy::type_complexity)]
fn place_camera(
    player: Single<(&Player, &Character, &Transform)>,
    mut camera: Single<&mut Transform, (With<Camera3d>, Without<Player>)>,
    mut arm: Single<&mut Transform, (With<ViewArm>, Without<Camera3d>, Without<Player>)>,
    view: Res<View>,
    space: SpatialQuery,
) {
    let (player, character, transform) = *player;
    if character.dead {
        return;
    }
    let eye = Player::eye(transform);
    camera.rotation = player.look(character);
    camera.translation = eye;
    if *view == View::ThirdPerson {
        // Over the right shoulder, moving closer if something is in the way.
        let offset = camera.rotation * Vec3::new(0.6, 0.15, 2.7);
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

    let blow = character.swing_amount();
    let stride = character.stride();
    let bob = Vec3::new((stride * 0.5).sin() * 0.012, stride.sin().abs() * 0.012, 0.0);
    let (up, down) = ((-blow).max(0.0), blow.max(0.0));
    // The mesh hangs from the elbow, so tip it forward to reach into view.
    arm.translation = Vec3::new(0.30, -0.36, -0.24)
        + bob
        + Vec3::new(0.02, 0.20, 0.08) * up
        + Vec3::new(-0.17, 0.05, -0.17) * down;
    arm.rotation = Quat::from_euler(
        EulerRot::YXZ,
        0.12 + 0.35 * down,
        1.35 + 0.75 * up - 0.45 * down,
        -0.05 + 0.45 * down,
    );
}

fn feel_pain(
    mut hurt: MessageReader<Hurt>,
    player: Query<Entity, With<Player>>,
    mut pain: ResMut<Pain>,
    time: Res<Time>,
) {
    pain.0 = (pain.0 - time.delta_secs() * 1.6).max(0.0);
    for h in hurt.read() {
        if player.contains(h.target) {
            pain.0 = 1.0;
        }
    }
}

fn die(
    mut died: MessageReader<Died>,
    player: Query<Entity, With<Player>>,
    npcs: Query<&Npc>,
    mut story: ResMut<Story>,
    mut next: ResMut<NextState<Screen>>,
    mut controls: ResMut<Controls>,
) {
    for d in died.read() {
        if player.contains(d.target) {
            let killer = npcs.get(d.by).map_or("the wild", |npc| npc.name.as_str());
            story.note(format!("Killed by {killer}."));
            controls.panel = Panel::None;
            next.set(Screen::Dead);
        }
    }
}
