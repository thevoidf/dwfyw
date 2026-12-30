//! What is far away sleeps. Trees, rocks and things on the ground are kept in
//! squares. Those of distant squares are disabled as they are, so that a felled
//! tree is still felled when somebody comes back, and one simple mesh of a
//! whole piece of forest stands there instead.

use bevy::{
    camera::visibility::VisibilityRange,
    ecs::{entity_disabling::Disabled, query::Allow},
    platform::collections::HashMap,
    prelude::*,
};

use crate::Life;

pub fn plugin(app: &mut App) {
    app.init_resource::<Afar>().add_systems(PostUpdate, tend.before(TransformSystems::Propagate));
}

/// How long the side of a square is.
pub const SQUARE: f32 = 64.0;
/// Squares closer than this are awake. People stop thinking 120 m away from the
/// player, so that nobody walks through a sleeping tree.
const NEAR: f32 = 128.0;
/// They only go to sleep a bit further out, or they would flicker at the edge.
const FAR: f32 = 144.0;

#[derive(Default)]
struct Square {
    things: Vec<Entity>,
    /// What stands there while they sleep.
    stand_in: Vec<Entity>,
    state: State,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum State {
    #[default]
    Awake,
    /// Hidden for a few frames, so that the renderer notices they are gone.
    Dozing(u8),
    Asleep,
}

#[derive(Resource, Default)]
pub struct Afar {
    squares: HashMap<IVec2, Square>,
    /// Something has just woken up.
    woken: bool,
}

impl Afar {
    pub fn square(at: Vec2) -> IVec2 {
        (at / SQUARE).floor().as_ivec2()
    }

    /// Lets something sleep while nobody is near.
    pub fn add(&mut self, at: Vec2, thing: Entity) {
        self.squares.entry(Self::square(at)).or_default().things.push(thing);
    }

    pub fn stand_in(&mut self, square: IVec2, thing: Entity) {
        self.squares.entry(square).or_default().stand_in.push(thing);
    }

    pub fn has_stand_ins(&self) -> bool {
        self.squares.values().any(|square| !square.stand_in.is_empty())
    }

    /// Forgets the things of the last life.
    pub fn clear(&mut self) {
        for square in self.squares.values_mut() {
            square.things.clear();
            square.state = State::Awake;
        }
    }
}

/// Everything that belongs to one life, asleep or not.
pub type OfLife = (With<Life>, Allow<Disabled>);

fn tend(
    mut commands: Commands,
    mut afar: ResMut<Afar>,
    camera: Single<&Transform, With<Camera3d>>,
    mut seen: Query<&mut Visibility>,
    mut ranges: Query<&mut VisibilityRange>,
) {
    // The renderer keeps a list of these, which those asleep drop out of. It
    // only makes a new one when they change, and then all have to be told.
    if std::mem::take(&mut afar.woken) {
        ranges.iter_mut().for_each(|mut range| range.set_changed());
    }
    let mut woken = false;
    let eye = camera.translation.xz();
    for (cell, square) in &mut afar.squares {
        let low = cell.as_vec2() * SQUARE;
        let far = eye.distance(eye.clamp(low, low + SQUARE));
        let mut show = |all: &[Entity], shown: Visibility| {
            for &entity in all {
                if let Ok(mut visibility) = seen.get_mut(entity) {
                    visibility.set_if_neq(shown);
                }
            }
        };
        match square.state {
            State::Awake if far > FAR => {
                show(&square.things, Visibility::Hidden);
                show(&square.stand_in, Visibility::Inherited);
                square.state = State::Dozing(0);
            }
            State::Awake => show(&square.stand_in, Visibility::Hidden),
            State::Dozing(frames) if frames < 3 => square.state = State::Dozing(frames + 1),
            State::Dozing(_) => {
                let things = square.things.clone();
                commands.queue(move |world: &mut World| {
                    for entity in things {
                        if let Ok(mut thing) = world.get_entity_mut(entity) {
                            thing.insert_recursive::<Children>(Disabled);
                        }
                    }
                });
                square.state = State::Asleep;
            }
            State::Asleep if far < NEAR => {
                let things = square.things.clone();
                commands.queue(move |world: &mut World| {
                    for entity in things {
                        if let Ok(mut thing) = world.get_entity_mut(entity) {
                            thing.remove_recursive::<Children, Disabled>();
                            thing.insert(Visibility::Inherited);
                        }
                    }
                });
                show(&square.stand_in, Visibility::Hidden);
                square.state = State::Awake;
                woken = true;
            }
            State::Asleep => {}
        }
    }
    afar.woken = woken;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn things_sleep_while_nobody_is_near_and_stay_as_they_were() {
        let mut app = App::new();
        app.add_plugins(plugin);
        let world = app.world_mut();
        let eye = world.spawn((Camera3d::default(), Transform::default())).id();
        let tree = world.spawn(Visibility::default()).id();
        let leaves = world.spawn(ChildOf(tree)).id();
        let gone = world.spawn(Visibility::default()).id();
        let forest = world.spawn(Visibility::default()).id();
        let mut afar = world.resource_mut::<Afar>();
        for thing in [tree, gone] {
            afar.add(Vec2::new(10.0, 10.0), thing);
        }
        afar.stand_in(Afar::square(Vec2::new(10.0, 10.0)), forest);
        let mut look_from = |x: f32| {
            app.world_mut().get_mut::<Transform>(eye).unwrap().translation.x = x;
            (0..8).for_each(|_| app.update());
            let world = app.world();
            let asleep = [tree, leaves].map(|e| world.get::<Disabled>(e).is_some());
            assert_eq!(asleep[0], asleep[1]);
            let stands = *world.get::<Visibility>(forest).unwrap() != Visibility::Hidden;
            assert_eq!(asleep[0], stands);
            asleep[0]
        };
        assert!(!look_from(0.0));
        assert!(look_from(400.0));
        assert!(look_from(64.0 + 136.0), "woke up too early");
        assert!(!look_from(100.0));
        app.world_mut().despawn(gone);
        app.world_mut().get_mut::<Transform>(eye).unwrap().translation.x = 400.0;
        (0..8).for_each(|_| app.update());
        let all = app.world_mut().query_filtered::<Entity, With<Disabled>>();
        let mut all = all;
        assert_eq!(all.iter(app.world()).count(), 2);
    }
}
