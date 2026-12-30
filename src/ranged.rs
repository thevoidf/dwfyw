//! Bows and crossbows, and what they shoot.

use crate::{
    Layer, Life, Screen,
    interact::{Harm, Hurt, InteractSystems},
    items::{BOW_TIP, Inventory, Item, ItemModels, Style},
    npc::Npc,
    people::{BodySystems, Character, Held, Rig},
    player::{Controls, Notices, Player, PlayerSystems, ViewItem},
    pose::{ARROW_REST, nock, pull},
    terrain,
    unique::Power,
    world::spawn_item,
};
use avian3d::{math::*, prelude::*};
use bevy::{light::NotShadowCaster, prelude::*};

pub fn plugin(app: &mut App) {
    app.add_message::<Loose>()
        .add_systems(
            Update,
            (
                aim.after(PlayerSystems).before(BodySystems),
                (launch, fly).chain().after(aim).before(InteractSystems),
            )
                .run_if(in_state(Screen::Playing)),
        )
        .add_systems(Update, (string, bend).chain().after(BodySystems));
}

/// How fast things leave a bow drawn all the way, and a crossbow.
pub const ARROW_SPEED: f32 = 42.0;
pub const QUARREL_SPEED: f32 = 58.0;
pub const DROP: f32 = 9.8;

/// Someone lets go of a string.
#[derive(Message)]
pub struct Loose {
    pub by: Entity,
    pub from: Vec3,
    pub velocity: Vec3,
    pub damage: f32,
    pub power: Option<Power>,
    pub ammo: Item,
}

#[derive(Component)]
struct Missile {
    shot: Loose,
    age: f32,
}

/// Draws the player's bow for as long as the left button is held, and shoots
/// when it is let go. A crossbow has to be loaded again before the next time.
#[allow(clippy::too_many_arguments)]
fn aim(
    player: Single<(Entity, &Player, &mut Character, &Transform)>,
    mouse: Res<ButtonInput<MouseButton>>,
    controls: Res<Controls>,
    mut bag: ResMut<Inventory>,
    mut notices: ResMut<Notices>,
    mut shots: MessageWriter<Loose>,
    time: Res<Time>,
    mut reload: Local<f32>,
) {
    let (me, player, mut body, at) = player.into_inner();
    let dt = time.delta_secs();
    *reload = (*reload - dt).max(0.0);
    let weapon = bag.weapon();
    let Some(ammo) = weapon.style.ammo() else {
        body.draw = 0.0;
        return;
    };
    if !controls.active() || body.dead || body.seated {
        body.draw = 0.0;
        return;
    }
    if mouse.just_pressed(MouseButton::Left) && bag.count(ammo) == 0 {
        notices.push(format!("You have no {}s", ammo.name().to_lowercase()));
    }
    let held = mouse.pressed(MouseButton::Left) && bag.count(ammo) > 0;
    let crossbow = weapon.style == Style::Crossbow;
    let before = body.draw;
    let mut share = None;
    if held && (!crossbow || *reload <= 0.0) {
        // A crossbow is only raised. It has been drawn already.
        let seconds = if crossbow { 0.22 } else { weapon.seconds };
        body.draw = (before + dt / seconds).min(1.0);
    } else if !held && before > 0.0 {
        if crossbow && before >= 1.0 {
            share = Some(1.0);
            *reload = weapon.seconds;
        } else if !crossbow && before > 0.25 {
            share = Some(before);
        }
        body.draw = 0.0;
    }
    let Some(share) = share else { return };
    body.draw = 0.0;
    bag.take(ammo, 1);
    let look = player.look(&body);
    let speed = if crossbow { QUARREL_SPEED } else { ARROW_SPEED * (0.45 + 0.55 * share) };
    shots.write(Loose {
        by: me,
        from: Player::eye(at) + look * Vec3::new(0.0, -0.06, -0.5),
        velocity: look * Vec3::NEG_Z * speed,
        damage: weapon.damage * (0.3 + 0.7 * share),
        power: weapon.power,
        ammo,
    });
}

/// A piece of a bow in somebody's hand.
#[derive(Component)]
struct Part {
    of: Entity,
    kind: Piece,
}

#[derive(Clone, Copy, PartialEq)]
enum Piece {
    Limbs,
    /// Half of the string, above the arrow or below it.
    String(f32),
    Arrow,
}

/// Puts a bow into the hands of those who hold one now.
fn string(
    mut commands: Commands,
    changed: Query<(Entity, &Held, &Rig, Has<Player>), Changed<Held>>,
    view: Query<Entity, With<ViewItem>>,
    parts: Query<(Entity, &Part)>,
    models: Res<ItemModels>,
) {
    for (of, held, rig, player) in &changed {
        for (part, _) in parts.iter().filter(|(_, part)| part.of == of) {
            commands.entity(part).despawn();
        }
        let Some(limbs) = held.0.and_then(|item| models.limbs(item)) else { continue };
        let seen = view.iter().filter(|_| player).map(|hand| (hand, true));
        for (hand, own) in seen.chain([(rig.hand, false)]) {
            let arrow = models.get(Item::Arrow);
            let string = (Mesh3d(models.string.clone()), arrow.1.clone());
            for (kind, model) in [
                (Piece::Limbs, limbs.clone()),
                (Piece::String(1.0), string.clone()),
                (Piece::String(-1.0), string),
                (Piece::Arrow, arrow),
            ] {
                let mut part = commands.spawn((Part { of, kind }, model, ChildOf(hand)));
                if own {
                    part.insert(NotShadowCaster);
                }
            }
        }
    }
}

/// Bends bows, and moves the string and the arrow with the hand on them.
fn bend(mut parts: Query<(&Part, &mut Transform, &mut Visibility)>, people: Query<&Character>) {
    for (part, mut at, mut shown) in &mut parts {
        let Ok(body) = people.get(part.of) else { continue };
        *at = part.kind.place(body.draw);
        if part.kind == Piece::Arrow {
            shown.set_if_neq(if body.draw > 0.0 && !body.dead {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
    }
}

impl Piece {
    /// Where it is, as seen from the hand that holds the bow.
    fn place(self, draw: f32) -> Transform {
        // The ends come closer to the archer, and to each other.
        let bent = Vec3::new(1.0, 1.0 - 0.07 * pull(draw), 1.0 + 0.6 * pull(draw));
        let nock = nock(draw);
        match self {
            Self::Limbs => Transform::from_scale(bent),
            Self::String(side) => {
                let way = BOW_TIP * bent * Vec3::new(1.0, side, 1.0) - nock;
                Transform::from_translation(nock)
                    .with_rotation(Quat::from_rotation_arc(Vec3::Y, way.normalize()))
                    .with_scale(Vec3::new(1.0, way.length(), 1.0))
            }
            Self::Arrow => {
                let way = (ARROW_REST - nock).normalize();
                Transform::from_translation(nock + way * ARROW_TAIL)
                    .with_rotation(Quat::from_rotation_arc(Vec3::Y, way))
            }
        }
    }
}

/// From the middle of an arrow to its end.
const ARROW_TAIL: f32 = 0.36;

/// Which way to shoot to hit something `d` away, allowing for the drop.
pub fn lead(d: Vec3, speed: f32) -> Vec3 {
    let seconds = d.length() / speed;
    (d + Vec3::Y * 0.5 * DROP * seconds * seconds).normalize_or(Vec3::NEG_Z) * speed
}

fn launch(mut commands: Commands, mut shots: MessageReader<Loose>, models: Res<ItemModels>) {
    for shot in shots.read() {
        let shot = Loose { ..*shot };
        commands.spawn((
            Life,
            Name::new("Missile"),
            models.get(shot.ammo),
            Transform::from_translation(shot.from).with_rotation(Quat::from_rotation_arc(
                Vec3::Y,
                shot.velocity.normalize_or(Vec3::Y),
            )),
            Missile { shot, age: 0.0 },
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn fly(
    mut commands: Commands,
    mut missiles: Query<(Entity, &mut Missile, &mut Transform)>,
    people: Query<(&Character, Has<Player>)>,
    npcs: Query<&Npc>,
    space: SpatialQuery,
    models: Res<ItemModels>,
    mut hurt: MessageWriter<Hurt>,
    time: Res<Time>,
) {
    let dt = time.delta_secs();
    for (entity, mut missile, mut at) in &mut missiles {
        missile.age += dt;
        let velocity = missile.shot.velocity;
        missile.shot.velocity.y -= DROP * dt;
        let Ok((way, step)) = Dir3::new_and_length(velocity * dt) else { continue };
        let by = missile.shot.by;
        let filter = SpatialQueryFilter::from_mask([Layer::World, Layer::Person])
            .with_excluded_entities([by]);
        // People don't shoot their own friends. They see them, and wait.
        let foe = npcs.get(by).ok().and_then(|npc| npc.foe);
        let stops = |who: Entity| match people.get(who) {
            Ok((body, _)) => !body.dead && (foe.is_none() || foe == Some(who)),
            Err(_) => true,
        };
        let hit = space.cast_ray_predicate(at.translation.real(), way, step, true, &filter, &stops);
        let Some(hit) = hit else {
            at.translation += velocity * dt;
            at.rotation = Quat::from_rotation_arc(Vec3::Y, *way);
            if missile.age > 6.0 {
                commands.entity(entity).despawn();
            }
            continue;
        };
        commands.entity(entity).despawn();
        if people.contains(hit.entity) {
            hurt.write(Hurt {
                kind: Harm::Blow,
                power: missile.shot.power,
                ..Hurt::new(hit.entity, by, missile.shot.damage)
            });
            continue;
        }
        // It sticks where it hit, and most can be used again.
        let point = at.translation + *way * hit.distance;
        if point.y > terrain::height(point.x, point.z) - 1.0 && missile.age * 7.0 % 1.0 < 0.8 {
            let place = Transform::from_translation(point - *way * 0.12).with_rotation(at.rotation);
            spawn_item(&mut commands, &models, missile.shot.ammo, 1, place);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_string_goes_from_end_to_end_and_the_arrow_with_it() {
        for draw in [0.0, 0.5, 1.0] {
            let limbs = Piece::Limbs.place(draw);
            let [upper, lower] = [1.0, -1.0].map(|side| {
                let string = Piece::String(side).place(draw);
                let tip = limbs.transform_point(BOW_TIP * Vec3::new(1.0, side, 1.0));
                assert!(string.transform_point(Vec3::Y).distance(tip) < 1e-4);
                string.translation
            });
            let arrow = Piece::Arrow.place(draw);
            let tail = arrow.transform_point(Vec3::NEG_Y * ARROW_TAIL);
            assert!(upper == lower && tail.distance(upper) < 1e-4);
            // It never leaves the bow, and points ahead.
            assert!(arrow.transform_point(Vec3::Y * ARROW_TAIL).z < -0.1);
        }
        let back = |draw| Piece::Arrow.place(draw).translation.z;
        assert!(back(1.0) - back(0.0) > 0.3, "the arrow isn't drawn");
    }

    #[test]
    fn arrows_come_down_where_they_were_aimed() {
        for d in [Vec3::new(12.0, 0.0, 0.0), Vec3::new(0.0, 2.0, 25.0)] {
            let (mut at, mut velocity) = (Vec3::ZERO, lead(d, ARROW_SPEED));
            let mut nearest = f32::MAX;
            for _ in 0..2000 {
                at += velocity * 0.001;
                velocity.y -= DROP * 0.001;
                nearest = nearest.min(at.distance(d));
            }
            assert!(nearest < 0.25, "missed by {nearest}");
        }
    }
}
