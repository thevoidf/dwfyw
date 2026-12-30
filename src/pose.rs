//! How bodies are held and how they move: walking, sitting, and every way to
//! hit someone.

use crate::{
    body::{BONES, PALM, Skeleton, bone},
    items::{BOW_TIP, Item, Style},
    terrain::smoothstep,
};
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI};

/// The point in a swing, 0..1, when the weapon connects.
pub const SWING_IMPACT: f32 = 0.45;

/// The turn of every joint. Without any, someone stands up straight with
/// their arms hanging down.
#[derive(Clone, Copy)]
pub struct Pose {
    /// How far the hips are from where they are while standing.
    pub shift: Vec3,
    pub turn: [Quat; BONES],
    /// How the right hand holds what is in it.
    pub grip: Quat,
}

/// What hangs from a hand points ahead.
pub fn loose_grip() -> Quat {
    Quat::from_rotation_x(-FRAC_PI_2 * 0.92)
}

impl Default for Pose {
    fn default() -> Self {
        Self { shift: Vec3::ZERO, turn: [Quat::IDENTITY; BONES], grip: loose_grip() }
    }
}

impl Pose {
    pub fn blend(&mut self, other: &Self, share: f32) {
        self.shift = self.shift.lerp(other.shift, share);
        self.grip = self.grip.slerp(other.grip, share);
        for (turn, goal) in self.turn.iter_mut().zip(&other.turn) {
            *turn = turn.slerp(*goal, share);
        }
    }

    /// Where a joint is and how it is turned, around the feet.
    fn joint(&self, bones: &Skeleton, joint: usize) -> (Vec3, Quat) {
        let Some(parent) = bones.parents[joint] else {
            return (bones.offsets[joint] + self.shift, self.turn[joint]);
        };
        let (at, turn) = self.joint(bones, parent);
        (at + turn * bones.offsets[joint], turn * self.turn[joint])
    }

    /// Turns the back, keeping the eyes ahead. `twist` is to the left.
    fn bend(&mut self, twist: f32, lean: f32) {
        let part = |share: f32| Quat::from_euler(EulerRot::YXZ, twist * share, -lean * share, 0.0);
        self.turn[bone::PELVIS] *= part(0.25);
        self.turn[bone::SPINE] *= part(0.35);
        self.turn[bone::CHEST] *= part(0.40);
        let back = Quat::from_euler(EulerRot::YXZ, -twist * 0.42, lean * 0.35, 0.0);
        self.turn[bone::NECK] *= back;
        self.turn[bone::HEAD] *= back;
    }

    /// Reaches out with an arm, so that the fist holds something at `grip`.
    fn reach(&mut self, bones: &Skeleton, side: usize, grip: &Grip) {
        let first = bone::ARMS[side];
        let out = [-1.0, 1.0][side];
        let (_, chest) = self.joint(bones, bone::CHEST);
        let (shoulder, _) = self.joint(bones, first);
        let palm = PALM * Vec3::new(out, 1.0, 1.0);
        let (upper, lower) = (bones.upper(), bones.lower());
        let held = grip.turn();
        let mut hand = held * loose_fist();
        let mut found = (Quat::IDENTITY, Quat::IDENTITY);
        // The wrist only bends so far, and how it bends changes where it is.
        for _ in 0..3 {
            let wrist = grip.at - hand * palm;
            let d = wrist - shoulder;
            let far = d.length().clamp(0.12, (upper + lower) * 0.995);
            let way = d.normalize_or(Vec3::NEG_Z);
            let bend = ((far * far + upper * upper - lower * lower) / (2.0 * far * upper))
                .clamp(-1.0, 1.0)
                .acos();
            // Elbows point down and outwards.
            let hint = Vec3::new(out * 0.55, -1.0, 0.25);
            let aside = hint.reject_from_normalized(way).normalize_or(Vec3::X * out);
            let elbow = (way * bend.cos() + aside * bend.sin()) * upper;
            let on = (way * far - elbow).normalize_or(way);
            let hinge = elbow.cross(on).normalize_or(Vec3::X);
            let frame =
                |down: Vec3| Quat::from_mat3(&Mat3::from_cols(hinge, -down, hinge.cross(-down)));
            found = (frame(elbow / upper), frame(on));
            let straight = Quat::from_rotation_arc(hand * Vec3::NEG_Y, on);
            let (axis, angle) = straight.to_axis_angle();
            if angle > WRIST {
                hand = Quat::from_axis_angle(axis, angle - WRIST) * hand;
            }
        }
        let (arm, forearm) = found;
        let bent = forearm.inverse() * hand;
        // Most of the twist of a hand happens in the forearm.
        let twist = Quat::from_xyzw(0.0, bent.y, 0.0, bent.w).normalize();
        let most = Quat::IDENTITY.slerp(twist, 0.6);
        self.turn[first] = chest.inverse() * arm;
        self.turn[first + 1] = arm.inverse() * forearm * most;
        self.turn[first + 2] = most.inverse() * bent;
        if side == 1 {
            self.grip = hand.inverse() * held;
        }
    }
}

/// The arm that its owner sees, with a hand holding something at `grip`, where
/// the eyes are at zero. Returns the elbow, the hand as seen from there, and how
/// the thing is turned in the hand.
pub fn view_arm(bones: &Skeleton, side: usize, grip: &Grip) -> (Transform, Transform, Quat) {
    let out = [-1.0, 1.0][side];
    let palm = PALM * Vec3::new(out, 1.0, 1.0);
    let lower = bones.lower();
    let held = grip.turn();
    let mut hand = held * loose_fist();
    let mut on = Vec3::NEG_Z;
    // Arms come from below, out of sight.
    let from = Vec3::new(out * 0.36, -0.58, 0.06);
    for _ in 0..3 {
        on = (grip.at - hand * palm - from).normalize_or(on);
        let straight = Quat::from_rotation_arc(hand * Vec3::NEG_Y, on);
        let (axis, angle) = straight.to_axis_angle();
        if angle > WRIST {
            hand = Quat::from_axis_angle(axis, angle - WRIST) * hand;
        }
    }
    let straight = Quat::from_rotation_arc(Vec3::NEG_Y, on);
    let bent = straight.inverse() * hand;
    let twist = Quat::from_xyzw(0.0, bent.y, 0.0, bent.w).normalize();
    let most = Quat::IDENTITY.slerp(twist, 0.7);
    let elbow = Transform::from_translation(grip.at - hand * palm - on * lower)
        .with_rotation(straight * most);
    let hand_seen = Transform::from_xyz(0.0, -lower, 0.0).with_rotation(most.inverse() * bent);
    (elbow, hand_seen, hand.inverse() * held)
}

/// How far a wrist bends.
const WRIST: f32 = 0.7;

/// From how something is held to how the fist around it is turned: it lies
/// across the hand, with the thumb towards its upper end.
fn loose_fist() -> Quat {
    Quat::from_rotation_x(FRAC_PI_2)
}

/// A hand on something, as seen by who holds it: the feet are at zero, and
/// they look towards -Z.
#[derive(Clone, Copy, Debug)]
pub struct Grip {
    pub at: Vec3,
    /// Where the upper end of it points.
    pub blade: Vec3,
    /// Where its edge or the knuckles point.
    pub edge: Vec3,
}

impl Grip {
    /// The turn of a weapon, which was made with its blade along Y and the edge
    /// towards -Z.
    pub fn turn(&self) -> Quat {
        let up = self.blade.normalize_or(Vec3::Y);
        let back = -self.edge.reject_from_normalized(up).normalize_or(up.any_orthonormal_vector());
        Quat::from_mat3(&Mat3::from_cols(up.cross(back), up, back))
    }

    fn mirrored(self) -> Self {
        let flip = Vec3::new(-1.0, 1.0, 1.0);
        Self { at: self.at * flip, blade: self.blade * flip, edge: self.edge * flip }
    }

    /// Further along what is held.
    fn along(self, far: f32) -> Self {
        Self { at: self.at + self.blade.normalize_or(Vec3::Y) * far, ..self }
    }
}

/// One moment of a blow: when it is, the right hand, and how far the body turns
/// to the left, leans ahead and steps forward.
type Key = (f32, [f32; 3], [f32; 3], [f32; 3], [f32; 3]);

/// What the other hand does.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Other {
    /// Whatever it likes.
    Free,
    /// Holds the same thing, this far along it.
    Shares(f32),
    /// Guards the chin.
    Guards,
    /// The same as the first.
    Joins,
}

struct Move {
    keys: &'static [Key],
    other: Other,
    /// Done with the left hand.
    left: bool,
}

const fn blow(keys: &'static [Key], other: Other) -> Move {
    Move { keys, other, left: false }
}

/// Down from the right shoulder to the left hip.
const SLASH: Move = blow(
    &[
        (0.20, [0.34, 1.60, 0.00], [0.35, 0.75, 0.55], [-0.1, 0.6, -0.8], [-0.60, -0.05, 0.0]),
        (0.35, [0.36, 1.50, -0.28], [0.55, 0.75, -0.35], [-0.6, 0.0, -0.8], [-0.25, 0.10, 0.5]),
        (0.45, [0.06, 1.28, -0.56], [0.00, 0.20, -1.00], [-0.7, -0.7, 0.0], [0.25, 0.22, 1.0]),
        (0.57, [-0.26, 1.02, -0.36], [-0.85, -0.35, -0.40], [-0.2, -0.6, 0.7], [0.60, 0.24, 1.0]),
        (0.72, [-0.28, 1.00, -0.28], [-0.90, -0.25, 0.10], [-0.2, -0.6, 0.7], [0.62, 0.18, 0.8]),
    ],
    Other::Free,
);
/// Back from the left, level.
const BACKHAND: Move = blow(
    &[
        (0.20, [-0.24, 1.34, -0.28], [-0.55, 0.40, 0.60], [-0.7, 0.0, -0.7], [0.60, 0.06, 0.2]),
        (0.35, [-0.14, 1.32, -0.42], [-0.90, 0.22, -0.30], [0.2, 0.0, -1.0], [0.40, 0.12, 0.6]),
        (0.45, [0.14, 1.30, -0.57], [-0.05, 0.10, -1.00], [1.0, 0.0, 0.0], [-0.05, 0.16, 1.0]),
        (0.57, [0.46, 1.26, -0.32], [0.90, 0.10, -0.25], [0.2, 0.0, 1.0], [-0.50, 0.10, 1.0]),
        (0.72, [0.50, 1.22, -0.16], [0.85, 0.20, 0.40], [0.0, 0.0, 1.0], [-0.55, 0.05, 0.8]),
    ],
    Other::Free,
);
/// Straight down on the head.
const CHOP: Move = blow(
    &[
        (0.22, [0.17, 1.78, -0.02], [0.05, 0.55, 0.85], [0.0, 0.8, -0.5], [-0.25, -0.12, 0.0]),
        (0.35, [0.15, 1.74, -0.26], [0.00, 1.00, -0.10], [0.0, 0.0, -1.0], [-0.10, 0.10, 0.5]),
        (0.45, [0.07, 1.36, -0.56], [0.00, 0.32, -1.00], [0.0, -1.0, -0.3], [0.12, 0.32, 1.0]),
        (0.57, [0.02, 1.00, -0.48], [0.00, -0.45, -0.90], [0.0, -0.9, 0.4], [0.20, 0.42, 1.0]),
        (0.72, [0.03, 0.98, -0.42], [0.00, -0.40, -0.90], [0.0, -0.9, 0.4], [0.18, 0.32, 0.8]),
    ],
    Other::Free,
);
const SWINGS: &[Move] = &[SLASH, BACKHAND, CHOP];

const HAFT: Other = Other::Shares(-0.15);
const GREAT_SWINGS: &[Move] = &[
    blow(
        &[
            (0.22, [0.24, 1.50, -0.12], [0.35, 0.70, 0.60], [-0.1, 0.6, -0.8], [-0.65, -0.05, 0.0]),
            (0.35, [0.22, 1.46, -0.34], [0.60, 0.75, -0.30], [-0.6, 0.0, -0.8], [-0.35, 0.12, 0.5]),
            (0.45, [0.02, 1.20, -0.50], [0.00, 0.12, -1.0], [-0.7, -0.7, 0.0], [0.15, 0.28, 1.1]),
            (
                0.57,
                [-0.18, 1.00, -0.38],
                [-0.85, -0.35, -0.4],
                [-0.2, -0.6, 0.7],
                [0.60, 0.30, 1.1],
            ),
            (0.74, [-0.20, 0.98, -0.32], [-0.90, -0.20, 0.0], [-0.2, -0.6, 0.7], [0.65, 0.20, 0.9]),
        ],
        HAFT,
    ),
    blow(
        &[
            (0.22, [-0.14, 1.30, -0.28], [-0.60, 0.35, 0.65], [-0.7, 0.0, -0.7], [0.70, 0.02, 0.2]),
            (0.35, [-0.10, 1.26, -0.40], [-0.90, 0.15, -0.35], [0.2, 0.0, -1.0], [0.45, 0.12, 0.6]),
            (0.45, [0.06, 1.20, -0.50], [0.00, 0.05, -1.00], [1.0, 0.0, 0.0], [0.0, 0.20, 1.1]),
            (0.57, [0.24, 1.18, -0.38], [0.90, 0.10, -0.25], [0.2, 0.0, 1.0], [-0.50, 0.16, 1.1]),
            (0.74, [0.28, 1.20, -0.26], [0.80, 0.25, 0.50], [0.0, 0.0, 1.0], [-0.60, 0.08, 0.9]),
        ],
        HAFT,
    ),
    blow(
        &[
            (0.24, [0.07, 1.68, -0.16], [0.00, 0.45, 0.90], [0.0, 0.8, -0.5], [-0.12, -0.16, 0.0]),
            (0.35, [0.06, 1.66, -0.34], [0.00, 1.00, -0.20], [0.0, 0.0, -1.0], [0.0, 0.12, 0.6]),
            (0.45, [0.04, 1.22, -0.50], [0.00, 0.10, -1.00], [0.0, -1.0, -0.2], [0.05, 0.38, 1.1]),
            (0.57, [0.02, 0.94, -0.42], [0.00, -0.60, -0.80], [0.0, -0.8, 0.6], [0.08, 0.50, 1.1]),
            (0.74, [0.03, 0.94, -0.40], [0.00, -0.55, -0.80], [0.0, -0.8, 0.6], [0.06, 0.40, 0.9]),
        ],
        HAFT,
    ),
];

const THRUST: Move = blow(
    &[
        (0.22, [0.30, 1.06, 0.12], [-0.05, 0.05, -1.0], [0.0, -1.0, 0.0], [-0.55, 0.02, 0.0]),
        (0.35, [0.28, 1.12, -0.16], [-0.05, 0.08, -1.0], [0.0, -1.0, 0.0], [-0.25, 0.12, 0.7]),
        (0.45, [0.13, 1.26, -0.58], [0.0, 0.08, -1.0], [0.0, -1.0, 0.0], [0.40, 0.28, 1.2]),
        (0.60, [0.12, 1.26, -0.58], [0.0, 0.06, -1.0], [0.0, -1.0, 0.0], [0.42, 0.28, 1.2]),
        (0.76, [0.24, 1.14, -0.24], [-0.05, 0.05, -1.0], [0.0, -1.0, 0.0], [-0.05, 0.10, 0.7]),
    ],
    Other::Free,
);
/// From over the shoulder.
const STAB: Move = blow(
    &[
        (0.22, [0.32, 1.60, 0.06], [-0.06, -0.08, -1.0], [0.0, -1.0, 0.0], [-0.55, -0.05, 0.0]),
        (0.35, [0.30, 1.62, -0.18], [-0.06, -0.10, -1.0], [0.0, -1.0, 0.0], [-0.20, 0.10, 0.6]),
        (0.45, [0.12, 1.46, -0.56], [0.0, -0.22, -1.0], [0.0, -1.0, 0.2], [0.38, 0.30, 1.1]),
        (0.60, [0.11, 1.42, -0.56], [0.0, -0.26, -1.0], [0.0, -1.0, 0.2], [0.42, 0.32, 1.1]),
        (0.76, [0.24, 1.36, -0.26], [-0.05, 0.0, -1.0], [0.0, -1.0, 0.0], [0.0, 0.12, 0.6]),
    ],
    Other::Free,
);
const THRUSTS: &[Move] = &[THRUST, STAB];
const KNIFE: &[Move] = &[SLASH, THRUST, BACKHAND];

const PUNCH: &[Key] = &[
    (0.20, [0.24, 1.28, 0.00], [-0.3, 0.9, 0.0], [0.0, 0.0, -1.0], [-0.45, 0.0, 0.0]),
    (0.34, [0.20, 1.34, -0.24], [-0.7, 0.6, 0.0], [0.0, 0.0, -1.0], [-0.10, 0.08, 0.5]),
    (0.45, [0.04, 1.47, -0.60], [-1.0, 0.1, 0.0], [0.0, 0.0, -1.0], [0.55, 0.20, 0.9]),
    (0.55, [0.05, 1.46, -0.56], [-1.0, 0.2, 0.0], [0.0, 0.0, -1.0], [0.50, 0.18, 0.9]),
    (0.75, [0.16, 1.38, -0.32], [-0.4, 0.8, 0.0], [0.0, 0.1, -1.0], [0.05, 0.08, 0.4]),
];
const HOOK: &[Key] = &[
    (0.20, [0.42, 1.18, -0.02], [-0.2, 0.9, 0.0], [0.4, 0.0, -0.9], [-0.60, 0.02, 0.0]),
    (0.34, [0.50, 1.36, -0.26], [-0.3, 0.9, 0.2], [0.2, 0.0, -1.0], [-0.20, 0.08, 0.5]),
    (0.45, [0.08, 1.48, -0.46], [-0.2, 0.9, -0.2], [-0.9, 0.0, -0.5], [0.55, 0.14, 0.9]),
    (0.58, [-0.14, 1.44, -0.34], [0.0, 0.9, -0.3], [-1.0, 0.0, -0.1], [0.75, 0.12, 0.9]),
    (0.75, [0.08, 1.38, -0.30], [-0.3, 0.9, 0.0], [-0.3, 0.1, -0.9], [0.20, 0.06, 0.4]),
];
const PUNCHES: &[Move] = &[
    blow(PUNCH, Other::Guards),
    Move { keys: PUNCH, other: Other::Guards, left: true },
    blow(HOOK, Other::Guards),
];

const RAKE: &[Key] = &[
    (0.24, [0.34, 1.66, -0.16], [-0.8, 0.3, 0.5], [0.0, 0.8, -0.5], [-0.50, -0.12, 0.0]),
    (0.36, [0.28, 1.62, -0.38], [-1.0, 0.0, 0.1], [0.0, 0.2, -1.0], [-0.10, 0.12, 0.5]),
    (0.45, [0.10, 1.32, -0.56], [-1.0, 0.1, 0.0], [-0.1, -0.6, -0.8], [0.35, 0.34, 0.9]),
    (0.60, [-0.10, 1.02, -0.42], [-1.0, 0.1, 0.0], [-0.3, -0.9, -0.3], [0.60, 0.42, 0.9]),
    (0.78, [0.04, 1.10, -0.40], [-1.0, 0.2, 0.0], [0.0, -0.4, -0.9], [0.25, 0.25, 0.4]),
];
const LUNGE: &[Key] = &[
    (0.24, [0.32, 1.52, -0.16], [-0.7, 0.7, 0.2], [0.0, 0.4, -0.9], [0.0, -0.18, 0.0]),
    (0.36, [0.30, 1.52, -0.42], [-0.8, 0.5, 0.0], [0.0, 0.1, -1.0], [0.0, 0.12, 0.6]),
    (0.45, [0.13, 1.44, -0.56], [-0.6, 0.8, 0.0], [-0.3, -0.1, -0.9], [0.0, 0.42, 1.0]),
    (0.60, [0.10, 1.24, -0.42], [-0.6, 0.8, 0.0], [-0.4, -0.4, -0.8], [0.0, 0.48, 1.0]),
    (0.78, [0.16, 1.30, -0.42], [-0.7, 0.6, 0.0], [0.0, 0.0, -1.0], [0.0, 0.25, 0.4]),
];
const CLAWS: &[Move] = &[
    blow(RAKE, Other::Free),
    blow(LUNGE, Other::Joins),
    Move { keys: RAKE, other: Other::Free, left: true },
];

/// How someone fights with what they hold.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Fighting {
    #[default]
    Fists,
    Claws,
    Knife,
    Swing,
    Great,
    Thrust,
}

impl Fighting {
    #[cfg(test)]
    pub const ALL: [Self; 6] =
        [Self::Fists, Self::Claws, Self::Knife, Self::Swing, Self::Great, Self::Thrust];

    pub fn with(held: Option<Item>, undead: bool) -> Self {
        match held.and_then(|item| Some((item.plain(), item.weapon()?.style))) {
            Some((Item::Dagger, _)) => Self::Knife,
            Some((_, Style::Swing)) => Self::Swing,
            Some((_, Style::TwoHanded)) => Self::Great,
            Some((_, Style::Thrust)) => Self::Thrust,
            _ if held.is_some() => Self::Swing,
            _ if undead => Self::Claws,
            _ => Self::Fists,
        }
    }

    fn moves(self) -> &'static [Move] {
        match self {
            Self::Fists => PUNCHES,
            Self::Claws => CLAWS,
            Self::Knife => KNIFE,
            Self::Swing => SWINGS,
            Self::Great => GREAT_SWINGS,
            Self::Thrust => THRUSTS,
        }
    }

    /// How many different blows there are, one after the other.
    pub fn blows(self) -> usize {
        self.moves().len()
    }

    /// Between blows: where the weapon waits.
    fn ready(self) -> Key {
        let (at, blade, edge) = match self {
            Self::Fists => ([0.15, 1.36, -0.32], [-0.3, 0.9, 0.1], [0.0, 0.2, -1.0]),
            Self::Claws => ([0.22, 1.34, -0.44], [-0.9, 0.3, 0.0], [0.0, 0.1, -1.0]),
            Self::Knife => ([0.22, 1.16, -0.34], [-0.2, 0.35, -0.9], [0.0, -0.9, -0.3]),
            Self::Swing => ([0.27, 1.14, -0.32], [-0.12, 0.80, -0.60], [0.0, -0.6, -0.8]),
            Self::Great => ([0.13, 1.08, -0.34], [0.05, 0.75, -0.65], [0.0, -0.6, -0.8]),
            Self::Thrust => ([0.27, 1.08, -0.14], [-0.08, 0.12, -1.0], [0.0, -1.0, 0.0]),
        };
        (0.0, at, blade, edge, [-0.18, 0.05, 0.25])
    }

    /// Where the weapon, or a fist, is held to stop a blow.
    fn guard(self) -> Key {
        let (at, blade, edge) = match self {
            Self::Fists | Self::Claws => ([0.13, 1.42, -0.42], [-0.4, 0.9, 0.0], [0.0, 0.2, -1.0]),
            Self::Knife => ([0.14, 1.38, -0.42], [-0.80, 0.60, -0.10], [0.0, 0.1, -1.0]),
            Self::Swing => ([0.20, 1.32, -0.44], [-0.85, 0.50, -0.15], [0.0, 0.2, -1.0]),
            Self::Great => ([0.12, 1.24, -0.42], [-0.60, 0.80, -0.10], [0.0, 0.1, -1.0]),
            Self::Thrust => ([0.20, 1.20, -0.40], [-0.60, 0.80, -0.10], [0.0, 0.1, -1.0]),
        };
        (0.0, at, blade, edge, [-0.10, 0.02, 0.45])
    }

    /// The share of a blow that this stops. Bare hands aren't much use.
    pub fn stops(self) -> f32 {
        match self {
            Self::Fists | Self::Claws => 0.4,
            Self::Knife => 0.5,
            Self::Swing | Self::Thrust => 0.7,
            Self::Great => 0.8,
        }
    }

    fn other(self) -> Other {
        match self {
            Self::Great => HAFT,
            Self::Fists => Other::Guards,
            Self::Claws => Other::Joins,
            _ => Other::Free,
        }
    }
}

/// Both hands and the body, at one moment of a fight.
#[derive(Clone, Copy, Debug)]
pub struct Stance {
    /// The left and the right hand, if they have something to do.
    pub hands: [Option<Grip>; 2],
    pub twist: f32,
    pub lean: f32,
    pub step: f32,
}

/// Runs smoothly through all moments of a blow, starting from and coming back
/// to where the weapon waits.
fn sample(keys: &[Key], ready: Key, t: f32) -> [Vec3; 4] {
    let count = keys.len() + 2;
    let key = |i: usize| -> (f32, [Vec3; 4]) {
        let k = if i == 0 {
            ready
        } else if i < count - 1 {
            keys[i - 1]
        } else {
            (1.0, ready.1, ready.2, ready.3, ready.4)
        };
        let unit = |v: [f32; 3]| Vec3::from(v).normalize();
        (k.0, [k.1.into(), unit(k.2), unit(k.3), k.4.into()])
    };
    let i = (1..count - 1).find(|&i| key(i).0 > t).unwrap_or(count - 1) - 1;
    let ((t0, a), (t1, b)) = (key(i), key(i + 1));
    let h = t1 - t0;
    let s = ((t - t0) / h).clamp(0.0, 1.0);
    std::array::from_fn(|n| {
        // It rests for an instant at both ends of the blow.
        let speed = |j: usize| {
            if j == 0 || j == 1 || j >= count - 2 {
                return Vec3::ZERO;
            }
            let ((before, p), (after, q)) = (key(j - 1), key(j + 1));
            (q[n] - p[n]) / (after - before)
        };
        let (s2, s3) = (s * s, s * s * s);
        a[n] * (2.0 * s3 - 3.0 * s2 + 1.0)
            + speed(i) * h * (s3 - 2.0 * s2 + s)
            + b[n] * (3.0 * s2 - 2.0 * s3)
            + speed(i + 1) * h * (s3 - s2)
    })
}

impl Stance {
    /// `blow` counts the blows, and `t` is how much of it is over, 0..1.
    pub fn new(fighting: Fighting, blow: usize, t: Option<f32>) -> Self {
        let ready = fighting.ready();
        let moves = fighting.moves();
        let current = &moves[blow % moves.len()];
        let (keys, other, left) = match t {
            Some(_) => (current.keys, current.other, current.left),
            None => (current.keys, fighting.other(), false),
        };
        // The left hand has its own place to come back to, as if in a mirror.
        let [at, blade, edge, body] = sample(keys, ready, t.unwrap_or(0.0));
        let grip = Grip { at, blade, edge };
        let waits = Grip { at: ready.1.into(), blade: ready.2.into(), edge: ready.3.into() };
        let second = match other {
            Other::Free if left || fighting == Fighting::Claws => Some(waits),
            Other::Free => None,
            Other::Shares(far) => Some(grip.along(far)),
            Other::Guards => Some(waits),
            Other::Joins => Some(grip.mirrored()),
        };
        let hands = match other {
            _ if left => [Some(grip.mirrored()), second],
            Other::Guards | Other::Free => [second.map(Grip::mirrored), Some(grip)],
            _ => [second, Some(grip)],
        };
        let twist = if left { -body.x } else { body.x };
        Self { hands, twist, lean: body.y, step: if left { -body.z } else { body.z } }
    }

    /// Moves the weapon from where it waits to where it stops blows. `far` is
    /// how much of the way, 0..1.
    pub fn raise(&mut self, fighting: Fighting, far: f32) {
        let far = smoothstep(0.0, 1.0, far);
        if far == 0.0 {
            return;
        }
        let (_, at, blade, edge, [twist, lean, step]) = fighting.guard();
        let guard = Grip { at: at.into(), blade: blade.into(), edge: edge.into() };
        let left = match fighting.other() {
            Other::Free => None,
            Other::Shares(along) => Some(guard.along(along)),
            Other::Guards | Other::Joins => Some(guard.mirrored()),
        };
        for (hand, goal) in self.hands.iter_mut().zip([left, Some(guard)]) {
            if let (Some(hand), Some(goal)) = (hand, goal) {
                hand.at = hand.at.lerp(goal.at, far);
                hand.blade = hand.blade.normalize().lerp(goal.blade.normalize(), far);
                hand.edge = hand.edge.normalize().lerp(goal.edge.normalize(), far);
            }
        }
        self.twist = self.twist.lerp(twist, far);
        self.lean = self.lean.lerp(lean, far);
        self.step = self.step.lerp(step, far);
    }

    /// Drawing a bow or aiming a crossbow. The left hand is on the string.
    pub fn shooting(style: Style, draw: f32) -> Self {
        let (up, ahead) = (Vec3::Y, Vec3::NEG_Z);
        let (right, left) = if style == Style::Crossbow {
            (Vec3::new(0.11, 1.42, -0.26), Vec3::new(0.09, 1.40, -0.50))
        } else {
            (BOW_HAND, BOW_HAND + nock(draw))
        };
        let grip = |at| Some(Grip { at, blade: up, edge: ahead });
        Self {
            hands: [grip(left), grip(right)],
            twist: if style == Style::Crossbow { -0.1 } else { 0.45 },
            lean: 0.02,
            step: 0.4,
        }
    }

    pub fn casting() -> Self {
        let hand = Grip {
            at: Vec3::new(-0.10, 1.44, -0.58),
            blade: Vec3::new(0.2, 1.0, 0.3),
            edge: Vec3::new(0.0, 0.3, -1.0),
        };
        Self { hands: [Some(hand), None], twist: -0.35, lean: 0.10, step: 0.5 }
    }

    pub fn apply(&self, pose: &mut Pose, bones: &Skeleton, still: f32) {
        // Only those who stand can put a foot forward.
        let step = self.step * still;
        let [left, right] = bone::LEGS;
        let x = Quat::from_rotation_x;
        let (ahead, behind) = if step >= 0.0 { (left, right) } else { (right, left) };
        let far = step.abs();
        pose.turn[ahead] *= x(0.46 * far);
        pose.turn[ahead + 1] *= x(-0.52 * far);
        pose.turn[ahead + 2] *= x(0.06 * far);
        pose.turn[behind] *= x(-0.30 * far);
        pose.turn[behind + 1] *= x(-0.24 * far);
        pose.turn[behind + 2] *= x(0.32 * far);
        pose.shift += Vec3::new(0.0, -0.050, -0.09) * far;
        pose.bend(self.twist, self.lean);
        for (side, hand) in self.hands.iter().enumerate() {
            if let Some(grip) = hand {
                let mut grip = *grip;
                grip.at += pose.shift;
                pose.reach(bones, side, &grip);
            }
        }
    }
}

const BOW_HAND: Vec3 = Vec3::new(0.10, 1.44, -0.56);

/// How far a bow is bent, 0..1, for how long it was drawn.
pub fn pull(draw: f32) -> f32 {
    smoothstep(0.0, 1.0, draw)
}

/// Where an arrow sits on the string, as seen from the hand that holds the bow.
pub fn nock(draw: f32) -> Vec3 {
    Vec3::new(0.0, ARROW_REST.y, BOW_TIP.z + 0.36 * pull(draw))
}

/// Where it lies against the bow, just above the fist.
pub const ARROW_REST: Vec3 = Vec3::new(-0.024, 0.05, 0.0);

/// What the legs and everything else do when nobody is fighting.
pub struct Gait {
    pub stride: f32,
    /// Metres per second, and which way that is compared to where they look:
    /// to the right and ahead.
    pub speed: f32,
    pub way: Vec2,
    pub grounded: bool,
    pub seated: bool,
    /// On the back of an animal, and how far their head is turned aside.
    pub astride: Option<f32>,
    pub undead: bool,
    /// Runs on, and is different for everyone.
    pub idle: f32,
}

impl Gait {
    pub fn pose(&self) -> Pose {
        let mut pose = Pose::default();
        let x = Quat::from_rotation_x;
        let xz = |x: f32, z: f32| Quat::from_euler(EulerRot::ZXY, z, x, 0.0);
        let breath = self.idle.sin();
        let turn = &mut pose.turn;
        let arms = bone::ARMS;
        if let Some(aside) = self.astride {
            // Knees apart, feet in the stirrups and hands on the reins.
            for (i, side) in [-1.0f32, 1.0].into_iter().enumerate() {
                let leg = bone::LEGS[i];
                turn[leg] = xz(0.92, side * 0.52);
                turn[leg + 1] = xz(-1.05, -side * 0.30);
                turn[leg + 2] = x(0.22);
                turn[arms[i]] = xz(0.36 + 0.01 * breath, side * 0.06);
                turn[arms[i] + 1] = Quat::from_euler(EulerRot::YXZ, side * 0.42, 1.15, 0.0);
            }
            // The faster they go, the more they lean forward.
            pose.bend(0.0, 0.06 + 0.02 * self.speed.min(12.0) + 0.015 * breath);
            self.glance(&mut pose);
            pose.turn[bone::HEAD] =
                Quat::from_rotation_y(aside.clamp(-1.1, 1.1)) * pose.turn[bone::HEAD];
            return pose;
        }
        if self.seated {
            for (i, side) in [-1.0f32, 1.0].into_iter().enumerate() {
                let leg = bone::LEGS[i];
                turn[leg] = xz(1.45, side * 0.10);
                turn[leg + 1] = x(-1.42);
                turn[arms[i]] = xz(0.42 + 0.01 * breath, side * 0.10);
                turn[arms[i] + 1] = Quat::from_euler(EulerRot::YXZ, side * 0.35, 1.0, 0.0);
            }
            pose.bend(0.0, 0.08 + 0.015 * breath);
            self.glance(&mut pose);
            return pose;
        }
        let reach = if self.grounded { (self.speed / 7.0).min(1.0).powf(0.7) * 0.85 } else { 0.35 };
        let run = smoothstep(3.0, 6.0, self.speed);
        let s = self.stride.sin();
        // Hips point where the feet go, the rest of the body doesn't.
        let aside = if self.speed > 0.4 {
            let way = if self.way.y < -0.3 { -self.way } else { self.way };
            (-way.x).atan2(way.y.max(0.35)).clamp(-0.8, 0.8)
        } else {
            0.0
        };
        for (i, side) in [-1.0f32, 1.0].into_iter().enumerate() {
            let phase = self.stride + i as f32 * PI;
            let (s, c) = phase.sin_cos();
            let limp = if self.undead && i == 0 { 0.5 } else { 1.0 };
            let thigh = reach * (s * limp + 0.10 + 0.18 * run);
            let lift = c.max(0.0).powf(1.2) * (1.15 + 0.75 * run) * limp;
            let knee = 0.07 + reach * (lift + 0.14 + 0.15 * run);
            // The foot lands on its heel and leaves from its toes.
            let sole =
                reach * (0.30 * smoothstep(0.5, 1.0, s) - 0.80 * smoothstep(-0.25, -1.0, s) * limp);
            let leg = bone::LEGS[i];
            turn[leg] = xz(thigh, side * (0.035 + 0.02 * (1.0 - run)));
            turn[leg + 1] = x(-knee);
            turn[leg + 2] = Quat::from_euler(
                EulerRot::YXZ,
                -side * 0.12,
                (sole - thigh + knee).clamp(-0.7, 0.5),
                0.0,
            );
            // Arms swing against the legs, bent when running.
            let swing = -s * reach * (0.75 - 0.10 * run);
            let bent = 0.22 + reach * (0.35 + 0.9 * run) + (-s).max(0.0) * reach * 0.35;
            if self.undead {
                turn[arms[i]] = xz(1.05 + 0.12 * s + 0.05 * breath, -side * 0.08);
                turn[arms[i] + 1] = x(0.35);
                turn[arms[i] + 2] = x(-0.35);
            } else {
                turn[arms[i]] = xz(swing + 0.03, side * (0.13 + 0.008 * breath));
                turn[arms[i] + 1] = Quat::from_euler(EulerRot::YXZ, side * 0.25, bent, 0.0);
            }
        }
        // Nobody can walk with both legs straight: the hips sink with each step.
        let sink = 0.75 * (1.0 - (reach * s).cos()) * (1.0 - 0.45 * run) + 0.03 * run;
        pose.shift.y = -sink + 0.002 * breath;
        pose.shift.x = -self.stride.cos() * 0.018 * (reach * 2.5).min(1.0);
        pose.turn[bone::PELVIS] = Quat::from_euler(
            EulerRot::YXZ,
            aside - s * reach * 0.16,
            0.0,
            self.stride.cos() * reach * 0.06,
        );
        pose.turn[bone::SPINE] = Quat::from_rotation_y(-aside * 0.5 + s * reach * 0.14);
        pose.turn[bone::CHEST] = Quat::from_rotation_y(-aside * 0.5 + s * reach * 0.16);
        let lean = 0.015 * breath + 0.022 * self.speed * self.way.y;
        pose.bend(0.0, lean + if self.undead { 0.28 } else { 0.0 });
        self.glance(&mut pose);
        pose
    }

    /// Everyone looks about a little.
    fn glance(&self, pose: &mut Pose) {
        let loll = if self.undead { 0.35 } else { 0.0 };
        let (a, b) = ((self.idle * 0.43).sin(), (self.idle * 0.7).sin());
        pose.turn[bone::HEAD] *=
            Quat::from_euler(EulerRot::YXZ, 0.14 * a * a * a, b * 0.04 - loll * 0.4, loll);
    }
}

/// Lying where they fell.
pub fn fallen(on_the_back: bool) -> Pose {
    let mut pose = Pose::default();
    let turn = &mut pose.turn;
    let xz = |x: f32, z: f32| Quat::from_euler(EulerRot::ZXY, z, x, 0.0);
    for (i, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        let (arm, leg) = (bone::ARMS[i], bone::LEGS[i]);
        let flat = if on_the_back { 1.0 } else { -1.0 };
        turn[arm] = xz(-0.10 * flat, side * (1.0 + 0.35 * side));
        turn[arm + 1] = Quat::from_euler(EulerRot::YXZ, side * 1.35, 0.55 + 0.25 * side, 0.0);
        turn[leg] = xz(if on_the_back { 0.18 - side * 0.12 } else { 0.0 }, side * 0.16);
        turn[leg + 1] = Quat::from_rotation_x(if on_the_back { -0.30 + side * 0.15 } else { -0.1 });
        turn[leg + 2] = Quat::from_euler(
            EulerRot::YXZ,
            -side * 0.6,
            if on_the_back { -0.45 } else { -1.1 },
            0.0,
        );
    }
    turn[bone::HEAD] = Quat::from_rotation_y(if on_the_back { 0.5 } else { 1.0 });
    pose
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people::{Look, Outfit};

    fn hand_of(pose: &Pose, bones: &Skeleton, side: usize) -> Vec3 {
        let (at, turn) = pose.joint(bones, bone::ARMS[side] + 2);
        at + turn * (PALM * Vec3::new([-1.0, 1.0][side], 1.0, 1.0))
    }

    #[test]
    fn hands_get_to_where_they_should_be() {
        let bones = Skeleton::new(&Look::plain(Outfit::Tunic));
        for fighting in Fighting::ALL {
            for blow in 0..fighting.blows() {
                for i in 0..=40 {
                    let stance = Stance::new(fighting, blow, Some(i as f32 / 40.0));
                    let mut pose = Pose::default();
                    stance.apply(&mut pose, &bones, 1.0);
                    assert!(pose.turn.iter().all(|q| q.is_normalized()), "{fighting:?} {blow}");
                    for side in 0..2 {
                        let Some(grip) = stance.hands[side] else { continue };
                        let off = hand_of(&pose, &bones, side).distance(grip.at + pose.shift);
                        assert!(off < 0.16, "{fighting:?} {blow} at {i}: hand {side} off by {off}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_raised_weapon_is_between_the_eyes_and_the_foe() {
        let bones = Skeleton::new(&Look::plain(Outfit::Tunic));
        for fighting in Fighting::ALL {
            for i in 0..=10 {
                let mut stance = Stance::new(fighting, 0, None);
                stance.raise(fighting, i as f32 / 10.0);
                let mut pose = Pose::default();
                stance.apply(&mut pose, &bones, 1.0);
                assert!(pose.turn.iter().all(|q| q.is_normalized()), "{fighting:?}");
                for side in 0..2 {
                    let Some(grip) = stance.hands[side] else { continue };
                    let off = hand_of(&pose, &bones, side).distance(grip.at + pose.shift);
                    assert!(off < 0.16, "{fighting:?} at {i}: hand {side} off by {off}");
                }
            }
            let mut stance = Stance::new(fighting, 0, None);
            stance.raise(fighting, 1.0);
            let right = stance.hands[1].unwrap();
            assert!(right.at.z < -0.3 && right.at.y > 1.15, "{fighting:?} at {}", right.at);
            assert!(fighting.stops() > 0.0 && fighting.stops() < 1.0);
        }
    }

    #[test]
    fn every_weapon_has_different_blows_that_hit_what_is_ahead() {
        for fighting in Fighting::ALL {
            assert!(fighting.blows() >= 2);
            let place = |blow: usize, i: usize| {
                let stance = Stance::new(fighting, blow, Some(i as f32 / 20.0));
                stance.hands.map(|h| h.map_or(Vec3::ZERO, |g| g.at))
            };
            for a in 0..fighting.blows() {
                for b in 0..a {
                    let apart = |i| {
                        let (a, b) = (place(a, i), place(b, i));
                        a[0].distance(b[0]) + a[1].distance(b[1])
                    };
                    let most = (0..=20).map(apart).fold(0.0, f32::max);
                    assert!(most > 0.25, "{fighting:?} {a} and {b} are only {most} apart");
                }
                let hit = Stance::new(fighting, a, Some(SWING_IMPACT));
                let ahead = hit.hands.iter().flatten().map(|g| g.at.z).fold(0.0, f32::min);
                assert!(ahead < -0.44, "{fighting:?} {a} only gets to {ahead}");
            }
        }
    }

    #[test]
    fn feet_stay_near_the_ground() {
        let bones = Skeleton::new(&Look::plain(Outfit::Tunic));
        let still = bones.offsets[bone::LEGS[0]].y + bones.offsets[bone::PELVIS].y;
        for speed in [0.0, 1.5, 3.0, 5.0, 7.0] {
            for i in 0..32 {
                let gait = Gait {
                    stride: i as f32 / 32.0 * PI * 2.0,
                    speed,
                    way: Vec2::Y,
                    grounded: true,
                    seated: false,
                    astride: None,
                    undead: false,
                    idle: 0.0,
                };
                let pose = gait.pose();
                let low = bone::LEGS.map(|leg| {
                    let (at, turn) = pose.joint(&bones, leg + 2);
                    let ends = [Vec3::new(0.0, -0.085, 0.05), Vec3::new(0.0, -0.085, -0.16)];
                    ends.map(|end| (at + turn * end).y).into_iter().fold(f32::MAX, f32::min)
                });
                let low = low[0].min(low[1]);
                assert!(still > 0.8);
                assert!((-0.06..0.13).contains(&low), "at {speed} m/s, {i}: feet at {low}");
            }
        }
    }
}
