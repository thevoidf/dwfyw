//! The shape and covering of the land, as functions of position. The map is
//! always the same. It is made by `art/land.py` and read from `assets/land.bin`.
//! Far in the east begins whatever world is behind a portal: see `realm.rs`.

use crate::realm;
use bevy::prelude::*;
use std::{path::PathBuf, sync::LazyLock};

/// Size of the map in metres. The middle of the mainland is at the origin, and
/// +X is east.
pub const WIDE: usize = 896;
pub const TALL: usize = 768;
/// The north-western corner of the map.
pub const CORNER: Vec2 = Vec2::new(-512.0, -384.0);
/// The land around the start, between the four that each have their own season.
pub const MIDDLE: [Vec2; 2] = [Vec2::new(-256.0, -128.0), Vec2::new(256.0, 128.0)];
/// Everything west and north of this belongs to the island.
const SOUND: Vec2 = Vec2::new(-290.0, 150.0);
/// How far people may walk on the mainland, and on the island. Hills hide the
/// edge beyond it, or the sea does.
const WALK: [(Vec2, Vec2); 2] = [
    (Vec2::new(-288.0, -370.0), Vec2::new(370.0, 370.0)),
    (Vec2::new(-490.0, -90.0), Vec2::new(-310.0, 90.0)),
];
/// Nobody goes into water that is deeper than this.
const WADE: f32 = -0.9;
/// Where a new life begins: on the road, just inside the woods.
pub const START: Vec2 = Vec2::new(-128.0, -1.0);

/// A place where the ground is levelled for building. These match `art/land.py`.
pub struct Site {
    pub center: Vec2,
    pub radius: f32,
}

const fn site(x: f32, z: f32, radius: f32) -> Site {
    Site { center: Vec2::new(x, z), radius }
}

pub const VILLAGE: Site = site(-165.0, 8.0, 30.0);
/// The king's city, on its hill at the far end of the road.
pub const CITY: Site = site(192.0, 0.0, 50.0);
/// An old chapel in the woods, never empty for long.
pub const RUIN: Site = site(-62.0, -70.0, 9.0);
/// The bandits' camp.
pub const CAMP: Site = site(-78.0, 72.0, 13.0);
/// The middle of the island in the west, and about how far it is to the shore.
pub const ISLE: Site = site(-400.0, 0.0, 62.0);
/// Inns, mills and forsaken houses along the road.
pub const INNS: [Site; 2] = [site(-66.0, 15.0, 9.0), site(62.0, -15.0, 9.0)];
pub const MILLS: [Site; 2] = [site(-2.0, -24.0, 6.0), site(32.0, 26.0, 6.0)];
pub const FORSAKEN: [Site; 2] = [site(-106.0, -18.0, 6.0), site(104.0, 21.0, 6.0)];
// Spring
pub const ORCHARD: Site = site(-118.0, -222.0, 26.0);
pub const ABBEY: Site = site(-28.0, -192.0, 15.0);
pub const WATERMILL: Site = site(-124.0, -262.0, 4.0);
/// Where a faith has made its home among very old stones.
pub const STONES: Site = site(-150.0, -332.0, 9.0);
// Summer
pub const MARKET: Site = site(-110.0, 232.0, 30.0);
pub const HARBOUR: Site = site(-204.0, 280.0, 16.0);
pub const MANOR: Site = site(-18.0, 290.0, 14.0);
/// Smugglers land here.
pub const COVE: Site = site(-86.0, 308.0, 9.0);
// Fall
pub const HUNTERS: Site = site(150.0, 226.0, 24.0);
pub const BARROWS: Site = site(252.0, 290.0, 14.0);
/// A church that the bog has swallowed.
pub const SUNKEN: Site = site(112.0, 306.0, 9.0);
pub const RING: Site = site(318.0, 206.0, 9.0);
// Winter
pub const MINERS: Site = site(216.0, -206.0, 26.0);
pub const MINE: Site = site(146.0, -298.0, 10.0);
pub const HOSPICE: Site = site(324.0, -66.0, 10.0);
/// Nobody alive has held this castle for a long time.
pub const OLD_KEEP: Site = site(304.0, -328.0, 16.0);

pub const SITES: [&Site; 26] = [
    &VILLAGE,
    &CITY,
    &RUIN,
    &CAMP,
    &INNS[0],
    &INNS[1],
    &MILLS[0],
    &MILLS[1],
    &FORSAKEN[0],
    &FORSAKEN[1],
    &ORCHARD,
    &ABBEY,
    &WATERMILL,
    &STONES,
    &MARKET,
    &HARBOUR,
    &MANOR,
    &COVE,
    &HUNTERS,
    &BARROWS,
    &SUNKEN,
    &RING,
    &MINERS,
    &MINE,
    &HOSPICE,
    &OLD_KEEP,
];

/// Where the track to the standing stones crosses the river, flowing west.
pub const BRIDGE: Vec2 = Vec2::new(-150.0, -272.0);
/// The middle of the frozen lake, how far the ice reaches, and its level.
pub const LAKE: (Vec2, Vec2, f32) = (Vec2::new(286.0, -250.0), Vec2::new(40.0, 25.0), 13.0);
/// The same for the pools of the bog.
pub const BOG: (Vec2, Vec2, f32) = (Vec2::new(112.0, 306.0), Vec2::new(38.0, 21.0), 1.35);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crop {
    Wheat,
    Lavender,
    Vines,
}

/// How big fields are, and how far their grid is turned.
pub const FIELD: Vec2 = Vec2::new(26.0, 17.0);
pub const FIELD_TURN: f32 = 0.35;
/// Column and row in that grid. These match `art/land.py`.
pub const FIELDS: [(i32, i32, Crop); 16] = [
    (0, 10, Crop::Wheat),
    (-2, 11, Crop::Wheat),
    (-1, 11, Crop::Wheat),
    (-4, 12, Crop::Wheat),
    (-1, 12, Crop::Wheat),
    (3, 11, Crop::Wheat),
    (-4, 16, Crop::Wheat),
    (0, 11, Crop::Lavender),
    (0, 12, Crop::Lavender),
    (-4, 14, Crop::Lavender),
    (3, 14, Crop::Vines),
    (4, 14, Crop::Vines),
    (4, 15, Crop::Vines),
    (4, 16, Crop::Vines),
    (1, 15, Crop::Vines),
    (1, 16, Crop::Vines),
];

/// A land where it is always the same time of the year.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Season {
    Spring,
    Summer,
    Fall,
    Winter,
}

impl Season {
    pub const ALL: [Self; 4] = [Self::Spring, Self::Summer, Self::Fall, Self::Winter];

    /// Which one it is somewhere. Around the start it is none of them.
    pub fn at(p: Vec2) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.share(p.x, p.y) > 0.5)
    }

    /// How much of this season there is, 0..1.
    pub fn share(self, x: f32, z: f32) -> f32 {
        if realm::beyond(x) {
            return 0.0;
        }
        let (x, z) = ((x - CORNER.x) / 4.0, (z - CORNER.y) / 4.0);
        between(x, z, YEAR, |i| LAND.year[i][self as usize] as f32 / 255.0)
    }

    /// Opposite corners of the land it lies in.
    pub fn bounds(self) -> [Vec2; 2] {
        let (x, z) = match self {
            Self::Spring => ((-215.0, 20.0), (-345.0, -140.0)),
            Self::Summer => ((-215.0, 20.0), (140.0, 335.0)),
            Self::Fall => ((30.0, 340.0), (140.0, 340.0)),
            Self::Winter => ((40.0, 340.0), (-340.0, -140.0)),
        };
        [Vec2::new(x.0, z.0), Vec2::new(x.1, z.1)]
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Spring => "The Land of Spring",
            Self::Summer => "The Land of Summer",
            Self::Fall => "The Land of Fall",
            Self::Winter => "The Land of Winter",
        }
    }
}

/// Where a point is in the grid of fields.
fn in_grid(p: Vec2) -> Vec2 {
    let (s, c) = FIELD_TURN.sin_cos();
    Vec2::new(p.x * c + p.y * s, -p.x * s + p.y * c)
}

/// What is grown somewhere, and how far along and across the field that is.
pub fn crop(x: f32, z: f32) -> Option<(Crop, Vec2)> {
    // Most of the map is nowhere near.
    if !(150.0..340.0).contains(&z) || !(-230.0..80.0).contains(&x) {
        return None;
    }
    let p = in_grid(Vec2::new(x, z));
    let cell = (p / FIELD).floor();
    let (_, _, crop) = FIELDS.iter().find(|f| f.0 == cell.x as i32 && f.1 == cell.y as i32)?;
    let at = p - cell * FIELD;
    let edge = at.min(FIELD - at).min_element();
    (edge > 1.0).then_some((*crop, at))
}

/// How deep in snow it is, 0..1.
pub fn snowy(x: f32, z: f32) -> f32 {
    smoothstep(0.25, 0.6, Season::Winter.share(x, z))
}

impl Site {
    /// 1 on the site, falling to 0 some way outside it.
    pub fn cover(&self, x: f32, z: f32) -> f32 {
        let d = self.center.distance(Vec2::new(x, z));
        1.0 - smoothstep(self.radius, self.radius * 1.35 + 8.0, d)
    }

    pub fn contains(&self, p: Vec3) -> bool {
        self.center.distance(p.xz()) < self.radius
    }

    pub fn ground(&self) -> Vec3 {
        on_ground(self.center.x, self.center.y)
    }
}

/// How built up a place is, 0..1.
pub fn built(x: f32, z: f32) -> f32 {
    SITES.iter().map(|s| s.cover(x, z)).fold(0.0, f32::max)
}

/// Whether people can get to a point, staying `margin` away from the edge.
pub fn inside(p: Vec2, margin: f32) -> bool {
    if realm::beyond(p.x) {
        return p.distance(realm::CENTER) < realm::WALK - margin;
    }
    let (low, high) = WALK[on_island(p) as usize];
    p == p.clamp(low + margin, high - margin)
}

pub fn on_island(p: Vec2) -> bool {
    p.x < SOUND.x && p.y.abs() < SOUND.y
}

/// A point far from any edge, on the same land.
pub fn heartland(p: Vec2) -> Vec2 {
    if realm::beyond(p.x) {
        return realm::CENTER;
    }
    if on_island(p) {
        return ISLE.center;
    }
    Season::at(p).map_or(Vec2::ZERO, |season| {
        let [low, high] = season.bounds();
        (low + high) / 2.0
    })
}

/// Where somebody ends up who goes from one point to another. They don't leave
/// the map or walk into deep water, unless they stand on something.
pub fn keep_inside(from: Vec2, to: Vec2, on_foot: bool) -> Vec2 {
    let to = if realm::beyond(from.x) {
        realm::CENTER + (to - realm::CENTER).clamp_length_max(realm::WALK)
    } else {
        let (low, high) = WALK[on_island(from) as usize];
        to.clamp(low, high)
    };
    let deeper = |p: Vec2| {
        let now = height(p.x, p.y);
        now < WADE && now < height(from.x, from.y)
    };
    if !on_foot || !deeper(to) {
        return to;
    }
    // Along the shore they may go on.
    let ways = [Vec2::new(to.x, from.y), Vec2::new(from.x, to.y)];
    ways.into_iter().find(|&p| !deeper(p)).unwrap_or(from)
}

/// Where the land ends, going from a point in some direction.
pub fn shore(from: Vec2, way: Vec2) -> Vec2 {
    let steps = (0..800).map(|i| from + way.normalize() * i as f32 * 0.25);
    steps.into_iter().find(|p| height(p.x, p.y) < 0.25).unwrap_or(from)
}

/// Where a file from `assets` is.
pub fn asset(path: &str) -> PathBuf {
    let root = std::env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from).or_else(|| {
        std::env::current_exe().ok().and_then(|exe| exe.parent().map(|p| p.to_owned()))
    });
    root.unwrap_or_default().join("assets").join(path)
}

/// What covers the ground, as counted in the file.
#[derive(Clone, Copy)]
enum Cover {
    Leaves,
    Road,
    Rock,
    Sand,
    Autumn,
    Withered,
    Forest,
    Lush,
}

pub struct Land {
    heights: Vec<f32>,
    /// Every half metre: see `Cover`.
    pub covers: Vec<[u8; 8]>,
    /// Every four metres: how much of each season it is.
    pub year: Vec<[u8; 4]>,
}

/// Width and height of the grid of covers.
pub const COVERS: [usize; 2] = [WIDE * 2 + 1, TALL * 2 + 1];
/// Width and height of the grid of seasons.
pub const YEAR: [usize; 2] = [WIDE / 4 + 1, TALL / 4 + 1];

pub static LAND: LazyLock<Land> = LazyLock::new(|| {
    let path = asset("land.bin");
    let data = std::fs::read(&path)
        .unwrap_or_else(|e| panic!("can't read {}: {e}. Make it with art/land.py", path.display()));
    let word = |i: usize| <[u8; 4]>::try_from(&data[i * 4..i * 4 + 4]).unwrap();
    let count = (WIDE + 1) * (TALL + 1);
    let covers = 8 + count * 4;
    let sizes = [u32::from_le_bytes(word(0)), u32::from_le_bytes(word(1))];
    assert_eq!(sizes, [WIDE as u32 + 1, TALL as u32 + 1], "land.bin is for another map");
    let year = covers + COVERS[0] * COVERS[1] * 8;
    assert_eq!(data.len(), year + YEAR[0] * YEAR[1] * 4, "land.bin is damaged");
    Land {
        heights: (0..count).map(|i| f32::from_le_bytes(word(i + 2))).collect(),
        covers: data[covers..year].chunks_exact(8).map(|c| c.try_into().unwrap()).collect(),
        year: data[year..].chunks_exact(4).map(|c| c.try_into().unwrap()).collect(),
    }
});

/// Reads between the points of a grid.
fn between(x: f32, z: f32, [cols, rows]: [usize; 2], at: impl Fn(usize) -> f32) -> f32 {
    let (x, z) = (x.clamp(0.0, cols as f32 - 1.001), z.clamp(0.0, rows as f32 - 1.001));
    let (i, j) = (x as usize, z as usize);
    let k = j * cols + i;
    let near = at(k).lerp(at(k + 1), x.fract());
    let far = at(k + cols).lerp(at(k + cols + 1), x.fract());
    near.lerp(far, z.fract())
}

fn cover(x: f32, z: f32, kind: Cover) -> f32 {
    if realm::beyond(x) {
        let spot = realm::spot(x, z);
        return match kind {
            Cover::Road => spot.road,
            Cover::Rock => spot.rock,
            Cover::Lush => spot.lush,
            _ => 0.0,
        };
    }
    let (x, z) = ((x - CORNER.x) * 2.0, (z - CORNER.y) * 2.0);
    between(x, z, COVERS, |i| LAND.covers[i][kind as usize] as f32 / 255.0)
}

pub fn height(x: f32, z: f32) -> f32 {
    if realm::beyond(x) {
        return realm::spot(x, z).height;
    }
    let (x, z) = (x - CORNER.x, z - CORNER.y);
    between(x, z, [WIDE + 1, TALL + 1], |i| LAND.heights[i])
}

pub fn normal(x: f32, z: f32) -> Vec3 {
    let e = 0.7;
    Vec3::new(height(x - e, z) - height(x + e, z), 2.0 * e, height(x, z - e) - height(x, z + e))
        .normalize()
}

pub fn on_ground(x: f32, z: f32) -> Vec3 {
    Vec3::new(x, height(x, z), z)
}

/// Whether a point is on the frozen lake.
pub fn on_ice(x: f32, z: f32) -> bool {
    let (middle, half, level) = LAKE;
    let far = (Vec2::new(x, z) - middle) / half;
    far.length() < 1.3 && height(x, z) < level + 0.06
}

/// 0 where everything is green, 1 where autumn has fully arrived.
pub fn autumn(x: f32, z: f32) -> f32 {
    cover(x, z, Cover::Autumn)
}

/// 1 in the dead patches of the forest.
pub fn withered(x: f32, z: f32) -> f32 {
    cover(x, z, Cover::Withered)
}

/// How thick the forest is, 0..1.
pub fn forest(x: f32, z: f32) -> f32 {
    cover(x, z, Cover::Forest)
}

/// How bare and trodden the ground is, 0..1.
pub fn trodden(x: f32, z: f32) -> f32 {
    cover(x, z, Cover::Road)
}

/// How well grass grows, 0..1. None grows on rock, sand or paths.
pub fn grassy(x: f32, z: f32) -> f32 {
    let bare = cover(x, z, Cover::Rock).max(cover(x, z, Cover::Sand)).max(trodden(x, z));
    let shaded = 1.0 - 0.6 * cover(x, z, Cover::Leaves);
    let lush = (cover(x, z, Cover::Lush) * 2.3 - 0.05).clamp(0.0, 1.0);
    // Only a few stalks reach out of the snow, and none out of the ice.
    let buried = if on_ice(x, z) { 1.0 } else { 0.96 * snowy(x, z) };
    lush * shaded * (1.0 - bare).powi(2) * (1.0 - 0.55 * withered(x, z)) * (1.0 - buried)
}

/// How thickly fallen leaves cover the ground, 0..1.
pub fn littered(x: f32, z: f32) -> f32 {
    cover(x, z, Cover::Leaves)
}

/// How much sand there is, 0..1.
pub fn sandy(x: f32, z: f32) -> f32 {
    cover(x, z, Cover::Sand)
}

/// Colour of the grass in linear RGB. The ground's shader tints turf alike.
pub fn grass_color(x: f32, z: f32) -> Vec3 {
    if realm::beyond(x) {
        return realm::grass() * (0.75 + 0.5 * cover(x, z, Cover::Lush));
    }
    let green = Vec3::new(0.100, 0.150, 0.038);
    let gold = Vec3::new(0.265, 0.185, 0.070);
    let dead = Vec3::new(0.200, 0.170, 0.115);
    let fresh = Vec3::new(0.085, 0.190, 0.030);
    let dry = Vec3::new(0.250, 0.215, 0.070);
    let green = green
        .lerp(fresh, Season::Spring.share(x, z) * 0.8)
        .lerp(dry, Season::Summer.share(x, z) * 0.65);
    let green = green.lerp(gold * 0.9, snowy(x, z));
    let color = green.lerp(gold, autumn(x, z) * 0.75).lerp(dead, withered(x, z) * 0.85);
    color * (0.75 + 0.5 * cover(x, z, Cover::Lush))
}

/// Small deterministic random number generator (splitmix64).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// Another one, for things that should leave this one's numbers as they are.
    pub fn fork(&self, salt: u64) -> Self {
        Self((self.0 ^ salt.wrapping_mul(0xD6E8_FEB8_6659_FD93)).rotate_left(23))
    }

    /// Uniform in 0..1.
    pub fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn range(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.unit()
    }

    pub fn index(&mut self, len: usize) -> usize {
        ((self.unit() * len as f32) as usize).min(len - 1)
    }

    /// Uniformly distributed direction.
    pub fn direction(&mut self) -> Vec3 {
        let y = self.range(-1.0, 1.0);
        let angle = self.range(0.0, std::f32::consts::TAU);
        let r = (1.0 - y * y).sqrt();
        Vec3::new(r * angle.cos(), y, r * angle.sin())
    }
}

fn lattice(x: i32, z: i32, seed: u32) -> f32 {
    let mut h = seed
        .wrapping_add((x as u32).wrapping_mul(0x9E37_79B1))
        .wrapping_add((z as u32).wrapping_mul(0x85EB_CA77));
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) >> 8) as f32 / (1u32 << 24) as f32
}

/// Smooth value noise in 0..1.
fn noise(p: Vec2, seed: u32) -> f32 {
    let cell = p.floor();
    let f = p - cell;
    let f = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let (x, z) = (cell.x as i32, cell.y as i32);
    let near = lattice(x, z, seed).lerp(lattice(x + 1, z, seed), f.x);
    let far = lattice(x, z + 1, seed).lerp(lattice(x + 1, z + 1, seed), f.x);
    near.lerp(far, f.y)
}

/// Several layers of noise added together, in 0..1.
pub fn fbm(p: Vec2, seed: u32) -> f32 {
    let (mut sum, mut amplitude, mut total, mut p) = (0.0, 1.0, 0.0, p);
    for octave in 0..4 {
        sum += noise(p, seed + octave) * amplitude;
        total += amplitude;
        amplitude *= 0.45;
        p = p * 2.03 + 17.3;
    }
    sum / total
}

pub fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn points() -> impl Iterator<Item = (f32, f32)> {
        (-250..250)
            .step_by(2)
            .flat_map(|x| (-120..120).step_by(2).map(move |z| (x as f32, z as f32)))
    }

    /// Out of the middle to each season, and from one to the next.
    const ROADS: [&[(f32, f32)]; 7] = [
        &[
            (-62.0, -70.0),
            (-76.0, -80.0),
            (-84.0, -104.0),
            (-76.0, -138.0),
            (-92.0, -176.0),
            (-118.0, -218.0),
        ],
        &[
            (-168.0, 34.0),
            (-172.0, 70.0),
            (-160.0, 104.0),
            (-150.0, 140.0),
            (-130.0, 180.0),
            (-110.0, 226.0),
        ],
        &[
            (104.0, 16.0),
            (112.0, 56.0),
            (106.0, 96.0),
            (118.0, 134.0),
            (140.0, 176.0),
            (150.0, 220.0),
        ],
        &[
            (66.0, -2.0),
            (82.0, -24.0),
            (84.0, -60.0),
            (76.0, -100.0),
            (92.0, -138.0),
            (130.0, -172.0),
            (180.0, -190.0),
            (212.0, -202.0),
        ],
        &[(-118.0, -218.0), (-50.0, -232.0), (10.0, -246.0), (72.0, -222.0), (130.0, -172.0)],
        &[(-110.0, 226.0), (-40.0, 240.0), (40.0, 228.0), (100.0, 236.0), (150.0, 220.0)],
        &[
            (150.0, 220.0),
            (214.0, 212.0),
            (262.0, 166.0),
            (304.0, 90.0),
            (318.0, 10.0),
            (306.0, -80.0),
            (272.0, -150.0),
            (212.0, -202.0),
        ],
    ];

    /// The nearest trodden ground around a point.
    fn trail(p: Vec2) -> Vec2 {
        let around =
            (-14..=14).flat_map(|i| (-14..=14).map(move |j| Vec2::new(i as f32, j as f32)));
        let spots = around.map(|by| p + by * 0.5).filter(|q| trodden(q.x, q.y) > 0.35);
        spots.min_by(|a, b| a.distance(p).total_cmp(&b.distance(p))).unwrap_or(p)
    }

    #[test]
    fn every_season_can_be_reached_on_foot() {
        for road in ROADS {
            for pair in road.windows(2) {
                let [a, b] = [pair[0], pair[1]].map(Vec2::from);
                for i in 0..=(a.distance(b) as usize) {
                    let p = trail(a.move_towards(b, i as f32));
                    assert!(trodden(p.x, p.y) > 0.3, "the road stops at {p}");
                    assert!(height(p.x, p.y) > 0.4, "the road is under water at {p}");
                    assert!(normal(p.x, p.y).y > 0.80, "the road is steep at {p}");
                    assert!(inside(p, 0.0), "nobody may go to {p}");
                }
            }
        }
    }

    #[test]
    fn seasons_lie_around_the_middle() {
        assert!(Season::at(START).is_none() && Season::at(CITY.center).is_none());
        for (site, season) in [
            (&ORCHARD, Season::Spring),
            (&ABBEY, Season::Spring),
            (&MARKET, Season::Summer),
            (&COVE, Season::Summer),
            (&HUNTERS, Season::Fall),
            (&BARROWS, Season::Fall),
            (&MINERS, Season::Winter),
            (&OLD_KEEP, Season::Winter),
        ] {
            assert_eq!(Season::at(site.center), Some(season), "at {}", site.center);
            let snow = snowy(site.center.x, site.center.y);
            assert_eq!(snow > 0.9, season == Season::Winter);
        }
    }

    #[test]
    fn the_river_can_only_be_crossed_on_the_bridge() {
        for x in [-190.0, -150.0, -90.0, -20.0, 40.0] {
            let deepest = (-330..-215).map(|z| height(x, z as f32)).fold(f32::MAX, f32::min);
            assert!(deepest < WADE, "the river is only {deepest} deep at {x}");
        }
        for side in [-1.0, 1.0] {
            let bank = BRIDGE + Vec2::Y * side * 11.5;
            let up = height(bank.x, bank.y);
            assert!((0.7..1.6).contains(&up), "the bridge ends {up} m up at {bank}");
        }
    }

    /// A point of a field, from where `crop` says it is.
    fn field_point(column: i32, row: i32, at: Vec2) -> Vec2 {
        let p = Vec2::new(column as f32, row as f32) * FIELD + at;
        let (s, c) = FIELD_TURN.sin_cos();
        Vec2::new(p.x * c - p.y * s, p.x * s + p.y * c)
    }

    #[test]
    fn fields_are_level_and_have_no_trees() {
        for (column, row, what) in FIELDS {
            let spots = (0..9).map(|i| {
                let at = Vec2::new((i % 3) as f32, (i / 3) as f32) * 0.4 + 0.1;
                field_point(column, row, at * FIELD)
            });
            for p in spots {
                assert_eq!(crop(p.x, p.y).map(|c| c.0), Some(what), "at {p}");
                assert!(forest(p.x, p.y) < 0.02 && normal(p.x, p.y).y > 0.9, "at {p}");
                assert!(built(p.x, p.y) < 0.9 && height(p.x, p.y) > 1.0, "at {p}");
            }
        }
        assert!(crop(START.x, START.y).is_none());
    }

    #[test]
    fn the_road_can_be_walked_from_the_sea_to_the_castle() {
        // Always some way on at walking pace, within a few metres of the last.
        let mut z: f32 = 8.0;
        for x in -190..205 {
            let x = x as f32;
            let best = (-8..=8)
                .map(|i| z + i as f32 * 0.25)
                .max_by(|a, b| trodden(x, *a).total_cmp(&trodden(x, *b)))
                .unwrap();
            assert!(trodden(x, best) > 0.4, "the road stops at {x}, {best}");
            assert!(normal(x, best).y > 0.88, "the road is steep at {x}, {best}");
            assert!(height(x, best) > 0.3, "the road is under water at {x}, {best}");
            z = best;
        }
    }

    #[test]
    fn map_mixes_green_autumn_and_withered_areas() {
        let woods: Vec<_> = points().filter(|p| forest(p.0, p.1) > 0.2).collect();
        let share = |test: &dyn Fn(f32, f32) -> bool| {
            woods.iter().filter(|p| test(p.0, p.1)).count() as f32 / woods.len() as f32
        };
        let green = share(&|x, z| autumn(x, z) < 0.4 && withered(x, z) < 0.3);
        let gold = share(&|x, z| autumn(x, z) > 0.6);
        let dead = share(&|x, z| withered(x, z) > 0.5);
        assert!(
            green > 0.2 && gold > 0.2 && dead > 0.02,
            "green {green}, autumn {gold}, withered {dead}"
        );
    }

    #[test]
    fn woods_meadow_woods_then_city() {
        let share = |from: i32, to: i32| {
            let spots: Vec<_> =
                (from..to).flat_map(|x| (-50..50).map(move |z| (x as f32, z as f32))).collect();
            spots.iter().map(|p| forest(p.0, p.1)).sum::<f32>() / spots.len() as f32
        };
        let (first, meadow, second) = (share(-115, -50), share(-15, 60), share(90, 125));
        assert!(first > 4.0 * meadow && second > 4.0 * meadow, "{first} {meadow} {second}");
        assert!(CITY.ground().y > VILLAGE.ground().y + 8.0);
        assert!(height(-235.0, 0.0) < -1.0, "no sea");
    }

    #[test]
    fn the_island_is_dry_and_nobody_walks_there() {
        let shores = (0..24).map(|i| shore(ISLE.center, Vec2::from_angle(i as f32 * TAU / 24.0)));
        for p in shores {
            let far = p.distance(ISLE.center);
            assert!((38.0..88.0).contains(&far), "the shore at {p} is {far} m out");
        }
        assert!(height(-280.0, 0.0) < -4.0, "no sea in between");
        // Someone who keeps walking west from the village stops at the water.
        let mut at = Vec2::new(-200.0, 10.0);
        for _ in 0..4000 {
            at = keep_inside(at, at - Vec2::X * 0.05, true);
        }
        assert!(height(at.x, at.y) > WADE - 0.1 && at.x > -220.0, "walked to {at}");
    }

    #[test]
    fn building_sites_are_level() {
        for site in SITES {
            let level = site.ground().y;
            for i in 0..32 {
                let p = site.center + Vec2::from_angle(i as f32 * 0.2) * site.radius * 0.8;
                let off = height(p.x, p.y) - level;
                assert!(off.abs() < 0.45, "{} is off by {off} at {p}", site.center);
            }
        }
    }
}
