//! The player: input, camera and first-person hands.

use crate::{
    Layer, Life, Screen,
    body::{self, PALM},
    brew::Buffs,
    interact::{Died, Health, Hurt},
    items::{Cut, Inventory, Item, ItemModels, Style},
    menu,
    mount::{self, Mount, Riding},
    npc::Npc,
    people::{self, BodySystems, Character, Hair, Held, Look, Outfit, Rig},
    pose::{Grip, pull, view_arm},
    story::{Background, Story},
    terrain::{self, smoothstep},
    textures::Materials,
    unique::Power,
};
use avian3d::{math::*, prelude::*};
use bevy::{
    anti_alias::taa::TemporalAntiAliasing,
    camera::Exposure,
    core_pipeline::tonemapping::Tonemapping,
    input::mouse::AccumulatedMouseMotion,
    light::{NotShadowCaster, ShadowFilteringMethod},
    mesh::skinning::SkinnedMeshInverseBindposes,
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
                (menu::pause, toggle_view, look, steer, hold_equipped)
                    .chain()
                    .in_set(PlayerSystems)
                    .before(BodySystems)
                    .run_if(in_state(Screen::Playing)),
                (place_camera, place_arms)
                    .chain()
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
    /// Everything that is carried.
    All,
    Weapons,
    Wears,
    Food,
    /// Whatever heals or helps and isn't a meal.
    Potions,
    /// Things without a use of their own.
    Items,
    /// Spells to choose from, and books that haven't been read.
    Magic,
    Journal,
    /// Where everything is, and the player.
    Map,
    Craft,
    Talk,
    /// Looking through a chest or somebody's pockets.
    Loot,
}

/// Whether keys and mouse currently steer the character.
#[derive(Resource, Default)]
pub struct Controls {
    /// The game has the mouse. Without it, the pause menu is open.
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

/// A forearm seen in first person: the left or the right one.
#[derive(Component)]
struct ViewArm(usize);

/// The hand at its end.
#[derive(Component)]
struct ViewHand(usize);

/// What the right hand holds.
#[derive(Component)]
pub struct ViewItem;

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
    mut binds: ResMut<Assets<SkinnedMeshInverseBindposes>>,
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
        &mut binds,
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
    for side in 0..2 {
        // `dress` gives them their shape.
        let arm = commands
            .spawn((
                Life,
                ViewArm(side),
                Mesh3d::default(),
                MeshMaterial3d(materials.people.clone()),
                Transform::default(),
                NotShadowCaster,
                ChildOf(*camera),
            ))
            .id();
        let hand = commands
            .spawn((
                ViewHand(side),
                Mesh3d::default(),
                MeshMaterial3d(materials.people.clone()),
                Transform::default(),
                NotShadowCaster,
                ChildOf(arm),
            ))
            .id();
        if side == 1 {
            commands.spawn((
                ViewItem,
                Transform::from_translation(PALM),
                Visibility::default(),
                NotShadowCaster,
                ChildOf(hand),
            ));
        }
    }
    let (village, elder) = (story.village.clone(), story.elder.clone());
    story.note(format!(
        "I am {}. {} Now I own the clothes I'm wearing. The road ends at the sea, in a village called {village}. They say its elder, {elder}, is looking for someone who isn't afraid of the woods.",
        identity.name,
        identity.background.describe()
    ));
    notices.push(format!("The road west leads to {village}"));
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
    arms: Query<Entity, With<ViewArm>>,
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
        for arm in &arms {
            commands.entity(arm).insert(shown(*view == View::FirstPerson));
        }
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
    buffs: Res<Buffs>,
) {
    character.wish = Vec3::ZERO;
    character.blocking = false;
    if !controls.active() {
        return;
    }
    let axis = |plus, minus| keys.pressed(plus) as i8 as f32 - keys.pressed(minus) as i8 as f32;
    let wish =
        Vec3::new(axis(KeyCode::KeyD, KeyCode::KeyA), 0.0, axis(KeyCode::KeyS, KeyCode::KeyW));
    // Carrying too much slows you down.
    let burden = 1.0 - 0.5 * smoothstep(60.0, 120.0, inventory.weight());
    let speed = if keys.pressed(KeyCode::ShiftLeft) { RUN_SPEED } else { WALK_SPEED }
        * burden
        * if inventory.warded(Power::Striding) { 1.25 } else { 1.0 }
        * buffs.speed();
    character.wish = Quat::from_rotation_y(character.yaw) * wish.normalize_or_zero() * speed;
    // Drawing a bow takes some care.
    let slow = 1.0 - 0.5 * character.draw;
    character.wish *= slow;
    // The left button draws a bow instead, in `ranged.rs`.
    let shoots = character.style.ammo().is_some();
    character.blocking = mouse.pressed(MouseButton::Right) && !shoots && !character.seated;
    if character.blocking {
        character.wish = character.wish.clamp_length_max(WALK_SPEED * 0.6);
    }
    character.jump = keys.pressed(KeyCode::Space);
    if mouse.pressed(MouseButton::Left) && !character.seated {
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
    hand: Query<Entity, With<ViewItem>>,
    models: Res<ItemModels>,
) {
    let (Ok(held), Ok(hand)) = (held.single(), hand.single()) else { return };
    match held.0.and_then(|item| models.in_hand(item)) {
        Some(model) => commands.entity(hand).insert(model),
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
    mut arms: Query<(&mut Mesh3d, &ViewArm)>,
    mut hands: Query<(&mut Mesh3d, &ViewHand), Without<ViewArm>>,
    mut shown: Local<Vec<Item>>,
) {
    let Ok(rig) = rig.single() else { return };
    if *shown == bag.worn && !rig.is_added() {
        return;
    }
    *shown = bag.worn.clone();
    let mut look = identity.look.clone();
    for &worn in shown.iter() {
        let Item::Clothes(garment) = worn else { continue };
        match garment.cut {
            Cut::Boots => {}
            Cut::Hood => {
                look.hair = Hair::Hood;
                look.hood = Some(garment.color());
            }
            cut => {
                // The hood they came with stays as it was.
                look.hood = look.hood.or(Some(look.cloth));
                look.cloth = garment.color();
                look.outfit = Outfit::from(cut);
            }
        }
    }
    let has = |item| shown.iter().any(|worn| worn.plain() == item);
    look.helm = has(Item::IronHelm);
    if has(Item::MailHauberk) {
        look.outfit = Outfit::Mail;
    } else if has(Item::Gambeson) {
        look.outfit = Outfit::Leather;
    }
    people::redress(&mut commands, &mut meshes, &rig, &look);
    let sides = [0, 1].map(|side| body::arm(&look, side).map(|mesh| meshes.add(mesh)));
    for (mut mesh, arm) in &mut arms {
        mesh.0 = sides[arm.0][0].clone();
    }
    for (mut mesh, hand) in &mut hands {
        mesh.0 = sides[hand.0][1].clone();
    }
}

#[allow(clippy::type_complexity)]
fn place_camera(
    player: Single<(&Player, &Character, &Transform)>,
    mut camera: Single<&mut Transform, (With<Camera3d>, Without<Player>)>,
    view: Res<View>,
    (riding, mounts): (Res<Riding>, Query<&Mount>),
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
        let mount = riding.on.and_then(|on| mounts.get(on).ok());
        let offset = mount.map_or(Vec3::new(0.6, 0.15, 2.7), |m| mount::camera_offset(m.species));
        let offset = camera.rotation * offset;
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
}

/// Moves the arms seen in first person. They do the same as those that others
/// see, but closer to the eyes.
#[allow(clippy::type_complexity)]
fn place_arms(
    player: Single<(&Character, &Held, &Rig), With<Player>>,
    mut arms: Query<(&ViewArm, &mut Transform), (Without<ViewHand>, Without<ViewItem>)>,
    mut hands: Query<(&ViewHand, &mut Transform), (Without<ViewArm>, Without<ViewItem>)>,
    mut item: Query<&mut Transform, (With<ViewItem>, Without<ViewArm>, Without<ViewHand>)>,
    mut last: Local<[(Option<Grip>, f32); 2]>,
    time: Res<Time>,
) {
    let (character, held, rig) = *player;
    let shoots = character.style.ammo().is_some();
    let stance = match character.stance() {
        Some(stance) => stance,
        None => character.waiting(),
    };
    let busy = character.stance().is_some();
    let stride = character.stride();
    let bob = Vec3::new((stride * 0.5).sin() * 0.012, stride.sin().abs() * 0.012, 0.0);
    let ease = 1.0 - (-12.0 * time.delta_secs()).exp();
    // From the feet to the eyes, and into view.
    let mut shift = -Vec3::Y * 1.64 + bob;
    shift += if shoots {
        let aim = smoothstep(0.0, 0.5, character.draw);
        let raised = Vec3::new(0.16, -0.17, 0.10).lerp(Vec3::new(0.03, 0.02, 0.02), aim);
        // Held further out as it is drawn, to keep the hand on the string in view.
        let out = if character.style == Style::Bow { pull(character.draw) } else { 0.0 };
        raised + Vec3::new(0.0, 0.03, -0.22) * out
    } else {
        Vec3::new(0.02, 0.21, -0.14)
    };
    for side in 0..2 {
        // Hands without anything to do stay out of the way.
        let wanted = stance.hands[side].filter(|_| {
            busy || side == 1 && held.0.is_some() || side == 0 && held.0.is_some() && !shoots
        });
        let (known, raised) = &mut last[side];
        *raised += (if wanted.is_some() { 1.0 } else { 0.0 } - *raised) * ease;
        *known = wanted.or(*known).or(stance.hands[side]);
        let Some(mut grip) = *known else {
            continue;
        };
        grip.at += shift - Vec3::new(0.0, 0.42, -0.10) * (1.0 - *raised);
        let (arm, hand, held) = view_arm(&rig.bones, side, &grip);
        for (_, mut at) in arms.iter_mut().filter(|a| a.0.0 == side) {
            *at = arm;
        }
        for (_, mut at) in hands.iter_mut().filter(|h| h.0.0 == side) {
            *at = hand;
        }
        if side == 1 {
            item.iter_mut().for_each(|mut at| at.rotation = held);
        }
    }
}

fn feel_pain(
    mut hurt: MessageReader<Hurt>,
    player: Query<(Entity, &Character, &Transform), With<Player>>,
    others: Query<&Transform>,
    mut pain: ResMut<Pain>,
    time: Res<Time>,
) {
    pain.0 = (pain.0 - time.delta_secs() * 1.6).max(0.0);
    for h in hurt.read() {
        if let Ok((_, body, at)) = player.get(h.target) {
            let from = others.get(h.by).ok().map(|by| by.translation);
            pain.0 = pain.0.max(1.0 - h.stopped(body, at.translation, from));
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
