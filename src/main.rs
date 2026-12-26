mod hud;
mod interact;
mod inventory;
mod meshes;
mod player;
mod playtest;
mod terrain;
mod world;

use avian3d::prelude::*;
use bevy::{diagnostic::FrameTimeDiagnosticsPlugin, prelude::*};

/// Physics layers, used to decide what collides with what.
#[derive(PhysicsLayer, Clone, Copy, Debug, Default)]
pub enum Layer {
    /// Terrain, trees, stumps: anything solid.
    #[default]
    World,
    Player,
    /// Loose things that can be picked up. The player walks through them.
    Item,
}

fn main() -> AppExit {
    let mut app = App::new();
    app.add_plugins((
        DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window { title: "dwfyw".into(), ..default() }),
            ..default()
        }),
        FrameTimeDiagnosticsPlugin::default(),
        PhysicsPlugins::default(),
        world::plugin,
        player::plugin,
        interact::plugin,
        inventory::plugin,
        hud::plugin,
    ));

    // `cargo run -- --playtest DIR` plays a scripted session and saves screenshots.
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--playtest") {
        let dir = args.next().unwrap_or_else(|| "playtest".into());
        app.add_plugins(playtest::plugin(dir.into()));
    }

    app.run()
}
