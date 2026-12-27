//! Trades people live by. Nobody picks one: whoever does the work gets better
//! at it. Farming is here too, from breaking the ground to the harvest.

use crate::{
    Layer, Life, Screen,
    comfort::Slept,
    interact::{InteractSystems, Target},
    items::{Crop, Inventory, Item},
    meshes::MeshBuilder,
    player::{Controls, Notices},
    story::Story,
    terrain::{self, Rng, on_ground},
    textures::Materials,
    unique::{GEAR, Grade},
    world::Meadow,
};
use avian3d::prelude::*;
use bevy::prelude::*;

pub fn plugin(app: &mut App) {
    app.init_resource::<Trades>()
        .add_message::<Till>()
        .add_systems(Startup, make_plants)
        .add_systems(OnEnter(Screen::Playing), |mut trades: ResMut<Trades>| {
            *trades = Trades::default();
        })
        .add_systems(
            Update,
            (break_ground, tend, grow)
                .chain()
                .after(InteractSystems)
                .run_if(in_state(Screen::Playing)),
        );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trade {
    Smithing,
    Farming,
    Woodcutting,
    Mining,
}

impl Trade {
    pub const ALL: [Self; 4] = [Self::Smithing, Self::Farming, Self::Woodcutting, Self::Mining];

    fn person(self) -> &'static str {
        match self {
            Self::Smithing => "smith",
            Self::Farming => "farmer",
            Self::Woodcutting => "woodcutter",
            Self::Mining => "miner",
        }
    }
}

/// How much of each trade the player has practised.
#[derive(Resource, Default)]
pub struct Trades([f32; 4]);

const RANKS: [&str; 4] = ["no", "an apprentice", "a journeyman", "a master"];
const NEEDED: [f32; 4] = [0.0, 6.0, 22.0, 60.0];

impl Trades {
    /// From 0, for someone who knows nothing, to 3 for a master.
    pub fn level(&self, trade: Trade) -> usize {
        NEEDED.iter().rposition(|&needed| self.0[trade as usize] >= needed).unwrap_or(0)
    }

    pub fn rank(&self, trade: Trade) -> String {
        format!("{} {}", RANKS[self.level(trade)], trade.person())
    }

    /// Adds experience. Says so if that brings a new rank.
    pub fn practise(&mut self, trade: Trade, amount: f32) -> Option<String> {
        let before = self.level(trade);
        self.0[trade as usize] += amount;
        (self.level(trade) > before).then(|| format!("You are now {}", self.rank(trade)))
    }

    /// Someone shows the player how it is done.
    pub fn teach(&mut self, trade: Trade) -> Option<String> {
        self.practise(trade, NEEDED[1])
    }

    /// What comes off the anvil. Beginners make ordinary things.
    pub fn forge(&self, item: Item, rng: &mut Rng) -> Item {
        if !GEAR.contains(&item) {
            return item;
        }
        let lucky = rng.unit() < 0.35;
        let grade = match (self.level(Trade::Smithing), lucky) {
            (0, _) | (1, false) => return item,
            (1, true) | (2, false) => Grade::Fine,
            (2, true) | (3, false) => Grade::Rare,
            _ => Grade::Fabled,
        };
        item.unique(rng, grade)
    }
}

/// Someone digs into the ground here with a hoe.
#[derive(Message)]
pub struct Till(pub Vec3);

/// A bed of soil, and what grows on it.
#[derive(Component, Default)]
pub struct Plot {
    pub crop: Option<Crop>,
    /// 1 when it can be harvested.
    pub growth: f32,
    drawn: Option<(Crop, bool)>,
}

const PLOT: f32 = 1.3;
/// Seconds from sowing to harvest.
const GROWING: f32 = 240.0;

#[derive(Resource)]
struct Plants {
    soil: Handle<Mesh>,
    /// While green, and when ripe.
    crops: Vec<[Handle<Mesh>; 2]>,
}

#[derive(Component)]
struct Growing;

fn make_plants(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    let earth = Vec3::new(0.085, 0.055, 0.036);
    let mut soil = MeshBuilder::default();
    for i in 0..4 {
        // Ridges with furrows in between.
        let z = (i as f32 - 1.5) * PLOT / 4.0;
        let p = |x: f32, y: f32| Vec3::new(x * PLOT * 0.49, y, z);
        let ridge = [p(-1.0, 0.0), p(-0.5, 0.012), p(0.1, 0.0), p(0.6, 0.014), p(1.0, 0.0)];
        soil.limb(&ridge, &[0.06, 0.13, 0.125, 0.135, 0.06], 8, earth * (0.9 + 0.08 * i as f32));
    }
    let crops = Crop::ALL.map(|crop| {
        [0.5, 1.0].map(|age| {
            let mut m = MeshBuilder::default();
            plant(&mut m, crop, age);
            meshes.add(m.build())
        })
    });
    let soil = meshes.add(soil.build());
    commands.insert_resource(Plants { soil, crops: crops.into() });
}

/// Several plants of a kind together.
pub fn plant(m: &mut MeshBuilder, crop: Crop, age: f32) {
    let mut rng = Rng::new(crop as u64 + 60);
    let green = Vec3::new(0.10, 0.19, 0.045);
    let leaf = |m: &mut MeshBuilder, from: Vec3, to: Vec3, wide: f32, color: Vec3| {
        let d = to - from;
        let side = Vec3::new(-d.z, 0.0, d.x).normalize_or(Vec3::X) * wide;
        let n = (Vec3::Y + d.with_y(0.0) * 0.5).normalize();
        let middle = from + d * 0.55 + Vec3::Y * wide * 0.4;
        let a = m.vertex(from, n, color * 0.6, Vec2::ZERO);
        let b = m.vertex(middle - side, n, color, Vec2::ZERO);
        let c = m.vertex(middle + side, n, color, Vec2::X);
        let e = m.vertex(to, n, color * 1.2, Vec2::ONE);
        m.triangle(a, b, c);
        m.triangle(b, e, c);
    };
    let ripe = age > 0.9;
    match crop {
        Crop::Wheat => {
            let color = if ripe { Vec3::new(0.46, 0.32, 0.11) } else { green * 1.2 };
            for _ in 0..42 {
                let root = Vec3::new(rng.range(-0.5, 0.5), 0.0, rng.range(-0.5, 0.5));
                let tip = root
                    + Vec3::new(rng.range(-0.1, 0.1), rng.range(0.65, 0.9), rng.range(-0.1, 0.1));
                leaf(m, root, tip, 0.012, color);
                if ripe {
                    m.limb(
                        &[tip - Vec3::Y * 0.05, tip + Vec3::Y * 0.05],
                        &[0.013, 0.004],
                        4,
                        color * 1.2,
                    );
                }
            }
        }
        Crop::Turnip | Crop::Cabbage => {
            for i in 0..4 {
                let at = Vec3::new([-0.3, 0.3][i % 2], 0.0, [-0.3, 0.3][i / 2])
                    + Vec3::new(rng.range(-0.05, 0.05), 0.0, rng.range(-0.05, 0.05));
                let cabbage = crop == Crop::Cabbage;
                if ripe && cabbage {
                    m.ellipsoid(
                        at + Vec3::Y * 0.1,
                        Vec3::new(0.12, 0.11, 0.12),
                        Vec3::new(0.20, 0.30, 0.12),
                    );
                } else if ripe {
                    m.ellipsoid(
                        at + Vec3::Y * 0.04,
                        Vec3::new(0.075, 0.075, 0.075),
                        Vec3::new(0.50, 0.33, 0.42),
                    );
                }
                for j in 0..8 {
                    let out = Vec2::from_angle(j as f32 * 0.785 + i as f32) * rng.range(0.16, 0.22);
                    let (tall, wide) = if cabbage { (0.13, 0.085) } else { (0.26, 0.035) };
                    let tip = at + Vec3::new(out.x, tall * rng.range(0.8, 1.2), out.y);
                    let shade = if cabbage { Vec3::new(0.13, 0.22, 0.09) } else { green };
                    leaf(m, at, tip, wide, shade);
                }
            }
        }
    }
}

/// Whether anything could be grown at a place.
fn fertile(x: f32, z: f32) -> bool {
    terrain::sandy(x, z) < 0.4
        && terrain::trodden(x, z) < 0.5
        && terrain::forest(x, z) < 0.45
        && terrain::normal(x, z).y > 0.93
        && terrain::height(x, z) > 0.5
        && !crate::world::indoors(x, z)
}

fn break_ground(
    mut commands: Commands,
    mut tills: MessageReader<Till>,
    plots: Query<&Transform, With<Plot>>,
    plants: Res<Plants>,
    materials: Res<Materials>,
    mut meadow: ResMut<Meadow>,
    mut notices: ResMut<Notices>,
    mut trades: ResMut<Trades>,
) {
    for &Till(at) in tills.read() {
        // In rows, so that a field looks like one.
        let p = (at.xz() / PLOT).round() * PLOT;
        if plots.iter().any(|t| t.translation.xz().distance(p) < PLOT * 0.7) {
            continue;
        }
        if !fertile(p.x, p.y) || (on_ground(p.x, p.y).y - at.y + 0.9).abs() > 1.2 {
            notices.push("Nothing would grow here");
            continue;
        }
        let slope = Quat::from_rotation_arc(Vec3::Y, terrain::normal(p.x, p.y));
        commands.spawn((
            Life,
            Name::new("Field"),
            Plot::default(),
            Mesh3d(plants.soil.clone()),
            MeshMaterial3d(materials.soil.clone()),
            Transform::from_translation(on_ground(p.x, p.y)).with_rotation(slope),
            Collider::cuboid(PLOT, 0.5, PLOT),
            CollisionLayers::new(Layer::Item, LayerMask::NONE),
        ));
        meadow.mow(p, PLOT * 0.75);
        notices.0.extend(trades.practise(Trade::Farming, 0.4).map(|text| (text, 0.0)));
    }
}

/// Sowing and harvesting.
#[allow(clippy::too_many_arguments)]
fn tend(
    keys: Res<ButtonInput<KeyCode>>,
    controls: Res<Controls>,
    target: Res<Target>,
    mut plots: Query<&mut Plot>,
    mut bag: ResMut<Inventory>,
    mut trades: ResMut<Trades>,
    mut story: ResMut<Story>,
    mut notices: ResMut<Notices>,
) {
    if !controls.active() || !keys.just_pressed(KeyCode::KeyE) {
        return;
    }
    let Some(mut plot) = target.0.and_then(|t| plots.get_mut(t).ok()) else { return };
    let Some(crop) = plot.crop else {
        // Whichever seed there is most of.
        let seeds = Crop::ALL.into_iter().max_by_key(|&c| bag.count(Item::Seeds(c))).unwrap();
        if bag.take(Item::Seeds(seeds), 1) {
            plot.crop = Some(seeds);
            plot.growth = 0.0;
            notices.push(format!("You sow {}", Item::Seeds(seeds).name().to_lowercase()));
        } else {
            notices.push("You have no seed. Millers and merchants sell it");
        }
        return;
    };
    if plot.growth < 1.0 {
        notices.push("It isn't ripe yet");
        return;
    }
    plot.crop = None;
    let level = trades.level(Trade::Farming);
    let count = 2 + story.rng.index(2 + level) as u32;
    let seeds = 1 + story.rng.index(2) as u32;
    for (item, count) in [(Item::Produce(crop), count), (Item::Seeds(crop), seeds)] {
        bag.add(item, count);
        notices.push(format!("+{}", item.many(count)));
    }
    notices.0.extend(trades.practise(Trade::Farming, 1.5).map(|text| (text, 0.0)));
}

fn grow(
    mut commands: Commands,
    mut plots: Query<(Entity, &mut Plot, Option<&Children>)>,
    mut stalks: Query<&mut Transform, With<Growing>>,
    plants: Res<Plants>,
    materials: Res<Materials>,
    trades: Res<Trades>,
    mut slept: MessageReader<Slept>,
    time: Res<Time>,
) {
    let seconds = time.delta_secs() + slept.read().map(|s| s.0).sum::<f32>();
    let skill = 1.0 + 0.2 * trades.level(Trade::Farming) as f32;
    for (entity, mut plot, children) in &mut plots {
        if plot.crop.is_some() {
            plot.growth = (plot.growth + seconds * skill / GROWING).min(1.0);
        }
        let look = plot.crop.map(|crop| (crop, plot.growth >= 1.0));
        if plot.drawn != look {
            plot.drawn = look;
            commands.entity(entity).despawn_children();
            if let Some((crop, ripe)) = look {
                commands.spawn((
                    Growing,
                    Mesh3d(plants.crops[crop as usize][ripe as usize].clone()),
                    MeshMaterial3d(materials.plain.clone()),
                    Transform::from_xyz(0.0, 0.08, 0.0).with_scale(size(plot.growth)),
                    ChildOf(entity),
                ));
            }
        } else if let Some(children) = children {
            for &child in children {
                if let Ok(mut stalk) = stalks.get_mut(child) {
                    stalk.scale = size(plot.growth);
                }
            }
        }
    }
}

fn size(growth: f32) -> Vec3 {
    Vec3::new(0.6 + 0.4 * growth, 0.12 + 0.88 * growth, 0.6 + 0.4 * growth)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn practice_makes_a_master() {
        let mut trades = Trades::default();
        let mut rng = Rng::new(2);
        assert_eq!(trades.forge(Item::IronSword, &mut rng), Item::IronSword);
        let news: Vec<_> = (0..70).filter_map(|_| trades.practise(Trade::Smithing, 1.0)).collect();
        assert_eq!(news.len(), 3, "{news:?}");
        assert_eq!(trades.level(Trade::Smithing), 3);
        assert_eq!(trades.level(Trade::Farming), 0);
        assert!(matches!(trades.forge(Item::IronSword, &mut rng), Item::Unique(_)));
        assert_eq!(trades.forge(Item::IronIngot, &mut rng), Item::IronIngot);
    }

    #[test]
    fn there_is_land_to_farm_near_the_village_and_on_the_meadow() {
        for (x, z) in [(-165.0, 8.0), (20.0, 5.0)] {
            let spots = (-25..25).flat_map(|i| (-25..25).map(move |j| (i as f32, j as f32)));
            let good = spots.filter(|(i, j)| fertile(x + i, z + j)).count();
            assert!(good > 250, "only {good} m² near {x}, {z}");
        }
    }
}
