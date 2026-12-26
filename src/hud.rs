//! Crosshair, prompts and the inventory screen.

use crate::{
    interact::{Choppable, InteractSystems, PickedUp, Pickup, Target},
    inventory::Inventory,
    player::Controls,
};
use bevy::prelude::*;

const PALE: Color = Color::srgb(0.93, 0.90, 0.83);
const FADED: Color = Color::srgba(0.93, 0.90, 0.83, 0.6);

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn_hud).add_systems(
        Update,
        (toggle_inventory, show_prompt, show_notice, list_items).chain().after(InteractSystems),
    );
}

#[derive(Component)]
struct Prompt;

#[derive(Component, Default)]
struct Notice {
    count: u32,
    seconds_left: f32,
}

#[derive(Component)]
struct InventoryPanel;

#[derive(Component)]
struct ItemList;

#[derive(Component)]
struct TotalWeight;

fn text(content: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(content),
        TextFont::from_font_size(size),
        TextColor(color),
        TextShadow { offset: Vec2::splat(1.5), color: Color::BLACK.with_alpha(0.6) },
    )
}

/// A full-width row that centres its content, `top` percent down the screen.
fn centered_row(top: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        width: percent(100),
        top: percent(top),
        justify_content: JustifyContent::Center,
        ..default()
    }
}

fn spawn_hud(mut commands: Commands) {
    // Crosshair
    commands.spawn((
        Node { height: percent(100), align_items: AlignItems::Center, ..centered_row(0.0) },
        children![(
            Node { width: px(5), height: px(5), border_radius: BorderRadius::MAX, ..default() },
            BackgroundColor(Color::WHITE.with_alpha(0.75)),
        )],
    ));
    commands.spawn((centered_row(56.0), children![(Prompt, text("", 20.0, PALE))]));
    commands.spawn((centered_row(82.0), children![(Notice::default(), text("", 22.0, PALE))]));

    commands.spawn((
        InventoryPanel,
        Visibility::Hidden,
        Node {
            position_type: PositionType::Absolute,
            left: percent(6),
            top: percent(12),
            width: px(380),
            height: percent(76),
            padding: UiRect::all(px(26)),
            border: UiRect::all(px(1)),
            flex_direction: FlexDirection::Column,
            row_gap: px(16),
            ..default()
        },
        BackgroundColor(Color::srgba(0.03, 0.03, 0.03, 0.82)),
        BorderColor::all(FADED.with_alpha(0.3)),
        children![
            text("INVENTORY", 28.0, PALE),
            (
                ItemList,
                Node {
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.0,
                    row_gap: px(8),
                    ..default()
                },
            ),
            (TotalWeight, text("", 17.0, FADED)),
        ],
    ));
}

fn toggle_inventory(
    keys: Res<ButtonInput<KeyCode>>,
    mut controls: ResMut<Controls>,
    mut panel: Single<&mut Visibility, With<InventoryPanel>>,
) {
    let toggled = controls.captured && keys.just_pressed(KeyCode::Tab);
    let closed = controls.inventory_open && keys.just_pressed(KeyCode::Escape);
    if toggled || closed {
        controls.inventory_open = !controls.inventory_open;
        **panel = if controls.inventory_open { Visibility::Inherited } else { Visibility::Hidden };
    }
}

fn show_prompt(
    target: Res<Target>,
    controls: Res<Controls>,
    trees: Query<&Choppable>,
    pickups: Query<&Pickup>,
    mut prompt: Single<&mut Text, With<Prompt>>,
) {
    let message = if !controls.captured {
        "Click to play\n\nWASD move   Shift run   Space jump\nV change view   Left click chop\nE pick up   Tab inventory   Esc release mouse".into()
    } else if controls.inventory_open {
        String::new()
    } else if let Some(entity) = target.0 {
        if let Ok(tree) = trees.get(entity) {
            format!("{}\n[Click] Chop", tree.kind.name())
        } else if let Ok(Pickup(item)) = pickups.get(entity) {
            format!("{}\n[E] Take", item.name())
        } else {
            String::new()
        }
    } else {
        String::new()
    };
    if prompt.0 != message {
        prompt.0 = message;
    }
}

fn show_notice(
    mut picked_up: MessageReader<PickedUp>,
    notice: Single<(&mut Notice, &mut Text)>,
    time: Res<Time>,
) {
    let (mut notice, mut text) = notice.into_inner();
    for PickedUp(item) in picked_up.read() {
        notice.count += 1;
        notice.seconds_left = 2.0;
        text.0 = format!("+{} {}", notice.count, item.name());
    }
    if notice.seconds_left > 0.0 {
        notice.seconds_left -= time.delta_secs();
        if notice.seconds_left <= 0.0 {
            notice.count = 0;
            text.0.clear();
        }
    }
}

fn list_items(
    mut commands: Commands,
    inventory: Res<Inventory>,
    list: Single<Entity, With<ItemList>>,
    mut total: Single<&mut Text, With<TotalWeight>>,
) {
    if !inventory.is_changed() {
        return;
    }
    total.0 = format!("Carrying {:.0} kg", inventory.weight());
    commands.entity(*list).despawn_children().with_children(|rows| {
        if inventory.iter().next().is_none() {
            rows.spawn(text("Nothing yet", 19.0, FADED));
        }
        for (item, count) in inventory.iter() {
            let weight = format!("{:.0} kg", item.weight() * count as f32);
            rows.spawn((
                Node { justify_content: JustifyContent::SpaceBetween, ..default() },
                children![
                    text(&format!("{} ({count})", item.name()), 20.0, PALE),
                    text(&weight, 20.0, FADED),
                ],
            ));
        }
    });
}
