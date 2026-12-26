mod buildings;
mod dialogue;
mod events;
mod hud;
mod interact;
mod items;
mod menu;
mod meshes;
mod npc;
mod people;
mod player;
mod playtest;
mod story;
mod terrain;
mod textures;
mod world;

use avian3d::prelude::*;
use bevy::{diagnostic::FrameTimeDiagnosticsPlugin, prelude::*};

/// Physics layers, used to decide what collides with what.
#[derive(PhysicsLayer, Clone, Copy, Debug, Default)]
pub enum Layer {
    /// Terrain, trees, buildings: anything solid.
    #[default]
    World,
    Person,
    /// Loose things that can be picked up, and bodies. People walk through them.
    Item,
}

#[derive(States, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Screen {
    /// Until the assets that never change have been made.
    #[default]
    Loading,
    /// Choosing who to be. A new world is laid out on the way in.
    Menu,
    Playing,
    /// Nothing is saved, so this is the end of that life.
    Dead,
}

/// Belongs to one playthrough, and goes away when the next one starts.
#[derive(Component)]
pub struct Life;

fn main() -> AppExit {
    let mut app = App::new();
    app.add_plugins((
        DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window { title: "dwfyw".into(), ..default() }),
            ..default()
        }),
        FrameTimeDiagnosticsPlugin::default(),
        PhysicsPlugins::default(),
    ))
    .init_state::<Screen>()
    .add_systems(PostStartup, |mut next: ResMut<NextState<Screen>>| next.set(Screen::Menu))
    .add_plugins((
        menu::plugin,
        world::plugin,
        npc::plugin,
        people::plugin,
        player::plugin,
        interact::plugin,
        dialogue::plugin,
        events::plugin,
        hud::plugin,
    ));

    // `cargo run -- --playtest DIR SCENARIO` plays a script and saves screenshots.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [flag, dir, scenario] = args.as_slice()
        && flag == "--playtest"
    {
        app.add_plugins(playtest::plugin(dir.into(), scenario));
    }

    app.run()
}
