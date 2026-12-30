//! How much is drawn, for computers that can't keep up. High is what the game
//! is meant to look like.

use crate::world::Leaves;
use bevy::{
    anti_alias::{fxaa::Fxaa, taa::TemporalAntiAliasing},
    camera::visibility::VisibilityRange,
    core_pipeline::prepass::{DepthPrepass, MotionVectorPrepass},
    ecs::{entity_disabling::Disabled, query::Allow},
    light::{CascadeShadowConfig, CascadeShadowConfigBuilder, DirectionalLightShadowMap},
    post_process::bloom::Bloom,
    prelude::*,
    render::camera::{MipBias, TemporalJitter},
};
use std::ops::Range;

pub fn plugin(app: &mut App) {
    app.init_resource::<Graphics>()
        .add_systems(Update, (light, picture, foliage).run_if(resource_changed::<Graphics>));
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Graphics {
    Low,
    Medium,
    #[default]
    High,
}

impl Graphics {
    pub const ALL: [Self; 3] = [Self::Low, Self::Medium, Self::High];

    /// The next one up or down, going round at the ends.
    pub fn step(self, by: i32) -> Self {
        Self::ALL[(self as i32 + by).rem_euclid(3) as usize]
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::Low => "Shadows only close by, little grass, and plainer light. The fastest.",
            Self::Medium => "Shorter shadows, less grass, and simpler trees far away.",
            Self::High => "Everything as it is meant to look.",
        }
    }

    /// How far away grass grows, and how many tufts there are in a square.
    pub fn grass(self) -> (f32, usize) {
        match self {
            Self::Low => (22.0, 700),
            Self::Medium => (34.0, 1200),
            Self::High => (46.0, 1700),
        }
    }

    /// Where the simpler leaves of far trees take over.
    fn swap(self) -> Range<f32> {
        match self {
            Self::Low => 12.0..18.0,
            Self::Medium => 24.0..32.0,
            Self::High => 38.0..50.0,
        }
    }

    pub fn leaves(self, leaves: Leaves) -> VisibilityRange {
        let (start_margin, end_margin) = match leaves {
            Leaves::Near => (0.0..0.0, self.swap()),
            Leaves::Far => (self.swap(), 2000.0..2000.0),
        };
        VisibilityRange { start_margin, end_margin, use_aabb: false }
    }

    pub fn shadows(self) -> CascadeShadowConfig {
        let (num_cascades, first_cascade_far_bound, maximum_distance) = match self {
            Self::Low => (1, 24.0, 24.0),
            Self::Medium => (2, 11.0, 40.0),
            Self::High => (2, 14.0, 60.0),
        };
        CascadeShadowConfigBuilder {
            num_cascades,
            first_cascade_far_bound,
            maximum_distance,
            ..default()
        }
        .build()
    }
}

fn light(
    graphics: Res<Graphics>,
    mut map: ResMut<DirectionalLightShadowMap>,
    mut suns: Query<&mut CascadeShadowConfig>,
) {
    map.size = if *graphics == Graphics::High { 2048 } else { 1024 };
    for mut sun in &mut suns {
        *sun = graphics.shadows();
    }
}

fn picture(
    mut commands: Commands,
    graphics: Res<Graphics>,
    camera: Single<Entity, With<Camera3d>>,
) {
    let mut camera = commands.entity(*camera);
    if *graphics == Graphics::Low {
        // Smooth edges in one go, instead of from several frames.
        camera
            .remove::<(
                TemporalAntiAliasing,
                TemporalJitter,
                MipBias,
                DepthPrepass,
                MotionVectorPrepass,
                Bloom,
            )>()
            .insert(Fxaa::default());
    } else {
        camera.remove::<Fxaa>().insert((TemporalAntiAliasing::default(), Bloom::NATURAL));
    }
}

fn foliage(
    graphics: Res<Graphics>,
    mut leaves: Query<(&Leaves, &mut VisibilityRange), Allow<Disabled>>,
) {
    for (&leaves, mut range) in &mut leaves {
        *range = graphics.leaves(leaves);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_step_down_draws_less() {
        for pair in Graphics::ALL.windows(2) {
            let (less, more) = (pair[0], pair[1]);
            assert_eq!((less.step(1), more.step(-1)), (more, less));
            assert!(less.grass().0 < more.grass().0 && less.grass().1 < more.grass().1);
            assert!(less.swap().end < more.swap().start);
            assert!(less.shadows().bounds.last() < more.shadows().bounds.last());
        }
        assert_eq!(Graphics::High.step(1), Graphics::Low);
    }
}
