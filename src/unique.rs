//! Things there is only one of. A number decides everything about them: what
//! they are called, how good they are and what else they do.

use crate::{brew::Brew, items::Item, terrain::Rng};

/// How good something is. Better things are rarer and do more.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Grade {
    Worn,
    Fine,
    Rare,
    Fabled,
    /// Only from the worlds behind portals. Nobody rolls this.
    Otherworldly,
}

impl Grade {
    pub const ALL: [Self; 5] =
        [Self::Worn, Self::Fine, Self::Rare, Self::Fabled, Self::Otherworldly];

    /// `luck` goes from 0, for a robber's pockets, to 1, for a king's grave.
    pub fn roll(rng: &mut Rng, luck: f32) -> Self {
        match rng.unit() {
            x if x < 0.01 + 0.07 * luck => Self::Fabled,
            x if x < 0.09 + 0.31 * luck => Self::Rare,
            x if x < 0.40 + 0.45 * luck => Self::Fine,
            _ => Self::Worn,
        }
    }

    /// How strong it is, compared to the ordinary kind.
    pub fn strength(self, rng: &mut Rng) -> f32 {
        match self {
            Self::Worn => rng.range(0.80, 1.05),
            Self::Fine => rng.range(1.08, 1.25),
            Self::Rare => rng.range(1.28, 1.50),
            Self::Fabled => rng.range(1.55, 1.90),
            Self::Otherworldly => rng.range(1.95, 2.30),
        }
    }
}

/// Something extra that a weapon or a piece of armour does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    Burning,
    Venomous,
    Blessed,
    Bleeding,
    Leeching,
    Staggering,
    // Armour
    Vigour,
    Focus,
    Thorns,
    // Not of this world
    Freezing,
    Storming,
    Unmaking,
    Fading,
    Striding,
}

impl Power {
    const ARMS: [Self; 6] = [
        Self::Burning,
        Self::Venomous,
        Self::Blessed,
        Self::Bleeding,
        Self::Leeching,
        Self::Staggering,
    ];
    const ARMOR: [Self; 3] = [Self::Vigour, Self::Focus, Self::Thorns];
    const STRANGE_ARMS: [Self; 3] = [Self::Freezing, Self::Storming, Self::Unmaking];
    const STRANGE_ARMOR: [Self; 2] = [Self::Fading, Self::Striding];

    pub fn describe(self) -> &'static str {
        match self {
            Self::Burning => "sets people on fire",
            Self::Venomous => "poisons",
            Self::Blessed => "holy, terrible to the dead",
            Self::Bleeding => "leaves wounds that bleed",
            Self::Leeching => "heals you as it hurts",
            Self::Staggering => "knocks people back",
            Self::Vigour => "wounds close by themselves",
            Self::Focus => "strength for magic returns faster",
            Self::Thorns => "hurts whoever strikes you",
            Self::Freezing => "freezes people to a crawl",
            Self::Storming => "lightning leaps to the next enemy",
            Self::Unmaking => "takes a part of whatever life is left",
            Self::Fading => "every fourth blow goes right through you",
            Self::Striding => "you run like the wind",
        }
    }
}

/// Every ordinary thing that a unique one can be made after.
pub const GEAR: [Item; 14] = [
    Item::Club,
    Item::Axe,
    Item::Dagger,
    Item::IronSword,
    Item::Longsword,
    Item::Greataxe,
    Item::MorningStar,
    Item::Spear,
    Item::Bow,
    Item::Crossbow,
    Item::Gambeson,
    Item::MailHauberk,
    Item::IronHelm,
    Item::IronPickaxe,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Unique {
    base: u8,
    pub grade: Grade,
    seed: u32,
}

/// How many looks each otherworldly thing comes in.
pub const TINGES: u32 = 4;

pub struct Traits {
    pub strength: f32,
    /// Seconds for a blow, and weight, as a share of the ordinary.
    pub slowness: f32,
    pub heft: f32,
    pub power: Option<Power>,
}

impl Unique {
    /// One for each look there is.
    pub fn looks() -> impl Iterator<Item = Self> {
        (0..GEAR.len() as u8).flat_map(|base| {
            Grade::ALL.into_iter().flat_map(move |grade| {
                let many = if grade == Grade::Otherworldly { TINGES } else { 1 };
                (0..many).map(move |seed| Self { base, grade, seed })
            })
        })
    }

    /// The one that looks the same.
    pub fn look(self) -> Self {
        let seed = if self.grade == Grade::Otherworldly { self.seed % TINGES } else { 0 };
        Self { seed, ..self }
    }

    /// Which light an otherworldly thing gives off.
    pub fn tinge(self) -> Option<usize> {
        (self.grade == Grade::Otherworldly).then_some((self.seed % TINGES) as usize)
    }

    pub fn plain(self) -> Item {
        GEAR[self.base as usize]
    }

    fn rng(self) -> Rng {
        Rng::new(((self.seed as u64) << 8) ^ self.base as u64 ^ ((self.grade as u64) << 40))
    }

    pub fn traits(self) -> Traits {
        let mut rng = self.rng();
        let strength = self.grade.strength(&mut rng);
        let odds = [0.0, 0.35, 1.0, 1.0, 1.0][self.grade as usize];
        let powers: &[Power] =
            match (self.plain().armor().is_some(), self.grade == Grade::Otherworldly) {
                (false, false) => &Power::ARMS,
                (true, false) => &Power::ARMOR,
                (false, true) => &Power::STRANGE_ARMS,
                (true, true) => &Power::STRANGE_ARMOR,
            };
        let power = (rng.unit() < odds).then(|| powers[rng.index(powers.len())]);
        Traits { strength, slowness: rng.range(0.86, 1.08), heft: rng.range(0.75, 1.2), power }
    }

    pub fn name(self) -> String {
        let power = self.traits().power;
        let mut rng = Rng::new(self.rng().index(1 << 24) as u64 ^ 0xBEEF);
        let mut pick = |from: &[&'static str]| from[rng.index(from.len())];
        let kind = self.plain().name();
        let owner = pick(&OWNERS);
        match self.grade {
            Grade::Worn => format!("{} {kind}", pick(&FLAWS)),
            Grade::Fine if owner.len() % 2 == 0 => format!("{owner}'s {kind}"),
            Grade::Fine => format!("{} {kind}", pick(&PRAISE)),
            Grade::Otherworldly => {
                let how = pick(&BEYOND);
                let word = crate::realm::word(&mut rng);
                format!("{word}, {how} {kind}")
            }
            _ => {
                let first = match power {
                    Some(Power::Burning) => pick(&["Ember", "Cinder", "Hearth", "Pyre"]),
                    Some(Power::Venomous) => pick(&["Adder", "Toad", "Hemlock", "Wasp"]),
                    Some(Power::Blessed) => pick(&["Psalm", "Angel", "Martyr", "Vesper"]),
                    Some(Power::Bleeding) => pick(&["Red", "Butcher", "Thorn", "Wolf"]),
                    Some(Power::Leeching) => pick(&["Leech", "Hunger", "Raven", "Crow"]),
                    Some(Power::Staggering) => pick(&["Thunder", "Ox", "Bell", "Storm"]),
                    Some(Power::Vigour) => pick(&["Oak", "Bear", "Harvest", "Mother"]),
                    Some(Power::Focus) => pick(&["Owl", "Candle", "Silence", "Winter"]),
                    _ => pick(&["Bramble", "Hedgehog", "Grudge", "Nettle"]),
                };
                let armor = self.plain().armor().is_some();
                let last = if armor { pick(&WARDS) } else { pick(&DEEDS) };
                let title = if self.grade == Grade::Fabled {
                    format!("{owner}'s {first}-{last}")
                } else {
                    format!("{first}-{last}")
                };
                format!("{title} ({})", kind.to_lowercase())
            }
        }
    }
}

const FLAWS: [&str; 10] = [
    "Notched",
    "Bent",
    "Rusty",
    "Stolen",
    "Cracked",
    "Dead Man's",
    "Borrowed",
    "Twice-Mended",
    "Bloodstained",
    "Honest",
];
const PRAISE: [&str; 10] = [
    "Cologne",
    "Well-Balanced",
    "Knight's",
    "Bishop's",
    "Handsome",
    "Toulouse",
    "Pilgrim's",
    "Etched",
    "Trusty",
    "Lombard",
];
const OWNERS: [&str; 16] = [
    "Aldous",
    "Bertrade",
    "Black Hugh",
    "Old Margery",
    "Sir Fulk",
    "Lady Isolde",
    "Red Wymarc",
    "Brother Odo",
    "Gunther",
    "Blind Jutta",
    "Saint Arnulf",
    "Long Piers",
    "Mad Sibyl",
    "Duke Conrad",
    "Thibault",
    "One-Eyed Ralph",
];
const BEYOND: [&str; 8] =
    ["Unborn", "Starless", "Sleepless", "Inverted", "Nameless", "Humming", "Impossible", "Final"];
const DEEDS: [&str; 14] = [
    "Tooth", "Biter", "Tongue", "Kiss", "Widow", "Song", "Splitter", "Bane", "Whisper", "Debt",
    "Claw", "Answer", "Verdict", "Drinker",
];
const WARDS: [&str; 8] = ["Hide", "Wall", "Skin", "Ward", "Shell", "Coat", "Vow", "Shelter"];

impl Item {
    /// Makes a one of a kind version of an ordinary thing.
    pub fn unique(self, rng: &mut Rng, grade: Grade) -> Self {
        let base = GEAR.iter().position(|&g| g == self.plain()).expect("not something to make");
        Self::Unique(Unique { base: base as u8, grade, seed: 1 + rng.index((1 << 24) - 1) as u32 })
    }

    /// Any weapon or armour someone might have lost.
    pub fn found(rng: &mut Rng, luck: f32) -> Self {
        let grade = Grade::roll(rng, luck);
        GEAR[rng.index(GEAR.len())].unique(rng, grade)
    }
}

/// What a chest holds.
pub fn treasure(rng: &mut Rng, luck: f32) -> Vec<(Item, u32)> {
    let mut things = vec![(Item::Coin, 5 + rng.index(20 + (60.0 * luck) as usize) as u32)];
    for _ in 0..1 + rng.index(2) + (luck > 0.6) as usize {
        things.push((Item::found(rng, luck), 1));
    }
    if rng.unit() < 0.12 + 0.3 * luck {
        let grade = Grade::roll(rng, luck);
        things.push((Item::Book(crate::magic::Spell::roll(rng, None, grade)), 1));
    }
    let more = [
        (Item::Arrow, 8),
        (Item::Quarrel, 6),
        (Item::Bandage, 2),
        (Item::IronIngot, 2),
        (Item::Bread, 2),
        (Item::Arrow, 12),
    ];
    if rng.unit() < 0.4 {
        things.push((Item::Potion(Brew::ALL[rng.index(Brew::ALL.len())]), 1));
    }
    things.push(more[rng.index(more.len())]);
    things
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn found_things_are_nearly_all_different() {
        let mut rng = Rng::new(9);
        let mut names: Vec<String> = Vec::new();
        for _ in 0..400 {
            let item = Item::found(&mut rng, 0.5);
            assert!(item.name().len() < 46, "{} is a mouthful", item.name());
            assert!(item.weapon().is_some() || item.armor().is_some());
            assert!(item.price() > 0 && item.weight() > 0.0);
            names.push(format!("{} {}", item.name(), item.about()));
        }
        names.sort();
        names.dedup();
        assert!(names.len() > 380, "only {} of 400", names.len());
    }

    #[test]
    fn better_grades_are_stronger_and_need_luck() {
        let mut rng = Rng::new(3);
        let mut mean = |grade| {
            let all = (0..60).map(|_| Item::IronSword.unique(&mut rng, grade));
            all.map(|i| i.weapon().unwrap().damage).sum::<f32>() / 60.0
        };
        let damage = Grade::ALL.map(&mut mean);
        assert!(damage.is_sorted(), "{damage:?}");
        let mut good =
            |luck| (0..2000).filter(|_| Grade::roll(&mut rng, luck) >= Grade::Rare).count();
        let (poor, rich) = (good(0.0), good(1.0));
        assert!(poor > 50 && rich > 3 * poor, "{poor} {rich}");
    }
}
