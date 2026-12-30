//! The four lands around the middle, each with its own season: what has been
//! built there, who lives there, and what drifts through the air.

use crate::{
    Life, Screen,
    buildings::Buildings,
    items::{Item, ItemModels, Station},
    magic::{School, Spell},
    npc::{self, Role, Spawner},
    player::{Notices, Player},
    story::Story,
    terrain::{
        self, ABBEY, BARROWS, BRIDGE, COVE, HARBOUR, HOSPICE, HUNTERS, MANOR, MARKET, MINE, MINERS,
        OLD_KEEP, ORCHARD, RING, Rng, STONES, SUNKEN, Season, Site, WATERMILL, on_ground,
    },
    textures::Materials,
    unique::{Grade, treasure},
    world::{self, Builder, Models, Owned, Sails, WorldReset, facing, spawn_item},
};
use bevy::{light::NotShadowCaster, mesh::skinning::SkinnedMeshInverseBindposes, prelude::*};
use std::f32::consts::{FRAC_PI_2, TAU};

pub fn plugin(app: &mut App) {
    app.add_systems(OnExit(Screen::Loading), (build, make_flakes))
        .add_systems(
            OnEnter(Screen::Menu),
            (stock.in_set(WorldReset), settle.after(npc::populate)).chain(),
        )
        .add_systems(Update, (drift, arrive.run_if(in_state(Screen::Playing))));
}

/// People who live together stand up for each other.
const GROUPS: [(&Site, u32); 8] = [
    (&ORCHARD, 10),
    (&ABBEY, 11),
    (&MARKET, 12),
    (&HARBOUR, 13),
    (&MANOR, 14),
    (&HUNTERS, 15),
    (&MINERS, 16),
    (&HOSPICE, 17),
];

/// Where people live or something waits, so that nobody needs surprises there.
pub fn quiet(at: Vec3) -> bool {
    let lairs = [&STONES, &COVE, &BARROWS, &SUNKEN, &RING, &OLD_KEEP];
    GROUPS.iter().map(|g| g.0).chain(lairs).any(|site| site.contains(at))
}

/// A house: its model, where it stands from the middle of its place, and which
/// way it faces.
struct House(&'static Site, &'static str, Vec2, Vec2);

const fn house(site: &'static Site, model: &'static str, at: (f32, f32), way: (f32, f32)) -> House {
    House(site, model, Vec2::new(at.0, at.1), Vec2::new(way.0, way.1))
}

const HOUSES: [House; 42] = [
    house(&ORCHARD, "cottage2", (9.0, -14.0), (-0.2, 1.0)),
    house(&ORCHARD, "cottage1", (19.5, -12.0), (0.0, 1.0)),
    house(&ORCHARD, "cottage3", (-13.0, -10.5), (0.3, 1.0)),
    house(&ORCHARD, "cottage1", (-5.0, 19.0), (0.3, -1.0)),
    house(&ORCHARD, "smithy", (-17.0, 15.0), (0.3, -1.0)),
    house(&ORCHARD, "inn", (20.0, 11.0), (-1.0, -0.1)),
    house(&WATERMILL, "cottage1", (0.0, 0.6), (0.0, 1.0)),
    house(&ABBEY, "church", (0.0, 4.0), (0.0, -1.0)),
    house(&ABBEY, "town1", (10.5, -3.0), (-1.0, 0.0)),
    house(&MARKET, "town1", (10.0, -15.0), (0.0, 1.0)),
    house(&MARKET, "town3", (17.0, -14.5), (0.0, 1.0)),
    house(&MARKET, "town2", (24.0, -12.5), (-0.1, 1.0)),
    house(&MARKET, "town2", (-14.5, -14.5), (0.2, 1.0)),
    house(&MARKET, "town1", (-21.5, -10.0), (0.3, 1.0)),
    house(&MARKET, "church", (-5.0, 22.0), (0.0, -1.0)),
    house(&MARKET, "town3", (4.5, 23.5), (0.0, -1.0)),
    house(&MARKET, "town1", (11.5, 22.5), (-0.1, -1.0)),
    house(&MARKET, "town2", (18.5, 20.0), (-0.3, -1.0)),
    house(&MARKET, "inn", (25.5, 9.5), (-1.0, 0.0)),
    house(&MARKET, "smithy", (-19.0, 15.0), (0.4, -1.0)),
    house(&HARBOUR, "cottage3", (-4.0, -12.0), (0.0, 1.0)),
    house(&HARBOUR, "cottage1", (12.0, 4.0), (-1.0, 0.0)),
    house(&HARBOUR, "cottage2", (3.0, 12.0), (-0.2, -1.0)),
    house(&MANOR, "town2", (5.0, 5.5), (-0.1, -1.0)),
    house(&MANOR, "town1", (11.5, 4.0), (-0.2, -1.0)),
    house(&MANOR, "town3", (-6.5, 9.0), (0.3, -1.0)),
    house(&HUNTERS, "cottage1", (8.5, -17.0), (0.0, 1.0)),
    house(&HUNTERS, "cottage3", (17.0, -17.5), (-0.1, 1.0)),
    house(&HUNTERS, "inn", (-14.5, -14.5), (0.4, 1.0)),
    house(&HUNTERS, "cottage2", (-5.0, 14.0), (0.1, -1.0)),
    house(&HUNTERS, "cottage1", (6.0, 15.0), (-0.1, -1.0)),
    house(&HUNTERS, "cottage3", (17.0, 9.0), (-1.0, -0.4)),
    house(&HUNTERS, "smithy", (-16.0, 11.0), (0.4, -1.0)),
    house(&MINERS, "cottage3", (-8.0, -17.5), (0.3, 1.0)),
    house(&MINERS, "cottage1", (-21.0, -2.5), (0.5, 1.0)),
    house(&MINERS, "inn", (16.0, -13.0), (-1.0, 0.6)),
    house(&MINERS, "smithy", (20.0, 0.5), (-1.0, 0.0)),
    house(&MINERS, "cottage2", (-10.0, 18.0), (0.3, -1.0)),
    house(&MINERS, "town3", (0.0, 22.5), (0.0, -1.0)),
    house(&HOSPICE, "inn", (3.0, 0.0), (-1.0, 0.0)),
    house(&SUNKEN, "ruin", (0.0, 0.0), (0.0, -1.0)),
    house(&OLD_KEEP, "ruin", (1.0, 0.0), (-1.0, 0.8)),
];

impl House {
    fn at(&self) -> Transform {
        let mut at = facing(self.0.center + self.2, self.3);
        // The bog has taken some of it.
        if self.0.center == SUNKEN.center {
            at.translation.y -= 0.45;
        }
        at
    }

    /// How wide and deep it is, with its walls.
    fn size(&self) -> Vec2 {
        match self.1 {
            "inn" => Vec2::new(9.6, 7.8),
            "church" => Vec2::new(6.4, 10.8),
            "smithy" => Vec2::new(5.8, 4.8),
            "town1" | "town2" | "town3" => Vec2::new(5.8, 7.4),
            "ruin" => Vec2::ZERO,
            _ => Vec2::new(6.4, 6.0),
        }
    }

    fn group(&self) -> Option<u32> {
        GROUPS.iter().find(|g| g.0.center == self.0.center).map(|g| g.1)
    }
}

fn all(model: &str) -> impl Iterator<Item = &'static House> {
    HOUSES.iter().filter(move |house| house.1 == model)
}

/// Whether a point is under a roof.
pub fn under_roof(x: f32, z: f32) -> bool {
    let p = Vec2::new(x, z);
    HOUSES.iter().any(|house| {
        let from = p - house.0.center - house.2;
        let way = house.3.normalize();
        let across = Vec2::new(from.dot(Vec2::new(way.y, -way.x)), from.dot(way));
        across.abs().cmplt(house.size() / 2.0).all()
    })
}

/// Where every house is, and how wide and deep. A ruin is only what its walls
/// enclose.
pub fn houses() -> impl Iterator<Item = (Transform, Vec2)> {
    HOUSES.iter().map(|house| {
        let size = house.size();
        (house.at(), if size == Vec2::ZERO { Vec2::splat(7.0) } else { size })
    })
}

/// Whether somebody is in one of the inns out here.
pub fn at_an_inn(p: Vec3) -> bool {
    all("inn").any(|inn| (inn.0.center + inn.2).distance(p.xz()) < 6.0)
}

/// Where the ruined castle keeps its last treasure, and the church in the bog.
pub fn lair(site: &Site) -> Option<Transform> {
    all("ruin").find(|ruin| ruin.0.center == site.center).map(House::at)
}

/// Landing stages by the river's mouth and in the harbour.
pub fn jetties() -> [Transform; 2] {
    [Vec2::new(-205.0, -213.0), Vec2::new(-206.0, 281.0)].map(|from| {
        let mut at = facing(terrain::shore(from, Vec2::NEG_X), Vec2::NEG_X);
        at.translation.y = 0.35;
        at
    })
}

/// Small things standing about: model, name, where, and which way.
type Clutter = (&'static Site, &'static str, &'static str, (f32, f32), (f32, f32));

const CLUTTER: [Clutter; 59] = [
    (&ORCHARD, "stall", "Stall", (-9.0, -1.5), (0.0, 1.0)),
    (&ORCHARD, "well", "Well", (0.5, -9.5), (0.4, 1.0)),
    (&ORCHARD, "cart", "Cart", (3.5, 13.5), (1.0, 0.6)),
    (&ORCHARD, "barrel", "Apples", (-11.5, -2.0), (1.0, 0.0)),
    (&ORCHARD, "barrel", "Cider", (14.0, 16.0), (1.0, 0.0)),
    (&ORCHARD, "barrel", "Cider", (14.6, 16.9), (0.0, 1.0)),
    (&ORCHARD, "crate", "Apples", (-11.0, -0.6), (0.4, 1.0)),
    (&ORCHARD, "hay", "Hay", (-21.5, 6.5), (0.4, 1.0)),
    (&ORCHARD, "signpost", "Signpost", (4.5, 6.8), (0.0, 1.0)),
    (&WATERMILL, "crate", "Flour", (4.6, 2.0), (1.0, 0.2)),
    (&ABBEY, "shrine", "Stone Cross", (4.5, -7.5), (0.0, -1.0)),
    (&ABBEY, "well", "Well", (-8.5, -6.0), (0.4, 1.0)),
    (&ABBEY, "grave", "Grave", (-7.5, 2.0), (0.0, -1.0)),
    (&ABBEY, "grave", "Grave", (-9.8, 2.2), (0.1, -1.0)),
    (&ABBEY, "grave", "Grave", (-7.7, 6.0), (0.0, -1.0)),
    (&ABBEY, "grave", "Grave", (-10.0, 6.1), (-0.1, -1.0)),
    (&MARKET, "stall", "Stall", (8.0, 3.5), (0.0, 1.0)),
    (&MARKET, "stall", "Stall", (13.5, 3.5), (0.0, 1.0)),
    (&MARKET, "stall", "Stall", (10.5, 13.0), (0.0, -1.0)),
    (&MARKET, "well", "Well", (1.5, 8.5), (0.4, 1.0)),
    (&MARKET, "shrine", "Stone Cross", (-8.5, 8.0), (1.0, 0.0)),
    (&MARKET, "cart", "Cart", (17.5, 11.5), (1.0, 0.7)),
    (&MARKET, "barrel", "Oil", (16.4, 3.0), (1.0, 0.0)),
    (&MARKET, "barrel", "Wine", (5.6, 13.6), (1.0, 0.0)),
    (&MARKET, "crate", "Grapes", (6.7, 13.3), (1.0, 0.3)),
    (&MARKET, "crate", "Lavender", (5.4, 3.2), (1.0, 0.1)),
    (&MARKET, "hay", "Hay", (-25.0, 2.0), (1.0, 0.1)),
    (&MARKET, "signpost", "Signpost", (-3.0, -10.5), (1.0, 0.0)),
    (&HARBOUR, "stall", "Stall", (-6.0, 5.5), (0.6, -1.0)),
    (&HARBOUR, "crate", "Fish", (-8.6, 4.6), (1.0, 0.4)),
    (&HARBOUR, "barrel", "Salted Fish", (-9.0, 5.8), (1.0, 0.0)),
    (&HARBOUR, "barrel", "Salted Fish", (-9.8, 5.0), (1.0, 0.0)),
    (&MANOR, "barrel", "Wine", (-0.6, 4.6), (1.0, 0.0)),
    (&MANOR, "barrel", "Wine", (-1.5, 4.9), (1.0, 0.0)),
    (&MANOR, "barrel", "Wine", (-1.0, 5.8), (1.0, 0.0)),
    (&MANOR, "cart", "Cart", (4.0, -4.5), (1.0, 0.3)),
    (&MANOR, "well", "Well", (10.0, -5.5), (0.4, 1.0)),
    (&HUNTERS, "stall", "Stall", (6.0, 2.0), (-1.0, -0.4)),
    (&HUNTERS, "well", "Well", (-7.5, 4.5), (0.4, 1.0)),
    (&HUNTERS, "cart", "Cart", (12.0, -10.0), (1.0, 0.2)),
    (&HUNTERS, "hay", "Hay", (21.0, 0.5), (1.0, 0.2)),
    (&HUNTERS, "crate", "Hides", (6.4, 4.8), (1.0, 0.2)),
    (&HUNTERS, "barrel", "Salted Meat", (4.9, 5.0), (1.0, 0.0)),
    (&HUNTERS, "signpost", "Signpost", (3.5, -9.5), (0.0, 1.0)),
    (&BARROWS, "barrow", "Old Barrow", (-11.0, 3.0), (1.0, -0.6)),
    (&BARROWS, "barrow", "Old Barrow", (3.0, 12.5), (-0.1, -1.0)),
    (&BARROWS, "barrow", "Old Barrow", (13.0, 1.0), (-1.0, -0.1)),
    (&MINERS, "stall", "Stall", (4.0, 14.0), (-1.0, -0.6)),
    (&MINERS, "well", "Well", (8.0, -4.0), (0.4, 1.0)),
    (&MINERS, "cart", "Cart", (-14.5, 0.5), (1.0, -0.7)),
    (&MINERS, "crate", "Ore", (-16.0, -7.5), (1.0, 0.3)),
    (&MINERS, "barrel", "Beer", (9.5, -9.5), (1.0, 0.0)),
    (&MINERS, "barrel", "Beer", (9.0, -10.5), (1.0, 0.0)),
    (&MINERS, "signpost", "Signpost", (-6.5, 8.8), (0.0, 1.0)),
    (&MINE, "mine", "Silver Mine", (-2.0, -4.5), (0.3, 1.0)),
    (&MINE, "cart", "Cart", (4.5, 3.0), (0.4, 1.0)),
    (&MINE, "crate", "Tools", (-5.5, 3.5), (0.4, 1.0)),
    (&HOSPICE, "shrine", "Stone Cross", (-5.0, -7.0), (-1.0, 0.0)),
    (&HOSPICE, "well", "Well", (-4.0, 7.0), (0.4, 1.0)),
];

fn clutter(thing: &Clutter) -> Transform {
    let (site, _, _, at, way) = thing;
    facing(site.center + Vec2::from(*at), Vec2::from(*way))
}

fn stalls() -> impl Iterator<Item = &'static Clutter> {
    CLUTTER.iter().filter(|thing| thing.1 == "stall")
}

fn build(
    commands: Commands,
    buildings: Res<Buildings>,
    materials: Res<Materials>,
    models: Res<Models>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let mut b = Builder { commands, buildings: &buildings, models: &models, materials: &materials };
    let candle = meshes.add(crate::meshes::flames());
    for house in &HOUSES {
        let at = house.at();
        let title = match house.1 {
            "inn" if house.0.center == ORCHARD.center => "The Apple Blossom",
            "inn" if house.0.center == MARKET.center => "The Golden Sheaf",
            "inn" if house.0.center == HUNTERS.center => "The Stag's Head",
            "inn" if house.0.center == MINERS.center => "The Warm Hearth",
            "inn" => "The Hospice",
            "church" if house.0.center == ABBEY.center => "Abbey Church",
            "church" => "Church",
            "smithy" => "Smithy",
            "ruin" if house.0.center == SUNKEN.center => "Sunken Church",
            "ruin" => "Fallen Hall",
            "cottage1" if house.0.center == WATERMILL.center => "Water Mill",
            "cottage1" | "cottage2" | "cottage3" => "Cottage",
            _ => "House",
        };
        b.put(house.1, title, at);
        match house.1 {
            "inn" => world::furnish_inn(&mut b, &candle, at),
            "smithy" => b.hearth("smithy", "forge", at, 0.7, Station::Forge),
            "cottage1" | "cottage2" | "cottage3" => b.cold_hearth(house.1, at),
            _ => {}
        }
    }
    for thing in &CLUTTER {
        b.put(thing.1, thing.2, clutter(thing));
    }

    // Spring: the bridge and the wheel of the mill.
    let mut bridge = facing(BRIDGE, Vec2::new(-0.02, 1.0));
    bridge.translation.y = 1.05;
    b.put("bridge", "Bridge", bridge);
    let mut wheel = facing(WATERMILL.center + Vec2::new(0.0, -8.8), Vec2::Y);
    wheel.translation.y = 1.25;
    let wheel = b.put("waterwheel", "Water Wheel", wheel);
    b.commands.entity(wheel).insert(Sails);
    for jetty in jetties() {
        b.put("jetty", "Jetty", jetty);
        for (side, turn, roll) in [(7.5f32, 0.3f32, 0.24f32), (-6.0, -0.2, -0.2)] {
            let near = jetty.translation.xz() + Vec2::new(14.0, side);
            let shore = terrain::shore(near, Vec2::NEG_X) + Vec2::X * 3.2;
            let mut boat = facing(shore, Vec2::new(-1.0, turn));
            boat.rotation *= Quat::from_rotation_x(0.08) * Quat::from_rotation_z(roll);
            b.put("boat", "Fishing Boat", boat);
        }
    }

    // What the years have left of a castle.
    let castle = OLD_KEEP.center;
    for i in 0..13 {
        let angle = i as f32 / 13.0 * TAU + 0.35;
        let out = Vec2::from_angle(angle);
        // Open where the track comes up, and where the wall has come down.
        let gap = out.dot(Vec2::new(-0.95, 0.3)) > 0.86;
        if gap || i == 4 || i == 9 {
            continue;
        }
        if i % 4 == 1 {
            b.put("tower", "Broken Tower", facing(castle + out * 15.0, out));
            continue;
        }
        let mut wall = facing(castle + out * 15.0, out);
        wall.scale = Vec3::new(0.74, 0.5 + 0.13 * ((i * 7) % 5) as f32, 1.0);
        wall.translation.y -= 0.3;
        b.put("city_wall", "Broken Wall", wall);
    }
    // Fires where people meet.
    for (site, x, z) in
        [(&ORCHARD, 9.0, 5.5), (&HUNTERS, -1.0, 5.0), (&MINERS, 9.5, 5.0), (&HARBOUR, 2.0, 1.0)]
    {
        let at = site.center + Vec2::new(x, z);
        b.campfire(on_ground(at.x, at.y));
        for angle in [0.4f32, 2.6, 4.6] {
            let out = Vec2::from_angle(angle);
            b.put("log_seat", "Log", facing(at + out * 1.95, out));
        }
    }
}

/// Fills tables, racks and chests out here, as `world::stock_places` does.
fn stock(
    mut commands: Commands,
    models: Res<ItemModels>,
    materials: Res<Materials>,
    buildings: Res<Buildings>,
    story: Res<Story>,
) {
    let rng = &mut story.rng.fork(1);
    let supper =
        [Item::Mug, Item::Bread, Item::Apple, Item::Pot, Item::Stew, Item::Mug, Item::Coin];
    for house in &HOUSES {
        let at = house.at();
        let group = house.group();
        let owner = Owned::Household;
        let mut lay = |rng: &mut Rng, spot: &str, things: &[Item], owner: Owned| {
            let top = buildings.spot(house.1, spot, at);
            for z in [-0.45, -0.1, 0.35] {
                let item = things[rng.index(things.len())];
                let at = top * Vec3::new(rng.range(-0.12, 0.12), 0.0, z);
                let item =
                    spawn_item(&mut commands, &models, item, 1, Transform::from_translation(at));
                commands.entity(item).insert(owner);
            }
        };
        let lean = Quat::from_rotation_x(-0.12);
        let mut special: Vec<(Item, &str, Transform, Owned)> = Vec::new();
        match house.1 {
            "inn" => ["table0", "table1", "counter"]
                .into_iter()
                .for_each(|spot| lay(rng, spot, &supper, owner)),
            "cottage1" | "cottage2" | "cottage3" => lay(rng, "table", &supper, owner),
            "smithy" => {
                lay(rng, "table", &[Item::IronIngot, Item::Arrow, Item::IronOre], Owned::Smith);
                let arms = [Item::IronSword, Item::Spear, Item::Crossbow, Item::Axe];
                for (i, item) in arms.into_iter().enumerate() {
                    let along = Vec3::new(0.0, 0.0, i as f32 * 0.24 - 0.36);
                    let on = Transform::from_translation(along).with_rotation(lean);
                    special.push((item, "rack", on, Owned::Smith));
                }
                let on = Transform::from_xyz(0.0, -0.36, 0.0);
                special.push((Item::Gambeson, "armour", on, Owned::Smith));
            }
            "church" => {
                let grade = Grade::Worn;
                let heal = Spell::roll(rng, Some(School::Heal), grade);
                special.push((Item::Book(heal), "lectern", Transform::IDENTITY, Owned::Church));
                let holy = Spell::roll(rng, Some(School::Holy), grade);
                let on = Transform::from_xyz(0.0, 0.0, 0.05);
                special.push((Item::Book(holy), "altar", on, Owned::Church));
            }
            _ => {}
        }
        for (item, spot, on, owner) in special {
            let at = buildings.spot(house.1, spot, at) * on;
            let item = spawn_item(&mut commands, &models, item, 1, at);
            commands.entity(item).insert(owner);
        }
        // Somebody's savings.
        if matches!(house.1, "cottage2") && group.is_some() {
            let at = at * Transform::from_xyz(-0.4, 0.12, -1.75);
            let chest = buildings.put(&mut commands, &materials, "chest", "Family Chest", at);
            let things = crate::interact::Loot(treasure(rng, 0.25));
            commands.entity(chest).insert((Life, things, owner));
        }
    }
}

fn settle(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut binds: ResMut<Assets<SkinnedMeshInverseBindposes>>,
    materials: Res<Materials>,
    buildings: Res<Buildings>,
    mut story: ResMut<Story>,
) {
    // The middle stays the same, whoever lives out here.
    let other = story.rng.fork(2);
    let kept = std::mem::replace(&mut story.rng, other);
    let mut spawner = Spawner {
        commands: &mut commands,
        meshes: &mut meshes,
        binds: &mut binds,
        materials: &materials,
        story: &mut story,
    };
    let group = |site: &Site| GROUPS.iter().find(|g| g.0.center == site.center).unwrap().1;
    for house in &HOUSES {
        let Some(group) = house.group() else { continue };
        let (role, spot) = match house.1 {
            "inn" => (Role::Innkeeper, "keeper"),
            "smithy" => (Role::Smith, "smith"),
            "church" => (Role::Priest, "priest"),
            _ => continue,
        };
        spawner.person(role, buildings.spot(house.1, spot, house.at()).translation, group);
    }
    for stall in stalls() {
        let at = clutter(stall);
        let seller = buildings.spot("stall", "seller", at).translation;
        let seller = spawner.person(Role::Merchant, on_ground(seller.x, seller.z), group(stall.0));
        npc::post(spawner.commands, seller, at * Vec3::Z * 5.0);
    }
    let mut live = |site: &Site, role: Role, spots: &[(f32, f32)]| {
        for &(x, z) in spots {
            let p = site.center + Vec2::new(x, z);
            spawner.person(role, on_ground(p.x, p.y), group(site));
        }
    };
    live(&ORCHARD, Role::Villager, &[(8.0, -8.0), (-10.0, 6.5), (5.0, 10.0)]);
    live(&ORCHARD, Role::Guard, &[(14.0, 2.0)]);
    live(&ORCHARD, Role::Miller, &[(-3.0, -36.5)]);
    live(&ABBEY, Role::Priest, &[(-4.5, -5.5)]);
    live(&MARKET, Role::Townsfolk, &[(4.0, 4.0), (12.0, 8.0), (-6.0, -2.0), (18.0, -4.0)]);
    live(&MARKET, Role::Guard, &[(-2.0, -7.0), (20.0, 2.0)]);
    live(&HARBOUR, Role::Villager, &[(4.0, -3.0), (-7.0, -3.0)]);
    live(&MANOR, Role::Noble, &[(2.0, -2.0)]);
    live(&MANOR, Role::Builder, &[(-4.0, 1.5)]);
    live(&HUNTERS, Role::Villager, &[(8.0, -8.0), (-4.0, 7.5), (12.0, 7.0)]);
    live(&HUNTERS, Role::Guard, &[(-8.0, -3.0)]);
    live(&MINERS, Role::Villager, &[(-12.0, -8.0), (-7.0, 11.0), (12.0, 3.0)]);
    live(&MINERS, Role::Guard, &[(2.0, -4.0)]);
    live(&MINERS, Role::Builder, &[(-68.0, -84.0)]);
    live(&HOSPICE, Role::Priest, &[(-5.0, 1.5)]);
    story.rng = kept;
}

/// Says where somebody has come.
fn arrive(
    player: Single<&Transform, With<Player>>,
    mut notices: ResMut<Notices>,
    mut last: Local<Option<Season>>,
) {
    let now = Season::at(player.translation.xz());
    if now != *last {
        *last = now;
        if let Some(season) = now {
            notices.push(season.name());
        }
    }
}

// ------------------------------------------------------------------ the air

/// Something small that drifts down around the camera: snow, petals or leaves.
#[derive(Component)]
struct Flake {
    /// Where in the box around the camera it began.
    from: Vec3,
    turn: f32,
}

#[derive(Resource)]
struct Flakes([Handle<Mesh>; 3]);

const FLAKES: usize = 170;
/// Half as wide as the box they fall in, and how high it is.
const AROUND: f32 = 15.0;
const ABOVE: f32 = 11.0;

fn make_flakes(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    materials: Res<Materials>,
) {
    let mut speck = |size: f32, color: Vec3| {
        let mut m = crate::meshes::MeshBuilder::default();
        let corners = [(-1.0, 0.0), (0.0, -0.7), (1.0, 0.0), (0.0, 0.7)];
        let [a, b, c, d] =
            corners.map(|(x, z)| m.vertex(Vec3::new(x, 0.0, z) * size, Vec3::Y, color, Vec2::ZERO));
        m.triangle(a, c, b);
        m.triangle(a, d, c);
        meshes.add(m.build_plain())
    };
    let looks = [
        speck(0.028, Vec3::new(0.78, 0.50, 0.57)),
        speck(0.045, Vec3::new(0.58, 0.22, 0.05)),
        speck(0.017, Vec3::new(0.85, 0.89, 0.95)),
    ];
    let mut rng = Rng::new(77);
    for _ in 0..FLAKES {
        let side = 2.0 * AROUND;
        let from = Vec3::new(rng.range(0.0, side), rng.range(0.0, ABOVE), rng.range(0.0, side));
        commands.spawn((
            Name::new("Flake"),
            Flake { from, turn: rng.range(0.0, TAU) },
            Mesh3d(looks[0].clone()),
            MeshMaterial3d(materials.plain.clone()),
            Transform::default(),
            Visibility::Hidden,
            NotShadowCaster,
        ));
    }
    commands.insert_resource(Flakes(looks));
}

fn drift(
    mut flakes: Query<(&Flake, &mut Transform, &mut Visibility, &mut Mesh3d)>,
    camera: Single<&Transform, (With<Camera3d>, Without<Flake>)>,
    looks: Option<Res<Flakes>>,
    time: Res<Time>,
) {
    let Some(looks) = looks else { return };
    let eye = camera.translation;
    let (x, z) = (eye.x, eye.z);
    let share = |season: Season| season.share(x, z);
    // How many there are, how fast they fall, and how far they are blown.
    let (look, share, fall, blown) = if share(Season::Winter) > 0.2 {
        (2, share(Season::Winter), 0.95, 0.5)
    } else if share(Season::Spring) > 0.2 {
        (0, share(Season::Spring) * 0.30, 0.55, 0.8)
    } else if share(Season::Fall) > 0.2 {
        (1, share(Season::Fall) * 0.26, 0.80, 0.7)
    } else {
        (0, 0.0, 0.0, 0.0)
    };
    let t = time.elapsed_secs();
    let there = (share * FLAKES as f32) as usize;
    for (i, (flake, mut at, mut seen, mut mesh)) in flakes.iter_mut().enumerate() {
        if i >= there {
            seen.set_if_neq(Visibility::Hidden);
            continue;
        }
        let sway = Vec2::from_angle(t * 0.7 + flake.turn) * 0.5;
        let p = flake.from + Vec3::new(t * blown + sway.x, -t * fall, t * blown * 0.4 + sway.y);
        // The same ones come back in on the other side of the box.
        let side = 2.0 * AROUND;
        let wrap = |p: f32, eye: f32| (p - eye + AROUND).rem_euclid(side) + eye - AROUND;
        let p = Vec3::new(
            wrap(p.x, eye.x),
            (p.y - eye.y).rem_euclid(ABOVE) + eye.y - 3.5,
            wrap(p.z, eye.z),
        );
        let shown = p.y > terrain::height(p.x, p.z) && !under_roof(p.x, p.z);
        seen.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
        if mesh.0 != looks.0[look] {
            mesh.0 = looks.0[look].clone();
        }
        at.translation = p;
        let spin = t * 1.6 + flake.turn;
        at.rotation = Quat::from_rotation_y(spin) * Quat::from_rotation_x(FRAC_PI_2 * spin.sin());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn houses_stand_apart_and_leave_the_roads_free() {
        for (i, a) in HOUSES.iter().enumerate() {
            let at = a.0.center + a.2;
            assert!(a.2.length() < a.0.radius + 1.5, "{} at {at} is outside its place", a.1);
            for b in &HOUSES[i + 1..] {
                let far = at.distance(b.0.center + b.2);
                assert!(far > 6.4, "{} and {} are {far} m apart at {at}", a.1, b.1);
            }
            for thing in &CLUTTER {
                let p = thing.0.center + Vec2::from(thing.3);
                assert!(!under_roof(p.x, p.y), "{} is in a house at {p}", thing.2);
            }
        }
    }

    #[test]
    fn boats_can_land_at_every_jetty() {
        for jetty in jetties() {
            let [end, start] = [8.0, 0.5].map(|z| jetty * Vec3::new(0.0, 0.0, z));
            assert!(terrain::height(end.x, end.z) < -0.6, "no water at {end}");
            assert!(terrain::height(start.x, start.z) > -0.5, "no beach at {start}");
        }
    }
}
