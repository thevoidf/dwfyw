//! The shape and colouring of the land, as pure functions of position.
//! The map is a fixed size and always the same.

use bevy::prelude::*;
use std::sync::LazyLock;

/// Half the width of the square map, in metres.
pub const HALF_SIZE: f32 = 100.0;
/// How far from the centre the player may walk. Hills hide the edge beyond it.
pub const WALK_LIMIT: f32 = 86.0;

/// A place where the ground is levelled for building.
pub struct Site {
    pub center: Vec2,
    pub radius: f32,
}

pub const VILLAGE: Site = Site { center: Vec2::new(46.0, 4.0), radius: 22.0 };
/// An old building in the woods, never empty for long.
pub const RUIN: Site = Site { center: Vec2::new(-46.0, -44.0), radius: 8.0 };
/// The bandits' camp.
pub const CAMP: Site = Site { center: Vec2::new(-50.0, 46.0), radius: 11.0 };
const SITES: [&Site; 3] = [&VILLAGE, &RUIN, &CAMP];

impl Site {
    /// 1 on the site, falling to 0 some way outside it.
    pub fn cover(&self, x: f32, z: f32) -> f32 {
        1.0 - smoothstep(self.radius, self.radius + 13.0, self.center.distance(Vec2::new(x, z)))
    }

    pub fn contains(&self, p: Vec3) -> bool {
        self.center.distance(p.xz()) < self.radius
    }

    pub fn ground(&self) -> Vec3 {
        on_ground(self.center.x, self.center.y)
    }
}

/// Dirt paths, as lines from place to place.
const PATHS: &[[Vec2; 2]] = &[
    [VILLAGE.center, Vec2::new(22.0, -2.0)],
    [Vec2::new(22.0, -2.0), Vec2::new(2.0, 3.0)],
    [Vec2::new(2.0, 3.0), Vec2::new(-20.0, -12.0)],
    [Vec2::new(-20.0, -12.0), RUIN.center],
    [Vec2::new(2.0, 3.0), Vec2::new(-22.0, 22.0)],
    [Vec2::new(-22.0, 22.0), CAMP.center],
];

/// Distance to the middle of the nearest path, in metres.
pub fn path_distance(x: f32, z: f32) -> f32 {
    // Let the paths wander instead of running dead straight.
    let p = Vec2::new(x, z);
    let p = p + (Vec2::new(fbm(p / 13.0, 80), fbm(p / 13.0, 84)) - 0.5) * 7.0;
    PATHS
        .iter()
        .map(|[a, b]| {
            let t = ((p - a).dot(b - a) / a.distance_squared(*b)).clamp(0.0, 1.0);
            p.distance(a.lerp(*b, t))
        })
        .fold(f32::MAX, f32::min)
}

pub fn on_ground(x: f32, z: f32) -> Vec3 {
    Vec3::new(x, height(x, z), z)
}

/// Small deterministic random number generator (splitmix64).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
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

fn wild_height(x: f32, z: f32) -> f32 {
    let p = Vec2::new(x, z);
    let rolling = (fbm(p / 42.0, 1) - 0.5) * 11.0;
    let edge = x.abs().max(z.abs());
    let ridge = smoothstep(66.0, HALF_SIZE, edge) * (12.0 + 9.0 * fbm(p / 20.0, 9));
    rolling + ridge
}

pub fn height(x: f32, z: f32) -> f32 {
    static LEVELS: LazyLock<[f32; 3]> =
        LazyLock::new(|| SITES.map(|s| wild_height(s.center.x, s.center.y).min(6.0)));
    let mut h = wild_height(x, z);
    for (site, level) in SITES.iter().zip(*LEVELS) {
        h = h.lerp(level, site.cover(x, z));
    }
    h
}

pub fn normal(x: f32, z: f32) -> Vec3 {
    let e = 0.5;
    Vec3::new(height(x - e, z) - height(x + e, z), 2.0 * e, height(x, z - e) - height(x, z + e))
        .normalize()
}

/// 0 where everything is green, 1 where autumn has fully arrived.
pub fn autumn(x: f32, z: f32) -> f32 {
    smoothstep(0.46, 0.60, fbm(Vec2::new(x, z) / 34.0, 21))
}

/// 1 in the dead patches of the forest.
pub fn withered(x: f32, z: f32) -> f32 {
    // The start is spared, so that the first view of the world is a lively one.
    let spared = smoothstep(18.0, 40.0, Vec2::new(x, z).length());
    smoothstep(0.58, 0.68, fbm(Vec2::new(x, z) / 30.0, 47)) * spared
}

/// How thick the forest is, 0..1. The east is left as open meadow, where the
/// village will go, and there is a small clearing around the start.
pub fn forest(x: f32, z: f32) -> f32 {
    let clearing = smoothstep(5.0, 13.0, Vec2::new(x, z).length());
    let west = 1.0 - 0.93 * smoothstep(12.0, 38.0, x);
    let built = SITES.iter().map(|s| s.cover(x, z)).fold(0.0, f32::max);
    let path = smoothstep(1.6, 3.0, path_distance(x, z));
    clearing
        * west
        * path
        * (1.0 - smoothstep(0.1, 0.5, built))
        * (0.45 + 0.75 * fbm(Vec2::new(x, z) / 18.0, 33)).min(1.0)
}

/// How bare and trodden the ground is, 0..1.
pub fn trodden(x: f32, z: f32) -> f32 {
    let p = Vec2::new(x, z);
    let path = 1.0 - smoothstep(0.7, 2.0, path_distance(x, z));
    let ragged = smoothstep(0.38, 0.58, fbm(p / 4.0, 71));
    let yard = VILLAGE.cover(x, z).max(CAMP.cover(x, z)).max(RUIN.cover(x, z) * 0.7);
    path.max(smoothstep(0.7, 1.0, yard) * ragged)
}

/// Ground colour in linear RGB.
pub fn ground_color(x: f32, z: f32) -> Vec3 {
    let p = Vec2::new(x, z);
    let green =
        Vec3::new(0.095, 0.135, 0.040).lerp(Vec3::new(0.155, 0.175, 0.060), fbm(p / 6.0, 60));
    let gold =
        Vec3::new(0.255, 0.165, 0.065).lerp(Vec3::new(0.215, 0.105, 0.045), fbm(p / 5.0, 61));
    let dead = Vec3::new(0.170, 0.145, 0.105);
    let earth = Vec3::new(0.150, 0.108, 0.072);

    let mut color = green.lerp(gold, autumn(x, z) * 0.75);
    color = color.lerp(dead, withered(x, z) * 0.85);
    // Bare earth on steep slopes, paths and scattered worn patches.
    let steep = smoothstep(0.90, 0.78, normal(x, z).y);
    let worn = smoothstep(0.60, 0.72, fbm(p / 9.0, 77)) * 0.6;
    color = color.lerp(earth, steep.max(worn).max(trodden(x, z)));
    color * (0.95 + 0.5 * fbm(p / 1.7, 90))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walkable_area_is_not_too_steep() {
        let limit = WALK_LIMIT as i32;
        let steepest = (-limit..=limit)
            .flat_map(|x| (-limit..=limit).map(move |z| normal(x as f32, z as f32).y))
            .fold(1.0, f32::min);
        assert!(steepest > 0.6, "steepest ground normal: {steepest}");
    }

    #[test]
    fn map_mixes_green_autumn_and_withered_areas() {
        let points = || (-80..80).flat_map(|x| (-80..80).map(move |z| (x as f32, z as f32)));
        let share = |test: &dyn Fn(f32, f32) -> bool| {
            points().filter(|&(x, z)| test(x, z)).count() as f32 / points().count() as f32
        };
        let green = share(&|x, z| autumn(x, z) < 0.3 && withered(x, z) < 0.3);
        let gold = share(&|x, z| autumn(x, z) > 0.7);
        let dead = share(&|x, z| withered(x, z) > 0.5);
        println!("green {green}, autumn {gold}, withered {dead}");
        assert!(green > 0.25 && gold > 0.15 && dead > 0.02);
    }

    #[test]
    fn building_sites_are_level() {
        for site in SITES {
            let level = site.ground().y;
            for i in 0..32 {
                let p = site.center + Vec2::from_angle(i as f32 * 0.2) * site.radius * 0.95;
                assert!((height(p.x, p.y) - level).abs() < 0.01);
            }
        }
    }
}
