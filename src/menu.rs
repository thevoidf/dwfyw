//! The main menu, pausing, and making a character, which starts a new game.

use crate::{
    Life, Screen,
    graphics::Graphics,
    people::{self, CLOTHS, HAIR_COLORS, Hair, Look, Outfit, SKINS},
    player::{Controls, Identity, Panel, set_cursor},
    sound::{LOUDEST, Loudness},
    story::{Background, Story},
    terrain::{Rng, START, on_ground},
    textures::Materials,
    world::WorldReset,
};
use bevy::{
    ecs::system::SystemParam,
    input::keyboard::{Key, KeyboardInput},
    mesh::skinning::SkinnedMeshInverseBindposes,
    picking::hover::Hovered,
    prelude::*,
    window::CursorOptions,
};
use std::time::{SystemTime, UNIX_EPOCH};

pub const ROWS: usize = 9;
/// The first and last row with something to pick.
pub const PICKS: std::ops::RangeInclusive<usize> = 1..=7;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// Start, settings or quit.
    Front,
    Settings,
    /// How loud everything is.
    Sound,
    /// All keybindings.
    Keys,
    Character,
}

pub const FRONT: [&str; 3] = ["Start", "Settings", "Quit"];
/// The same page while playing.
pub const PAUSED: [&str; 3] = ["Resume", "Settings", "Quit"];
pub const SETTINGS: [&str; 4] = ["Controls", "Graphics", "Sound", "Back"];
pub const SOUND: [&str; 3] = ["FX", "Ambience", "Back"];

/// What someone wants after using a menu, unless the menu has dealt with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    /// Start, or go on.
    Go,
    Quit,
    /// Better or worse graphics.
    Graphics(i32),
    Sound(Louder),
}

/// A change to one of the levels on the sound page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Louder {
    ambience: bool,
    by: i32,
    /// From the loudest back to silence, for those who only click.
    round: bool,
}

impl Louder {
    fn make(self, loud: &mut Loudness) {
        // Nobody turns a level and wants to hear nothing.
        loud.muted = false;
        let level = if self.ambience { &mut loud.ambience } else { &mut loud.fx };
        *level += self.by;
        *level =
            if self.round { level.rem_euclid(LOUDEST + 1) } else { (*level).clamp(0, LOUDEST) };
    }
}

pub const KEYS: [(&str, &str); 18] = [
    ("Tab", "Belongings, magic, quest journal and map"),
    ("W A S D", "Move, ride, steer a boat, choose in windows"),
    ("Left Shift", "Run"),
    ("Space", "Jump, or fly up on a dragon"),
    ("Left Ctrl", "Fly down"),
    ("Left click", "Attack. Hold to draw a bow, let go to shoot"),
    ("Right click", "Block"),
    ("Q", "Cast the active spell"),
    ("R", "Next spell"),
    ("E", "Talk, take, use, search, ride"),
    ("F", "Take all from a chest or a body"),
    ("X", "Drop what is chosen"),
    ("C", "Make things"),
    ("J", "Quest journal"),
    ("I", "All you carry"),
    ("V", "First or third person"),
    ("M", "Sound on or off"),
    ("Esc", "Close a window, or pause"),
];

/// What the mouse is doing to a menu.
#[derive(SystemParam)]
pub struct Pointing<'w, 's> {
    mouse: ResMut<'w, ButtonInput<MouseButton>>,
    moves: MessageReader<'w, 's, CursorMoved>,
    rows: Query<'w, 's, (&'static Hovered, &'static Choice)>,
}

impl Pointing<'_, '_> {
    /// The row that is pointed at, and whether there was a click. While the
    /// mouse rests, it doesn't get in the way of the keys.
    fn read(&mut self) -> (Option<usize>, bool) {
        let moved = self.moves.read().count() > 0;
        let click = self.mouse.just_pressed(MouseButton::Left);
        let under = self.rows.iter().find(|row| row.0.get()).map(|row| row.1.0);
        (under.filter(|_| moved || click), click)
    }
}

/// A row that can be clicked.
#[derive(Component)]
pub struct Choice(pub usize);

/// The choices on the menu and the character screen.
#[derive(Resource)]
pub struct Creation {
    pub page: Page,
    /// The chosen row of the front page.
    pub front: usize,
    /// The same for the settings.
    pub setting: usize,
    /// And for the levels of sound.
    pub sound: usize,
    pub row: usize,
    name: String,
    /// Picks for body, background, skin, hair, hair colour, beard and clothes.
    picks: [usize; 7],
    /// Decides about the features of their face.
    face: u32,
}

const COUNTS: [usize; 7] =
    [2, Background::ALL.len(), SKINS.len(), HAIRS.len(), HAIR_COLORS.len(), 2, CLOTHS.len()];

impl Creation {
    fn new(rng: &mut Rng) -> Self {
        Self {
            page: Page::Front,
            front: 0,
            setting: 0,
            sound: 0,
            row: 0,
            name: String::new(),
            picks: COUNTS.map(|count| rng.index(count)),
            face: rng.index(1 << 20) as u32,
        }
    }

    pub fn identity(&self) -> Identity {
        let [woman, background, skin, hair, color, beard, cloth] = self.picks;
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
                    Background::Healer => Outfit::Robe,
                    Background::Miner => Outfit::Apron,
                    _ => Outfit::Tunic,
                },
                woman: woman == 1,
                face: self.face,
                ..Look::plain(Outfit::Tunic)
            },
        }
    }

    /// Handles a key on every page but the character screen.
    fn navigate(&mut self, key: &Key) -> Option<Act> {
        match (self.page, key) {
            (Page::Front, Key::ArrowDown | Key::Tab) => self.front = (self.front + 1) % 3,
            (Page::Front, Key::ArrowUp) => self.front = (self.front + 2) % 3,
            (Page::Front, Key::Enter) => match self.front {
                0 => return Some(Act::Go),
                1 => (self.page, self.setting) = (Page::Settings, 0),
                _ => return Some(Act::Quit),
            },
            (Page::Settings, Key::ArrowDown | Key::Tab) => self.setting = (self.setting + 1) % 4,
            (Page::Settings, Key::ArrowUp) => self.setting = (self.setting + 3) % 4,
            (Page::Settings, Key::ArrowLeft) if self.setting == 1 => {
                return Some(Act::Graphics(-1));
            }
            (Page::Settings, Key::ArrowRight) if self.setting == 1 => {
                return Some(Act::Graphics(1));
            }
            (Page::Settings, Key::Enter) => match self.setting {
                0 => self.page = Page::Keys,
                1 => return Some(Act::Graphics(1)),
                2 => (self.page, self.sound) = (Page::Sound, 0),
                _ => self.page = Page::Front,
            },
            (Page::Settings, Key::Escape) => self.page = Page::Front,
            (Page::Sound, Key::ArrowDown | Key::Tab) => self.sound = (self.sound + 1) % 3,
            (Page::Sound, Key::ArrowUp) => self.sound = (self.sound + 2) % 3,
            (Page::Sound, Key::ArrowLeft | Key::ArrowRight | Key::Enter) if self.sound < 2 => {
                let by = if *key == Key::ArrowLeft { -1 } else { 1 };
                let round = *key == Key::Enter;
                return Some(Act::Sound(Louder { ambience: self.sound == 1, by, round }));
            }
            (Page::Sound, Key::Enter | Key::Escape) => self.page = Page::Settings,
            (Page::Keys, Key::Enter | Key::Escape) => self.page = Page::Settings,
            _ => {}
        }
        None
    }

    /// The same for the mouse.
    fn point(&mut self, under: Option<usize>, click: bool) -> Option<Act> {
        match (self.page, under) {
            (Page::Front, Some(row)) => self.front = row,
            (Page::Settings, Some(row)) => self.setting = row,
            (Page::Sound, Some(row)) => self.sound = row,
            _ => {}
        }
        // Outside of the rows, a click only closes the keybindings.
        let hit = click && (self.page == Page::Keys || under.is_some());
        if hit { self.navigate(&Key::Enter) } else { None }
    }

    /// Handles a key on the character screen. Returns whether life begins.
    fn press(&mut self, key: &Key, text: Option<&str>) -> bool {
        let row = self.row;
        match key {
            Key::ArrowDown | Key::Tab => self.row = (row + 1) % ROWS,
            Key::ArrowUp => self.row = (row + ROWS - 1) % ROWS,
            Key::ArrowLeft | Key::ArrowRight if PICKS.contains(&row) => {
                let count = COUNTS[row - 1];
                let step = if *key == Key::ArrowRight { 1 } else { count - 1 };
                self.picks[row - 1] = (self.picks[row - 1] + step) % count;
            }
            Key::Enter if row == ROWS - 1 => return true,
            Key::Enter => self.row = row + 1,
            Key::Backspace if row == NAME_ROW => drop(self.name.pop()),
            _ if row == NAME_ROW => {
                for c in text.iter().flat_map(|t| t.chars()) {
                    let fits = self.name.chars().count() < 18;
                    if fits && (c.is_alphanumeric() || " '-".contains(c)) {
                        self.name.push(c);
                    }
                }
            }
            _ => {}
        }
        false
    }

    /// Label and value of each row.
    pub fn rows(&self) -> [(&'static str, String); ROWS] {
        let [woman, background, skin, hair, color, beard, cloth] = self.picks;
        let name =
            if self.row == NAME_ROW { format!("{}_", self.name) } else { self.identity().name };
        [
            ("Name", name),
            ("Body", ["Man", "Woman"][woman].into()),
            ("You were a", format!("{:?}", Background::ALL[background])),
            ("Skin", format!("{}", skin + 1)),
            ("Hair", HAIRS[hair].1.into()),
            ("Hair color", HAIR_COLOR_NAMES[color].into()),
            ("Beard", if woman == 1 { "-" } else { ["No", "Yes"][beard] }.into()),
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
    let page = creation.page;
    *creation = Creation { page, ..Creation::new(&mut Rng::new(seed ^ 0xC0FFEE)) };
    controls.captured = false;
    if let Ok(mut cursor) = cursor.single_mut() {
        set_cursor(&mut cursor, false);
    }
}

#[allow(clippy::too_many_arguments)]
fn edit(
    mut typed: MessageReader<KeyboardInput>,
    mut creation: ResMut<Creation>,
    mut identity: ResMut<Identity>,
    mut next: ResMut<NextState<Screen>>,
    mut controls: ResMut<Controls>,
    mut cursor: Single<&mut CursorOptions>,
    playtest: Option<Res<crate::playtest::Playtest>>,
    mut pointing: Pointing,
    mut graphics: ResMut<Graphics>,
    mut loud: ResMut<Loudness>,
    mut exit: MessageWriter<AppExit>,
) {
    let mut keys: Vec<(Key, Option<String>)> = typed
        .read()
        .filter(|key| key.state.is_pressed())
        .map(|key| (key.logical_key.clone(), key.text.as_ref().map(|t| t.to_string())))
        .collect();
    let (under, click) = pointing.read();
    let mut chosen = None;
    if creation.page != Page::Character {
        chosen = creation.point(under, click);
    } else if let Some(row) = under.filter(|_| click) {
        creation.row = row;
        if PICKS.contains(&row) {
            keys.push((Key::ArrowRight, None));
        } else if row == ROWS - 1 {
            keys.push((Key::Enter, None));
        }
    }
    for (key, text) in keys {
        if creation.page != Page::Character {
            chosen = chosen.or(creation.navigate(&key));
        } else if key == Key::Escape {
            creation.page = Page::Front;
        } else if creation.press(&key, text.as_deref()) {
            *identity = creation.identity();
            controls.captured = true;
            // Don't take the real mouse away during an automatic test.
            if playtest.is_none() {
                set_cursor(&mut cursor, true);
            }
            next.set(Screen::Playing);
        }
    }
    match chosen {
        Some(Act::Go) => creation.page = Page::Character,
        Some(Act::Graphics(by)) => *graphics = graphics.step(by),
        Some(Act::Sound(change)) => change.make(&mut loud),
        Some(Act::Quit) => drop(exit.write(AppExit::Success)),
        None => {}
    }
}

/// Esc stops the game and shows the menu, with a way back.
pub fn pause(
    keys: Res<ButtonInput<KeyCode>>,
    mut pointing: Pointing,
    mut creation: ResMut<Creation>,
    mut controls: ResMut<Controls>,
    mut cursor: Single<&mut CursorOptions>,
    playtest: Option<Res<crate::playtest::Playtest>>,
    mut graphics: ResMut<Graphics>,
    mut loud: ResMut<Loudness>,
    mut exit: MessageWriter<AppExit>,
) {
    let (under, click) = pointing.read();
    let escape = keys.just_pressed(KeyCode::Escape);
    if controls.captured {
        if escape && controls.panel == Panel::None {
            controls.captured = false;
            (creation.page, creation.front) = (Page::Front, 0);
            set_cursor(&mut cursor, false);
        }
        return;
    }
    let mut chosen = creation.point(under, click);
    if escape && creation.page == Page::Front {
        chosen = Some(Act::Go);
    }
    let pressed = [
        (KeyCode::ArrowDown, Key::ArrowDown),
        (KeyCode::KeyS, Key::ArrowDown),
        (KeyCode::ArrowUp, Key::ArrowUp),
        (KeyCode::KeyW, Key::ArrowUp),
        (KeyCode::ArrowLeft, Key::ArrowLeft),
        (KeyCode::KeyA, Key::ArrowLeft),
        (KeyCode::ArrowRight, Key::ArrowRight),
        (KeyCode::KeyD, Key::ArrowRight),
        (KeyCode::Enter, Key::Enter),
        (KeyCode::Escape, Key::Escape),
    ];
    for (_, key) in pressed.iter().filter(|(code, _)| keys.just_pressed(*code)) {
        chosen = chosen.or(creation.navigate(key));
    }
    match chosen {
        Some(Act::Go) => {
            controls.captured = true;
            // This click isn't a blow.
            pointing.mouse.reset(MouseButton::Left);
            if playtest.is_none() {
                set_cursor(&mut cursor, true);
            }
        }
        Some(Act::Graphics(by)) => *graphics = graphics.step(by),
        Some(Act::Sound(change)) => change.make(&mut loud),
        Some(Act::Quit) => drop(exit.write(AppExit::Success)),
        None => {}
    }
}

#[derive(Component)]
struct Preview;

/// Shows the character standing in the clearing.
fn show_preview(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut binds: ResMut<Assets<SkinnedMeshInverseBindposes>>,
    materials: Res<Materials>,
    creation: Res<Creation>,
    old: Query<Entity, With<Preview>>,
    mut camera: Single<&mut Transform, With<Camera3d>>,
    mut shown: Local<Option<[usize; 7]>>,
) {
    if creation.page != Page::Character {
        // The village, from where everyone sets out.
        let eye = on_ground(START.x, START.y - 1.0) + Vec3::Y * 1.9;
        let village = on_ground(START.x - 24.0, START.y + 2.0) + Vec3::Y * 2.6;
        **camera = Transform::from_translation(eye).looking_at(village, Vec3::Y);
        old.iter().for_each(|entity| commands.entity(entity).despawn());
        return;
    }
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
    let look = &identity.look;
    let yaw = (-(eye - feet).x).atan2(-(eye - feet).z) - 0.25;
    let person =
        people::spawn(&mut commands, &mut meshes, &mut binds, &materials, look, feet, yaw, None);
    commands.entity(person).insert((Life, Preview));
}

fn remove_preview(mut commands: Commands, old: Query<Entity, With<Preview>>) {
    for entity in &old {
        commands.entity(entity).despawn();
    }
}

fn start_over(
    keys: Res<ButtonInput<KeyCode>>,
    mut next: ResMut<NextState<Screen>>,
    mut creation: ResMut<Creation>,
) {
    if keys.just_pressed(KeyCode::Enter) {
        creation.page = Page::Character;
        next.set(Screen::Menu);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_goes_to_the_settings_and_back() {
        let mut menu = Creation::new(&mut Rng::new(1));
        assert_eq!(menu.point(None, true), None);
        assert_eq!(menu.navigate(&Key::Enter), Some(Act::Go));
        menu.navigate(&Key::ArrowUp);
        assert_eq!(menu.navigate(&Key::Enter), Some(Act::Quit));
        assert_eq!((menu.point(Some(1), true), menu.page), (None, Page::Settings));
        // Only the graphics can be changed sideways.
        assert_eq!(menu.navigate(&Key::ArrowLeft), None);
        assert_eq!((menu.navigate(&Key::Enter), menu.page), (None, Page::Keys));
        assert_eq!((menu.navigate(&Key::Escape), menu.page), (None, Page::Settings));
        menu.navigate(&Key::ArrowDown);
        assert_eq!(menu.navigate(&Key::ArrowLeft), Some(Act::Graphics(-1)));
        assert_eq!(menu.point(Some(1), true), Some(Act::Graphics(1)));
        assert_eq!((menu.point(Some(3), true), menu.page), (None, Page::Front));
    }

    #[test]
    fn the_levels_of_sound_can_be_changed() {
        let mut menu = Creation::new(&mut Rng::new(1));
        let mut loud = Loudness { muted: true, ..default() };
        let mut apply = |act| match act {
            Some(Act::Sound(change)) => {
                change.make(&mut loud);
                (loud.fx, loud.ambience, loud.muted)
            }
            other => panic!("{other:?}"),
        };
        menu.page = Page::Settings;
        assert_eq!((menu.point(Some(2), true), menu.page), (None, Page::Sound));
        // The keys stop at the ends, and clicks go round.
        assert_eq!(apply(menu.navigate(&Key::ArrowRight)), (10, 10, false));
        assert_eq!(apply(menu.navigate(&Key::ArrowLeft)), (9, 10, false));
        assert_eq!(apply(menu.point(Some(1), true)), (9, 0, false));
        assert_eq!(apply(menu.navigate(&Key::ArrowLeft)), (9, 0, false));
        assert_eq!(apply(menu.navigate(&Key::ArrowRight)), (9, 1, false));
        menu.navigate(&Key::ArrowDown);
        assert_eq!((menu.navigate(&Key::ArrowLeft), menu.page), (None, Page::Sound));
        assert_eq!((menu.navigate(&Key::Enter), menu.page), (None, Page::Settings));
    }
}
