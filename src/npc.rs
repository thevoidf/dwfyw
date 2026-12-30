//! Everyone else in the world, and how they decide what to do.

use crate::{
    Layer, Life, Screen,
    beast::{self, Species},
    body,
    brew::Brew,
    buildings::Buildings,
    dialogue::{Talk, stock},
    interact::{Ailments, Died, Health, Hurt, InteractSystems, Loot},
    items::{Cut, FISTS, Garment, Inventory, Item, Slot, Weapon},
    magic::{Spell, Throw},
    people::{self, BodySystems, Character, Hair, Held, Look, Outfit, Rig, Size, angle_between},
    player::{Notices, Player},
    ranged::{ARROW_SPEED, Loose, QUARREL_SPEED, lead},
    realm::{Breed, Build},
    story::{Fate, Quest, Stage, Story, is_woman, life_story},
    terrain::{self, CAMP, VILLAGE, on_ground},
    textures::Materials,
    unique::Grade,
    world::{self, WorldReset},
};
use avian3d::{math::*, prelude::*};
use bevy::{light::NotShadowCaster, mesh::skinning::SkinnedMeshInverseBindposes, prelude::*};
use std::f32::consts::TAU;

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Menu), populate.after(WorldReset)).add_systems(
        Update,
        (think.before(BodySystems), (react, bury, strip).chain().after(InteractSystems)),
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Village,
    Bandit,
    Neutral,
    Friend,
    /// Against everyone who still breathes.
    Undead,
    /// The faiths in the woods, who are only for themselves.
    Cult,
    Pirate,
    /// Whatever lives behind portals.
    Strange,
    /// Animals that hunt.
    Beast,
    /// Animals that are hunted.
    Game,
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
    Builder,
    /// Sells spells.
    Magician,
    Noble,
    Zombie,
    /// Leads one of the faiths in the woods.
    Prophet,
    Cultist,
    Pirate,
    /// Leads the pirates.
    Captain,
    Skeleton,
    /// From the other side of a portal.
    Strange,
    Beast(Species),
}

impl Role {
    /// Whether a spell that bursts should catch them too.
    pub fn fights(self) -> bool {
        matches!(self, Self::Bandit | Self::Chief | Self::Robber(_)) || self.undead()
    }

    pub fn undead(self) -> bool {
        matches!(self, Self::Zombie | Self::Skeleton)
    }

    /// Why nobody can have a word with them.
    pub fn speechless(self) -> Option<&'static str> {
        match self {
            Self::Zombie => Some("It only groans"),
            Self::Skeleton => Some("It only rattles"),
            Self::Strange => Some("It says something that isn't a word"),
            Self::Pirate | Self::Captain => Some("They only talk to each other"),
            Self::Beast(species) if species.hunts() => Some("It shows you its teeth"),
            Self::Beast(_) => Some("It looks right through you"),
            _ => None,
        }
    }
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
    /// What they have for sale.
    pub stock: Vec<Item>,
    /// What they throw at their enemies, if they know how.
    pub spell: Option<Spell>,
    /// Teeth and claws, for those who have no hands.
    pub claws: Option<Weapon>,
    /// How fast they run at people, if that isn't as usual.
    pace: Option<f32>,
}

/// What someone wears, which can all be taken once they are dead.
#[derive(Component)]
pub struct Wardrobe {
    look: Look,
    pub items: Vec<Item>,
    /// How many of those have been taken.
    taken: usize,
}

impl Wardrobe {
    fn new(look: &Look, mut special: impl FnMut(Item) -> Item) -> Self {
        let clothes = |cut| Item::Clothes(Garment::new(cut, look.cloth));
        if look.bones {
            // Whatever was under the armour has long rotted away.
            let armour = match look.outfit {
                Outfit::Leather if !look.bare => Some(Item::Gambeson),
                Outfit::Mail if !look.bare => Some(Item::MailHauberk),
                _ => None,
            };
            let helm = look.helm.then_some(Item::IronHelm);
            let items = armour.into_iter().chain(helm).map(special).collect();
            return Self { look: look.clone(), items, taken: 0 };
        }
        let mut items = match look.outfit {
            Outfit::Tunic => vec![clothes(Cut::Tunic)],
            Outfit::Leather => vec![special(Item::Gambeson), clothes(Cut::Tunic)],
            Outfit::Mail => vec![special(Item::MailHauberk), clothes(Cut::Tunic)],
            Outfit::Apron => vec![clothes(Cut::Apron)],
            Outfit::Robe => vec![clothes(Cut::Robe)],
            Outfit::Noble => vec![clothes(Cut::Noble)],
        };
        if look.helm {
            items.push(special(Item::IronHelm));
        } else if look.hair == Hair::Hood && look.kerchief.is_none() {
            items.push(clothes(Cut::Hood));
        }
        if !look.barefoot {
            items.push(clothes(Cut::Boots));
        }
        Self { look: look.clone(), items, taken: 0 }
    }

    /// How they look with only some of it left.
    fn without(&self, gone: &[Item]) -> Look {
        let mut look = self.look.clone();
        look.hood = Some(look.cloth);
        for item in gone {
            match item.armor().map(|a| a.0) {
                Some(Slot::Body) if look.bones => look.bare = true,
                Some(Slot::Body) => look.outfit = Outfit::Tunic,
                Some(Slot::Clothes) => {
                    // Everyone has a linen shirt on underneath.
                    look.cloth = Vec3::new(0.40, 0.36, 0.29);
                    if !matches!(look.outfit, Outfit::Leather | Outfit::Mail) {
                        look.outfit = Outfit::Tunic;
                    }
                }
                Some(Slot::Head) if look.helm => look.helm = false,
                Some(Slot::Head) => look.hair = Hair::Short,
                Some(Slot::Feet) => look.barefoot = true,
                None => {}
            }
        }
        look
    }
}

/// Whatever is taken from the dead is gone from their bodies too.
fn strip(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut searched: Query<(&Loot, &mut Wardrobe, &Rig, &mut Held), Changed<Loot>>,
) {
    for (loot, mut wardrobe, rig, mut held) in &mut searched {
        let there = |item: &Item| loot.0.iter().any(|(left, _)| left == item);
        if held.0.is_some_and(|item| !there(&item)) {
            held.0 = None;
        }
        let gone: Vec<Item> = wardrobe.items.iter().copied().filter(|i| !there(i)).collect();
        if gone.len() != wardrobe.taken {
            wardrobe.taken = gone.len();
            people::redress(&mut commands, &mut meshes, rig, &wardrobe.without(&gone));
        }
    }
}

impl Npc {
    /// Turns them against someone, whoever they are.
    pub fn enrage(&mut self, foe: Entity) {
        self.calm = false;
        self.brave = true;
        self.mind = Mind::Roam;
        self.foe = Some(foe);
    }

    /// Out for blood, and not only for one person's.
    pub fn hostile(&self) -> bool {
        matches!(
            self.side,
            Side::Bandit | Side::Undead | Side::Cult | Side::Pirate | Side::Beast | Side::Strange
        ) && !self.calm
    }
}

pub const VILLAGERS: u32 = 0;
pub const RUNAWAYS: u32 = 1;
pub const CAMP_GANG: u32 = 2;
pub const CITY: u32 = 3;
/// People living along the road. They only look after themselves.
pub const WAYSIDE: u32 = 4;
/// The numbers in between are those of `lands.rs`. Groups from here on belong to random events.
pub const FIRST_EVENT_GROUP: u32 = 20;
/// From here on, to animals.
pub const FIRST_WILD_GROUP: u32 = 50_000;
/// And from here on, to places in the woods.
pub const FIRST_PLACE_GROUP: u32 = 100_000;

/// The dead hit and claw. They never shoot.
const ZOMBIE_ARMS: [Option<Item>; 5] =
    [None, None, Some(Item::Club), Some(Item::Axe), Some(Item::IronSword)];

/// Short blades are best on a ship.
const PIRATE_ARMS: [Item; 8] = [
    Item::IronSword,
    Item::IronSword,
    Item::IronSword,
    Item::Axe,
    Item::Dagger,
    Item::Dagger,
    Item::Spear,
    Item::Crossbow,
];

/// Bones remember how to draw a bow.
const SKELETON_ARMS: [Item; 6] =
    [Item::IronSword, Item::IronSword, Item::Axe, Item::Spear, Item::MorningStar, Item::Bow];

/// Most of them only know how to hit. Robbers who talk first stand close, so
/// they never have the last two.
const BANDIT_ARMS: [Item; 13] = [
    Item::Club,
    Item::Club,
    Item::Club,
    Item::Axe,
    Item::Axe,
    Item::Dagger,
    Item::Dagger,
    Item::IronSword,
    Item::IronSword,
    Item::Spear,
    Item::MorningStar,
    Item::Bow,
    Item::Crossbow,
];

/// Whether a group belongs to a random event, and goes away afterwards.
pub fn is_passing(group: u32) -> bool {
    (FIRST_EVENT_GROUP..FIRST_PLACE_GROUP).contains(&group)
}

/// What it takes to bring a person into the world.
pub struct Spawner<'a, 'w, 's> {
    pub commands: &'a mut Commands<'w, 's>,
    pub meshes: &'a mut Assets<Mesh>,
    pub binds: &'a mut Assets<SkinnedMeshInverseBindposes>,
    pub materials: &'a Materials,
    pub story: &'a mut Story,
}

impl Spawner<'_, '_, '_> {
    /// An animal. Deer have antlers if they are `male`.
    pub fn beast(&mut self, species: Species, male: bool, at: Vec3, group: u32) -> Entity {
        let rng = &mut self.story.rng;
        let yaw = rng.range(0.0, TAU);
        let hunts = species.hunts();
        let name = species.name(male);
        let npc = Npc {
            name: name.into(),
            role: Role::Beast(species),
            side: if hunts { Side::Beast } else { Side::Game },
            mind: Mind::Roam,
            home: at,
            roam: 11.0,
            foe: None,
            group,
            calm: false,
            brave: hunts,
            opinion: 0,
            quest: None,
            life: String::new(),
            talked: false,
            goal: None,
            wait: rng.range(0.0, 7.0),
            cooldown: 0.0,
            patience: 0.0,
            stock: Vec::new(),
            spell: None,
            claws: species.claws(),
            pace: None,
        };
        let entity = beast::spawn(self.commands, self.materials, species, male, at, yaw);
        let health = Health::full(species.health());
        self.commands.entity(entity).insert((Life, Name::new(name), npc, health));
        entity
    }

    /// Something from behind a portal, with a skin of its own and whatever
    /// grows out of its head and its back.
    pub fn strange(
        &mut self,
        breed: &Breed,
        skin: &Handle<StandardMaterial>,
        parts: &[Option<Handle<Mesh>>; 2],
        glow: &Handle<StandardMaterial>,
        at: Vec3,
        group: u32,
    ) -> Entity {
        let yaw = self.story.rng.range(0.0, TAU);
        let npc = Npc {
            name: breed.name.clone(),
            role: Role::Strange,
            side: Side::Strange,
            mind: Mind::Roam,
            home: at,
            roam: 5.0,
            foe: None,
            group,
            calm: false,
            brave: true,
            opinion: 0,
            quest: None,
            life: String::new(),
            talked: false,
            goal: None,
            wait: self.story.rng.range(0.0, 5.0),
            cooldown: 0.0,
            patience: 0.0,
            stock: Vec::new(),
            spell: breed.spell,
            claws: Some(breed.claws),
            pace: Some(breed.pace),
        };
        let entity = match &breed.build {
            Build::Beast(species) => {
                beast::spawn(self.commands, self.materials, *species, true, at, yaw)
            }
            Build::Person(look) => people::spawn(
                self.commands,
                self.meshes,
                self.binds,
                self.materials,
                look,
                at,
                yaw,
                breed.held,
            ),
        };
        let health = Health::full(breed.health);
        self.commands.entity(entity).insert((Life, Name::new(breed.name.clone()), npc, health));
        let (scale, skin, glow, parts) = (breed.scale, skin.clone(), glow.clone(), parts.clone());
        self.commands.queue(move |world: &mut World| {
            let mut being = world.entity_mut(entity);
            let mut body = being.get_mut::<Character>().unwrap();
            body.size = Size { half: body.size.half * scale, radius: body.size.radius * scale };
            let half = body.size.half;
            // Everything about them grows along, even what they collide with.
            let mut place = being.get_mut::<Transform>().unwrap();
            place.scale = Vec3::splat(scale);
            place.translation = at + Vec3::Y * (half + 0.03);
            let (figure, joints) = if let Some(rig) = being.get::<Rig>() {
                (rig.body, [rig.joint(body::bone::HEAD), rig.joint(body::bone::CHEST)])
            } else {
                let frame = being.get::<beast::Frame>().unwrap();
                let (figure, head) = frame.parts(beast::bone::HEAD);
                (figure, [head, frame.parts(beast::bone::SPINE).1])
            };
            world.entity_mut(figure).insert(MeshMaterial3d(skin));
            for (joint, part) in joints.into_iter().zip(parts) {
                if let Some(part) = part {
                    let look = (Mesh3d(part), MeshMaterial3d(glow.clone()), NotShadowCaster);
                    world.spawn((look, Transform::default(), ChildOf(joint)));
                }
            }
        });
        entity
    }

    pub fn person(&mut self, role: Role, at: Vec3, group: u32) -> Entity {
        let story = &mut *self.story;
        let bandit = matches!(role, Role::Chief | Role::Bandit | Role::Robber(_));
        let name = match role {
            Role::Elder => story.elder.clone(),
            Role::Chief => story.chief.clone(),
            Role::King => story.king.clone(),
            Role::Guard if group == CITY => "King's Guard".into(),
            Role::RunawayLeader => story.runaway.clone(),
            Role::Zombie => "Restless Dead".into(),
            Role::Skeleton => "Skeleton".into(),
            Role::Captain => {
                let title = story.pick(&["Captain", "Black", "Salty", "One-Eyed"]);
                format!("{title} {}", story.name())
            }
            Role::Noble => {
                let name = story.name();
                let titles: &[_] = if is_woman(&name) {
                    &["Baroness", "Lady", "Countess"]
                } else {
                    &["Baron", "Lord", "Count", "Margrave"]
                };
                format!("{} {name}", story.pick(titles))
            }
            Role::Magician => {
                let name = story.name();
                let master = if is_woman(&name) { "Mistress" } else { "Master" };
                format!("{} {name}", story.pick(&[master, "Old", "Doctor"]))
            }
            Role::Prophet => {
                let name = story.name();
                let parent = if is_woman(&name) { "Mother" } else { "Father" };
                format!("{} {name}", story.pick(&[parent, "The Blessed", "Prophet"]))
            }
            // The church only takes men for this.
            Role::Priest => loop {
                let name = story.name();
                if !is_woman(&name) {
                    break name;
                }
            },
            _ if group < FIRST_EVENT_GROUP => story.name(),
            _ => story.full_name(),
        };
        let woman = match role {
            Role::Zombie => story.chance(0.4),
            Role::Skeleton => false,
            _ => is_woman(&name),
        };
        let outfit = match role {
            Role::Elder | Role::Priest | Role::King | Role::Magician => Outfit::Robe,
            Role::Prophet | Role::Cultist => Outfit::Robe,
            Role::Noble => Outfit::Noble,
            Role::Smith | Role::Innkeeper | Role::Miller | Role::Builder => Outfit::Apron,
            Role::Zombie if story.chance(0.3) => Outfit::Leather,
            Role::Captain => Outfit::Noble,
            Role::Skeleton => [Outfit::Mail, Outfit::Leather, Outfit::Tunic][story.rng.index(3)],
            Role::Pirate if story.chance(0.3) => Outfit::Leather,
            Role::Guard | Role::Chief | Role::Duelist(_) => Outfit::Mail,
            _ if bandit => Outfit::Leather,
            Role::Peddler | Role::Traveller if story.chance(0.5) => Outfit::Robe,
            _ => Outfit::Tunic,
        };
        let mut look = Look::random(&mut story.rng, outfit, woman);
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
            Role::Builder => look.cloth = Vec3::new(0.26, 0.17, 0.09),
            Role::Magician => {
                look.cloth = Vec3::new(0.045, 0.050, 0.150);
                look.hair = Hair::Hood;
                look.beard = true;
                look.hair_color = people::HAIR_COLORS[4];
            }
            Role::Noble => {
                let dyes = [(0.30, 0.03, 0.05), (0.05, 0.08, 0.26), (0.06, 0.19, 0.08)];
                look.cloth = Vec3::from(dyes[story.rng.index(3)]);
            }
            Role::Prophet | Role::Cultist => {
                // Each faith has its own colour.
                look.cloth = people::CLOTHS[group as usize % 3] * 0.8;
                look.hair = if role == Role::Prophet { Hair::Bald } else { Hair::Hood };
            }
            Role::Zombie => {
                look.undead = true;
                look.skin = Vec3::new(0.17, 0.20, 0.12) * story.rng.range(0.7, 1.2);
                look.cloth = Vec3::new(0.085, 0.075, 0.055) * story.rng.range(0.6, 1.3);
                look.hair = [Hair::Bald, Hair::Long][story.rng.index(2)];
                look.beard = false;
            }
            Role::Pirate | Role::Captain => {
                let dyes = [(0.24, 0.03, 0.03), (0.05, 0.07, 0.17), (0.30, 0.26, 0.19)];
                look.kerchief = Some(Vec3::from(dyes[story.rng.index(3)]));
                look.barefoot = role == Role::Pirate && story.chance(0.5);
                if role == Role::Captain {
                    look.cloth = Vec3::new(0.055, 0.05, 0.05);
                    look.beard = !look.woman;
                }
            }
            Role::Skeleton => {
                look.bones = true;
                look.bare = outfit == Outfit::Tunic;
                look.helm = !look.bare && story.chance(0.5);
                look.beard = false;
            }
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
            Role::Bandit => Some(BANDIT_ARMS[story.rng.index(13)]),
            Role::Robber(_) => Some(BANDIT_ARMS[story.rng.index(11)]),
            Role::Zombie => ZOMBIE_ARMS[story.rng.index(ZOMBIE_ARMS.len())],
            Role::Skeleton => Some(SKELETON_ARMS[story.rng.index(SKELETON_ARMS.len())]),
            Role::Pirate => Some(PIRATE_ARMS[story.rng.index(PIRATE_ARMS.len())]),
            Role::Captain => Some(Item::IronSword),
            Role::Noble | Role::Prophet => Some(Item::Dagger),
            Role::Cultist => {
                [None, Some(Item::Dagger), Some(Item::MorningStar)][story.rng.index(3)]
            }
            Role::Traveller => [None, Some(Item::Club), Some(Item::Dagger), Some(Item::IronSword)]
                [story.rng.index(4)],
            Role::RunawayLeader => Some(Item::Club),
            _ => None,
        };
        // Whoever lives by their weapon has one like no other.
        let luck = match role {
            Role::Chief | Role::King | Role::Captain => Some(1.0),
            Role::Noble | Role::Prophet => Some(0.8),
            Role::Duelist(_) => Some(0.6),
            Role::Zombie | Role::Cultist | Role::Skeleton => Some(0.3),
            Role::Pirate => Some(0.25),
            Role::Bandit | Role::Robber(_) | Role::Traveller => Some(0.12),
            _ => None,
        };
        let held = held.map(|item| match luck {
            Some(luck) => {
                let grade = Grade::roll(&mut story.rng, luck);
                item.unique(&mut story.rng, grade)
            }
            None => item,
        });
        let wardrobe = Wardrobe::new(&look, |item| match luck {
            Some(luck) => {
                let grade = Grade::roll(&mut story.rng, luck);
                item.unique(&mut story.rng, grade)
            }
            None => item,
        });
        let health = match role {
            Role::Chief | Role::Captain => 130.0,
            Role::King => 160.0,
            Role::Guard | Role::Duelist(_) => 85.0,
            Role::Traveller => 75.0,
            Role::Zombie | Role::Prophet => 60.0,
            Role::Pirate => 55.0,
            Role::Skeleton => 42.0,
            _ if bandit => 48.0,
            _ => 45.0,
        };
        let (side, mind, roam) = match role {
            _ if bandit && is_passing(group) => (Side::Bandit, Mind::Approach, 5.0),
            Role::Chief => (Side::Bandit, Mind::Stay, 0.0),
            Role::Bandit | Role::Robber(_) => (Side::Bandit, Mind::Roam, 7.0),
            Role::King => (Side::Village, Mind::Stay, 0.0),
            Role::Smith => (Side::Village, Mind::Roam, 1.2),
            Role::Zombie => (Side::Undead, Mind::Roam, 4.0),
            Role::Skeleton => (Side::Undead, Mind::Roam, 5.0),
            Role::Pirate => (Side::Pirate, Mind::Roam, 6.0),
            Role::Captain => (Side::Pirate, Mind::Roam, 1.5),
            Role::Prophet | Role::Cultist => (Side::Cult, Mind::Roam, 1.6),
            Role::Magician if group == CITY => (Side::Village, Mind::Stay, 0.0),
            Role::Magician if !is_passing(group) => (Side::Neutral, Mind::Roam, 1.5),
            Role::Builder => (Side::Village, Mind::Roam, 3.0),
            Role::Noble => (Side::Village, Mind::Roam, 7.0),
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
            Role::Noble | Role::Builder => true,
            Role::Townsfolk => story.chance(0.4),
            _ => false,
        };
        let quest = troubled.then(|| story.add_quest(&name, at));
        if let Some(i) = quest.filter(|_| role == Role::Noble) {
            // They pay with something out of the family vault.
            let grade = Grade::roll(&mut story.rng, 1.0).max(Grade::Rare);
            let kinds = [Item::IronSword, Item::Longsword, Item::Bow, Item::MailHauberk];
            let kind = kinds[story.rng.index(4)];
            story.quests[i].reward = (kind.unique(&mut story.rng, grade), 1);
        }
        let cult = story.cults.iter().find(|cult| cult.group == group);
        let (creed, fanatic) = (cult.map(|c| c.book), cult.is_none_or(|c| c.fanatic));
        let spell = match role {
            Role::Prophet => creed,
            // They all serve the same power, but few of them can hit hard with it.
            Role::Cultist if story.chance(0.8) => {
                let school = creed.map(|book| book.school);
                Some(Spell::roll(&mut story.rng, school, Grade::Worn))
            }
            Role::Magician => Some(Spell::roll(&mut story.rng, None, Grade::Fine)),
            _ => None,
        };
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
            calm: match role {
                Role::Prophet | Role::Cultist => !fanatic,
                _ => bandit && group < FIRST_PLACE_GROUP,
            },
            brave: bandit || held.is_some() || spell.is_some() || role.undead(),
            spell,
            claws: None,
            pace: None,
            opinion: story.rng.index(21) as i32 - 10,
            quest,
            talked: false,
            goal: None,
            wait: story.rng.range(0.0, 4.0),
            cooldown: 0.0,
            patience: 45.0,
            stock: stock(role, group, &mut story.rng),
            name: name.clone(),
        };
        let entity = people::spawn(
            self.commands,
            self.meshes,
            self.binds,
            self.materials,
            &look,
            at,
            yaw,
            held,
        );
        let now = if matches!(role, Role::Wounded { .. }) { health * 0.3 } else { health };
        self.commands.entity(entity).insert((
            Life,
            Name::new(name),
            npc,
            wardrobe,
            Health { now, max: health },
        ));
        entity
    }
}

pub fn populate(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut binds: ResMut<Assets<SkinnedMeshInverseBindposes>>,
    materials: Res<Materials>,
    buildings: Res<Buildings>,
    mut story: ResMut<Story>,
) {
    let mut spawner = Spawner {
        commands: &mut commands,
        meshes: &mut meshes,
        binds: &mut binds,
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
    let seller = buildings.spot("stall", "seller", world::village_stall()).translation;
    let seller = spawner.person(Role::Merchant, on_ground(seller.x, seller.z), VILLAGERS);
    post(spawner.commands, seller, world::village_stall() * Vec3::Z * 5.0);
    let yard = VILLAGE.center + Vec2::new(-15.0, 3.0);
    spawner.person(Role::Builder, on_ground(yard.x, yard.y), VILLAGERS);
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

    let square = |x: f32, z: f32| on_ground(terrain::CITY.center.x + x, terrain::CITY.center.y + z);
    spawner.person(Role::Noble, square(4.0, 3.0), CITY);
    spawner.person(Role::Noble, square(12.0, -3.5), CITY);
    spawner.person(Role::Builder, square(-32.0, 5.0), CITY);
    let magician = spawner.person(Role::Magician, square(12.5, 10.5), CITY);
    post(spawner.commands, magician, square(0.0, 8.0));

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
pub fn post(commands: &mut Commands, who: Entity, towards: Vec3) {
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
    hostile: bool,
    is_player: bool,
    /// How far away animals notice them.
    noise: f32,
}

/// Picks a direction near `toward` that isn't blocked by a wall or a tree.
fn steer_around(space: &SpatialQuery, at: Vec3, size: Size, toward: Vec3, seed: u32) -> Vec3 {
    let filter = SpatialQueryFilter::from_mask(Layer::World);
    // People disagree about which way round is quicker.
    let lean = if seed.is_multiple_of(2) { 1.0 } else { -1.0 };
    for angle in [0.0, 0.5, -0.5, 1.0, -1.0, 1.6, -1.6, 2.3, -2.3] {
        let way = Quat::from_rotation_y(angle * lean) * toward;
        let Ok(dir) = Dir3::new(way) else { return Vec3::ZERO };
        let blocked = space
            .cast_shape(
                &Collider::sphere(size.radius * 0.94),
                (at - Vec3::Y * (size.half - 0.65).max(0.0)).real(),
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
    mut shots: MessageWriter<Loose>,
    mut throws: MessageWriter<Throw>,
    time: Res<Time>,
) {
    let dt = time.delta_secs();
    let player = player.single().ok().filter(|p| !p.2.dead);
    // Whoever stands still gets much closer to a deer.
    let noise = player.map_or(0.0, |p| 6.0 + 1.9 * p.2.wish.length());
    let player = player.map(|p| (p.0, p.1.translation));
    let mut seen: Vec<Seen> = npcs
        .iter()
        .filter(|n| !n.2.dead)
        .map(|(entity, npc, _, t, _)| Seen {
            entity,
            at: t.translation,
            side: npc.side,
            hostile: npc.hostile(),
            is_player: false,
            noise: 11.0,
        })
        .collect();
    if let Some((entity, at)) = player {
        seen.push(Seen { entity, at, side: Side::Friend, hostile: false, is_player: true, noise });
    }
    let joined = story.fate == Fate::Joined;
    let outlaw = story.crimes >= 3;

    for (entity, mut npc, mut body, transform, held) in &mut npcs {
        if body.dead {
            continue;
        }
        body.wish = Vec3::ZERO;
        let at = transform.translation;
        // Nobody can tell what goes on this far away.
        if player.is_some_and(|(_, p)| p.distance(at) > 120.0) && npc.mind != Mind::Leave {
            npc.foe = None;
            continue;
        }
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
                        || matches!(s.side, Side::Undead | Side::Pirate)
                }),
                Side::Cult if !npc.calm => nearest(15.0, &|s| {
                    matches!(s.side, Side::Village | Side::Friend | Side::Undead | Side::Pirate)
                }),
                Side::Undead => {
                    nearest(13.0, &|s| !matches!(s.side, Side::Undead | Side::Beast | Side::Game))
                }
                Side::Pirate => {
                    nearest(16.0, &|s| !matches!(s.side, Side::Pirate | Side::Beast | Side::Game))
                }
                Side::Strange if !npc.calm => nearest(17.0, &|s| s.side != Side::Strange),
                // Bones aren't worth the trouble.
                Side::Beast => nearest(16.0, &|s| !matches!(s.side, Side::Beast | Side::Undead)),
                Side::Friend => nearest(12.0, &|s| s.hostile),
                Side::Village if npc.role == Role::Guard => {
                    nearest(16.0, &|s| s.hostile || (s.is_player && outlaw))
                }
                _ => None,
            };
            npc.foe = enemy.map(|s| s.entity);
            // Everyone else runs from trouble.
            if !npc.brave && !matches!(npc.mind, Mind::Flee(_) | Mind::Stay) {
                let threat = if npc.side == Side::Game {
                    nearest(22.0, &|s| s.side != Side::Game && s.at.distance(at) < s.noise)
                } else {
                    nearest(8.0, &|s| {
                        s.hostile || (s.is_player && outlaw && npc.side == Side::Village)
                    })
                };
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
            let weapon = npc.claws.or(held.0.and_then(Item::weapon)).unwrap_or(FISTS);
            let eye = at + Vec3::Y * 0.6;
            let aim = foe.at + Vec3::Y * 0.2 - eye;
            let can_hit = |reach: f32| {
                let walls = SpatialQueryFilter::from_mask(Layer::World);
                distance < reach
                    && Dir3::new(aim).is_ok_and(|way| {
                        space.cast_ray(eye.real(), way, distance - 0.4, true, &walls).is_none()
                    })
            };
            if let Some(spell) = npc.spell.filter(|_| distance > 3.0) {
                if !can_hit(16.0) {
                    npc.cooldown = npc.cooldown.max(0.7);
                    go = Some((d, 3.8));
                } else {
                    // The hand goes up first, which leaves time to dodge.
                    if npc.cooldown < 0.7 {
                        body.gesture = body.gesture.max(0.1);
                    }
                    if distance < 6.0 {
                        go = Some((-d, 2.2));
                    }
                    if npc.cooldown <= 0.0 {
                        let way = aim.normalize_or(Vec3::Z);
                        let miss = story.rng.direction() * 0.05;
                        throws.write(Throw {
                            by: entity,
                            from: eye + way * 0.6,
                            look: Transform::default().looking_to(way + miss, Vec3::Y).rotation,
                            spell,
                            share: 0.4,
                        });
                        body.gesture = 0.5;
                        npc.cooldown = story.rng.range(2.0, 3.6);
                    }
                }
            } else if let Some(ammo) = weapon.style.ammo() {
                if !can_hit(19.0) {
                    body.draw = 0.0;
                    npc.cooldown = npc.cooldown.max(0.9);
                    go = Some((d, 4.0));
                } else {
                    // They draw for all to see, which leaves time to dodge.
                    body.draw = (1.0 - npc.cooldown / 0.9).clamp(0.0, 1.0);
                    if distance < 5.0 {
                        go = Some((-d, 2.6));
                    }
                    if npc.cooldown <= 0.0 {
                        let bow = ammo == Item::Arrow;
                        let speed = if bow { ARROW_SPEED } else { QUARREL_SPEED };
                        let miss = story.rng.direction() * distance * 0.045;
                        shots.write(Loose {
                            by: entity,
                            from: eye + aim.normalize_or_zero() * 0.5,
                            velocity: lead(aim + miss, speed),
                            damage: weapon.damage * 0.5,
                            power: weapon.power,
                            ammo,
                        });
                        body.draw = 0.0;
                        npc.cooldown = weapon.seconds + story.rng.range(1.2, 2.4);
                    }
                }
            } else if distance > weapon.reach - 0.6 {
                let speed = match npc.role {
                    Role::Chief => 4.2,
                    Role::Zombie => 2.7,
                    Role::Skeleton => 3.7,
                    Role::Beast(species) => species.speed(),
                    _ => npc.pace.unwrap_or(4.9),
                };
                go = Some((d, speed));
            } else if npc.cooldown <= 0.0 {
                body.attack(weapon.seconds * 1.35);
                npc.cooldown = weapon.seconds * 1.35 + story.rng.range(0.35, 1.1);
            } else if npc.cooldown > 0.5 {
                // Circle while waiting for an opening.
                let side = if entity.index_u32().is_multiple_of(2) { Vec3::Y } else { Vec3::NEG_Y };
                go = Some((d.cross(side), 1.3));
            }
        } else {
            body.draw = 0.0;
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
                    let game = npc.side == Side::Game;
                    let threat = nearest(24.0, &|s| {
                        s.hostile
                            || (s.is_player && npc.opinion < -30)
                            || (game && s.side != Side::Game)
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
                                let safe = terrain::heartland(at.xz()) - at.xz();
                                away += Vec3::new(safe.x, 0.0, safe.y).normalize_or_zero() * 1.2;
                            }
                            let speed = match npc.role {
                                Role::Beast(species) => species.speed(),
                                _ => 5.2,
                            };
                            go = Some((away, speed));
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
                            let slow = if npc.role.undead() { 0.7 } else { 1.35 };
                            go = Some((goal - at, slow));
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
            let mut way = steer_around(&space, at, body.size, toward, entity.index_u32());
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
        (Entity, &mut Npc, &Transform, &mut Health, &Character, &Held, Option<&Wardrobe>),
        Without<Player>,
    >,
    mut player: Query<(Entity, &Transform, &mut Health), With<Player>>,
    mut story: ResMut<Story>,
    mut bag: ResMut<Inventory>,
    mut notices: ResMut<Notices>,
    mut ailments: ResMut<Ailments>,
) {
    let Ok((player, _, mut player_health)) = player.single_mut() else {
        hurt.clear();
        died.clear();
        return;
    };
    for &Hurt { target, by, lingering, .. } in hurt.read() {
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
                ailments.cure(player);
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
        let Ok((_, mut npc, at, mut health, character, ..)) = npcs.get_mut(target) else {
            continue;
        };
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
                ailments.cure(target);
                health.now = health.max * 0.6;
                bag.add(Item::Coin, stake);
                notices.push(format!("{} yields. +{stake} Coin", npc.name));
                story.note(format!("I beat {} in a fair fight.", npc.name));
            }
            continue;
        }
        // Burning or bleeding is nobody's new crime.
        if lingering {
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
        for (_, mut other, t, _, c, ..) in &mut npcs {
            if other.group != group || c.dead || t.translation.distance(at) > 25.0 {
                continue;
            }
            other.calm = false;
            if side == Side::Game {
                other.mind = Mind::Flee(12.0);
            }
            if other.foe.is_none()
                && other.brave
                && (side != Side::Village || other.role == Role::Guard)
            {
                other.foe = Some(by);
            }
        }
    }

    for &Died { target, by } in died.read() {
        let Ok((_, mut npc, _, _, _, held, wardrobe)) = npcs.get_mut(target) else { continue };
        npc.foe = None;
        if let Role::Beast(species) = npc.role {
            // Nobody counts them, and they carry nothing but themselves.
            let antlers = npc.name == species.name(true) && species == Species::Deer;
            commands.entity(target).insert(Loot(species.gives(antlers)));
            continue;
        }
        let mut things: Vec<(Item, u32)> = held.0.into_iter().map(|item| (item, 1)).collect();
        if npc.role == Role::Strange {
            // They have no pockets, but some have swallowed things.
            let rng = &mut story.rng;
            things.extend((rng.unit() < 0.5).then(|| (Item::Coin, 4 + rng.index(20) as u32)));
            let brew = Item::Potion(Brew::ALL[rng.index(Brew::ALL.len())]);
            things.extend((rng.unit() < 0.3).then_some((brew, 1)));
            commands.entity(target).insert(Loot(things));
            continue;
        }
        things.extend(wardrobe.iter().flat_map(|w| &w.items).map(|&item| (item, 1)));
        let rng = &mut story.rng;
        things.push((Item::Coin, 2 + rng.index(14) as u32));
        if let Some(ammo) = held.0.and_then(Item::weapon).and_then(|w| w.style.ammo()) {
            things.push((ammo, 4 + rng.index(8) as u32));
        }
        // Many carry more than what they had in hand.
        let (odds, luck) = match npc.role {
            Role::Chief | Role::King | Role::Captain => (1.0, 1.0),
            Role::Skeleton | Role::Pirate => (0.35, 0.45),
            Role::Noble | Role::Prophet => (0.8, 0.8),
            Role::Zombie => (0.35, 0.45),
            Role::Bandit | Role::Robber(_) | Role::Cultist | Role::Guard => (0.35, 0.25),
            _ => (0.08, 0.1),
        };
        if rng.unit() < odds {
            things.push((Item::found(rng, luck), 1));
        }
        if npc.role == Role::Cultist
            && let Some(spell) = npc.spell.filter(|_| rng.unit() < 0.3)
        {
            things.push((Item::Book(spell), 1));
        }
        match npc.role {
            Role::Magician => things.extend(npc.stock.iter().take(2).map(|&book| (book, 1))),
            Role::Noble => things.push((Item::Coin, 60)),
            Role::Peddler => {
                things.extend([(Item::Bandage, 2), (Item::Bread, 3), (Item::IronIngot, 1)])
            }
            Role::Chief | Role::Captain => things.push((Item::Coin, 40)),
            _ if rng.unit() < 0.5 => {
                things.push((
                    [Item::Bread, Item::Bandage, Item::Apple, Item::Mushroom][rng.index(4)],
                    1,
                ));
            }
            _ => {}
        }
        if rng.unit() < 0.15 {
            things.push((Item::Potion(Brew::ALL[rng.index(Brew::ALL.len())]), 1));
        }
        // The same things lie together.
        let mut pile: Vec<(Item, u32)> = Vec::new();
        for (item, count) in things {
            match pile.iter_mut().find(|there| there.0 == item) {
                Some(there) => there.1 += count,
                None => pile.push((item, count)),
            }
        }
        commands.entity(target).insert(Loot(pile));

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
        let passing = is_passing(npc.group) && npc.side != Side::Friend;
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
        stock: stock(role, 0, &mut terrain::Rng::new(1)),
        spell: None,
        claws: None,
        pace: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn most_bandits_fight_hand_to_hand() {
        let shoots = |item: &&Item| item.weapon().unwrap().style.ammo().is_some();
        assert_eq!(BANDIT_ARMS.iter().filter(shoots).count(), 2);
        assert!(!BANDIT_ARMS[..11].iter().any(|item| shoots(&item)));
    }

    #[test]
    fn the_dead_never_shoot() {
        let mut rng = terrain::Rng::new(5);
        for arm in ZOMBIE_ARMS.into_iter().flatten() {
            for grade in Grade::ALL {
                let weapon = arm.unique(&mut rng, grade).weapon().unwrap();
                assert!(weapon.style.ammo().is_none(), "{arm:?} shoots");
            }
        }
    }
}
