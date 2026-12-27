//! What people are made of. Every part of them is sculpted by `art/people.py`.
//! For each person the parts are put together into one mesh, which bends
//! around a skeleton.

use crate::{
    meshes::IRON,
    people::{Hair, Look, Outfit},
    terrain::{self, Rng, smoothstep},
};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use std::{collections::HashMap, sync::LazyLock};

pub const BONES: usize = 17;
/// In the same order as in `art/people.py`.
pub mod bone {
    pub const PELVIS: usize = 0;
    pub const SPINE: usize = 1;
    pub const CHEST: usize = 2;
    pub const NECK: usize = 3;
    pub const HEAD: usize = 4;
    /// Upper arm, forearm and hand follow each other, the left ones first.
    pub const ARMS: [usize; 2] = [5, 8];
    /// Thigh, shin and foot.
    pub const LEGS: [usize; 2] = [11, 14];
}
pub const LEVELS: usize = 3;
/// How high above the feet the middle of a body is, which it turns around.
pub const MIDDLE: f32 = 0.95;
const SKULL: Vec3 = Vec3::new(0.0, 1.665, 0.0);
/// Where a fist closes around things, from the wrist of the right hand.
pub const PALM: Vec3 = Vec3::new(-0.024, -0.088, 0.0);

/// What decides the colour of a part, as numbered in `art/people.py`.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Paint {
    Skin,
    Cloth,
    Hair,
    Leather,
    Metal,
    Hose,
    Eyes,
    Fur,
    Gold,
    Dark,
    Bone,
}

impl Paint {
    const ALL: [Self; 11] = [
        Self::Skin,
        Self::Cloth,
        Self::Hair,
        Self::Leather,
        Self::Metal,
        Self::Hose,
        Self::Eyes,
        Self::Fur,
        Self::Gold,
        Self::Dark,
        Self::Bone,
    ];
}

#[derive(Clone, Copy)]
pub struct Vertex {
    at: Vec3,
    normal: Vec3,
    tangent: Vec4,
    uv: Vec2,
    bones: [u8; 4],
    weights: [u8; 4],
}

pub struct Level {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
}

struct Part {
    paint: Paint,
    levels: Vec<Level>,
}

struct Parts {
    /// The parent of each joint, and where it is while standing with the arms
    /// held out a little.
    joints: Vec<(Option<usize>, Vec3)>,
    parts: HashMap<String, Part>,
}

static PARTS: LazyLock<Parts> = LazyLock::new(|| {
    let path = terrain::asset("people.bin");
    let file = std::fs::read(&path).unwrap_or_else(|e| {
        panic!("can't read {}: {e}. Make it with art/people.py", path.display())
    });
    Parts::read(&file)
});

/// Reads what `art/people.py` and `art/beasts.py` write.
pub struct Reader<'a>(pub &'a [u8]);

impl Reader<'_> {
    pub fn bytes<const N: usize>(&mut self) -> [u8; N] {
        let (now, rest) = self.0.split_first_chunk().expect("a file of bodies is cut short");
        self.0 = rest;
        *now
    }
    pub fn number(&mut self) -> usize {
        u32::from_le_bytes(self.bytes()) as usize
    }
    fn floats<const N: usize>(&mut self) -> [f32; N] {
        std::array::from_fn(|_| f32::from_le_bytes(self.bytes()))
    }
    pub fn name(&mut self) -> String {
        String::from_utf8_lossy(&self.bytes::<16>()).trim_end_matches('\0').to_string()
    }
    /// The parent of a joint, and where it is.
    pub fn joint(&mut self) -> (Option<usize>, Vec3) {
        let parent = i32::from_le_bytes(self.bytes());
        (usize::try_from(parent).ok(), Vec3::from(self.floats::<3>()))
    }
    /// The name of a part, the number of its paint, and all its versions.
    pub fn part(&mut self) -> (String, usize, Vec<Level>) {
        let (name, paint) = (self.name(), self.number());
        let levels = (0..self.number()).map(|_| self.level()).collect();
        (name, paint, levels)
    }
    fn level(&mut self) -> Level {
        let (vertices, indices) = (self.number(), self.number());
        let floats: Vec<[f32; 12]> = (0..vertices).map(|_| self.floats()).collect();
        let vertices = floats
            .into_iter()
            .map(|f| Vertex {
                at: Vec3::new(f[0], f[1], f[2]),
                normal: Vec3::new(f[3], f[4], f[5]),
                tangent: Vec4::new(f[6], f[7], f[8], f[9]),
                uv: Vec2::new(f[10], f[11]),
                bones: self.bytes(),
                weights: self.bytes(),
            })
            .collect();
        let indices = (0..indices).map(|_| self.number() as u32).collect();
        Level { vertices, indices }
    }
}

impl Parts {
    fn read(file: &[u8]) -> Self {
        let mut r = Reader(file);
        assert_eq!(&r.bytes::<4>(), b"PPL1", "people.bin is not what it should be");
        let (joints, parts) = (r.number(), r.number());
        assert_eq!(joints, BONES);
        let joints = (0..joints).map(|_| r.joint()).collect();
        let parts = (0..parts)
            .map(|_| {
                let (name, paint, levels) = r.part();
                (name, Part { paint: Paint::ALL[paint], levels })
            })
            .collect();
        Self { joints, parts }
    }
}

/// How someone differs from the body that was sculpted. Bends every point of
/// them in the same way, so that all clothes fit everyone.
#[derive(Clone, Copy)]
struct Build {
    tall: f32,
    wide: f32,
    deep: f32,
    jaw: f32,
    cheeks: f32,
    nose: f32,
    nose_wide: f32,
    chin: f32,
    brow: f32,
    long: f32,
    /// How slender the neck is.
    slender: f32,
}

impl Build {
    fn new(look: &Look) -> Self {
        let mut rng = Rng::new(look.face as u64 ^ 0xFACE);
        let mut any = |far: f32| rng.range(-far, far);
        let made = Self {
            tall: 1.0 + any(0.035),
            wide: any(0.06),
            deep: any(0.09),
            jaw: any(0.13),
            cheeks: any(0.07),
            nose: any(0.0055),
            nose_wide: any(0.20),
            chin: any(0.006),
            brow: any(0.0035),
            long: any(0.006),
            slender: any(0.03),
        };
        if !look.woman {
            return made;
        }
        Self {
            tall: made.tall - 0.045,
            wide: made.wide * 0.7 - 0.105,
            deep: made.deep * 0.7 - 0.05,
            jaw: made.jaw * 0.35 - 0.035,
            cheeks: made.cheeks * 0.4 - 0.045,
            nose: made.nose * 0.6 - 0.0035,
            nose_wide: made.nose_wide * 0.6 - 0.12,
            chin: made.chin * 0.5 - 0.002,
            brow: made.brow * 0.5 + 0.0035,
            long: made.long * 0.5 - 0.005,
            slender: made.slender * 0.5 + 0.13,
        }
    }

    fn bend(&self, p: Vec3) -> Vec3 {
        let head = smoothstep(1.46, 1.55, p.y);
        let mut to = p;
        to.x *= 1.0 + self.wide * (1.0 - head);
        // Bellies differ more than ankles do.
        let belly = smoothstep(0.55, 0.95, p.y) * (1.0 - head);
        to.z *= 1.0 + self.deep * belly;
        if head > 0.0 {
            let q = p - SKULL;
            let hump = |at: Vec3, size: Vec3| {
                let d = (Vec3::new(q.x.abs(), q.y, q.z) - at) / size;
                (-d.length_squared()).exp()
            };
            let face = smoothstep(0.03, -0.03, q.z);
            let jaw = smoothstep(-0.015, -0.075, q.y) * smoothstep(-0.175, -0.125, q.y);
            let cheek = hump(Vec3::new(0.055, -0.030, -0.045), Vec3::new(0.05, 0.035, 0.06));
            let nose = hump(Vec3::new(0.0, -0.030, -0.108), Vec3::new(0.020, 0.026, 0.026));
            let neck = smoothstep(-0.060, -0.135, q.y);
            // An Adam's apple goes with a strong neck.
            let throat = hump(Vec3::new(0.0, -0.140, -0.036), Vec3::new(0.020, 0.022, 0.030));
            let chin = hump(Vec3::new(0.0, -0.105, -0.080), Vec3::new(0.035, 0.030, 0.040));
            let brow = hump(Vec3::new(0.030, 0.024, -0.090), Vec3::new(0.030, 0.012, 0.030));
            to.x *= 1.0 + self.jaw * jaw + self.cheeks * cheek + self.nose_wide * nose;
            to.x *= 1.0 - self.slender * neck;
            to.z += self.slender.max(0.0) * 0.055 * throat;
            to.z -= self.nose * nose + self.chin * chin - self.brow * brow;
            to.y -= self.long * smoothstep(0.0, -0.09, q.y) * face * smoothstep(-0.17, -0.12, q.y);
        }
        to * self.tall
    }
}

/// The bones of one person.
pub struct Skeleton {
    pub parents: [Option<usize>; BONES],
    /// Where each joint is, seen from its parent, with the arms hanging down.
    pub offsets: [Vec3; BONES],
    /// From the sculpted body to each bone.
    pub binds: Vec<Mat4>,
}

impl Skeleton {
    pub fn new(look: &Look) -> Self {
        let build = Build::new(look);
        let at: Vec<Vec3> = PARTS.joints.iter().map(|j| build.bend(j.1)).collect();
        let turns: [Quat; BONES] = std::array::from_fn(|i| {
            // Joints are at rest with the arms down, but the arms were sculpted
            // held out.
            let Some(arm) = bone::ARMS.into_iter().find(|&arm| (arm..arm + 3).contains(&i)) else {
                return Quat::IDENTITY;
            };
            let along = if i == arm { at[arm + 1] - at[arm] } else { at[arm + 2] - at[arm + 1] };
            Quat::from_rotation_z(along.x.atan2(-along.y))
        });
        let parents = std::array::from_fn(|i| PARTS.joints[i].0);
        Self {
            parents,
            offsets: std::array::from_fn(|i| match PARTS.joints[i].0 {
                Some(parent) => turns[parent].inverse() * (at[i] - at[parent]),
                None => at[i],
            }),
            binds: (0..BONES)
                .map(|i| Mat4::from_rotation_translation(turns[i], at[i]).inverse())
                .collect(),
        }
    }

    pub fn upper(&self) -> f32 {
        self.offsets[bone::ARMS[1] + 1].length()
    }

    pub fn lower(&self) -> f32 {
        self.offsets[bone::ARMS[1] + 2].length()
    }
}

/// The parts that make up someone who looks like this.
fn parts(look: &Look) -> Vec<&'static str> {
    if look.bones {
        let mut all = vec!["skull", "bones"];
        all.extend(look.helm.then_some("helm"));
        all.extend(match look.outfit {
            _ if look.bare => &[][..],
            Outfit::Mail => &["mail", "belt", "buckle"],
            Outfit::Leather => &["jerkin", "belt", "buckle"],
            outfit => garment(outfit, false),
        });
        return all;
    }
    let mut all = vec!["head", "eyes", "brows", "hand"];
    let coif = look.helm && look.outfit == Outfit::Mail;
    let hair = match look.hair {
        _ if look.kerchief.is_some() => "kerchief",
        Hair::Hood if !look.helm => "hood",
        Hair::Hood | Hair::Bald => "",
        _ if coif => "",
        _ if look.woman => "hair_woman",
        // A helmet hides it.
        Hair::Short if look.helm => "",
        Hair::Short => "hair_short",
        Hair::Long => "hair_long",
    };
    all.extend((!hair.is_empty()).then_some(hair));
    if look.beard && !look.woman {
        all.push(if look.face.is_multiple_of(3) { "beard_long" } else { "beard_short" });
    }
    if look.helm {
        all.push("helm");
        all.extend(coif.then_some("coif"));
    }
    let gown = look.woman && matches!(look.outfit, Outfit::Tunic | Outfit::Apron);
    all.extend(garment(look.outfit, gown));
    if look.outfit != Outfit::Robe && !gown {
        all.push("hose");
    }
    all.push(if look.barefoot { "feet" } else { "boots" });
    all
}

/// The parts that belong to a piece of clothing.
fn garment(outfit: Outfit, gown: bool) -> &'static [&'static str] {
    match outfit {
        Outfit::Tunic if gown => &["gown", "belt", "buckle"],
        Outfit::Tunic => &["tunic", "belt", "buckle"],
        Outfit::Apron if gown => &["gown", "apron"],
        Outfit::Apron => &["tunic", "apron"],
        Outfit::Leather => &["tunic", "jerkin", "bracers", "belt", "buckle"],
        Outfit::Mail => &["mail", "undersleeves", "bracers", "belt", "buckle"],
        Outfit::Robe => &["robe", "mantle"],
        Outfit::Noble => &["noble", "collar", "trim", "chain", "belt", "buckle"],
    }
}

const LEATHER: Vec3 = Vec3::new(0.125, 0.075, 0.042);
/// The pictures are painted a bit darker than white.
const BRIGHTEN: f32 = 1.3;

fn tint(name: &str, look: &Look) -> Vec3 {
    let color = match PARTS.parts[name].paint {
        Paint::Skin => look.skin,
        Paint::Cloth => look.cloth,
        Paint::Hair if name == "brows" => look.hair_color * 0.8,
        Paint::Hair => look.hair_color,
        Paint::Leather if name == "boots" => LEATHER * 0.75,
        Paint::Leather if name == "belt" => LEATHER * 0.7,
        Paint::Leather => LEATHER,
        Paint::Metal => IRON * 1.1,
        Paint::Hose => look.cloth.lerp(Vec3::splat(0.09), 0.65),
        // The dead have clouded eyes.
        Paint::Eyes if look.undead => return Vec3::new(3.2, 3.0, 2.0),
        Paint::Eyes => return Vec3::splat(0.6),
        Paint::Fur => Vec3::new(0.24, 0.16, 0.10),
        Paint::Gold => Vec3::new(0.75, 0.48, 0.13),
        Paint::Bone => Vec3::splat(0.62),
        Paint::Dark if name == "kerchief" => look.kerchief.unwrap_or(look.cloth),
        Paint::Dark if name == "hood" => look.hood.unwrap_or(look.cloth) * 0.8,
        Paint::Dark => look.cloth * 0.65,
    };
    color * BRIGHTEN
}

#[derive(Default)]
pub struct Joined {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    tangents: Vec<[f32; 4]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    bones: Vec<[u16; 4]>,
    weights: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Joined {
    /// Adds a part, or those triangles of it that `wanted` says yes to.
    fn add(
        &mut self,
        name: &str,
        level: usize,
        color: Vec3,
        place: impl Fn(&Vertex) -> (Vec3, Quat),
        wanted: impl Fn(&Vertex) -> bool,
    ) {
        self.join(&PARTS.parts[name].levels[level], color, place, wanted);
    }

    /// Adds a part as it was sculpted.
    pub fn whole(&mut self, part: &Level) {
        self.join(part, Vec3::ONE, |v| (v.at, Quat::IDENTITY), |_| true);
    }

    fn join(
        &mut self,
        part: &Level,
        color: Vec3,
        place: impl Fn(&Vertex) -> (Vec3, Quat),
        wanted: impl Fn(&Vertex) -> bool,
    ) {
        let color = color.extend(1.0).to_array();
        let Level { vertices, indices } = part;
        let mut known = vec![u32::MAX; vertices.len()];
        for triangle in indices.as_chunks::<3>().0 {
            if !triangle.iter().all(|&i| wanted(&vertices[i as usize])) {
                continue;
            }
            for &i in triangle {
                let i = i as usize;
                if known[i] == u32::MAX {
                    known[i] = self.positions.len() as u32;
                    let v = &vertices[i];
                    let (at, turn) = place(v);
                    self.positions.push(at.to_array());
                    self.normals.push((turn * v.normal).to_array());
                    self.tangents.push((turn * v.tangent.xyz()).extend(v.tangent.w).to_array());
                    self.uvs.push(v.uv.to_array());
                    self.colors.push(color);
                    self.bones.push(v.bones.map(u16::from));
                    self.weights.push(v.weights.map(|w| w as f32 / 255.0));
                }
                self.indices.push(known[i]);
            }
        }
    }

    pub fn build(self, bends: bool) -> Mesh {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, self.tangents)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
            .with_inserted_indices(Indices::U32(self.indices));
        if bends {
            let bones = VertexAttributeValues::Uint16x4(self.bones);
            mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, bones);
            mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, self.weights);
        }
        mesh
    }
}

/// Someone's whole body, for seeing it from close by up to far away.
pub fn whole(look: &Look) -> [Mesh; LEVELS] {
    let build = Build::new(look);
    let parts = parts(look);
    std::array::from_fn(|level| {
        let mut all = Joined::default();
        for name in &parts {
            // Nobody can tell from there.
            if level == 2 && matches!(*name, "eyes" | "brows" | "buckle" | "chain") {
                continue;
            }
            all.add(
                name,
                level,
                tint(name, look),
                |v| (build.bend(v.at), Quat::IDENTITY),
                |_| true,
            );
        }
        all.build(true)
    })
}

/// The right or left arm as its owner sees it: what hangs from the elbow, and
/// the hand from its wrist.
pub fn arm(look: &Look, side: usize) -> [Mesh; 2] {
    let skeleton = Skeleton::new(look);
    let build = Build::new(look);
    let first = bone::ARMS[side];
    let belongs = |v: &Vertex, least: f32| {
        let own = (0..4).filter(|&i| (first..first + 3).contains(&(v.bones[i] as usize)));
        own.map(|i| v.weights[i] as f32 / 255.0).sum::<f32>() > least
    };
    let hang = |bone: usize| {
        let bind = skeleton.binds[bone];
        let turn = bind.to_scale_rotation_translation().1;
        move |v: &Vertex| (bind.transform_point3(build.bend(v.at)), turn)
    };
    let mut sleeve = Joined::default();
    let gown = look.woman && matches!(look.outfit, Outfit::Tunic | Outfit::Apron);
    for name in garment(look.outfit, gown) {
        if matches!(
            *name,
            "tunic" | "gown" | "robe" | "noble" | "mail" | "undersleeves" | "bracers"
        ) {
            let elbow = skeleton.binds[first + 1];
            sleeve.add(name, 0, tint(name, look), hang(first + 1), |v| {
                let y = elbow.transform_point3(build.bend(v.at)).y;
                belongs(v, 0.9) && y < 0.25
            });
        }
    }
    let mut hand = Joined::default();
    hand.add("hand", 0, tint("hand", look), hang(first + 2), |v| belongs(v, 0.9));
    [sleeve.build(false), hand.build(false)]
}

/// Clothes that nobody wears, lying on the ground.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Piece {
    Outfit(Outfit),
    Hood,
    Helm,
    Boots,
}

/// `color` is that of the cloth, or of the metal if it is made of that.
pub fn empty(piece: Piece, color: Vec3) -> Mesh {
    let outfit = if let Piece::Outfit(outfit) = piece { outfit } else { Outfit::Tunic };
    let look = Look { cloth: color, hood: Some(color), ..Look::plain(outfit) };
    let metal = matches!(piece, Piece::Helm | Piece::Outfit(Outfit::Mail | Outfit::Leather));
    let (names, low): (&[&str], f32) = match piece {
        Piece::Outfit(Outfit::Robe) => (garment(outfit, false), 0.05),
        Piece::Outfit(Outfit::Noble) => (garment(outfit, false), 0.29),
        // Without the clothes underneath.
        Piece::Outfit(Outfit::Leather) => (&["jerkin"], 0.80),
        Piece::Outfit(Outfit::Mail) => (&["mail"], 0.56),
        Piece::Outfit(_) => (garment(outfit, false), 0.63),
        Piece::Hood => (&["hood"], 1.32),
        Piece::Helm => (&["helm"], 1.63),
        Piece::Boots => (&["boots"], 0.0),
    };
    let mut all = Joined::default();
    for name in names {
        let color = if metal { color * BRIGHTEN } else { tint(name, &look) };
        all.add(name, 1, color, |v| (v.at - Vec3::Y * low, Quat::IDENTITY), |_| true);
    }
    all.build(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people::CLOTHS;

    #[test]
    fn every_look_can_be_put_together() {
        let outfits = [
            Outfit::Tunic,
            Outfit::Leather,
            Outfit::Apron,
            Outfit::Robe,
            Outfit::Mail,
            Outfit::Noble,
        ];
        let mut rng = Rng::new(3);
        for i in 0..120 {
            let mut look = Look::random(&mut rng, outfits[i % 6], i % 2 == 0);
            look.helm = i % 5 == 0;
            look.barefoot = i % 7 == 0;
            let sizes = whole(&look).map(|mesh| mesh.indices().unwrap().len() / 3);
            assert!(sizes[0] > 4000 && sizes[0] < 17_000, "{look:?}: {sizes:?}");
            assert!(sizes[1] * 3 < sizes[0] && sizes[2] * 9 < sizes[0], "{look:?}: {sizes:?}");
            for side in 0..2 {
                assert!(arm(&look, side).iter().all(|m| m.count_vertices() > 50), "{look:?}");
            }
            assert!(!look.woman || !parts(&look).iter().any(|p| p.starts_with("beard")));
        }
    }

    #[test]
    fn the_dead_and_pirates_can_be_put_together_too() {
        for outfit in [Outfit::Tunic, Outfit::Leather, Outfit::Mail] {
            for bare in [false, true] {
                let dead = Look { bones: true, bare, helm: !bare, ..Look::plain(outfit) };
                assert!(!parts(&dead).iter().any(|p| ["head", "hand", "boots"].contains(p)));
                let size = whole(&dead)[0].indices().unwrap().len() / 3;
                assert!((10_000..17_000).contains(&size), "{outfit:?}: {size}");
            }
            let pirate = Look { kerchief: Some(CLOTHS[1]), ..Look::plain(outfit) };
            assert!(parts(&pirate).contains(&"kerchief"));
            assert!(!parts(&pirate).contains(&"hair_short"));
        }
    }

    #[test]
    fn the_skeleton_stands_on_its_feet() {
        let look = Look::plain(Outfit::Tunic);
        let skeleton = Skeleton::new(&look);
        for side in bone::LEGS {
            let mut at = Vec3::ZERO;
            let mut joint = Some(side + 2);
            while let Some(i) = joint {
                at += skeleton.offsets[i];
                joint = skeleton.parents[i];
            }
            assert!((0.06..0.11).contains(&at.y), "ankle at {at}");
        }
        assert!((0.26..0.31).contains(&skeleton.upper()));
        assert!((0.23..0.28).contains(&skeleton.lower()));
        // Weights always add up.
        for part in PARTS.parts.values() {
            for v in part.levels.iter().flat_map(|l| &l.vertices) {
                assert_eq!(v.weights.iter().map(|&w| w as u32).sum::<u32>(), 255);
                assert!(v.bones.iter().all(|&b| (b as usize) < BONES));
            }
        }
    }
}
