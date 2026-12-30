//! Things that happen while you wander: robbers, travellers, chases and
//! worse. Who turns up, what they want and how it can go is rolled each time.

use crate::{
    Screen,
    boat::Voyage,
    lands,
    npc::{FIRST_EVENT_GROUP, FIRST_WILD_GROUP, Mind, Npc, Role, Side, Spawner, is_passing},
    player::{Controls, Player},
    story::Story,
    terrain::{self, CAMP, CITY, RUIN, VILLAGE, on_ground},
    textures::Materials,
};
use bevy::{mesh::skinning::SkinnedMeshInverseBindposes, prelude::*};
use std::f32::consts::TAU;

pub fn plugin(app: &mut App) {
    app.init_resource::<Director>()
        .add_systems(OnEnter(Screen::Playing), |mut director: ResMut<Director>| {
            *director = Director::default();
        })
        .add_systems(Update, direct.run_if(in_state(Screen::Playing)));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Ambush,
    Traveller,
    Wounded,
    Chase,
    Peddler,
    Duelist,
    Raid,
    /// The dead come out of the woods.
    Undead,
    Magician,
    /// Pirates come ashore. This and the next two happen on the island.
    Landing,
    /// Bones get up out of the sand.
    Bones,
    /// Pirates have found something they shouldn't have dug up.
    Skirmish,
}

/// The kinds of places where different things happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Area {
    Village,
    Wild,
    Island,
}

/// Seconds between one chance meeting and the next, and before somebody else
/// settles in the woods after a place there was destroyed.
pub const PAUSE: f32 = 300.0;

/// Decides when something happens, and what.
#[derive(Resource)]
pub struct Director {
    /// Seconds until the next event.
    pub countdown: f32,
    /// Set to make a particular event come next.
    pub force: Option<Event>,
    /// Someone playing hurt has called their friends.
    pub spring_trap: bool,
    last: Option<Event>,
    group: u32,
}

impl Default for Director {
    fn default() -> Self {
        Self {
            countdown: PAUSE,
            force: None,
            spring_trap: false,
            last: None,
            group: FIRST_EVENT_GROUP,
        }
    }
}

fn pick(story: &mut Story, last: Option<Event>, area: Area) -> Event {
    let table: &[(Event, f32)] = match area {
        Area::Village => &[
            (Event::Raid, 2.0),
            (Event::Peddler, 2.0),
            (Event::Traveller, 1.5),
            (Event::Duelist, 1.5),
        ],
        // Nobody lives there, and nobody else goes there.
        Area::Island => &[(Event::Landing, 1.0), (Event::Bones, 1.0), (Event::Skirmish, 0.7)],
        Area::Wild => &[
            // Mostly people on their own. The woods are full of gangs already.
            (Event::Ambush, 2.0),
            (Event::Traveller, 3.0),
            (Event::Wounded, 2.0),
            (Event::Chase, 1.5),
            (Event::Peddler, 1.3),
            (Event::Duelist, 1.3),
            (Event::Undead, 1.0),
            (Event::Magician, 1.3),
        ],
    };
    // Never the same thing twice in a row.
    let odds = |e: &(Event, f32)| if Some(e.0) == last { 0.0 } else { e.1 };
    let mut roll = story.rng.unit() * table.iter().map(odds).sum::<f32>();
    for entry in table {
        roll -= odds(entry);
        if roll < 0.0 {
            return entry.0;
        }
    }
    table[table.len() - 1].0
}

/// A place about `distance` away where someone can walk in from.
fn entrance(story: &mut Story, from: Vec3, distance: f32) -> Vec3 {
    let mut best = from;
    for _ in 0..24 {
        let p = from.xz() + Vec2::from_angle(story.rng.range(0.0, TAU)) * distance;
        let built = terrain::built(p.x, p.y) > 0.2;
        let dry = terrain::height(p.x, p.y) > 0.3;
        if terrain::inside(p, 4.0) && dry && terrain::normal(p.x, p.y).y > 0.8 {
            best = on_ground(p.x, p.y);
            if !built {
                break;
            }
        }
    }
    best
}

#[allow(clippy::too_many_arguments)]
fn direct(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut binds: ResMut<Assets<SkinnedMeshInverseBindposes>>,
    materials: Res<Materials>,
    mut story: ResMut<Story>,
    mut director: ResMut<Director>,
    controls: Res<Controls>,
    voyage: Res<Voyage>,
    player: Single<(Entity, &Transform), With<Player>>,
    npcs: Query<(&Npc, &Transform)>,
    time: Res<Time>,
) {
    // Nobody walks up to a boat, or into another world.
    let away = crate::realm::beyond(player.1.translation.x);
    if !controls.active() || voyage.aboard || away {
        return;
    }
    let (player, at) = (player.0, player.1.translation);
    let trap = std::mem::take(&mut director.spring_trap);
    director.countdown -= time.delta_secs();
    if director.countdown > 0.0 && director.force.is_none() && !trap {
        return;
    }
    director.countdown = PAUSE;
    // Let one thing finish before the next begins.
    let busy = npcs.iter().any(|(npc, t)| {
        is_passing(npc.group)
            && npc.group < FIRST_WILD_GROUP
            && npc.side != Side::Friend
            && npc.mind != Mind::Leave
            && t.translation.distance(at) < 40.0
    });
    let quiet = CAMP.contains(at) || RUIN.contains(at) || CITY.contains(at) || lands::quiet(at);
    if (busy || quiet) && director.force.is_none() && !trap {
        director.countdown = 15.0;
        return;
    }
    let area = if terrain::on_island(at.xz()) {
        Area::Island
    } else if VILLAGE.contains(at) {
        Area::Village
    } else {
        Area::Wild
    };
    let event = if trap {
        Event::Ambush
    } else {
        director.force.take().unwrap_or_else(|| pick(&mut story, director.last, area))
    };
    director.last = Some(event);
    director.group += 1;
    let group = director.group;
    let mut spawner = Spawner {
        commands: &mut commands,
        meshes: &mut meshes,
        binds: &mut binds,
        materials: &materials,
        story: &mut story,
    };
    let near = |p: Vec3, i: usize| {
        on_ground(p.x + (i as f32 * 2.1).cos() * 1.8, p.z + (i as f32 * 2.1).sin() * 1.8)
    };
    match event {
        Event::Ambush => {
            let from = entrance(spawner.story, at, if trap { 13.0 } else { 24.0 });
            let gang = 1 + spawner.story.rng.index(2);
            let demand = 8 + spawner.story.rng.index(25) as u32;
            // Some don't bother with talking.
            let talk = !trap && spawner.story.chance(0.75);
            let mut all = vec![spawner.person(Role::Robber(demand), from, group)];
            for i in 0..gang {
                all.push(spawner.person(Role::Bandit, near(from, i), group));
            }
            if !talk {
                for entity in all {
                    provoke(spawner.commands, entity, player);
                }
            }
        }
        Event::Traveller | Event::Peddler | Event::Duelist | Event::Magician => {
            let role = match event {
                Event::Peddler => Role::Peddler,
                Event::Magician => Role::Magician,
                Event::Duelist => Role::Duelist(10 + spawner.story.rng.index(30) as u32),
                _ => Role::Traveller,
            };
            let from = entrance(spawner.story, at, 22.0);
            spawner.person(role, from, group);
        }
        Event::Undead => {
            let from = entrance(spawner.story, at, 19.0);
            for i in 0..2 + spawner.story.rng.index(3) {
                let dead = spawner.person(Role::Zombie, near(from, i), group);
                provoke(spawner.commands, dead, player);
            }
        }
        Event::Landing => {
            let from = entrance(spawner.story, at, 24.0);
            for i in 0..2 + spawner.story.rng.index(2) {
                let pirate = spawner.person(Role::Pirate, near(from, i), group);
                provoke(spawner.commands, pirate, player);
            }
        }
        Event::Bones => {
            let from = entrance(spawner.story, at, 17.0);
            for i in 0..2 + spawner.story.rng.index(3) {
                let dead = spawner.person(Role::Skeleton, near(from, i), group);
                provoke(spawner.commands, dead, player);
            }
        }
        Event::Skirmish => {
            let from = entrance(spawner.story, at, 24.0);
            let there = from + (from - at).with_y(0.0).normalize_or(Vec3::X) * 5.0;
            for i in 0..2 {
                let pirate = spawner.person(Role::Pirate, near(from, i), group);
                let dead = spawner.person(Role::Skeleton, near(there, i), group);
                provoke(spawner.commands, pirate, dead);
                provoke(spawner.commands, dead, pirate);
            }
        }
        Event::Wounded => {
            let bait = spawner.story.chance(0.35);
            let from = entrance(spawner.story, at, 17.0);
            spawner.person(Role::Wounded { bait }, from, group);
        }
        Event::Chase => {
            let from = entrance(spawner.story, at, 20.0);
            let thief = spawner.story.chance(0.5);
            let fugitive = spawner.person(Role::Fugitive { thief }, from, group);
            let behind = from + (from - at).with_y(0.0).normalize_or(Vec3::X) * 7.0;
            for i in 0..2 {
                let hunter = spawner.person(Role::Bandit, near(behind, i), group);
                provoke(spawner.commands, hunter, fugitive);
            }
        }
        Event::Raid => {
            // They come up the path.
            let from = on_ground(VILLAGE.center.x + 36.0, VILLAGE.center.y - 6.0);
            for i in 0..3 {
                let raider = spawner.person(Role::Bandit, near(from, i), group);
                // They keep coming, and attack whoever they meet first.
                spawner.commands.entity(raider).queue(|mut entity: EntityWorldMut| {
                    if let Some(mut npc) = entity.get_mut::<Npc>() {
                        npc.calm = false;
                        npc.mind = Mind::Approach;
                    }
                });
            }
        }
    }
}

fn provoke(commands: &mut Commands, who: Entity, foe: Entity) {
    commands.entity(who).queue(move |mut entity: EntityWorldMut| {
        if let Some(mut npc) = entity.get_mut::<Npc>() {
            npc.calm = false;
            npc.mind = Mind::Roam;
            npc.foe = Some(foe);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_vary_and_never_repeat_back_to_back() {
        let mut story = Story::new(3);
        for (area, kinds) in [(Area::Wild, 8), (Area::Village, 4), (Area::Island, 3)] {
            let mut last = None;
            let mut seen = Vec::new();
            for _ in 0..300 {
                let event = pick(&mut story, last, area);
                assert_ne!(Some(event), last);
                last = Some(event);
                if !seen.contains(&event) {
                    seen.push(event);
                }
            }
            assert_eq!(seen.len(), kinds);
            let ashore = [Event::Landing, Event::Bones, Event::Skirmish];
            assert!(seen.iter().all(|e| ashore.contains(e) == (area == Area::Island)));
        }
    }
}
