//! Spells. Anyone who reads the book can cast them.

use crate::{
    Layer, Life, Screen,
    interact::{Burst, Health, Hurt},
    npc::{Npc, Side},
    people::Character,
    player::{Controls, Notices, Player, PlayerSystems},
    textures::Materials,
    world::Models,
};
use avian3d::{math::*, prelude::*};
use bevy::{light::NotShadowCaster, prelude::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Spell {
    Fire,
    Mend,
    Gust,
}

impl Spell {
    pub const ALL: [Self; 3] = [Self::Fire, Self::Mend, Self::Gust];

    pub fn name(self) -> &'static str {
        match self {
            Self::Fire => "Tongue of Fire",
            Self::Mend => "Mending of Flesh",
            Self::Gust => "Breath of the Storm",
        }
    }

    pub fn book(self) -> &'static str {
        match self {
            Self::Fire => "Book of Embers",
            Self::Mend => "Book of Mending",
            Self::Gust => "Book of Winds",
        }
    }

    pub fn cost(self) -> f32 {
        match self {
            Self::Fire => 22.0,
            Self::Mend => 40.0,
            Self::Gust => 28.0,
        }
    }
}

/// What the player has learnt from books.
#[derive(Resource)]
pub struct Magic {
    pub known: Vec<Spell>,
    chosen: usize,
    /// Strength left for casting, up to 100. Comes back by itself.
    pub power: f32,
    wait: f32,
}

impl Default for Magic {
    fn default() -> Self {
        Self { known: Vec::new(), chosen: 0, power: 100.0, wait: 0.0 }
    }
}

impl Magic {
    pub fn chosen(&self) -> Option<Spell> {
        self.known.get(self.chosen).copied()
    }

    /// Returns false if it was known already.
    pub fn learn(&mut self, spell: Spell) -> bool {
        if self.known.contains(&spell) {
            return false;
        }
        self.known.push(spell);
        self.chosen = self.known.len() - 1;
        true
    }

    fn pay(&mut self, spell: Spell) -> bool {
        let enough = self.power >= spell.cost();
        if enough {
            self.power -= spell.cost();
        }
        enough
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Magic>()
        .add_systems(OnEnter(Screen::Playing), |mut magic: ResMut<Magic>| {
            *magic = Magic::default();
        })
        .add_systems(
            Update,
            (cast, burn).chain().after(PlayerSystems).run_if(in_state(Screen::Playing)),
        );
}

/// A flame on its way to someone.
#[derive(Component)]
struct Bolt {
    way: Dir3,
    by: Entity,
    age: f32,
}

const BOLT_SPEED: f32 = 21.0;
const EMBER: Vec3 = Vec3::new(1.0, 0.32, 0.05);

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn cast(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    controls: Res<Controls>,
    mut magic: ResMut<Magic>,
    mut notices: ResMut<Notices>,
    player: Single<(Entity, &Player, &mut Character, &Transform, &mut Health), Without<Npc>>,
    mut people: Query<(Entity, &Npc, &mut Character, &Transform, &mut LinearVelocity)>,
    mut hurt: MessageWriter<Hurt>,
    mut bursts: MessageWriter<Burst>,
    models: Res<Models>,
    materials: Res<Materials>,
    time: Res<Time>,
) {
    let dt = time.delta_secs();
    magic.power = (magic.power + 6.0 * dt).min(100.0);
    magic.wait -= dt;
    if !controls.active() || magic.known.is_empty() {
        return;
    }
    if keys.just_pressed(KeyCode::KeyR) {
        magic.chosen = (magic.chosen + 1) % magic.known.len();
    }
    let wanted = mouse.just_pressed(MouseButton::Right) || keys.just_pressed(KeyCode::KeyQ);
    let (me, player, mut body, at, mut health) = player.into_inner();
    let Some(spell) = magic.chosen().filter(|_| wanted && magic.wait <= 0.0 && !body.dead) else {
        return;
    };
    if spell == Spell::Mend && health.now >= health.max {
        notices.push("You feel fine already");
        return;
    }
    if !magic.pay(spell) {
        notices.push("You are too weary to cast that");
        return;
    }
    magic.wait = 0.45;
    body.gesture = 0.5;
    let look = player.look(&body);
    let way = look * Dir3::NEG_Z;
    let eye = Player::eye(at);
    match spell {
        Spell::Fire => {
            commands.spawn((
                Life,
                Name::new("Fire"),
                Bolt { way, by: me, age: 0.0 },
                Mesh3d(models.flames.clone()),
                MeshMaterial3d(materials.fire.clone()),
                // Leaves the left hand, tail first.
                Transform::from_translation(eye + look * Vec3::new(-0.22, -0.18, -0.6))
                    .with_rotation(Quat::from_rotation_arc(Vec3::NEG_Y, *way))
                    .with_scale(Vec3::splat(0.28)),
                NotShadowCaster,
                PointLight {
                    color: Color::srgb(1.0, 0.5, 0.18),
                    intensity: 600_000.0,
                    range: 11.0,
                    ..default()
                },
            ));
        }
        Spell::Mend => {
            health.heal(40.0);
            let color = Vec3::new(0.75, 0.62, 0.22);
            bursts.write(Burst { at: at.translation, away: Vec3::Y, color, count: 14 });
        }
        Spell::Gust => {
            let color = Vec3::new(0.34, 0.33, 0.30);
            bursts.write(Burst { at: eye + *way * 0.9, away: *way * 4.0, color, count: 22 });
            for (entity, npc, mut other, there, mut velocity) in &mut people {
                let d = there.translation - at.translation;
                let ahead =
                    d.with_y(0.0).normalize_or_zero().dot(way.with_y(0.0).normalize_or_zero());
                if other.dead || npc.side == Side::Friend || d.length() > 6.5 || ahead < 0.6 {
                    continue;
                }
                hurt.write(Hurt { target: entity, by: me, amount: 5.0 });
                other.grounded = false;
                velocity.0 = d.with_y(0.0).normalize_or(*way) * 9.5 + Vec3::Y * 4.5;
            }
        }
    }
}

fn burn(
    mut commands: Commands,
    mut bolts: Query<(Entity, &mut Bolt, &mut Transform)>,
    people: Query<&Character>,
    space: SpatialQuery,
    mut hurt: MessageWriter<Hurt>,
    mut bursts: MessageWriter<Burst>,
    time: Res<Time>,
) {
    for (entity, mut bolt, mut at) in &mut bolts {
        let step = BOLT_SPEED * time.delta_secs();
        bolt.age += time.delta_secs();
        let filter = SpatialQueryFilter::from_mask([Layer::World, Layer::Person])
            .with_excluded_entities([bolt.by]);
        let hit = space.cast_shape(
            &Collider::sphere(0.12),
            at.translation.real(),
            Quat::IDENTITY,
            bolt.way,
            &ShapeCastConfig::from_max_distance(step),
            &filter,
        );
        if let Some(hit) = hit {
            let point = at.translation + *bolt.way * hit.distance;
            if people.get(hit.entity).is_ok_and(|body| !body.dead) {
                hurt.write(Hurt { target: hit.entity, by: bolt.by, amount: 26.0 });
            }
            bursts.write(Burst { at: point, away: -*bolt.way, color: EMBER, count: 18 });
            commands.entity(entity).despawn();
        } else if bolt.age > 2.5 {
            commands.entity(entity).despawn();
        } else {
            at.translation += *bolt.way * step;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spells_are_learnt_once_and_cost_power() {
        let mut magic = Magic::default();
        assert_eq!(magic.chosen(), None);
        assert!(magic.learn(Spell::Fire) && !magic.learn(Spell::Fire));
        assert!(magic.learn(Spell::Gust));
        assert_eq!(magic.chosen(), Some(Spell::Gust));
        let mut casts = 0;
        while magic.pay(Spell::Fire) {
            casts += 1;
        }
        assert_eq!(casts, 4);
    }
}
