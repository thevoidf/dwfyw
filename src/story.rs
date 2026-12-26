//! What makes each playthrough different: the plot, the people and their
//! troubles, all rolled fresh from a random seed. Nothing is ever saved.

use crate::{
    items::{Inventory, Item, KEEPSAKES, RELICS},
    terrain::{self, CAMP, RUIN, Rng, VILLAGE},
};
use bevy::prelude::*;

const NAMES: [&str; 48] = [
    "Aldra", "Brannoc", "Cerys", "Dunstan", "Edda", "Fenwick", "Gytha", "Harl", "Isolde", "Jorund",
    "Kestrel", "Lorcan", "Maren", "Njal", "Oswin", "Perrin", "Runa", "Sigrid", "Torvald", "Una",
    "Varek", "Wenna", "Yrsa", "Zoran", "Agnes", "Bram", "Corin", "Dagny", "Eskil", "Freya",
    "Garrick", "Hilde", "Ivo", "Jessamy", "Kjell", "Lisbet", "Mungo", "Nessa", "Orla", "Piers",
    "Ragna", "Stig", "Tilda", "Ulf", "Vigdis", "Wystan", "Ylva", "Osric",
];
const BYNAMES: [&str; 20] = [
    "the Lame",
    "Half-Ear",
    "Mudfoot",
    "the Quiet",
    "Crowfeeder",
    "of the Marsh",
    "Red-Hand",
    "the Younger",
    "Ironjaw",
    "Nine-Fingers",
    "the Unlucky",
    "Greycloak",
    "Saltbeard",
    "the Tall",
    "Barrowborn",
    "Oathbreaker",
    "Thistle",
    "the Hungry",
    "Stormcrow",
    "of No Place",
];
const VILLAGE_STARTS: [&str; 10] =
    ["Crow", "Ash", "Mire", "Thorn", "Stag", "Hollow", "Red", "Wolf", "Mud", "Iron"];
const VILLAGE_ENDS: [&str; 8] = ["ford", "wick", "stead", "fell", "mere", "holt", "barrow", "gate"];

/// Where someone came from before the game starts.
/// Only decides what someone starts out with. There are no classes: anyone can
/// do anything, equally well.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Background {
    #[default]
    Woodcutter,
    Soldier,
    Thief,
    Healer,
    Miner,
}

impl Background {
    pub const ALL: [Self; 5] =
        [Self::Woodcutter, Self::Soldier, Self::Thief, Self::Healer, Self::Miner];

    pub fn describe(self) -> &'static str {
        match self {
            Self::Woodcutter => "An axe, bread and a few coins.",
            Self::Soldier => "A sword, stale bread and hardly any coins.",
            Self::Thief => "A dagger, apples, and 40 coins that were someone else's.",
            Self::Healer => "Bandages, herbs, and a club for the difficult ones.",
            Self::Miner => "A pickaxe and some ore.",
        }
    }

    pub fn kit(self) -> Inventory {
        let mut bag = Inventory::default();
        let things: &[(Item, u32)] = match self {
            Self::Woodcutter => &[(Item::Axe, 1), (Item::Bread, 3), (Item::Coin, 10)],
            Self::Soldier => &[(Item::IronSword, 1), (Item::Bread, 1), (Item::Coin, 5)],
            Self::Thief => &[(Item::Dagger, 1), (Item::Apple, 2), (Item::Coin, 40)],
            Self::Healer => {
                &[(Item::Club, 1), (Item::Bandage, 4), (Item::Herb, 4), (Item::Coin, 15)]
            }
            Self::Miner => {
                &[(Item::StonePickaxe, 1), (Item::IronOre, 2), (Item::Bread, 2), (Item::Coin, 10)]
            }
        };
        for &(item, count) in things {
            bag.add(item, count);
        }
        bag.equipped = Some(things[0].0);
        bag
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    AtLarge,
    Dead,
    /// Talked or paid into giving up and leaving.
    Gone,
    /// The player threw in with them.
    Joined,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Task {
    Fetch(Item, u32),
    /// Kill this many bandits. The second number is how many so far.
    Slay(u32, u32),
    /// Find a lost thing at a place.
    Find(Item, Vec3),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Offered,
    Active,
    Done,
    Failed,
}

#[derive(Clone, Debug)]
pub struct Quest {
    pub giver: String,
    pub giver_at: Vec3,
    pub task: Task,
    pub plea: String,
    pub reward: (Item, u32),
    pub stage: Stage,
}

impl Quest {
    pub fn ready(&self, bag: &Inventory) -> bool {
        match self.task {
            Task::Fetch(item, count) => bag.count(item) >= count,
            Task::Slay(count, so_far) => so_far >= count,
            Task::Find(item, _) => bag.count(item) > 0,
        }
    }

    pub fn goal(&self, bag: &Inventory) -> String {
        match self.task {
            Task::Fetch(item, count) => {
                format!(
                    "Bring {} {count} {} ({}/{count})",
                    self.giver,
                    item.name(),
                    bag.count(item).min(count)
                )
            }
            Task::Slay(count, so_far) => {
                format!("Kill {count} bandits for {} ({so_far}/{count})", self.giver)
            }
            Task::Find(item, _) => format!("Find the {} {} lost", item.name(), self.giver),
        }
    }
}

#[derive(Resource)]
pub struct Story {
    pub rng: Rng,
    pub player: String,
    pub village: String,
    pub elder: String,
    pub chief: String,
    pub runaway: String,
    pub relic: Item,
    pub grudge: &'static str,
    /// Something that would shake the chief, known to the runaways.
    pub secret: &'static str,
    pub secret_known: bool,
    pub plight: &'static str,
    pub met_elder: bool,
    pub elder_dead: bool,
    pub knows_camp: bool,
    pub fate: Fate,
    pub relic_returned: bool,
    /// How the main story turned out, once it has.
    pub ending: Option<String>,
    pub quests: Vec<Quest>,
    /// How badly the player has behaved towards the village.
    pub crimes: u32,
    pub kills: u32,
    pub friends: u32,
    pub journal: Vec<String>,
    used_names: Vec<usize>,
}

impl Story {
    pub fn new(seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let pick = |rng: &mut Rng, from: &[&'static str]| from[rng.index(from.len())];
        let village =
            format!("{}{}", pick(&mut rng, &VILLAGE_STARTS), pick(&mut rng, &VILLAGE_ENDS));
        let relic = Item::Relic(rng.index(RELICS.len()) as u8);
        let grudge = pick(
            &mut rng,
            &[
                "was cast out one winter for stealing grain, and never forgave us",
                "says the village burned a sister as a witch. The old folk won't speak of it",
                "grew up here, right in this house, and left with blood on the doorstep",
                "wants the whole valley, and thinks our people will follow whoever holds it",
                "lost a hand of dice to me years ago. I wish I were joking",
            ],
        );
        let secret = pick(
            &mut rng,
            &[
                "has been selling out the gang to the king's men, one name at a time",
                "is dying of the coughing sickness, and has told nobody",
                "has a daughter in the village who doesn't know",
                "never won a duel in their life. Every one of those stories was bought",
                "buried the gang's gold and has forgotten where",
            ],
        );
        let plight = pick(
            &mut rng,
            &[
                "We ran from the salt mines. Three of us started, more than that chased us",
                "We were the gang's cooks and grooms, until we saw what they do to prisoners",
                "Our lord wanted soldiers. We wanted to see another spring",
                "We married against both our families' wishes. They sent men with dogs",
                "They said we owed a debt that our grandfathers signed for",
            ],
        );
        let mut story = Self {
            rng,
            player: "Stranger".into(),
            village,
            elder: String::new(),
            chief: String::new(),
            runaway: String::new(),
            relic,
            grudge,
            secret,
            secret_known: false,
            plight,
            met_elder: false,
            elder_dead: false,
            knows_camp: false,
            fate: Fate::AtLarge,
            relic_returned: false,
            ending: None,
            quests: Vec::new(),
            crimes: 0,
            kills: 0,
            friends: 0,
            journal: Vec::new(),
            used_names: Vec::new(),
        };
        story.elder = story.name();
        story.chief = story.full_name();
        story.runaway = story.name();
        story
    }

    pub fn pick(&mut self, from: &[&'static str]) -> &'static str {
        from[self.rng.index(from.len())]
    }

    pub fn chance(&mut self, odds: f32) -> bool {
        self.rng.unit() < odds
    }

    /// A first name nobody else has, until they run out.
    pub fn name(&mut self) -> String {
        if self.used_names.len() >= NAMES.len() {
            self.used_names.clear();
        }
        loop {
            let i = self.rng.index(NAMES.len());
            if !self.used_names.contains(&i) {
                self.used_names.push(i);
                return NAMES[i].into();
            }
        }
    }

    pub fn full_name(&mut self) -> String {
        format!("{} {}", self.name(), self.pick(&BYNAMES))
    }

    pub fn note(&mut self, entry: impl Into<String>) {
        self.journal.push(entry.into());
    }

    /// Makes up a problem for a villager to have.
    pub fn add_quest(&mut self, giver: &str, giver_at: Vec3) -> usize {
        let number = self.quests.len();
        let (task, plea) = match self.rng.index(5) {
            0 | 1 => {
                let (item, few, many, plea) = [
                    (Item::Wood, 5, 9, "The roof won't last another storm, and my back is done."),
                    (
                        Item::Stone,
                        5,
                        9,
                        "Something keeps digging under my wall. I want it filled with rock.",
                    ),
                    (
                        Item::Mushroom,
                        3,
                        6,
                        "There's a fever in the house. My mother swore by mushroom broth.",
                    ),
                    (
                        Item::Herb,
                        3,
                        6,
                        "The wound smells wrong. I need herbs, and I can't walk far.",
                    ),
                    (
                        Item::IronOre,
                        2,
                        4,
                        "I mean to have a proper lock made. The smith wants ore up front.",
                    ),
                    (Item::Berries, 3, 6, "It's a birthday. Don't laugh. We have so few of them."),
                ][self.rng.index(6)];
                let count = few + self.rng.index(many - few + 1);
                (Task::Fetch(item, count as u32), plea.to_string())
            }
            2 => {
                let plea = self.pick(&[
                    "They took my brother on the road. I don't want him avenged. I want them fewer.",
                    "Every week they take more. I'd pay to see them bleed for it.",
                    "I count them at night instead of sleeping. Make it a smaller number.",
                ]);
                (Task::Slay(2 + self.rng.index(2) as u32, 0), plea.to_string())
            }
            _ => {
                let item = Item::Keepsake((number % KEEPSAKES.len()) as u8);
                let place = self.wild_spot(16.0);
                let near = describe_place(place);
                let plea = format!(
                    "I lost my {} {near}. I can't go back there. Don't ask me why.",
                    item.name()
                );
                (Task::Find(item, place), plea)
            }
        };
        let reward = match self.rng.index(4) {
            0 => (Item::IronIngot, 2),
            1 => (Item::Stew, 2),
            _ => (Item::Coin, 15 + self.rng.index(26) as u32),
        };
        self.quests.push(Quest {
            giver: giver.into(),
            giver_at,
            task,
            plea,
            reward,
            stage: Stage::Offered,
        });
        number
    }

    /// Somewhere out in the woods, away from every building.
    pub fn wild_spot(&mut self, from_start: f32) -> Vec3 {
        loop {
            let (x, z) = (self.rng.range(-145.0, 60.0), self.rng.range(-72.0, 72.0));
            let far = Vec2::new(x, z).distance(terrain::START) > from_start;
            if far && terrain::built(x, z) == 0.0 && terrain::normal(x, z).y > 0.85 {
                return terrain::on_ground(x, z);
            }
        }
    }

    /// What to do next in the main story, and where.
    pub fn objective(&self, bag: &Inventory) -> Option<(String, Option<Vec3>)> {
        if self.ending.is_some() {
            return None;
        }
        let village = Some(VILLAGE.ground());
        let relic = self.relic.name();
        Some(if self.elder_dead && self.fate != Fate::AtLarge {
            return None;
        } else if bag.count(self.relic) > 0 && !self.elder_dead {
            (format!("Return the {relic} to {}", self.elder), village)
        } else if self.elder_dead {
            (
                format!("{} is dead. Settle things with {}, or don't", self.elder, self.chief),
                Some(CAMP.ground()),
            )
        } else if self.fate != Fate::AtLarge {
            (format!("Find the {relic} in the bandits' camp"), Some(CAMP.ground()))
        } else if !self.met_elder {
            (format!("Find {}, the elder of {}", self.elder, self.village), village)
        } else if !self.knows_camp {
            ("Ask the people hiding in the old ruin about the bandits".into(), Some(RUIN.ground()))
        } else {
            (
                format!("Get the {relic} back from {}, one way or another", self.chief),
                Some(CAMP.ground()),
            )
        })
    }

    pub fn finish(&mut self, ending: String) {
        self.note(ending.clone());
        self.ending = Some(ending);
    }

    /// Updates bandit-slaying quests. Returns any that were just completed.
    pub fn count_kill(&mut self) -> Vec<String> {
        self.kills += 1;
        let mut done = Vec::new();
        for quest in &mut self.quests {
            if quest.stage == Stage::Active
                && let Task::Slay(count, so_far) = &mut quest.task
            {
                *so_far += 1;
                if *so_far == *count {
                    done.push(format!("That's enough blood. Return to {}", quest.giver));
                }
            }
        }
        done
    }
}

pub fn describe_place(p: Vec3) -> String {
    let (name, center) = [
        ("the old ruin", RUIN.center),
        ("the bandits' camp", CAMP.center),
        ("the village", VILLAGE.center),
        ("the forest inn", terrain::INNS[0].center),
        ("the meadow inn", terrain::INNS[1].center),
        ("the first mill", terrain::MILLS[0].center),
    ]
    .into_iter()
    .min_by(|a, b| a.1.distance(p.xz()).total_cmp(&b.1.distance(p.xz())))
    .unwrap();
    let d = p.xz() - center;
    let way = match (d.x.abs() > d.y.abs(), d.x > 0.0, d.y > 0.0) {
        (true, true, _) => "east",
        (true, false, _) => "west",
        (false, _, true) => "south",
        (false, _, false) => "north",
    };
    format!("{way} of {name}")
}

/// The life someone tells you about when asked.
pub fn life_story(rng: &mut Rng) -> String {
    let mut pick = |from: &[&'static str]| from[rng.index(from.len())];
    let who = pick(&[
        "I was a ferryman, up north",
        "I kept bees, if you can believe it",
        "I dug graves for a living",
        "I was somebody's heir, once",
        "I sang in taverns until my voice went",
        "I hunted wolves for the bounty",
        "I was a priest, and not a good one",
        "I sailed on a whaler for nine years",
    ]);
    let what = pick(&[
        "Then the river froze and stayed frozen",
        "Then I killed a man over a goat",
        "Then my village got sick, and I didn't",
        "Then the taxes came, twice in one year",
        "Then I fell in love with the wrong person's husband",
        "Then I woke up owing money to a duke",
        "Then I found something in the woods I won't describe",
        "Then the war came through, going both ways",
    ]);
    let now = pick(&[
        "Now I walk. It's cheaper than drinking.",
        "I still dream about it, most nights.",
        "I'd do it again. Don't tell anyone I said so.",
        "So here I am, talking to you.",
        "I've been lucky since. It worries me.",
        "Someone is still looking for me, I think.",
        "I kept the hat, though.",
        "You get used to it. No, that's a lie.",
    ]);
    format!("{who}. {what}. {now}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn different_seeds_tell_different_stories() {
        let tell = |seed| {
            let mut s = Story::new(seed);
            let life = life_story(&mut s.rng);
            format!("{} {} {} {} {} {life}", s.village, s.elder, s.chief, s.grudge, s.secret)
        };
        let mut stories: Vec<_> = (0..200).map(tell).collect();
        assert_eq!(stories[3], tell(3));
        stories.sort();
        stories.dedup();
        assert_eq!(stories.len(), 200);
    }

    #[test]
    fn the_main_story_always_has_a_next_step_until_it_ends() {
        let mut s = Story::new(1);
        let mut bag = Inventory::default();
        let step = |s: &Story, bag: &Inventory| s.objective(bag).map(|o| o.0).unwrap_or_default();
        assert!(step(&s, &bag).contains(&s.elder));
        s.met_elder = true;
        assert!(step(&s, &bag).contains("ruin"));
        s.knows_camp = true;
        assert!(step(&s, &bag).contains(&s.chief));
        s.fate = Fate::Dead;
        assert!(step(&s, &bag).contains("camp"));
        bag.add(s.relic, 1);
        assert!(step(&s, &bag).contains("Return"));
        s.finish("done".into());
        assert_eq!(s.objective(&bag), None);
    }

    #[test]
    fn quests_can_be_completed() {
        let mut s = Story::new(8);
        for i in 0..40 {
            s.add_quest(&format!("Person {i}"), Vec3::ZERO);
        }
        for i in 0..s.quests.len() {
            s.quests[i].stage = Stage::Active;
            let mut bag = Inventory::default();
            assert!(!s.quests[i].ready(&bag));
            match s.quests[i].task {
                Task::Fetch(item, count) => bag.add(item, count),
                Task::Find(item, _) => bag.add(item, 1),
                Task::Slay(count, _) => (0..count).for_each(|_| drop(s.count_kill())),
            }
            assert!(s.quests[i].ready(&bag), "{:?}", s.quests[i].task);
        }
    }
}
