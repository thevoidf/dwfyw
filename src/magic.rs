//! Spells. Anyone who reads the book can cast them. No two books are alike:
//! what a spell is called and does follows from a number.

use crate::{
    Layer, Life, Screen,
    interact::{Afflict, Ailments, Burst, Harm, Health, Hurt},
    items::Inventory,
    npc::{Npc, Side},
    people::Character,
    player::{Controls, Notices, Player, PlayerSystems},
    terrain::Rng,
    textures::Materials,
    unique::{Grade, Power},
    world::Models,
};
use avian3d::{math::*, prelude::*};
use bevy::{light::NotShadowCaster, prelude::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum School {
    Fire,
    Poison,
    Holy,
    /// The only one that isn't thrown at anybody.
    Heal,
}

impl School {
    pub const ALL: [Self; 4] = [Self::Fire, Self::Poison, Self::Holy, Self::Heal];
    /// Those that hurt people.
    pub const THROWN: [Self; 3] = [Self::Fire, Self::Poison, Self::Holy];

    fn harm(self) -> Harm {
        match self {
            Self::Fire => Harm::Fire,
            Self::Poison => Harm::Poison,
            Self::Holy | Self::Heal => Harm::Holy,
        }
    }

    pub fn color(self) -> Vec3 {
        match self {
            Self::Fire => Vec3::new(1.0, 0.32, 0.05),
            Self::Poison => Vec3::new(0.25, 0.75, 0.10),
            Self::Holy => Vec3::new(1.0, 0.86, 0.50),
            Self::Heal => Vec3::new(0.55, 0.95, 0.70),
        }
    }
}

/// Something a spell does on top of flying at people and hurting them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Twist {
    Bursting,
    Threefold,
    Driving,
    Swift,
    Gentle,
    Draining,
    Lingering,
}

const TWISTS: [Twist; 7] = [
    Twist::Bursting,
    Twist::Threefold,
    Twist::Driving,
    Twist::Swift,
    Twist::Gentle,
    Twist::Draining,
    Twist::Lingering,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Spell {
    pub school: School,
    pub grade: Grade,
    seed: u32,
}

/// What a spell comes down to.
#[derive(Clone, Copy, Debug)]
pub struct Working {
    pub damage: f32,
    pub cost: f32,
    pub speed: f32,
    pub bolts: u32,
    /// How far around the place it hits it hurts others.
    pub burst: f32,
    /// Damage each second afterwards, and for how many seconds.
    pub lasting: (f32, f32),
    pub push: f32,
    /// Health it gives whoever casts it.
    pub mends: f32,
}

impl Spell {
    pub fn looks() -> impl Iterator<Item = Self> {
        School::ALL.into_iter().map(|school| Self { school, grade: Grade::Worn, seed: 0 })
    }

    /// The one whose book looks the same.
    pub fn look(self) -> Self {
        Self { grade: Grade::Worn, seed: 0, ..self }
    }

    pub fn roll(rng: &mut Rng, school: Option<School>, grade: Grade) -> Self {
        let school = school.unwrap_or(School::THROWN[rng.index(3)]);
        Self { school, grade, seed: 1 + rng.index((1 << 24) - 1) as u32 }
    }

    fn rng(self) -> Rng {
        Rng::new(((self.seed as u64) << 8) ^ self.school as u64 ^ ((self.grade as u64) << 40))
    }

    /// All different.
    pub fn twists(self) -> Vec<Twist> {
        let mut rng = self.rng();
        let mut left = TWISTS.to_vec();
        if self.school == School::Heal {
            left = vec![Twist::Gentle, Twist::Draining];
        }
        (0..left.len().min(self.grade as usize))
            .map(|_| left.remove(rng.index(left.len())))
            .collect()
    }

    pub fn working(self) -> Working {
        let mut rng = Rng::new(self.rng().index(1 << 24) as u64 ^ 0xF00D);
        let strength = self.grade.strength(&mut rng);
        let (damage, lasting, mends) = match self.school {
            School::Fire => (24.0, (3.0, 3.0), 0.0),
            School::Poison => (9.0, (5.0, 6.0), 0.0),
            School::Holy => (19.0, (0.0, 0.0), 6.0),
            School::Heal => (0.0, (0.0, 0.0), 30.0 * strength),
        };
        let mut w = Working {
            damage: damage * strength,
            cost: rng.range(17.0, 26.0),
            speed: rng.range(17.0, 25.0),
            bolts: (self.school != School::Heal) as u32,
            burst: 0.0,
            lasting: (lasting.0 * strength, lasting.1),
            push: 3.0,
            mends,
        };
        if self.school == School::Heal {
            w.cost *= 1.5;
        }
        for twist in self.twists() {
            match twist {
                Twist::Bursting => w.burst = 3.2,
                Twist::Threefold => {
                    w.bolts = 3;
                    w.damage *= 0.55;
                }
                Twist::Driving => w.push = 11.0,
                Twist::Swift => w.speed *= 1.8,
                Twist::Gentle => w.cost *= 0.6,
                Twist::Draining => w.mends += 9.0,
                Twist::Lingering => {
                    w.lasting = (w.lasting.0.max(3.0) * 1.3, w.lasting.1.max(3.0) * 1.5);
                }
            }
        }
        w
    }

    pub fn name(self) -> String {
        let mut rng = Rng::new(self.rng().index(1 << 24) as u64 ^ 0xCAFE);
        let mut pick = |from: &[&'static str]| from[rng.index(from.len())];
        let what = match self.school {
            School::Fire => pick(&["Ember", "Tongue", "Furnace", "Pyre", "Cinder", "Candle"]),
            School::Poison => pick(&["Breath", "Bile", "Blight", "Nightshade", "Toad", "Fever"]),
            School::Holy => pick(&["Psalm", "Light", "Judgement", "Vesper", "Lance", "Mercy"]),
            School::Heal => pick(&["Balm", "Comfort", "Hands", "Well", "Bread", "Dawn"]),
        };
        let how = pick(&[
            "Weeping",
            "Hungry",
            "Quiet",
            "Crooked",
            "Ninth",
            "Unkind",
            "Patient",
            "Hollow",
            "Laughing",
            "Bitter",
            "Drowned",
            "Sleepless",
        ]);
        let whose = pick(&[
            "Saint Odo",
            "the Leper King",
            "Hildegund",
            "the Burnt Monk",
            "Prague",
            "Brother Anselm",
            "the Seven Sisters",
            "Toledo",
            "the Blind Abbot",
            "Mother Holle",
            "Saint Vitus",
            "the Hanged Man",
        ]);
        match self.grade {
            Grade::Worn => format!("{how} {what}"),
            Grade::Fine => format!("{what} of {whose}"),
            _ => format!("{how} {what} of {whose}"),
        }
    }

    pub fn about(self) -> String {
        let w = self.working();
        let mut about = match self.school {
            School::Heal => vec!["Heal, stops bleeding and poison".to_string()],
            _ => vec![format!("{:?}, damage {:.0}", self.school, w.damage)],
        };
        if w.lasting.0 > 0.0 {
            about.push(format!("{:.0} more over {:.0} s", w.lasting.0 * w.lasting.1, w.lasting.1));
        }
        if w.mends > 0.0 {
            about.push(format!("heals you {:.0}", w.mends));
        }
        about.extend(self.twists().iter().filter_map(|t| {
            Some(
                match t {
                    Twist::Bursting => "bursts",
                    Twist::Threefold => "three at once",
                    Twist::Driving => "throws people back",
                    Twist::Swift => "very fast",
                    Twist::Gentle => "easy to cast",
                    Twist::Draining | Twist::Lingering => return None,
                }
                .to_string(),
            )
        }));
        about.join(", ")
    }

    pub fn price(self) -> u32 {
        [45, 80, 150, 280][self.grade as usize]
    }
}

/// What the player has learnt from books.
#[derive(Resource)]
pub struct Magic {
    pub known: Vec<Spell>,
    chosen: usize,
    /// Strength left for casting, up to 100. Comes back by itself.
    pub power: f32,
    wait: f32,
}

/// Someone lets go of a spell.
#[derive(Message, Clone, Copy)]
pub struct Throw {
    pub by: Entity,
    pub from: Vec3,
    pub look: Quat,
    pub spell: Spell,
    /// How much of its full strength it has.
    pub share: f32,
}

impl Default for Magic {
    fn default() -> Self {
        Self { known: Vec::new(), chosen: 0, power: 100.0, wait: 0.0 }
    }
}

impl Magic {
    pub fn chosen(&self) -> Option<Spell> {
        self.known.get(self.chosen).copied()
    }

    /// Makes one of the known spells the active one.
    pub fn choose(&mut self, i: usize) {
        self.chosen = i.min(self.known.len().saturating_sub(1));
    }

    /// Returns false if it was known already.
    pub fn learn(&mut self, spell: Spell) -> bool {
        if self.known.contains(&spell) {
            return false;
        }
        self.known.push(spell);
        self.chosen = self.known.len() - 1;
        true
    }

    fn pay(&mut self, spell: Spell) -> bool {
        let cost = spell.working().cost;
        let enough = self.power >= cost;
        if enough {
            self.power -= cost;
        }
        enough
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Magic>()
        .add_message::<Throw>()
        .add_systems(OnEnter(Screen::Playing), |mut magic: ResMut<Magic>| {
            *magic = Magic::default();
        })
        .add_systems(
            Update,
            (cast, release, travel).chain().after(PlayerSystems).run_if(in_state(Screen::Playing)),
        );
}

/// A spell on its way to someone.
#[derive(Component)]
struct Bolt {
    way: Dir3,
    by: Entity,
    age: f32,
    spell: Spell,
    share: f32,
}

#[allow(clippy::too_many_arguments)]
fn cast(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    controls: Res<Controls>,
    bag: Res<Inventory>,
    mut magic: ResMut<Magic>,
    mut notices: ResMut<Notices>,
    player: Single<(Entity, &Player, &mut Character, &Transform, &mut Health)>,
    mut bursts: MessageWriter<Burst>,
    mut throws: MessageWriter<Throw>,
    mut ailments: ResMut<Ailments>,
    time: Res<Time>,
) {
    let dt = time.delta_secs();
    let focus = if bag.warded(Power::Focus) { 1.7 } else { 1.0 };
    magic.power = (magic.power + 6.0 * focus * dt).min(100.0);
    magic.wait -= dt;
    if !controls.active() || magic.known.is_empty() {
        return;
    }
    if keys.just_pressed(KeyCode::KeyR) {
        magic.chosen = (magic.chosen + 1) % magic.known.len();
    }
    let wanted = mouse.just_pressed(MouseButton::Right) || keys.just_pressed(KeyCode::KeyQ);
    let (me, player, mut body, at, mut health) = player.into_inner();
    let Some(spell) = magic.chosen().filter(|_| wanted && magic.wait <= 0.0 && !body.dead) else {
        return;
    };
    let heals = spell.school == School::Heal;
    if heals && health.now >= health.max && ailments.of(me).next().is_none() {
        notices.push("You aren't hurt");
        return;
    }
    if !magic.pay(spell) {
        notices.push("You are too weary to cast that");
        return;
    }
    magic.wait = 0.45;
    body.gesture = 0.5;
    let working = spell.working();
    let look = player.look(&body);
    let eye = Player::eye(at);
    let color = spell.school.color();
    if working.mends > 0.0 && health.now < health.max {
        health.heal(working.mends);
        bursts.write(Burst { at: at.translation, away: Vec3::Y, color: color * 0.7, count: 8 });
    }
    if heals {
        ailments.cure(me);
        return;
    }
    // Leaves the left hand.
    let from = eye + look * Vec3::new(-0.22, -0.18, -0.6);
    throws.write(Throw { by: me, from, look, spell, share: 1.0 });
}

fn release(
    mut commands: Commands,
    mut throws: MessageReader<Throw>,
    models: Res<Models>,
    materials: Res<Materials>,
) {
    for &Throw { by, from, look, spell, share } in throws.read() {
        let bolts = spell.working().bolts;
        let color = spell.school.color();
        for i in 0..bolts {
            let spread = (i as f32 - (bolts - 1) as f32 / 2.0) * -0.10;
            let way = look * Quat::from_rotation_y(spread) * Dir3::NEG_Z;
            commands.spawn((
                Life,
                Name::new("Spell"),
                Bolt { way, by, age: 0.0, spell, share },
                Mesh3d(models.flames.clone()),
                MeshMaterial3d(materials.magic(spell.school).clone()),
                // Tail first.
                Transform::from_translation(from)
                    .with_rotation(Quat::from_rotation_arc(Vec3::NEG_Y, *way))
                    .with_scale(Vec3::splat(0.28)),
                NotShadowCaster,
                PointLight {
                    color: Color::linear_rgb(color.x, color.y, color.z),
                    intensity: 600_000.0 / bolts as f32,
                    range: 11.0,
                    ..default()
                },
            ));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn travel(
    mut commands: Commands,
    mut bolts: Query<(Entity, &mut Bolt, &mut Transform), Without<Character>>,
    people: Query<(Entity, &Character, &Transform, Option<&Npc>)>,
    space: SpatialQuery,
    mut hurt: MessageWriter<Hurt>,
    mut afflict: MessageWriter<Afflict>,
    mut bursts: MessageWriter<Burst>,
    time: Res<Time>,
) {
    for (entity, mut bolt, mut at) in &mut bolts {
        let working = bolt.spell.working();
        let step = working.speed * time.delta_secs();
        bolt.age += time.delta_secs();
        let filter = SpatialQueryFilter::from_mask([Layer::World, Layer::Person])
            .with_excluded_entities([bolt.by]);
        let hit = space.cast_shape(
            &Collider::sphere(0.12),
            at.translation.real(),
            Quat::IDENTITY,
            bolt.way,
            &ShapeCastConfig::from_max_distance(step),
            &filter,
        );
        if let Some(hit) = hit {
            let point = at.translation + *bolt.way * hit.distance;
            let kind = bolt.spell.school.harm();
            // Those who came together don't harm each other.
            let caster = people.get(bolt.by).ok().and_then(|p| p.3).map(|npc| npc.group);
            for (who, body, there, npc) in &people {
                let struck = who == hit.entity;
                // A burst spares whoever cast it, and their friends.
                let near = there.translation.distance(point) < working.burst
                    && who != bolt.by
                    && match caster {
                        Some(_) => npc.is_none_or(|npc| npc.side == Side::Friend || npc.hostile()),
                        None => npc.is_some_and(|npc| {
                            npc.side != Side::Friend && (npc.role.fights() || npc.hostile())
                        }),
                    };
                let companion = caster.is_some() && npc.map(|npc| npc.group) == caster;
                if body.dead || companion || !(struck || near) {
                    continue;
                }
                let share = bolt.share * if struck { 1.0 } else { 0.6 };
                let push = working.push;
                hurt.write(Hurt { kind, push, ..Hurt::new(who, bolt.by, working.damage * share) });
                let (per_second, seconds) = working.lasting;
                let per_second = per_second * bolt.share;
                if per_second > 0.0 {
                    afflict.write(Afflict { target: who, by: bolt.by, kind, per_second, seconds });
                }
            }
            let count = if working.burst > 0.0 { 46 } else { 18 };
            let color = bolt.spell.school.color();
            bursts.write(Burst { at: point, away: -*bolt.way, color, count });
            commands.entity(entity).despawn();
        } else if bolt.age > 2.5 {
            commands.entity(entity).despawn();
        } else {
            at.translation += *bolt.way * step;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spells_are_learnt_once_and_cost_power() {
        let mut rng = Rng::new(1);
        let [fire, holy] = [School::Fire, School::Holy]
            .map(|school| Spell::roll(&mut rng, Some(school), Grade::Worn));
        let mut magic = Magic::default();
        assert_eq!(magic.chosen(), None);
        assert!(magic.learn(fire) && !magic.learn(fire));
        assert!(magic.learn(holy));
        assert_eq!(magic.chosen(), Some(holy));
        let mut casts = 0;
        while magic.pay(fire) {
            casts += 1;
        }
        assert!((3..=5).contains(&casts), "{casts}");
    }

    #[test]
    fn healing_is_never_thrown_and_never_found_by_chance() {
        let mut rng = Rng::new(3);
        for grade in Grade::ALL {
            let heal = Spell::roll(&mut rng, Some(School::Heal), grade).working();
            assert!(heal.bolts == 0 && heal.damage == 0.0 && heal.mends >= 20.0, "{heal:?}");
            assert_ne!(Spell::roll(&mut rng, None, grade).school, School::Heal);
        }
    }

    #[test]
    fn spells_differ_and_better_ones_do_more() {
        let mut rng = Rng::new(5);
        let mut known = Vec::new();
        for grade in Grade::ALL {
            for _ in 0..50 {
                let spell = Spell::roll(&mut rng, None, grade);
                assert_eq!(spell.twists().len(), grade as usize);
                let w = spell.working();
                assert!(w.damage > 3.0 && w.cost < 40.0 && w.speed > 10.0, "{w:?}");
                known.push(format!("{} {}", spell.name(), spell.about()));
            }
        }
        known.sort();
        known.dedup();
        assert!(known.len() > 190, "{}", known.len());
    }
}
