//! The worlds behind portals. A number decides everything about one: how its
//! land lies, what grows there, what lives there and what it is called. No two
//! are alike. While somebody is in one, `terrain.rs` asks here about everything
//! that is far enough in the east, where nothing else is. What happens there is
//! in `portal.rs`.

use crate::{
    beast::Species,
    items::{Item, Style, Weapon},
    magic::{School, Spell},
    meshes::{MeshBuilder, Ring},
    people::{Hair, Look, Outfit},
    terrain::{Rng, fbm, smoothstep},
    unique::{Grade, Power},
};
use bevy::prelude::*;
use std::{
    cell::RefCell,
    f32::consts::{PI, TAU},
    sync::{
        Arc, RwLock,
        atomic::{AtomicU32, Ordering},
    },
};

/// Everything east of this belongs to the world behind a portal.
pub const BEYOND: f32 = 2000.0;
/// The middle of such a world, and how far it is from there to the edge.
pub const CENTER: Vec2 = Vec2::new(3000.0, 0.0);
pub const HALF: usize = 128;
/// How far from the middle people may go.
pub const WALK: f32 = 112.0;
const ROW: usize = HALF * 2 + 1;
/// No slope that people can get to is steeper, so nobody is ever stuck.
const STEEP: f32 = 0.75;

/// The one that somebody is in, and how often that has changed.
static HERE: RwLock<Option<Arc<Realm>>> = RwLock::new(None);
static CHANGES: AtomicU32 = AtomicU32::new(0);

thread_local! {
    /// The same again. Every blade of grass asks many times, on all threads at
    /// once, which would spend most of its time waiting for the lock.
    static KNOWN: RefCell<(u32, Option<Arc<Realm>>)> = const { RefCell::new((0, None)) };
}

/// Makes a world the one that `terrain.rs` knows about, or forgets it.
pub fn enter(realm: Option<Arc<Realm>>) {
    *HERE.write().unwrap() = realm;
    CHANGES.fetch_add(1, Ordering::Release);
}

fn here<T: Default>(ask: impl FnOnce(&Realm) -> T) -> T {
    KNOWN.with_borrow_mut(|(when, realm)| {
        let now = CHANGES.load(Ordering::Acquire);
        if *when != now {
            (*when, *realm) = (now, HERE.read().unwrap().clone());
        }
        realm.as_ref().map(|realm| ask(realm)).unwrap_or_default()
    })
}

/// Whether a point is not in the main world.
pub fn beyond(x: f32) -> bool {
    x > BEYOND
}

/// What is known about a point, or zeros if there is no world.
pub fn spot(x: f32, z: f32) -> Spot {
    here(|realm| realm.spot(x, z))
}

pub fn grass() -> Vec3 {
    here(|realm| realm.colors.grass)
}

/// What comes out of those who live there.
pub fn blood() -> Vec3 {
    here(|realm| realm.colors.glow * 0.35)
}

#[derive(Clone, Copy, Default)]
pub struct Spot {
    pub height: f32,
    /// How trodden, rocky and overgrown it is, 0..1.
    pub road: f32,
    pub rock: f32,
    pub lush: f32,
}

impl Spot {
    fn lerp(self, to: Self, t: f32) -> Self {
        Self {
            height: self.height.lerp(to.height, t),
            road: self.road.lerp(to.road, t),
            rock: self.rock.lerp(to.rock, t),
            lush: self.lush.lerp(to.lush, t),
        }
    }
}

/// Linear colours that go together. Those that glow go beyond 1.
#[derive(Clone, Copy, Debug)]
pub struct Colors {
    pub ground: Vec3,
    pub grass: Vec3,
    pub path: Vec3,
    pub rock: Vec3,
    pub stem: Vec3,
    pub cap: Vec3,
    pub glow: Vec3,
    pub spark: Vec3,
    /// What the air scatters, with a mean of 1.
    pub sky: Vec3,
    pub sun: Vec3,
    pub water: Vec3,
}

/// Hue in turns.
fn hue(h: f32, s: f32, v: f32) -> Vec3 {
    let wave = |shift: f32| (((h + shift).rem_euclid(1.0) * 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
    Vec3::ONE.lerp(Vec3::new(wave(0.0), wave(2.0 / 3.0), wave(1.0 / 3.0)), s) * v
}

impl Colors {
    pub fn new(seed: u64) -> Self {
        let mut rng = Rng::new(seed).fork(1);
        let h = rng.unit();
        // Plants stand out from the ground, and what glows from both.
        let plant = h + [0.33, 0.5, 0.62][rng.index(3)] + rng.range(-0.05, 0.05);
        let glow = h + [0.18, 0.45, 0.75][rng.index(3)] + rng.range(-0.05, 0.05);
        let sky = h + rng.range(0.2, 0.8);
        let air = hue(sky, rng.range(0.7, 0.95), 1.0) + 0.06;
        Self {
            ground: hue(h, rng.range(0.35, 0.7), rng.range(0.14, 0.27)),
            grass: hue(h + rng.range(-0.08, 0.08), rng.range(0.5, 0.8), rng.range(0.16, 0.30)),
            path: hue(h + 0.05, 0.22, rng.range(0.26, 0.40)),
            rock: hue(h + 0.5, 0.35, rng.range(0.13, 0.28)),
            stem: hue(plant + 0.08, rng.range(0.2, 0.5), rng.range(0.25, 0.50)),
            cap: hue(plant, rng.range(0.6, 0.88), rng.range(0.32, 0.6)),
            glow: hue(glow, 0.94, 1.5),
            spark: hue(glow + 0.12, 0.75, 1.4),
            sky: air / air.element_sum() * 3.0,
            sun: hue(sky + 0.5, rng.range(0.0, 0.16), 1.0),
            water: hue(sky + rng.range(-0.15, 0.15), 0.7, 0.14),
        }
    }
}

/// What shapes the land.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Hills,
    Terraces,
    Craters,
    Spikes,
    Lagoon,
    Dunes,
}

impl Shape {
    const ALL: [Self; 6] =
        [Self::Hills, Self::Terraces, Self::Craters, Self::Spikes, Self::Lagoon, Self::Dunes];
}

pub struct Realm {
    pub seed: u64,
    pub name: String,
    pub shape: Shape,
    pub colors: Colors,
    /// Whether something lies in its hollows, up to a height of 0.
    pub flooded: bool,
    /// The way from one end to the other, about every metre.
    pub path: Vec<Vec3>,
    grid: Vec<Spot>,
}

/// A name in no language.
pub fn word(rng: &mut Rng) -> String {
    let mut pick = |from: &[&'static str]| from[rng.index(from.len())];
    let starts = ["V", "Osz", "Kr", "Ny", "Thr", "Il", "Mor", "Zh", "Ae", "Ur", "Qu", "Sk"];
    let middles = ["a", "o", "ae", "u", "ia", "oo", "y"];
    let ends = ["th", "rr", "mel", "zhar", "lun", "ghast", "nax", "vyr", "sh", "dral", "quill"];
    format!("{}{}{}", pick(&starts), pick(&middles), pick(&ends))
}

fn name(seed: u64) -> String {
    let mut rng = Rng::new(seed).fork(2);
    let word = word(&mut rng);
    let mut pick = |from: &[&'static str]| from[rng.index(from.len())];
    let how = pick(&[
        "Drowned",
        "Sleeping",
        "Inverted",
        "Patient",
        "Hollow",
        "Unfinished",
        "Second",
        "Quiet",
        "Forgotten",
        "Breathing",
        "Splintered",
        "Last",
    ]);
    let what = pick(&[
        "Garden", "Choir", "Shore", "Cradle", "Orchard", "Court", "Throat", "Meadow", "Mirror",
        "Harvest", "Archive", "Noon",
    ]);
    if how.len() % 2 == 0 { format!("The {how} {what}") } else { format!("The {what} of {word}") }
}

impl Realm {
    pub fn new(seed: u64) -> Self {
        let mut rng = Rng::new(seed).fork(3);
        let shape = Shape::ALL[rng.index(Shape::ALL.len())];
        let flooded = shape == Shape::Lagoon || rng.unit() < 0.35;
        let salt = rng.index(1 << 20) as u32;
        let at = |i: usize| Vec2::new((i % ROW) as f32, (i / ROW) as f32) - HALF as f32;

        let holes: Vec<(Vec2, f32)> = (0..16)
            .map(|_| {
                let p = Vec2::from_angle(rng.range(0.0, TAU)) * rng.unit().sqrt() * 110.0;
                (p, rng.range(9.0, 21.0))
            })
            .collect();
        let grain = Vec2::from_angle(rng.range(0.0, PI));
        let tall = rng.range(0.8, 1.25);
        // Noise stays near its middle. This spreads it out.
        let wave = |p: Vec2, wide: f32, salt: u32| {
            ((fbm(p / wide, salt) - 0.5) * 2.1 + 0.5).clamp(0.0, 1.0)
        };
        let raw = |p: Vec2| match shape {
            Shape::Hills => wave(p, 36.0, salt) * 20.0,
            Shape::Terraces => {
                let steps = wave(p, 48.0, salt) * 7.0;
                (steps.floor() + smoothstep(0.55, 1.0, steps.fract())) * 3.2
            }
            Shape::Craters => holes.iter().fold(wave(p, 40.0, salt) * 6.0, |h, (at, r)| {
                let d = at.distance(p) / r;
                let bowl = (d * d - 1.0).max(-0.85) * 0.24 * r * (d < 1.0) as u8 as f32;
                let rim = 0.15 * r * (-(d - 1.0).powi(2) * 22.0).exp();
                h + bowl + rim
            }),
            Shape::Spikes => {
                wave(p, 34.0, salt) * 7.0 + smoothstep(0.60, 0.86, wave(p, 17.0, salt + 9)) * 15.0
            }
            Shape::Lagoon => wave(p, 27.0, salt) * 13.0,
            Shape::Dunes => {
                let q = Vec2::new(p.dot(grain) * 1.6, p.dot(grain.perp()) * 0.45);
                (1.0 - (wave(q, 30.0, salt) * 2.0 - 1.0).abs()).powi(2) * 12.0
            }
        };
        let mut heights: Vec<f32> = (0..ROW * ROW).map(|i| raw(at(i)) * tall).collect();
        // Either a part of it lies below the water, or nothing does.
        let mut sorted = heights.clone();
        sorted.sort_unstable_by(f32::total_cmp);
        let share = if shape == Shape::Lagoon { 0.46 } else { 0.24 };
        let low =
            if flooded { sorted[(sorted.len() as f32 * share) as usize] } else { sorted[0] - 1.0 };
        heights.iter_mut().for_each(|h| *h = (*h - low).max(-3.5));
        soften(&mut heights);

        let way = winding(&mut rng);
        let sample = |p: Vec2| {
            let q = (p + HALF as f32).clamp(Vec2::ZERO, Vec2::splat(ROW as f32 - 1.0));
            heights[q.y.round() as usize * ROW + q.x.round() as usize]
        };
        // It goes over hills and through hollows, but never steeply.
        let mut along: Vec<f32> = way.iter().map(|&p| sample(p).max(1.1)).collect();
        for _ in 0..6 {
            let old = along.clone();
            for (i, h) in along.iter_mut().enumerate() {
                let near = &old[i.saturating_sub(7)..(i + 8).min(old.len())];
                *h = near.iter().sum::<f32>() / near.len() as f32;
            }
        }
        let (first, last) = (way[0], way[way.len() - 1]);
        let mut grid = Vec::with_capacity(ROW * ROW);
        let nearest: Vec<(f32, usize)> = (0..ROW * ROW)
            .map(|i| {
                let p = at(i);
                let far = way.iter().map(|q| q.distance_squared(p)).enumerate();
                let (k, d) = far.min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
                (d.sqrt(), k)
            })
            .collect();
        for (h, &(d, k)) in heights.iter_mut().zip(&nearest) {
            // Around both ends there is more room.
            let ends = (k == 0) as u8 as f32 * 7.0 + (k + 1 == way.len()) as u8 as f32 * 12.0;
            *h = along[k].lerp(*h, smoothstep(2.6, 17.0, d - ends));
        }
        for (end, room) in [(first, 7.0), (last, 13.0)] {
            let level = if end == first { along[0] } else { along[along.len() - 1] };
            for (i, h) in heights.iter_mut().enumerate() {
                *h = level.lerp(*h, smoothstep(room, room + 14.0, at(i).distance(end)));
            }
        }
        soften(&mut heights);
        // Cliffs all around, or nothing at all.
        let walled = rng.unit() < 0.5;
        let (rise, from) = match (walled, flooded) {
            (true, _) => (30.0, WALK - 6.0),
            (_, true) => (-14.0, WALK - 3.0),
            _ => (-70.0, WALK + 2.0),
        };
        for (i, h) in heights.iter_mut().enumerate() {
            let p = at(i);
            let rough = (fbm(p / 9.0, salt + 21) - 0.5) * 9.0;
            *h += rise * smoothstep(from, HALF as f32, p.length() + rough.min(0.0));
        }

        let fertile = rng.range(0.15, 1.0);
        for (i, &h) in heights.iter().enumerate() {
            let p = at(i);
            let (x, z) = (i % ROW, i / ROW);
            let near = |x: usize, z: usize| heights[z.min(ROW - 1) * ROW + x.min(ROW - 1)];
            let slope = Vec2::new(
                near(x + 1, z) - near(x.saturating_sub(1), z),
                near(x, z + 1) - near(x, z.saturating_sub(1)),
            ) / 2.0;
            let ragged = (fbm(p / 2.5, salt + 31) - 0.5) * 1.6;
            let grown = smoothstep(0.35, 0.65, wave(p, 13.0, salt + 41));
            grid.push(Spot {
                height: h,
                road: 1.0 - smoothstep(1.2, 2.6, nearest[i].0 + ragged),
                rock: smoothstep(0.45, 0.72, slope.length() + ragged * 0.08),
                lush: grown * fertile * smoothstep(0.15, 0.9, h),
            });
        }
        let mut realm = Self {
            seed,
            name: name(seed),
            shape,
            colors: Colors::new(seed),
            flooded,
            path: Vec::new(),
            grid,
        };
        realm.path = way.iter().map(|p| realm.on_ground(CENTER + *p)).collect();
        realm
    }

    pub fn spot(&self, x: f32, z: f32) -> Spot {
        let most = ROW as f32 - 1.001;
        let p = (Vec2::new(x, z) - CENTER + HALF as f32).clamp(Vec2::ZERO, Vec2::splat(most));
        let k = p.y as usize * ROW + p.x as usize;
        let near = self.grid[k].lerp(self.grid[k + 1], p.x.fract());
        let far = self.grid[k + ROW].lerp(self.grid[k + ROW + 1], p.x.fract());
        near.lerp(far, p.y.fract())
    }

    pub fn on_ground(&self, p: Vec2) -> Vec3 {
        Vec3::new(p.x, self.spot(p.x, p.y).height, p.y)
    }

    /// Where people arrive, and the clearing at the other end.
    pub fn start(&self) -> Vec3 {
        self.path[0]
    }

    pub fn end(&self) -> Vec3 {
        self.path[self.path.len() - 1]
    }

    /// How far a point is from the path.
    pub fn off_path(&self, p: Vec2) -> f32 {
        self.path.iter().map(|q| q.xz().distance(p)).fold(f32::MAX, f32::min)
    }

    /// Colour of the ground.
    pub fn paint(&self, x: f32, z: f32) -> Vec3 {
        let (spot, c) = (self.spot(x, z), &self.colors);
        let p = Vec2::new(x, z);
        let patch = 0.65 + 0.7 * fbm(p / 7.0, self.seed as u32);
        let shore = if self.flooded { 1.0 - smoothstep(0.2, 1.0, spot.height) } else { 0.0 };
        let earth = c.ground.lerp(c.grass, spot.lush * 0.8) * patch;
        earth.lerp(c.rock * patch, spot.rock).lerp(c.path, spot.road.max(shore * 0.7))
    }

    // -------------------------------------------------------------- plants

    /// Three things that grow big here, and two that stay small, each in
    /// a few versions.
    pub fn flora(&self) -> Vec<Vec<Growth>> {
        let mut rng = Rng::new(self.seed).fork(4);
        let mut forms = Form::ALL.to_vec();
        let mut kinds = Vec::new();
        for i in 0..5 {
            let form = forms.remove(rng.index(forms.len()));
            let size = if i < 3 { rng.range(0.7, 1.5) } else { rng.range(0.10, 0.19) };
            let grown = (0..3).map(|_| form.grow(&mut rng, &self.colors, size));
            kinds.push(grown.collect());
        }
        kinds
    }

    /// A piece of land that hangs in the air, with something growing on it.
    pub fn islet(&self, rng: &mut Rng, on_top: &Growth) -> Growth {
        let mut islet = Growth::default();
        let c = &self.colors;
        let wide = rng.range(3.0, 8.0);
        let rings: Vec<Ring> = (0..9)
            .map(|i| {
                let t = i as f32 / 8.0;
                let r = wide * t.powf(0.7) * rng.range(0.8, 1.1);
                Ring {
                    center: Vec3::new(rng.range(-0.3, 0.3), (t - 1.0) * wide * 1.3, 0.0),
                    radii: Vec2::new(r, r * rng.range(0.8, 1.0)).max(Vec2::splat(0.05)),
                    color: if i == 8 { c.grass } else { c.rock * rng.range(0.7, 1.3) },
                }
            })
            .collect();
        islet.solid.loft(&rings, 11);
        let at = Transform::from_xyz(0.0, -0.1, 0.0).with_scale(Vec3::splat(rng.range(0.5, 0.9)));
        islet.solid.stamp(&on_top.solid, at);
        islet.glow.stamp(&on_top.glow, at);
        for _ in 0..4 {
            let out = Vec2::from_angle(rng.range(0.0, TAU)) * wide * 0.4;
            let top = Vec3::new(out.x, -wide * 0.5, out.y);
            shard(&mut islet.glow, top, top - Vec3::Y * rng.range(1.5, 4.0), 0.16, c.glow * 0.7);
        }
        islet
    }

    // ------------------------------------------------------------- dwellers

    /// Three kinds of beings, and one of its own that guards the way out.
    pub fn breeds(&self) -> Vec<Breed> {
        let mut rng = Rng::new(self.seed).fork(5);
        // Never three of the same build.
        let mut plans = vec![0, 0, 1, 1, 2];
        (0..4)
            .map(|i| {
                let plan = plans.remove(rng.index(plans.len()));
                Breed::new(&mut rng, plan, i == 3, &self.colors)
            })
            .collect()
    }
}

/// Lowers whatever is too steep to walk on.
fn soften(heights: &mut [f32]) {
    let mut lower = |i: usize, near: [(isize, isize); 4]| {
        let (x, z) = ((i % ROW) as isize, (i / ROW) as isize);
        for (dx, dz) in near {
            let (x, z) = (x + dx, z + dz);
            if (0..ROW as isize).contains(&x) && (0..ROW as isize).contains(&z) {
                let far = ((dx * dx + dz * dz) as f32).sqrt();
                let limit = heights[z as usize * ROW + x as usize] + STEEP * far;
                heights[i] = heights[i].min(limit);
            }
        }
    };
    for i in 0..ROW * ROW {
        lower(i, [(-1, 0), (-1, -1), (0, -1), (1, -1)]);
    }
    for i in (0..ROW * ROW).rev() {
        lower(i, [(1, 0), (1, 1), (0, 1), (-1, 1)]);
    }
}

/// A way across, from one side to the other, with bends in it.
fn winding(rng: &mut Rng) -> Vec<Vec2> {
    let from = Vec2::from_angle(rng.range(0.0, TAU));
    let (start, end) = (from * 88.0, Vec2::from_angle(rng.range(-0.5, 0.5)).rotate(-from) * 84.0);
    let side = (end - start).normalize().perp();
    let mut turn = if rng.unit() < 0.5 { 1.0 } else { -1.0 };
    let mut points = vec![start];
    for i in 1..5 {
        let t = i as f32 / 5.0;
        points.push(
            (start.lerp(end, t) + side * turn * rng.range(12.0, 44.0)).clamp_length_max(94.0),
        );
        turn = -turn;
    }
    points.push(end);
    let at = |i: isize| points[i.clamp(0, points.len() as isize - 1) as usize];
    let mut way = vec![start];
    for i in 0..points.len() as isize - 1 {
        let [a, b, c, d] = [at(i - 1), at(i), at(i + 1), at(i + 2)];
        let steps = b.distance(c).ceil() as usize;
        way.extend((1..=steps).map(|k| {
            let t = k as f32 / steps as f32;
            let (t2, t3) = (t * t, t * t * t);
            (b * 2.0
                + (c - a) * t
                + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t2
                + (b * 3.0 - a - c * 3.0 + d) * t3)
                * 0.5
        }));
    }
    way
}

// ------------------------------------------------------------------- growing

/// Something that stands around there.
#[derive(Default)]
pub struct Growth {
    pub solid: MeshBuilder,
    pub glow: MeshBuilder,
    /// How thick and tall it is where people walk into it, if they do.
    pub trunk: Option<(f32, f32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    Mushroom,
    Crystal,
    Coil,
    Bulbs,
    Needle,
    Ribs,
    Fronds,
    Stalk,
}

/// A pointed crystal with flat faces.
fn shard(m: &mut MeshBuilder, from: Vec3, to: Vec3, radius: f32, color: Vec3) {
    let along = (to - from).normalize_or(Vec3::Y);
    let (u, v) = along.any_orthonormal_pair();
    let waist = from.lerp(to, 0.68);
    let corner = |i: usize| {
        let p = Vec2::from_angle(i as f32 / 5.0 * TAU) * radius;
        u * p.x + v * p.y
    };
    for i in 0..5 {
        let (a, b) = (corner(i), corner(i + 1));
        let bright = color * (0.75 + 0.12 * (i as f32 * 2.0 % 5.0));
        let [p, q, r, s] = [from + a * 0.75, from + b * 0.75, waist + b, waist + a];
        let mut face = |points: &[Vec3]| {
            let mut normal =
                (points[1] - points[0]).cross(points[2] - points[0]).normalize_or(Vec3::Y);
            let outward = normal.dot(a + b) >= 0.0;
            if !outward {
                normal = -normal;
            }
            let ids: Vec<u32> = points
                .iter()
                .map(|&p| m.vertex(p, normal, bright, Vec2::new(p.x + p.z, p.y) * 0.5))
                .collect();
            for i in 2..ids.len() {
                if outward {
                    m.triangle(ids[0], ids[i - 1], ids[i]);
                } else {
                    m.triangle(ids[0], ids[i], ids[i - 1]);
                }
            }
        };
        face(&[p, q, r, s]);
        face(&[s, r, to]);
    }
}

/// Some way off to any side.
fn lean(rng: &mut Rng, far: f32) -> Vec3 {
    Vec3::new(rng.range(-far, far), 0.0, rng.range(-far, far))
}

impl Form {
    const ALL: [Self; 8] = [
        Self::Mushroom,
        Self::Crystal,
        Self::Coil,
        Self::Bulbs,
        Self::Needle,
        Self::Ribs,
        Self::Fronds,
        Self::Stalk,
    ];

    fn grow(self, rng: &mut Rng, c: &Colors, size: f32) -> Growth {
        let mut g = Growth::default();
        let (solid, glow) = (&mut g.solid, &mut g.glow);
        match self {
            Self::Mushroom => {
                let tip = lean(rng, 1.2);
                let tall = rng.range(3.5, 7.5);
                let wide = rng.range(1.4, 3.2);
                let points: Vec<Vec3> = (0..6)
                    .map(|i| {
                        let t = i as f32 / 5.0;
                        tip * t * t + Vec3::Y * (tall * t - 0.3)
                    })
                    .collect();
                solid.limb(&points, &[0.42, 0.28, 0.22, 0.20, 0.22, 0.34], 9, c.stem);
                let top = tip + Vec3::Y * (tall - 0.4);
                let sag = rng.range(0.1, 0.5);
                let cap =
                    [(-sag, 0.98), (-sag + 0.10, 1.0), (0.18, 0.84), (0.42, 0.50), (0.54, 0.14)];
                let rings: Vec<Ring> = cap
                    .iter()
                    .map(|&(y, r)| Ring {
                        center: top + Vec3::Y * y * wide * 0.8,
                        radii: Vec2::splat(r * wide),
                        color: c.cap * (0.6 + 0.6 * r),
                    })
                    .collect();
                solid.loft(&rings, 16);
                glow.disc(
                    top - Vec3::Y * (sag * wide * 0.8 + 0.02),
                    Vec3::NEG_Y,
                    wide * 0.9,
                    16,
                    c.glow * 0.35,
                );
                for _ in 0..7 {
                    let out = Vec2::from_angle(rng.range(0.0, TAU)) * rng.range(0.2, 0.75);
                    let y = 0.56 - 0.50 * out.length_squared();
                    let at = top + Vec3::new(out.x, y * 0.8, out.y) * wide;
                    let r = rng.range(0.05, 0.13) * wide;
                    glow.ellipsoid(at, Vec3::new(r, r * 0.5, r), c.glow * 0.8);
                }
                g.trunk = Some((0.32, tall));
            }
            Self::Crystal => {
                for i in 0..6 {
                    let way = (lean(rng, 0.7) + Vec3::Y).normalize();
                    let from = lean(rng, 0.7) - Vec3::Y * 0.4;
                    let (long, thick) = (rng.range(1.6, 5.2), rng.range(0.22, 0.60));
                    let lit = i % 3 == 0;
                    let into = if lit { &mut *glow } else { &mut *solid };
                    let color = if lit { c.glow * 0.45 } else { c.cap * rng.range(0.8, 1.5) };
                    shard(into, from, from + way * long, thick, color);
                }
                g.trunk = Some((0.7, 2.2));
            }
            Self::Coil => {
                let (tall, turns) = (rng.range(3.0, 6.0), rng.range(1.2, 2.2));
                let facing = Quat::from_rotation_y(rng.range(0.0, TAU));
                let curl = rng.range(0.7, 1.3);
                let points: Vec<Vec3> = (0..30)
                    .map(|i| {
                        let t = i as f32 / 29.0;
                        let up = (t / 0.45).min(1.0);
                        let round = ((t - 0.45) / 0.55).max(0.0);
                        let angle = round * turns * TAU;
                        let r = curl * (1.0 - 0.75 * round);
                        let bend = Vec3::new(curl - angle.cos() * r, angle.sin() * r, 0.3 * round);
                        facing * (Vec3::Y * (tall * up - 0.3) + bend * (round > 0.0) as u8 as f32)
                    })
                    .collect();
                let radii: Vec<f32> = (0..30).map(|i| 0.34 - 0.28 * i as f32 / 29.0).collect();
                solid.limb(&points, &radii, 8, c.cap);
                glow.ellipsoid(points[29], Vec3::splat(0.24), c.glow);
                for i in [6, 10, 15, 20] {
                    glow.ellipsoid(
                        points[i],
                        Vec3::splat(radii[i] * 1.12) * Vec3::new(1.0, 0.35, 1.0),
                        c.spark * 0.5,
                    );
                }
                g.trunk = Some((0.36, tall));
            }
            Self::Bulbs => {
                let tall = rng.range(2.6, 5.0);
                let bent = lean(rng, 0.8);
                let fork = bent + Vec3::Y * tall;
                solid.limb(
                    &[Vec3::NEG_Y * 0.3, bent * 0.4 + Vec3::Y * tall * 0.5, fork],
                    &[0.34, 0.20, 0.16],
                    8,
                    c.stem,
                );
                for i in 0..5 {
                    let out = Vec2::from_angle(i as f32 * 1.26 + rng.range(-0.3, 0.3));
                    let far = Vec3::new(out.x, 0.0, out.y) * rng.range(0.9, 2.2);
                    let end = fork + far + Vec3::Y * rng.range(0.2, 2.0);
                    solid.limb(
                        &[fork - Vec3::Y * 0.1, fork + far * 0.6 + Vec3::Y * 0.2, end],
                        &[0.14, 0.09, 0.05],
                        6,
                        c.stem,
                    );
                    let r = rng.range(0.28, 0.75);
                    let round = Vec3::new(r, r * 1.2, r);
                    if i % 2 == 0 {
                        glow.ellipsoid(end, round * 0.7, c.glow * 0.7);
                    } else {
                        solid.ellipsoid(end, round, c.cap);
                    }
                }
                g.trunk = Some((0.30, tall));
            }
            Self::Needle => {
                let tall = rng.range(7.0, 17.0);
                let drift = lean(rng, 1.6);
                let mut turn = Vec3::ZERO;
                let rings: Vec<Ring> = (0..11)
                    .map(|i| {
                        let t = i as f32 / 10.0;
                        turn += lean(rng, 0.22);
                        let r = 1.35 * (1.0 - t).powf(0.7) * rng.range(0.75, 1.15) + 0.06;
                        Ring {
                            center: drift * t + turn * t + Vec3::Y * (tall * t - 0.5),
                            radii: Vec2::new(r, r * rng.range(0.7, 1.0)),
                            color: c.rock.lerp(c.cap, t * 0.6) * rng.range(0.8, 1.3),
                        }
                    })
                    .collect();
                solid.loft(&rings, 9);
                let vein: Vec<Vec3> = rings
                    .iter()
                    .enumerate()
                    .map(|(i, ring)| {
                        let out = Vec2::from_angle(i as f32 * 0.75) * ring.radii * 0.97;
                        ring.center + Vec3::new(out.x, 0.0, out.y)
                    })
                    .collect();
                glow.limb(
                    &vein,
                    &[0.09, 0.09, 0.08, 0.08, 0.07, 0.07, 0.06, 0.06, 0.05, 0.05, 0.03],
                    5,
                    c.glow * 0.6,
                );
                g.trunk = Some((1.15, tall * 0.6));
            }
            Self::Ribs => {
                let facing = Quat::from_rotation_y(rng.range(0.0, TAU));
                let bone = c.stem.lerp(Vec3::splat(0.5), 0.5);
                let (wide, tall) = (rng.range(1.7, 2.8), rng.range(2.6, 4.6));
                for i in 0..5 {
                    let z = (i as f32 - 2.0) * 1.25;
                    let share = 1.0 - 0.09 * (i as f32 - 1.5).powi(2);
                    for side in [1.0, -1.0] {
                        let reach = rng.range(0.55, 1.0);
                        let points: Vec<Vec3> = (0..8)
                            .map(|k| {
                                let a = k as f32 / 7.0 * PI * 0.5 * reach;
                                let p = Vec3::new(side * wide * a.cos(), tall * a.sin() - 0.3, z);
                                facing * (p * Vec3::new(share, share, 1.0))
                            })
                            .collect();
                        solid.limb(
                            &points,
                            &[0.20, 0.19, 0.18, 0.16, 0.14, 0.11, 0.07, 0.02],
                            7,
                            bone,
                        );
                    }
                }
                for i in 0..3 {
                    let at = facing * Vec3::new(0.0, 0.1, (i as f32 - 1.0) * 1.7);
                    glow.ellipsoid(at, Vec3::new(0.18, 0.28, 0.18), c.spark * 0.6);
                }
            }
            Self::Fronds => {
                for i in 0..11 {
                    let turn = Quat::from_rotation_y(i as f32 * 2.4 + rng.range(-0.3, 0.3));
                    let (long, wide) = (rng.range(2.2, 4.6), rng.range(0.16, 0.42));
                    let bend = rng.range(0.7, 1.7);
                    let color = c.cap * rng.range(0.7, 1.3);
                    let mut last: Option<[u32; 2]> = None;
                    for k in 0..=7 {
                        let t = k as f32 / 7.0;
                        let a = t * bend;
                        let p = Vec3::new(1.0 - a.cos(), a.sin(), 0.0) * long / bend;
                        let normal = turn * Vec3::new(-a.cos(), a.sin(), 0.0);
                        let half = wide * (PI * (0.12 + 0.88 * t)).sin().max(0.02);
                        let ids = [-1.0, 1.0].map(|side: f32| {
                            let at = turn * (p + Vec3::Z * side * half) - Vec3::Y * 0.1;
                            solid.vertex(
                                at,
                                normal,
                                color * (0.6 + 0.6 * t),
                                Vec2::new(side * 0.3, t * 2.0),
                            )
                        });
                        if let Some([a, b]) = last {
                            solid.triangle(a, b, ids[0]);
                            solid.triangle(ids[0], b, ids[1]);
                        }
                        last = Some(ids);
                    }
                    let a = bend;
                    let tip = turn * (Vec3::new(1.0 - a.cos(), a.sin(), 0.0) * long / bend);
                    glow.ellipsoid(tip - Vec3::Y * 0.1, Vec3::splat(0.09), c.spark);
                }
            }
            Self::Stalk => {
                let (tall, r) = (rng.range(2.4, 6.0), rng.range(0.45, 0.9));
                let bent = lean(rng, 1.5);
                let head = bent + Vec3::Y * tall;
                solid.limb(
                    &[
                        Vec3::NEG_Y * 0.3,
                        bent * 0.1 + Vec3::Y * tall * 0.35,
                        bent * 0.5 + Vec3::Y * tall * 0.7,
                        head,
                    ],
                    &[0.30, 0.17, 0.13, 0.16],
                    8,
                    c.stem,
                );
                solid.ellipsoid(head, Vec3::splat(r), c.cap.lerp(Vec3::splat(0.6), 0.55));
                // It looks somewhere.
                let way = (lean(rng, 1.0) - Vec3::Y * 0.2).normalize_or(Vec3::X);
                glow.ellipsoid(head + way * r * 0.62, Vec3::splat(r * 0.52), c.glow * 0.7);
                solid.ellipsoid(head + way * r * 1.06, Vec3::splat(r * 0.16), Vec3::splat(0.004));
                g.trunk = Some((0.26, tall));
            }
        }
        let small = Transform::from_scale(Vec3::splat(size));
        let mut grown = Growth { trunk: g.trunk.map(|(r, h)| (r * size, h * size)), ..default() };
        grown.solid.stamp(&g.solid, small);
        grown.glow.stamp(&g.glow, small);
        // What reaches to the ankles is in nobody's way.
        grown.trunk = grown.trunk.filter(|t| t.0 > 0.12);
        grown
    }
}

// -------------------------------------------------------------------- living

/// What a being is put together from.
pub enum Build {
    Person(Look),
    Beast(Species),
}

/// A kind of being that lives in only one world.
pub struct Breed {
    pub name: String,
    pub build: Build,
    /// How big it is, compared to what it is made after.
    pub scale: f32,
    /// What its colours are multiplied by, and what it glows with.
    pub tint: Vec3,
    pub shine: Vec3,
    /// What grows out of its head and its back.
    pub head: MeshBuilder,
    pub back: MeshBuilder,
    pub health: f32,
    pub claws: Weapon,
    pub held: Option<Item>,
    pub spell: Option<Spell>,
    /// How fast it runs at people.
    pub pace: f32,
}

impl Breed {
    /// `plan` is 0 for a beast, 1 for something upright and 2 for bones.
    fn new(rng: &mut Rng, plan: usize, guardian: bool, c: &Colors) -> Self {
        let mut pick = |from: &[&'static str]| from[rng.index(from.len())];
        let how = pick(&[
            "Gaunt",
            "Weeping",
            "Glass",
            "Hollow",
            "Pale",
            "Crowned",
            "Murmuring",
            "Thorned",
            "Blind",
            "Humming",
        ]);
        let title = pick(&[
            "Keeper of the Door",
            "the Unblinking",
            "Mother of Splinters",
            "the Last Tenant",
            "Who Waits",
            "Eater of Noon",
            "the Many-Named",
        ]);
        let word = word(rng);
        let name = if guardian { format!("{word}, {title}") } else { format!("{how} {word}") };
        let skin = if rng.unit() < 0.5 { c.cap } else { c.stem };
        let build = match plan {
            0 => {
                let big = [Species::Lion, Species::Bear];
                let kinds: &[Species] = if guardian { &big } else { &Species::WILD };
                Build::Beast(kinds[rng.index(kinds.len())])
            }
            _ => {
                let outfits = [Outfit::Robe, Outfit::Tunic, Outfit::Mail, Outfit::Noble];
                let outfit = outfits[rng.index(4)];
                let mut look = Look::random(rng, outfit, false);
                look.skin = skin;
                look.hair_color = c.rock;
                look.cloth = c.ground.lerp(c.cap, 0.3) * 0.8;
                look.hair = [Hair::Bald, Hair::Hood][rng.index(2)];
                look.beard = false;
                look.barefoot = true;
                look.undead = rng.unit() < 0.5;
                look.bones = plan == 2;
                look.bare = plan == 2 && rng.unit() < 0.5;
                Build::Person(look)
            }
        };
        // Small animals are blown up more than big ones.
        let scale = match (&build, guardian) {
            (Build::Beast(Species::Fox), _) => rng.range(2.4, 3.2),
            (Build::Beast(Species::Wolf | Species::BlackWolf), _) => rng.range(1.2, 2.0),
            (Build::Beast(_), true) => rng.range(1.7, 2.0),
            (_, true) => rng.range(1.7, 2.0),
            (Build::Beast(_), _) => rng.range(0.7, 1.15),
            _ => rng.range(0.7, 1.35),
        };
        let powers =
            [Power::Burning, Power::Venomous, Power::Bleeding, Power::Freezing, Power::Staggering];
        let power = (guardian || rng.unit() < 0.4).then(|| powers[rng.index(powers.len())]);
        let claws = Weapon {
            style: Style::Swing,
            damage: if guardian { 34.0 } else { 14.0 * (0.6 + 0.4 * scale) * rng.range(0.85, 1.2) },
            chop: 0,
            mine: 0,
            seconds: if guardian { 1.15 } else { rng.range(0.65, 0.95) },
            reach: 1.4 + 0.9 * scale,
            push: if guardian { 7.0 } else { 3.0 },
            power,
        };
        let spell = (plan != 0 && rng.unit() < if guardian { 0.6 } else { 0.35 }).then(|| {
            let school = School::THROWN[rng.index(3)];
            Spell::roll(rng, Some(school), if guardian { Grade::Fine } else { Grade::Worn })
        });
        let arms = [Item::Spear, Item::MorningStar, Item::Longsword, Item::Greataxe];
        let held = (plan != 0 && spell.is_none() && rng.unit() < 0.6).then(|| arms[rng.index(4)]);
        let (mut head, mut back) = (MeshBuilder::default(), MeshBuilder::default());
        let beast = matches!(build, Build::Beast(_));
        adorn(rng, &mut head, &mut back, beast, c);
        // What fits a bear is far too big for a fox.
        if let Build::Beast(species) = &build {
            let share = (species.size().half / 0.56).min(1.0);
            for part in [&mut head, &mut back] {
                let mut fitting = MeshBuilder::default();
                fitting.stamp(part, Transform::from_scale(Vec3::splat(share)));
                *part = fitting;
            }
        }
        Self {
            name,
            scale,
            tint: if beast { (skin * 4.5).min(Vec3::splat(3.0)) } else { Vec3::ONE },
            shine: c.glow * rng.range(0.0, 0.035),
            head,
            back,
            health: if guardian { 230.0 } else { 34.0 + 22.0 * scale * rng.range(0.8, 1.3) },
            claws,
            held,
            spell,
            pace: if guardian { 4.6 } else { rng.range(3.2, 5.6) },
            build,
        }
    }
}

/// Horns, crowns and spines, around the bones of the head and the chest.
fn adorn(rng: &mut Rng, head: &mut MeshBuilder, back: &mut MeshBuilder, beast: bool, c: &Colors) {
    let color = if rng.unit() < 0.7 { c.glow * 0.6 } else { c.spark * 0.6 };
    // The way out of the top of the head. Animals look along their necks.
    let top = if beast { Vec3::new(0.0, 0.07, -0.06) } else { Vec3::new(0.0, 0.20, 0.0) };
    match rng.index(3) {
        0 => {
            let (long, out) = (rng.range(0.22, 0.5), rng.range(0.3, 1.1));
            for side in [1.0, -1.0] {
                let from = top + Vec3::new(side * 0.055, -0.05, 0.0);
                let middle = from + Vec3::new(side * out, 0.8, 0.2).normalize() * long * 0.6;
                let tip = middle + Vec3::new(side * 0.1, 1.0, -0.5).normalize() * long * 0.6;
                head.limb(&[from, middle, tip], &[0.030, 0.020, 0.002], 6, color);
            }
        }
        1 => {
            let count = 5 + rng.index(4);
            let r = rng.range(0.15, 0.26);
            for i in 0..count {
                let out = Vec2::from_angle(i as f32 / count as f32 * TAU) * r;
                let at = top + Vec3::new(out.x, 0.10, out.y);
                shard(
                    head,
                    at - Vec3::Y * 0.03,
                    at + Vec3::Y * rng.range(0.10, 0.22),
                    0.020,
                    color,
                );
            }
        }
        _ => {
            for i in 0..3 {
                let at = top + Vec3::new((i as f32 - 1.0) * 0.10, 0.12, 0.0);
                head.ellipsoid(at, Vec3::splat(rng.range(0.025, 0.05)), color);
                head.limb(&[top - Vec3::Y * 0.05, at], &[0.012, 0.008], 5, color * 0.4);
            }
        }
    }
    if rng.unit() < 0.75 {
        let count = 4 + rng.index(4);
        for i in 0..count {
            let t = i as f32 / (count - 1) as f32 - 0.5;
            let long = rng.range(0.16, 0.36) * (1.2 - t.abs());
            // Down the spine, which lies flat in one and stands up in the other.
            let (from, way) = if beast {
                (Vec3::new(0.0, 0.08, 0.10 + t * 0.7), Vec3::new(rng.range(-0.3, 0.3), 1.0, 0.45))
            } else {
                (Vec3::new(0.0, t * 0.4, 0.10), Vec3::new(rng.range(-0.4, 0.4), 0.5, 1.0))
            };
            shard(back, from, from + way.normalize() * long, 0.028, color);
        }
    }
}

/// What lies in the chest at the end. Nothing in the main world is as good.
pub fn hoard(rng: &mut Rng) -> Vec<(Item, u32)> {
    let gear = crate::unique::GEAR;
    let (arms, armor): (Vec<Item>, Vec<Item>) =
        gear.into_iter().partition(|item| item.armor().is_none());
    // Nobody crosses worlds for a pickaxe.
    let arms: Vec<Item> = arms.into_iter().filter(|&item| item != Item::IronPickaxe).collect();
    let mut things = vec![
        (Item::Coin, 60 + rng.index(90) as u32),
        (arms[rng.index(arms.len())].unique(rng, Grade::Otherworldly), 1),
        (armor[rng.index(armor.len())].unique(rng, Grade::Otherworldly), 1),
    ];
    if rng.unit() < 0.6 {
        things.push((Item::Book(Spell::roll(rng, None, Grade::Otherworldly)), 1));
    }
    things
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_world_can_be_crossed_on_foot() {
        for seed in 0..60 {
            let realm = Realm::new(seed * 7919);
            let what = format!("{} ({:?}, seed {seed})", realm.name, realm.shape);
            assert!(realm.start().distance(realm.end()) > 110.0, "{what} is too short");
            for pair in realm.path.windows(2) {
                let flat = pair[0].xz().distance(pair[1].xz());
                let slope = (pair[1].y - pair[0].y).abs() / flat.max(0.2);
                assert!(slope < 0.9, "{what}: a slope of {slope:.2} at {}", pair[0]);
                assert!(pair[0].y > 0.3, "{what}: the path is under water at {}", pair[0]);
                assert!(pair[0].xz().distance(CENTER) < WALK - 4.0, "{what} leaves the world");
            }
            // Nor can anybody fall into something they can't get out of.
            for i in 0..4000 {
                let out = Vec2::from_angle(i as f32 * 2.4) * (i as f32 / 4000.0).sqrt() * 100.0;
                let p = CENTER + out;
                let h = realm.spot(p.x, p.y).height;
                for way in [Vec2::X, Vec2::Y] {
                    let q = p + way;
                    let slope = (realm.spot(q.x, q.y).height - h).abs();
                    assert!(slope < 1.2, "{what}: a slope of {slope:.2} at {p}");
                }
            }
        }
    }

    #[test]
    fn worlds_and_those_who_live_there_are_all_different() {
        let (mut names, mut beings) = (Vec::new(), Vec::new());
        for seed in 0..80 {
            names.push(name(seed));
            let realm = blank(seed);
            for breed in realm.breeds() {
                assert!(breed.name.len() < 40, "{} is a mouthful", breed.name);
                assert!(breed.health > 30.0 && breed.claws.damage > 5.0);
                beings.push(breed.name);
            }
        }
        let count = |mut all: Vec<String>| {
            all.sort();
            all.dedup();
            all.len()
        };
        assert!(count(names) > 60);
        assert!(count(beings) > 290);
    }

    fn blank(seed: u64) -> Realm {
        Realm {
            seed,
            name: String::new(),
            shape: Shape::Hills,
            colors: Colors::new(seed),
            flooded: false,
            path: Vec::new(),
            grid: Vec::new(),
        }
    }

    #[test]
    fn nothing_in_the_main_world_is_like_what_lies_at_the_end() {
        let mut rng = Rng::new(4);
        for _ in 0..3000 {
            assert_ne!(Grade::roll(&mut rng, 1.0), Grade::Otherworldly);
        }
        for _ in 0..50 {
            let things = hoard(&mut rng);
            let best = things.iter().filter(
                |(item, _)| matches!(item, Item::Unique(u) if u.grade == Grade::Otherworldly),
            );
            assert_eq!(best.count(), 2);
        }
    }
}
