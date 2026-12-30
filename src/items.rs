//! Every item in the game: what it is called, what it does and how it looks.

use crate::{
    beast::Species,
    body::{self, Piece},
    brew::Brew,
    magic::{School, Spell},
    meshes::{self, IRON, MeshBuilder, ROCK, TIMBER, ring},
    people::Outfit,
    textures::Materials,
    unique::{Grade, Power, Unique},
};
use bevy::prelude::*;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Item {
    Coin,
    Club,
    Axe,
    StonePickaxe,
    IronPickaxe,
    Hoe,
    Dagger,
    IronSword,
    Longsword,
    Greataxe,
    MorningStar,
    Spear,
    Bow,
    Crossbow,
    Arrow,
    /// For a crossbow.
    Quarrel,
    Gambeson,
    MailHauberk,
    IronHelm,
    /// What people wear when they aren't looking for trouble.
    Clothes(Garment),
    /// A weapon or armour like no other.
    Unique(Unique),
    /// Teaches a spell to whoever reads it.
    Book(Spell),
    Bread,
    Apple,
    Mushroom,
    Berries,
    Stew,
    RawMeat,
    Roast,
    Bandage,
    Potion(Brew),
    Seeds(Crop),
    Produce(Crop),
    Wood,
    Stone,
    IronOre,
    IronIngot,
    Herb,
    Flower,
    /// The skin of an animal, with the fur on it.
    Pelt(Species),
    Antlers,
    Mug,
    Pot,
    /// Not carried, but built on the spot.
    Campfire,
    /// The village's stolen treasure. The number picks which one it is.
    Relic(u8),
    /// Something a villager has lost.
    Keepsake(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Cut {
    Tunic,
    Apron,
    Robe,
    /// With fur and gold on it.
    Noble,
    Hood,
    Boots,
}

impl Cut {
    pub const ALL: [Self; 6] =
        [Self::Tunic, Self::Apron, Self::Robe, Self::Noble, Self::Hood, Self::Boots];
}

/// A piece of clothing. Its colour is packed, so that it can be compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Garment {
    pub cut: Cut,
    dye: [u8; 3],
}

/// What the colours of cloth are called.
const DYES: [(&str, Vec3); 9] = [
    ("Green", Vec3::new(0.110, 0.125, 0.070)),
    ("Rust-Red", Vec3::new(0.170, 0.060, 0.045)),
    ("Grey-Blue", Vec3::new(0.070, 0.095, 0.130)),
    ("Ochre", Vec3::new(0.220, 0.150, 0.070)),
    ("Brown", Vec3::new(0.140, 0.120, 0.100)),
    ("Black", Vec3::new(0.050, 0.047, 0.045)),
    ("Crimson", Vec3::new(0.300, 0.025, 0.035)),
    ("Blue", Vec3::new(0.047, 0.065, 0.220)),
    ("Undyed", Vec3::new(0.400, 0.370, 0.310)),
];

impl Garment {
    pub fn new(cut: Cut, color: Vec3) -> Self {
        // All boots are the same leather.
        let color = if cut == Cut::Boots { Vec3::ZERO } else { color };
        let dye = color.to_array().map(|c| ((c / 0.6).clamp(0.0, 1.0).sqrt() * 255.0) as u8);
        Self { cut, dye }
    }

    pub fn color(self) -> Vec3 {
        Vec3::from(self.dye.map(|c| (c as f32 / 255.0).powi(2) * 0.6))
    }

    fn nearest(self) -> &'static (&'static str, Vec3) {
        let root = |v: Vec3| Vec3::new(v.x.sqrt(), v.y.sqrt(), v.z.sqrt());
        let far = |d: &&(&str, Vec3)| root(d.1).distance(root(self.color()));
        DYES.iter().min_by(|a, b| far(a).total_cmp(&far(b))).unwrap()
    }

    fn looks() -> impl Iterator<Item = Self> {
        Cut::ALL.into_iter().flat_map(|cut| DYES.map(|dye| Self::new(cut, dye.1)))
    }

    fn name(self) -> String {
        let cut = match self.cut {
            Cut::Boots => return "Leather Boots".into(),
            Cut::Noble => "Fur-Trimmed Gown".into(),
            cut => format!("{cut:?}"),
        };
        format!("{} {cut}", self.nearest().0)
    }
}

/// What grows in a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Crop {
    Wheat,
    Turnip,
    Cabbage,
}

impl Crop {
    pub const ALL: [Self; 3] = [Self::Wheat, Self::Turnip, Self::Cabbage];
}

/// How a weapon is used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    #[default]
    Swing,
    TwoHanded,
    Thrust,
    Bow,
    Crossbow,
}

impl Style {
    /// What it shoots, if it does.
    pub fn ammo(self) -> Option<Item> {
        match self {
            Self::Bow => Some(Item::Arrow),
            Self::Crossbow => Some(Item::Quarrel),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weapon {
    pub style: Style,
    pub damage: f32,
    /// How many blows' worth of work one hit does.
    pub chop: u32,
    pub mine: u32,
    pub seconds: f32,
    /// How far away it still hits.
    pub reach: f32,
    /// How hard it pushes people back.
    pub push: f32,
    pub power: Option<Power>,
}

impl Weapon {
    /// Hard blows count for more than quick ones, but both help.
    fn merit(self) -> f32 {
        self.damage / self.seconds.sqrt()
    }
}

/// What weapons and armour are compared by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Purpose {
    Strike,
    /// Bows and crossbows need different things to shoot.
    Shoot(Style),
    Wear(Slot),
}

pub const FISTS: Weapon = Weapon {
    style: Style::Swing,
    damage: 5.0,
    chop: 0,
    mine: 0,
    seconds: 0.45,
    reach: 2.2,
    push: 3.0,
    power: None,
};

pub const RELICS: [&str; 5] = [
    "Founder's Bell",
    "Silver Reliquary",
    "Drowned King's Cup",
    "Abbot's Crozier",
    "Martyr's Skull",
];
pub const KEEPSAKES: [&str; 6] = [
    "Wedding Ring",
    "Carved Horse",
    "Father's Whetstone",
    "Love Letter",
    "Bone Flute",
    "Glass Eye",
];

impl Item {
    pub fn all() -> Vec<Self> {
        use Item::*;
        let mut all = vec![
            Coin,
            Club,
            Axe,
            StonePickaxe,
            IronPickaxe,
            Hoe,
            Dagger,
            IronSword,
            Longsword,
            Greataxe,
            MorningStar,
            Spear,
            Bow,
            Crossbow,
            Arrow,
            Quarrel,
            Gambeson,
            MailHauberk,
            IronHelm,
            Bread,
            Apple,
            Mushroom,
            Berries,
            Stew,
            RawMeat,
            Roast,
            Bandage,
            Antlers,
            Wood,
            Stone,
            IronOre,
            IronIngot,
            Herb,
            Flower,
            Mug,
            Pot,
            Campfire,
        ];
        all.extend(Spell::looks().map(Book));
        all.extend(crate::unique::Unique::looks().map(Unique));
        all.extend(Garment::looks().map(Clothes));
        all.extend(Species::WILD.map(Pelt));
        all.extend(Brew::ALL.map(Potion));
        all.extend(Crop::ALL.map(Seeds));
        all.extend(Crop::ALL.map(Produce));
        all.extend((0..RELICS.len() as u8).map(Relic));
        all.extend((0..KEEPSAKES.len() as u8).map(Keepsake));
        all
    }

    /// The ordinary kind of thing that this is.
    pub fn plain(self) -> Self {
        if let Self::Unique(unique) = self { unique.plain() } else { self }
    }

    /// Something that looks just like it, out of `all`.
    fn look(self) -> Self {
        match self {
            Self::Unique(unique) => Self::Unique(unique.look()),
            Self::Book(spell) => Self::Book(spell.look()),
            Self::Clothes(g) => Self::Clothes(Garment::new(g.cut, g.nearest().1)),
            _ => self,
        }
    }

    /// Some of it, such as "3 Arrows".
    pub fn many(self, count: u32) -> String {
        let name = self.name();
        if count == 1 {
            return format!("1 {name}");
        }
        match self {
            Item::Produce(Crop::Wheat) => format!("{count} Sheaves of Wheat"),
            Item::Seeds(_)
            | Item::Produce(_)
            | Item::Coin
            | Item::Arrow
            | Item::Quarrel
            | Item::Mushroom
            | Item::Herb
            | Item::Flower
            | Item::Apple
            | Item::Bandage
            | Item::Potion(Brew::Healing)
            | Item::Pelt(_)
            | Item::IronIngot => format!("{count} {name}s"),
            _ => format!("{count} {name}"),
        }
    }

    pub fn name(self) -> String {
        use Item::*;
        let name = match self {
            Unique(unique) => return unique.name(),
            Book(spell) => return format!("Book: {}", spell.name()),
            Clothes(garment) => return garment.name(),
            Coin => "Coin",
            Club => "Club",
            Axe => "Woodcutter's Axe",
            StonePickaxe => "Stone Pickaxe",
            IronPickaxe => "Iron Pickaxe",
            Hoe => "Hoe",
            Dagger => "Dagger",
            IronSword => "Arming Sword",
            Longsword => "Two-Handed Sword",
            Greataxe => "Long Axe",
            MorningStar => "Morning Star",
            Spear => "Spear",
            Bow => "Bow",
            Crossbow => "Crossbow",
            Arrow => "Arrow",
            Quarrel => "Quarrel",
            Gambeson => "Padded Gambeson",
            MailHauberk => "Mail Hauberk",
            IronHelm => "Iron Helm",
            Bread => "Bread",
            Apple => "Apple",
            Mushroom => "Mushroom",
            Berries => "Berries",
            Stew => "Stew",
            RawMeat => "Raw Meat",
            Roast => "Roast Meat",
            Pelt(Species::Wolf) => "Grey Wolf Pelt",
            Pelt(Species::BlackWolf) => "Black Wolf Pelt",
            Pelt(Species::Bear) => "Bear Skin",
            Pelt(Species::Fox) => "Fox Pelt",
            Pelt(Species::Lion) => "Lion Skin",
            Pelt(Species::Deer) => "Deer Hide",
            Pelt(_) => "Hide",
            Antlers => "Antlers",
            Bandage => "Bandage",
            Potion(brew) => brew.name(),
            Wood => "Wood",
            Stone => "Stone",
            IronOre => "Iron Ore",
            IronIngot => "Iron Ingot",
            Herb => "Herb",
            Flower => "Flower",
            Mug => "Mug",
            Pot => "Pot",
            Campfire => "Campfire",
            Seeds(Crop::Wheat) => "Wheat Seed",
            Seeds(Crop::Turnip) => "Turnip Seed",
            Seeds(Crop::Cabbage) => "Cabbage Seed",
            Produce(Crop::Wheat) => "Sheaf of Wheat",
            Produce(Crop::Turnip) => "Turnip",
            Produce(Crop::Cabbage) => "Cabbage",
            Relic(i) => RELICS[i as usize],
            Keepsake(i) => KEEPSAKES[i as usize],
        };
        name.into()
    }

    /// What there is to know about it, in a few words.
    pub fn about(self) -> String {
        let mut about = Vec::new();
        if let Self::Unique(unique) = self {
            about.push(format!("{:?}", unique.grade));
        }
        if let Some(weapon) = self.weapon() {
            about.push(format!("damage {:.0}", weapon.damage));
            about.push(format!("{:.1} s a blow", weapon.seconds));
            about.extend(weapon.power.map(|p| p.describe().to_string()));
        } else if let Some((_, stops)) = self.armor() {
            about.push(format!("stops {:.0}%", stops * 100.0));
            about.extend(self.ward().map(|p| p.describe().to_string()));
        } else if let Self::Book(spell) = self {
            about.push(spell.about());
        } else if let Self::Potion(brew) = self {
            about.push(brew.about());
        } else if let Some(healing) = self.healing() {
            about.push(format!("heals {healing:.0}"));
        }
        about.push(format!("{:.1} kg", self.weight()));
        about.join(", ")
    }

    /// How many are sold at a time.
    pub fn lot(self) -> u32 {
        match self {
            Self::Arrow | Self::Quarrel => 10,
            Self::Seeds(_) => 5,
            _ => 1,
        }
    }

    pub fn weight(self) -> f32 {
        use Item::*;
        match self {
            Unique(unique) => unique.plain().weight() * unique.traits().heft,
            Clothes(garment) => match garment.cut {
                Cut::Hood => 0.3,
                Cut::Robe | Cut::Noble => 2.0,
                _ => 1.0,
            },
            Coin | Seeds(_) => 0.0,
            Arrow | Quarrel => 0.05,
            Hoe | Bow | Produce(_) | Campfire => 1.0,
            Longsword | Spear | MorningStar => 3.0,
            Crossbow => 4.0,
            Berries | Herb | Flower | Mushroom | Keepsake(_) | Bandage => 0.1,
            Apple | Mug | Potion(_) => 0.3,
            Bread | Dagger | Roast => 0.6,
            RawMeat | Pelt(Species::Fox) => 1.0,
            Pelt(Species::Lion | Species::Bear) => 4.0,
            Pelt(_) | Antlers => 2.0,
            Stew | Pot => 1.0,
            Wood | Stone | IronIngot | Club | IronSword => 2.0,
            IronOre | Axe | StonePickaxe | IronPickaxe => 3.0,
            IronHelm | Book(_) => 2.0,
            Gambeson => 4.0,
            Greataxe | Relic(_) => 5.0,
            MailHauberk => 12.0,
        }
    }

    /// What a trader charges. They pay half.
    pub fn price(self) -> u32 {
        use Item::*;
        match self {
            Coin | Relic(_) | Keepsake(_) | Campfire => 0,
            Unique(unique) => {
                let traits = unique.traits();
                let extra = if traits.power.is_some() { 1.6 } else { 1.0 };
                (unique.plain().price() as f32 * traits.strength.powi(2) * extra) as u32 + 1
            }
            Clothes(garment) => match garment.cut {
                Cut::Tunic | Cut::Apron | Cut::Hood => 4,
                Cut::Boots => 6,
                Cut::Robe => 12,
                Cut::Noble => 60,
            },
            Book(spell) => spell.price(),
            Potion(brew) => brew.price(),
            Arrow | Quarrel | Seeds(_) => 1,
            Produce(_) => 5,
            Hoe => 10,
            Spear => 24,
            Bow => 30,
            MorningStar => 50,
            Longsword | Crossbow => 65,
            Stone | Herb | Flower | Mushroom | Berries | Apple => 2,
            Wood | Mug => 3,
            Bread | Pot => 4,
            IronOre | Bandage | Club => 6,
            Stew => 8,
            RawMeat => 4,
            Roast => 9,
            Pelt(Species::Deer | Species::Donkey | Species::Horse | Species::Dragon) => 14,
            Pelt(Species::Wolf | Species::BlackWolf) => 22,
            Pelt(Species::Fox) => 30,
            Pelt(Species::Lion | Species::Bear) => 120,
            Antlers => 26,
            StonePickaxe => 12,
            IronIngot | Axe | Dagger => 18,
            IronPickaxe => 40,
            IronSword => 45,
            Greataxe => 60,
            Gambeson => 35,
            IronHelm => 40,
            MailHauberk => 130,
        }
    }

    pub fn weapon(self) -> Option<Weapon> {
        use Item::*;
        if let Unique(unique) = self {
            let traits = unique.traits();
            let plain = unique.plain().weapon()?;
            let heavy = if traits.power == Some(Power::Staggering) { 7.0 } else { 0.0 };
            return Some(Weapon {
                damage: plain.damage * traits.strength,
                seconds: plain.seconds * traits.slowness,
                push: plain.push + heavy,
                power: traits.power,
                ..plain
            });
        }
        let (damage, chop, mine, seconds) = match self {
            Club => (11.0, 0, 0, 0.60),
            Axe => (13.0, 2, 0, 0.62),
            StonePickaxe => (9.0, 0, 1, 0.70),
            IronPickaxe => (13.0, 0, 2, 0.62),
            Hoe => (8.0, 0, 0, 0.62),
            Dagger => (12.0, 0, 0, 0.38),
            IronSword => (20.0, 0, 0, 0.52),
            Longsword => (31.0, 0, 0, 0.82),
            Greataxe => (30.0, 3, 0, 0.88),
            MorningStar => (24.0, 0, 0, 0.70),
            Spear => (17.0, 0, 0, 0.58),
            Bow => (24.0, 0, 0, 0.80),
            // Shoots at once, and then takes a little longer than a bow to be ready.
            Crossbow => (38.0, 0, 0, 1.50),
            _ => return None,
        };
        let (style, reach) = match self {
            Longsword | Greataxe => (Style::TwoHanded, 2.8),
            Spear => (Style::Thrust, 3.3),
            Bow => (Style::Bow, 2.2),
            Crossbow => (Style::Crossbow, 2.2),
            Dagger => (Style::Swing, 2.2),
            _ => (Style::Swing, 2.4),
        };
        let push = if self == MorningStar { 7.0 } else { 3.0 };
        Some(Weapon { style, damage, chop, mine, seconds, reach, push, power: None })
    }

    /// What it can stand in for, and how good it is at that. Only things of
    /// the same use can be compared.
    fn merit(self) -> Option<(Purpose, f32)> {
        if let Some((slot, stops)) = self.armor() {
            return Some((Purpose::Wear(slot), stops));
        }
        let weapon = self.weapon()?;
        let purpose = match weapon.style {
            Style::Bow | Style::Crossbow => Purpose::Shoot(weapon.style),
            _ => Purpose::Strike,
        };
        Some((purpose, weapon.merit()))
    }

    /// Where it is worn, and the share of every blow it takes.
    pub fn armor(self) -> Option<(Slot, f32)> {
        match self {
            Item::Unique(unique) => {
                let (slot, stops) = unique.plain().armor()?;
                Some((slot, stops * (0.6 + 0.4 * unique.traits().strength)))
            }
            Item::Gambeson => Some((Slot::Body, 0.18)),
            Item::MailHauberk => Some((Slot::Body, 0.38)),
            Item::IronHelm => Some((Slot::Head, 0.14)),
            // Better than bare skin.
            Item::Clothes(garment) => Some(match garment.cut {
                Cut::Hood => (Slot::Head, 0.02),
                Cut::Boots => (Slot::Feet, 0.02),
                Cut::Tunic => (Slot::Clothes, 0.02),
                _ => (Slot::Clothes, 0.03),
            }),
            _ => None,
        }
    }

    /// What a piece of armour does besides stopping blows.
    pub fn ward(self) -> Option<Power> {
        let Item::Unique(unique) = self else { return None };
        self.armor().and(unique.traits().power)
    }

    /// How it lies when put down on the ground.
    pub fn lying(self) -> Quat {
        match self.armor() {
            Some((Slot::Body | Slot::Clothes, _)) => {
                Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)
            }
            _ => Quat::IDENTITY,
        }
    }

    /// Things that heal or help and aren't a meal.
    pub fn is_remedy(self) -> bool {
        matches!(self, Self::Potion(_) | Self::Bandage)
    }

    /// Health restored by eating or using it.
    pub fn healing(self) -> Option<f32> {
        use Item::*;
        Some(match self {
            RawMeat => 3.0,
            Roast => 38.0,
            Berries => 6.0,
            Mushroom => 8.0,
            Apple | Produce(Crop::Turnip) => 10.0,
            Produce(Crop::Cabbage) => 14.0,
            Bread => 20.0,
            Bandage => 35.0,
            Stew => 50.0,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// Under the armour.
    Clothes,
    Body,
    Head,
    Feet,
}

/// Places where some things have to be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Station {
    Anywhere,
    Fire,
    Forge,
    Anvil,
}

pub struct Recipe {
    pub makes: Item,
    /// How many at once.
    pub count: u32,
    pub needs: &'static [(Item, u32)],
    pub at: Station,
}

const fn recipe(makes: Item, count: u32, needs: &'static [(Item, u32)], at: Station) -> Recipe {
    Recipe { makes, count, needs, at }
}

pub const RECIPES: &[Recipe] = {
    use Item::*;
    use Station::*;
    &[
        recipe(Club, 1, &[(Wood, 2)], Anywhere),
        recipe(StonePickaxe, 1, &[(Wood, 2), (Stone, 3)], Anywhere),
        recipe(Axe, 1, &[(Wood, 2), (Stone, 2)], Anywhere),
        recipe(Hoe, 1, &[(Wood, 2), (Stone, 1)], Anywhere),
        recipe(Spear, 1, &[(Wood, 2), (Stone, 1)], Anywhere),
        recipe(Bow, 1, &[(Wood, 3)], Anywhere),
        recipe(Arrow, 6, &[(Wood, 1), (Stone, 1)], Anywhere),
        recipe(Campfire, 1, &[(Wood, 3)], Anywhere),
        recipe(Bandage, 1, &[(Herb, 2)], Anywhere),
        recipe(Gambeson, 1, &[(Pelt(Species::Deer), 3)], Anywhere),
        recipe(Stew, 1, &[(Mushroom, 2), (Herb, 1)], Fire),
        recipe(Stew, 1, &[(Produce(Crop::Turnip), 1), (Produce(Crop::Cabbage), 1)], Fire),
        recipe(Stew, 1, &[(RawMeat, 1), (Herb, 1)], Fire),
        recipe(Roast, 1, &[(RawMeat, 1)], Fire),
        recipe(Bread, 2, &[(Produce(Crop::Wheat), 2)], Fire),
        recipe(Potion(Brew::Healing), 1, &[(Herb, 3), (Berries, 1)], Fire),
        recipe(Potion(Brew::Clarity), 1, &[(Flower, 3), (Herb, 1)], Fire),
        recipe(Potion(Brew::Strength), 1, &[(Mushroom, 3), (Berries, 1)], Fire),
        recipe(Potion(Brew::Haste), 1, &[(Berries, 3), (Flower, 1)], Fire),
        recipe(Potion(Brew::Stoneskin), 1, &[(Mushroom, 2), (Stone, 1), (Herb, 1)], Fire),
        recipe(IronIngot, 1, &[(IronOre, 2), (Wood, 1)], Forge),
        recipe(Dagger, 1, &[(IronIngot, 1)], Anvil),
        recipe(Quarrel, 8, &[(IronIngot, 1), (Wood, 1)], Anvil),
        recipe(IronPickaxe, 1, &[(IronIngot, 2), (Wood, 2)], Anvil),
        recipe(MorningStar, 1, &[(IronIngot, 2), (Wood, 2)], Anvil),
        recipe(IronSword, 1, &[(IronIngot, 3), (Wood, 1)], Anvil),
        recipe(Longsword, 1, &[(IronIngot, 4), (Wood, 1)], Anvil),
        recipe(Greataxe, 1, &[(IronIngot, 4), (Wood, 3)], Anvil),
        recipe(Crossbow, 1, &[(IronIngot, 1), (Wood, 4)], Anvil),
        recipe(IronHelm, 1, &[(IronIngot, 2)], Anvil),
        recipe(MailHauberk, 1, &[(IronIngot, 6)], Anvil),
    ]
};

#[derive(Resource, Default, Clone)]
pub struct Inventory {
    items: BTreeMap<Item, u32>,
    pub equipped: Option<Item>,
    /// Armour being worn, at most one piece for each part of the body.
    pub worn: Vec<Item>,
}

impl Inventory {
    pub fn add(&mut self, item: Item, count: u32) {
        if count > 0 {
            *self.items.entry(item).or_default() += count;
        }
    }

    pub fn count(&self, item: Item) -> u32 {
        self.items.get(&item).copied().unwrap_or(0)
    }

    /// Takes the items away, or changes nothing and returns false if there
    /// aren't enough.
    pub fn take(&mut self, item: Item, count: u32) -> bool {
        let have = self.count(item);
        if have < count {
            return false;
        }
        if have == count {
            self.items.remove(&item);
            if self.equipped == Some(item) {
                self.equipped = None;
            }
            self.worn.retain(|&worn| worn != item);
        } else {
            self.items.insert(item, have - count);
        }
        true
    }

    pub fn iter(&self) -> impl Iterator<Item = (Item, u32)> + '_ {
        self.items.iter().map(|(&item, &count)| (item, count))
    }

    pub fn weight(&self) -> f32 {
        self.iter().map(|(item, count)| item.weight() * count as f32).sum()
    }

    pub fn weapon(&self) -> Weapon {
        self.equipped.and_then(Item::weapon).unwrap_or(FISTS)
    }

    /// Puts armour on in place of what was there, or takes it off.
    pub fn wear(&mut self, item: Item) {
        let Some((slot, _)) = item.armor() else { return };
        let off = self.worn.contains(&item);
        self.worn.retain(|worn| worn.armor().is_some_and(|a| a.0 != slot));
        if !off && self.count(item) > 0 {
            self.worn.push(item);
        }
    }

    pub fn using(&self, item: Item) -> bool {
        self.equipped == Some(item) || self.worn.contains(&item)
    }

    /// Whether a weapon or a piece of armour beats everything of its kind in
    /// here. Having nothing of the kind means fists, or bare skin.
    pub fn improved_by(&self, item: Item) -> bool {
        let Some((purpose, merit)) = item.merit() else { return false };
        let bare = if purpose == Purpose::Strike { FISTS.merit() } else { 0.0 };
        let best = self
            .iter()
            .filter_map(|(mine, _)| mine.merit())
            .filter(|mine| mine.0 == purpose)
            .fold(bare, |best, mine| best.max(mine.1));
        // Not for a difference that nobody would notice.
        merit > best * 1.01
    }

    /// Whether something in here is the best of its kind. There has to be a
    /// worse one to compare it with, so a single thing never is. Equals share
    /// the honour.
    pub fn best_of_kind(&self, item: Item) -> bool {
        let Some((purpose, merit)) = item.merit() else { return false };
        let mut beats_any = false;
        for (other, _) in self.iter().filter(|&(other, _)| other != item) {
            match other.merit() {
                Some((same, theirs)) if same == purpose => {
                    if theirs > merit * 1.01 {
                        return false;
                    }
                    beats_any |= merit > theirs * 1.01;
                }
                _ => {}
            }
        }
        beats_any
    }

    /// The share of a blow that armour takes.
    pub fn protection(&self) -> f32 {
        self.worn.iter().filter_map(|item| item.armor()).map(|a| a.1).sum()
    }

    pub fn can_make(&self, recipe: &Recipe) -> bool {
        recipe.needs.iter().all(|&(item, count)| self.count(item) >= count)
    }

    /// Whether armour with this power is being worn.
    pub fn warded(&self, power: Power) -> bool {
        self.worn.iter().any(|item| item.ward() == Some(power))
    }

    /// Uses up what a recipe needs, or changes nothing and returns false.
    pub fn spend(&mut self, recipe: &Recipe) -> bool {
        if !self.can_make(recipe) {
            return false;
        }
        for &(item, count) in recipe.needs {
            self.take(item, count);
        }
        true
    }
}

/// The models of all items, for lying on the ground or being held.
#[derive(Resource)]
pub struct ItemModels {
    all: HashMap<Item, (Handle<Mesh>, Handle<StandardMaterial>)>,
    /// Bows without their string, for those who hold them.
    limbs: HashMap<Item, Handle<Mesh>>,
    pub string: Handle<Mesh>,
}

/// Where the string is tied to the upper end of a bow. The lower is the same
/// distance below the hand.
pub const BOW_TIP: Vec3 = Vec3::new(0.0, 0.68, 0.17);
const STRING: Vec3 = Vec3::new(0.5, 0.45, 0.35);

impl ItemModels {
    pub fn new(meshes: &mut Assets<Mesh>, materials: &Materials) -> Self {
        let looks = Item::all();
        let bows = looks.iter().filter(|i| i.weapon().is_some_and(|w| w.style == Style::Bow));
        let limbs = bows.map(|&bow| (bow, model(bow, false, meshes, materials).0)).collect();
        // One metre of it, to be stretched.
        let mut string = MeshBuilder::default();
        string.limb(&[Vec3::ZERO, Vec3::Y], &[0.002; 2], 4, STRING);
        let string = meshes.add(string.build());
        let all = looks.into_iter().map(|i| (i, model(i, true, meshes, materials))).collect();
        Self { all, limbs, string }
    }

    /// What somebody has in their hand. A bow is put together in `ranged.rs`
    /// instead, since it moves.
    pub fn in_hand(&self, item: Item) -> Option<(Mesh3d, MeshMaterial3d<StandardMaterial>)> {
        (!self.limbs.contains_key(&item.look())).then(|| self.get(item))
    }

    pub fn limbs(&self, item: Item) -> Option<(Mesh3d, MeshMaterial3d<StandardMaterial>)> {
        let mesh = self.limbs.get(&item.look())?;
        Some((Mesh3d(mesh.clone()), self.get(item).1))
    }

    pub fn get(&self, item: Item) -> (Mesh3d, MeshMaterial3d<StandardMaterial>) {
        let (mesh, material) = &self.all[&item.look()];
        (Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()))
    }
}

/// Weapons are held at the origin, with the handle along Y and the edge
/// facing -Z. Other items stand on the origin.
fn model(
    item: Item,
    strung: bool,
    meshes: &mut Assets<Mesh>,
    materials: &Materials,
) -> (Handle<Mesh>, Handle<StandardMaterial>) {
    use Item::*;
    let mut m = MeshBuilder::default();
    let up = |y: f32| Vec3::Y * y;
    let handle = |m: &mut MeshBuilder, from: f32, to: f32, r: f32| {
        m.limb(&[up(from), up((from + to) / 2.0), up(to)], &[r, r * 1.1, r], 8, TIMBER);
        m.disc(up(to), Vec3::Y, r, 8, TIMBER);
    };
    let clay = Vec3::new(0.34, 0.17, 0.10);
    let gold = Vec3::new(0.70, 0.45, 0.12);
    let green = Vec3::new(0.12, 0.20, 0.06);
    // Better things shine, and the best have gold on them.
    let grade = if let Unique(unique) = item { Some(unique.grade) } else { None };
    let iron = match grade {
        Some(Grade::Worn) => Vec3::new(0.150, 0.115, 0.090),
        Some(Grade::Fine) => IRON * 1.25,
        Some(Grade::Rare) => Vec3::new(0.26, 0.29, 0.36),
        Some(Grade::Fabled) => IRON * 1.7,
        Some(Grade::Otherworldly) => Vec3::new(0.075, 0.060, 0.105),
        None => IRON,
    };
    let tinge = if let Unique(unique) = item { unique.tinge() } else { None };
    let trim = if grade >= Some(Grade::Rare) { gold } else { iron * 0.75 };
    let item = item.plain();
    let material = match item {
        Unique(_) => unreachable!("`plain` is never unique"),
        Wood => return (meshes.add(meshes::log()), materials.bark.clone()),
        Coin => {
            m.loft(&[ring(0.0, 0.0, 0.018, 0.018, gold), ring(0.005, 0.0, 0.018, 0.018, gold)], 12);
            &materials.metal
        }
        Club => {
            m.limb(
                &[up(-0.14), up(0.2), up(0.48), up(0.62)],
                &[0.017, 0.022, 0.048, 0.030],
                8,
                TIMBER * 1.2,
            );
            m.disc(up(0.62), Vec3::Y, 0.03, 8, TIMBER);
            &materials.bark
        }
        Axe | Greataxe => {
            let big: f32 = if item == Greataxe { 1.5 } else { 1.0 };
            let head = 0.46 * if item == Greataxe { 1.35 } else { 1.0 };
            handle(&mut m, -0.2, head + 0.07, 0.016 * big.min(1.2));
            m.block(up(head), Vec3::new(0.034, 0.07, 0.07) * big, Quat::IDENTITY, iron * 0.7);
            wedge(&mut m, iron, head, 0.02, 0.17 * big, 0.030 * big, 0.085 * big);
            if item == Greataxe {
                wedge(&mut m, iron, head, -0.02, -0.17 * big, 0.030 * big, 0.085 * big);
            }
            &materials.metal
        }
        StonePickaxe | IronPickaxe => {
            handle(&mut m, -0.2, 0.52, 0.017);
            let color = if item == StonePickaxe { ROCK } else { iron };
            let p = |z: f32, y: f32| Vec3::new(0.0, y, z);
            m.limb(
                &[p(-0.27, 0.40), p(-0.13, 0.46), p(0.0, 0.475), p(0.13, 0.46), p(0.27, 0.40)],
                &[0.004, 0.022, 0.030, 0.022, 0.004],
                7,
                color,
            );
            if item == StonePickaxe { &materials.stone } else { &materials.metal }
        }
        Hoe => {
            handle(&mut m, -0.3, 0.86, 0.015);
            m.block(up(0.84), Vec3::new(0.03, 0.05, 0.06), Quat::IDENTITY, iron * 0.7);
            let tilt = Quat::from_rotation_x(-0.35);
            m.block(Vec3::new(0.0, 0.79, -0.09), Vec3::new(0.15, 0.17, 0.012), tilt, iron);
            &materials.metal
        }
        MorningStar => {
            handle(&mut m, -0.18, 0.50, 0.017);
            m.limb(&[up(0.42), up(0.52)], &[0.022, 0.026], 8, trim);
            m.ellipsoid(up(0.58), Vec3::splat(0.068), iron);
            for i in 0..14 {
                // Spread evenly over a ball.
                let y = 1.0 - (i as f32 + 0.5) / 7.0;
                let out = Vec2::from_angle(i as f32 * 2.4) * (1.0 - y * y).sqrt();
                let way = Vec3::new(out.x, y, out.y);
                m.limb(
                    &[up(0.58) + way * 0.05, up(0.58) + way * 0.115],
                    &[0.016, 0.001],
                    5,
                    iron * 1.3,
                );
            }
            &materials.metal
        }
        Spear => {
            handle(&mut m, -0.75, 1.05, 0.014);
            m.limb(&[up(1.0), up(1.1)], &[0.019, 0.012], 8, trim);
            let blade = [(1.08, 0.4), (1.16, 1.0), (1.36, 0.05)]
                .map(|(y, w)| ring(y, 0.0, 0.006, 0.034 * w, iron * 1.35));
            m.loft(&blade, 8);
            &materials.metal
        }
        Bow => {
            let bend = |t: f32| Vec3::new(0.0, t * BOW_TIP.y, t * t * BOW_TIP.z);
            let along: Vec<f32> = (-6..=6).map(|i| i as f32 / 6.0).collect();
            let points: Vec<Vec3> = along.iter().map(|&t| bend(t)).collect();
            let radii: Vec<f32> = along.iter().map(|t| 0.017 - 0.010 * t.abs()).collect();
            m.limb(&points, &radii, 8, TIMBER * 1.3);
            if strung {
                m.limb(&[points[0], points[12]], &[0.002; 2], 4, STRING);
            }
            m.limb(
                &[up(-0.06), up(0.06)],
                &[0.021; 2],
                8,
                if grade.is_some() { trim } else { TIMBER * 0.6 },
            );
            &materials.cloth
        }
        Crossbow => {
            let p = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
            m.block(p(0.0, 0.02, -0.12), p(0.045, 0.055, 0.78), Quat::IDENTITY, TIMBER * 1.2);
            let bow = [
                p(-0.36, 0.03, -0.30),
                p(-0.2, 0.03, -0.41),
                p(0.0, 0.03, -0.45),
                p(0.2, 0.03, -0.41),
                p(0.36, 0.03, -0.30),
            ];
            m.limb(&bow, &[0.008, 0.014, 0.018, 0.014, 0.008], 7, iron);
            m.limb(&[bow[0], p(0.0, 0.055, -0.12), bow[4]], &[0.003; 3], 4, STRING);
            m.limb(&[p(0.0, 0.03, -0.45), p(0.0, 0.03, -0.55)], &[0.012, 0.030], 7, trim);
            m.limb(&[p(0.0, 0.0, 0.05), p(0.0, -0.09, 0.12)], &[0.007, 0.005], 5, iron);
            &materials.metal
        }
        Arrow | Quarrel => {
            let long = if item == Arrow { 0.36 } else { 0.17 };
            m.limb(&[up(-long), up(long)], &[0.0055; 2], 5, TIMBER * 1.5);
            m.limb(&[up(long), up(long + 0.05)], &[0.012, 0.001], 5, IRON);
            for turn in 0..3 {
                let turn = Quat::from_rotation_y(turn as f32 * 2.094);
                let feather = Vec3::new(0.001, 0.09, 0.016);
                m.block(
                    up(0.07 - long) + turn * Vec3::Z * 0.012,
                    feather,
                    turn,
                    Vec3::new(0.34, 0.30, 0.25),
                );
            }
            &materials.cloth
        }
        Dagger | IronSword | Longsword => {
            let (length, width) = match item {
                Dagger => (0.24, 0.018),
                IronSword => (0.78, 0.026),
                _ => (1.06, 0.031),
            };
            let end = if item == Longsword { -0.24 } else { -0.09 };
            handle(&mut m, end, 0.06, 0.014);
            m.ellipsoid(up(end - 0.015), Vec3::splat(0.022), trim);
            m.block(up(0.07), Vec3::new(0.026, 0.022, 0.05 + width * 4.0), Quat::IDENTITY, trim);
            // A blade with a raised middle and a point.
            let blade: Vec<_> = [(0.08, 1.0), (0.08 + length * 0.85, 0.8), (0.08 + length, 0.05)]
                .map(|(y, w)| ring(y, 0.0, 0.005, width * w, iron * 1.35))
                .to_vec();
            m.loft(&blade, 8);
            &materials.metal
        }
        Bread => {
            m.ellipsoid(up(0.05), Vec3::new(0.14, 0.06, 0.08), Vec3::new(0.42, 0.23, 0.09));
            &materials.cloth
        }
        Apple => {
            m.ellipsoid(up(0.04), Vec3::splat(0.04), Vec3::new(0.45, 0.07, 0.04));
            m.limb(&[up(0.07), up(0.1)], &[0.004, 0.003], 4, TIMBER);
            &materials.plain
        }
        Mushroom => {
            for (x, z, s) in [(0.0, 0.0, 1.0), (0.07, 0.04, 0.6), (-0.05, 0.06, 0.7)] {
                let base = Vec3::new(x, 0.0, z);
                m.limb(
                    &[base, base + up(0.10 * s)],
                    &[0.014 * s, 0.011 * s],
                    7,
                    Vec3::new(0.55, 0.48, 0.36),
                );
                m.ellipsoid(
                    base + up(0.10 * s),
                    Vec3::new(0.055, 0.028, 0.055) * s,
                    Vec3::new(0.30, 0.13, 0.06),
                );
            }
            &materials.plain
        }
        Berries | Herb | Flower => {
            let mut rng = crate::terrain::Rng::new(3);
            for i in 0..9 {
                let lean = Vec2::from_angle(i as f32 * 2.4) * rng.range(0.05, 0.15);
                let tip = Vec3::new(lean.x, rng.range(0.14, 0.28), lean.y);
                let side = Vec3::new(-lean.y, 0.0, lean.x).normalize() * 0.022;
                let n = Vec3::new(lean.x, 0.2, lean.y).normalize();
                let [a, b] =
                    [-side, side].map(|s| m.vertex(tip * 0.5 + s, n, green * 1.3, Vec2::ZERO));
                let root = m.vertex(Vec3::ZERO, n, green * 0.7, Vec2::ZERO);
                let top = m.vertex(tip, n, green * 1.8, Vec2::ZERO);
                m.triangle(root, a, b);
                m.triangle(a, top, b);
                if item == Berries {
                    m.ellipsoid(tip * 0.8, Vec3::splat(0.018), Vec3::new(0.30, 0.03, 0.06));
                } else if item == Flower && i % 2 == 0 {
                    m.ellipsoid(tip, Vec3::new(0.03, 0.012, 0.03), Vec3::new(0.42, 0.30, 0.52));
                }
            }
            &materials.plain
        }
        Stew | Mug | Pot => {
            let s = match item {
                Mug => 0.5,
                Stew => 0.8,
                _ => 1.3,
            };
            let rings = [(0.0, 0.05), (0.05, 0.085), (0.11, 0.085), (0.14, 0.065), (0.15, 0.07)];
            m.loft(&rings.map(|(y, r)| ring(y * s, 0.0, r * s, r * s, clay)), 12);
            let filling = if item == Stew { Vec3::new(0.3, 0.16, 0.06) } else { clay * 0.25 };
            m.disc(up(0.152 * s), Vec3::Y, 0.055 * s, 12, filling);
            &materials.plaster
        }
        Potion(brew) => {
            // A round clay flask, with a rag around the neck in the colour of
            // what is in it.
            let shape = [(0.0, 0.03), (0.03, 0.058), (0.07, 0.060), (0.11, 0.030), (0.15, 0.022)];
            m.loft(&shape.map(|(y, r)| ring(y, 0.0, r, r, clay * 0.8)), 14);
            m.loft(
                &[(0.108, 0.034), (0.135, 0.028)].map(|(y, r)| ring(y, 0.0, r, r, brew.color())),
                12,
            );
            m.limb(&[up(0.145), up(0.172)], &[0.017, 0.019], 8, TIMBER * 1.4);
            &materials.plaster
        }
        Seeds(_) => {
            m.ellipsoid(up(0.05), Vec3::new(0.05, 0.055, 0.045), Vec3::new(0.42, 0.33, 0.2));
            m.limb(&[up(0.09), up(0.13)], &[0.012, 0.03], 7, Vec3::new(0.42, 0.33, 0.2));
            &materials.cloth
        }
        Produce(crop) => {
            crate::craft::plant(&mut m, crop, 1.0);
            &materials.plain
        }
        Campfire => {
            for i in 0..5 {
                let out = Vec2::from_angle(i as f32 * 1.26) * 0.3;
                m.limb(&[Vec3::new(out.x, 0.0, out.y), up(0.3)], &[0.05, 0.04], 6, TIMBER);
            }
            &materials.bark
        }
        RawMeat | Roast => {
            // A leg, with the bone sticking out.
            let flesh = if item == Roast {
                Vec3::new(0.17, 0.075, 0.030)
            } else {
                Vec3::new(0.34, 0.050, 0.045)
            };
            let bone = Vec3::new(0.62, 0.55, 0.43);
            m.ellipsoid(Vec3::new(-0.03, 0.055, 0.0), Vec3::new(0.105, 0.052, 0.070), flesh);
            m.ellipsoid(Vec3::new(0.05, 0.045, 0.0), Vec3::new(0.070, 0.036, 0.045), flesh * 1.15);
            m.limb(
                &[Vec3::new(0.05, 0.045, 0.0), Vec3::new(0.17, 0.040, 0.01)],
                &[0.013, 0.011],
                7,
                bone,
            );
            for z in [0.0, 0.022] {
                m.ellipsoid(Vec3::new(0.175, 0.040, z), Vec3::splat(0.016), bone);
            }
            &materials.plain
        }
        Pelt(species) => {
            let (back, belly, size) = match species {
                Species::Wolf => ((0.10, 0.088, 0.075), (0.30, 0.26, 0.20), 0.85),
                Species::Fox => ((0.33, 0.105, 0.026), (0.55, 0.50, 0.43), 0.55),
                Species::BlackWolf => ((0.022, 0.021, 0.023), (0.085, 0.08, 0.078), 0.85),
                Species::Bear => ((0.115, 0.064, 0.034), (0.20, 0.13, 0.075), 1.25),
                Species::Lion => ((0.33, 0.205, 0.092), (0.48, 0.37, 0.24), 1.2),
                _ => ((0.19, 0.092, 0.042), (0.42, 0.33, 0.23), 1.0),
            };
            let (back, belly) = (Vec3::from(back), Vec3::from(belly));
            // Spread out flat, with four legs, a neck and a tail.
            let edge = |a: f32| {
                let leg = (-((a.cos().abs() - 0.70) / 0.13).powi(2)).exp();
                let ends = a.sin().abs().powi(24);
                let r = 0.24 + 0.17 * leg + 0.17 * ends + 0.012 * (a * 23.0).sin();
                Vec3::new(a.cos() * r, 0.0, a.sin() * r * 1.35) * size
            };
            let mut rings = Vec::new();
            for (share, high) in [(0.35, 0.030), (0.72, 0.026), (1.0, 0.004)] {
                let row: Vec<u32> = (0..64)
                    .map(|i| {
                        let p = edge(i as f32 / 64.0 * std::f32::consts::TAU) * share;
                        let wave = 0.008 * (p.x * 31.0).sin() * (p.z * 27.0).cos();
                        let color = back.lerp(belly, (share - 0.5).max(0.0) * 1.7);
                        m.vertex(p + up(high + wave), Vec3::Y, color, p.xz() * 3.0)
                    })
                    .collect();
                rings.push(row);
            }
            let middle = m.vertex(up(0.032), Vec3::Y, back * 0.8, Vec2::ZERO);
            for i in 0..64 {
                let j = (i + 1) % 64;
                m.triangle(middle, rings[0][j], rings[0][i]);
                for pair in rings.windows(2) {
                    m.triangle(pair[0][i], pair[0][j], pair[1][j]);
                    m.triangle(pair[0][i], pair[1][j], pair[1][i]);
                }
            }
            &materials.cloth
        }
        Antlers => {
            let horn = Vec3::new(0.33, 0.25, 0.17);
            for side in [-1.0, 1.0] {
                let p = |x: f32, y: f32, z: f32| Vec3::new(side * x, y, z);
                let beam = [p(0.03, 0.03, 0.0), p(0.15, 0.10, 0.10), p(0.26, 0.08, 0.30)];
                m.limb(&beam, &[0.018, 0.015, 0.006], 7, horn);
                for (from, to) in [
                    (beam[0].lerp(beam[1], 0.4), p(0.10, 0.18, -0.08)),
                    (beam[1], p(0.24, 0.22, 0.06)),
                    (beam[1].lerp(beam[2], 0.6), p(0.31, 0.19, 0.22)),
                ] {
                    m.limb(&[from, to], &[0.011, 0.003], 6, horn * 1.3);
                }
            }
            &materials.plain
        }
        Bandage => {
            m.loft(
                &[(0.0, 0.035), (0.06, 0.035)]
                    .map(|(y, r)| ring(y, 0.0, r, r, Vec3::new(0.6, 0.54, 0.44))),
                10,
            );
            &materials.cloth
        }
        Stone => {
            m.ellipsoid(up(0.05), Vec3::new(0.09, 0.06, 0.07), ROCK);
            &materials.stone
        }
        IronOre => {
            m.ellipsoid(up(0.06), Vec3::new(0.10, 0.07, 0.08), Vec3::new(0.36, 0.15, 0.07));
            &materials.stone
        }
        IronIngot => {
            m.block(up(0.025), Vec3::new(0.18, 0.05, 0.07), Quat::IDENTITY, IRON);
            &materials.metal
        }
        Gambeson | MailHauberk => {
            // As if hanging on a stand, with its hem at the origin.
            let color = match (item, grade) {
                (Gambeson, Some(Grade::Rare)) => Vec3::new(0.12, 0.16, 0.30),
                (Gambeson, Some(Grade::Fabled)) => Vec3::new(0.38, 0.05, 0.05),
                (Gambeson, Some(Grade::Otherworldly)) => Vec3::new(0.05, 0.03, 0.10),
                (Gambeson, _) => Vec3::new(0.36, 0.29, 0.19),
                _ => iron,
            };
            let outfit = if item == Gambeson { Outfit::Leather } else { Outfit::Mail };
            let mesh = body::empty(Piece::Outfit(outfit), color);
            return (meshes.add(mesh), materials.people.clone());
        }
        Clothes(garment) => {
            let piece = match garment.cut {
                Cut::Boots => Piece::Boots,
                Cut::Hood => Piece::Hood,
                cut => Piece::Outfit(cut.into()),
            };
            let mesh = body::empty(piece, garment.color());
            return (meshes.add(mesh), materials.people.clone());
        }
        IronHelm => {
            let mesh = body::empty(Piece::Helm, iron);
            return (meshes.add(mesh), materials.people.clone());
        }
        Book(spell) => {
            let hide = match spell.school {
                School::Fire => Vec3::new(0.24, 0.045, 0.025),
                School::Poison => Vec3::new(0.07, 0.13, 0.04),
                School::Holy => Vec3::new(0.44, 0.38, 0.26),
                School::Heal => Vec3::new(0.10, 0.22, 0.30),
            };
            let page = Vec3::new(0.52, 0.45, 0.31);
            let flat = Quat::IDENTITY;
            m.block(up(0.035), Vec3::new(0.21, 0.052, 0.28), flat, page);
            for y in [0.005, 0.065] {
                m.block(up(y), Vec3::new(0.23, 0.010, 0.30), flat, hide);
            }
            m.block(Vec3::new(-0.115, 0.035, 0.0), Vec3::new(0.012, 0.07, 0.30), flat, hide * 0.8);
            m.ellipsoid(up(0.07), Vec3::new(0.035, 0.008, 0.035), gold);
            for (x, z) in [(-0.09, -0.12), (0.09, -0.12), (-0.09, 0.12), (0.09, 0.12)] {
                m.ellipsoid(Vec3::new(x, 0.07, z), Vec3::new(0.014, 0.006, 0.014), gold);
            }
            &materials.cloth
        }
        Relic(_) => {
            let rings =
                [(0.0, 0.09), (0.03, 0.09), (0.05, 0.03), (0.12, 0.03), (0.16, 0.10), (0.27, 0.12)];
            m.loft(&rings.map(|(y, r)| ring(y, 0.0, r, r, gold)), 14);
            &materials.metal
        }
        Keepsake(_) => {
            m.block(up(0.03), Vec3::new(0.12, 0.06, 0.08), Quat::IDENTITY, TIMBER * 1.4);
            m.block(up(0.035), Vec3::new(0.125, 0.015, 0.085), Quat::IDENTITY, gold);
            &materials.cloth
        }
    };
    // What comes from elsewhere shines from within.
    (meshes.add(m.build()), tinge.map_or(material, |i| &materials.strange[i]).clone())
}

/// An axe blade reaching from the handle to `front`, widening on the way.
fn wedge(m: &mut MeshBuilder, iron: Vec3, y: f32, back: f32, front: f32, neck: f32, edge: f32) {
    for side in [1.0, -1.0] {
        let n = Vec3::new(side, 0.0, -0.12 * front.signum()).normalize();
        let corners = [
            Vec3::new(0.017 * side, y + neck, -back),
            Vec3::new(0.017 * side, y - neck, -back),
            Vec3::new(0.0, y - edge * 1.2, -front),
            Vec3::new(0.0, y, -front * 1.12),
            Vec3::new(0.0, y + edge * 0.85, -front),
        ];
        let [a, b, c, d, e] = corners.map(|p| {
            let bright = if p.x == 0.0 { 1.6 } else { 0.8 };
            m.vertex(p, n, iron * bright, Vec2::new(p.z, p.y) * 4.0)
        });
        m.triangle(a, b, c);
        m.triangle(a, c, d);
        m.triangle(a, d, e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clothes_keep_their_colour_and_go_under_armour() {
        for color in crate::people::CLOTHS {
            let garment = Garment::new(Cut::Tunic, color);
            assert!(garment.color().distance(color) < 0.01, "{color} {}", garment.color());
            assert!(Item::all().contains(&Item::Clothes(garment).look()));
        }
        let mut bag = Inventory::default();
        let [tunic, robe] = [Cut::Tunic, Cut::Robe]
            .map(|cut| Item::Clothes(Garment::new(cut, crate::people::CLOTHS[0])));
        for item in [tunic, robe, Item::MailHauberk] {
            bag.add(item, 1);
            bag.wear(item);
        }
        assert_eq!(bag.worn, [robe, Item::MailHauberk]);
    }

    #[test]
    fn items_stack_and_can_be_taken() {
        let mut bag = Inventory::default();
        bag.add(Item::Wood, 1);
        bag.add(Item::Wood, 3);
        assert_eq!((bag.count(Item::Wood), bag.weight()), (4, 8.0));
        assert!(!bag.take(Item::Wood, 5));
        assert_eq!(bag.count(Item::Wood), 4);
        assert!(bag.take(Item::Wood, 4));
        assert_eq!(bag.iter().count(), 0);
    }

    #[test]
    fn armor_goes_on_one_piece_per_part_of_the_body() {
        let mut bag = Inventory::default();
        bag.wear(Item::Gambeson);
        assert_eq!(bag.protection(), 0.0);
        for item in [Item::Gambeson, Item::MailHauberk, Item::IronHelm] {
            bag.add(item, 1);
            bag.wear(item);
        }
        assert_eq!(bag.worn, [Item::MailHauberk, Item::IronHelm]);
        bag.wear(Item::IronHelm);
        bag.take(Item::MailHauberk, 1);
        assert!(bag.worn.is_empty() && bag.protection() == 0.0);
    }

    #[test]
    fn better_things_are_told_from_worse_ones_of_the_same_use() {
        let mut bag = Inventory::default();
        assert!(bag.improved_by(Item::Club) && bag.improved_by(Item::IronHelm));
        assert!(!bag.improved_by(Item::Bread) && !bag.improved_by(Item::Arrow));
        bag.add(Item::IronSword, 1);
        for (item, better) in [
            (Item::IronSword, false),
            (Item::Dagger, false),
            (Item::Longsword, true),
            // Of no use against a sword, but there is no bow yet.
            (Item::Bow, true),
        ] {
            assert_eq!(bag.improved_by(item), better, "{item:?}");
        }
        bag.add(Item::MailHauberk, 1);
        assert!(!bag.improved_by(Item::Gambeson) && bag.improved_by(Item::IronHelm));
        let mut rng = crate::terrain::Rng::new(4);
        let fabled = Item::IronSword.unique(&mut rng, crate::unique::Grade::Fabled);
        assert!(bag.improved_by(fabled));
        bag.add(fabled, 1);
        assert!(!bag.improved_by(fabled) && !bag.improved_by(Item::IronSword));
    }

    #[test]
    fn the_best_of_several_things_stands_out() {
        let mut bag = Inventory::default();
        bag.add(Item::Dagger, 2);
        bag.add(Item::IronHelm, 1);
        bag.add(Item::Bread, 1);
        // Nothing to compare them with.
        assert!(!bag.iter().any(|(item, _)| bag.best_of_kind(item)));
        for item in [Item::IronSword, Item::Bow, Item::Gambeson, Item::MailHauberk] {
            bag.add(item, 1);
        }
        let best: Vec<_> = bag.iter().map(|t| t.0).filter(|&item| bag.best_of_kind(item)).collect();
        assert_eq!(best.len(), 2, "{best:?}");
        assert!(best.contains(&Item::IronSword) && best.contains(&Item::MailHauberk));
    }

    #[test]
    fn losing_the_last_weapon_unequips_it() {
        let mut bag = Inventory::default();
        bag.add(Item::Club, 1);
        bag.equipped = Some(Item::Club);
        bag.take(Item::Club, 1);
        assert_eq!(bag.weapon(), FISTS);
    }

    #[test]
    fn crafting_uses_up_the_ingredients() {
        let pickaxe = RECIPES.iter().find(|r| r.makes == Item::StonePickaxe).unwrap();
        let mut bag = Inventory::default();
        bag.add(Item::Wood, 2);
        assert!(!bag.spend(pickaxe));
        assert_eq!(bag.count(Item::Wood), 2);
        bag.add(Item::Stone, 4);
        assert!(bag.spend(pickaxe));
        assert_eq!([Item::Wood, Item::Stone].map(|i| bag.count(i)), [0, 1]);
    }

    /// Everything must be reachable starting from what can be gathered.
    #[test]
    fn every_recipe_can_be_made_from_raw_materials() {
        let mut have = vec![Item::Wood, Item::Stone, Item::Herb, Item::Mushroom, Item::IronOre];
        have.extend([Item::Berries, Item::Flower, Item::RawMeat, Item::Pelt(Species::Deer)]);
        have.extend(Crop::ALL.map(Item::Produce));
        for _ in 0..RECIPES.len() {
            for r in RECIPES {
                if r.needs.iter().all(|(item, _)| have.contains(item)) {
                    have.push(r.makes);
                }
            }
        }
        assert!(RECIPES.iter().all(|r| have.contains(&r.makes)));
    }
}
