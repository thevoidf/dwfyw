//! Models built in code. Colour is stored per vertex (linear RGB), so
//! everything can share one plain white material.

use crate::terrain::Rng;
use bevy::{
    asset::RenderAssetUsages, mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology,
};
use std::f32::consts::TAU;

const BARK: Vec3 = Vec3::new(0.095, 0.060, 0.038);
const DEAD_BARK: Vec3 = Vec3::new(0.150, 0.130, 0.110);
const CUT_WOOD: Vec3 = Vec3::new(0.480, 0.300, 0.140);

#[derive(Default)]
pub struct MeshBuilder {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl MeshBuilder {
    pub fn vertex(&mut self, position: Vec3, normal: Vec3, color: Vec3) -> u32 {
        self.positions.push(position.into());
        self.normals.push(normal.into());
        self.colors.push(color.extend(1.0).into());
        self.positions.len() as u32 - 1
    }

    pub fn triangle(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend([a, b, c]);
    }

    pub fn build(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
            .with_inserted_indices(Indices::U32(self.indices))
    }

    /// A tapered cylinder without end caps.
    fn tube(&mut self, from: Vec3, to: Vec3, r0: f32, r1: f32, sides: u32, color: Vec3) {
        let (u, v) = (to - from).normalize().any_orthonormal_pair();
        let first = self.positions.len() as u32;
        for i in 0..sides {
            let angle = i as f32 / sides as f32 * TAU;
            let out = u * angle.cos() + v * angle.sin();
            // Alternate shading gives bark a rough, ridged look.
            let shade = if i % 2 == 0 { 1.15 } else { 0.8 };
            self.vertex(from + out * r0, out, color * shade * 0.8);
            self.vertex(to + out * r1, out, color * shade);
        }
        for i in 0..sides {
            let (a, b) = (first + i * 2, first + (i + 1) % sides * 2);
            self.triangle(a, b, a + 1);
            self.triangle(a + 1, b, b + 1);
        }
    }

    /// A limb through several points, with no gaps where it bends.
    fn limb(&mut self, points: &[Vec3], radii: &[f32], sides: u32, color: Vec3) {
        let first = self.positions.len() as u32;
        let last = points.len() - 1;
        let mut u = (points[1] - points[0]).any_orthogonal_vector();
        for (i, (&point, &radius)) in points.iter().zip(radii).enumerate() {
            let along = (points[(i + 1).min(last)] - points[i.saturating_sub(1)]).normalize();
            // Carry the same reference direction along, so the limb doesn't twist.
            u = u.reject_from_normalized(along).normalize();
            let v = along.cross(u);
            for side in 0..sides {
                let angle = side as f32 / sides as f32 * TAU;
                let out = u * angle.cos() + v * angle.sin();
                // Alternate shading gives bark a rough, ridged look.
                let shade = if side % 2 == 0 { 1.15 } else { 0.75 };
                self.vertex(point + out * radius, out, color * shade);
            }
        }
        for ring in 0..last as u32 {
            for side in 0..sides {
                let a = first + ring * sides + side;
                let b = first + ring * sides + (side + 1) % sides;
                self.triangle(a, b, a + sides);
                self.triangle(a + sides, b, b + sides);
            }
        }
    }

    fn disc(&mut self, center: Vec3, normal: Vec3, radius: f32, sides: u32, color: Vec3) {
        let (u, v) = normal.any_orthonormal_pair();
        let middle = self.vertex(center, normal, color * 0.75);
        for i in 0..sides {
            let angle = i as f32 / sides as f32 * TAU;
            let p = center + (u * angle.cos() + v * angle.sin()) * radius;
            self.vertex(p, normal, color);
        }
        for i in 0..sides {
            self.triangle(middle, middle + 1 + i, middle + 1 + (i + 1) % sides);
        }
    }

    /// One leaf: a small diamond, lit as though it were part of a round canopy.
    fn leaf(
        &mut self,
        center: Vec3,
        along: Vec3,
        light: Vec3,
        size: f32,
        color: Vec3,
        rng: &mut Rng,
    ) {
        let side = along.cross(rng.direction()).normalize_or(Vec3::X) * size * 0.5;
        let along = along * size;
        let a = self.vertex(center - along, light, color * 0.8);
        let b = self.vertex(center + side, light, color);
        let c = self.vertex(center + along, light, color * 1.15);
        let d = self.vertex(center - side, light, color);
        self.triangle(a, b, c);
        self.triangle(a, c, d);
    }

    fn leaf_cluster(
        &mut self,
        center: Vec3,
        radii: Vec3,
        count: usize,
        palette: &[Vec3],
        rng: &mut Rng,
    ) {
        for _ in 0..count {
            let out = rng.direction();
            let depth = rng.range(0.55, 1.0);
            let p = center + out * radii * depth;
            let along = (rng.direction() + Vec3::NEG_Y * 0.4).normalize_or(Vec3::NEG_Y);
            // Darker inside and underneath, which reads as soft self-shadowing.
            let shade = (0.35 + 0.65 * depth) * (0.75 + 0.25 * out.y);
            let color = palette[rng.index(palette.len())] * shade * rng.range(0.8, 1.2);
            let light = (out + Vec3::Y * 0.35).normalize();
            self.leaf(p, along, light, rng.range(0.13, 0.22), color, rng);
        }
    }

    /// A rounded low-poly box, used for the character and tools.
    fn block(&mut self, center: Vec3, size: Vec3, color: Vec3) {
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            for normal in [axis, -axis] {
                let u = normal.any_orthonormal_vector();
                let v = normal.cross(u);
                let corner = |s: f32, t: f32| center + (normal + u * s + v * t) * size * 0.5;
                let first = self.vertex(corner(-1.0, -1.0), normal, color);
                self.vertex(corner(1.0, -1.0), normal, color);
                self.vertex(corner(1.0, 1.0), normal, color);
                self.vertex(corner(-1.0, 1.0), normal, color);
                self.triangle(first, first + 1, first + 2);
                self.triangle(first, first + 2, first + 3);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeKind {
    Pine,
    Oak,
    Maple,
    Withered,
}

impl TreeKind {
    pub const ALL: [Self; 4] = [Self::Pine, Self::Oak, Self::Maple, Self::Withered];

    pub fn name(self) -> &'static str {
        match self {
            Self::Pine => "Pine",
            Self::Oak => "Oak",
            Self::Maple => "Autumn Maple",
            Self::Withered => "Withered Tree",
        }
    }

    fn palette(self) -> &'static [Vec3] {
        const PINE: &[Vec3] = &[
            Vec3::new(0.030, 0.085, 0.035),
            Vec3::new(0.045, 0.110, 0.040),
            Vec3::new(0.060, 0.120, 0.035),
        ];
        const OAK: &[Vec3] = &[
            Vec3::new(0.100, 0.230, 0.030),
            Vec3::new(0.140, 0.270, 0.040),
            Vec3::new(0.190, 0.290, 0.045),
        ];
        const MAPLE: &[Vec3] = &[
            Vec3::new(0.620, 0.150, 0.020),
            Vec3::new(0.700, 0.270, 0.025),
            Vec3::new(0.480, 0.065, 0.020),
            Vec3::new(0.720, 0.400, 0.040),
        ];
        match self {
            Self::Pine => PINE,
            Self::Oak => OAK,
            Self::Maple => MAPLE,
            Self::Withered => &[],
        }
    }
}

/// Builds a tree with its base at the origin. Returns the mesh and its height.
pub fn tree(kind: TreeKind, rng: &mut Rng) -> (Mesh, f32) {
    let mut m = MeshBuilder::default();
    let height = match kind {
        TreeKind::Pine => rng.range(8.0, 11.0),
        TreeKind::Withered => rng.range(4.5, 6.5),
        _ => rng.range(5.5, 7.5),
    };
    let bark = if kind == TreeKind::Withered { DEAD_BARK } else { BARK };

    // Trunk: a few segments that wander slightly.
    let segments = 5;
    let trunk_height = if kind == TreeKind::Pine { height * 0.95 } else { height * 0.72 };
    let girth = if kind == TreeKind::Withered { 0.21 } else { 0.27 };
    let radius = |t: f32| girth * (1.0 - t).powf(0.8) + 0.03;
    let mut trunk = vec![Vec3::NEG_Y * 0.4];
    for i in 1..=segments {
        let bend = if kind == TreeKind::Pine { 0.04 } else { 0.18 };
        let last = trunk[i - 1];
        trunk.push(Vec3::new(
            last.x + rng.range(-bend, bend),
            trunk_height * i as f32 / segments as f32,
            last.z + rng.range(-bend, bend),
        ));
    }
    let mut radii: Vec<f32> = (0..=segments).map(|i| radius(i as f32 / segments as f32)).collect();
    // The roots flare out a little.
    radii[0] *= 1.35;
    m.limb(&trunk, &radii, 10, bark);
    let on_trunk = |t: f32| {
        let s = t.clamp(0.0, 0.999) * segments as f32;
        trunk[s as usize].lerp(trunk[s as usize + 1], s.fract())
    };

    match kind {
        TreeKind::Pine => {
            // Drooping tiers of needles.
            let count = 2100;
            for i in 0..count {
                let t = (i as f32 / count as f32).powf(1.35);
                let tier = (t * 11.0).fract();
                let y = 1.3 + t * (height - 1.3);
                let reach = (1.0 - t) * 2.1 * (1.0 - 0.45 * tier) + 0.08;
                let angle = rng.range(0.0, TAU);
                let out = Vec3::new(angle.cos(), 0.0, angle.sin());
                let distance = reach * rng.range(0.3, 1.0).sqrt();
                let stem = on_trunk(y / trunk_height).with_y(y - distance * 0.35);
                let along = (out + Vec3::NEG_Y * 0.5 + rng.direction() * 0.35).normalize();
                let color = kind.palette()[rng.index(3)] * (0.45 + 0.75 * distance / reach);
                let light = (out + Vec3::Y * 0.6).normalize();
                m.leaf(stem + out * distance, along, light, rng.range(0.18, 0.30), color, rng);
            }
        }
        TreeKind::Withered => {
            for i in 0..11 {
                let t = 0.35 + 0.62 * i as f32 / 10.0;
                let angle = i as f32 * 2.4 + rng.range(-0.4, 0.4);
                let start = on_trunk(t);
                let out = Vec3::new(angle.cos(), rng.range(0.4, 1.0), angle.sin()).normalize();
                let length = rng.range(0.9, 1.9) * (1.25 - t * 0.6);
                let elbow = start + out * length * 0.55;
                let end = elbow + (out + rng.direction() * 0.6).normalize() * length * 0.6;
                let r = radius(t) * 0.5;
                m.limb(&[start, elbow, end], &[r, r * 0.6, 0.008], 6, bark);
                for _ in 0..2 {
                    let from = elbow.lerp(end, rng.range(0.1, 0.6));
                    let to = from + (out + rng.direction() * 0.9).normalize() * length * 0.35;
                    m.tube(from, to, r * 0.3, 0.005, 3, bark);
                }
            }
        }
        TreeKind::Oak | TreeKind::Maple => {
            m.leaf_cluster(
                on_trunk(1.0) + Vec3::Y * 0.5,
                Vec3::new(1.5, 1.2, 1.5),
                520,
                kind.palette(),
                rng,
            );
            for i in 0..7 {
                let t = 0.5 + 0.07 * i as f32;
                let angle = i as f32 * 2.4 + rng.range(-0.3, 0.3);
                let start = on_trunk(t);
                let out = Vec3::new(angle.cos(), rng.range(0.35, 0.75), angle.sin()).normalize();
                let end = start + out * rng.range(1.2, 1.9);
                m.tube(start, end, radius(t) * 0.55, 0.03, 6, bark);
                let r = rng.range(0.85, 1.25);
                m.leaf_cluster(end, Vec3::new(r, r * 0.75, r), 300, kind.palette(), rng);
            }
        }
    }
    (m.build(), height)
}

pub fn stump() -> Mesh {
    let mut m = MeshBuilder::default();
    m.tube(Vec3::NEG_Y * 0.4, Vec3::Y * 0.38, 0.42, 0.30, 10, BARK);
    m.disc(Vec3::Y * 0.38, Vec3::Y, 0.30, 10, CUT_WOOD);
    m.build()
}

pub const LOG_LENGTH: f32 = 0.9;
pub const LOG_RADIUS: f32 = 0.15;

/// A log lying along Y, matching a cylinder collider.
pub fn log() -> Mesh {
    let mut m = MeshBuilder::default();
    let end = Vec3::Y * LOG_LENGTH * 0.5;
    m.tube(-end, end, LOG_RADIUS, LOG_RADIUS, 10, BARK);
    m.disc(end, Vec3::Y, LOG_RADIUS, 10, CUT_WOOD);
    m.disc(-end, Vec3::NEG_Y, LOG_RADIUS, 10, CUT_WOOD);
    m.build()
}

/// An axe held at the origin, with the handle along Y and the blade facing -Z.
pub fn axe() -> Mesh {
    let mut m = MeshBuilder::default();
    let wood = Vec3::new(0.150, 0.085, 0.042);
    let iron = Vec3::new(0.085, 0.088, 0.095);
    m.tube(Vec3::NEG_Y * 0.18, Vec3::Y * 0.52, 0.020, 0.017, 8, wood);
    m.block(Vec3::new(0.0, 0.46, 0.0), Vec3::new(0.042, 0.075, 0.075), iron);
    // Blade: a wedge that widens towards its sharp edge.
    let (back, front, y) = (-0.03, -0.18, 0.46);
    for side in [1.0, -1.0] {
        let n = Vec3::new(side, 0.0, -0.15).normalize();
        let a = m.vertex(Vec3::new(0.022 * side, y + 0.045, back), n, iron);
        let b = m.vertex(Vec3::new(0.022 * side, y - 0.045, back), n, iron);
        let c = m.vertex(Vec3::new(0.0, y - 0.11, front), n, iron * 2.2);
        let d = m.vertex(Vec3::new(0.0, y + 0.08, front), n, iron * 2.2);
        m.triangle(a, b, c);
        m.triangle(a, c, d);
    }
    m.build()
}

/// The player's body parts. Limbs hang down from a pivot at their origin.
pub struct BodyMeshes {
    pub torso: Mesh,
    pub arm: Mesh,
    pub leg: Mesh,
}

pub fn body() -> BodyMeshes {
    let skin = Vec3::new(0.520, 0.300, 0.190);
    let hair = Vec3::new(0.060, 0.032, 0.018);
    let tunic = Vec3::new(0.090, 0.120, 0.075);
    let leather = Vec3::new(0.130, 0.068, 0.033);
    let trousers = Vec3::new(0.085, 0.070, 0.055);

    let mut torso = MeshBuilder::default();
    torso.block(Vec3::new(0.0, 0.30, 0.0), Vec3::new(0.42, 0.56, 0.24), tunic);
    torso.block(Vec3::new(0.0, -0.05, 0.0), Vec3::new(0.44, 0.20, 0.26), tunic * 0.8);
    torso.block(Vec3::new(0.0, 0.06, 0.0), Vec3::new(0.45, 0.07, 0.27), leather);
    torso.block(Vec3::new(0.0, 0.62, 0.0), Vec3::new(0.11, 0.10, 0.11), skin);
    torso.block(Vec3::new(0.0, 0.77, 0.0), Vec3::new(0.21, 0.25, 0.23), skin);
    torso.block(Vec3::new(0.0, 0.88, 0.02), Vec3::new(0.24, 0.08, 0.26), hair);
    torso.block(Vec3::new(0.0, 0.78, 0.10), Vec3::new(0.24, 0.22, 0.09), hair);

    let mut arm = MeshBuilder::default();
    arm.block(Vec3::new(0.0, -0.13, 0.0), Vec3::new(0.14, 0.32, 0.15), tunic * 1.15);
    arm.block(Vec3::new(0.0, -0.41, 0.0), Vec3::new(0.11, 0.26, 0.12), leather);
    arm.block(Vec3::new(0.0, -0.58, 0.0), Vec3::new(0.09, 0.10, 0.10), skin);

    let mut leg = MeshBuilder::default();
    leg.block(Vec3::new(0.0, -0.26, 0.0), Vec3::new(0.17, 0.52, 0.18), trousers);
    leg.block(Vec3::new(0.0, -0.66, 0.0), Vec3::new(0.18, 0.34, 0.19), leather);
    leg.block(Vec3::new(0.0, -0.79, -0.05), Vec3::new(0.18, 0.08, 0.28), leather * 0.8);

    BodyMeshes { torso: torso.build(), arm: arm.build(), leg: leg.build() }
}
