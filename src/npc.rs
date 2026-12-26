//! Everyone else in the world, and how they decide what to do.

use crate::{
    Layer, Life, Screen,
    buildings::Buildings,
    dialogue::Talk,
    interact::{Died, Health, Hurt, InteractSystems, Loot},
    items::{Inventory, Item},
    people::{self, BodySystems, Character, Hair, Held, Look, Outfit, angle_between},
    player::{Notices, Player},
    story::{Fate, Quest, Stage, Story, life_story},
    terrain::{self, CAMP, VILLAGE, on_ground},
    textures::Materials,
    world::{self, WorldReset},
};
use avian3d::{math::*, prelude::*};
use bevy::prelude::*;
use std::f32::consts::TAU;

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Menu), populate.after(WorldReset)).add_systems(
        Update,
        (think.before(BodySystems), (react, bury).chain().after(InteractSystems)),
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Village,
    Bandit,
    Neutral,
    Friend,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mind {
    /// Potters about near home.
    Roam,
    /// Comes up to the player to say something.
    Approach,
    /// Travels with the player.
    Follow,
    /// Runs away for this many seconds.
    Flee(f32),
    Stay,
    /// Heads off, never to be seen again.
    Leave,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role {
    Elder,
    Smith,
    Innkeeper,
    Guard,
    Villager,
    Priest,
    Miller,
    Merchant,
    Townsfolk,
    King,
    Chief,
    Bandit,
    RunawayLeader,
    Runaway,
    /// Leads an ambush, and wants this many coins.
    Robber(u32),
    Traveller,
    /// Hurt by the road. May be bait for an ambush.
    Wounded {
        bait: bool,
    },
    /// Chased by bandits. May have earned it.
    Fugitive {
        thief: bool,
    },
    Peddler,
    /// Fights for sport, with this many coins at stake.
    Duelist(u32),
}

#[derive(Component)]
pub struct Npc {
    pub name: String,
    pub role: Role,
    pub side: Side,
    pub mind: Mind,
    pub home: Vec3,
    roam: f32,
    pub foe: Option<Entity>,
    /// People who arrived together. The village, the ruin and the camp have
    /// the first numbers.
    pub group: u32,
    /// Won't start a fight, even with an enemy.
    pub calm: bool,
    pub brave: bool,
    pub opinion: i32,
    pub quest: Option<usize>,
    pub life: String,
    pub talked: bool,
    goal: Option<Vec3>,
    wait: f32,
    cooldown: f32,
    /// Seconds they keep trying to reach the player.
    pub patience: f32,
}

pub const VILLAGERS: u32 = 0;
pub const RUNAWAYS: u32 = 1;
pub const CAMP_GANG: u32 = 2;
pub const CITY: u32 = 3;
/// People living along the road. They only look after themselves.
pub const WAYSIDE: u32 = 4;
/// Groups from here on belong to random events.
pub const FIRST_EVENT_GROUP: u32 = 10;

/// What it takes to bring a person into the world.
pub struct Spawner<'a, 'w, 's> {
    pub commands: &'a mut Commands<'w, 's>,
    pub meshes: &'a mut Assets<Mesh>,
    pub materials: &'a Materials,
    pub story: &'a mut Story,
}

impl Spawner<'_, '_, '_> {
    pub fn person(&mut self, role: Role, at: Vec3, group: u32) -> Entity {
        let story = &mut *self.story;
        let bandit = matches!(role, Role::Chief | Role::Bandit | Role::Robber(_));
        let outfit = match role {
            Role::Elder | Role::Priest | Role::King => Outfit::Robe,
            Role::Smith | Role::Innkeeper | Role::Miller => Outfit::Apron,
            Role::Guard | Role::Chief | Role::Duelist(_) => Outfit::Mail,
            _ if bandit => Outfit::Leather,
            Role::Peddler | Role::Traveller if story.chance(0.5) => Outfit::Robe,
            _ => Outfit::Tunic,
        };
        let mut look = Look::random(&mut story.rng, outfit);
        look.helm = role == Role::Guard;
        match role {
            Role::King => {
                look.cloth = Vec3::new(0.30, 0.02, 0.025);
                look.hair = Hair::Long;
                look.beard = true;
            }
            Role::Priest => {
                look.cloth = people::CLOTHS[5];
                look.hair = Hair::Bald;
            }
            Role::Miller => look.cloth = Vec3::new(0.40, 0.37, 0.31),
            _ => {}
        }
        if role == Role::Elder {
            look.hair_color = people::HAIR_COLORS[4];
        }
        if bandit && role != Role::Chief && story.chance(0.45) {
            look.hair = Hair::Hood;
        }
        if role == Role::Chief {
            look.cloth = people::CLOTHS[1];
        }
        let held = match role {
            Role::Chief => Some(Item::Greataxe),
            Role::Guard | Role::Duelist(_) | Role::King => Some(Item::IronSword),
            Role::Bandit | Role::Robber(_) => Some(
                [Item::Club, Item::Club, Item::Axe, Item::Dagger, Item::IronSword]
                    [story.rng.index(5)],
            ),
            Role::Traveller => [None, Some(Item::Club), Some(Item::Dagger), Some(Item::IronSword)]
                [story.rng.index(4)],
            Role::RunawayLeader => Some(Item::Club),
            _ => None,
        };
        let health = match role {
            Role::Chief => 130.0,
            Role::King => 160.0,
            Role::Guard | Role::Duelist(_) => 85.0,
            Role::Traveller => 75.0,
            _ if bandit => 48.0,
            _ => 45.0,
        };
        let name = match role {
            Role::Elder => story.elder.clone(),
            Role::Chief => story.chief.clone(),
            Role::King => story.king.clone(),
            Role::Guard if group == CITY => "King's Guard".into(),
            Role::RunawayLeader => story.runaway.clone(),
            _ if group < FIRST_EVENT_GROUP => story.name(),
            _ => story.full_name(),
        };
        let (side, mind, roam) = match role {
            _ if bandit && group >= FIRST_EVENT_GROUP => (Side::Bandit, Mind::Approach, 5.0),
            Role::Chief => (Side::Bandit, Mind::Stay, 0.0),
            Role::Bandit | Role::Robber(_) => (Side::Bandit, Mind::Roam, 7.0),
            Role::King => (Side::Village, Mind::Stay, 0.0),
            Role::Smith => (Side::Village, Mind::Roam, 1.2),
            Role::Priest | Role::Merchant => (Side::Village, Mind::Roam, 0.8),
            Role::Miller => (Side::Village, Mind::Roam, 4.0),
            Role::Townsfolk => (Side::Village, Mind::Roam, 11.0),
            Role::Elder => (Side::Village, Mind::Roam, 3.0),
            Role::Innkeeper => (Side::Village, Mind::Roam, 0.9),
            Role::Guard => (Side::Village, Mind::Roam, 14.0),
            Role::Villager => (Side::Village, Mind::Roam, 9.0),
            Role::RunawayLeader | Role::Runaway => (Side::Neutral, Mind::Roam, 2.0),
            Role::Wounded { .. } => (Side::Neutral, Mind::Stay, 0.0),
            Role::Fugitive { .. } => (Side::Neutral, Mind::Flee(60.0), 0.0),
            _ => (Side::Neutral, Mind::Approach, 5.0),
        };
        let yaw = story.rng.range(0.0, TAU);
        let troubled = match role {
            Role::Villager | Role::Innkeeper | Role::Miller => true,
            Role::Townsfolk => story.chance(0.4),
            _ => false,
        };
        let quest = troubled.then(|| story.add_quest(&name, at));
        let npc = Npc {
            life: life_story(&mut story.rng),
            role,
            side,
            mind,
            home: at,
            roam,
            foe: None,
            group,
            // The camp lets strangers walk in and state their business.
            calm: bandit,
            brave: bandit || held.is_some(),
            opinion: story.rng.index(21) as i32 - 10,
            quest,
            talked: false,
            goal: None,
            wait: story.rng.range(0.0, 4.0),
            cooldown: 0.0,
            patience: 45.0,
            name: name.clone(),
        };
        let entity =
            people::spawn(self.commands, self.meshes, self.materials, &look, at, yaw, held);
        let now = if matches!(role, Role::Wounded { .. }) { health * 0.3 } else { health };
        self.commands.entity(entity).insert((
            Life,
            Name::new(name),
            npc,
            Health { now, max: health },
        ));
        entity
    }
}

fn populate(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    materials: Res<Materials>,
    buildings: Res<Buildings>,
    mut story: ResMut<Story>,
) {
    let mut spawner = Spawner {
        commands: &mut commands,
        meshes: &mut meshes,
        materials: &materials,
        story: &mut story,
    };
    let doors = world::doorsteps();
    for i in 0..2 {
        let at = buildings.spot("inn", "keeper", world::inn(i)).translation;
        spawner.person(Role::Innkeeper, at, WAYSIDE);
        let at = buildings.spot("mill", "miller", world::mill(i)).translation;
        spawner.person(Role::Miller, on_ground(at.x, at.z), WAYSIDE);
    }
    spawner.person(Role::Elder, doors[0], VILLAGERS);
    let anvil = buildings.spot("smithy", "smith", world::smithy()).translation;
    spawner.person(Role::Smith, anvil, VILLAGERS);
    let commons = VILLAGE.center + world::COMMONS;
    for (x, z) in [(-7.0, -2.5), (4.0, 4.0)] {
        spawner.person(Role::Guard, on_ground(commons.x + x, commons.y + z), VILLAGERS);
    }
    for i in 0..5 {
        let door = doors[1 + i];
        let at = on_ground(door.x, door.z);
        spawner.person(Role::Villager, at, VILLAGERS);
    }
    let priest = buildings.spot("church", "priest", world::church()).translation;
    spawner.person(Role::Priest, priest, VILLAGERS);

    let throne = buildings.spot("keep", "throne", world::keep());
    let king = spawner.person(Role::King, throne * Vec3::new(0.0, 0.05, 1.0), CITY);
    post(spawner.commands, king, throne * Vec3::Z * 9.0);
    for (model, at) in [("gatehouse", world::gatehouse()), ("keep", world::keep())] {
        for spot in ["guard0", "guard1"] {
            let place = buildings.spot(model, spot, at).translation;
            let guard = spawner.person(Role::Guard, place, CITY);
            post(spawner.commands, guard, at * Vec3::Z * 30.0);
        }
    }
    for at in world::city_stalls() {
        let seller = buildings.spot("stall", "seller", at).translation;
        let seller = spawner.person(Role::Merchant, on_ground(seller.x, seller.z), CITY);
        post(spawner.commands, seller, at * Vec3::Z * 5.0);
    }
    for i in 0..9 {
        let x = terrain::CITY.center.x - 32.0 + i as f32 * 5.2;
        let z = if i % 2 == 0 { 1.8 } else { -1.8 };
        spawner.person(Role::Townsfolk, on_ground(x, z), CITY);
    }

    spawner.person(Role::RunawayLeader, world::ruin_inside(-0.4, 0.2), RUNAWAYS);
    for i in 0..1 + spawner.story.rng.index(3) {
        spawner.person(Role::Runaway, world::ruin_inside(-1.8 + i as f32 * 1.6, -1.0), RUNAWAYS);
    }
    spawner.person(Role::Chief, world::chief_seat(), CAMP_GANG);
    for i in 0..4 + spawner.story.rng.index(2) {
        let p = CAMP.center + Vec2::from_angle(i as f32 * 1.3) * 3.6;
        spawner.person(Role::Bandit, on_ground(p.x, p.y), CAMP_GANG);
    }
}

/// Gives someone a place to stand, looking towards a point.
fn post(commands: &mut Commands, who: Entity, towards: Vec3) {
    commands.entity(who).queue(move |mut entity: EntityWorldMut| {
        let at = entity.get::<Transform>().unwrap().translation;
        entity.get_mut::<Character>().unwrap().face(towards - at);
        entity.get_mut::<Npc>().unwrap().mind = Mind::Stay;
    });
}

#[derive(Clone, Copy)]
struct Seen {
    entity: Entity,
    at: Vec3,
    side: Side,
    calm: bool,
    is_player: bool,
}

/// Picks a direction near `toward` that isn't blocked by a wall or a tree.
fn steer_around(space: &SpatialQuery, at: Vec3, toward: Vec3, seed: u32) -> Vec3 {
    let filter = SpatialQueryFilter::from_mask(Layer::World);
    // People disagree about which way round is quicker.
    let lean = if seed.is_multiple_of(2) { 1.0 } else { -1.0 };
    for angle in [0.0, 0.5, -0.5, 1.0, -1.0, 1.6, -1.6, 2.3, -2.3] {
        let way = Quat::from_rotation_y(angle * lean) * toward;
        let Ok(dir) = Dir3::new(way) else { return Vec3::ZERO };
        let blocked = space
            .cast_shape(
                &Collider::sphere(0.3),
                (at - Vec3::Y * 0.25).real(),
                Quat::IDENTITY,
                dir,
                &ShapeCastConfig::from_max_distance(1.4),
                &filter,
            )
            .is_some_and(|hit| hit.normal1.y < 0.6);
        if !blocked {
            return way;
        }
    }
    -toward
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn think(
    mut npcs: Query<(Entity, &mut Npc, &mut Character, &Transform, &Held), Without<Player>>,
    player: Query<(Entity, &Transform, &Character), With<Player>>,
    space: SpatialQuery,
    talk: Res<Talk>,
    mut story: ResMut<Story>,
    time: Res<Time>,
) {
    let dt = time.delta_secs();
    let player = player.single().ok().filter(|p| !p.2.dead).map(|p| (p.0, p.1.translation));
    let mut seen: Vec<Seen> = npcs
        .iter()
        .filter(|n| !n.2.dead)
        .map(|(entity, npc, _, t, _)| Seen {
            entity,
            at: t.translation,
            side: npc.side,
            calm: npc.calm,
            is_player: false,
        })
        .collect();
    if let Some((entity, at)) = player {
        seen.push(Seen { entity, at, side: Side::Friend, calm: false, is_player: true });
    }
    let joined = story.fate == Fate::Joined;
    let outlaw = story.crimes >= 3;

    for (entity, mut npc, mut body, transform, held) in &mut npcs {
        if body.dead {
            continue;
        }
        body.wish = Vec3::ZERO;
        let at = transform.translation;
        // Everyone holds still while the player is in a conversation.
        if let Some(conversation) = &talk.0 {
            if conversation.npc == entity
                && let Some((_, p)) = player
            {
                body.face(p - at);
            }
            continue;
        }
        npc.cooldown -= dt;
        let nearest = |reach: f32, wanted: &dyn Fn(&Seen) -> bool| {
            seen.iter()
                .filter(|s| s.entity != entity && s.at.distance(at) < reach && wanted(s))
                .min_by(|a, b| a.at.distance(at).total_cmp(&b.at.distance(at)))
                .copied()
        };

        // Forget enemies who are dead or far away.
        if let Some(foe) = npc.foe {
            let near = seen.iter().any(|s| s.entity == foe && s.at.distance(at) < 32.0);
            if !near {
                npc.foe = None;
            }
        }
        if npc.foe.is_none() {
            let enemy = match npc.side {
                Side::Bandit if !npc.calm => nearest(16.0, &|s| {
                    (s.is_player && !joined)
                        || (!s.is_player && matches!(s.side, Side::Village | Side::Friend))
                }),
                Side::Friend => nearest(12.0, &|s| s.side == Side::Bandit && !s.calm),
                Side::Village if npc.role == Role::Guard => nearest(16.0, &|s| {
                    (s.side == Side::Bandit && !s.calm) || (s.is_player && outlaw)
                }),
                _ => None,
            };
            npc.foe = enemy.map(|s| s.entity);
            // Everyone else runs from trouble.
            if !npc.brave && !matches!(npc.mind, Mind::Flee(_) | Mind::Stay) {
                let threat = nearest(8.0, &|s| {
                    (s.side == Side::Bandit && !s.calm)
                        || (s.is_player && outlaw && npc.side == Side::Village)
                });
                if threat.is_some() {
                    npc.mind = Mind::Flee(5.0);
                }
            }
        }

        let mut go: Option<(Vec3, f32)> = None;
        if let Some(foe) = npc.foe.and_then(|foe| seen.iter().find(|s| s.entity == foe)) {
            let d = foe.at - at;
            let distance = d.length();
            body.face(d);
            if distance > 1.7 {
                go = Some((d, if npc.role == Role::Chief { 4.2 } else { 4.9 }));
            } else if npc.cooldown <= 0.0 {
                let weapon = held.0.and_then(Item::weapon).unwrap_or(crate::items::FISTS);
                body.attack(weapon.seconds * 1.35);
                npc.cooldown = weapon.seconds * 1.35 + story.rng.range(0.35, 1.1);
            } else if npc.cooldown > 0.5 {
                // Circle while waiting for an opening.
                let side = if entity.index_u32().is_multiple_of(2) { Vec3::Y } else { Vec3::NEG_Y };
                go = Some((d.cross(side), 1.3));
            }
        } else {
            match npc.mind {
                Mind::Stay => {
                    if let Some((_, p)) = player.filter(|(_, p)| p.distance(at) < 6.0) {
                        body.face(p - at);
                    }
                }
                Mind::Follow => {
                    if let Some((_, p)) = player {
                        let d = p - at;
                        if d.length() > 3.2 {
                            go = Some((d, if d.length() > 7.0 { 6.9 } else { 3.9 }));
                        }
                    }
                }
                Mind::Approach => {
                    npc.patience -= dt;
                    if let Some((_, p)) = player {
                        let d = p - at;
                        let stop = if npc.role == Role::Bandit { 3.8 } else { 2.0 };
                        body.face(d);
                        if d.length() > stop {
                            go = Some((d, if npc.side == Side::Bandit { 4.6 } else { 3.6 }));
                        }
                    }
                    if npc.patience < 0.0 {
                        if npc.side == Side::Bandit {
                            npc.calm = false;
                            npc.mind = Mind::Roam;
                            npc.home = at;
                        } else {
                            npc.mind = Mind::Leave;
                        }
                    }
                }
                Mind::Flee(left) => {
                    npc.mind = if left > dt { Mind::Flee(left - dt) } else { Mind::Roam };
                    let threat = nearest(24.0, &|s| {
                        (s.side == Side::Bandit && !s.calm) || (s.is_player && npc.opinion < -30)
                    });
                    match threat {
                        Some(threat) => {
                            let mut away = (at - threat.at).normalize_or(Vec3::X);
                            // Fugitives hope the player will help.
                            if let (Role::Fugitive { .. }, Some((_, p))) = (npc.role, player)
                                && p.distance(at) > 5.0
                            {
                                away = (p - at).normalize_or_zero() + away * 0.4;
                            }
                            // Don't get pinned against the edge of the map.
                            if !terrain::inside(at.xz(), 12.0) {
                                away -= at.with_y(0.0).normalize() * 1.2;
                            }
                            go = Some((away, 5.2));
                        }
                        // Safe again. A fugitive has someone to thank.
                        None if matches!(npc.role, Role::Fugitive { .. }) => {
                            npc.mind = Mind::Approach
                        }
                        None => npc.mind = Mind::Roam,
                    }
                }
                Mind::Leave => {
                    let away = player.map_or(Vec3::X, |(_, p)| at - p);
                    let edge = !terrain::inside(at.xz(), 1.0);
                    if !edge {
                        go = Some((away, 3.4));
                    }
                }
                Mind::Roam => {
                    npc.wait -= dt;
                    match npc.goal {
                        Some(goal) if goal.xz().distance(at.xz()) > 0.6 && npc.wait > -14.0 => {
                            go = Some((goal - at, 1.35));
                        }
                        Some(_) => {
                            npc.goal = None;
                            npc.wait = story.rng.range(2.0, 9.0);
                        }
                        None if npc.wait < 0.0 && npc.roam > 0.0 => {
                            let out = Vec2::from_angle(story.rng.range(0.0, TAU))
                                * npc.roam
                                * story.rng.unit().sqrt();
                            npc.goal = Some(on_ground(npc.home.x + out.x, npc.home.z + out.y));
                            npc.wait = 0.0;
                        }
                        // Look at whoever comes close.
                        None => {
                            if let Some((_, p)) = player.filter(|(_, p)| p.distance(at) < 3.5) {
                                let d = p - at;
                                let turn = angle_between(body.yaw, (-d.x).atan2(-d.z));
                                body.yaw += turn * (1.0 - (-5.0 * dt).exp());
                            }
                        }
                    }
                }
            }
        }

        if let Some((toward, speed)) = go {
            let toward = toward.with_y(0.0).normalize_or_zero();
            let mut way = steer_around(&space, at, toward, entity.index_u32());
            if npc.foe.is_none() {
                let turn = angle_between(body.yaw, (-way.x).atan2(-way.z));
                body.yaw += turn * (1.0 - (-8.0 * dt).exp());
            }
            // Keep a little space between people.
            if let Some(close) = nearest(0.9, &|_| true) {
                way += (at - close.at).with_y(0.0).normalize_or_zero() * 0.7;
            }
            body.wish = way.normalize_or_zero() * speed;
        }
    }
}

/// How people take being attacked, or seeing it happen.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn react(
    mut commands: Commands,
    mut hurt: MessageReader<Hurt>,
    mut died: MessageReader<Died>,
    mut npcs: Query<
        (Entity, &mut Npc, &Transform, &mut Health, &Character, &Held),
        Without<Player>,
    >,
    mut player: Query<(Entity, &Transform, &mut Health), With<Player>>,
    mut story: ResMut<Story>,
    mut bag: ResMut<Inventory>,
    mut notices: ResMut<Notices>,
) {
    let Ok((player, _, mut player_health)) = player.single_mut() else {
        hurt.clear();
        died.clear();
        return;
    };
    for &Hurt { target, by, .. } in hurt.read() {
        if target == player {
            // A duel is over before anyone dies of it.
            if let Ok((_, mut npc, ..)) = npcs.get_mut(by)
                && let Role::Duelist(stake) = npc.role
                && player_health.now < 25.0
            {
                player_health.now = player_health.now.max(10.0);
                let paid = stake.min(bag.count(Item::Coin));
                bag.take(Item::Coin, paid);
                npc.foe = None;
                npc.role = Role::Traveller;
                npc.mind = Mind::Leave;
                notices.push(format!("{} wins the duel and takes {paid} coins", npc.name));
            }
            // Friends come to help.
            for (_, mut npc, ..) in &mut npcs {
                if npc.side == Side::Friend && npc.foe.is_none() && by != player {
                    npc.foe = Some(by);
                }
            }
            continue;
        }
        let Ok((_, mut npc, at, mut health, character, _)) = npcs.get_mut(target) else { continue };
        if character.dead {
            continue;
        }
        let (side, group, at) = (npc.side, npc.group, at.translation);
        if let Role::Duelist(stake) = npc.role
            && by == player
            && npc.foe == Some(player)
        {
            if health.now < health.max * 0.35 {
                npc.foe = None;
                npc.role = Role::Traveller;
                npc.mind = Mind::Approach;
                npc.patience = 20.0;
                npc.opinion = 40;
                health.now = health.max * 0.6;
                bag.add(Item::Coin, stake);
                notices.push(format!("{} yields. +{stake} Coin", npc.name));
                story.note(format!("I beat {} in a fair fight.", npc.name));
            }
            continue;
        }
        npc.calm = false;
        if npc.brave {
            npc.foe = Some(by);
        } else {
            npc.mind = Mind::Flee(12.0);
        }
        if by == player {
            npc.opinion -= 40;
            if side == Side::Friend {
                npc.side = Side::Neutral;
                notices.push(format!("{} is no longer your friend", npc.name));
            }
            if side == Side::Village {
                story.crimes += 1;
                notices.push("People will hear of that");
            }
        }
        // Their companions join in.
        for (_, mut other, t, _, c, _) in &mut npcs {
            if other.group != group || c.dead || t.translation.distance(at) > 25.0 {
                continue;
            }
            other.calm = false;
            if other.foe.is_none()
                && other.brave
                && (side != Side::Village || other.role == Role::Guard)
            {
                other.foe = Some(by);
            }
        }
    }

    for &Died { target, by } in died.read() {
        let Ok((_, mut npc, _, _, _, held)) = npcs.get_mut(target) else { continue };
        npc.foe = None;
        let mut things: Vec<(Item, u32)> = held.0.into_iter().map(|item| (item, 1)).collect();
        let rng = &mut story.rng;
        things.push((Item::Coin, 2 + rng.index(14) as u32));
        match npc.role {
            Role::Peddler => {
                things.extend([(Item::Bandage, 2), (Item::Bread, 3), (Item::IronIngot, 1)])
            }
            Role::Chief => things.push((Item::Coin, 40)),
            _ if rng.unit() < 0.5 => {
                things.push((
                    [Item::Bread, Item::Bandage, Item::Apple, Item::Mushroom][rng.index(4)],
                    1,
                ));
            }
            _ => {}
        }
        commands.entity(target).insert(Loot(things));

        let name = npc.name.clone();
        let friend_did_it = npcs.get(by).is_ok_and(|n| n.1.side == Side::Friend);
        let (_, npc, ..) = npcs.get(target).unwrap();
        for quest in &mut story.quests {
            let Quest { giver, stage, .. } = quest;
            if *giver == name && matches!(stage, Stage::Active | Stage::Offered) {
                *stage = Stage::Failed;
            }
        }
        match npc.role {
            Role::Chief => {
                story.fate = Fate::Dead;
                story.knows_camp = true;
                story.note(format!("{name} is dead. The gang won't last without a leader."));
                notices.push(format!("{name} is dead"));
            }
            Role::Elder => {
                story.elder_dead = true;
                story
                    .note(format!("{name}, the elder, is dead. Whatever happens now is up to me."));
                notices.push(format!("{name} is dead. Nobody is left to tell you what to do"));
            }
            Role::RunawayLeader => {
                if !story.knows_camp {
                    story.knows_camp = true;
                    notices.push("There's a scrap of a map here. It shows the bandits' camp");
                }
                story.note(format!("{name} died in the ruin."));
            }
            _ => {}
        }
        if npc.side == Side::Friend {
            story.friends = story.friends.saturating_sub(1);
            story.note(format!("My friend {name} is dead."));
            notices.push(format!("{name} is dead"));
        }
        if by == player || friend_did_it {
            match npc.side {
                Side::Bandit => {
                    for done in story.count_kill() {
                        notices.push(done);
                    }
                }
                Side::Village => {
                    story.crimes += 3;
                    story.note(format!("I killed {name}. That won't be forgiven."));
                }
                _ => story.kills += 1,
            }
        }
    }
}

/// Clears away people from past events once they're out of sight.
fn bury(
    mut commands: Commands,
    npcs: Query<(Entity, &Npc, &Transform, &Character)>,
    player: Query<&Transform, With<Player>>,
) {
    let Ok(player) = player.single() else { return };
    for (entity, npc, at, character) in &npcs {
        let distance = at.translation.distance(player.translation);
        let finished = character.dead || npc.mind == Mind::Leave;
        let passing = npc.group >= FIRST_EVENT_GROUP && npc.side != Side::Friend;
        if (passing && ((finished && distance > 45.0) || distance > 95.0))
            || (npc.mind == Mind::Leave && distance > 60.0)
        {
            commands.entity(entity).despawn();
        }
    }
}

// Used by `playtest` to keep scripted scenes free of interference.
pub fn hold_still(npc: &mut Npc) {
    npc.roam = 0.0;
    npc.goal = None;
}

#[cfg(test)]
pub fn test_npc(role: Role, side: Side) -> Npc {
    Npc {
        name: "Someone".into(),
        role,
        side,
        mind: Mind::Roam,
        home: Vec3::ZERO,
        roam: 0.0,
        foe: None,
        group: 0,
        calm: true,
        brave: side == Side::Bandit,
        opinion: 0,
        quest: None,
        life: String::new(),
        talked: false,
        goal: None,
        wait: 0.0,
        cooldown: 0.0,
        patience: 45.0,
    }
}
