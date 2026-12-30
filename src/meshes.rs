//! Models built in code. Colour is stored per vertex (linear RGB) and gets
//! multiplied by the texture of whichever material the mesh is drawn with.

use crate::terrain::{Rng, fbm};
use bevy::{
    asset::RenderAssetUsages, mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology,
};
use std::f32::consts::{PI, TAU};

const BARK: Vec3 = Vec3::new(0.175, 0.125, 0.085);
const DEAD_BARK: Vec3 = Vec3::new(0.260, 0.235, 0.205);
const CUT_WOOD: Vec3 = Vec3::new(0.520, 0.350, 0.190);
pub const TIMBER: Vec3 = Vec3::new(0.200, 0.130, 0.080);
pub const IRON: Vec3 = Vec3::new(0.190, 0.190, 0.198);
pub const ROCK: Vec3 = Vec3::new(0.270, 0.260, 0.240);

/// One cross-section of a `loft`.
#[derive(Clone, Copy)]
pub struct Ring {
    pub center: Vec3,
    /// Half-widths along X and Z.
    pub radii: Vec2,
    pub color: Vec3,
}

pub fn ring(y: f32, z: f32, rx: f32, rz: f32, color: Vec3) -> Ring {
    Ring { center: Vec3::new(0.0, y, z), radii: Vec2::new(rx, rz), color }
}

#[derive(Default)]
pub struct MeshBuilder {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    colors: Vec<[f32; 4]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl MeshBuilder {
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    pub fn vertex(&mut self, position: Vec3, normal: Vec3, color: Vec3, uv: Vec2) -> u32 {
        self.positions.push(position);
        self.normals.push(normal);
        self.colors.push(color.extend(1.0).into());
        self.uvs.push(uv.into());
        self.positions.len() as u32 - 1
    }

    pub fn triangle(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend([a, b, c]);
    }

    /// Adds a copy of another one.
    pub fn stamp(&mut self, other: &Self, at: Transform) {
        let first = self.positions.len() as u32;
        self.positions.extend(other.positions.iter().map(|&p| at * p));
        self.normals.extend(other.normals.iter().map(|&n| at.rotation * n));
        self.colors.extend_from_slice(&other.colors);
        self.uvs.extend_from_slice(&other.uvs);
        self.indices.extend(other.indices.iter().map(|i| i + first));
    }

    /// Without tangents, for materials that have no normal map.
    pub fn build_plain(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
            .with_inserted_indices(Indices::U32(self.indices))
    }

    pub fn build(self) -> Mesh {
        let mut mesh = self.build_plain();
        mesh.generate_tangents().expect("mesh should have UVs and normals");
        mesh
    }

    /// Recomputes smooth normals for everything from vertex `first` onwards.
    /// `columns` is the number of vertices per ring, whose first and last
    /// coincide.
    fn smooth(&mut self, first: usize, first_index: usize, columns: usize) {
        for n in &mut self.normals[first..] {
            *n = Vec3::ZERO;
        }
        for t in self.indices[first_index..].chunks(3) {
            let [a, b, c] = [t[0] as usize, t[1] as usize, t[2] as usize];
            let n = (self.positions[b] - self.positions[a])
                .cross(self.positions[c] - self.positions[a]);
            for i in [a, b, c] {
                self.normals[i] += n;
            }
        }
        for row in self.normals[first..].chunks_mut(columns) {
            let seam = row[0] + row[row.len() - 1];
            row[0] = seam;
            *row.last_mut().unwrap() = seam;
            for n in row {
                *n = n.normalize_or(Vec3::Y);
            }
        }
    }

    /// Joins elliptical rings, listed from bottom to top, into a closed solid.
    pub fn loft(&mut self, rings: &[Ring], sides: u32) {
        let (first, first_index) = (self.positions.len(), self.indices.len());
        let columns = sides + 1;
        let mut closed = rings.to_vec();
        // Collapsed end rings act as caps.
        closed.insert(0, Ring { radii: Vec2::splat(0.0005), ..rings[0] });
        closed.push(Ring { radii: Vec2::splat(0.0005), ..rings[rings.len() - 1] });
        for r in &closed {
            for i in 0..columns {
                let angle = i as f32 / sides as f32 * TAU;
                let out = Vec3::new(angle.cos() * r.radii.x, 0.0, -angle.sin() * r.radii.y);
                let uv = Vec2::new(i as f32 / sides as f32, r.center.y * 1.2);
                self.vertex(r.center + out, Vec3::ZERO, r.color, uv);
            }
        }
        for j in 0..closed.len() as u32 - 1 {
            for i in 0..sides {
                let a = first as u32 + j * columns + i;
                self.triangle(a, a + 1, a + columns);
                self.triangle(a + columns, a + 1, a + columns + 1);
            }
        }
        self.smooth(first, first_index, columns as usize);
    }

    pub fn ellipsoid(&mut self, center: Vec3, radii: Vec3, color: Vec3) {
        let rings: Vec<Ring> = (1..8)
            .map(|i| {
                let a = i as f32 / 8.0 * PI;
                Ring {
                    center: center - Vec3::Y * a.cos() * radii.y,
                    radii: Vec2::new(radii.x, radii.z) * a.sin(),
                    color,
                }
            })
            .collect();
        self.loft(&rings, 12);
    }

    /// A limb through several points, with no gaps where it bends.
    pub fn limb(&mut self, points: &[Vec3], radii: &[f32], sides: u32, color: Vec3) {
        let first = self.positions.len() as u32;
        let last = points.len() - 1;
        let columns = sides + 1;
        let mut u = (points[1] - points[0]).any_orthogonal_vector();
        let mut length = 0.0;
        for (i, (&point, &radius)) in points.iter().zip(radii).enumerate() {
            let along = (points[(i + 1).min(last)] - points[i.saturating_sub(1)]).normalize();
            // Carry the same reference direction along, so the limb doesn't twist.
            u = u.reject_from_normalized(along).normalize();
            let v = along.cross(u);
            if i > 0 {
                length += point.distance(points[i - 1]);
            }
            for side in 0..columns {
                let t = side as f32 / sides as f32;
                let out = u * (t * TAU).cos() + v * (t * TAU).sin();
                self.vertex(point + out * radius, out, color, Vec2::new(t, length * 0.45));
            }
        }
        for ring in 0..last as u32 {
            for side in 0..sides {
                let a = first + ring * columns + side;
                self.triangle(a, a + 1, a + columns);
                self.triangle(a + columns, a + 1, a + columns + 1);
            }
        }
    }

    pub fn disc(&mut self, center: Vec3, normal: Vec3, radius: f32, sides: u32, color: Vec3) {
        let (u, v) = normal.any_orthonormal_pair();
        let middle = self.vertex(center, normal, color * 0.7, Vec2::splat(0.5));
        for i in 0..sides {
            let p = Vec2::from_angle(i as f32 / sides as f32 * TAU);
            let at = center + (u * p.x + v * p.y) * radius;
            self.vertex(at, normal, color, p * 0.3 + 0.5);
        }
        for i in 0..sides {
            self.triangle(middle, middle + 1 + i, middle + 1 + (i + 1) % sides);
        }
    }

    /// A box. Texture scale follows its real size, with the grain along the
    /// longest side of each face.
    pub fn block(&mut self, center: Vec3, size: Vec3, rotation: Quat, color: Vec3) {
        for (axis, a, b) in [(Vec3::X, 1, 2), (Vec3::Y, 0, 2), (Vec3::Z, 0, 1)] {
            for normal in [axis, -axis] {
                let (long, short) = if size[a] >= size[b] { (a, b) } else { (b, a) };
                let u = Vec3::AXES[long];
                let mut v = Vec3::AXES[short];
                if u.cross(v).dot(normal) < 0.0 {
                    v = -v;
                }
                let first = self.positions.len() as u32;
                for (s, t) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    let local = (normal + u * s + v * t) * size * 0.5;
                    let uv = Vec2::new(local.dot(u), local.dot(v)) * 0.55
                        + Vec2::new(center.x + center.y, center.z) * 0.37;
                    self.vertex(center + rotation * local, rotation * normal, color, uv);
                }
                self.triangle(first, first + 1, first + 2);
                self.triangle(first, first + 2, first + 3);
            }
        }
    }

    /// A flat square of foliage, lit by `light` so that a crown shades as a whole.
    fn card(&mut self, base: Vec3, along: Vec3, across: Vec3, light: Vec3, color: Vec3) {
        let first = self.positions.len() as u32;
        for (s, t) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            let p = base + along * s + across * (t - 0.5);
            self.vertex(p, light, color * (0.75 + 0.35 * s), Vec2::new(s, t));
        }
        self.triangle(first, first + 1, first + 2);
        self.triangle(first, first + 2, first + 3);
    }

    /// Foliage for far away: a third of the cards, each as big as three.
    fn thinned(&self) -> Self {
        let mut far = Self::default();
        for card in (0..self.positions.len() / 4).step_by(3) {
            let corners = card * 4..card * 4 + 4;
            let at = |i: usize| Vec3::from(self.positions[i]);
            let middle = corners.clone().map(at).sum::<Vec3>() / 4.0;
            let first = far.positions.len() as u32;
            for i in corners {
                far.positions.push((middle + (at(i) - middle) * 1.65).into());
                far.normals.push(self.normals[i]);
                far.colors.push(self.colors[i]);
                far.uvs.push(self.uvs[i]);
            }
            far.triangle(first, first + 1, first + 2);
            far.triangle(first, first + 2, first + 3);
        }
        far
    }

    fn crown(&mut self, center: Vec3, radii: Vec3, cards: usize, palette: &[Vec3], rng: &mut Rng) {
        for _ in 0..cards {
            let out = rng.direction();
            let depth = rng.range(0.35, 1.0);
            let size = rng.range(0.75, 1.15);
            let along = (rng.direction() + out * 0.7).normalize_or(Vec3::Y);
            let across = along.cross(rng.direction()).normalize_or(Vec3::X) * size;
            // Darker inside and underneath, which reads as soft self-shadowing.
            let shade = (0.45 + 0.55 * depth) * (0.78 + 0.22 * out.y) * rng.range(0.8, 1.2);
            let color = palette[rng.index(palette.len())] * shade;
            let light = (out + Vec3::Y * 0.45).normalize();
            self.card(
                center + out * radii * depth - along * size * 0.5,
                along * size,
                across,
                light,
                color,
            );
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeKind {
    Pine,
    Oak,
    Maple,
    Withered,
    /// A fruit tree in flower.
    Blossom,
    Cypress,
    /// A fir under snow.
    Fir,
}

impl TreeKind {
    pub const ALL: [Self; 7] = [
        Self::Pine,
        Self::Oak,
        Self::Maple,
        Self::Withered,
        Self::Blossom,
        Self::Cypress,
        Self::Fir,
    ];

    /// Whether it has needles, and one trunk from bottom to top.
    pub fn conifer(self) -> bool {
        matches!(self, Self::Pine | Self::Cypress | Self::Fir)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Pine => "Pine",
            Self::Oak => "Oak",
            Self::Maple => "Maple",
            Self::Withered => "Withered Tree",
            Self::Blossom => "Apple Tree",
            Self::Cypress => "Cypress",
            Self::Fir => "Snowy Fir",
        }
    }

    fn palette(self) -> &'static [Vec3] {
        const PINE: &[Vec3] = &[
            Vec3::new(0.060, 0.115, 0.055),
            Vec3::new(0.080, 0.135, 0.055),
            Vec3::new(0.095, 0.130, 0.060),
        ];
        const OAK: &[Vec3] = &[
            Vec3::new(0.150, 0.240, 0.050),
            Vec3::new(0.190, 0.265, 0.060),
            Vec3::new(0.240, 0.270, 0.065),
            Vec3::new(0.300, 0.270, 0.070),
        ];
        const MAPLE: &[Vec3] = &[
            Vec3::new(0.560, 0.180, 0.045),
            Vec3::new(0.620, 0.290, 0.060),
            Vec3::new(0.420, 0.095, 0.040),
            Vec3::new(0.600, 0.380, 0.090),
            Vec3::new(0.330, 0.190, 0.080),
        ];
        const BLOSSOM: &[Vec3] = &[
            Vec3::new(0.720, 0.430, 0.500),
            Vec3::new(0.780, 0.570, 0.610),
            Vec3::new(0.760, 0.660, 0.650),
            Vec3::new(0.600, 0.310, 0.400),
            Vec3::new(0.200, 0.290, 0.070),
        ];
        const CYPRESS: &[Vec3] = &[
            Vec3::new(0.050, 0.092, 0.040),
            Vec3::new(0.066, 0.112, 0.044),
            Vec3::new(0.082, 0.118, 0.048),
        ];
        const FIR: &[Vec3] = &[
            Vec3::new(0.600, 0.660, 0.730),
            Vec3::new(0.400, 0.460, 0.500),
            Vec3::new(0.085, 0.130, 0.100),
        ];
        match self {
            Self::Blossom => BLOSSOM,
            Self::Cypress => CYPRESS,
            Self::Fir => FIR,
            Self::Pine => PINE,
            Self::Oak => OAK,
            Self::Maple => MAPLE,
            Self::Withered => &[],
        }
    }
}

pub struct TreeModel {
    pub wood: Mesh,
    pub leaves: Option<Mesh>,
    /// The same crown with fewer leaves, for a distance.
    pub far_leaves: Option<Mesh>,
    /// The least that still looks like it: wood, and leaves.
    pub sketch: [MeshBuilder; 2],
    pub height: f32,
}

/// Builds a tree with its base at the origin.
pub fn tree(kind: TreeKind, rng: &mut Rng) -> TreeModel {
    let mut wood = MeshBuilder::default();
    let mut leaves = MeshBuilder::default();
    let height = match kind {
        TreeKind::Pine | TreeKind::Fir => rng.range(11.0, 16.0),
        TreeKind::Cypress => rng.range(9.0, 13.0),
        TreeKind::Blossom => rng.range(5.5, 7.5),
        TreeKind::Withered => rng.range(6.0, 9.0),
        _ => rng.range(8.0, 11.0),
    };
    let bark = if kind == TreeKind::Withered { DEAD_BARK } else { BARK };
    let trunk_height = if kind.conifer() { height * 0.97 } else { height * 0.68 };
    let radius = |t: f32| 0.29 * (1.0 - t).powf(0.75) + 0.03;

    let segments = 7;
    let bend = if kind.conifer() { 0.05 } else { 0.20 };
    let mut trunk = vec![Vec3::NEG_Y * 0.5, Vec3::Y * 0.35];
    let mut radii = vec![0.50, 0.32];
    for i in 1..=segments {
        let t = i as f32 / segments as f32;
        let last = trunk[trunk.len() - 1];
        trunk.push(Vec3::new(
            last.x + rng.range(-bend, bend),
            0.35 + (trunk_height - 0.35) * t,
            last.z + rng.range(-bend, bend),
        ));
        radii.push(radius(t));
    }
    wood.limb(&trunk, &radii, 11, bark);
    let on_trunk = |t: f32| {
        let s = 1.0 + t.clamp(0.0, 0.999) * segments as f32;
        trunk[s as usize].lerp(trunk[s as usize + 1], s.fract())
    };

    match kind {
        TreeKind::Pine | TreeKind::Cypress | TreeKind::Fir => {
            let slim = kind == TreeKind::Cypress;
            let tiers = 17;
            for tier in 0..tiers {
                let t = 0.13 + 0.86 * tier as f32 / (tiers - 1) as f32;
                let reach = if slim {
                    // A flame, thickest some way up.
                    0.35 + 0.95 * (1.0 - t).powf(0.6) * (t * 4.0).min(1.0)
                } else {
                    (1.0 - t).powf(0.8) * 3.1 + 0.35
                };
                let start = on_trunk(t);
                let turn = rng.range(0.0, TAU);
                // The lowest branches are often dead stubs.
                let bare = tier < 3 && rng.unit() < 0.6 && !slim;
                for i in 0..6 {
                    let angle = turn + i as f32 / 6.0 * TAU + rng.range(-0.3, 0.3);
                    let out =
                        Vec3::new(angle.cos(), rng.range(-0.38, -0.12), angle.sin()).normalize();
                    let out = if slim { (out + Vec3::Y * 1.5).normalize() } else { out };
                    let length = reach * rng.range(0.75, 1.1) * if slim { 1.5 } else { 1.0 };
                    if bare || i % 2 == 0 {
                        let end = start + out * length * 0.6;
                        wood.limb(&[start, end], &[radius(t) * 0.22 + 0.01, 0.006], 4, bark);
                    }
                    if bare {
                        continue;
                    }
                    let side = Vec3::new(-angle.sin(), 0.0, angle.cos());
                    let light = (out + Vec3::Y * 0.9).normalize();
                    for tilt in [-0.45f32, 0.45] {
                        let across = (side * tilt.cos() + Vec3::Y * tilt.sin()) * length * 0.72;
                        let color = kind.palette()[rng.index(3)] * rng.range(0.75, 1.2);
                        leaves.card(start, out * length, across, light, color);
                    }
                }
            }
        }
        TreeKind::Withered => {
            for i in 0..12 {
                let t = 0.32 + 0.66 * i as f32 / 11.0;
                branch(
                    &mut wood,
                    on_trunk(t),
                    i as f32 * 2.4 + rng.range(-0.4, 0.4),
                    1.6 - t * 0.8,
                    radius(t) * 0.5,
                    bark,
                    3,
                    rng,
                );
            }
        }
        TreeKind::Oak | TreeKind::Maple | TreeKind::Blossom => {
            leaves.crown(
                on_trunk(1.0) + Vec3::Y * 0.6,
                Vec3::new(1.5, 1.3, 1.5),
                60,
                kind.palette(),
                rng,
            );
            for i in 0..9 {
                let t = 0.42 + 0.06 * i as f32;
                let angle = i as f32 * 2.4 + rng.range(-0.4, 0.4);
                let start = on_trunk(t);
                let out = Vec3::new(angle.cos(), rng.range(0.35, 0.9), angle.sin()).normalize();
                let length = rng.range(1.5, 2.8);
                let elbow = start + out * length * 0.5 + rng.direction() * 0.15;
                let end = elbow + (out + Vec3::Y * 0.4).normalize() * length * 0.5;
                let r = radius(t) * 0.5;
                wood.limb(&[start, elbow, end], &[r, r * 0.65, 0.02], 6, bark);
                let size = rng.range(0.85, 1.3);
                leaves.crown(end, Vec3::new(size, size * 0.8, size), 34, kind.palette(), rng);
            }
        }
    }
    let mut stick = MeshBuilder::default();
    stick.limb(&[trunk[1], trunk[4], on_trunk(1.0)], &[0.34, 0.2, 0.04], 4, bark);
    if kind == TreeKind::Withered {
        for i in 0..7 {
            let from = on_trunk(0.35 + 0.09 * i as f32);
            let out = Quat::from_rotation_y(i as f32 * 2.4) * Vec3::new(1.0, 0.75, 0.0);
            stick.limb(&[from, from + out * (1.7 - 0.13 * i as f32)], &[0.09, 0.02], 3, bark);
        }
    }
    let sketch = if kind.conifer() {
        // Needles are too thin to be seen from so far away.
        let slim = kind == TreeKind::Cypress;
        for tier in 0..if slim { 1 } else { 4 } {
            let (low, tall, wide) = if slim {
                (0.10, 0.92, 1.0)
            } else {
                (0.14 + 0.2 * tier as f32, 0.34, 2.5 - 0.58 * tier as f32)
            };
            let color = kind.palette().iter().sum::<Vec3>() / 3.0 * (0.62 + 0.10 * tier as f32);
            let tip = on_trunk(0.0) + Vec3::Y * height * (low + tall);
            for i in 0..6 {
                let [a, b] = [i, i + 1].map(|i| {
                    let out = Quat::from_rotation_y(i as f32 / 6.0 * TAU) * Vec3::X;
                    (out * wide + Vec3::Y * height * low, (out + Vec3::Y * 0.7).normalize())
                });
                let a = stick.vertex(a.0, a.1, color * 0.8, Vec2::ZERO);
                let b = stick.vertex(b.0, b.1, color * 0.8, Vec2::ZERO);
                let c = stick.vertex(tip, Vec3::Y, color * 1.2, Vec2::ZERO);
                stick.triangle(a, b, c);
            }
        }
        [stick, MeshBuilder::default()]
    } else {
        [stick, leaves.thinned().thinned()]
    };
    TreeModel {
        sketch,
        wood: wood.build(),
        far_leaves: (!leaves.is_empty()).then(|| leaves.thinned().build_plain()),
        leaves: (!leaves.is_empty()).then(|| leaves.build_plain()),
        height,
    }
}

#[allow(clippy::too_many_arguments)]
fn branch(
    m: &mut MeshBuilder,
    start: Vec3,
    angle: f32,
    length: f32,
    r: f32,
    color: Vec3,
    depth: u32,
    rng: &mut Rng,
) {
    let out = Vec3::new(angle.cos(), rng.range(0.25, 0.9), angle.sin()).normalize();
    let elbow = start + out * length * 0.5;
    let end = elbow + (out + rng.direction() * 0.7).normalize() * length * 0.55;
    m.limb(&[start, elbow, end], &[r, r * 0.6, 0.006], 5, color);
    if depth > 1 {
        for _ in 0..2 {
            let from = elbow.lerp(end, rng.range(0.0, 0.6));
            branch(
                m,
                from,
                angle + rng.range(-1.2, 1.2),
                length * 0.5,
                r * 0.42,
                color,
                depth - 1,
                rng,
            );
        }
    }
}

pub fn stump() -> Mesh {
    let mut m = MeshBuilder::default();
    m.limb(&[Vec3::NEG_Y * 0.5, Vec3::Y * 0.1, Vec3::Y * 0.42], &[0.52, 0.37, 0.31], 11, BARK);
    m.disc(Vec3::Y * 0.42, Vec3::Y, 0.31, 11, CUT_WOOD * 1.3);
    m.build()
}

pub const LOG_LENGTH: f32 = 0.9;
pub const LOG_RADIUS: f32 = 0.13;

/// A log lying along Y, matching a cylinder collider.
pub fn log() -> Mesh {
    let mut m = MeshBuilder::default();
    let end = Vec3::Y * LOG_LENGTH * 0.5;
    m.limb(&[-end, end], &[LOG_RADIUS, LOG_RADIUS * 0.94], 9, BARK);
    m.disc(end, Vec3::Y, LOG_RADIUS * 0.94, 9, CUT_WOOD * 1.3);
    m.disc(-end, Vec3::NEG_Y, LOG_RADIUS, 9, CUT_WOOD * 1.3);
    m.build()
}

/// A weathered lump of rock about 1 m in radius. `vein` colours part of it.
pub fn rock(seed: u32, vein: Option<Vec3>) -> Mesh {
    let mut m = MeshBuilder::default();
    let (rows, sides) = (11u32, 16u32);
    let mut rng = Rng::new(seed as u64);
    // Slice planes off a sphere, for broad broken faces.
    let cuts: Vec<(Vec3, f32)> = (0..12).map(|_| (rng.direction(), rng.range(0.62, 0.9))).collect();
    for j in 0..=rows {
        let polar = j as f32 / rows as f32 * PI;
        for i in 0..=sides {
            let angle = (i % sides) as f32 / sides as f32 * TAU;
            let dir =
                Vec3::new(polar.sin() * angle.cos(), -polar.cos(), -polar.sin() * angle.sin());
            let mut r: f32 = 1.0;
            for (n, d) in &cuts {
                let facing = dir.dot(*n);
                if facing > 0.0 {
                    r = r.min(d / facing);
                }
            }
            let flat = Vec2::new(dir.x + dir.y * 0.7, dir.z - dir.y * 0.4);
            r *= 0.94 + 0.14 * fbm(flat * 2.5 + 40.0, seed);
            let mut color = ROCK * (0.75 + 0.5 * fbm(flat * 1.8 + 9.0, seed + 5));
            if let Some(vein) = vein
                && fbm(flat * 3.2 + 70.0, seed + 8) > 0.53
            {
                color = vein;
            }
            m.vertex(
                dir * r,
                dir,
                color,
                Vec2::new(i as f32 / sides as f32 * 2.0, j as f32 / rows as f32),
            );
        }
    }
    for j in 0..rows {
        for i in 0..sides {
            let a = j * (sides + 1) + i;
            m.triangle(a, a + 1, a + sides + 1);
            m.triangle(a + sides + 1, a + 1, a + sides + 2);
        }
    }
    m.smooth(0, 0, sides as usize + 1);
    m.build()
}

pub fn flames() -> Mesh {
    let mut m = MeshBuilder::default();
    let mut rng = Rng::new(12);
    for i in 0..7 {
        let around = Vec2::from_angle(i as f32 * 0.9) * if i == 0 { 0.0 } else { 0.16 };
        let base = Vec3::new(around.x, 0.05, around.y);
        let tall = rng.range(0.3, 0.6) * if i == 0 { 1.4 } else { 1.0 };
        let lean = Vec3::new(rng.range(-0.08, 0.08), tall, rng.range(-0.08, 0.08));
        m.limb(&[base, base + lean * 0.35, base + lean], &[0.06, 0.085, 0.004], 6, Vec3::ONE);
    }
    m.build_plain()
}
