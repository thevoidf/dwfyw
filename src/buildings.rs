//! Houses, camps and everything else people have put up.

use crate::{
    meshes::{self, IRON, MeshBuilder, ROCK, TIMBER, ring},
    terrain::Rng,
    textures::Materials,
};
use avian3d::{math::*, prelude::*};
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const PLASTER: Vec3 = Vec3::new(0.52, 0.45, 0.34);
const STRAW: Vec3 = Vec3::new(0.36, 0.27, 0.15);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mat {
    Planks,
    Stone,
    Plaster,
    Thatch,
    Cloth,
    Metal,
    Bark,
}

/// Something built out of many parts, which becomes one static object.
#[derive(Default)]
pub struct Structure {
    parts: [MeshBuilder; 7],
    solids: Vec<(RVector, Quat, Collider)>,
}

impl Structure {
    fn mesh(&mut self, mat: Mat) -> &mut MeshBuilder {
        &mut self.parts[mat as usize]
    }

    /// A box that also blocks movement.
    fn solid(&mut self, mat: Mat, center: Vec3, size: Vec3, rotation: Quat, color: Vec3) {
        self.mesh(mat).block(center, size, rotation, color);
        self.block(center, size, rotation);
    }

    /// An invisible obstacle.
    fn block(&mut self, center: Vec3, size: Vec3, rotation: Quat) {
        self.solids.push((center.real(), rotation, Collider::cuboid(size.x, size.y, size.z)));
    }

    /// A box for show only.
    fn trim(&mut self, mat: Mat, center: Vec3, size: Vec3, color: Vec3) {
        self.mesh(mat).block(center, size, Quat::IDENTITY, color);
    }

    pub fn spawn(
        self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        materials: &Materials,
        name: &'static str,
        at: Transform,
    ) -> Entity {
        let handles = [
            &materials.planks,
            &materials.masonry,
            &materials.plaster,
            &materials.thatch,
            &materials.cloth,
            &materials.metal,
            &materials.bark,
        ];
        let root = commands.spawn((Name::new(name), at, Visibility::default())).id();
        if !self.solids.is_empty() {
            commands.entity(root).insert((RigidBody::Static, Collider::compound(self.solids)));
        }
        for (mesh, material) in self.parts.into_iter().zip(handles) {
            if !mesh.is_empty() {
                commands.spawn((
                    Mesh3d(meshes.add(mesh.build())),
                    MeshMaterial3d(material.clone()),
                    ChildOf(root),
                ));
            }
        }
        root
    }
}

/// A timber-framed cottage with its door on the +Z side.
pub fn house(width: f32, depth: f32, rng: &mut Rng) -> Structure {
    let mut s = Structure::default();
    let (w, d, h) = (width / 2.0, depth / 2.0, 2.5);
    let timber = TIMBER * rng.range(0.6, 1.0);
    let wall = PLASTER * rng.range(0.7, 1.05);
    s.solid(
        Mat::Stone,
        Vec3::Y * -0.35,
        Vec3::new(width + 0.3, 1.0, depth + 0.3),
        Quat::IDENTITY,
        ROCK,
    );
    s.trim(Mat::Planks, Vec3::Y * 0.16, Vec3::new(width - 0.2, 0.04, depth - 0.2), timber * 1.3);
    // A step up to the door.
    s.solid(
        Mat::Stone,
        Vec3::new(0.0, -0.1, d + 0.5),
        Vec3::new(1.5, 0.32, 0.8),
        Quat::IDENTITY,
        ROCK * 1.1,
    );

    let base = 0.15;
    let middle = base + h / 2.0;
    let thick = 0.2;
    s.solid(
        Mat::Plaster,
        Vec3::new(0.0, middle, -d),
        Vec3::new(width, h, thick),
        Quat::IDENTITY,
        wall,
    );
    // Front wall, leaving a doorway.
    let door = 0.62;
    let side = w - door;
    for x in [-1.0, 1.0] {
        let center = x * (door + side / 2.0);
        s.solid(
            Mat::Plaster,
            Vec3::new(center, middle, d),
            Vec3::new(side, h, thick),
            Quat::IDENTITY,
            wall,
        );
        s.solid(
            Mat::Planks,
            Vec3::new(x * door, middle, d),
            Vec3::new(0.14, h, 0.3),
            Quat::IDENTITY,
            timber,
        );
        // Side walls, each with a window.
        for (z, length) in [(-d / 2.0 - 0.2, d - 0.4), (d / 2.0 + 0.2, d - 0.4)] {
            s.solid(
                Mat::Plaster,
                Vec3::new(x * w, middle, z),
                Vec3::new(thick, h, length),
                Quat::IDENTITY,
                wall,
            );
        }
        for (y, tall) in [(base + 0.5, 1.0), (base + h - 0.35, 0.7)] {
            s.solid(
                Mat::Plaster,
                Vec3::new(x * w, y, 0.0),
                Vec3::new(thick, tall, 0.8),
                Quat::IDENTITY,
                wall,
            );
        }
        for z in [-0.42, 0.0, 0.42] {
            s.trim(
                Mat::Planks,
                Vec3::new(x * w, base + 1.4, z),
                Vec3::new(0.26, 0.85, 0.06),
                timber,
            );
        }
        // Corner posts, rails and braces.
        for z in [-d, d] {
            s.trim(Mat::Planks, Vec3::new(x * w, middle, z), Vec3::new(0.3, h, 0.3), timber);
        }
        s.trim(
            Mat::Planks,
            Vec3::new(x * w, base + 0.95, 0.0),
            Vec3::new(0.27, 0.13, depth),
            timber,
        );
        s.trim(
            Mat::Planks,
            Vec3::new(x * w, base + h, 0.0),
            Vec3::new(0.3, 0.2, depth + 0.9),
            timber,
        );
        for z in [-d, d] {
            let brace = Quat::from_rotation_z(x * 0.6);
            let at = Vec3::new(x * (w - 0.55), base + 1.65, z);
            s.mesh(Mat::Planks).block(at, Vec3::new(0.12, 1.7, 0.26), brace, timber);
        }
    }
    s.trim(Mat::Planks, Vec3::new(0.0, base + 2.12, d), Vec3::new(1.4, 0.16, 0.3), timber);
    s.solid(
        Mat::Plaster,
        Vec3::new(0.0, base + 2.35, d),
        Vec3::new(1.3, 0.35, thick),
        Quat::IDENTITY,
        wall,
    );
    for z in [-d, d] {
        s.trim(Mat::Planks, Vec3::new(0.0, base + h, z), Vec3::new(width + 0.2, 0.2, 0.28), timber);
    }
    // The door stands open.
    let open = Quat::from_rotation_y(-1.9);
    let hinge = Vec3::new(door - 0.05, base + 1.0, d + 0.12);
    s.mesh(Mat::Planks).block(
        hinge + open * Vec3::new(-0.52, 0.0, 0.0),
        Vec3::new(1.05, 1.98, 0.07),
        open,
        timber * 1.3,
    );

    roof(&mut s, width, depth, base + h, rng);
    // Chimney
    let x = w * 0.55;
    s.solid(
        Mat::Stone,
        Vec3::new(x, 2.4, -d - 0.25),
        Vec3::new(0.85, 5.4, 0.6),
        Quat::IDENTITY,
        ROCK * 0.8,
    );

    // Furniture: a bed, a table and a bench.
    let bed = Vec3::new(-w + 0.75, base + 0.3, -d + 1.2);
    s.solid(Mat::Planks, bed, Vec3::new(1.0, 0.35, 2.0), Quat::IDENTITY, timber);
    s.trim(
        Mat::Cloth,
        bed + Vec3::Y * 0.22,
        Vec3::new(0.9, 0.14, 1.9),
        Vec3::new(0.24, 0.13, 0.10),
    );
    s.trim(
        Mat::Cloth,
        bed + Vec3::new(0.0, 0.31, -0.75),
        Vec3::new(0.7, 0.12, 0.35),
        Vec3::new(0.48, 0.43, 0.34),
    );
    table(&mut s, Vec3::new(w - 0.95, base, -0.2), timber);
    s
}

/// Where the top of the table in a `house` is, for putting things on.
pub fn house_table(width: f32) -> Vec3 {
    Vec3::new(width / 2.0 - 0.95, 0.15 + 0.80, -0.2)
}

fn table(s: &mut Structure, at: Vec3, color: Vec3) {
    s.solid(
        Mat::Planks,
        at + Vec3::Y * 0.76,
        Vec3::new(0.8, 0.07, 1.4),
        Quat::IDENTITY,
        color * 1.2,
    );
    for (x, z) in [(-0.3, -0.6), (0.3, -0.6), (-0.3, 0.6), (0.3, 0.6)] {
        s.trim(Mat::Planks, at + Vec3::new(x, 0.37, z), Vec3::new(0.08, 0.74, 0.08), color);
    }
    s.block(at + Vec3::Y * 0.37, Vec3::new(0.7, 0.74, 1.3), Quat::IDENTITY);
}

/// A steep thatched roof with its ridge along Z.
fn roof(s: &mut Structure, width: f32, depth: f32, eaves: f32, rng: &mut Rng) {
    let pitch: f32 = 0.88;
    let overhang = 0.55;
    let run = width / 2.0 + overhang;
    let slope = run / pitch.cos();
    let ridge = eaves + run * pitch.tan() - overhang * pitch.tan();
    let straw = STRAW * rng.range(0.7, 1.1);
    for x in [-1.0, 1.0] {
        let tilt = Quat::from_rotation_z(-x * pitch);
        let center = Vec3::new(x * run / 2.0, ridge - run * pitch.tan() / 2.0 + 0.12, 0.0);
        s.solid(Mat::Thatch, center, Vec3::new(slope, 0.26, depth + 1.1), tilt, straw);
        for z in [-1.0, 1.0] {
            let at = center + Vec3::new(0.0, 0.05, z * (depth / 2.0 + 0.55));
            s.mesh(Mat::Planks).block(at, Vec3::new(slope + 0.3, 0.2, 0.09), tilt, TIMBER * 0.7);
        }
    }
    s.trim(
        Mat::Thatch,
        Vec3::new(0.0, ridge + 0.2, 0.0),
        Vec3::new(0.5, 0.25, depth + 1.15),
        straw * 0.75,
    );
    // Boarded gables: narrowing rows of planks.
    let rows = 9;
    let tall = ridge - eaves;
    for i in 0..rows {
        let y = eaves + tall * (i as f32 + 0.5) / rows as f32;
        let wide = width * (1.0 - (i as f32 + 0.35) / rows as f32);
        for z in [-1.0, 1.0] {
            let at = Vec3::new(0.0, y, z * depth / 2.0);
            s.trim(Mat::Planks, at, Vec3::new(wide, tall / rows as f32 + 0.02, 0.12), TIMBER * 1.2);
        }
    }
}

/// An open-sided workshop with a furnace, an anvil and a rack.
pub fn smithy(rng: &mut Rng) -> Structure {
    let mut s = Structure::default();
    s.solid(Mat::Stone, Vec3::Y * -0.42, Vec3::new(5.4, 1.0, 4.6), Quat::IDENTITY, ROCK * 0.7);
    for (x, z) in [(-2.5, -2.1), (2.5, -2.1), (-2.5, 2.1), (2.5, 2.1)] {
        s.solid(
            Mat::Planks,
            Vec3::new(x, 1.3, z),
            Vec3::new(0.26, 2.7, 0.26),
            Quat::IDENTITY,
            TIMBER,
        );
    }
    for z in [-2.1, 2.1] {
        s.trim(Mat::Planks, Vec3::new(0.0, 2.6, z), Vec3::new(5.3, 0.24, 0.24), TIMBER);
    }
    roof(&mut s, 5.0, 4.2, 2.7, rng);
    // Furnace. The fire is added separately.
    s.solid(
        Mat::Stone,
        Vec3::new(-1.2, 0.45, -1.5),
        Vec3::new(1.7, 0.8, 1.1),
        Quat::IDENTITY,
        ROCK * 0.6,
    );
    s.solid(
        Mat::Stone,
        Vec3::new(-1.2, 1.9, -1.95),
        Vec3::new(1.2, 3.0, 0.5),
        Quat::IDENTITY,
        ROCK * 0.5,
    );
    // Anvil on a block.
    s.solid(
        Mat::Bark,
        Vec3::new(0.7, 0.35, 0.1),
        Vec3::new(0.45, 0.6, 0.45),
        Quat::IDENTITY,
        TIMBER * 1.4,
    );
    s.solid(
        Mat::Metal,
        Vec3::new(0.7, 0.75, 0.1),
        Vec3::new(0.6, 0.16, 0.22),
        Quat::IDENTITY,
        IRON * 0.5,
    );
    s.trim(Mat::Metal, Vec3::new(1.05, 0.78, 0.1), Vec3::new(0.3, 0.09, 0.12), IRON * 0.5);
    table(&mut s, Vec3::new(1.9, 0.08, -1.2), TIMBER);
    s
}

pub const SMITHY_FIRE: Vec3 = Vec3::new(-1.2, 0.82, -1.35);
pub const SMITHY_TABLE: Vec3 = Vec3::new(1.9, 0.88, -1.2);

/// The shell of a stone building: broken walls and a few fallen beams.
pub fn ruin(rng: &mut Rng) -> Structure {
    let mut s = Structure::default();
    let (w, d) = (4.5, 3.5);
    let mossy = ROCK.lerp(Vec3::new(0.14, 0.17, 0.08), 0.3);
    let mut wall = |from: Vec2, to: Vec2, gap: std::ops::Range<usize>| {
        let pieces = 11;
        let along = (to - from) / pieces as f32;
        let turn = Quat::from_rotation_y(-along.to_angle());
        let mut tall: f32 = rng.range(1.8, 3.4);
        for i in 0..pieces {
            tall = (tall + rng.range(-0.9, 0.9)).clamp(0.5, 3.8);
            if gap.contains(&i) {
                continue;
            }
            let p = from + along * (i as f32 + 0.5);
            let size = Vec3::new(along.length() + 0.05, tall + 0.6, rng.range(0.5, 0.62));
            let color = mossy * rng.range(0.7, 1.15);
            s.solid(Mat::Stone, Vec3::new(p.x, tall / 2.0 - 0.3, p.y), size, turn, color);
        }
    };
    let [a, b, c, e] = [(-w, -d), (w, -d), (w, d), (-w, d)].map(|(x, y)| Vec2::new(x, y));
    wall(a, b, 0..0);
    wall(b, c, 7..9);
    wall(c, e, 4..7);
    wall(e, a, 0..0);
    // What is left of the roof, sheltering one corner.
    let lean = Quat::from_rotation_z(0.28);
    s.solid(Mat::Planks, Vec3::new(-2.6, 2.7, -1.6), Vec3::new(3.6, 0.12, 3.4), lean, TIMBER * 0.8);
    s.solid(
        Mat::Planks,
        Vec3::new(-0.9, 1.45, -0.2),
        Vec3::new(0.2, 3.1, 0.2),
        Quat::IDENTITY,
        TIMBER * 0.7,
    );
    let fallen = Quat::from_euler(EulerRot::YXZ, 0.7, 0.0, 0.42);
    s.solid(Mat::Planks, Vec3::new(2.3, 0.9, -1.4), Vec3::new(4.2, 0.2, 0.2), fallen, TIMBER * 0.6);
    for _ in 0..16 {
        let at = Vec3::new(rng.range(-5.5, 5.5), 0.05, rng.range(-4.5, 5.0));
        let size = Vec3::new(rng.range(0.2, 0.6), rng.range(0.15, 0.4), rng.range(0.2, 0.5));
        let turn = Quat::from_euler(EulerRot::YXZ, rng.range(0.0, TAU), 0.3, 0.2);
        s.mesh(Mat::Stone).block(at, size, turn, mossy);
    }
    bedroll(&mut s, Vec3::new(-3.4, 0.0, -2.0), 0.0);
    bedroll(&mut s, Vec3::new(-2.3, 0.0, -2.1), 0.1);
    s
}

fn bedroll(s: &mut Structure, at: Vec3, turn: f32) {
    let turn = Quat::from_rotation_y(turn);
    s.mesh(Mat::Cloth).block(
        at + Vec3::Y * 0.05,
        Vec3::new(0.75, 0.1, 1.8),
        turn,
        Vec3::new(0.17, 0.13, 0.10),
    );
    let head = at + turn * Vec3::new(0.0, 0.13, -0.75);
    s.mesh(Mat::Cloth).block(head, Vec3::new(0.6, 0.12, 0.28), turn, Vec3::new(0.30, 0.25, 0.18));
}

/// A ridge tent, open at the +Z end.
pub fn tent(rng: &mut Rng) -> Structure {
    let mut s = Structure::default();
    let canvas = Vec3::new(0.30, 0.25, 0.17) * rng.range(0.7, 1.1);
    let pitch: f32 = 0.98;
    for x in [-1.0, 1.0] {
        let slope = 1.25 / pitch.cos();
        let center = Vec3::new(x * 0.625, 0.625 * pitch.tan(), 0.0);
        s.solid(
            Mat::Cloth,
            center,
            Vec3::new(slope, 0.05, 2.9),
            Quat::from_rotation_z(-x * pitch),
            canvas,
        );
    }
    let peak = 1.25 * pitch.tan();
    for z in [-1.4, 1.4] {
        s.trim(
            Mat::Bark,
            Vec3::new(0.0, peak / 2.0, z),
            Vec3::new(0.09, peak + 0.25, 0.09),
            TIMBER,
        );
    }
    // Back flap
    for i in 0..6 {
        let y = peak * (i as f32 + 0.5) / 6.0;
        let wide = 2.4 * (1.0 - (i as f32 + 0.4) / 6.0);
        s.solid(
            Mat::Cloth,
            Vec3::new(0.0, y, -1.38),
            Vec3::new(wide, peak / 6.0 + 0.01, 0.05),
            Quat::IDENTITY,
            canvas * 0.9,
        );
    }
    bedroll(&mut s, Vec3::new(0.0, 0.0, -0.2), 0.0);
    s
}

/// A run of sharpened stakes along X.
pub fn palisade(length: f32, rng: &mut Rng) -> Structure {
    let mut s = Structure::default();
    let count = (length / 0.32) as i32;
    for i in 0..count {
        let x = -length / 2.0 + (i as f32 + 0.5) * 0.32;
        let tall = rng.range(1.9, 2.5);
        let lean = Vec3::new(rng.range(-0.08, 0.08), tall, rng.range(-0.12, 0.04));
        let base = Vec3::new(x, -0.4, 0.0);
        let tip = base + Vec3::Y * 0.4 + lean;
        s.mesh(Mat::Bark).limb(
            &[base, tip - Vec3::Y * 0.3, tip],
            &[0.14, 0.12, 0.01],
            7,
            TIMBER * rng.range(0.8, 1.3),
        );
    }
    s.block(Vec3::Y * 0.8, Vec3::new(length, 2.6, 0.35), Quat::IDENTITY);
    s
}

pub fn fence(length: f32, rng: &mut Rng) -> Structure {
    let mut s = Structure::default();
    let posts = (length / 1.8).ceil() as i32;
    for i in 0..=posts {
        let x = -length / 2.0 + length * i as f32 / posts as f32;
        let lean = Quat::from_rotation_z(rng.range(-0.08, 0.08));
        s.mesh(Mat::Planks).block(Vec3::new(x, 0.4, 0.0), Vec3::new(0.12, 1.3, 0.12), lean, TIMBER);
    }
    for y in [0.45, 0.85] {
        let sag = Quat::from_rotation_z(rng.range(-0.012, 0.012));
        s.mesh(Mat::Planks).block(
            Vec3::new(0.0, y, 0.07),
            Vec3::new(length, 0.12, 0.05),
            sag,
            TIMBER * 1.2,
        );
    }
    s.block(Vec3::Y * 0.5, Vec3::new(length, 1.1, 0.15), Quat::IDENTITY);
    s
}

pub fn well() -> Structure {
    let mut s = Structure::default();
    for i in 0..10 {
        let turn = Quat::from_rotation_y(i as f32 / 10.0 * TAU);
        let color = ROCK * if i % 2 == 0 { 0.9 } else { 1.15 };
        s.solid(
            Mat::Stone,
            turn * Vec3::new(0.0, 0.35, 0.95),
            Vec3::new(0.66, 1.1, 0.3),
            turn,
            color,
        );
    }
    s.mesh(Mat::Stone).disc(Vec3::Y * 0.35, Vec3::Y, 0.9, 12, Vec3::new(0.02, 0.03, 0.035));
    for x in [-1.0, 1.0] {
        s.solid(
            Mat::Planks,
            Vec3::new(x, 1.3, 0.0),
            Vec3::new(0.16, 2.6, 0.16),
            Quat::IDENTITY,
            TIMBER,
        );
        let tilt = Quat::from_rotation_x(x * 0.75);
        s.mesh(Mat::Thatch).block(
            Vec3::new(0.0, 2.75, x * 0.45),
            Vec3::new(2.7, 0.14, 1.3),
            tilt,
            STRAW * 0.9,
        );
    }
    let beam = [Vec3::new(-1.1, 1.75, 0.0), Vec3::new(1.1, 1.75, 0.0)];
    s.mesh(Mat::Bark).limb(&beam, &[0.09, 0.09], 8, TIMBER);
    s.trim(Mat::Cloth, Vec3::new(0.15, 1.35, 0.0), Vec3::new(0.025, 0.8, 0.025), STRAW);
    s.mesh(Mat::Planks).loft(
        &[(0.75, 0.12), (1.0, 0.16)].map(|(y, r)| Ring3(0.15, y, r, TIMBER * 1.2).into()),
        10,
    );
    s
}

/// Helper for round things that aren't centred on the origin.
struct Ring3(f32, f32, f32, Vec3);

impl From<Ring3> for meshes::Ring {
    fn from(Ring3(x, y, r, color): Ring3) -> Self {
        let mut ring = ring(y, 0.0, r, r, color);
        ring.center.x = x;
        ring
    }
}

pub fn barrel() -> Structure {
    let mut s = Structure::default();
    let staves = [(0.0, 0.27), (0.2, 0.32), (0.45, 0.34), (0.7, 0.32), (0.9, 0.27)];
    s.mesh(Mat::Planks).loft(&staves.map(|(y, r)| ring(y, 0.0, r, r, TIMBER * 1.2)), 14);
    for y in [0.14, 0.7] {
        s.mesh(Mat::Metal)
            .loft(&[(y, 0.33), (y + 0.06, 0.335)].map(|(y, r)| ring(y, 0.0, r, r, IRON * 0.5)), 14);
    }
    s.solids.push((RVector::Y * 0.45, Quat::IDENTITY, Collider::cylinder(0.33, 0.9)));
    s
}

pub fn crate_box(size: f32) -> Structure {
    let mut s = Structure::default();
    s.solid(Mat::Planks, Vec3::Y * size / 2.0, Vec3::splat(size), Quat::IDENTITY, TIMBER * 1.4);
    for y in [0.06, size - 0.06] {
        s.trim(Mat::Planks, Vec3::Y * y, Vec3::new(size + 0.06, 0.12, size + 0.06), TIMBER * 0.8);
    }
    s
}

pub fn chest() -> Structure {
    let mut s = Structure::default();
    s.solid(Mat::Planks, Vec3::Y * 0.25, Vec3::new(0.9, 0.5, 0.5), Quat::IDENTITY, TIMBER);
    s.solid(Mat::Planks, Vec3::Y * 0.55, Vec3::new(0.94, 0.14, 0.54), Quat::IDENTITY, TIMBER * 0.7);
    for x in [-0.32, 0.32] {
        s.trim(Mat::Metal, Vec3::new(x, 0.31, 0.0), Vec3::new(0.07, 0.64, 0.57), IRON * 0.5);
    }
    s.trim(Mat::Metal, Vec3::new(0.0, 0.46, 0.28), Vec3::new(0.12, 0.14, 0.03), IRON);
    s
}

/// Hay stacked for the winter.
pub fn hay() -> Structure {
    let mut s = Structure::default();
    let heap = [(-0.1, 1.1), (0.4, 1.25), (0.9, 1.05), (1.4, 0.6), (1.75, 0.1)];
    s.mesh(Mat::Cloth).loft(&heap.map(|(y, r)| ring(y, 0.0, r, r, STRAW * 1.4)), 16);
    // Loose straws lying down the sides, so that it isn't a smooth cone.
    let mut rng = Rng::new(7);
    for _ in 0..420 {
        let (y, angle) = (1.75 * rng.unit().powf(1.3), rng.range(0.0, TAU));
        let at = |y: f32, out: f32| {
            let i = heap.iter().rposition(|h| h.0 <= y).unwrap().min(heap.len() - 2);
            let ((y0, r0), (y1, r1)) = (heap[i], heap[i + 1]);
            let r = r0 + (r1 - r0) * ((y - y0) / (y1 - y0)).clamp(0.0, 1.0) + out;
            move |angle: f32| Vec3::new(angle.cos() * r, y, angle.sin() * r)
        };
        let end = (y - rng.range(0.15, 0.4)).max(0.0);
        let points =
            [at(y, 0.02)(angle), at(end, rng.range(0.03, 0.12))(angle + rng.range(-0.2, 0.2))];
        let color = STRAW * rng.range(0.8, 1.9);
        s.mesh(Mat::Cloth).limb(&points, &[0.014, 0.006], 3, color);
    }
    s.solids.push((RVector::Y * 0.6, Quat::IDENTITY, Collider::cylinder(1.0, 1.4)));
    s
}

/// A two-wheeled cart, tipped onto its shafts.
pub fn cart() -> Structure {
    let mut s = Structure::default();
    let tip = Quat::from_rotation_x(0.16);
    s.solid(Mat::Planks, Vec3::Y * 0.8, Vec3::new(1.3, 0.1, 2.3), tip, TIMBER * 1.3);
    for x in [-1.0, 1.0] {
        s.solid(
            Mat::Planks,
            Vec3::new(x * 0.65, 1.0, 0.0),
            Vec3::new(0.07, 0.42, 2.3),
            tip,
            TIMBER,
        );
        s.mesh(Mat::Planks).block(
            Vec3::new(x * 0.5, 0.45, 1.9),
            Vec3::new(0.09, 0.09, 2.0),
            Quat::from_rotation_x(0.3),
            TIMBER,
        );
        for i in 0..12 {
            let turn = Quat::from_rotation_x(i as f32 / 12.0 * TAU);
            let hub = Vec3::new(x * 0.8, 0.6, 0.0);
            s.mesh(Mat::Planks).block(
                hub + turn * Vec3::Y * 0.56,
                Vec3::new(0.09, 0.1, 0.33),
                turn,
                TIMBER * 0.7,
            );
            if i % 2 == 0 {
                s.mesh(Mat::Planks).block(
                    hub + turn * Vec3::Y * 0.28,
                    Vec3::new(0.05, 0.54, 0.05),
                    turn,
                    TIMBER,
                );
            }
        }
    }
    s
}

/// Stones and half-burnt logs. The flames are added separately.
pub fn fire_pit() -> Structure {
    let mut s = Structure::default();
    for i in 0..9 {
        let turn = Quat::from_rotation_y(i as f32 / 9.0 * TAU);
        s.mesh(Mat::Stone).ellipsoid(
            turn * Vec3::new(0.0, 0.06, 0.5),
            Vec3::new(0.15, 0.13, 0.12),
            ROCK * 0.6,
        );
    }
    for i in 0..4 {
        let out = Quat::from_rotation_y(i as f32 * FRAC_PI_2 + 0.3) * Vec3::new(0.4, 0.05, 0.0);
        s.mesh(Mat::Bark).limb(
            &[out, Vec3::Y * 0.28 - out * 0.15],
            &[0.06, 0.05],
            7,
            TIMBER * 0.35,
        );
    }
    s
}

/// A log to sit on.
pub fn log_seat() -> Structure {
    let mut s = Structure::default();
    let ends = [Vec3::new(-0.9, 0.2, 0.0), Vec3::new(0.9, 0.2, 0.0)];
    s.mesh(Mat::Bark).limb(&ends, &[0.22, 0.20], 10, TIMBER);
    for (end, out) in ends.into_iter().zip([Vec3::NEG_X, Vec3::X]) {
        s.mesh(Mat::Bark).disc(end, out, 0.21, 10, TIMBER * 2.5);
    }
    s.solids.push((
        Vec3::new(0.0, 0.2, 0.0).real(),
        Quat::from_rotation_z(PI / 2.0),
        Collider::cylinder(0.2, 1.8),
    ));
    s
}
