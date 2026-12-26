//! Every item in the game: what it is called, what it does and how it looks.

use crate::{
    magic::Spell,
    meshes::{self, IRON, MeshBuilder, ROCK, TIMBER, ring},
    textures::Materials,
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
    Dagger,
    IronSword,
    Greataxe,
    Gambeson,
    MailHauberk,
    IronHelm,
    /// Teaches a spell to whoever reads it.
    Book(Spell),
    Bread,
    Apple,
    Mushroom,
    Berries,
    Stew,
    Bandage,
    Wood,
    Stone,
    IronOre,
    IronIngot,
    Herb,
    Flower,
    Mug,
    Pot,
    /// The village's stolen treasure. The number picks which one it is.
    Relic(u8),
    /// Something a villager has lost.
    Keepsake(u8),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weapon {
    pub damage: f32,
    /// How many blows' worth of work one hit does.
    pub chop: u32,
    pub mine: u32,
    pub seconds: f32,
}

pub const FISTS: Weapon = Weapon { damage: 5.0, chop: 0, mine: 0, seconds: 0.45 };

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
            Dagger,
            IronSword,
            Greataxe,
            Gambeson,
            MailHauberk,
            IronHelm,
            Bread,
            Apple,
            Mushroom,
            Berries,
            Stew,
            Bandage,
            Wood,
            Stone,
            IronOre,
            IronIngot,
            Herb,
            Flower,
            Mug,
            Pot,
        ];
        all.extend(Spell::ALL.map(Book));
        all.extend((0..RELICS.len() as u8).map(Relic));
        all.extend((0..KEEPSAKES.len() as u8).map(Keepsake));
        all
    }

    pub fn name(self) -> &'static str {
        use Item::*;
        match self {
            Coin => "Coin",
            Club => "Club",
            Axe => "Woodcutter's Axe",
            StonePickaxe => "Stone Pickaxe",
            IronPickaxe => "Iron Pickaxe",
            Dagger => "Dagger",
            IronSword => "Arming Sword",
            Greataxe => "Long Axe",
            Gambeson => "Padded Gambeson",
            MailHauberk => "Mail Hauberk",
            IronHelm => "Iron Helm",
            Book(spell) => spell.book(),
            Bread => "Bread",
            Apple => "Apple",
            Mushroom => "Mushroom",
            Berries => "Berries",
            Stew => "Stew",
            Bandage => "Bandage",
            Wood => "Wood",
            Stone => "Stone",
            IronOre => "Iron Ore",
            IronIngot => "Iron Ingot",
            Herb => "Herb",
            Flower => "Flower",
            Mug => "Mug",
            Pot => "Pot",
            Relic(i) => RELICS[i as usize],
            Keepsake(i) => KEEPSAKES[i as usize],
        }
    }

    pub fn weight(self) -> f32 {
        use Item::*;
        match self {
            Coin => 0.0,
            Berries | Herb | Flower | Mushroom | Keepsake(_) | Bandage => 0.1,
            Apple | Mug => 0.3,
            Bread | Dagger => 0.6,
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
            Coin | Relic(_) | Keepsake(_) => 0,
            Stone | Herb | Flower | Mushroom | Berries | Apple => 2,
            Wood | Mug => 3,
            Bread | Pot => 4,
            IronOre | Bandage | Club => 6,
            Stew => 8,
            StonePickaxe => 12,
            IronIngot | Axe | Dagger => 18,
            IronPickaxe => 40,
            IronSword => 45,
            Greataxe => 60,
            Gambeson => 35,
            IronHelm => 40,
            Book(_) => 70,
            MailHauberk => 130,
        }
    }

    pub fn weapon(self) -> Option<Weapon> {
        use Item::*;
        let (damage, chop, mine, seconds) = match self {
            Club => (11.0, 0, 0, 0.60),
            Axe => (13.0, 2, 0, 0.62),
            StonePickaxe => (9.0, 0, 1, 0.70),
            IronPickaxe => (13.0, 0, 2, 0.62),
            Dagger => (12.0, 0, 0, 0.38),
            IronSword => (20.0, 0, 0, 0.52),
            Greataxe => (30.0, 3, 0, 0.88),
            _ => return None,
        };
        Some(Weapon { damage, chop, mine, seconds })
    }

    /// Where it is worn, and the share of every blow it takes.
    pub fn armor(self) -> Option<(Slot, f32)> {
        match self {
            Item::Gambeson => Some((Slot::Body, 0.18)),
            Item::MailHauberk => Some((Slot::Body, 0.38)),
            Item::IronHelm => Some((Slot::Head, 0.14)),
            _ => None,
        }
    }

    /// How it lies when put down on the ground.
    pub fn lying(self) -> Quat {
        match self.armor() {
            Some((Slot::Body, _)) => Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            _ => Quat::IDENTITY,
        }
    }

    /// Health restored by eating or using it.
    pub fn healing(self) -> Option<f32> {
        use Item::*;
        Some(match self {
            Berries => 6.0,
            Mushroom => 8.0,
            Apple => 10.0,
            Bread => 20.0,
            Bandage => 35.0,
            Stew => 50.0,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Body,
    Head,
}

/// Places where some things have to be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Station {
    Anywhere,
    Fire,
    Forge,
}

pub struct Recipe {
    pub makes: Item,
    pub needs: &'static [(Item, u32)],
    pub at: Station,
}

pub const RECIPES: &[Recipe] = &[
    Recipe { makes: Item::Club, needs: &[(Item::Wood, 2)], at: Station::Anywhere },
    Recipe {
        makes: Item::StonePickaxe,
        needs: &[(Item::Wood, 2), (Item::Stone, 3)],
        at: Station::Anywhere,
    },
    Recipe { makes: Item::Axe, needs: &[(Item::Wood, 2), (Item::Stone, 2)], at: Station::Anywhere },
    Recipe { makes: Item::Bandage, needs: &[(Item::Herb, 2)], at: Station::Anywhere },
    Recipe { makes: Item::Stew, needs: &[(Item::Mushroom, 2), (Item::Herb, 1)], at: Station::Fire },
    Recipe {
        makes: Item::IronIngot,
        needs: &[(Item::IronOre, 2), (Item::Wood, 1)],
        at: Station::Forge,
    },
    Recipe { makes: Item::Dagger, needs: &[(Item::IronIngot, 1)], at: Station::Forge },
    Recipe {
        makes: Item::IronPickaxe,
        needs: &[(Item::IronIngot, 2), (Item::Wood, 2)],
        at: Station::Forge,
    },
    Recipe {
        makes: Item::IronSword,
        needs: &[(Item::IronIngot, 3), (Item::Wood, 1)],
        at: Station::Forge,
    },
    Recipe {
        makes: Item::Greataxe,
        needs: &[(Item::IronIngot, 4), (Item::Wood, 3)],
        at: Station::Forge,
    },
    Recipe { makes: Item::IronHelm, needs: &[(Item::IronIngot, 2)], at: Station::Forge },
    Recipe { makes: Item::MailHauberk, needs: &[(Item::IronIngot, 6)], at: Station::Forge },
];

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

    /// The share of a blow that armour takes.
    pub fn protection(&self) -> f32 {
        self.worn.iter().filter_map(|item| item.armor()).map(|a| a.1).sum()
    }

    pub fn can_make(&self, recipe: &Recipe) -> bool {
        recipe.needs.iter().all(|&(item, count)| self.count(item) >= count)
    }

    pub fn make(&mut self, recipe: &Recipe) -> bool {
        if !self.can_make(recipe) {
            return false;
        }
        for &(item, count) in recipe.needs {
            self.take(item, count);
        }
        self.add(recipe.makes, 1);
        true
    }
}

/// The models of all items, for lying on the ground or being held.
#[derive(Resource)]
pub struct ItemModels(HashMap<Item, (Handle<Mesh>, Handle<StandardMaterial>)>);

impl ItemModels {
    pub fn new(meshes: &mut Assets<Mesh>, materials: &Materials) -> Self {
        Self(Item::all().into_iter().map(|item| (item, model(item, meshes, materials))).collect())
    }

    pub fn get(&self, item: Item) -> (Mesh3d, MeshMaterial3d<StandardMaterial>) {
        let (mesh, material) = &self.0[&item];
        (Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()))
    }
}

/// Weapons are held at the origin, with the handle along Y and the edge
/// facing -Z. Other items stand on the origin.
fn model(
    item: Item,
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
    let material = match item {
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
            m.block(up(head), Vec3::new(0.034, 0.07, 0.07) * big, Quat::IDENTITY, IRON * 0.7);
            wedge(&mut m, head, 0.02, 0.17 * big, 0.030 * big, 0.085 * big);
            if item == Greataxe {
                wedge(&mut m, head, -0.02, -0.17 * big, 0.030 * big, 0.085 * big);
            }
            &materials.metal
        }
        StonePickaxe | IronPickaxe => {
            handle(&mut m, -0.2, 0.52, 0.017);
            let color = if item == StonePickaxe { ROCK } else { IRON };
            let p = |z: f32, y: f32| Vec3::new(0.0, y, z);
            m.limb(
                &[p(-0.27, 0.40), p(-0.13, 0.46), p(0.0, 0.475), p(0.13, 0.46), p(0.27, 0.40)],
                &[0.004, 0.022, 0.030, 0.022, 0.004],
                7,
                color,
            );
            if item == StonePickaxe { &materials.stone } else { &materials.metal }
        }
        Dagger | IronSword => {
            let (length, width) = if item == Dagger { (0.24, 0.018) } else { (0.78, 0.026) };
            handle(&mut m, -0.09, 0.06, 0.014);
            m.ellipsoid(up(-0.105), Vec3::splat(0.022), IRON * 0.8);
            m.block(
                up(0.07),
                Vec3::new(0.026, 0.022, 0.05 + width * 4.0),
                Quat::IDENTITY,
                IRON * 0.7,
            );
            // A blade with a raised middle and a point.
            let blade: Vec<_> = [(0.08, 1.0), (0.08 + length * 0.85, 0.8), (0.08 + length, 0.05)]
                .map(|(y, w)| ring(y, 0.0, 0.005, width * w, IRON * 1.35))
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
            let color = if item == Gambeson { Vec3::new(0.36, 0.29, 0.19) } else { IRON * 0.6 };
            let shape = [
                (0.0, 0.215, 0.130, 0.8),
                (0.30, 0.175, 0.105, 1.0),
                (0.42, 0.180, 0.108, 1.0),
                (0.62, 0.205, 0.115, 1.05),
                (0.72, 0.170, 0.090, 1.05),
                (0.77, 0.075, 0.065, 0.9),
            ];
            m.loft(&shape.map(|(y, rx, rz, shade)| ring(y, 0.0, rx, rz, color * shade)), 18);
            for side in [-1.0, 1.0] {
                let p = |x: f32, y: f32| Vec3::new(x * side, y, 0.0);
                let sleeve = [p(0.15, 0.68), p(0.25, 0.58), p(0.31, 0.40), p(0.33, 0.26)];
                m.limb(&sleeve, &[0.070, 0.066, 0.058, 0.052], 10, color * 0.95);
            }
            if item == Gambeson {
                // Rows of stitches hold the padding in place.
                for i in -3..=3 {
                    let x = i as f32 * 0.05;
                    let z =
                        |r: f32, deep: f32| -deep * (1.0 - (x / r).powi(2)).max(0.0).sqrt() - 0.002;
                    let seam = [
                        Vec3::new(x, 0.03, z(0.213, 0.129)),
                        Vec3::new(x, 0.32, z(0.175, 0.105)),
                        Vec3::new(x, 0.60, z(0.203, 0.114)),
                    ];
                    m.limb(&seam, &[0.004; 3], 4, color * 0.45);
                }
            }
            if item == Gambeson { &materials.cloth } else { &materials.metal }
        }
        IronHelm => {
            crate::people::helm(&mut m, up(-0.13));
            &materials.metal
        }
        Book(spell) => {
            let hide = match spell {
                Spell::Fire => Vec3::new(0.24, 0.045, 0.025),
                Spell::Mend => Vec3::new(0.10, 0.13, 0.05),
                Spell::Gust => Vec3::new(0.06, 0.09, 0.15),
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
    (meshes.add(m.build()), material.clone())
}

/// An axe blade reaching from the handle to `front`, widening on the way.
fn wedge(m: &mut MeshBuilder, y: f32, back: f32, front: f32, neck: f32, edge: f32) {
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
            m.vertex(p, n, IRON * bright, Vec2::new(p.z, p.y) * 4.0)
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
        assert!(!bag.make(pickaxe));
        assert_eq!(bag.count(Item::Wood), 2);
        bag.add(Item::Stone, 4);
        assert!(bag.make(pickaxe));
        assert_eq!([Item::Wood, Item::Stone, Item::StonePickaxe].map(|i| bag.count(i)), [0, 1, 1]);
    }

    /// Everything must be reachable starting from what can be gathered.
    #[test]
    fn every_recipe_can_be_made_from_raw_materials() {
        let mut have = vec![Item::Wood, Item::Stone, Item::Herb, Item::Mushroom, Item::IronOre];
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
