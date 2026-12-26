//! A scripted play session, for checking the real game without a person.
//!
//! It feeds fake key presses into the normal input systems, walks up to a tree,
//! fells it, collects the wood and saves screenshots along the way. The process
//! exits with an error if any step doesn't have the expected effect.

use crate::{
    interact::{Choppable, Pickup},
    inventory::{Inventory, Item},
    player::{Controls, Player, View},
    terrain,
};
use avian3d::prelude::LinearVelocity;
use bevy::{
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    input::{InputSystems, mouse::AccumulatedMouseMotion},
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    window::PresentMode,
};
use std::path::PathBuf;

#[derive(Resource)]
struct Playtest {
    dir: PathBuf,
    step: usize,
    /// Seconds spent in the current step.
    elapsed: f32,
    started: bool,
    start: Vec3,
    tree: Option<Entity>,
    highest: f32,
    failures: Vec<String>,
}

pub fn plugin(dir: PathBuf) -> impl Plugin {
    move |app: &mut App| {
        // Uncapped, so that the frame rate shows how much headroom there is.
        app.add_systems(Startup, |mut window: Single<&mut Window>| {
            window.present_mode = PresentMode::AutoNoVsync;
        });
        std::fs::create_dir_all(&dir).expect("can't create the screenshot folder");
        app.insert_resource(Playtest {
            dir: dir.clone(),
            step: 0,
            elapsed: 0.0,
            started: false,
            start: Vec3::ZERO,
            tree: None,
            highest: f32::MIN,
            failures: Vec::new(),
        })
        .add_systems(PreUpdate, run.after(InputSystems));
    }
}

/// Turns the player to face a point.
fn face(player: &mut Player, from: Vec3, to: Vec3) {
    let d = to - from;
    player.yaw = (-d.x).atan2(-d.z);
    player.pitch = d.y.atan2(d.xz().length());
}

#[allow(clippy::too_many_arguments)]
fn run(
    mut commands: Commands,
    mut test: ResMut<Playtest>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut motion: ResMut<AccumulatedMouseMotion>,
    mut controls: ResMut<Controls>,
    player: Single<(&mut Player, &mut Transform, &mut LinearVelocity)>,
    trees: Query<(Entity, &Choppable, &Transform), Without<Player>>,
    logs: Query<&Transform, (With<Pickup>, Without<Player>)>,
    camera: Single<&Transform, (With<Camera3d>, Without<Player>)>,
    inventory: Res<Inventory>,
    view: Res<View>,
    diagnostics: Res<DiagnosticsStore>,
    time: Res<Time<Real>>,
    mut exit: MessageWriter<AppExit>,
) {
    let (mut player, mut transform, mut velocity) = player.into_inner();
    // Someone moving the real mouse must not turn the player.
    motion.delta = Vec2::ZERO;
    let test = &mut *test;
    let first = !test.started;
    test.started = true;
    test.elapsed += if first { 0.0 } else { time.delta_secs() };
    let elapsed = test.elapsed;
    let position = transform.translation;

    let shot = |commands: &mut Commands, name: &str| {
        let path = test.dir.join(format!("{name}.png"));
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
    };
    let mut check = |ok: bool, what: String| {
        println!("{} {what}", if ok { "PASS" } else { "FAIL" });
        if !ok {
            test.failures.push(what);
        }
    };

    // Keep the crosshair on the tree, as a person would. In third person that
    // means aiming from the camera, which is off to one side.
    if (9..=11).contains(&test.step)
        && let Some((_, _, tree)) = test.tree.and_then(|tree| trees.get(tree).ok())
    {
        let height = Player::eye(&transform).y - 0.3;
        face(&mut player, camera.translation, tree.translation.with_y(height));
    }

    // Each step returns true when it is finished.
    let done = match test.step {
        // Let shaders compile and the player settle on the ground.
        0 => {
            controls.captured = true;
            player.yaw = 1.2;
            elapsed > 5.0
        }
        1 => {
            check(player.grounded, format!("standing on the ground at {position:.2}"));
            shot(&mut commands, "1-first-person");
            test.start = position;
            true
        }
        2 => {
            keys.press(KeyCode::KeyW);
            elapsed > 1.0
        }
        3 => {
            keys.release(KeyCode::KeyW);
            let walked = position.distance(test.start);
            check((2.5..5.0).contains(&walked), format!("walked {walked:.2} m in a second"));
            test.start = position;
            true
        }
        4 => {
            if first {
                keys.press(KeyCode::Space);
            } else if elapsed > 0.1 {
                keys.release(KeyCode::Space);
            }
            test.highest = test.highest.max(position.y);
            elapsed > 1.3
        }
        5 => {
            let jumped = test.highest - test.start.y;
            check(jumped > 0.6 && player.grounded, format!("jumped {jumped:.2} m and landed"));
            keys.press(KeyCode::KeyV);
            true
        }
        6 => {
            keys.release(KeyCode::KeyV);
            keys.press(KeyCode::KeyW);
            elapsed > 1.2
        }
        7 => {
            check(*view == View::ThirdPerson, "switched to third person".into());
            shot(&mut commands, "2-third-person");
            keys.release(KeyCode::KeyW);
            true
        }
        // Stand next to the nearest tree and chop it.
        8 => {
            let (entity, _, tree) = trees
                .iter()
                .min_by(|a, b| {
                    let distance = |t: &Transform| t.translation.distance_squared(position);
                    distance(a.2).total_cmp(&distance(b.2))
                })
                .expect("there are no trees");
            test.tree = Some(entity);
            let side = (position - tree.translation).with_y(0.0).normalize() * 1.7;
            let spot = tree.translation + side;
            transform.translation = spot.with_y(terrain::height(spot.x, spot.z) + 1.0);
            velocity.0 = Vec3::ZERO;
            keys.press(KeyCode::KeyV);
            true
        }
        9 => {
            keys.release(KeyCode::KeyV);
            elapsed > 0.8
        }
        10 => {
            shot(&mut commands, "3-facing-tree");
            true
        }
        // The first two hits are in first person, the rest in third.
        11 => {
            mouse.press(MouseButton::Left);
            let hits_left = test.tree.and_then(|t| trees.get(t).ok()).map_or(0, |t| t.1.hits_left);
            if hits_left == 0 || elapsed > 5.0 {
                println!("{hits_left} hits left after chopping for {elapsed:.1} s");
            }
            if hits_left == 2 && *view == View::FirstPerson {
                keys.press(KeyCode::KeyV);
            } else {
                keys.release(KeyCode::KeyV);
            }
            hits_left == 0 || elapsed > 5.0
        }
        12 => {
            mouse.release(MouseButton::Left);
            elapsed > 1.5
        }
        13 => {
            shot(&mut commands, "4-falling");
            true
        }
        14 => elapsed > 4.0,
        15 => {
            let gone = test.tree.is_some_and(|tree| !trees.contains(tree));
            check(gone, "tree came down".into());
            check(!logs.is_empty(), format!("{} logs on the ground", logs.iter().len()));
            player.pitch = -0.35;
            // Collect the wood in first person.
            keys.press(KeyCode::KeyV);
            true
        }
        16 => {
            keys.release(KeyCode::KeyV);
            elapsed > 0.5
        }
        17 => {
            shot(&mut commands, "5-logs");
            true
        }
        // Walk to each log in turn and press E.
        18 => {
            let nearest = logs.iter().map(|log| log.translation).min_by(|a, b| {
                a.distance_squared(position).total_cmp(&b.distance_squared(position))
            });
            if let Some(log) = nearest {
                face(&mut player, Player::eye(&transform), log);
                if position.xz().distance(log.xz()) > 1.4 {
                    keys.press(KeyCode::KeyW);
                } else {
                    keys.release(KeyCode::KeyW);
                }
                // Tap E a few times a second.
                if (elapsed * 4.0).fract() < 0.5 {
                    keys.press(KeyCode::KeyE);
                } else {
                    keys.release(KeyCode::KeyE);
                }
            }
            nearest.is_none() || elapsed > 15.0
        }
        19 => {
            keys.release_all();
            let wood = inventory.count(Item::Wood);
            check(wood > 0 && logs.is_empty(), format!("collected {wood} wood"));
            true
        }
        20 => {
            keys.press(KeyCode::Tab);
            elapsed > 0.5
        }
        21 => {
            keys.release(KeyCode::Tab);
            check(controls.inventory_open, "inventory opened".into());
            shot(&mut commands, "6-inventory");
            true
        }
        // Give the last screenshot time to be written.
        22 => elapsed > 1.5,
        _ => {
            let fps = diagnostics
                .get(&FrameTimeDiagnosticsPlugin::FPS)
                .and_then(|d| d.average())
                .unwrap_or(0.0);
            println!("{fps:.0} frames per second");
            exit.write(if test.failures.is_empty() { AppExit::Success } else { AppExit::error() });
            false
        }
    };
    if done {
        test.step += 1;
        test.elapsed = 0.0;
        test.started = false;
    }
}
