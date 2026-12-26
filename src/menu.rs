//! Making a character, which starts a new game.

use crate::{
    Life, Screen,
    people::{self, CLOTHS, HAIR_COLORS, Hair, Look, Outfit, SKINS},
    player::{Controls, Identity, set_cursor},
    story::{Background, Story},
    terrain::{Rng, START, on_ground},
    textures::Materials,
    world::WorldReset,
};
use bevy::{
    input::keyboard::{Key, KeyboardInput},
    prelude::*,
    window::CursorOptions,
};
use std::time::{SystemTime, UNIX_EPOCH};

pub const ROWS: usize = 8;
const NAME_ROW: usize = 0;
const HAIRS: [(Hair, &str); 4] =
    [(Hair::Short, "Short"), (Hair::Long, "Long"), (Hair::Bald, "None"), (Hair::Hood, "Hood")];
const HAIR_COLOR_NAMES: [&str; 5] = ["Black", "Brown", "Red", "Fair", "Grey"];
const CLOTH_NAMES: [&str; 6] = ["Moss", "Dried blood", "Slate", "Ochre", "Ash", "Coal"];

pub fn plugin(app: &mut App) {
    app.insert_resource(Seed(None))
        .insert_resource(Story::new(0))
        .insert_resource(Creation::new(&mut Rng::new(0)))
        .insert_resource(Creation::new(&mut Rng::new(0)).identity())
        .add_systems(OnEnter(Screen::Menu), new_story.before(WorldReset))
        .add_systems(OnExit(Screen::Menu), remove_preview)
        .add_systems(Update, (edit, show_preview).chain().run_if(in_state(Screen::Menu)))
        .add_systems(Update, start_over.run_if(in_state(Screen::Dead)));
}

/// Fixed by playtests, and otherwise different every time.
#[derive(Resource)]
pub struct Seed(pub Option<u64>);

/// The choices on the character screen.
#[derive(Resource)]
pub struct Creation {
    pub row: usize,
    name: String,
    /// Picks for background, skin, hair, hair colour, beard and clothes.
    picks: [usize; 6],
}

const COUNTS: [usize; 6] =
    [Background::ALL.len(), SKINS.len(), HAIRS.len(), HAIR_COLORS.len(), 2, CLOTHS.len()];

impl Creation {
    fn new(rng: &mut Rng) -> Self {
        Self { row: 0, name: String::new(), picks: COUNTS.map(|count| rng.index(count)) }
    }

    pub fn identity(&self) -> Identity {
        let [background, skin, hair, color, beard, cloth] = self.picks;
        let name = self.name.trim();
        Identity {
            name: if name.is_empty() { "Stranger".into() } else { name.into() },
            background: Background::ALL[background],
            look: Look {
                skin: SKINS[skin],
                hair: HAIRS[hair].0,
                hair_color: HAIR_COLORS[color],
                beard: beard == 1,
                cloth: CLOTHS[cloth],
                outfit: match Background::ALL[background] {
                    Background::Soldier => Outfit::Mail,
                    Background::Thief => Outfit::Leather,
                    Background::Healer => Outfit::Robe,
                    Background::Miner => Outfit::Apron,
                    Background::Woodcutter => Outfit::Tunic,
                },
            },
        }
    }

    /// Label and value of each row.
    pub fn rows(&self) -> [(&'static str, String); ROWS] {
        let [background, skin, hair, color, beard, cloth] = self.picks;
        let name =
            if self.row == NAME_ROW { format!("{}_", self.name) } else { self.identity().name };
        [
            ("Name", name),
            ("You were a", format!("{:?}", Background::ALL[background])),
            ("Skin", format!("{}", skin + 1)),
            ("Hair", HAIRS[hair].1.into()),
            ("Hair color", HAIR_COLOR_NAMES[color].into()),
            ("Beard", ["No", "Yes"][beard].into()),
            ("Clothes", CLOTH_NAMES[cloth].into()),
            ("Begin", String::new()),
        ]
    }
}

fn new_story(
    seed: Res<Seed>,
    mut story: ResMut<Story>,
    mut creation: ResMut<Creation>,
    mut controls: ResMut<Controls>,
    mut cursor: Query<&mut CursorOptions>,
) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_nanos() as u64);
    let seed = seed.0.unwrap_or(now);
    *story = Story::new(seed);
    *creation = Creation::new(&mut Rng::new(seed ^ 0xC0FFEE));
    controls.captured = false;
    if let Ok(mut cursor) = cursor.single_mut() {
        set_cursor(&mut cursor, false);
    }
}

fn edit(
    mut typed: MessageReader<KeyboardInput>,
    mut creation: ResMut<Creation>,
    mut identity: ResMut<Identity>,
    mut next: ResMut<NextState<Screen>>,
    mut controls: ResMut<Controls>,
    mut cursor: Single<&mut CursorOptions>,
    playtest: Option<Res<crate::playtest::Playtest>>,
) {
    for key in typed.read().filter(|key| key.state.is_pressed()) {
        let row = creation.row;
        match &key.logical_key {
            Key::ArrowDown | Key::Tab => creation.row = (row + 1) % ROWS,
            Key::ArrowUp => creation.row = (row + ROWS - 1) % ROWS,
            Key::ArrowLeft | Key::ArrowRight if (1..=6).contains(&row) => {
                let count = COUNTS[row - 1];
                let step = if key.logical_key == Key::ArrowRight { 1 } else { count - 1 };
                creation.picks[row - 1] = (creation.picks[row - 1] + step) % count;
            }
            Key::Enter if row == ROWS - 1 => {
                *identity = creation.identity();
                controls.captured = true;
                // Don't take the real mouse away during an automatic test.
                if playtest.is_none() {
                    set_cursor(&mut cursor, true);
                }
                next.set(Screen::Playing);
            }
            Key::Enter => creation.row = row + 1,
            Key::Backspace if row == NAME_ROW => drop(creation.name.pop()),
            _ if row == NAME_ROW => {
                for c in key.text.iter().flat_map(|t| t.chars()) {
                    let fits = creation.name.chars().count() < 18;
                    if fits && (c.is_alphanumeric() || " '-".contains(c)) {
                        creation.name.push(c);
                    }
                }
            }
            _ => {}
        }
    }
}

#[derive(Component)]
struct Preview;

/// Shows the character standing in the clearing.
fn show_preview(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    materials: Res<Materials>,
    creation: Res<Creation>,
    old: Query<Entity, With<Preview>>,
    mut camera: Single<&mut Transform, With<Camera3d>>,
    mut shown: Local<Option<[usize; 6]>>,
) {
    let feet = on_ground(START.x - 2.0, START.y + 2.0);
    let eye = feet + Vec3::new(1.5, 1.45, 1.75);
    let side = (feet - eye).with_y(0.0).normalize().cross(Vec3::Y);
    **camera =
        Transform::from_translation(eye).looking_at(feet + Vec3::Y * 1.18 - side * 0.62, Vec3::Y);
    if *shown == Some(creation.picks) && !old.is_empty() {
        return;
    }
    *shown = Some(creation.picks);
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let identity = creation.identity();
    let held = identity.background.kit().equipped;
    let look = &identity.look;
    let yaw = (-(eye - feet).x).atan2(-(eye - feet).z) - 0.25;
    let person = people::spawn(&mut commands, &mut meshes, &materials, look, feet, yaw, held);
    commands.entity(person).insert((Life, Preview));
}

fn remove_preview(mut commands: Commands, old: Query<Entity, With<Preview>>) {
    for entity in &old {
        commands.entity(entity).despawn();
    }
}

fn start_over(keys: Res<ButtonInput<KeyCode>>, mut next: ResMut<NextState<Screen>>) {
    if keys.just_pressed(KeyCode::Enter) {
        next.set(Screen::Menu);
    }
}
