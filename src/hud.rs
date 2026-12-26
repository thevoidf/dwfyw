//! Everything drawn over the world: health, prompts, conversations and the
//! inventory, crafting and journal screens.

use crate::{
    Screen,
    dialogue::Talk,
    interact::{Choppable, Health, InteractSystems, Loot, Mineable, Pickup, Target},
    items::{Inventory, Item, ItemModels, RECIPES, Recipe, Station},
    magic::Magic,
    menu::Creation,
    npc::{Mind, Npc},
    people::{Character, HEIGHT},
    player::{Controls, Notices, Pain, Panel, Player},
    story::{Fate, Stage, Story, Task},
    terrain,
    world::{Owned, Workplace, spawn_item},
};
use bevy::prelude::*;

const PALE: Color = Color::srgb(0.90, 0.86, 0.77);
const FADED: Color = Color::srgba(0.90, 0.86, 0.77, 0.55);
const BRIGHT: Color = Color::srgb(1.0, 0.74, 0.32);
const DARK: Color = Color::srgba(0.025, 0.022, 0.018, 0.86);
const BLOOD: Color = Color::srgb(0.55, 0.09, 0.06);
const NOTICE_SECONDS: f32 = 5.0;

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
                show_marker,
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
}

fn line(text: impl Into<String>, size: f32, color: Color) -> Line {
    Line { text: text.into(), right: String::new(), size, color }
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
            width: px(500),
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

/// Replaces a panel's contents, if they changed.
fn fill_panel(commands: &mut Commands, panel: Entity, old: &mut Vec<Line>, lines: Vec<Line>) {
    if *old == lines {
        return;
    }
    let shown = if lines.is_empty() { Visibility::Hidden } else { Visibility::Inherited };
    commands.entity(panel).insert(shown).despawn_children().with_children(|rows| {
        for l in &lines {
            rows.spawn((
                Node {
                    justify_content: JustifyContent::SpaceBetween,
                    column_gap: px(18),
                    ..default()
                },
                children![text(&l.text, l.size, l.color), text(&l.right, l.size, FADED)],
            ));
        }
    });
    *old = lines;
}

/// Lines for a list with one highlighted row, scrolled to keep it in view.
fn list(rows: Vec<(String, String, bool)>, selected: usize, visible: usize) -> Vec<Line> {
    let first = selected.saturating_sub(visible - 1);
    rows.into_iter()
        .enumerate()
        .skip(first)
        .take(visible)
        .map(|(i, (text, right, enabled))| {
            let here = i == selected;
            let color = match (here, enabled) {
                (true, _) => BRIGHT,
                (_, true) => PALE,
                _ => FADED,
            };
            let mark = if here { "> " } else { "  " };
            Line { text: format!("{mark}{text}"), right, size: 17.0, color }
        })
        .collect()
}

fn near_station(at: Vec3, places: &Query<(&Workplace, &GlobalTransform)>, wanted: Station) -> bool {
    wanted == Station::Anywhere
        || places.iter().any(|(place, t)| place.0 == wanted && t.translation().distance(at) < 4.0)
}

fn weapons_and_food(item: Item) -> &'static str {
    if item.weapon().is_some() {
        "[E] Wield   [X] Drop"
    } else if item.armor().is_some() {
        "[E] Wear   [X] Drop"
    } else if matches!(item, Item::Book(_)) {
        "[E] Read   [X] Drop"
    } else if item.healing().is_some() {
        "[E] Use   [X] Drop"
    } else {
        "[X] Drop"
    }
}

#[allow(clippy::too_many_arguments)]
fn use_panels(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut controls: ResMut<Controls>,
    mut cursor: ResMut<Cursor>,
    mut bag: ResMut<Inventory>,
    mut notices: ResMut<Notices>,
    player: Single<(&Transform, &mut Health, &Character), With<Player>>,
    places: Query<(&Workplace, &GlobalTransform)>,
    models: Res<ItemModels>,
    mut magic: ResMut<Magic>,
    mut story: ResMut<Story>,
) {
    if controls.panel == Panel::Talk || !controls.captured {
        return;
    }
    let (at, mut health, body) = player.into_inner();
    let open = |controls: &mut Controls, cursor: &mut Cursor, panel| {
        controls.panel = if controls.panel == panel { Panel::None } else { panel };
        cursor.0 = 0;
    };
    let close = keys.just_pressed(KeyCode::Escape) && controls.panel != Panel::None;
    if keys.just_pressed(KeyCode::Tab) || close {
        let panel = if controls.panel == Panel::None { Panel::Items } else { Panel::None };
        controls.panel = panel;
        cursor.0 = 0;
        return;
    }
    for (key, panel) in [
        (KeyCode::KeyI, Panel::Items),
        (KeyCode::KeyC, Panel::Craft),
        (KeyCode::KeyJ, Panel::Journal),
    ] {
        if keys.just_pressed(key) {
            open(&mut controls, &mut cursor, panel);
            return;
        }
    }
    let rows = match controls.panel {
        Panel::Items => bag.iter().count(),
        Panel::Craft => RECIPES.len(),
        _ => 0,
    };
    let sideways = keys.any_just_pressed([KeyCode::ArrowRight, KeyCode::KeyD]) as i32
        - keys.any_just_pressed([KeyCode::ArrowLeft, KeyCode::KeyA]) as i32;
    if controls.panel != Panel::None && sideways != 0 {
        const TABS: [Panel; 3] = [Panel::Items, Panel::Craft, Panel::Journal];
        let now = TABS.iter().position(|&p| p == controls.panel).unwrap_or(0) as i32;
        controls.panel = TABS[(now + sideways).rem_euclid(3) as usize];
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
            craft(&RECIPES[cursor.0], &mut bag, &mut notices, at.translation, &places);
        }
        return;
    }
    let (item, _) = bag.iter().nth(cursor.0).unwrap();
    if act && item.weapon().is_some() {
        bag.equipped = if bag.equipped == Some(item) { None } else { Some(item) };
    } else if act && item.armor().is_some() {
        bag.wear(item);
    } else if act && let Item::Book(spell) = item {
        if magic.learn(spell) {
            notices.push(format!("You learn {}. Right click casts it", spell.name()));
            story.note(format!("I read the {}, and it read me.", spell.book()));
        } else {
            notices.push("You know every word of it");
        }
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
        spawn_item(&mut commands, &models, item, place);
    }
}

fn craft(
    recipe: &Recipe,
    bag: &mut Inventory,
    notices: &mut Notices,
    at: Vec3,
    places: &Query<(&Workplace, &GlobalTransform)>,
) {
    if !near_station(at, places, recipe.at) {
        notices.push(match recipe.at {
            Station::Forge => "You need to be at a forge",
            _ => "You need to be at a fire",
        });
    } else if bag.make(recipe) {
        notices.push(format!("Made {}", recipe.makes.name()));
        if bag.equipped.is_none() && recipe.makes.weapon().is_some() {
            bag.equipped = Some(recipe.makes);
        }
    } else {
        notices.push("You don't have what it takes");
    }
}

#[allow(clippy::too_many_arguments)]
fn show_board(
    mut commands: Commands,
    board: Single<Entity, With<Board>>,
    screen: Res<State<Screen>>,
    controls: Res<Controls>,
    cursor: Res<Cursor>,
    creation: Res<Creation>,
    bag: Res<Inventory>,
    story: Res<Story>,
    player: Query<&Transform, With<Player>>,
    places: Query<(&Workplace, &GlobalTransform)>,
    mut old: Local<Vec<Line>>,
) {
    let mut lines = Vec::new();
    let tabs = |here: &str| {
        let mut l = line(here, 25.0, PALE);
        l.right = "< A   D >".into();
        l
    };
    match (screen.get(), controls.panel) {
        (Screen::Menu, _) => {
            lines.push(line("WHO ARE YOU?", 27.0, PALE));
            lines.push(line("One life. Nothing is saved.", 15.0, FADED));
            let rows = creation.rows().map(|(label, value)| {
                let value = if (1..=6).contains(&creation.row)
                    && creation.rows()[creation.row].0 == label
                {
                    format!("<  {value}  >")
                } else {
                    value
                };
                (label.to_string(), value, true)
            });
            lines.extend(list(rows.into(), creation.row, rows_len()));
            lines.push(line(creation.identity().background.describe(), 15.0, PALE));
            lines.push(line("You own the clothes you stand in.", 15.0, FADED));
            lines.push(line("Up/Down choose   Left/Right change   Enter next", 14.0, FADED));
        }
        (Screen::Dead, _) => {
            lines.push(line("YOU DIED", 32.0, BLOOD.lighter(0.12)));
            lines.push(line(format!("The story of {}", story.player), 19.0, PALE));
            let skip = story.journal.len().saturating_sub(12);
            lines.extend(story.journal[skip..].iter().map(|entry| line(entry, 15.0, FADED)));
            lines.push(line("Enter: someone new, somewhere else", 16.0, BRIGHT));
        }
        (Screen::Playing, Panel::Items) => {
            lines.push(tabs("BELONGINGS"));
            let rows: Vec<_> = bag
                .iter()
                .map(|(item, count)| {
                    let worn = match (bag.equipped == Some(item), bag.worn.contains(&item)) {
                        (true, _) => "  (in hand)",
                        (_, true) => "  (worn)",
                        _ => "",
                    };
                    let about = match (item.weapon(), item.healing()) {
                        (Some(weapon), _) => format!("damage {:.0}", weapon.damage),
                        (_, Some(healing)) => format!("heals {healing:.0}"),
                        _ if item.armor().is_some() => {
                            format!("stops {:.0}%", item.armor().unwrap().1 * 100.0)
                        }
                        _ => format!("{:.1} kg", item.weight() * count as f32),
                    };
                    (format!("{} ({count}){worn}", item.name()), about, true)
                })
                .collect();
            if rows.is_empty() {
                lines.push(line("Nothing. Not even lint.", 17.0, FADED));
            }
            lines.extend(list(rows, cursor.0, 15));
            let help = bag.iter().nth(cursor.0).map_or("", |(item, _)| weapons_and_food(item));
            lines.push(line(format!("Carrying {:.0} kg     {help}", bag.weight()), 15.0, FADED));
        }
        (Screen::Playing, Panel::Craft) => {
            lines.push(tabs("MAKE"));
            let at = player.single().map_or(Vec3::ZERO, |t| t.translation);
            let rows = RECIPES
                .iter()
                .map(|r| {
                    let needs: Vec<_> =
                        r.needs.iter().map(|&(item, n)| format!("{n} {}", item.name())).collect();
                    let ready = bag.can_make(r) && near_station(at, &places, r.at);
                    (r.makes.name().to_string(), needs.join(", "), ready)
                })
                .collect();
            lines.extend(list(rows, cursor.0, RECIPES.len()));
            let place = match RECIPES[cursor.0.min(RECIPES.len() - 1)].at {
                Station::Anywhere => "Can be made anywhere",
                Station::Fire => "Needs a fire",
                Station::Forge => "Needs a forge, like the one in the village",
            };
            lines.push(line(format!("{place}     [E] Make"), 15.0, FADED));
        }
        (Screen::Playing, Panel::Journal) => {
            lines.push(tabs("JOURNAL"));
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
            let skip = story.journal.len().saturating_sub(9);
            lines.extend(story.journal[skip..].iter().map(|entry| line(entry, 15.0, FADED)));
        }
        _ => {}
    }
    fill_panel(&mut commands, *board, &mut old, lines);
}

const fn rows_len() -> usize {
    crate::menu::ROWS
}

fn show_talk(
    mut commands: Commands,
    panel: Single<Entity, With<TalkPanel>>,
    talk: Res<Talk>,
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
            .map(|(i, (text, _))| (format!("{}. {text}", i + 1), String::new(), true))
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
    bag: Res<Inventory>,
    owned: Query<&Owned>,
    story: Res<Story>,
    mut prompt: Single<&mut Text, With<Prompt>>,
    mut in_game: Query<&mut Visibility, With<InGameOnly>>,
) {
    let playing = *screen.get() == Screen::Playing;
    for mut shown in &mut in_game {
        shown.set_if_neq(if playing { Visibility::Inherited } else { Visibility::Hidden });
    }
    let mut message = String::new();
    if !controls.captured {
        message = "Click to go on\n\nWASD move   Shift run   Space jump   V change view\nLeft click strike   E talk, take, search\nRight click cast   R change spell   M sound on or off\nTab belongings   C make   J journal   Esc release mouse".into();
    } else if controls.panel == Panel::None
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
        } else if let Ok(Pickup(item)) = pickups.get(entity) {
            let owner = owned.get(entity).ok().filter(|&&owner| !story.may_take(owner));
            let how = if owner.is_some() { "[E] Steal" } else { "[E] Take" };
            message = format!("{}\n{how}", item.name());
        } else if let Ok((loot, name)) = loot.get(entity) {
            let how = if loot.0.is_empty() { "Empty" } else { "[E] Search" };
            message = format!("{name}\n{how}");
        } else if let Ok((npc, body)) = npcs.get(entity) {
            let how = if body.dead || npc.foe.is_some() || matches!(npc.mind, Mind::Flee(_)) {
                ""
            } else {
                "\n[E] Talk"
            };
            message = format!("{}{how}", npc.name);
        }
    }
    if prompt.0 != message {
        prompt.0 = message;
    }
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
    let spell = magic.chosen().map_or("", |spell| spell.name());
    if name.0 != spell {
        name.0 = spell.into();
    }
    bar.set_if_neq(if spell.is_empty() { Visibility::Hidden } else { Visibility::Inherited });
    fill.width = percent(magic.power);
}

#[allow(clippy::type_complexity)]
fn show_marker(
    story: Res<Story>,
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
