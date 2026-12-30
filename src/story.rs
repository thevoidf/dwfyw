//! What makes each playthrough different: the plot, the people and their
//! troubles, all rolled fresh from a random seed. Nothing is ever saved.

use crate::{
    craft::Trade,
    items::{Crop, Inventory, Item, KEEPSAKES, RELICS},
    magic::{School, Spell},
    terrain::{self, CAMP, CITY, RUIN, Rng, Season, VILLAGE},
    unique::Grade,
    world::Owned,
};
use bevy::prelude::*;

/// First names from the England, France and Germany of the time.
const NAMES: [&str; 60] = [
    "Aldous",
    "Agnes",
    "Alys",
    "Anselm",
    "Arnaud",
    "Aveline",
    "Baldwin",
    "Beatrix",
    "Berthold",
    "Blanche",
    "Cecily",
    "Clemence",
    "Conrad",
    "Constance",
    "Dietrich",
    "Edith",
    "Edmund",
    "Eleanor",
    "Emma",
    "Everard",
    "Fulk",
    "Geoffrey",
    "Gerhard",
    "Gisela",
    "Godfrey",
    "Gunther",
    "Hawise",
    "Heloise",
    "Hildegard",
    "Hugh",
    "Ida",
    "Isabel",
    "Joscelin",
    "Jutta",
    "Lambert",
    "Leofric",
    "Mabel",
    "Margery",
    "Matilda",
    "Odo",
    "Osbert",
    "Petronilla",
    "Philippa",
    "Piers",
    "Ralph",
    "Rohese",
    "Roland",
    "Rosamund",
    "Sibyl",
    "Simon",
    "Theobald",
    "Thibault",
    "Thomas",
    "Ulrich",
    "Walter",
    "Wilfred",
    "Wulfstan",
    "Wymarc",
    "Ysabeau",
    "Yvette",
];
/// Those of them that women have.
const WOMEN: [&str; 29] = [
    "Agnes",
    "Alys",
    "Aveline",
    "Beatrix",
    "Blanche",
    "Cecily",
    "Clemence",
    "Constance",
    "Edith",
    "Eleanor",
    "Emma",
    "Gisela",
    "Hawise",
    "Heloise",
    "Hildegard",
    "Ida",
    "Isabel",
    "Jutta",
    "Mabel",
    "Margery",
    "Matilda",
    "Petronilla",
    "Philippa",
    "Rohese",
    "Rosamund",
    "Sibyl",
    "Wymarc",
    "Ysabeau",
    "Yvette",
];

/// Whether this is what a woman is called, with or without a title.
pub fn is_woman(name: &str) -> bool {
    name.split(' ').any(|word| WOMEN.contains(&word))
}

const BYNAMES: [&str; 20] = [
    "the Lame",
    "Half-Ear",
    "Mudfoot",
    "the Quiet",
    "Bad-Neighbour",
    "of the Marsh",
    "Red-Hand",
    "the Younger",
    "Longshanks",
    "Nine-Fingers",
    "the Unlucky",
    "Greycloak",
    "the Tanner",
    "the Tall",
    "Lackland",
    "the Forsworn",
    "Thistle",
    "the Hungry",
    "Without-Bread",
    "of No Place",
];
const VILLAGE_STARTS: [&str; 10] =
    ["Crow", "Ash", "Mire", "Thorn", "Hart", "Hollow", "Red", "Wolf", "Mud", "Gull"];
const VILLAGE_ENDS: [&str; 8] = ["ford", "wick", "ham", "ley", "mere", "holt", "bury", "ton"];
const CITIES: [&str; 8] = [
    "Kingsbridge",
    "Beaumarch",
    "Rothenfels",
    "Aldermont",
    "Havrecourt",
    "Falkenburg",
    "Montclair",
    "Eisenach",
];
const KINGS: [&str; 9] =
    ["Henry", "Stephen", "William", "Philip", "Louis", "Conrad", "Frederick", "Robert", "Charles"];

/// Where someone came from before the game starts.
/// It is only a memory. There are no classes, everyone starts with nothing, and
/// anyone can do anything, equally well.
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
            Self::Woodcutter => "I cut wood for an abbey, until the abbey burned.",
            Self::Soldier => "I marched for a lord who never paid. I sold the sword in spring.",
            Self::Thief => "I stole for a living, until someone stole all of it.",
            Self::Healer => "I tended the sick, until they blamed me for it.",
            Self::Miner => "I dug silver for a bishop. The shaft fell in. I was at the ale-house.",
        }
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

/// A faith that some people in the woods have made up, or found.
#[derive(Clone, Debug)]
pub struct Cult {
    pub group: u32,
    pub name: String,
    pub creed: String,
    pub origin: String,
    /// What they want before they share their book.
    pub offering: (Item, u32),
    pub book: Spell,
    pub joined: bool,
    /// They attack whoever comes near, and don't listen.
    pub fanatic: bool,
}

#[derive(Resource)]
pub struct Story {
    pub rng: Rng,
    pub player: String,
    pub village: String,
    pub elder: String,
    pub chief: String,
    pub runaway: String,
    pub city: String,
    pub king: String,
    /// The smith and the priest have said to help yourself.
    pub armed: bool,
    pub lettered: bool,
    /// The king has lent the player some of his guards.
    pub backed: bool,
    pub knighted: bool,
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
    pub cults: Vec<Cult>,
    /// What the church teaches everyone who asks.
    pub heal: Spell,
    pub healer: bool,
    /// Places in the woods where nobody is left alive.
    pub abandoned: Vec<u32>,
    /// Trades that somebody has taught the player.
    pub taught: Vec<Trade>,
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
                "wants this whole shore, and thinks our people will follow whoever holds it",
                "lost a hand of dice to me years ago. I wish I were joking",
            ],
        );
        let secret = pick(
            &mut rng,
            &[
                "has been selling out the gang to the king's sheriff, one name at a time",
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
        let city = pick(&mut rng, &CITIES);
        let king = pick(&mut rng, &KINGS);
        let mut story = Self {
            rng,
            player: "Stranger".into(),
            village,
            elder: String::new(),
            chief: String::new(),
            runaway: String::new(),
            city: city.into(),
            king: format!("King {king}"),
            armed: false,
            lettered: false,
            backed: false,
            knighted: false,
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
            cults: Vec::new(),
            heal: Spell::roll(&mut Rng::new(seed ^ 0xBEA7), Some(School::Heal), Grade::Worn),
            healer: false,
            abandoned: Vec::new(),
            taught: Vec::new(),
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

    pub fn may_take(&self, owner: Owned) -> bool {
        match owner {
            Owned::Smith => self.armed,
            Owned::Church => self.lettered,
            Owned::Household => false,
            Owned::Place(group) => {
                self.abandoned.contains(&group)
                    || self.cults.iter().any(|c| c.group == group && c.joined)
            }
        }
    }

    pub fn note(&mut self, entry: impl Into<String>) {
        self.journal.push(entry.into());
    }

    /// Makes up a faith for a group of people. Returns its number.
    pub fn add_cult(&mut self, group: u32) -> usize {
        let who = self.pick(&["Children", "Brethren", "Widows", "Keepers", "Servants", "Lambs"]);
        let what = self.pick(&[
            "the Hollow Oak",
            "the Second Moon",
            "the Drowned Bell",
            "the Unlit Candle",
            "the Antlered Saint",
            "the Patient Worm",
            "the Last Harvest",
            "the Ninth Hour",
        ]);
        let belief = self.pick(&[
            "The world ended forty years ago. We are what it dreams while it cools.",
            "God made two books. The bishops kept the dull one.",
            "Everything that is buried comes up again. Wheat does. Why not us?",
            "There is a door in every tree, and we have been knocking for eleven years.",
            "Sleep is where we are from. This, here, is the falling.",
            "Whatever you feed becomes holy. We feed the fire, and it answers.",
        ]);
        let rule = self.pick(&[
            "So we eat nothing red.",
            "So we never say our mothers' names.",
            "So we walk backwards on Fridays. You get used to it.",
            "So we keep one of us awake, always.",
            "So we own nothing that can't be carried or burned.",
        ]);
        let origin = self.pick(&[
            "I was a tax collector. One night the coins began to speak, all at once, and they were ashamed.",
            "Lightning struck the stone while I hid behind it. When I could hear again, I could hear everything.",
            "I came here to hang myself. The branch refused. We talked until morning.",
            "Our village burned, and in the ashes lay a book without a mark on it. What would you have done?",
            "A stag looked at me for one whole day. I have been trying to deserve it since.",
        ]);
        let offering = [
            (Item::Mushroom, 3),
            (Item::Berries, 3),
            (Item::Flower, 4),
            (Item::Coin, 20),
            (Item::Bread, 2),
            (Item::Herb, 3),
        ][self.rng.index(6)];
        let grade = crate::places::book_grade(&mut self.rng);
        let book = Spell::roll(&mut self.rng, None, grade);
        self.cults.push(Cult {
            group,
            name: format!("the {who} of {what}"),
            creed: format!("{belief} {rule}"),
            origin: origin.into(),
            offering,
            book,
            joined: false,
            fanatic: self.rng.unit() < 0.67,
        });
        self.cults.len() - 1
    }

    /// Makes up a problem for a villager to have.
    pub fn add_quest(&mut self, giver: &str, giver_at: Vec3) -> usize {
        let number = self.quests.len();
        let lost = self.quests.iter().filter(|q| matches!(q.task, Task::Find(..))).count();
        let kind = self.rng.index(if lost < KEEPSAKES.len() { 5 } else { 3 });
        let (task, plea) = match kind {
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
                    (
                        Item::Produce(Crop::Turnip),
                        3,
                        5,
                        "Rot got into the cellar. If you can farm, I can pay. If you can't, learn.",
                    ),
                    (
                        Item::Produce(Crop::Wheat),
                        3,
                        5,
                        "There's no flour left and winter is honest about its plans.",
                    ),
                ][self.rng.index(8)];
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
                let item = Item::Keepsake(lost as u8);
                let place = self.wild_spot(giver_at);
                let near = describe_place(place);
                let plea = format!(
                    "I lost my {} {near}. I can't go back there. Don't ask me why.",
                    item.name()
                );
                (Task::Find(item, place), plea)
            }
        };
        let reward = match self.rng.index(5) {
            0 => (Item::IronIngot, 2),
            1 => (Item::Stew, 2),
            2 => (Item::found(&mut self.rng, 0.5), 1),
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

    /// Somewhere out in the woods, away from every building, in the land where
    /// somebody lives.
    pub fn wild_spot(&mut self, home: Vec3) -> Vec3 {
        let season = Season::at(home.xz());
        let [low, high] =
            season.map_or([Vec2::new(-145.0, -72.0), Vec2::new(60.0, 72.0)], Season::bounds);
        loop {
            let (x, z) = (self.rng.range(low.x, high.x), self.rng.range(low.y, high.y));
            let far = match season {
                Some(season) => {
                    let near = Vec2::new(x, z).distance(home.xz()) < 110.0;
                    let dry = terrain::height(x, z) > 0.9 && !terrain::on_ice(x, z);
                    near && dry && season.share(x, z) > 0.6 && terrain::crop(x, z).is_none()
                }
                None => Vec2::new(x, z).distance(terrain::START) > 16.0,
            };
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
            (
                "Ask the people hiding in the old chapel, north of the road, about the bandits"
                    .into(),
                Some(RUIN.ground()),
            )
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
        ("the old chapel", RUIN.center),
        ("the bandits' camp", CAMP.center),
        ("the village", VILLAGE.center),
        ("the city", CITY.center),
        ("the forest inn", terrain::INNS[0].center),
        ("the meadow inn", terrain::INNS[1].center),
        ("the first mill", terrain::MILLS[0].center),
        ("the orchard village", terrain::ORCHARD.center),
        ("the abbey", terrain::ABBEY.center),
        ("the market town", terrain::MARKET.center),
        ("the harbour", terrain::HARBOUR.center),
        ("the manor", terrain::MANOR.center),
        ("the hunters' village", terrain::HUNTERS.center),
        ("the miners' town", terrain::MINERS.center),
        ("the silver mine", terrain::MINE.center),
        ("the hospice", terrain::HOSPICE.center),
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
        "I was a ferryman on the Rhine",
        "I kept bees, if you can believe it",
        "I dug graves for a living",
        "I was some baron's heir, once",
        "I sang in ale-houses until my voice went",
        "I hunted wolves for the bounty",
        "I was a priest, and not a good one",
        "I walked to Santiago and back, for another man's sins",
    ]);
    let what = pick(&[
        "Then the river froze and stayed frozen",
        "Then I killed a man over a goat",
        "Then my village got sick, and I didn't",
        "Then the tithe came, twice in one year",
        "Then I fell in love with the wrong person's husband",
        "Then I woke up owing money to a duke",
        "Then I found something in the woods I won't describe",
        "Then two kings made war through our barley",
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
        assert!(step(&s, &bag).contains("chapel"));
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
