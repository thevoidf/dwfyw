//! Places out in the woods that are never the same: camps, graves, strange
//! faiths and buried chests. A place stays until everyone there is dead. Some
//! minutes later, another one of any kind turns up somewhere else.

use crate::{
    Life, Screen,
    buildings::Buildings,
    events::PAUSE,
    interact::{Choppable, Loot, Mineable, Pickup},
    items::{Item, ItemModels, Station},
    npc::{self, FIRST_PLACE_GROUP, Mind, Npc, Role, Side, Spawner},
    people::Character,
    player::{Controls, Notices, Player},
    story::Story,
    terrain::{self, Rng, SITES, Season, on_ground},
    textures::Materials,
    unique::{Grade, treasure},
    world::{self, Meadow, Models, Owned, WorldReset},
};
use bevy::{
    ecs::{entity_disabling::Disabled, query::Allow, system::SystemParam},
    mesh::skinning::SkinnedMeshInverseBindposes,
    prelude::*,
};
use std::f32::consts::{PI, TAU};

pub fn plugin(app: &mut App) {
    app.init_resource::<Places>()
        .add_systems(OnEnter(Screen::Menu), settle.after(WorldReset).after(npc::populate))
        .add_systems(Update, watch.run_if(in_state(Screen::Playing)));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bandits,
    Cult,
    Graves,
    Hermit,
    Chest,
    /// Only on the island, like all that follow.
    Pirates,
    Barrow,
    Hoard,
    /// Bones that still hold a castle. Only in the land of winter.
    Garrison,
    /// The church in the bog, and who was in it.
    Crypt,
}

impl Kind {
    /// What can be found in the woods.
    pub const WOODS: [Self; 5] =
        [Self::Bandits, Self::Cult, Self::Graves, Self::Hermit, Self::Chest];
    /// What can be found on the island.
    pub const ISLAND: [Self; 3] = [Self::Pirates, Self::Barrow, Self::Hoard];

    fn on_island(self) -> bool {
        Self::ISLAND.contains(&self)
    }

    /// Room to leave between two places. Robbers near the graves would join
    /// every fight there, and it would look as if the dead were shooting.
    fn gap(self, other: Self) -> f32 {
        match (self, other) {
            (Self::Bandits, Self::Graves) | (Self::Graves, Self::Bandits) => 45.0,
            // They can't stand each other either.
            (Self::Pirates, Self::Barrow | Self::Hoard)
            | (Self::Barrow | Self::Hoard, Self::Pirates) => 20.0,
            _ if self.on_island() => 8.0,
            _ => 12.0,
        }
    }

    /// How much ground it takes, in metres.
    fn radius(self) -> f32 {
        match self {
            Self::Bandits | Self::Graves => 7.0,
            Self::Pirates | Self::Barrow => 6.5,
            Self::Garrison | Self::Crypt => 7.0,
            Self::Hoard => 2.4,
            Self::Cult => 7.5,
            Self::Hermit => 5.0,
            Self::Chest => 1.6,
        }
    }
}

pub struct Place {
    pub kind: Kind,
    pub at: Vec3,
    pub group: u32,
    /// The land it is in, if that has a season.
    land: Option<Season>,
    /// It is always here, and fills up again once nobody is near.
    fixed: bool,
    seen: bool,
    /// Seconds until another place takes over, once nobody is left alive here.
    pub quiet: Option<f32>,
    /// That has happened. What is left goes away when nobody is looking.
    replaced: bool,
}

impl Place {
    fn new(kind: Kind, at: Vec3, group: u32) -> Self {
        let land = Season::at(at.xz());
        let fixed = FIXED.iter().any(|f| f.0 == kind && f.1.center == at.xz());
        Self { kind, at, group, land, fixed, seen: false, quiet: None, replaced: false }
    }
}

#[derive(Resource, Default)]
pub struct Places {
    pub all: Vec<Place>,
    next: u32,
    wait: f32,
}

/// Everything that goes away together with a place.
#[derive(Component)]
struct Belongs(u32);

const AT_FIRST: [(Kind, usize); 8] = [
    (Kind::Bandits, 2),
    (Kind::Cult, 2),
    (Kind::Graves, 2),
    (Kind::Hermit, 1),
    (Kind::Chest, 6),
    (Kind::Pirates, 1),
    (Kind::Barrow, 1),
    (Kind::Hoard, 2),
];

/// What is always in the same place, in the lands with a season.
const FIXED: [(Kind, &terrain::Site); 6] = [
    (Kind::Cult, &terrain::STONES),
    (Kind::Pirates, &terrain::COVE),
    (Kind::Graves, &terrain::BARROWS),
    (Kind::Crypt, &terrain::SUNKEN),
    (Kind::Cult, &terrain::RING),
    (Kind::Garrison, &terrain::OLD_KEEP),
];

/// What else there is in each land. Together with the above, all of them are as
/// dangerous as the land around the start, and hide as much.
fn at_first(land: Season) -> [(Kind, usize); 5] {
    let (cults, graves) = match land {
        Season::Spring => (1, 2),
        Season::Summer | Season::Winter => (2, 1),
        Season::Fall => (0, 1),
    };
    let chests = if land == Season::Fall { 5 } else { 6 };
    [
        (Kind::Bandits, 2),
        (Kind::Cult, cults),
        (Kind::Graves, graves),
        (Kind::Hermit, 1),
        (Kind::Chest, chests),
    ]
}

/// Somewhere in the woods or on the island with room for a place, away from all
/// others.
fn find_spot(
    rng: &mut Rng,
    kind: Kind,
    land: Option<Season>,
    others: &[Place],
    away: Vec2,
    far: f32,
) -> Option<Vec3> {
    let r = kind.radius();
    // Robbers live in the big camp, and sometimes in the empty houses.
    let lairs: Vec<Vec2> = (0..terrain::FORSAKEN.len())
        .map(|i| world::forsaken(i).translation.xz())
        .chain([terrain::CAMP.center])
        .collect();
    let robbed = |p: Vec2| {
        kind == Kind::Graves
            && lairs.iter().any(|lair| lair.distance(p) < r + kind.gap(Kind::Bandits))
    };
    // Places stay, so bad neighbours would spoil an inn for a whole life.
    let unwelcome = |p: Vec2| {
        matches!(kind, Kind::Bandits | Kind::Cult | Kind::Graves)
            && if land.is_some() {
                SITES.iter().any(|site| site.center.distance(p) < site.radius + r + 20.0)
            } else {
                [&terrain::INNS[0], &terrain::INNS[1], &terrain::VILLAGE]
                    .iter()
                    .any(|site| site.center.distance(p) < site.radius + r + 24.0)
            }
    };
    let island = kind.on_island();
    for _ in 0..3000 {
        let p = if island {
            let out = Vec2::from_angle(rng.range(0.0, TAU)) * rng.unit().sqrt();
            terrain::ISLE.center + out * (terrain::ISLE.radius + 4.0)
        } else if let Some([low, high]) = land.map(Season::bounds) {
            Vec2::new(rng.range(low.x, high.x), rng.range(low.y, high.y))
        } else {
            Vec2::new(rng.range(-150.0, 145.0), rng.range(-100.0, 100.0))
        };
        let apart = |o: &Place| o.at.xz().distance(p) > r + o.kind.radius() + kind.gap(o.kind);
        if robbed(p)
            || unwelcome(p)
            || p.distance(away) < far
            || !others.iter().all(apart)
            || !terrain::inside(p, r + 5.0)
        {
            continue;
        }
        let around = (0..8).map(|i| p + Vec2::from_angle(i as f32 * TAU / 8.0) * r);
        let level = on_ground(p.x, p.y).y;
        let woods = around.clone().map(|q| terrain::forest(q.x, q.y)).sum::<f32>() / 8.0;
        let good = around.chain([p]).all(|q| {
            terrain::built(q.x, q.y) == 0.0
                && terrain::trodden(q.x, q.y) < 0.1
                && (terrain::height(q.x, q.y) - level).abs() < 0.16 * r + 0.2
        });
        let good = good && (!(island || land.is_some()) || level > 0.9);
        // Not all of these lands have thick woods.
        let good = good
            && land.is_none_or(|land| {
                land.share(p.x, p.y) > 0.6
                    && !terrain::on_ice(p.x, p.y)
                    && terrain::crop(p.x, p.y).is_none()
            });
        if good && (island || woods > if land.is_some() { 0.03 } else { 0.25 }) {
            return Some(on_ground(p.x, p.y));
        }
    }
    None
}

/// What it takes to set up a place.
#[derive(SystemParam)]
pub struct Tools<'w, 's> {
    commands: Commands<'w, 's>,
    meshes: ResMut<'w, Assets<Mesh>>,
    binds: ResMut<'w, Assets<SkinnedMeshInverseBindposes>>,
    materials: Res<'w, Materials>,
    buildings: Res<'w, Buildings>,
    models: Res<'w, Models>,
    items: Res<'w, ItemModels>,
    story: ResMut<'w, Story>,
    meadow: ResMut<'w, Meadow>,
    #[allow(clippy::type_complexity)]
    wild: Query<
        'w,
        's,
        (Entity, &'static Transform),
        (Or<(With<Choppable>, With<Mineable>, With<Pickup>)>, Allow<Disabled>),
    >,
}

impl Tools<'_, '_> {
    fn person(&mut self, role: Role, at: Vec3, group: u32) -> Entity {
        let mut spawner = Spawner {
            commands: &mut self.commands,
            meshes: &mut self.meshes,
            binds: &mut self.binds,
            materials: &self.materials,
            story: &mut self.story,
        };
        spawner.person(role, on_ground(at.x, at.z), group)
    }

    /// Puts a model on the ground at a place, turned about its own middle.
    fn put(
        &mut self,
        model: &str,
        title: &'static str,
        at: Vec3,
        turn: f32,
        group: u32,
    ) -> Transform {
        let at = Transform::from_translation(on_ground(at.x, at.z))
            .with_rotation(Quat::from_rotation_y(turn));
        let thing = self.buildings.put(&mut self.commands, &self.materials, model, title, at);
        self.commands.entity(thing).insert((Life, Belongs(group)));
        at
    }

    fn campfire(&mut self, at: Vec3, group: u32) {
        let at = self.put("fire_pit", "Fire Pit", at, 0.0, group).translation;
        let fire = world::fire(
            &mut self.commands,
            &self.models,
            &self.materials,
            at + Vec3::Y * 0.08,
            1.0,
            Station::Fire,
            f32::INFINITY,
        );
        self.commands.entity(fire).insert((Life, Belongs(group)));
    }

    fn chest(
        &mut self,
        title: &'static str,
        at: Transform,
        luck: f32,
        group: u32,
        owner: Option<Owned>,
    ) {
        let things = treasure(&mut self.story.rng, luck);
        let chest = self.buildings.put(&mut self.commands, &self.materials, "chest", title, at);
        self.commands.entity(chest).insert((Life, Belongs(group), Loot(things)));
        if let Some(owner) = owner {
            self.commands.entity(chest).insert(owner);
        }
    }

    fn raise(&mut self, kind: Kind, at: Vec3, group: u32) {
        let r = kind.radius();
        // Whoever came here made some room first.
        for (entity, t) in &self.wild {
            if t.translation.xz().distance(at.xz()) < r + 0.4 {
                self.commands.entity(entity).despawn();
            }
        }
        let turn = self.story.rng.range(0.0, TAU);
        // A point some way out, and the turn that makes +Z face the middle.
        let around = |angle: f32, far: f32| {
            let a = turn + angle;
            (at + Vec3::new(a.sin(), 0.0, a.cos()) * far, a + PI)
        };
        match kind {
            Kind::Bandits => {
                self.meadow.mow(at.xz(), 3.2);
                self.campfire(at, group);
                for angle in [-1.1, 1.2] {
                    let (p, facing) = around(angle, 5.0);
                    self.put("tent", "Tent", p, facing, group);
                }
                let (p, facing) = around(PI - 0.4, 2.1);
                self.put("log_seat", "Log", p, facing + PI, group);
                let (p, _) = around(PI + 0.9, 4.6);
                self.put("barrel", "Barrel", p, 0.0, group);
                let (p, facing) = around(0.05, 4.4);
                let chest = Transform::from_translation(on_ground(p.x, p.z))
                    .with_rotation(Quat::from_rotation_y(facing));
                self.chest("Robbers' Chest", chest, 0.35, group, None);
                for i in 0..3 + self.story.rng.index(2) {
                    let (p, _) = around(i as f32 * 1.7 + 0.7, 3.0);
                    self.person(Role::Bandit, p, group);
                }
            }
            Kind::Cult => {
                self.meadow.mow(at.xz(), 3.0);
                let cult = self.story.add_cult(group);
                let book = self.story.cults[cult].book;
                self.campfire(at, group);
                for i in 0..7 {
                    let (p, facing) = around(PI + (i as f32 - 3.0) * 0.75, 5.6);
                    self.put("menhir", "Standing Stone", p, facing + i as f32, group);
                }
                let (p, facing) = around(0.0, 3.4);
                let altar = self.put("crate", "Altar", p, facing, group);
                let book = world::spawn_item(
                    &mut self.commands,
                    &self.items,
                    Item::Book(book),
                    1,
                    altar * Transform::from_xyz(0.0, 0.64, 0.0),
                );
                self.commands.entity(book).insert((Belongs(group), Owned::Place(group)));
                let (p, _) = around(0.42, 3.5);
                self.person(Role::Prophet, p, group);
                for i in 0..2 + self.story.rng.index(2) {
                    let (p, _) = around(1.5 + i as f32 * 1.1, 2.4);
                    self.person(Role::Cultist, p, group);
                }
            }
            Kind::Graves => {
                for i in 0..8 {
                    let row = (i / 4) as f32 * 3.6 - 1.8;
                    let p = Vec3::new((i % 4) as f32 * 2.3 - 3.45, 0.0, row);
                    if self.story.chance(0.85) {
                        let p = at + Quat::from_rotation_y(turn) * p;
                        let askew = self.story.rng.range(-0.15, 0.15);
                        self.put("grave", "Grave", p, turn + askew, group);
                        self.meadow.mow(p.xz(), 0.8);
                    }
                }
                let (p, facing) = around(0.0, 5.6);
                self.put("shrine", "Stone Cross", p, facing, group);
                let (p, facing) = around(0.42, 5.2);
                let chest = Transform::from_translation(on_ground(p.x, p.z))
                    .with_rotation(Quat::from_rotation_y(facing));
                self.chest("Dead Man's Chest", chest, 0.7, group, None);
                for i in 0..3 + self.story.rng.index(2) {
                    let (p, _) = around(i as f32 * 1.6 + 0.8, 3.0);
                    self.person(Role::Zombie, p, group);
                }
            }
            Kind::Hermit => {
                self.meadow.mow(at.xz(), 2.2);
                self.campfire(at, group);
                let (p, facing) = around(0.3, 3.7);
                self.put("tent", "Tent", p, facing, group);
                let (p, facing) = around(PI + 0.8, 2.0);
                self.put("log_seat", "Log", p, facing + PI, group);
                let (p, _) = around(-1.0, 2.2);
                self.person(Role::Magician, p, group);
            }
            Kind::Pirates => {
                self.meadow.mow(at.xz(), 3.0);
                self.campfire(at, group);
                for angle in [-0.9, 1.0] {
                    let (p, facing) = around(angle, 4.9);
                    self.put("tent", "Tent", p, facing, group);
                }
                for (angle, far, model, title) in [
                    (PI - 0.5, 2.1, "log_seat", "Log"),
                    (PI + 1.0, 4.3, "barrel", "Rum"),
                    (PI + 1.22, 4.6, "barrel", "Rum"),
                    (PI + 0.7, 4.7, "crate", "Plunder"),
                ] {
                    let (p, facing) = around(angle, far);
                    self.put(model, title, p, facing + PI, group);
                }
                let (p, facing) = around(0.05, 4.2);
                let chest = Transform::from_translation(on_ground(p.x, p.z))
                    .with_rotation(Quat::from_rotation_y(facing));
                self.chest("Captain's Chest", chest, 0.8, group, None);
                let (p, _) = around(0.4, 3.0);
                self.person(Role::Captain, p, group);
                for i in 0..2 + self.story.rng.index(2) {
                    let (p, _) = around(i as f32 * 1.5 + 1.6, 2.9);
                    self.person(Role::Pirate, p, group);
                }
            }
            Kind::Barrow => {
                self.meadow.mow(at.xz(), 2.6);
                for i in 0..6 {
                    let (p, facing) = around(PI + (i as f32 - 2.5) * 0.85, 5.2);
                    self.put("menhir", "Standing Stone", p, facing + i as f32, group);
                }
                for (i, angle) in [-0.8, 0.0, 0.8].into_iter().enumerate() {
                    let (p, facing) = around(angle, 3.6 + (i % 2) as f32 * 0.7);
                    self.put("grave", "Sailor's Grave", p, facing, group);
                }
                let chest = Transform::from_translation(on_ground(at.x, at.z))
                    .with_rotation(Quat::from_rotation_y(turn + PI));
                self.chest("Drowned Man's Chest", chest, 0.8, group, None);
                for i in 0..3 + self.story.rng.index(2) {
                    let (p, _) = around(i as f32 * 1.6 + 0.8, 2.4);
                    self.person(Role::Skeleton, p, group);
                }
            }
            Kind::Garrison => {
                self.meadow.mow(at.xz(), 5.0);
                let hall = crate::lands::lair(&terrain::OLD_KEEP).unwrap();
                let chest = self.buildings.spot("ruin", "chest", hall);
                self.chest("The Old Lord's Chest", chest, 0.8, group, None);
                for i in 0..4 + self.story.rng.index(2) {
                    let (p, _) = around(i as f32 * 1.25, 8.5);
                    self.person(Role::Skeleton, p, group);
                }
            }
            Kind::Crypt => {
                let church = crate::lands::lair(&terrain::SUNKEN).unwrap();
                let chest = self.buildings.spot("ruin", "chest", church);
                let chest = chest * Transform::from_xyz(0.0, 0.42, 0.0);
                self.chest("Drowned Chest", chest, 0.7, group, None);
                for i in 0..3 + self.story.rng.index(2) {
                    let (p, _) = around(i as f32 * 1.6, 7.6);
                    self.person(Role::Zombie, p, group);
                }
            }
            Kind::Hoard => {
                let chest = Transform::from_translation(at - Vec3::Y * 0.12)
                    .with_rotation(Quat::from_rotation_y(turn) * Quat::from_rotation_z(-0.09));
                self.meadow.mow(at.xz(), 1.2);
                self.chest("Buried Treasure", chest, 0.7, group, None);
                for i in 0..1 + self.story.rng.index(2) {
                    let (p, _) = around(1.5 + i as f32 * 2.5, 1.7);
                    self.person(Role::Skeleton, p, group);
                }
            }
            Kind::Chest => {
                let chest = Transform::from_translation(at - Vec3::Y * 0.08)
                    .with_rotation(Quat::from_rotation_y(turn) * Quat::from_rotation_z(0.07));
                self.meadow.mow(at.xz(), 0.9);
                self.chest("Forgotten Chest", chest, 0.5, group, None);
                if self.story.chance(0.3) {
                    let (p, _) = around(2.0, 1.6);
                    self.person(Role::Zombie, p, group);
                }
            }
        }
    }

    /// Someone, or something, moves into the empty houses by the road.
    fn haunt(&mut self, i: usize, group: u32) {
        let home = world::forsaken(i);
        let inside = |x: f32, z: f32| home * Vec3::new(x, 0.06, z);
        // Whoever starts out with nothing must not meet them on the first steps.
        let near = home.translation.xz().distance(terrain::START) < 60.0;
        let who = if near { 2 } else { 0 } + self.story.rng.index(if near { 2 } else { 4 });
        for j in 0..2 {
            let p = inside(-0.9 + j as f32 * 1.3, 0.6 - j as f32 * 0.8);
            match who {
                0 => drop(self.person(Role::Zombie, p, group)),
                1 => drop(self.person(Role::Bandit, p, group)),
                2 => {
                    let squatter = self.person(Role::Traveller, p, group);
                    self.commands.entity(squatter).entry::<Npc>().and_modify(|mut npc| {
                        npc.mind = Mind::Stay;
                    });
                }
                _ => {}
            }
        }
        let at = home * Transform::from_translation(Vec3::new(1.5, 0.06, -1.8));
        self.chest("Dusty Chest", at, 0.3, group, None);
    }
}

fn settle(mut tools: Tools, mut places: ResMut<Places>) {
    *places = Places { next: FIRST_PLACE_GROUP, ..default() };
    for (kind, count) in AT_FIRST {
        for _ in 0..count {
            add(&mut tools, &mut places, kind, None, terrain::START, 24.0);
        }
    }
    for i in 0..terrain::FORSAKEN.len() {
        let group = places.next;
        places.next += 1;
        tools.haunt(i, group);
    }
    // People keep their savings at home, and notice when they are gone.
    let group = places.next;
    places.next += 1;
    for i in 0..3 {
        let (_, home) = world::cottage(i * 2);
        let at = home * Transform::from_xyz(-0.4, 0.12, -1.75);
        tools.chest("Family Chest", at, 0.25, group, Some(Owned::Household));
    }
    // The middle is the same whatever there is around it.
    let other = tools.story.rng.fork(5);
    let kept = std::mem::replace(&mut tools.story.rng, other);
    for (kind, site) in FIXED {
        found(&mut tools, &mut places, kind, site.ground());
    }
    for land in Season::ALL {
        for (kind, count) in at_first(land) {
            for _ in 0..count {
                add(&mut tools, &mut places, kind, Some(land), terrain::START, 24.0);
            }
        }
    }
    tools.story.rng = kept;
}

/// Returns whether there was room for it.
fn add(
    tools: &mut Tools,
    places: &mut Places,
    kind: Kind,
    land: Option<Season>,
    away: Vec2,
    far: f32,
) -> bool {
    let spot = find_spot(&mut tools.story.rng, kind, land, &places.all, away, far);
    let Some(at) = spot else { return false };
    found(tools, places, kind, at);
    true
}

fn found(tools: &mut Tools, places: &mut Places, kind: Kind, at: Vec3) {
    let group = places.next;
    places.next += 1;
    tools.raise(kind, at, group);
    places.all.push(Place::new(kind, at, group));
}

#[allow(clippy::too_many_arguments)]
fn watch(
    mut tools: Tools,
    mut places: ResMut<Places>,
    mut notices: ResMut<Notices>,
    controls: Res<Controls>,
    player: Single<&Transform, With<Player>>,
    things: Query<(Entity, &Belongs, Option<&Loot>)>,
    npcs: Query<(Entity, &Npc, &Character)>,
    time: Res<Time>,
) {
    if !controls.active() {
        return;
    }
    places.wait += time.delta_secs();
    if places.wait < 1.0 {
        return;
    }
    let passed = std::mem::take(&mut places.wait);
    let here = player.translation;
    for place in &mut places.all {
        let near = place.at.distance(here);
        if !place.seen && near < 24.0 {
            place.seen = true;
            let cult = tools.story.cults.iter().find(|cult| cult.group == place.group);
            if let Some((name, creed)) = cult.map(|c| (c.name.clone(), c.creed.clone())) {
                notices.push(format!("Someone chants: \"{creed}\""));
                tools.story.note(format!("I came upon {name}. \"{creed}\""));
            }
        }
        if let Some(left) = &mut place.quiet {
            *left -= passed;
            continue;
        }
        let alive = npcs.iter().any(|(_, npc, body)| {
            npc.group == place.group && npc.side != Side::Friend && !body.dead
        });
        let full = matches!(place.kind, Kind::Chest | Kind::Hoard)
            && things.iter().any(|(_, belongs, loot)| {
                belongs.0 == place.group && loot.is_some_and(|loot| !loot.0.is_empty())
            });
        if !alive && !full {
            place.quiet = Some(PAUSE);
            tools.story.abandoned.push(place.group);
            let words = match place.kind {
                Kind::Bandits => "Nobody is left in the robbers' camp",
                Kind::Cult => "Nobody is left to pray here",
                Kind::Graves => "The dead lie still again",
                Kind::Pirates => "These pirates have made their last voyage",
                Kind::Barrow => "The bones lie still again",
                Kind::Garrison => "The castle has fallen again",
                Kind::Crypt => "The bog is silent",
                Kind::Hermit | Kind::Chest | Kind::Hoard => continue,
            };
            if near < 50.0 {
                notices.push(words);
            }
        }
    }
    // One at a time is enough.
    let due = places.all.iter().position(|p| !p.replaced && p.quiet.is_some_and(|t| t <= 0.0));
    if let Some(i) = due {
        // The island is small, but there are hills in between.
        let (kinds, far) = if places.all[i].kind.on_island() {
            (&Kind::ISLAND[..], 38.0)
        } else {
            (&Kind::WOODS[..], 60.0)
        };
        let old = &places.all[i];
        places.all[i].replaced = if old.fixed {
            // The same again, but not in front of anybody's eyes.
            old.at.distance(here) > 90.0
        } else {
            let land = old.land;
            let kind = kinds[tools.story.rng.index(kinds.len())];
            add(&mut tools, &mut places, kind, land, here.xz(), far)
        };
    }
    let over = places.all.iter().position(|p| {
        let far = if p.kind.on_island() { 45.0 } else { 70.0 };
        p.replaced && p.at.distance(here) > far
    });
    if let Some(old) = over.map(|i| places.all.remove(i)) {
        let left = things.iter().filter(|t| t.1.0 == old.group).map(|t| t.0);
        let dead = npcs.iter().filter(|n| n.1.group == old.group && n.1.side != Side::Friend);
        for entity in left.chain(dead.map(|n| n.0)) {
            tools.commands.entity(entity).despawn();
        }
        if old.fixed {
            found(&mut tools, &mut places, old.kind, old.at);
        }
    }
}

/// Which grade of book a faith or a hermit has.
pub fn book_grade(rng: &mut Rng) -> Grade {
    Grade::roll(rng, 0.8).max(Grade::Fine)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_new_world_has_room_for_different_places() {
        let mut firsts = Vec::new();
        for seed in 0..25 {
            let mut rng = Rng::new(seed);
            let mut all: Vec<Place> = Vec::new();
            for (kind, count) in AT_FIRST {
                for _ in 0..count {
                    let at = find_spot(&mut rng, kind, None, &all, terrain::START, 24.0);
                    let at = at.unwrap_or_else(|| panic!("no room for {kind:?} with seed {seed}"));
                    all.push(Place::new(kind, at, 0));
                }
            }
            for graves in all.iter().filter(|p| p.kind == Kind::Graves) {
                let robbers = all.iter().filter(|p| p.kind == Kind::Bandits);
                assert!(robbers.map(|p| p.at.distance(graves.at)).all(|d| d > 55.0));
            }
            let hostile = |p: &&Place| !matches!(p.kind, Kind::Hermit | Kind::Chest);
            for place in all.iter().filter(hostile) {
                let inns = terrain::INNS.iter().map(|inn| inn.center.distance(place.at.xz()));
                assert!(inns.fold(f32::MAX, f32::min) > 38.0, "{:?} by an inn", place.kind);
            }
            for place in &all {
                assert_eq!(terrain::on_island(place.at.xz()), place.kind.on_island());
                assert!(place.at.y > 0.5, "{:?} is under water", place.kind);
            }
            all.extend(FIXED.map(|(kind, site)| Place::new(kind, site.ground(), 0)));
            assert!(all.iter().rev().take(FIXED.len()).all(|p| p.fixed && p.land.is_some()));
            for land in Season::ALL {
                for (kind, count) in at_first(land) {
                    for _ in 0..count {
                        let at = find_spot(&mut rng, kind, Some(land), &all, terrain::START, 24.0);
                        let at = at.unwrap_or_else(|| panic!("no room for {kind:?} in {land:?}"));
                        all.push(Place::new(kind, at, 0));
                    }
                }
                let danger = |land: Option<Season>| {
                    let own = all.iter().filter(|p| p.land == land && !p.kind.on_island());
                    own.filter(hostile).count()
                };
                let danger = danger(Some(land)) + (land == Season::Summer) as usize;
                assert_eq!(danger, 6, "{land:?} is not as hard as the rest");
            }
            firsts.push(all[0].at.round().as_ivec3());
        }
        firsts.sort_by_key(|p| (p.x, p.z));
        firsts.dedup();
        assert!(firsts.len() > 20);
    }
}
