//! Furniture that can be used: beds to sleep in, seats, fires to be lit and
//! anvils to work at.

use crate::{
    Life, Screen,
    interact::{Ailments, Health, InteractSystems, Target},
    items::{Inventory, Item, Station},
    lands,
    npc::Npc,
    people::Character,
    player::{Controls, Notices, Panel, Player},
    story::Story,
    terrain,
    unique::Power,
    world::WorldReset,
};
use avian3d::prelude::LinearVelocity;
use bevy::prelude::*;

pub fn plugin(app: &mut App) {
    app.init_resource::<Sleep>()
        .add_message::<Slept>()
        .add_systems(OnEnter(Screen::Menu), rekindle.after(WorldReset))
        .add_systems(OnEnter(Screen::Playing), |mut sleep: ResMut<Sleep>| *sleep = Sleep::default())
        .add_systems(
            Update,
            (stand_up, act, dream, rest)
                .chain()
                .after(InteractSystems)
                .run_if(in_state(Screen::Playing)),
        )
        .add_systems(Update, burn_down);
}

/// Something in the world that is used by pressing E.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    Seat,
    Bed,
    Anvil,
}

impl Use {
    /// What a marked place in a model is for.
    pub fn of(spot: &str) -> Option<Self> {
        // Blender numbers the places that share a name.
        match spot.split('.').next()? {
            "seat" => Some(Self::Seat),
            "bed" => Some(Self::Bed),
            "anvil" => Some(Self::Anvil),
            _ => None,
        }
    }
}

/// A place for a fire. It burns for as long as there is fuel.
#[derive(Component)]
pub struct Fireplace {
    /// Seconds left. Fires that someone looks after never go out.
    pub fuel: f32,
}

impl Fireplace {
    pub fn lit(&self) -> bool {
        self.fuel > 0.0
    }
}

/// How long one piece of wood burns, in seconds.
const LOG_BURNS: f32 = 240.0;

/// A night has gone by, which counts as this many seconds.
#[derive(Message)]
pub struct Slept(pub f32);

/// How far the player's eyes are closed.
#[derive(Resource, Default)]
pub struct Sleep {
    /// Seconds since lying down.
    since: Option<f32>,
}

const NIGHT: f32 = 2.6;

impl Sleep {
    /// How dark it is, 0..1.
    pub fn dark(&self) -> f32 {
        self.since.map_or(0.0, |t| (1.0 - (t / NIGHT * 2.0 - 1.0).abs()).clamp(0.0, 0.4) / 0.4)
    }
}

/// Where the player stood before sitting down.
#[derive(Component)]
struct Stood(Vec3);

fn stand_up(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    controls: Res<Controls>,
    player: Single<(Entity, &mut Character, &mut Transform, &Stood), With<Player>>,
) {
    let (me, mut body, mut at, stood) = player.into_inner();
    let moves = [KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyS, KeyCode::KeyD, KeyCode::Space];
    // Being hit gets anyone to their feet.
    if (controls.active() && keys.any_just_pressed(moves)) || !body.seated {
        body.seated = false;
        body.grounded = false;
        at.translation = stood.0;
        commands.entity(me).remove::<Stood>();
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn act(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut controls: ResMut<Controls>,
    target: Res<Target>,
    uses: Query<(&Use, &GlobalTransform)>,
    mut fires: Query<&mut Fireplace>,
    player: Single<
        (Entity, &mut Character, &mut Transform, &mut LinearVelocity),
        (With<Player>, Without<Npc>),
    >,
    npcs: Query<(&Npc, &Character, &Transform), Without<Player>>,
    mut bag: ResMut<Inventory>,
    mut sleep: ResMut<Sleep>,
    mut notices: ResMut<Notices>,
) {
    if !controls.active() || sleep.since.is_some() || !keys.just_pressed(KeyCode::KeyE) {
        return;
    }
    let (me, mut body, mut at, mut velocity) = player.into_inner();
    let Some(entity) = target.0.filter(|_| !body.dead) else { return };
    if let Ok(mut fire) = fires.get_mut(entity) {
        if fire.fuel == f32::INFINITY {
            controls.panel = Panel::Craft;
        } else if bag.take(Item::Wood, 1) {
            notices.push(if fire.lit() { "The fire takes the wood" } else { "The fire catches" });
            fire.fuel += LOG_BURNS;
        } else if fire.lit() {
            controls.panel = Panel::Craft;
        } else {
            notices.push("You need wood to light it");
        }
        return;
    }
    let Ok((kind, place)) = uses.get(entity) else { return };
    match kind {
        Use::Anvil => controls.panel = Panel::Craft,
        Use::Seat => {
            if body.seated {
                return;
            }
            commands.entity(me).insert(Stood(at.translation));
            let place = place.compute_transform();
            body.face(place.rotation * Vec3::Z);
            body.seated = true;
            velocity.0 = Vec3::ZERO;
            at.translation = place.translation + Vec3::Y * 0.13;
        }
        Use::Bed => {
            let here = at.translation;
            let danger = npcs.iter().any(|(npc, other, there)| {
                let far = there.translation.distance(here);
                let after_me = npc.foe == Some(me) && far < 25.0;
                !other.dead && (after_me || npc.hostile() && far < 11.0)
            });
            let inn = terrain::INNS.iter().any(|inn| inn.contains(here)) || lands::at_an_inn(here);
            if danger {
                notices.push("You can't sleep with enemies about");
            } else if inn && !bag.take(Item::Coin, 5) {
                notices.push("A bed at the inn costs 5 coins");
            } else {
                sleep.since = Some(0.0);
            }
        }
    }
}

/// The night passes in a few seconds of darkness.
fn dream(
    mut sleep: ResMut<Sleep>,
    player: Single<(Entity, &mut Health, &mut Character), With<Player>>,
    mut ailments: ResMut<Ailments>,
    mut slept: MessageWriter<Slept>,
    mut story: ResMut<Story>,
    mut notices: ResMut<Notices>,
    time: Res<Time>,
) {
    let Some(before) = sleep.since else { return };
    let (me, mut health, mut body) = player.into_inner();
    body.wish = Vec3::ZERO;
    let now = before + time.delta_secs();
    if before < NIGHT / 2.0 && now >= NIGHT / 2.0 {
        health.now = health.max;
        ailments.cure(me);
        slept.write(Slept(300.0));
        notices.push(story.pick(&[
            "You wake rested, with straw in your hair",
            "You dreamt of the sea, and wake up whole",
            "You sleep like a stone, and wake like a stone too",
            "Someone was singing in the night. You feel better",
        ]));
    }
    sleep.since = (now < NIGHT).then_some(now);
}

/// Sitting down helps, and so does some armour.
fn rest(
    player: Single<(&mut Health, &Character), With<Player>>,
    bag: Res<Inventory>,
    time: Res<Time>,
) {
    let (mut health, body) = player.into_inner();
    if body.dead {
        return;
    }
    let sitting = if body.seated && body.riding.is_none() { 1.5 } else { 0.0 };
    let vigour = if bag.warded(Power::Vigour) { 0.7 } else { 0.0 };
    if sitting + vigour > 0.0 {
        health.heal((sitting + vigour) * time.delta_secs());
    }
}

fn burn_down(
    mut fires: Query<(&mut Fireplace, &mut Visibility)>,
    mut slept: MessageReader<Slept>,
    time: Res<Time>,
) {
    let seconds = time.delta_secs() + slept.read().map(|s| s.0).sum::<f32>();
    for (mut fire, mut shown) in &mut fires {
        fire.bypass_change_detection().fuel = (fire.fuel - seconds).max(0.0);
        let now = if fire.lit() { Visibility::Inherited } else { Visibility::Hidden };
        shown.set_if_neq(now);
    }
}

/// Some hearths are burning when a new life begins, and most are cold.
fn rekindle(mut fires: Query<&mut Fireplace, Without<Life>>, mut story: ResMut<Story>) {
    for mut fire in &mut fires {
        if fire.fuel != f32::INFINITY {
            fire.fuel = if story.chance(0.3) { 900.0 } else { 0.0 };
        }
    }
}

/// Whether something can be made at a place near `at`.
pub fn near_station(
    at: Vec3,
    places: &Query<(&crate::world::Workplace, &GlobalTransform, Option<&Fireplace>)>,
    wanted: Station,
) -> bool {
    wanted == Station::Anywhere
        || places.iter().any(|(place, t, fire)| {
            place.0 == wanted
                && fire.is_none_or(Fireplace::lit)
                && t.translation().distance(at) < 4.0
        })
}
