//! Potions, and what they do to whoever drinks them.

use crate::{Screen, player::Notices};
use bevy::prelude::*;

/// How long a potion works.
const LASTS: f32 = 90.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Brew {
    Healing,
    Clarity,
    Strength,
    Haste,
    Stoneskin,
}

impl Brew {
    pub const ALL: [Self; 5] =
        [Self::Healing, Self::Clarity, Self::Strength, Self::Haste, Self::Stoneskin];

    pub fn name(self) -> &'static str {
        match self {
            Self::Healing => "Healing Draught",
            Self::Clarity => "Draught of Clarity",
            Self::Strength => "Draught of Strength",
            Self::Haste => "Draught of Haste",
            Self::Stoneskin => "Draught of Stoneskin",
        }
    }

    pub fn about(self) -> String {
        match self {
            Self::Healing => "heals 60, stops bleeding, burning and poison".into(),
            Self::Clarity => "gives back all spell power".into(),
            Self::Strength => format!("blows hurt 40% more for {LASTS:.0} s"),
            Self::Haste => format!("you move 25% faster for {LASTS:.0} s"),
            Self::Stoneskin => format!("stops 30% of what gets through armour for {LASTS:.0} s"),
        }
    }

    /// The same in one or two words.
    pub fn brief(self) -> &'static str {
        match self {
            Self::Healing => "heals 60",
            Self::Clarity => "spell power",
            Self::Strength => "strength",
            Self::Haste => "speed",
            Self::Stoneskin => "protection",
        }
    }

    pub fn color(self) -> Vec3 {
        match self {
            Self::Healing => Vec3::new(0.50, 0.03, 0.04),
            Self::Clarity => Vec3::new(0.05, 0.12, 0.45),
            Self::Strength => Vec3::new(0.55, 0.22, 0.03),
            Self::Haste => Vec3::new(0.45, 0.45, 0.08),
            Self::Stoneskin => Vec3::new(0.22, 0.24, 0.26),
        }
    }

    pub fn price(self) -> u32 {
        if self == Self::Healing { 16 } else { 22 }
    }
}

/// The potions at work in the player, and how many seconds they have left.
#[derive(Resource, Default)]
pub struct Buffs(Vec<(Brew, f32)>);

impl Buffs {
    /// Another one of the same starts it over, but doesn't make it stronger.
    pub fn drink(&mut self, brew: Brew) {
        self.0.retain(|buff| buff.0 != brew);
        self.0.push((brew, LASTS));
    }

    pub fn iter(&self) -> impl Iterator<Item = (Brew, f32)> + '_ {
        self.0.iter().copied()
    }

    fn while_on(&self, brew: Brew, with: f32) -> f32 {
        if self.0.iter().any(|buff| buff.0 == brew) { with } else { 1.0 }
    }

    /// What blows are multiplied by.
    pub fn might(&self) -> f32 {
        self.while_on(Brew::Strength, 1.4)
    }

    pub fn speed(&self) -> f32 {
        self.while_on(Brew::Haste, 1.25)
    }

    /// The share of a hit that still hurts.
    pub fn frailty(&self) -> f32 {
        self.while_on(Brew::Stoneskin, 0.7)
    }

    /// Lets time pass. Returns what has stopped working.
    fn wear_off(&mut self, seconds: f32) -> Vec<Brew> {
        self.0.iter_mut().for_each(|buff| buff.1 -= seconds);
        self.0.extract_if(.., |buff| buff.1 <= 0.0).map(|buff| buff.0).collect()
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Buffs>()
        // Nothing is left of the last life.
        .add_systems(OnEnter(Screen::Playing), |mut buffs: ResMut<Buffs>| buffs.0.clear())
        .add_systems(Update, wear_off.run_if(in_state(Screen::Playing)));
}

fn wear_off(mut buffs: ResMut<Buffs>, mut notices: ResMut<Notices>, time: Res<Time>) {
    if buffs.0.is_empty() {
        return;
    }
    for brew in buffs.wear_off(time.delta_secs()) {
        notices.push(format!("The {} wears off", brew.name()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn potions_wear_off_and_dont_pile_up() {
        let mut buffs = Buffs::default();
        assert_eq!((buffs.might(), buffs.speed(), buffs.frailty()), (1.0, 1.0, 1.0));
        buffs.drink(Brew::Strength);
        assert!(buffs.wear_off(LASTS - 1.0).is_empty());
        buffs.drink(Brew::Strength);
        assert_eq!((buffs.might(), buffs.iter().count()), (1.4, 1));
        assert!(buffs.wear_off(LASTS - 1.0).is_empty());
        assert_eq!(buffs.wear_off(2.0), [Brew::Strength]);
        assert_eq!(buffs.might(), 1.0);
    }
}
