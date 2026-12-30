//! Conversations. Each person offers a list of things to say, and what you
//! pick can change the story, start a fight or win a friend.

use crate::{
    Screen,
    brew::Brew,
    craft::{Trade, Trades},
    interact::{Health, InteractSystems, Target},
    items::{Crop, Inventory, Item, ItemModels},
    magic::{Magic, Spell},
    npc::{CAMP_GANG, CITY, Mind, Npc, Role, Side},
    people::Character,
    player::{Controls, Notices, Panel, Player},
    story::{Cult, Fate, Stage, Story, Task},
    terrain::Rng,
    unique::Grade,
    world,
};
use bevy::prelude::*;

pub fn plugin(app: &mut App) {
    app.init_resource::<Talk>().add_systems(
        Update,
        (choose, start).chain().after(InteractSystems).run_if(in_state(Screen::Playing)),
    );
}

/// The conversation going on, if any.
#[derive(Resource, Default)]
pub struct Talk(pub Option<Conversation>);

pub struct Conversation {
    pub npc: Entity,
    pub name: String,
    pub line: String,
    pub options: Vec<(String, Choice)>,
    pub selected: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    Bye,
    /// Back to the main list of topics.
    Back,
    Life,
    Rumour,
    Work,
    AcceptWork,
    HandIn,
    Wares,
    Buy(Item),
    Selling,
    Sell(Item),
    Heal,
    Invite,
    Part,
    Gift(Item),
    Threaten,
    // The main story
    Plot,
    AcceptPlot,
    ReturnRelic,
    KeepRelic,
    AskCamp,
    Demand,
    PayChief,
    UseSecret,
    JoinGang,
    // Help for someone who has nothing
    AskArms,
    AskBooks,
    AskHeal,
    /// Learning a trade.
    Learn(Trade),
    // The faiths in the woods
    Creed,
    AskBook,
    Offering,
    // The king
    AskGuards,
    AskHonour,
    // Chance meetings
    Pay,
    Refuse,
    Scare,
    Tend,
    Duel,
    HandOver,
}

/// Things a conversation makes happen in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    /// This person and their companions turn on the player.
    Attack,
    /// They all leave.
    Depart,
    /// An ambush springs around the player.
    Ambush,
    Place(Item, Vec3),
    /// Two of the king's guards go along with the player.
    Escort,
    Teach(Trade),
    Learn(Spell),
}

/// Everything a conversation can read and change.
pub struct Scene<'a> {
    pub npc: &'a mut Npc,
    pub health: &'a mut Health,
    pub story: &'a mut Story,
    pub bag: &'a mut Inventory,
    pub effects: Vec<Effect>,
    pub notices: Vec<String>,
}

type Options = Vec<(String, Choice)>;

/// What happens after a choice.
pub enum Next {
    Menu(String),
    Offer(String, Options),
    End(String),
}

const RUMOURS: [&str; 25] = [
    "There's a graveyard in the woods that nobody dug. The ones in it don't stay in it.",
    "Fire for the living, holy words for the dead. Poison does nothing to a corpse. I asked a corpse.",
    "Some people out there pray around stones. Bring them what they want and they'll lend you a book.",
    "Found a chest under a fern once. Went back with a cart. Different woods, I swear.",
    "Break some ground with a hoe, sow it, sleep a night. Nobody ever robbed a turnip field.",
    "They say the old chapel is never empty for long. This time it's people. Usually.",
    "A pedlar was here with a two-headed calf. Both heads hated him.",
    "Don't pick mushrooms where the trees have died. Or do, and tell me what you see.",
    "The bandits let you walk right into their camp, if you keep your weapon down.",
    "There's iron in the hills, orange as rust. You'll want a pickaxe.",
    "Follow the road east, past the mills, and you'll see the castle. You can't miss it. It won't let you.",
    "The priest has three books that aren't about God. He says anyone may read them. Hardly anyone can.",
    "The miller's thumb weighs a pound. You'll see it when he weighs your flour.",
    "Nobody lives in the empty houses by the road. Ask yourself who told you that.",
    "My cousin beat a duelist on the road and won his boots. They didn't fit.",
    "Someone lying hurt by the road might be hurt. Might be waiting.",
    "Bring the smith's forge some ore and wood, and you can beat out your own blade.",
    "Travellers get lonely. Feed one and you might be stuck with a friend.",
    "There's a boat at the end of the jetty. Take it, if you like. Whoever owned it took it to the island once.",
    "On a clear day you can see the island in the west. On a clear night you can see fires on it.",
    "Pirates bury their gold on that island. They bury their captains too, but those get up again.",
    "Stand still, and a deer will walk right up to you. Breathe, and it's in the next county.",
    "If you hear wolves, that's fine. It's when you stop hearing them.",
    "Some duke's lion got out on the way to the city. The duke says it was a gift. He won't say to whom.",
    "Last winter a tree fell on the tax collector. Nobody has asked which of us cut it.",
];

/// What someone has for sale, different for everyone who sells.
pub fn stock(role: Role, group: u32, rng: &mut Rng) -> Vec<Item> {
    let books = |rng: &mut Rng, count: usize, luck: f32| -> Vec<Item> {
        let grades = (0..count).map(|_| Grade::roll(rng, luck)).collect::<Vec<_>>();
        grades.into_iter().map(|grade| Item::Book(Spell::roll(rng, None, grade))).collect()
    };
    let common: &[Item] = match role {
        Role::Smith => &[
            Item::Dagger,
            Item::IronSword,
            Item::Longsword,
            Item::MorningStar,
            Item::Spear,
            Item::Gambeson,
            Item::IronHelm,
            Item::MailHauberk,
        ],
        Role::Builder => {
            &[Item::Axe, Item::IronPickaxe, Item::Hoe, Item::Wood, Item::Stone, Item::IronIngot]
        }
        Role::Miller => &[
            Item::Seeds(Crop::Wheat),
            Item::Seeds(Crop::Turnip),
            Item::Seeds(Crop::Cabbage),
            Item::Hoe,
            Item::Bread,
        ],
        Role::Innkeeper => {
            &[Item::Bread, Item::Apple, Item::Stew, Item::Bandage, Item::Potion(Brew::Healing)]
        }
        Role::Peddler => {
            &[Item::Potion(Brew::Healing), Item::Bandage, Item::Stew, Item::Arrow, Item::Quarrel]
        }
        Role::Merchant => &[Item::Bow, Item::Crossbow, Item::Arrow, Item::Quarrel, Item::Bandage],
        Role::Magician => {
            let mut wares = books(rng, 4, 0.6);
            // The innkeeper has the other one. Nobody can offer more than nine things.
            wares.extend(Brew::ALL[1..].iter().map(|&brew| Item::Potion(brew)));
            return wares;
        }
        _ => return vec![],
    };
    let mut wares = common.to_vec();
    match role {
        Role::Merchant => {
            let luck = if group == CITY { 0.7 } else { 0.3 };
            wares.extend((0..2).map(|_| Item::found(rng, luck)));
            wares.extend(books(rng, 1, luck));
        }
        Role::Peddler => wares.extend((0..3).map(|_| Item::found(rng, 0.5))),
        _ => {}
    }
    wares
}

fn option(text: impl Into<String>, choice: Choice) -> (String, Choice) {
    (text.into(), choice)
}

impl Scene<'_> {
    fn coins(&self) -> u32 {
        self.bag.count(Item::Coin)
    }

    fn food(&self) -> Option<Item> {
        [Item::Berries, Item::Apple, Item::Mushroom, Item::Bread, Item::Stew]
            .into_iter()
            .find(|&item| self.bag.count(item) > 0)
    }

    fn menace(&self) -> f32 {
        self.bag.weapon().damage / 60.0
    }

    fn wares(&self) -> Vec<Item> {
        self.npc.stock.clone()
    }

    fn cult(&self) -> Option<usize> {
        self.story.cults.iter().position(|cult| cult.group == self.npc.group)
    }

    /// The trade they could teach.
    fn trade(&self) -> Option<Trade> {
        let trade = match self.npc.role {
            Role::Smith => Trade::Smithing,
            Role::Miller => Trade::Farming,
            Role::Builder => Trade::Woodcutting,
            _ => return None,
        };
        (!self.story.taught.contains(&trade)).then_some(trade)
    }

    /// The first thing they say.
    pub fn greeting(&mut self) -> String {
        let (me, village) = (self.story.player.clone(), self.story.village.clone());
        let again = std::mem::replace(&mut self.npc.talked, true);
        if self.npc.side == Side::Friend {
            return self
                .story
                .pick(&[
                    "Still alive, the both of us. Where to?",
                    "My feet hurt. Lead on.",
                    "I was just thinking we don't rob enough people. That's a joke.",
                    "You snore, you know. It keeps the wolves off.",
                ])
                .into();
        }
        if self.npc.side == Side::Village && self.story.crimes > 0 {
            return "I know what you did. Say what you want and go.".into();
        }
        match self.npc.role {
            Role::Elder if self.story.relic_returned => {
                format!("{me}. There's always a place at the fire for you here.")
            }
            Role::Elder if !self.story.met_elder => format!(
                "So you're {me}. Word travels faster than people do. I'm {}, and {village} is my burden. We've been robbed.",
                self.npc.name
            ),
            Role::Elder => "Any news? No. I can see it in your face.".into(),
            Role::Smith => "Mind the sparks. Forge is free to use, if you clean up after. Nobody ever does.".into(),
            Role::Innkeeper => "Come in, come in. Finest inn on this road. The other one says so too. Sit anywhere that holds you.".into(),
            Role::Priest => "God keep you. Wipe your feet. The books on the altar bite, but only the proud.".into(),
            Role::Miller => "Speak up! Thirty years beside the stones. I hear with my knees now.".into(),
            Role::Merchant => "Cloth from Flanders, steel from Cologne, books from God knows where. Look, friend, look.".into(),
            Role::Builder => self.story.pick(&[
                "Mind your head. That beam isn't up yet. It's thinking about it.",
                "Wood, stone, patience. I sell two of those.",
                "Everything here leans. I call it style.",
            ]).into(),
            Role::Magician => self.story.pick(&[
                "Don't touch the small book. It has only just fallen asleep.",
                "Ah. The stars said a visitor. They also said taller.",
                "I was a scholar in Toledo, until I read the wrong shelf. Look around.",
            ]).into(),
            Role::Noble => self.story.pick(&[
                "You may approach. Not that close. There.",
                "Are you the one who fixes things? You look as if things have been fixed on you.",
                "My family has owned this street for two hundred years. I have never once enjoyed it.",
            ]).into(),
            Role::Prophet => match self.cult() {
                Some(i) if self.story.cults[i].joined => format!("Welcome back, {me}. The stones asked after you."),
                Some(i) => format!("Be still, and be welcome. We are {}.", self.story.cults[i].name),
                None => "Be still, and be welcome.".into(),
            },
            Role::Cultist => self.story.pick(&[
                "Speak to the one by the altar. I'm counting my breaths.",
                "You hear it too, don't you? No? Give it time.",
                "Please don't step over the ash.",
            ]).into(),
            // Nobody gets as far as this with them.
            Role::Zombie | Role::Strange | Role::Skeleton | Role::Pirate | Role::Captain | Role::Beast(_) => {
                "Hhhhh.".into()
            }
            Role::Townsfolk => self.story.pick(&[
                "Mind the gutter. And the windows. Mostly the windows.",
                "You came through the forest? Alone? And you still have your boots?",
                "The king's walls keep us safe. The king's taxes keep us thin.",
                "Fresh from the country. I can smell it. No, I like it.",
            ]).into(),
            Role::King if self.story.knighted => format!("Our knight returns. Rise, {me}. The floor is cold, I know. I have knelt on it."),
            Role::King => format!(
                "You stand before {}, by the grace of God lord of {} and of the road you came by. You may speak. Briefly.",
                self.story.king, self.story.city
            ),
            Role::Guard => self.story.pick(&[
                "Keep that weapon low and we'll get along.",
                "Quiet today. I hate it when it's quiet.",
                "I used to be able to run up that hill. Now I guard the bottom of it.",
            ]).into(),
            Role::Villager if again => "You again. Well, better you than some.".into(),
            Role::Villager => self.story.pick(&[
                "New face. We don't get many that stay attached.",
                "If you're selling, no. If you're buying, also no. If you're helping, maybe.",
                "Careful where you step. That was a goat.",
                "You smell like the woods. That's not an insult. Mostly.",
            ]).into(),
            Role::Chief if self.story.fate == Fate::Joined => format!("{me}. Eat, drink, stay out of my tent."),
            Role::Chief => format!(
                "You walked in here on your own two feet, so you're brave or simple. I'm {}. Talk.",
                self.npc.name
            ),
            Role::Bandit if self.story.fate == Fate::Joined => "Boss says you're one of us. Boss says a lot of things.".into(),
            Role::Bandit => self.story.pick(&[
                "Boss is by the big tent. Hands where I can see them.",
                "Touch the chest and lose the hand. House rule.",
                "Lost, are you? Get more lost.",
            ]).into(),
            Role::RunawayLeader if again => format!("{me}. Keep your voice down."),
            Role::RunawayLeader => format!("Stop there. We've nothing worth taking. {}.", self.story.plight),
            Role::Runaway => format!("Talk to {}. I'm not supposed to say anything.", self.story.runaway),
            Role::Robber(demand) => self.story.pick(&[
                "Evening. This is a toll road, as of now.",
                "Don't run. We hate running, and you'd hate what comes after.",
                "Nothing personal. We've got a boss, and the boss has got expenses.",
            ]).to_string() + &format!(" {demand} coins, and you keep your teeth."),
            Role::Traveller if again => "Our paths cross again.".into(),
            Role::Traveller => self.story.pick(&[
                "Ho there! A person! I'd started talking to the trees, and they'd started answering.",
                "Share the road a moment? I've been walking alone since the moon was new.",
                "You've an honest face. Or a good mask. Either way, sit with me.",
            ]).into(),
            Role::Wounded { .. } => "Please. Something to eat, a bandage, anything. I can't feel my leg.".into(),
            Role::Fugitive { .. } => "You killed them. You actually killed them. I thought I was dead.".into(),
            Role::Peddler => "Needful things! Sharp things! Things of uncertain origin! Have a look.".into(),
            Role::Duelist(stake) => format!(
                "You carry that like you know how to use it. {stake} coins says you don't. First to yield. What do you say?"
            ),
        }
    }

    /// What the player can say at this point.
    pub fn options(&self) -> Options {
        use Choice::*;
        let mut o = Vec::new();
        let story = &self.story;
        let has_relic = self.bag.count(story.relic) > 0;
        let relic = story.relic.name();
        match self.npc.role {
            Role::Robber(demand) => {
                if self.coins() >= demand {
                    o.push(option(format!("Pay {demand} coins"), Pay));
                }
                o.push(option("Look at me. Do you really want to do this? [Threaten]", Scare));
                o.push(option("Come and take it.", Refuse));
                return o;
            }
            Role::Wounded { .. } => {
                if self.bag.count(Item::Bandage) > 0 {
                    o.push(option("Bandage the wound", Tend));
                }
                if let Some(food) = self.food() {
                    o.push(option(format!("Give {}", food.name()), Gift(food)));
                }
                o.push(option("Empty your pockets. [Rob]", Threaten));
                o.push(option("I can't help you.", Bye));
                return o;
            }
            Role::Duelist(_) => {
                o.push(option("Draw. [Fight until someone yields]", Duel));
                o.push(option("What's your story?", Life));
                o.push(option("Not today.", Bye));
                return o;
            }
            Role::Fugitive { .. } => {
                o.push(option("Why were they after you?", Life));
                o.push(option("Come with me. It's safer. [Invite]", Invite));
                o.push(option("You owe me. Hand it over. [Threaten]", HandOver));
                o.push(option("Go. Get far away.", Part));
                return o;
            }
            Role::Elder => {
                if has_relic {
                    o.push(option(
                        format!("I have the {relic}. It's yours. [Return it]"),
                        ReturnRelic,
                    ));
                    o.push(option(format!("I have the {relic}. I'm keeping it."), KeepRelic));
                } else if !story.met_elder {
                    o.push(option("Robbed of what?", Plot));
                } else if story.ending.is_none() {
                    o.push(option("Tell me again about the bandits.", Plot));
                }
            }
            Role::Chief if story.fate == Fate::AtLarge => {
                if story.met_elder {
                    o.push(option(format!("Give me the {relic} and nobody bleeds."), Demand));
                }
                if self.coins() >= 80 {
                    o.push(option("80 coins, and you all leave this forest. [Pay]", PayChief));
                }
                if story.secret_known {
                    o.push(option(
                        "I know your secret. Shall I tell them all? [Blackmail]",
                        UseSecret,
                    ));
                }
                o.push(option(
                    "I'm tired of being on the wrong end of this. Let me join you.",
                    JoinGang,
                ));
            }
            Role::RunawayLeader => {
                if !story.knows_camp || !story.secret_known {
                    o.push(option("What do you know about the bandits?", AskCamp));
                }
            }
            Role::Smith if !story.armed => {
                o.push(option("I've nothing. Not even a knife.", AskArms));
            }
            Role::Priest => {
                if !story.healer {
                    o.push(option("Teach me to heal.", AskHeal));
                }
                if !story.lettered {
                    o.push(option("What do the books say?", AskBooks));
                }
            }
            Role::Prophet => {
                if let Some(cult) = self.cult().map(|i| &story.cults[i]) {
                    o.push(option("What do you believe?", Creed));
                    if !cult.joined {
                        o.push(option("What is in that book?", AskBook));
                    }
                }
            }
            Role::King => {
                if story.met_elder && !story.backed && story.fate == Fate::AtLarge {
                    let village = &story.village;
                    o.push(option(format!("Bandits robbed {village}. Lend me men."), AskGuards));
                }
                if story.relic_returned && !story.knighted {
                    o.push(option("I have served your people. I ask to be a knight.", AskHonour));
                }
            }
            _ => {}
        }
        if let Some(quest) = self.npc.quest.map(|i| &story.quests[i]) {
            match quest.stage {
                Stage::Offered => {
                    o.push(option("You look like you need help with something.", Work))
                }
                Stage::Active if quest.ready(self.bag) => o.push(option("It's done.", HandIn)),
                Stage::Active => o.push(option("What did you need, again?", Work)),
                _ => {}
            }
        }
        if let Some(trade) = self.trade() {
            let work = format!("{trade:?}").to_lowercase();
            o.push(option(format!("Teach me {work}."), Learn(trade)));
        }
        if !self.wares().is_empty() {
            o.push(option("Show me what you're selling.", Wares));
            o.push(option("I've got things to sell.", Selling));
        }
        if self.npc.role == Role::Innkeeper && self.coins() >= 5 {
            o.push(option("A bed for the night. [5 coins, heals you fully]", Heal));
        }
        match self.npc.side {
            Side::Friend => {
                if let Some(food) = self.food() {
                    o.push(option(format!("Eat something. [Give {}]", food.name()), Gift(food)));
                }
                o.push(option("This is where we part.", Part));
            }
            Side::Neutral => {
                o.push(option("Travel with me. [Invite]", Invite));
                if let Some(food) = self.food() {
                    o.push(option(format!("Share some food. [Give {}]", food.name()), Gift(food)));
                }
            }
            _ => {}
        }
        o.push(option("Who are you?", Life));
        if self.npc.side != Side::Bandit {
            o.push(option("Heard anything interesting?", Rumour));
        }
        if !matches!(self.npc.role, Role::Chief | Role::Bandit) && self.npc.side != Side::Friend {
            o.push(option("Your coin or your life. [Threaten]", Threaten));
        }
        // Leave room for the farewell within nine number keys.
        o.truncate(8);
        o.push(option("Farewell.", Bye));
        o
    }

    fn shop(&self) -> Options {
        let mut o: Options = self
            .wares()
            .into_iter()
            .map(|item| {
                let lot = item.lot();
                let name = if lot > 1 { item.many(lot) } else { item.name() };
                let about = match item {
                    Item::Unique(_) | Item::Book(_) => format!(" [{}]", item.about()),
                    _ => String::new(),
                };
                let price = item.price() * lot;
                option(format!("{name}{about} - {price} coins"), Choice::Buy(item))
            })
            .collect();
        o.push(option("That's all.", Choice::Back));
        o
    }

    fn sellable(&self) -> Options {
        let mut things: Vec<(Item, u32)> = self
            .bag
            .iter()
            .filter(|&(item, _)| item.price() > 0 && !self.bag.using(item))
            .collect();
        // The best first. The rest move up as those are sold.
        things.sort_by_key(|&(item, _)| std::cmp::Reverse(item.price()));
        let mut o: Options = things
            .into_iter()
            .take(8)
            .map(|(item, count)| {
                let price = (item.price() / 2).max(1);
                option(format!("{} ({count}) - {price} each", item.name()), Choice::Sell(item))
            })
            .collect();
        o.push(option("That's all.", Choice::Back));
        o
    }

    fn pay_reward(&mut self, item: Item, count: u32) {
        self.bag.add(item, count);
        self.notices.push(format!("+{}", item.many(count)));
    }

    fn befriend(&mut self) {
        self.npc.side = Side::Friend;
        self.npc.mind = Mind::Follow;
        self.npc.brave = true;
        self.story.friends += 1;
        let name = self.npc.name.clone();
        self.story.note(format!("{name} is travelling with me now."));
        self.notices.push(format!("{name} joins you"));
    }

    fn end_gang(&mut self, fate: Fate) {
        self.story.fate = fate;
        self.story.knows_camp = true;
    }

    pub fn respond(&mut self, choice: Choice) -> Next {
        use Choice::*;
        use Next::*;
        let relic = self.story.relic.name();
        let chief = self.story.chief.clone();
        let village = self.story.village.clone();
        let me = self.story.player.clone();
        match choice {
            Bye => {
                if self.npc.mind == Mind::Approach {
                    self.npc.mind = Mind::Leave;
                }
                End(String::new())
            }
            Back => Menu("Anything else?".into()),
            Life => {
                let origin = self.cult().map(|i| self.story.cults[i].origin.clone());
                let line = match self.npc.role {
                    Role::Prophet if origin.is_some() => origin.unwrap(),
                    Role::Noble => self.story.pick(&[
                        "I was born in the room above that gate. I expect to die in it. In between, I sign things.",
                        "My brother got the castle, my sister got the abbey, and I got the debts. They are very old debts. We're proud of them.",
                        "I went on crusade. I came back. People ask about the first part.",
                    ]).into(),
                    Role::Magician => self.story.pick(&[
                        "I learned to read at six and to regret it at seven. The books have kept me company since. Not good company.",
                        "Paris threw me out, then Bologna, then a well in Swabia. The well had the best library.",
                        "I made a candle once that burned backwards. I'm two years younger than I should be.",
                    ]).into(),
                    Role::Elder => format!("I've buried two husbands and one well. {village} is what's left, and I'm stubborn about it."),
                    Role::King => "I was nine when they put the crown on me. It fell over my eyes. I have been pushing it back up ever since.".into(),
                    Role::Priest => "I copied books for twenty years. One day I read what I was copying. So they sent me here.".into(),
                    Role::Chief => "I'm the one who eats last and sleeps least. People call that being in charge.".into(),
                    Role::RunawayLeader => format!("{}. That's all of it.", self.story.plight),
                    Role::Fugitive { thief: true } => "I may have borrowed their purse. While they slept. All right, I robbed them. They robbed it first!".into(),
                    Role::Fugitive { thief: false } => "I saw their faces, down by the ford, with the ferryman's body. That's all it takes.".into(),
                    _ => self.npc.life.clone(),
                };
                self.npc.opinion += 5;
                Menu(line)
            }
            Rumour => Menu(self.story.pick(&RUMOURS).into()),
            Work => {
                let quest = &self.story.quests[self.npc.quest.unwrap()];
                let (item, count) = quest.reward;
                let what = match quest.task {
                    Task::Fetch(item, count) => format!("Bring me {}.", item.many(count)),
                    Task::Slay(count, _) => format!("Kill {count} of the bandits."),
                    Task::Find(..) => "Find it for me.".into(),
                };
                let line = format!("{} {what} I can give you {}.", quest.plea, item.many(count));
                if quest.stage == Stage::Active {
                    return Menu(line);
                }
                Offer(
                    line,
                    vec![option("I'll do it.", AcceptWork), option("Find someone else.", Back)],
                )
            }
            AcceptWork => {
                let quest = &mut self.story.quests[self.npc.quest.unwrap()];
                quest.stage = Stage::Active;
                if let Task::Find(item, at) = quest.task {
                    self.effects.push(Effect::Place(item, at));
                }
                let note = format!("{} asked for my help.", quest.giver);
                self.story.note(note);
                self.notices.push("New quest. J shows your journal".into());
                Menu("You will? Hm. I'd got used to people saying no.".into())
            }
            HandIn => {
                let i = self.npc.quest.unwrap();
                let quest = &mut self.story.quests[i];
                match quest.task {
                    Task::Fetch(item, count) => drop(self.bag.take(item, count)),
                    Task::Find(item, _) => drop(self.bag.take(item, 1)),
                    Task::Slay(..) => {}
                }
                quest.stage = Stage::Done;
                let (item, count) = quest.reward;
                self.npc.opinion += 40;
                let name = self.npc.name.clone();
                self.story.note(format!("I helped {name}, and was paid for it."));
                self.pay_reward(item, count);
                Menu(self.story.pick(&[
                    "You did it. I owe you more than this, but this is what I have.",
                    "I won't cry. Take the payment before I do.",
                    "Remind me never to say a bad word about strangers. Until the next one.",
                ]).into())
            }
            Wares => Offer("Look all you like. Touch, and you've bought it.".into(), self.shop()),
            Buy(item) => {
                if self.bag.take(Item::Coin, item.price() * item.lot()) {
                    self.pay_reward(item, item.lot());
                    if matches!(item, Item::Unique(_) | Item::Book(_)) {
                        self.npc.stock.retain(|&other| other != item);
                    }
                    Offer("Pleasure.".into(), self.shop())
                } else {
                    Offer("With what coin?".into(), self.shop())
                }
            }
            Selling => Offer("Let's see it, then.".into(), self.sellable()),
            Sell(item) => {
                if self.bag.take(item, 1) {
                    self.pay_reward(Item::Coin, (item.price() / 2).max(1));
                }
                Offer("I've bought worse.".into(), self.sellable())
            }
            // The caller heals the player.
            Heal => {
                self.bag.take(Item::Coin, 5);
                Menu("You slept like the dead. I did check.".into())
            }
            Gift(food) => {
                self.bag.take(food, 1);
                self.health.heal(food.healing().unwrap_or(0.0) * 2.0);
                self.npc.opinion += 30;
                if let Role::Wounded { bait } = self.npc.role {
                    return self.tended(bait);
                }
                Menu("That's kind. I'd forgotten what that looks like.".into())
            }
            Tend => {
                self.bag.take(Item::Bandage, 1);
                self.npc.opinion += 50;
                let Role::Wounded { bait } = self.npc.role else { return End(String::new()) };
                self.tended(bait)
            }
            Invite => {
                let odds = 0.4 + self.npc.opinion as f32 / 60.0;
                let saved = matches!(self.npc.role, Role::Fugitive { .. });
                if self.npc.role == Role::RunawayLeader || self.npc.role == Role::Runaway {
                    Menu("And leave the others? No.".into())
                } else if self.story.friends >= 3 {
                    Menu("You've company enough already. I don't like crowds.".into())
                } else if saved || self.story.chance(odds) {
                    self.befriend();
                    End("Why not? I've had worse ideas, and followed worse people.".into())
                } else {
                    self.npc.opinion -= 5;
                    Menu("I hardly know you. Ask me again when I do.".into())
                }
            }
            Part => {
                if self.npc.side == Side::Friend {
                    self.story.friends = self.story.friends.saturating_sub(1);
                }
                self.npc.side = Side::Neutral;
                self.npc.mind = Mind::Leave;
                End("Go well. I'll tell people about you. The good parts.".into())
            }
            Threaten | HandOver => {
                if self.npc.side == Side::Village {
                    self.story.crimes += 1;
                }
                self.npc.opinion -= 50;
                if self.npc.brave && !self.story.chance(self.menace()) {
                    self.effects.push(Effect::Attack);
                    return End("Wrong person. Wrong day.".into());
                }
                let coins = 3 + self.story.rng.index(15) as u32;
                self.pay_reward(Item::Coin, coins);
                self.npc.mind = Mind::Flee(15.0);
                if let Role::Wounded { bait: true } = self.npc.role {
                    self.effects.push(Effect::Ambush);
                    return End("Take it! Take it, you... BOYS! NOW!".into());
                }
                End("Take it! Just take it!".into())
            }

            Plot => {
                let line = format!(
                    "{chief}'s people came in the night and took the {relic}. It's older than the village. {chief} {}. Without it, families will start leaving. They have already.",
                    self.story.grudge
                );
                if self.story.met_elder {
                    return Menu(
                        line + " There are people hiding in the old chapel, north of the forest road. They'll know where the camp is.",
                    );
                }
                Offer(
                    line,
                    vec![
                        option("I'll get it back.", AcceptPlot),
                        option("What's in it for me?", AcceptPlot),
                        option("Not my problem.", Back),
                    ],
                )
            }
            AcceptPlot => {
                self.story.met_elder = true;
                self.story.note(format!("{chief} stole the {relic} from {village}. The people in the old ruin may know where to find the camp."));
                self.notices.push("New objective".into());
                Menu("There are people hiding in the old chapel, a ruin north of the forest road. They came from the bandits' side of the woods. Start there. And bring it back however you like. I won't ask.".into())
            }
            ReturnRelic => {
                self.bag.take(self.story.relic, 1);
                self.story.relic_returned = true;
                self.npc.opinion += 100;
                let how = match self.story.fate {
                    Fate::Dead => {
                        format!("{chief} is dead, and the village sleeps with its doors open.")
                    }
                    Fate::Gone => format!("{chief} is gone, and hardly any blood was spilled."),
                    Fate::Joined => format!("Nobody asks how a friend of {chief} came by it."),
                    Fate::AtLarge => format!("{chief} is still out there, and knows my name."),
                };
                self.story.finish(format!("I brought the {relic} back to {village}. {how}"));
                self.pay_reward(Item::Coin, 120);
                self.notices.push("The main story is over. Your own goes on".into());
                Menu(format!(
                    "Let me hold it. Yes. Yes, that's the weight of it. {me}, there are children here who'll be named after you. Sorry in advance."
                ))
            }
            KeepRelic => {
                self.story.crimes += 3;
                self.story.finish(format!(
                    "I kept the {relic}. {village} can find something else to pray to."
                ));
                End("Then you're worse than they were. They never pretended. Guards!".into())
            }
            AskCamp => {
                let trust = self.npc.opinion >= 30;
                if !self.story.knows_camp {
                    self.story.knows_camp = true;
                    self.story.note(format!("The bandits camp in the woods south of the road. {} knows more, but doesn't trust me yet.", self.npc.name));
                    self.notices.push("The camp is marked".into());
                    if !trust {
                        return Menu("Their camp is due south, across the road, behind stakes. They'll let you in if you don't swing at anyone. There's more I could say, but not to a stranger. Not on an empty stomach.".into());
                    }
                }
                if trust {
                    self.story.secret_known = true;
                    let secret = self.story.secret;
                    self.story.note(format!(
                        "I know something about {chief}: they say {chief} {secret}."
                    ));
                    Menu(format!(
                        "Listen, then. {chief} {secret}. If the others knew, it would all be over. Use it well."
                    ))
                } else {
                    Menu(
                        "I've told you where. The rest I keep for friends. Friends bring food."
                            .into(),
                    )
                }
            }

            Demand => {
                let odds = self.menace() * 0.45 + self.story.kills as f32 * 0.03;
                if self.story.chance(odds) {
                    self.end_gang(Fate::Gone);
                    self.pay_reward(self.story.relic, 1);
                    self.effects.push(Effect::Depart);
                    self.story
                        .note(format!("{chief} looked me in the eye, and gave up the {relic}."));
                    End("You mean it, don't you? Damn. I'm too old for people who mean it. Here. We're done with this forest.".into())
                } else {
                    self.effects.push(Effect::Attack);
                    End("Then somebody bleeds.".into())
                }
            }
            PayChief => {
                self.bag.take(Item::Coin, 80);
                self.end_gang(Fate::Gone);
                self.pay_reward(self.story.relic, 1);
                self.effects.push(Effect::Depart);
                self.story.note(format!("I paid {chief} to leave. It was only money."));
                End("Eighty? For that ugly thing? Pack up! We're going somewhere warm.".into())
            }
            UseSecret => {
                self.end_gang(Fate::Gone);
                self.pay_reward(self.story.relic, 1);
                self.effects.push(Effect::Depart);
                self.story.note(format!(
                    "I told {chief} what I knew. I have never seen a face change so fast."
                ));
                End("Quiet. Quiet! Who told you... it doesn't matter. Take the thing and go. We'll be gone by dark. You never say it. Ever.".into())
            }
            JoinGang => {
                self.end_gang(Fate::Joined);
                self.story.crimes += 3;
                self.story.finish(format!(
                    "I joined {chief}'s gang. {village} has shut its gates to me."
                ));
                self.pay_reward(Item::Coin, 30);
                self.notices
                    .push("You ride with the bandits now. The village is your enemy".into());
                Menu("Ha! I like you. Fine. Here's your first share. The village will hear about it by morning, so don't go back for your washing.".into())
            }

            Pay => {
                let Role::Robber(demand) = self.npc.role else { return End(String::new()) };
                self.bag.take(Item::Coin, demand);
                self.effects.push(Effect::Depart);
                self.story.note(format!("{} robbed me on the road.", self.npc.name));
                End("Smart. You'd be amazed how few are.".into())
            }
            Refuse => {
                self.effects.push(Effect::Attack);
                End("That's what the last one said.".into())
            }
            Scare => {
                let odds = 0.15 + self.menace() + self.story.friends as f32 * 0.2;
                if self.story.chance(odds) {
                    self.effects.push(Effect::Depart);
                    self.story.note(format!("I stared down {} on the road.", self.npc.name));
                    End("...You know what, there's another road. Lads, let's try the other road."
                        .into())
                } else {
                    self.effects.push(Effect::Attack);
                    End("Yes. Yes, I do.".into())
                }
            }
            AskArms => {
                self.story.armed = true;
                self.npc.opinion += 10;
                self.story
                    .note("The smith let me take arms off the rack, and armour off the stand.");
                self.notices.push("You may take the arms and armour in the smithy".into());
                Menu("Look at you. Take what's on the rack, and the gambeson and helm off the stand. They were my brother's. He's past needing them. Pay me by not dying where I can see it.".into())
            }
            AskBooks => {
                self.story.lettered = true;
                self.npc.opinion += 10;
                self.story
                    .note("The priest lets me read the books in the church. They teach magic.");
                self.notices.push("You may take the books in the church".into());
                Menu("Fire, poison, light, and how to close a wound. A monk wrote them, and then the bishop burned the monk, which I call ungrateful. Take them. Read slowly. The words do the rest, whoever you are.".into())
            }
            AskHeal => {
                self.story.healer = true;
                self.npc.opinion += 10;
                self.effects.push(Effect::Learn(self.story.heal));
                self.story
                    .note("The priest taught me to close wounds. It took less time than a sermon.");
                Menu("Give me your hand. Now think of someone who sat up with you when you were ill. There. That's all it is. The Latin is for the bishop.".into())
            }
            Learn(trade) => {
                self.story.taught.push(trade);
                self.npc.opinion += 10;
                self.effects.push(Effect::Teach(trade));
                let (line, gifts): (&str, &[(Item, u32)]) = match trade {
                    Trade::Smithing => (
                        "Then watch. Ore and wood in the forge, ingots on the anvil, and hit where it's yellow, not where it's red. Take two ingots. Ruin those first.",
                        &[(Item::IronIngot, 2)],
                    ),
                    Trade::Farming => (
                        "WHAT? Oh, farming! Break the turf with a hoe, one seed to a bed, and wait. That's the whole secret. The waiting. Take these.",
                        &[
                            (Item::Hoe, 1),
                            (Item::Seeds(Crop::Wheat), 4),
                            (Item::Seeds(Crop::Turnip), 4),
                        ],
                    ),
                    _ => (
                        "Low cuts, and stand where the tree isn't going. I've known three men who stood where it was going. Here's an axe.",
                        &[(Item::Axe, 1)],
                    ),
                };
                for &(item, count) in gifts {
                    self.pay_reward(item, count);
                }
                self.story.note(format!(
                    "{} taught me about {}.",
                    self.npc.name,
                    format!("{trade:?}").to_lowercase()
                ));
                Menu(line.into())
            }
            Creed => {
                let line = self.cult().map(|i| self.story.cults[i].creed.clone());
                self.npc.opinion += 5;
                Menu(line.unwrap_or_default())
            }
            AskBook => {
                let Some(i) = self.cult() else { return Menu(String::new()) };
                let Cult { book, offering: (item, count), .. } = self.story.cults[i].clone();
                let what = item.many(count);
                let line = format!(
                    "\"{}\". It isn't for selling, and it isn't for stealing. Lay {what} before the fire, and you may take it, and read it, as one of us.",
                    book.name()
                );
                let mut options = vec![];
                if self.bag.count(item) >= count {
                    options.push(option(format!("Lay down {what}"), Offering));
                }
                options.push(option("I'll think about it.", Back));
                Offer(line, options)
            }
            Offering => {
                let Some(i) = self.cult() else { return Menu(String::new()) };
                let (item, count) = self.story.cults[i].offering;
                if !self.bag.take(item, count) {
                    return Menu("Empty hands. The fire doesn't mind, but I do.".into());
                }
                self.story.cults[i].joined = true;
                self.npc.opinion += 50;
                let name = self.story.cults[i].name.clone();
                self.story
                    .note(format!("I made an offering, and now {name} call me one of theirs."));
                self.notices.push("You may take the book on the altar".into());
                Menu(
                    "It is taken. So are you. The book is on the altar. If it hums, hum back."
                        .into(),
                )
            }
            AskGuards => {
                self.story.backed = true;
                self.effects.push(Effect::Escort);
                self.story.note(format!(
                    "{} heard me out, and lent me two guards against {chief}.",
                    self.story.king
                ));
                End("On my road? In my forest? Take two of my guard. Bring them back, or bring me a very good story.".into())
            }
            AskHonour => {
                self.story.knighted = true;
                self.pay_reward(Item::MailHauberk, 1);
                self.pay_reward(Item::Coin, 100);
                let king = self.story.king.clone();
                self.story.note(format!("I knelt before {king}, and got up a knight."));
                Menu(format!(
                    "Kneel. In the name of God and Saint George, I dub thee knight. Be brave, {me}. Be kind when brave is no use. Now get up, people are staring."
                ))
            }
            Duel => {
                self.npc.foe = None;
                self.effects.push(Effect::Attack);
                End("Finally. Someone fun.".into())
            }
        }
    }

    fn tended(&mut self, bait: bool) -> Next {
        let name = self.npc.name.clone();
        self.npc.role = Role::Traveller;
        self.npc.mind = Mind::Roam;
        self.health.now = self.health.max;
        if bait && self.npc.opinion < 60 {
            self.effects.push(Effect::Ambush);
            self.npc.mind = Mind::Flee(10.0);
            self.story.note(format!("I stopped to help {name}. It was a trap."));
            return Next::End("You're a good person. I'm sorry. I really am. NOW, LADS!".into());
        }
        let (item, count) =
            [(Item::Coin, 25), (Item::IronIngot, 2), (Item::found(&mut self.story.rng, 0.4), 1)]
                [self.story.rng.index(3)];
        self.story.note(format!("I helped {name}, hurt by the roadside."));
        self.pay_reward(item, count);
        let warn = if bait {
            "There were men waiting for you behind those trees. I've waved them off. "
        } else {
            ""
        };
        Next::Menu(format!("{warn}I'd have died here. Take this. I won't hear no."))
    }
}

/// Opens a conversation with whoever the player addresses, or whoever has
/// come up to them.
fn start(
    keys: Res<ButtonInput<KeyCode>>,
    mut controls: ResMut<Controls>,
    mut talk: ResMut<Talk>,
    target: Res<Target>,
    player: Single<&Transform, With<Player>>,
    mut npcs: Query<(Entity, &mut Npc, &mut Health, &Transform, &Character)>,
    mut story: ResMut<Story>,
    mut bag: ResMut<Inventory>,
    mut notices: ResMut<Notices>,
) {
    if !controls.active() || talk.0.is_some() {
        return;
    }
    let addressed = target.0.filter(|_| keys.just_pressed(KeyCode::KeyE));
    let speaker = addressed.or_else(|| {
        npcs.iter()
            .find(|(_, npc, _, at, c)| {
                npc.mind == Mind::Approach
                    && npc.role != Role::Bandit
                    && npc.foe.is_none()
                    && !c.dead
                    && at.translation.distance(player.translation) < 2.7
            })
            .map(|n| n.0)
    });
    let Some(entity) = speaker else { return };
    let Ok((_, mut npc, mut health, _, character)) = npcs.get_mut(entity) else { return };
    if character.dead {
        return;
    }
    if let Some(answer) = npc.role.speechless() {
        notices.push(answer);
        return;
    }
    if npc.foe.is_some() || matches!(npc.mind, Mind::Flee(_)) {
        notices.push(format!("{} is in no mood to talk", npc.name));
        return;
    }
    let mut scene = Scene {
        npc: &mut npc,
        health: &mut health,
        story: &mut story,
        bag: &mut bag,
        effects: vec![],
        notices: vec![],
    };
    let line = scene.greeting();
    let options = scene.options();
    let name = scene.npc.name.clone();
    talk.0 = Some(Conversation { npc: entity, name, line, options, selected: 0 });
    controls.panel = Panel::Talk;
}

#[derive(bevy::ecs::system::SystemParam)]
struct Outcome<'w, 's> {
    commands: Commands<'w, 's>,
    models: Res<'w, ItemModels>,
    notices: ResMut<'w, Notices>,
    ambush: ResMut<'w, crate::events::Director>,
    trades: ResMut<'w, Trades>,
    magic: ResMut<'w, Magic>,
}

#[allow(clippy::too_many_arguments)]
fn choose(
    keys: Res<ButtonInput<KeyCode>>,
    mut controls: ResMut<Controls>,
    mut talk: ResMut<Talk>,
    player: Single<(Entity, &mut Health), (With<Player>, Without<Npc>)>,
    mut npcs: Query<(Entity, &mut Npc, &mut Health, &Character)>,
    mut story: ResMut<Story>,
    mut bag: ResMut<Inventory>,
    mut out: Outcome,
) {
    const DIGITS: [KeyCode; 9] = [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
        KeyCode::Digit9,
    ];
    let Some(conversation) = &mut talk.0 else { return };
    let count = conversation.options.len();
    if keys.any_just_pressed([KeyCode::ArrowDown, KeyCode::KeyS]) {
        conversation.selected = (conversation.selected + 1) % count;
    }
    if keys.any_just_pressed([KeyCode::ArrowUp, KeyCode::KeyW]) {
        conversation.selected = (conversation.selected + count - 1) % count;
    }
    let chosen = if keys.any_just_pressed([KeyCode::KeyE, KeyCode::Enter]) {
        Some(conversation.selected)
    } else if keys.just_pressed(KeyCode::Escape) {
        // Walking away is the last option, whatever that means here.
        Some(count - 1)
    } else {
        DIGITS.iter().position(|&d| keys.just_pressed(d)).filter(|&i| i < count)
    };
    let Some(chosen) = chosen else { return };
    let choice = conversation.options[chosen].1;
    let entity = conversation.npc;
    let (player, mut player_health) = player.into_inner();
    let Ok((_, mut npc, mut health, _)) = npcs.get_mut(entity) else {
        talk.0 = None;
        controls.panel = Panel::None;
        return;
    };
    let mut scene = Scene {
        npc: &mut npc,
        health: &mut health,
        story: &mut story,
        bag: &mut bag,
        effects: vec![],
        notices: vec![],
    };
    let next = scene.respond(choice);
    let menu = scene.options();
    let (effects, news) = (scene.effects, scene.notices);
    let group = npc.group;
    if choice == Choice::Heal {
        player_health.now = player_health.max;
    }
    match next {
        Next::Menu(line) => {
            conversation.line = line;
            conversation.options = menu;
            conversation.selected = 0;
        }
        Next::Offer(line, options) => {
            conversation.line = line;
            // Keep the place in a list while buying or selling.
            conversation.selected = if matches!(choice, Choice::Buy(_) | Choice::Sell(_)) {
                chosen.min(options.len() - 1)
            } else {
                0
            };
            conversation.options = options;
        }
        Next::End(line) => {
            if !line.is_empty() {
                out.notices.push(format!("{}: \"{line}\"", conversation.name));
            }
            talk.0 = None;
            controls.panel = Panel::None;
        }
    }
    for line in news {
        out.notices.push(line);
    }
    for effect in effects {
        match effect {
            Effect::Attack | Effect::Depart => {
                for (_, mut npc, _, character) in &mut npcs {
                    if npc.group != group || character.dead {
                        continue;
                    }
                    if effect == Effect::Depart {
                        npc.mind = Mind::Leave;
                        npc.calm = true;
                        npc.foe = None;
                    } else if npc.brave {
                        npc.calm = matches!(npc.role, Role::Duelist(_));
                        npc.foe = Some(player);
                        npc.mind = Mind::Roam;
                    }
                }
            }
            Effect::Escort => {
                let guards = npcs.iter_mut().filter(|(_, npc, _, body)| {
                    npc.role == Role::Guard && npc.group == group && !body.dead
                });
                for (_, mut npc, ..) in guards.take(2) {
                    npc.side = Side::Friend;
                    npc.mind = Mind::Follow;
                    story.friends += 1;
                }
                out.notices.push("Two of the king's guards join you");
            }
            Effect::Teach(trade) => {
                let news = out.trades.teach(trade);
                news.into_iter().for_each(|text| out.notices.push(text));
            }
            Effect::Learn(spell) => {
                if out.magic.learn(spell) {
                    out.notices.push(format!("You learn {}. Q casts it", spell.name()));
                }
            }
            Effect::Ambush => out.ambush.spring_trap = true,
            Effect::Place(item, at) => {
                world::spawn_item(
                    &mut out.commands,
                    &out.models,
                    item,
                    1,
                    Transform::from_translation(at),
                );
            }
        }
    }
    debug_assert!(group != CAMP_GANG || story.fate != Fate::Gone || story.knows_camp);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::npc::test_npc;

    struct World {
        npc: Npc,
        health: Health,
        story: Story,
        bag: Inventory,
    }

    impl World {
        fn new(seed: u64, role: Role, side: Side) -> Self {
            Self {
                npc: test_npc(role, side),
                health: Health::full(50.0),
                story: Story::new(seed),
                bag: Inventory::default(),
            }
        }

        fn say(&mut self, choice: Choice) -> (Vec<Effect>, bool) {
            let mut scene = Scene {
                npc: &mut self.npc,
                health: &mut self.health,
                story: &mut self.story,
                bag: &mut self.bag,
                effects: vec![],
                notices: vec![],
            };
            scene.greeting();
            let ended = matches!(scene.respond(choice), Next::End(_));
            (scene.effects, ended)
        }

        fn can_say(&mut self, choice: Choice) -> bool {
            let scene = Scene {
                npc: &mut self.npc,
                health: &mut self.health,
                story: &mut self.story,
                bag: &mut self.bag,
                effects: vec![],
                notices: vec![],
            };
            scene.options().iter().any(|o| o.1 == choice)
        }
    }

    /// Plays the main story from start to finish, talking only.
    #[test]
    fn the_main_story_can_be_finished_peacefully() {
        let mut w = World::new(5, Role::Elder, Side::Village);
        assert!(w.can_say(Choice::Plot));
        w.say(Choice::AcceptPlot);
        assert!(w.story.met_elder);

        w.npc = test_npc(Role::RunawayLeader, Side::Neutral);
        w.say(Choice::AskCamp);
        assert!(w.story.knows_camp && !w.story.secret_known);
        w.bag.add(Item::Bread, 1);
        assert!(w.can_say(Choice::Gift(Item::Bread)));
        w.say(Choice::Gift(Item::Bread));
        w.say(Choice::AskCamp);
        assert!(w.story.secret_known);

        w.npc = test_npc(Role::Chief, Side::Bandit);
        assert!(w.can_say(Choice::UseSecret));
        let (effects, ended) = w.say(Choice::UseSecret);
        assert!(ended && effects == [Effect::Depart]);
        assert_eq!(w.bag.count(w.story.relic), 1);

        w.npc = test_npc(Role::Elder, Side::Village);
        assert!(w.can_say(Choice::ReturnRelic));
        w.say(Choice::ReturnRelic);
        assert!(w.story.ending.is_some());
        assert_eq!((w.bag.count(w.story.relic), w.bag.count(Item::Coin)), (0, 120));
    }

    #[test]
    fn every_offered_choice_works_for_every_kind_of_person() {
        let roles = [
            (Role::Elder, Side::Village),
            (Role::Smith, Side::Village),
            (Role::Innkeeper, Side::Village),
            (Role::Guard, Side::Village),
            (Role::Villager, Side::Village),
            (Role::Priest, Side::Village),
            (Role::Miller, Side::Village),
            (Role::Merchant, Side::Village),
            (Role::Townsfolk, Side::Village),
            (Role::King, Side::Village),
            (Role::Chief, Side::Bandit),
            (Role::Bandit, Side::Bandit),
            (Role::RunawayLeader, Side::Neutral),
            (Role::Runaway, Side::Neutral),
            (Role::Robber(10), Side::Bandit),
            (Role::Traveller, Side::Neutral),
            (Role::Traveller, Side::Friend),
            (Role::Wounded { bait: true }, Side::Neutral),
            (Role::Wounded { bait: false }, Side::Neutral),
            (Role::Fugitive { thief: true }, Side::Neutral),
            (Role::Peddler, Side::Neutral),
            (Role::Duelist(10), Side::Neutral),
            (Role::Builder, Side::Village),
            (Role::Magician, Side::Neutral),
            (Role::Noble, Side::Village),
            (Role::Prophet, Side::Cult),
            (Role::Cultist, Side::Cult),
        ];
        for (role, side) in roles {
            for seed in 0..20 {
                let mut w = World::new(seed, role, side);
                w.npc.quest = Some(w.story.add_quest("Someone", Vec3::ZERO));
                w.story.add_cult(w.npc.group);
                for item in [Item::Coin, Item::Bread, Item::Bandage, Item::Wood] {
                    w.bag.add(item, 100);
                }
                // Wander through the conversation at random.
                let mut options = w.scene_options();
                for _ in 0..30 {
                    assert!(
                        (1..=9).contains(&options.len()),
                        "{role:?} has {} options",
                        options.len()
                    );
                    let choice = options[w.story.rng.index(options.len())].1;
                    match w.next(choice) {
                        Some(next) => options = next,
                        None => break,
                    }
                }
            }
        }
    }

    impl World {
        fn scene(&mut self) -> Scene<'_> {
            Scene {
                npc: &mut self.npc,
                health: &mut self.health,
                story: &mut self.story,
                bag: &mut self.bag,
                effects: vec![],
                notices: vec![],
            }
        }

        fn scene_options(&mut self) -> Options {
            self.scene().options()
        }

        fn next(&mut self, choice: Choice) -> Option<Options> {
            let mut scene = self.scene();
            match scene.respond(choice) {
                Next::Menu(_) => Some(scene.options()),
                Next::Offer(_, options) => Some(options),
                Next::End(_) => None,
            }
        }
    }

    #[test]
    fn a_faith_shares_its_book_for_an_offering() {
        let mut w = World::new(6, Role::Prophet, Side::Cult);
        w.npc.group = 77;
        w.story.add_cult(77);
        let theirs = crate::world::Owned::Place(77);
        let (item, count) = w.story.cults[0].offering;
        w.say(Choice::Offering);
        assert!(!w.story.may_take(theirs));
        w.bag.add(item, count);
        assert!(w.can_say(Choice::AskBook));
        w.say(Choice::Offering);
        assert!(w.story.may_take(theirs) && w.bag.count(item) == 0);
        assert!(!w.story.may_take(crate::world::Owned::Place(78)));
    }

    #[test]
    fn trades_are_taught_once_and_wares_differ() {
        let mut w = World::new(6, Role::Miller, Side::Village);
        assert!(w.can_say(Choice::Learn(Trade::Farming)));
        assert_eq!(w.say(Choice::Learn(Trade::Farming)).0, [Effect::Teach(Trade::Farming)]);
        assert!(!w.can_say(Choice::Learn(Trade::Farming)) && w.bag.count(Item::Hoe) == 1);
        let sold = |seed| stock(Role::Merchant, CITY, &mut Rng::new(seed));
        assert_ne!(sold(1), sold(2));
    }

    #[test]
    fn someone_with_nothing_is_helped_to_arms_and_books() {
        let mut w = World::new(4, Role::Smith, Side::Village);
        assert!(!w.story.may_take(crate::world::Owned::Smith));
        assert!(w.can_say(Choice::AskArms));
        w.say(Choice::AskArms);
        assert!(w.story.may_take(crate::world::Owned::Smith));
        w.npc = test_npc(Role::Priest, Side::Village);
        let taught = w.say(Choice::AskHeal).0;
        assert_eq!(taught, [Effect::Learn(w.story.heal)]);
        assert!(!w.can_say(Choice::AskHeal));
        w.say(Choice::AskBooks);
        assert!(w.story.may_take(crate::world::Owned::Church));
    }

    #[test]
    fn the_king_helps_against_bandits_and_rewards_service() {
        let mut w = World::new(4, Role::King, Side::Village);
        assert!(!w.can_say(Choice::AskGuards) && !w.can_say(Choice::AskHonour));
        w.story.met_elder = true;
        assert_eq!(w.say(Choice::AskGuards).0, [Effect::Escort]);
        w.story.relic_returned = true;
        assert!(!w.can_say(Choice::AskGuards) && w.can_say(Choice::AskHonour));
        w.say(Choice::AskHonour);
        assert!(w.story.knighted && w.bag.count(Item::MailHauberk) == 1);
    }

    #[test]
    fn shops_take_the_right_amount_of_money() {
        let mut w = World::new(2, Role::Smith, Side::Village);
        w.bag.add(Item::Coin, 50);
        w.say(Choice::Buy(Item::IronSword));
        assert_eq!((w.bag.count(Item::Coin), w.bag.count(Item::IronSword)), (5, 1));
        w.say(Choice::Buy(Item::IronSword));
        assert_eq!((w.bag.count(Item::Coin), w.bag.count(Item::IronSword)), (5, 1));
        w.say(Choice::Sell(Item::IronSword));
        assert_eq!((w.bag.count(Item::Coin), w.bag.count(Item::IronSword)), (27, 0));
    }
}
