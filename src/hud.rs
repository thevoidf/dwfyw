//! Everything drawn over the world: health, prompts, conversations and the
//! inventory, crafting and journal screens.

use crate::{
    Life, Screen,
    boat::{Boat, Voyage},
    brew::{Brew, Buffs},
    buildings::Buildings,
    comfort::{Fireplace, Sleep, Use, near_station},
    craft::{Plot, Trade, Trades},
    dialogue::{Choice as Say, Talk},
    graphics::Graphics,
    interact::{
        Ailments, Choppable, Harm, Health, InteractSystems, Loot, Looting, Mineable, Pickup, Target,
    },
    items::{Inventory, Item, ItemModels, RECIPES, Recipe, Station},
    magic::{Magic, Spell},
    map::Chart,
    menu::{Choice, Creation, FRONT, KEYS, PAUSED, Page, SETTINGS, SOUND},
    mount::Mount,
    npc::{Mind, Npc, Wardrobe},
    people::{Character, HEIGHT, Held},
    player::{Controls, Notices, Pain, Panel, Player},
    portal::{Passage, Portal},
    sound::{LOUDEST, Loudness},
    story::{Fate, Stage, Story, Task},
    terrain,
    textures::Materials,
    world::{self, Models, Owned, Workplace, spawn_item},
};
use bevy::ecs::system::SystemParam;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;

const PALE: Color = Color::srgb(0.90, 0.86, 0.77);
const FADED: Color = Color::srgba(0.90, 0.86, 0.77, 0.55);
const BRIGHT: Color = Color::srgb(1.0, 0.74, 0.32);
/// For weapons and armour better than those in the bag, and the best in it.
const BETTER: Color = Color::srgb(0.42, 0.88, 0.36);
const BETTER_CHOSEN: Color = Color::srgb(0.62, 1.0, 0.30);
const DARK: Color = Color::srgba(0.025, 0.022, 0.018, 0.86);
const BLOOD: Color = Color::srgb(0.55, 0.09, 0.06);
const NOTICE_SECONDS: f32 = 5.0;
/// How wide the large panel is. Only the map can make it wider.
const BOARD: f32 = 716.0;

pub fn plugin(app: &mut App) {
    app.init_resource::<Cursor>().add_systems(Startup, spawn_hud).add_systems(
        Update,
        (
            use_panels.run_if(in_state(Screen::Playing)),
            (
                show_prompt,
                show_notices,
                show_board,
                show_talk,
                show_health,
                show_magic,
                // Hides what `show_prompt` has just shown.
                show_marker.after(show_prompt),
                show_ammo,
                close_eyes,
            ),
        )
            .chain()
            .after(InteractSystems),
    );
}

/// The highlighted row of the open screen.
#[derive(Resource, Default)]
struct Cursor(usize);

#[derive(Component)]
struct InGameOnly;
#[derive(Component)]
struct Prompt;
#[derive(Component)]
struct NoticeList;
#[derive(Component)]
struct Objective;
#[derive(Component)]
struct HealthBar;
#[derive(Component)]
struct SpellName;
#[derive(Component)]
struct PowerBar;
#[derive(Component)]
struct PowerFill;
#[derive(Component)]
struct PainTint;
#[derive(Component)]
struct AmmoText;
/// Black, while the player sleeps or steps through a portal.
#[derive(Component)]
struct Eyelids;
#[derive(Component)]
struct FoeBar;
#[derive(Component)]
struct FoeFill;
#[derive(Component)]
struct FoeName;
#[derive(Component)]
struct Marker;
#[derive(Component)]
struct MarkerText;
/// The large panel on the left.
#[derive(Component)]
struct Board;
/// The conversation panel along the bottom.
#[derive(Component)]
struct TalkPanel;

/// A line of text in a panel, optionally with something on the right.
#[derive(Clone, PartialEq)]
struct Line {
    text: String,
    right: String,
    size: f32,
    color: Color,
    /// For rows that can be clicked.
    choice: Option<usize>,
    /// Shows all tabs instead, with this one open.
    tab: Option<Panel>,
    /// Shows the map instead.
    map: bool,
}

fn line(text: impl Into<String>, size: f32, color: Color) -> Line {
    Line {
        text: text.into(),
        right: String::new(),
        size,
        color,
        choice: None,
        tab: None,
        map: false,
    }
}

fn text(content: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(content),
        TextFont::from_font_size(size),
        TextColor(color),
        TextShadow { offset: Vec2::splat(1.5), color: Color::BLACK.with_alpha(0.7) },
    )
}

fn absolute() -> Node {
    Node { position_type: PositionType::Absolute, ..default() }
}

/// A full-width row that centres its content, `top` percent down the screen.
fn centered_row(top: f32) -> Node {
    Node {
        width: percent(100),
        top: percent(top),
        justify_content: JustifyContent::Center,
        ..absolute()
    }
}

fn spawn_hud(mut commands: Commands) {
    let bar = |width: f32, height: f32| {
        (
            Node { width: px(width), height: px(height), border: UiRect::all(px(1)), ..default() },
            BackgroundColor(Color::BLACK.with_alpha(0.55)),
            BorderColor::all(FADED.with_alpha(0.35)),
        )
    };
    let fill = || {
        (Node { width: percent(100), height: percent(100), ..default() }, BackgroundColor(BLOOD))
    };
    commands.spawn((
        PainTint,
        Pickable::IGNORE,
        Node { width: percent(100), height: percent(100), ..absolute() },
        BackgroundColor(Color::NONE),
    ));
    // Crosshair
    commands.spawn((
        InGameOnly,
        Node { height: percent(100), align_items: AlignItems::Center, ..centered_row(0.0) },
        children![(
            Node { width: px(4), height: px(4), border_radius: BorderRadius::MAX, ..default() },
            BackgroundColor(Color::WHITE.with_alpha(0.7)),
        )],
    ));
    commands.spawn((InGameOnly, centered_row(55.0), children![(Prompt, text("", 19.0, PALE))]));
    commands.spawn((
        InGameOnly,
        Node { left: percent(3), bottom: percent(4), ..absolute() },
        children![(bar(230.0, 13.0), children![(HealthBar, fill())])],
    ));
    commands.spawn((
        InGameOnly,
        Node {
            left: percent(3),
            bottom: percent(6.6),
            flex_direction: FlexDirection::Column,
            row_gap: px(4),
            ..absolute()
        },
        children![
            (SpellName, text("", 15.0, FADED)),
            (
                PowerBar,
                bar(230.0, 8.0),
                children![(
                    PowerFill,
                    Node { width: percent(100), height: percent(100), ..default() },
                    BackgroundColor(Color::srgb(0.16, 0.30, 0.52)),
                )],
            ),
        ],
    ));
    commands.spawn((
        InGameOnly,
        Node { left: percent(3), bottom: percent(13), ..absolute() },
        children![(AmmoText, text("", 15.0, PALE))],
    ));
    commands.spawn((
        Eyelids,
        Node { width: percent(100), height: percent(100), ..absolute() },
        BackgroundColor(Color::NONE),
        GlobalZIndex(5),
        // The menu has to be clickable through it.
        Pickable::IGNORE,
    ));
    commands.spawn((
        InGameOnly,
        Node { left: percent(3), top: percent(4), max_width: percent(42), ..absolute() },
        children![(Objective, text("", 17.0, PALE))],
    ));
    commands.spawn((
        FoeBar,
        InGameOnly,
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(5),
            ..centered_row(5.0)
        },
        children![(FoeName, text("", 18.0, PALE)), (bar(300.0, 9.0), children![(FoeFill, fill())])],
    ));
    commands.spawn((
        Marker,
        InGameOnly,
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            width: px(80),
            ..absolute()
        },
        children![
            (
                Node { width: px(9), height: px(9), border: UiRect::all(px(2)), ..default() },
                BorderColor::all(BRIGHT),
                UiTransform::from_rotation(Rot2::degrees(45.0)),
            ),
            (MarkerText, text("", 14.0, BRIGHT)),
        ],
    ));
    commands.spawn((
        NoticeList,
        InGameOnly,
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            right: percent(3),
            bottom: percent(4),
            row_gap: px(5),
            max_width: percent(45),
            ..absolute()
        },
    ));
    let panel = |node: Node| {
        (
            Node {
                padding: UiRect::axes(px(26), px(20)),
                border: UiRect::all(px(1)),
                flex_direction: FlexDirection::Column,
                row_gap: px(7),
                ..node
            },
            BackgroundColor(DARK),
            BorderColor::all(FADED.with_alpha(0.25)),
            Visibility::Hidden,
        )
    };
    commands.spawn((
        Board,
        panel(Node {
            left: percent(5),
            top: percent(7),
            width: px(BOARD),
            max_height: percent(86),
            overflow: Overflow::clip(),
            ..absolute()
        }),
    ));
    commands.spawn((
        TalkPanel,
        panel(Node { left: percent(20), bottom: percent(5), width: percent(60), ..absolute() }),
    ));
}

const TABS: [(Panel, &str); 9] = [
    (Panel::All, "ALL"),
    (Panel::Weapons, "WEAPONS"),
    (Panel::Wears, "WEARS"),
    (Panel::Food, "FOOD"),
    (Panel::Potions, "POTIONS"),
    (Panel::Items, "ITEMS"),
    (Panel::Magic, "MAGIC"),
    (Panel::Journal, "JOURNAL"),
    (Panel::Map, "MAP"),
];

/// What the bag holds that is shown on a tab.
pub fn on_tab(bag: &Inventory, panel: Panel) -> Vec<(Item, u32)> {
    let tab = |item: Item| match item {
        Item::Book(_) => Panel::Magic,
        Item::Arrow | Item::Quarrel => Panel::Weapons,
        _ if item.weapon().is_some() => Panel::Weapons,
        _ if item.armor().is_some() => Panel::Wears,
        _ if item.is_remedy() => Panel::Potions,
        _ if item.healing().is_some() => Panel::Food,
        _ => Panel::Items,
    };
    bag.iter().filter(|&(item, _)| panel == Panel::All || tab(item) == panel).collect()
}

/// Replaces a panel's contents, if they changed.
fn fill_panel(commands: &mut Commands, panel: Entity, old: &mut Vec<Line>, lines: Vec<Line>) {
    if *old == lines {
        return;
    }
    let shown = if lines.is_empty() { Visibility::Hidden } else { Visibility::Inherited };
    commands.entity(panel).insert(shown).despawn_children().with_children(|rows| {
        for l in &lines {
            if let Some(open) = l.tab {
                let node = Node { column_gap: px(20), margin: UiRect::bottom(px(6)), ..default() };
                rows.spawn(node).with_children(|tabs| {
                    for (panel, name) in TABS {
                        let here = panel == open;
                        let color = if here { BRIGHT } else { FADED };
                        let line = if here { px(2) } else { px(0) };
                        tabs.spawn((
                            Node { border: UiRect::bottom(line), ..default() },
                            BorderColor::all(BRIGHT),
                            children![text(name, 18.0, color)],
                        ));
                    }
                });
                continue;
            }
            if l.map {
                rows.spawn(Chart);
                continue;
            }
            let mut row = rows.spawn((
                Node {
                    justify_content: JustifyContent::SpaceBetween,
                    column_gap: px(18),
                    ..default()
                },
                children![text(&l.text, l.size, l.color), text(&l.right, l.size, FADED)],
            ));
            if let Some(i) = l.choice {
                row.insert((Choice(i), Hovered::default()));
            }
        }
    });
    *old = lines;
}

/// How a row of a list looks.
#[derive(Clone, Copy)]
enum Tone {
    Faded,
    Plain,
    Better,
}

impl From<bool> for Tone {
    fn from(enabled: bool) -> Self {
        if enabled { Self::Plain } else { Self::Faded }
    }
}

/// Lines for a list with one highlighted row, scrolled to keep it in view.
fn list(
    rows: Vec<(String, String, impl Into<Tone>)>,
    selected: usize,
    visible: usize,
) -> Vec<Line> {
    let first = selected.saturating_sub(visible - 1);
    rows.into_iter()
        .enumerate()
        .skip(first)
        .take(visible)
        .map(|(i, (text, right, tone))| {
            let here = i == selected;
            let color = match (tone.into(), here) {
                (Tone::Better, true) => BETTER_CHOSEN,
                (Tone::Better, _) => BETTER,
                (_, true) => BRIGHT,
                (Tone::Plain, _) => PALE,
                (Tone::Faded, _) => FADED,
            };
            let mark = if here { "> " } else { "  " };
            Line { right, ..line(format!("{mark}{text}"), 17.0, color) }
        })
        .collect()
}

fn weapons_and_food(item: Item) -> &'static str {
    if item.weapon().is_some() {
        "[E] Wield   [X] Drop"
    } else if item.armor().is_some() {
        "[E] Wear   [X] Drop"
    } else if matches!(item, Item::Book(_)) {
        "[E] Read   [X] Drop"
    } else if matches!(item, Item::Potion(_)) {
        "[E] Drink   [X] Drop"
    } else if item.healing().is_some() {
        "[E] Use   [X] Drop"
    } else {
        "[X] Drop"
    }
}

/// What making and using things needs.
#[derive(SystemParam)]
struct Workshop<'w> {
    models: Res<'w, ItemModels>,
    fires: Res<'w, Models>,
    materials: Res<'w, Materials>,
    buildings: Res<'w, Buildings>,
    trades: ResMut<'w, Trades>,
    buffs: ResMut<'w, Buffs>,
    ailments: ResMut<'w, Ailments>,
}

#[allow(clippy::too_many_arguments)]
fn use_panels(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut controls: ResMut<Controls>,
    mut cursor: ResMut<Cursor>,
    mut bag: ResMut<Inventory>,
    mut notices: ResMut<Notices>,
    player: Single<(Entity, &Transform, &mut Health, &Character), With<Player>>,
    places: Query<(&Workplace, &GlobalTransform, Option<&Fireplace>)>,
    mut magic: ResMut<Magic>,
    mut story: ResMut<Story>,
    mut shop: Workshop,
    looting: Res<Looting>,
    mut last: Local<Option<Panel>>,
) {
    if matches!(controls.panel, Panel::Talk | Panel::Loot) || looting.closed || !controls.captured {
        return;
    }
    let (me, at, mut health, body) = player.into_inner();
    let open = |controls: &mut Controls, cursor: &mut Cursor, panel| {
        controls.panel = if controls.panel == panel { Panel::None } else { panel };
        cursor.0 = 0;
    };
    let close = keys.just_pressed(KeyCode::Escape) && controls.panel != Panel::None;
    if keys.just_pressed(KeyCode::Tab) || close {
        // Opens where it was closed.
        let panel = last.unwrap_or(Panel::All);
        controls.panel = if controls.panel == Panel::None { panel } else { Panel::None };
        cursor.0 = 0;
        return;
    }
    for (key, panel) in [
        (KeyCode::KeyI, Panel::All),
        (KeyCode::KeyC, Panel::Craft),
        (KeyCode::KeyJ, Panel::Journal),
    ] {
        if keys.just_pressed(key) {
            open(&mut controls, &mut cursor, panel);
            return;
        }
    }
    let tab = TABS.iter().position(|tab| tab.0 == controls.panel);
    if tab.is_some() {
        *last = Some(controls.panel);
    }
    // On the magic tab, the spells come before the books.
    let spells = if controls.panel == Panel::Magic { magic.known.len() } else { 0 };
    let things = on_tab(&bag, controls.panel);
    let rows = match controls.panel {
        Panel::Craft => RECIPES.len(),
        Panel::None | Panel::Journal | Panel::Map => 0,
        _ => spells + things.len(),
    };
    let sideways = keys.any_just_pressed([KeyCode::ArrowRight, KeyCode::KeyD]) as i32
        - keys.any_just_pressed([KeyCode::ArrowLeft, KeyCode::KeyA]) as i32;
    if let Some(now) = tab.filter(|_| sideways != 0) {
        controls.panel = TABS[(now as i32 + sideways).rem_euclid(TABS.len() as i32) as usize].0;
        cursor.0 = 0;
        return;
    }
    if rows == 0 {
        return;
    }
    if keys.any_just_pressed([KeyCode::ArrowDown, KeyCode::KeyS]) {
        cursor.0 = (cursor.0 + 1) % rows;
    }
    if keys.any_just_pressed([KeyCode::ArrowUp, KeyCode::KeyW]) {
        cursor.0 = (cursor.0 + rows - 1) % rows;
    }
    cursor.0 = cursor.0.min(rows - 1);
    let act = keys.any_just_pressed([KeyCode::KeyE, KeyCode::Enter]);
    if controls.panel == Panel::Craft {
        if act {
            let recipe = &RECIPES[cursor.0];
            let ahead = at.translation + body.forward() * 1.8;
            if !near_station(at.translation, &places, recipe.at) {
                notices.push(match recipe.at {
                    Station::Forge => "You need to be at a forge",
                    Station::Anvil => "You need to be at an anvil",
                    _ => "You need to be at a fire that burns",
                });
            } else if recipe.makes == Item::Campfire && terrain::height(ahead.x, ahead.z) < 0.4
                || recipe.makes == Item::Campfire && world::indoors(ahead.x, ahead.z)
            {
                notices.push("Not here");
            } else if bag.spend(recipe) {
                make(&mut commands, recipe, &mut bag, &mut notices, &mut story, &mut shop, ahead);
            } else {
                notices.push("You don't have what it takes");
            }
        }
        return;
    }
    if cursor.0 < spells {
        if act {
            magic.choose(cursor.0);
        }
        return;
    }
    let (item, _) = things[cursor.0 - spells];
    if act && item.weapon().is_some() {
        bag.equipped = if bag.equipped == Some(item) { None } else { Some(item) };
    } else if act && item.armor().is_some() {
        bag.wear(item);
    } else if act && let Item::Book(spell) = item {
        if magic.learn(spell) {
            // The words leave the page for good.
            bag.take(item, 1);
            cursor.0 = magic.known.len() - 1;
            notices.push(format!("You learn {}. Q casts it", spell.name()));
            story.note(format!("I read of the {}, and it read me.", spell.name()));
        } else {
            notices.push("You know every word of it");
        }
    } else if act && let Item::Potion(brew) = item {
        let hurt = health.now < health.max || shop.ailments.of(me).next().is_some();
        match brew {
            Brew::Healing if !hurt => {
                notices.push("You feel fine already");
                return;
            }
            Brew::Clarity if magic.power >= 100.0 => {
                notices.push("Your head is clear already");
                return;
            }
            Brew::Healing => {
                health.heal(60.0);
                shop.ailments.cure(me);
            }
            Brew::Clarity => magic.power = 100.0,
            _ => shop.buffs.drink(brew),
        }
        bag.take(item, 1);
        notices.push(format!("You drink a {}", brew.name()));
    } else if act && let Some(healing) = item.healing() {
        if health.now >= health.max {
            notices.push("You feel fine already");
        } else {
            bag.take(item, 1);
            health.heal(healing);
        }
    } else if keys.just_pressed(KeyCode::KeyX) && bag.take(item, 1) {
        let p = at.translation + body.forward() * 1.1;
        // Lands on whatever is underfoot, indoors or out.
        let feet = at.translation.y - HEIGHT * 0.5;
        let level = terrain::height(p.x, p.z).max(feet - 0.05);
        let lift = if item.lying() == Quat::IDENTITY { 0.0 } else { 0.1 };
        let place = Transform::from_xyz(p.x, level + lift, p.z).with_rotation(item.lying());
        spawn_item(&mut commands, &shop.models, item, 1, place);
    }
}

/// An item in a list: its name, and what matters most about it.
fn row(item: Item, count: u32) -> (String, String) {
    let about = match (item.weapon(), item.healing()) {
        _ if matches!(item, Item::Book(_)) => "spell".into(),
        _ if let Item::Potion(brew) = item => brew.brief().into(),
        (Some(weapon), _) => format!("damage {:.0}", weapon.damage),
        (_, Some(healing)) => format!("heals {healing:.0}"),
        _ if item.armor().is_some() => format!("stops {:.0}%", item.armor().unwrap().1 * 100.0),
        _ => format!("{:.1} kg", item.weight() * count as f32),
    };
    let many = if count > 1 { format!(" ({count})") } else { String::new() };
    (format!("{}{many}", item.name()), about)
}

fn batch(item: Item, count: u32) -> String {
    if count > 1 { item.many(count) } else { item.name() }
}

/// Turns out one batch of something, once its ingredients are gone.
fn make(
    commands: &mut Commands,
    recipe: &Recipe,
    bag: &mut Inventory,
    notices: &mut Notices,
    story: &mut Story,
    shop: &mut Workshop,
    ahead: Vec3,
) {
    if recipe.makes == Item::Campfire {
        let at = terrain::on_ground(ahead.x, ahead.z);
        let pit = Transform::from_translation(at);
        let pit = shop.buildings.put(commands, &shop.materials, "fire_pit", "Fire Pit", pit);
        let at = at + Vec3::Y * 0.08;
        let fire =
            world::fire(commands, &shop.fires, &shop.materials, at, 0.9, Station::Fire, 300.0);
        commands.entity(pit).insert(Life);
        commands.entity(fire).insert(Life);
        notices.push("You light a fire. Wood keeps it going");
        return;
    }
    let made = shop.trades.forge(recipe.makes, &mut story.rng);
    bag.add(made, recipe.count);
    notices.push(format!("Made {}", batch(made, recipe.count)));
    if bag.equipped.is_none() && made.weapon().is_some() {
        bag.equipped = Some(made);
    }
    let effort = match recipe.at {
        Station::Forge => 1.0,
        Station::Anvil => 1.0 + recipe.needs[0].1 as f32,
        _ => return,
    };
    notices.0.extend(shop.trades.practise(Trade::Smithing, effort).map(|text| (text, 0.0)));
}

#[allow(clippy::too_many_arguments)]
fn show_board(
    mut commands: Commands,
    board: Single<(Entity, &mut Node), With<Board>>,
    screen: Res<State<Screen>>,
    controls: Res<Controls>,
    cursor: Res<Cursor>,
    creation: Res<Creation>,
    bag: Res<Inventory>,
    story: Res<Story>,
    trades: Res<Trades>,
    player: Query<&Transform, With<Player>>,
    places: Query<(&Workplace, &GlobalTransform, Option<&Fireplace>)>,
    looting: Res<Looting>,
    loot: Query<(&Loot, &Name, Option<&Owned>, Option<&Wardrobe>, Option<&Held>)>,
    magic: Res<Magic>,
    (graphics, loud): (Res<Graphics>, Res<Loudness>),
    mut old: Local<Vec<Line>>,
) {
    let mut lines = Vec::new();
    let tabs = Line { tab: Some(controls.panel), ..line("", 18.0, PALE) };
    // Rows that the mouse can choose, for as long as it is free.
    let clickable = |rows: Vec<Line>| {
        rows.into_iter().enumerate().map(|(i, row)| Line { choice: Some(i), ..row })
    };
    let paused = *screen.get() == Screen::Playing && !controls.captured;
    match (screen.get(), controls.panel) {
        (Screen::Menu | Screen::Playing, _)
            if creation.page == Page::Front && (paused || *screen.get() == Screen::Menu) =>
        {
            let (title, motto, rows) = if paused {
                ("PAUSED", "Quitting ends this life. Nothing is saved.", PAUSED)
            } else {
                ("DWFYW", "Be anyone. One life. Nothing is saved.", FRONT)
            };
            lines.push(line(title, 54.0, BRIGHT));
            lines.push(line(motto, 17.0, FADED));
            let rows = rows.map(|name| (name.to_string(), String::new(), true));
            let rows = clickable(list(rows.into(), creation.front, FRONT.len()));
            lines.extend(rows.map(|row| Line { size: 27.0, ..row }));
            lines.push(line("Up/Down and Enter, or the mouse", 14.0, FADED));
        }
        (Screen::Menu | Screen::Playing, _)
            if creation.page == Page::Settings && (paused || *screen.get() == Screen::Menu) =>
        {
            lines.push(line("SETTINGS", 40.0, BRIGHT));
            let rows = SETTINGS.map(|name| {
                let value = match name {
                    "Graphics" => format!("<  {:?}  >", *graphics),
                    _ => String::new(),
                };
                (name.to_string(), value, true)
            });
            let rows = clickable(list(rows.into(), creation.setting, SETTINGS.len()));
            lines.extend(rows.map(|row| Line { size: 27.0, ..row }));
            let about = if creation.setting == 1 { graphics.about() } else { " " };
            lines.push(line(about, 15.0, PALE));
            lines.push(line("Up/Down choose   Left/Right change   Esc back", 14.0, FADED));
        }
        (Screen::Menu | Screen::Playing, _)
            if creation.page == Page::Sound && (paused || *screen.get() == Screen::Menu) =>
        {
            lines.push(line("SOUND", 40.0, BRIGHT));
            let level = |level: i32| {
                let bar = "|".repeat(level as usize) + &".".repeat((LOUDEST - level) as usize);
                format!("<  {bar} {:>4}  >", format!("{}%", level * 100 / LOUDEST))
            };
            let values = [level(loud.fx), level(loud.ambience), String::new()];
            let rows = SOUND.into_iter().zip(values);
            let rows = rows.map(|(name, value)| (name.to_string(), value, true)).collect();
            let rows = clickable(list(rows, creation.sound, SOUND.len()));
            lines.extend(rows.map(|row| Line { size: 27.0, ..row }));
            let about = match creation.sound {
                _ if loud.muted => "Sound is off. Changing a level turns it on again.",
                0 => "Footsteps, voices, animals and blows.",
                1 => "Wind, leaves, birds and the sea.",
                _ => " ",
            };
            lines.push(line(about, 15.0, PALE));
            lines.push(line("Up/Down choose   Left/Right change   Esc back", 14.0, FADED));
        }
        (Screen::Menu | Screen::Playing, _)
            if creation.page == Page::Keys && (paused || *screen.get() == Screen::Menu) =>
        {
            lines.push(line("CONTROLS", 27.0, PALE));
            lines.extend(
                KEYS.map(|(key, what)| Line { right: what.into(), ..line(key, 17.0, PALE) }),
            );
            lines.push(line("Enter, Esc or click: back", 14.0, FADED));
        }
        (Screen::Menu, _) => {
            lines.push(line("WHO ARE YOU?", 27.0, PALE));
            lines.push(line("One life. Nothing is saved.", 15.0, FADED));
            let rows = creation.rows().map(|(label, value)| {
                let value = if crate::menu::PICKS.contains(&creation.row)
                    && creation.rows()[creation.row].0 == label
                {
                    format!("<  {value}  >")
                } else {
                    value
                };
                (label.to_string(), value, true)
            });
            lines.extend(clickable(list(rows.into(), creation.row, rows_len())));
            lines.push(line(creation.identity().background.describe(), 15.0, PALE));
            lines.push(line("You own the clothes you stand in.", 15.0, FADED));
            lines.push(line(
                "Up/Down choose   Left/Right change   Enter next   Esc back",
                14.0,
                FADED,
            ));
        }
        (Screen::Dead, _) => {
            lines.push(line("YOU DIED", 32.0, BLOOD.lighter(0.12)));
            lines.push(line(format!("The story of {}", story.player), 19.0, PALE));
            let skip = story.journal.len().saturating_sub(12);
            lines.extend(story.journal[skip..].iter().map(|entry| line(entry, 15.0, FADED)));
            lines.push(line("Enter: someone new, somewhere else", 16.0, BRIGHT));
        }
        (
            Screen::Playing,
            Panel::All
            | Panel::Weapons
            | Panel::Wears
            | Panel::Food
            | Panel::Potions
            | Panel::Items
            | Panel::Magic,
        ) => {
            lines.push(tabs);
            let things = on_tab(&bag, controls.panel);
            let spells: &[Spell] = if controls.panel == Panel::Magic { &magic.known } else { &[] };
            let known = spells.iter().map(|spell| {
                let active = if magic.chosen() == Some(*spell) { "  (active)" } else { "" };
                (format!("{}{active}", spell.name()), format!("{:?}", spell.school), Tone::Plain)
            });
            let rows: Vec<_> = known
                .chain(things.iter().map(|&(item, count)| {
                    let worn = match (bag.equipped == Some(item), bag.worn.contains(&item)) {
                        (true, _) => "  (in hand)",
                        (_, true) => "  (worn)",
                        _ => "",
                    };
                    let (name, about) = row(item, count);
                    let tone = if bag.best_of_kind(item) { Tone::Better } else { Tone::Plain };
                    (format!("{name}{worn}"), about, tone)
                }))
                .collect();
            let row = cursor.0.min(rows.len().saturating_sub(1));
            if rows.is_empty() {
                lines.push(line(
                    match controls.panel {
                        Panel::Weapons => "Only your fists.",
                        Panel::Wears => "Only the clothes you stand in.",
                        Panel::Food => "Nothing to eat.",
                        Panel::Potions => "No potions. They are sold, found, and made at a fire.",
                        Panel::Magic => "You know no spells. Priests and books teach them.",
                        _ => "Nothing. Not even lint.",
                    },
                    17.0,
                    FADED,
                ));
            }
            lines.extend(list(rows, row, 15));
            let spell = spells.get(row);
            let item = row.checked_sub(spells.len()).and_then(|i| things.get(i)).map(|t| t.0);
            let about = spell.map(|spell| spell.about()).or(item.map(Item::about));
            lines.extend(about.map(|about| line(about, 15.0, PALE)));
            let help =
                if spell.is_some() { "[E] Make active" } else { item.map_or("", weapons_and_food) };
            let carrying = format!("Carrying {:.0} kg     {help}", bag.weight());
            lines.push(Line { right: "[A] [D] Other tabs".into(), ..line(carrying, 15.0, FADED) });
        }
        (Screen::Playing, Panel::Loot) => {
            if let Some((loot, name, owner, clothes, held)) =
                looting.from.and_then(|e| loot.get(e).ok())
            {
                lines.push(line(name.as_str().to_uppercase(), 25.0, PALE));
                let theirs = owner.is_some_and(|&owner| !story.may_take(owner));
                if theirs {
                    lines.push(line("This belongs to someone", 15.0, BLOOD.lighter(0.12)));
                }
                let rows = loot.0.iter().map(|&(item, count)| {
                    let (name, about) = row(item, count);
                    let used = if held.is_some_and(|held| held.0 == Some(item)) {
                        "  (in hand)"
                    } else if clothes.is_some_and(|clothes| clothes.items.contains(&item)) {
                        "  (worn)"
                    } else {
                        ""
                    };
                    let tone = if bag.improved_by(item) { Tone::Better } else { Tone::Plain };
                    (format!("{name}{used}"), about, tone)
                });
                lines.extend(list(rows.collect(), looting.row, 15));
                let chosen = loot.0.get(looting.row);
                lines.extend(chosen.map(|(item, _)| line(item.about(), 15.0, PALE)));
                let take = if theirs { "Steal" } else { "Take" };
                let help = format!("[E] {take}   [F] {take} all   [Tab] Close");
                lines.push(line(help, 15.0, FADED));
            }
        }
        (Screen::Playing, Panel::Craft) => {
            lines.push(line("MAKE", 25.0, PALE));
            let at = player.single().map_or(Vec3::ZERO, |t| t.translation);
            let rows = RECIPES
                .iter()
                .map(|r| {
                    let needs: Vec<_> = r.needs.iter().map(|&(item, n)| item.many(n)).collect();
                    let ready = bag.can_make(r) && near_station(at, &places, r.at);
                    (batch(r.makes, r.count), needs.join(", "), ready)
                })
                .collect();
            lines.extend(list(rows, cursor.0, 16));
            let place = match RECIPES[cursor.0.min(RECIPES.len() - 1)].at {
                Station::Anywhere => "Can be made anywhere",
                Station::Fire => "Needs a burning fire",
                Station::Anvil => "Needs an anvil, like the smith's",
                Station::Forge => "Needs a forge, like the one in the village",
            };
            lines.push(line(format!("{place}     [E] Make"), 15.0, FADED));
        }
        (Screen::Playing, Panel::Journal) => {
            lines.push(tabs);
            if let Some((goal, _)) = story.objective(&bag) {
                lines.push(line(goal, 17.0, BRIGHT));
            }
            for quest in story.quests.iter().filter(|q| q.stage == Stage::Active) {
                let color = if quest.ready(&bag) { BRIGHT } else { PALE };
                lines.push(line(quest.goal(&bag), 16.0, color));
            }
            let gone = story.quests.iter().filter(|q| q.stage == Stage::Done).count();
            let mut sums = line(format!("Helped {gone}, killed {}", story.kills), 15.0, FADED);
            sums.right = format!("friends {}", story.friends);
            lines.push(sums);
            let known = Trade::ALL.into_iter().filter(|&t| trades.level(t) > 0);
            let known: Vec<String> = known.map(|t| trades.rank(t)).collect();
            if !known.is_empty() {
                lines.push(line(format!("I am {}", known.join(", ")), 15.0, PALE));
            }
            let skip = story.journal.len().saturating_sub(9);
            lines.extend(story.journal[skip..].iter().map(|entry| line(entry, 15.0, FADED)));
        }
        (Screen::Playing, Panel::Map) => {
            lines.push(tabs);
            lines.push(Line { map: true, ..line("", 0.0, PALE) });
            let help = Line {
                right: "[A] [D] Other tabs".into(),
                ..line("You are at the red arrow", 15.0, FADED)
            };
            lines.push(help);
        }
        _ => {}
    }
    let (board, mut node) = board.into_inner();
    let map = lines.iter().any(|l| l.map);
    let (width, min_width) = if map { (auto(), px(BOARD)) } else { (px(BOARD), auto()) };
    if node.width != width {
        (node.width, node.min_width) = (width, min_width);
    }
    fill_panel(&mut commands, board, &mut old, lines);
}

const fn rows_len() -> usize {
    crate::menu::ROWS
}

fn show_talk(
    mut commands: Commands,
    panel: Single<Entity, With<TalkPanel>>,
    talk: Res<Talk>,
    bag: Res<Inventory>,
    mut old: Local<Vec<Line>>,
) {
    let mut lines = Vec::new();
    if let Some(talk) = &talk.0 {
        lines.push(line(talk.name.clone(), 21.0, BRIGHT));
        lines.push(line(talk.line.clone(), 18.0, PALE));
        let rows = talk
            .options
            .iter()
            .enumerate()
            .map(|(i, (text, choice))| {
                let better = matches!(choice, Say::Buy(item) if bag.improved_by(*item));
                let tone = if better { Tone::Better } else { Tone::Plain };
                (format!("{}. {text}", i + 1), String::new(), tone)
            })
            .collect();
        lines.extend(list(rows, talk.selected, 9));
    }
    fill_panel(&mut commands, *panel, &mut old, lines);
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn show_prompt(
    target: Res<Target>,
    controls: Res<Controls>,
    screen: Res<State<Screen>>,
    trees: Query<&Choppable>,
    rocks: Query<&Mineable>,
    pickups: Query<&Pickup>,
    npcs: Query<(&Npc, &Character)>,
    loot: Query<(&Loot, &Name)>,
    furniture: Query<(Option<&Use>, Option<&Fireplace>, Option<&Plot>)>,
    (boats, voyage, mounts, portals): (
        Query<(), With<Boat>>,
        Res<Voyage>,
        Query<&Mount>,
        Query<&Portal>,
    ),
    bag: Res<Inventory>,
    owned: Query<&Owned>,
    story: Res<Story>,
    mut prompt: Single<(&mut Text, &mut TextColor), With<Prompt>>,
    mut in_game: Query<&mut Visibility, With<InGameOnly>>,
) {
    let playing = *screen.get() == Screen::Playing;
    for mut shown in &mut in_game {
        shown.set_if_neq(if playing { Visibility::Inherited } else { Visibility::Hidden });
    }
    let mut message = String::new();
    let mut better = false;
    if controls.active() && voyage.aboard {
        message = if voyage.landing.is_some() { "[E] Go ashore" } else { "" }.into();
    } else if controls.active()
        && let Some(entity) = target.0
    {
        let weapon = bag.weapon();
        if let Ok(tree) = trees.get(entity) {
            let how = if weapon.chop > 0 { "[Click] Chop" } else { "Needs an axe" };
            message = format!("{}\n{how}", tree.kind.name());
        } else if let Ok(rock) = rocks.get(entity) {
            let name = if rock.gives == Item::IronOre { "Iron Vein" } else { "Boulder" };
            let how = if weapon.mine > 0 { "[Click] Mine" } else { "Needs a pickaxe" };
            message = format!("{name}\n{how}");
        } else if let Ok(Pickup(item, count)) = pickups.get(entity) {
            let owner = owned.get(entity).ok().filter(|&&owner| !story.may_take(owner));
            let how = if owner.is_some() { "[E] Steal" } else { "[E] Take" };
            let many = if *count > 1 { format!(" ({count})") } else { String::new() };
            let about = match item {
                Item::Unique(_) | Item::Book(_) => format!("{}\n", item.about()),
                _ => String::new(),
            };
            message = format!("{}{many}\n{about}{how}", item.name());
            better = bag.improved_by(*item);
        } else if let Ok((loot, name)) = loot.get(entity) {
            let owner = owned.get(entity).ok().filter(|&&owner| !story.may_take(owner));
            let how = match (loot.0.is_empty(), owner) {
                (true, _) => "Empty",
                (_, Some(_)) => "[E] Steal",
                _ => "[E] Search",
            };
            message = format!("{name}\n{how}");
        } else if let Ok((npc, body)) = npcs.get(entity) {
            let how = if body.dead
                || npc.role.speechless().is_some()
                || npc.foe.is_some()
                || matches!(npc.mind, Mind::Flee(_))
            {
                ""
            } else {
                "\n[E] Talk"
            };
            message = format!("{}{how}", npc.name);
        } else if boats.contains(entity) {
            message = "Boat\n[E] Set sail".into();
        } else if let Ok(portal) = portals.get(entity) {
            let what = if portal.seed.is_some() { "Portal" } else { "The Way Back" };
            message = format!("{what}\n[E] Step through");
        } else if let Ok(mount) = mounts.get(entity) {
            message = format!("{}\n[E] Ride", mount.species.name(true));
        } else if let Ok((kind, fire, plot)) = furniture.get(entity) {
            message = match (kind, fire, plot) {
                (Some(Use::Seat), ..) => "[E] Sit".into(),
                (Some(Use::Bed), ..) => "Bed\n[E] Sleep".into(),
                (Some(Use::Anvil), ..) => "Anvil\n[E] Work iron".into(),
                (_, Some(fire), _) if !fire.lit() => {
                    if bag.count(Item::Wood) > 0 {
                        "Cold Hearth\n[E] Light it with wood".into()
                    } else {
                        "Cold Hearth\nNeeds wood".into()
                    }
                }
                (_, Some(fire), _) if fire.fuel < f32::INFINITY && bag.count(Item::Wood) > 0 => {
                    "Fire\n[E] Add wood   [C] Cook".into()
                }
                (_, Some(_), _) => "Fire\n[E] Make something".into(),
                (.., Some(plot)) => match plot.crop {
                    None => "Tilled Soil\n[E] Sow".into(),
                    Some(crop) if plot.growth >= 1.0 => {
                        format!("{}\n[E] Harvest", Item::Produce(crop).name())
                    }
                    Some(crop) => {
                        let done = plot.growth * 100.0;
                        format!("{}\nGrowing, {done:.0}%", Item::Produce(crop).name())
                    }
                },
                _ => String::new(),
            };
        }
    }
    let (words, color) = &mut *prompt;
    if words.0 != message {
        words.0 = message;
    }
    color.set_if_neq(TextColor(if better { BETTER } else { PALE }));
}

fn show_notices(
    mut commands: Commands,
    mut notices: ResMut<Notices>,
    panel: Single<Entity, With<NoticeList>>,
    time: Res<Time<Real>>,
    mut shown: Local<Vec<String>>,
) {
    let dt = time.delta_secs();
    let notices = notices.bypass_change_detection();
    for notice in &mut notices.0 {
        notice.1 += dt;
    }
    notices.0.retain(|notice| notice.1 < NOTICE_SECONDS);
    let excess = notices.0.len().saturating_sub(7);
    notices.0.drain(..excess);
    let now: Vec<String> = notices.0.iter().map(|n| n.0.clone()).collect();
    if *shown != now {
        commands.entity(*panel).despawn_children().with_children(|rows| {
            for notice in &now {
                rows.spawn(text(notice, 17.0, PALE));
            }
        });
        *shown = now;
    }
}

#[allow(clippy::type_complexity)]
fn show_health(
    player: Query<(Entity, &Health), With<Player>>,
    foes: Query<(&Npc, &Health, &Character), Without<Player>>,
    pain: Res<Pain>,
    mut bar: Single<&mut Node, (With<HealthBar>, Without<FoeFill>)>,
    mut foe_fill: Single<&mut Node, (With<FoeFill>, Without<HealthBar>)>,
    mut foe_name: Single<&mut Text, With<FoeName>>,
    mut foe_bar: Single<&mut Node, (With<FoeBar>, Without<HealthBar>, Without<FoeFill>)>,
    mut tint: Single<&mut BackgroundColor, With<PainTint>>,
) {
    let Ok((me, health)) = player.single() else {
        tint.0 = Color::NONE;
        return;
    };
    let share = (health.now / health.max).clamp(0.0, 1.0);
    bar.width = percent(share * 100.0);
    // The world reddens with fresh wounds, and stays red near death.
    let worry = (0.3 - share).max(0.0) * 0.7;
    tint.0 = BLOOD.with_alpha((pain.0 * 0.28 + worry).min(0.5));
    let foe = foes
        .iter()
        .filter(|(npc, _, body)| npc.foe == Some(me) && !body.dead)
        .min_by(|a, b| a.1.now.total_cmp(&b.1.now));
    foe_bar.display = if foe.is_some() { Display::Flex } else { Display::None };
    if let Some((npc, health, _)) = foe {
        foe_fill.width = percent((health.now / health.max).clamp(0.0, 1.0) * 100.0);
        if foe_name.0 != npc.name {
            foe_name.0 = npc.name.clone();
        }
    }
}

fn show_magic(
    magic: Res<Magic>,
    mut name: Single<&mut Text, With<SpellName>>,
    mut bar: Single<&mut Visibility, With<PowerBar>>,
    mut fill: Single<&mut Node, With<PowerFill>>,
) {
    let spell = magic.chosen().map_or(String::new(), |spell| spell.name());
    if name.0 != spell {
        name.0 = spell;
    }
    bar.set_if_neq(if magic.known.is_empty() { Visibility::Hidden } else { Visibility::Inherited });
    fill.width = percent(magic.power);
}

/// What is left to shoot, and what the player suffers from.
fn show_ammo(
    bag: Res<Inventory>,
    ailments: Res<Ailments>,
    buffs: Res<Buffs>,
    player: Query<Entity, With<Player>>,
    mut shown: Single<&mut Text, With<AmmoText>>,
) {
    let mut words = Vec::new();
    if let Some(ammo) = bag.weapon().style.ammo() {
        words.push(format!("{}s {}", ammo.name(), bag.count(ammo)));
    }
    if let Ok(me) = player.single() {
        words.extend(ailments.of(me).map(|kind| {
            match kind {
                Harm::Blow => "Bleeding",
                Harm::Fire => "Burning",
                Harm::Poison => "Poisoned",
                Harm::Holy => "Judged",
            }
            .to_string()
        }));
    }
    words.extend(buffs.iter().map(|(brew, left)| format!("{brew:?} {left:.0} s")));
    let words = words.join("   ");
    if shown.0 != words {
        shown.0 = words;
    }
}

fn close_eyes(
    sleep: Res<Sleep>,
    passage: Res<Passage>,
    mut lids: Single<&mut BackgroundColor, With<Eyelids>>,
) {
    let dark = sleep.dark().max(passage.dark());
    lids.set_if_neq(BackgroundColor(Color::BLACK.with_alpha(dark)));
}

#[allow(clippy::type_complexity)]
fn show_marker(
    story: Res<Story>,
    passage: Res<Passage>,
    bag: Res<Inventory>,
    controls: Res<Controls>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    player: Query<&Transform, With<Player>>,
    marker: Single<(&mut Node, &mut Visibility), With<Marker>>,
    mut label: Single<&mut Text, (With<MarkerText>, Without<Objective>)>,
    mut objective: Single<&mut Text, (With<Objective>, Without<MarkerText>)>,
) {
    let (mut node, mut visibility) = marker.into_inner();
    let main = story.objective(&bag);
    let mut goals: Vec<String> = main.iter().map(|m| m.0.clone()).collect();
    // With the main story over, point at a side quest instead.
    let mut place = main.and_then(|m| m.1);
    for quest in story.quests.iter().filter(|q| q.stage == Stage::Active) {
        goals.push(quest.goal(&bag));
        let next = match quest.task {
            _ if quest.ready(&bag) => Some(quest.giver_at),
            Task::Find(_, at) => Some(at),
            _ => None,
        };
        if story.ending.is_some() || story.fate == Fate::Joined {
            place = place.or(next);
        }
    }
    // None of it matters in another world.
    if let Some(visit) = &passage.inside {
        goals = vec![format!("Find the way out of {}", visit.name)];
        place = None;
    }
    let goals = goals.join("\n");
    if objective.0 != goals {
        objective.0 = goals;
    }
    let (camera, view) = *camera;
    let spot =
        place.filter(|_| controls.active()).zip(player.single().ok()).and_then(|(place, me)| {
            let at = place + Vec3::Y * 3.0;
            let distance = me.translation.distance(place);
            let on_screen = camera.world_to_viewport(view, at).ok()?;
            (distance > 12.0).then_some((on_screen, distance))
        });
    *visibility = if spot.is_some() { Visibility::Inherited } else { Visibility::Hidden };
    if let Some((p, distance)) = spot {
        node.left = px(p.x - 40.0);
        node.top = px(p.y);
        let distance = format!("{distance:.0} m");
        if label.0 != distance {
            label.0 = distance;
        }
    }
}
