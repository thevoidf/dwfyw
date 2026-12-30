mod afar;
mod beast;
mod boat;
mod body;
mod brew;
mod buildings;
mod comfort;
mod craft;
mod dialogue;
mod events;
mod graphics;
mod hud;
mod interact;
mod items;
mod lands;
mod magic;
mod map;
mod menu;
mod meshes;
mod mount;
mod npc;
mod people;
mod places;
mod player;
mod playtest;
mod portal;
mod pose;
mod ranged;
mod realm;
mod sound;
mod story;
mod terrain;
mod textures;
mod unique;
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
    /// Until the models have been read.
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
    // `cargo run -- --playtest DIR SCENARIO` plays a script and saves screenshots.
    // Nothing appears on the screen, unless `--show` follows.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let playtest = match args.as_slice() {
        [flag, dir, scenario] if flag == "--playtest" => Some((dir, scenario, false)),
        [flag, dir, scenario, show] if flag == "--playtest" && show == "--show" => {
            Some((dir, scenario, true))
        }
        _ => None,
    };
    let window = Window { title: "dwfyw".into(), ..default() };
    let mut defaults =
        DefaultPlugins.set(WindowPlugin { primary_window: Some(window), ..default() });
    if let Some((.., false)) = playtest {
        defaults = defaults.disable::<bevy::winit::WinitPlugin>();
    }
    let mut app = App::new();
    app.add_plugins((defaults, FrameTimeDiagnosticsPlugin::default(), PhysicsPlugins::default()))
        .init_state::<Screen>()
        .add_plugins((
            buildings::plugin,
            menu::plugin,
            world::plugin,
            npc::plugin,
            people::plugin,
            player::plugin,
            interact::plugin,
            magic::plugin,
            sound::plugin,
            dialogue::plugin,
            events::plugin,
            hud::plugin,
        ))
        .add_plugins((
            brew::plugin,
            ranged::plugin,
            craft::plugin,
            comfort::plugin,
            places::plugin,
            beast::plugin,
            boat::plugin,
            graphics::plugin,
            afar::plugin,
            lands::plugin,
            map::plugin,
            mount::plugin,
            portal::plugin,
        ));

    if let Some((dir, scenario, show)) = playtest {
        app.add_plugins(playtest::plugin(dir.into(), scenario, show));
    }

    app.run()
}
