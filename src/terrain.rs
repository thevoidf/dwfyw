//! The shape and colouring of the land, as pure functions of position.
//! The map is a fixed size and always the same.

use bevy::prelude::*;

/// Half the width of the square map, in metres.
pub const HALF_SIZE: f32 = 100.0;
/// How far from the centre the player may walk. Hills hide the edge beyond it.
pub const WALK_LIMIT: f32 = 86.0;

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

pub fn height(x: f32, z: f32) -> f32 {
    let p = Vec2::new(x, z);
    let rolling = (fbm(p / 42.0, 1) - 0.5) * 11.0;
    let edge = x.abs().max(z.abs());
    let ridge = smoothstep(66.0, HALF_SIZE, edge) * (12.0 + 9.0 * fbm(p / 20.0, 9));
    rolling + ridge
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
    clearing * west * (0.45 + 0.75 * fbm(Vec2::new(x, z) / 18.0, 33)).min(1.0)
}

/// Ground colour in linear RGB.
pub fn ground_color(x: f32, z: f32) -> Vec3 {
    let p = Vec2::new(x, z);
    let green =
        Vec3::new(0.075, 0.150, 0.026).lerp(Vec3::new(0.130, 0.205, 0.040), fbm(p / 6.0, 60));
    let gold =
        Vec3::new(0.270, 0.155, 0.035).lerp(Vec3::new(0.240, 0.085, 0.022), fbm(p / 5.0, 61));
    let dead = Vec3::new(0.150, 0.118, 0.075);
    let earth = Vec3::new(0.105, 0.070, 0.043);

    let mut color = green.lerp(gold, autumn(x, z) * 0.8);
    color = color.lerp(dead, withered(x, z) * 0.85);
    // Bare earth on steep slopes and in scattered worn patches.
    let steep = smoothstep(0.90, 0.78, normal(x, z).y);
    let worn = smoothstep(0.60, 0.72, fbm(p / 9.0, 77)) * 0.55;
    color = color.lerp(earth, steep.max(worn));
    color * (0.85 + 0.3 * fbm(p / 1.7, 90))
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
}
