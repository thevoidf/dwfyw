//! Scripted play sessions, for checking the real game without a person.
//!
//! A script feeds fake key presses into the normal input systems, checks that
//! they have the expected effect and saves screenshots along the way. The
//! process exits with an error if any check fails.

use crate::{
    Screen,
    beast::{Species, Wilds, at_ease},
    boat::{Boat, Voyage},
    brew::{Brew, Buffs},
    buildings::Buildings,
    comfort::{Fireplace, Use},
    craft::{Plot, Trade, Trades},
    dialogue::{Choice, Talk},
    events::{Director, Event},
    graphics::Graphics,
    hud::on_tab,
    interact::{Choppable, Health, Hurt, Lit, Loot, Mineable, Pickup, Target},
    items::{Crop, Cut, Garment, Inventory, Item, RECIPES, Slot},
    magic::{Magic, School},
    map::{Chart, Here, on_map},
    menu::{Choice as Row, Creation, Page, Seed},
    mount::{Mount, Riding, STABLE, gaits},
    npc::{self, Mind, Npc, Role, Side},
    people::{CLOTHS, Character, Held},
    places::{Kind, Places},
    player::{Controls, Panel, Player, View},
    portal::{Passage, Portal},
    realm::{self, Realm},
    sound::{Heard, Loudness},
    story::Story,
    terrain::{self, CAMP, RUIN, VILLAGE, on_ground},
    unique::Grade,
    world,
};
use avian3d::{
    math::ToRealPrecision,
    prelude::{LinearVelocity, SpatialQuery, SpatialQueryFilter},
};
use bevy::{
    app::ScheduleRunnerPlugin,
    camera::{
        ImageRenderTarget, NormalizedRenderTarget, RenderTarget, ShadowLodOrigin,
        visibility::RenderLayers,
    },
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    ecs::system::SystemParam,
    input::{
        ButtonState, InputSystems,
        keyboard::{Key, KeyboardInput},
        mouse::AccumulatedMouseMotion,
    },
    picking::pointer::{Location, PointerAction, PointerId, PointerInput},
    prelude::*,
    render::{
        render_resource::TextureFormat,
        view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    },
    window::{PresentMode, PrimaryWindow},
};
use std::{f32::consts::PI, path::PathBuf, time::Duration};

type Step = Box<dyn FnMut(&mut Hands, f32) -> bool + Send + Sync>;

#[derive(Resource)]
pub struct Playtest {
    dir: PathBuf,
    steps: Vec<Step>,
    at: usize,
    /// Seconds spent in the current step.
    elapsed: f32,
    failures: u32,
    /// Who the script is dealing with.
    subject: Option<Entity>,
    /// Things a script keeps count of.
    steps_heard: u32,
    row: usize,
    count: u32,
    /// What the camera draws on when there is no window.
    picture: Option<Handle<Image>>,
}

impl Playtest {
    fn screenshot(&self) -> Screenshot {
        // Comes out black if another window covers this one.
        self.picture.clone().map_or_else(Screenshot::primary_window, Screenshot::image)
    }
}

pub fn plugin(dir: PathBuf, scenario: &str, show: bool) -> impl Plugin {
    let mut script = Script::default();
    create_character(&mut script);
    match scenario {
        "gather" => gather(&mut script),
        "village" => village(&mut script),
        "fight" => fight(&mut script),
        "story" => main_story(&mut script),
        "events" => events(&mut script),
        "potions" => potions(&mut script),
        "arms" => arms(&mut script),
        "wilds" => wilds(&mut script),
        "faith" => faith(&mut script),
        "craft" => craft(&mut script),
        "looks" => looks(&mut script),
        "moves" => moves(&mut script),
        "sounds" => sounds(&mut script),
        "doors" => doors(&mut script),
        "island" => island(&mut script),
        "hunt" => hunt(&mut script),
        "views" => views(&mut script),
        "seasons" => seasons(&mut script),
        "lands" => lands(&mut script),
        "ride" => ride(&mut script),
        "sky" => sky(&mut script),
        "graphics" => graphics(&mut script),
        "portal" => portal(&mut script),
        "worlds" => worlds(&mut script),
        _ => panic!("unknown scenario {scenario}"),
    }
    let full = matches!(scenario, "views" | "seasons" | "sky" | "graphics" | "worlds");
    let steps = std::sync::Mutex::new(Some(script.0));
    move |app: &mut App| {
        std::fs::create_dir_all(&dir).expect("can't create the screenshot folder");
        let steps = steps.lock().unwrap().take().unwrap();
        if show {
            app.add_systems(Startup, |mut window: Single<&mut Window>| {
                // Uncapped, so that the frame rate shows how much headroom there is.
                window.present_mode = PresentMode::AutoNoVsync;
            });
        } else {
            // Only the frame times need full size and speed. Everything else
            // leaves most of the computer to whoever is using it.
            let pause = if full { Duration::ZERO } else { Duration::from_secs_f64(1.0 / 60.0) };
            app.add_plugins(ScheduleRunnerPlugin::run_loop(pause)).add_systems(
                PostStartup,
                move |commands: Commands,
                      images: ResMut<Assets<Image>>,
                      test: ResMut<Playtest>,
                      camera: Single<Entity, With<Camera3d>>| {
                    draw_in_memory(commands, images, test, *camera, full);
                },
            );
        }
        app
            // Nobody wants to listen to all of this.
            .insert_resource(Loudness { silent: true, ..default() })
            .insert_resource(Seed(Some(2024)))
            // Wolves would spoil every other script.
            .insert_resource(Wilds::empty())
            .insert_resource(Playtest {
                dir: dir.clone(),
                steps,
                at: 0,
                elapsed: 0.0,
                failures: 0,
                subject: None,
                steps_heard: 0,
                row: 0,
                count: 0,
                picture: None,
            })
            .add_systems(PreUpdate, run.after(InputSystems).run_if(not(in_state(Screen::Loading))));
    }
}

#[derive(SystemParam)]
struct Lore<'w, 's> {
    places: ResMut<'w, Places>,
    trades: ResMut<'w, Trades>,
    plots: Query<'w, 's, (&'static Transform, &'static mut Plot), (Without<Player>, Without<Npc>)>,
    fires: Query<'w, 's, (&'static GlobalTransform, &'static mut Fireplace)>,
    uses: Query<'w, 's, (Entity, &'static GlobalTransform, &'static Use)>,
    magic: ResMut<'w, Magic>,
    buffs: Res<'w, Buffs>,
    heard: Res<'w, Heard>,
    buildings: Res<'w, Buildings>,
    wilds: ResMut<'w, Wilds>,
    voyage: Res<'w, Voyage>,
    boat: Query<'w, 's, (&'static GlobalTransform, &'static Boat)>,
    lit: Query<'w, 's, &'static Pickup, With<Lit>>,
    graphics: ResMut<'w, Graphics>,
    loud: Res<'w, Loudness>,
    here: Query<'w, 's, (&'static UiGlobalTransform, &'static ChildOf), With<Here>>,
    riding: Res<'w, Riding>,
    passage: ResMut<'w, Passage>,
    portals: Query<'w, 's, (Entity, &'static Portal, &'static GlobalTransform)>,
    unseen: Query<'w, 's, &'static GlobalTransform, With<RenderLayers>>,
    mounts: Query<
        'w,
        's,
        (Entity, &'static Mount, &'static GlobalTransform, &'static LinearVelocity),
        Without<Player>,
    >,
    charts: Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform), With<Chart>>,
}

/// What a script can see and touch.
#[derive(SystemParam)]
struct Hands<'w, 's> {
    commands: Commands<'w, 's>,
    keys: ResMut<'w, ButtonInput<KeyCode>>,
    mouse: ResMut<'w, ButtonInput<MouseButton>>,
    typed: MessageWriter<'w, KeyboardInput>,
    window: Single<'w, 's, Entity, With<PrimaryWindow>>,
    screen: Res<'w, State<Screen>>,
    controls: ResMut<'w, Controls>,
    view: Res<'w, View>,
    talk: Res<'w, Talk>,
    target: Res<'w, Target>,
    story: ResMut<'w, Story>,
    bag: ResMut<'w, Inventory>,
    director: ResMut<'w, Director>,
    lore: Lore<'w, 's>,
    camera: Single<'w, 's, &'static Transform, (With<Camera3d>, Without<Player>, Without<Npc>)>,
    player: Query<
        'w,
        's,
        (
            &'static mut Player,
            &'static mut Character,
            &'static mut Transform,
            &'static mut LinearVelocity,
            &'static mut Health,
        ),
        Without<Npc>,
    >,
    player_id: Query<'w, 's, Entity, With<Player>>,
    npcs: Query<
        'w,
        's,
        (Entity, &'static mut Npc, &'static Transform, &'static mut Health, &'static mut Character),
        Without<Player>,
    >,
    trees: Query<'w, 's, (Entity, &'static Transform), (With<Choppable>, Without<Player>)>,
    rocks: Query<'w, 's, (Entity, &'static Transform, &'static Mineable), Without<Player>>,
    pickups: Query<'w, 's, (Entity, &'static Transform, &'static Pickup), Without<Player>>,
    loot:
        Query<'w, 's, (Entity, &'static Transform, &'static Loot, &'static Name), Without<Player>>,
    diagnostics: Res<'w, DiagnosticsStore>,
    space: SpatialQuery<'w, 's>,
    names: Query<'w, 's, &'static Name>,
    creation: ResMut<'w, Creation>,
    rows: Query<'w, 's, (&'static Row, &'static UiGlobalTransform)>,
    pointer: MessageWriter<'w, PointerInput>,
    test: ResMut<'w, Playtest>,
}

impl Hands<'_, '_> {
    fn check(&mut self, ok: bool, what: impl std::fmt::Display) {
        println!("{} {what}", if ok { "PASS" } else { "FAIL" });
        self.test.failures += !ok as u32;
    }

    fn at(&self) -> Vec3 {
        self.player.single().unwrap().2.translation
    }

    fn put(&mut self, feet: Vec3) {
        let (_, _, mut transform, mut velocity, _) = self.player.single_mut().unwrap();
        transform.translation = feet + Vec3::Y * 0.95;
        velocity.0 = Vec3::ZERO;
    }

    /// Points the crosshair at something, as a person would: from the camera,
    /// which is off to one side in third person.
    fn aim(&mut self, at: Vec3) {
        let first = *self.view == View::FirstPerson;
        let camera = self.camera.translation;
        let (mut player, mut body, transform, ..) = self.player.single_mut().unwrap();
        let d = at - if first { Player::eye(&transform) } else { camera };
        body.face(d);
        player.pitch = d.y.atan2(d.xz().length());
    }

    fn find(&self, role: Role) -> Option<(Entity, Vec3)> {
        let here = self.at();
        let all = self.npcs.iter().filter(|n| n.1.role == role && !n.4.dead);
        all.map(|n| (n.0, n.2.translation))
            .min_by(|a, b| a.1.distance(here).total_cmp(&b.1.distance(here)))
    }

    /// The first thing on the line from a standing person's eyes to someone.
    fn blocker(&self, from: Vec3, at: Vec3) -> Option<Entity> {
        let eye = from + Vec3::Y * 0.7;
        let d = Dir3::new(at + Vec3::Y * 0.4 - eye).ok()?;
        let me = SpatialQueryFilter::default().with_excluded_entities(self.player_id.iter());
        self.space.cast_ray(eye.real(), d, 3.0, true, &me).map(|hit| hit.entity)
    }

    /// Whether someone fits at a point and sees a thing from there.
    fn room(&self, from: Vec3, at: Vec3, thing: Entity) -> bool {
        let walls = SpatialQueryFilter::from_mask(crate::Layer::World);
        let body = avian3d::prelude::Collider::sphere(0.3);
        let free = self.space.shape_intersections(&body, from.real(), Quat::IDENTITY, &walls);
        let eye = from + Vec3::Y * 0.74;
        let me = SpatialQueryFilter::default().with_excluded_entities(self.player_id.iter());
        let first = Dir3::new(at - eye)
            .ok()
            .and_then(|way| self.space.cast_ray(eye.real(), way, 3.0, true, &me));
        free.is_empty() && first.is_some_and(|hit| hit.entity == thing)
    }

    fn subject_at(&self) -> Option<Vec3> {
        self.npcs.get(self.test.subject?).ok().map(|n| n.2.translation)
    }

    fn says(&self, choice: Choice) -> Option<usize> {
        self.talk.0.as_ref()?.options.iter().position(|o| o.1 == choice)
    }
}

fn draw_in_memory(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut test: ResMut<Playtest>,
    camera: Entity,
    full: bool,
) {
    let scale = if full { 2 } else { 1 };
    let format = TextureFormat::Rgba8UnormSrgb;
    let picture = Image::new_target_texture(1280 * scale, 720 * scale, format, None);
    let handle = images.add(picture);
    test.picture = Some(handle.clone());
    let target = ImageRenderTarget { handle, scale_factor: 1.0 };
    commands.entity(camera).insert((
        RenderTarget::Image(target),
        IsDefaultUiCamera,
        ShadowLodOrigin,
    ));
}

/// One bad number anywhere in a frame can turn all of it black.
fn not_black(shot: On<ScreenshotCaptured>, mut test: ResMut<Playtest>) {
    let bytes = shot.image.data.as_deref().unwrap_or_default();
    let lit = bytes.chunks_exact(4).step_by(97).filter(|p| p[..3].iter().any(|&c| c > 12)).count();
    if lit * 97 * 4 * 20 < bytes.len() {
        println!("FAIL a picture is black");
        test.failures += 1;
    }
}

#[derive(Default)]
struct Script(Vec<Step>);

const DIGITS: [KeyCode; 9] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

impl Script {
    /// Repeats every frame until it returns true. Gets the seconds so far.
    fn until(&mut self, step: impl FnMut(&mut Hands, f32) -> bool + Send + Sync + 'static) {
        self.0.push(Box::new(step));
    }

    fn once(&mut self, mut step: impl FnMut(&mut Hands) + Send + Sync + 'static) {
        self.until(move |h, _| {
            step(h);
            true
        });
    }

    fn wait(&mut self, seconds: f32) {
        self.until(move |_, t| t > seconds);
    }

    fn shot(&mut self, name: &'static str) {
        self.once(move |h| {
            let path = h.test.dir.join(format!("{name}.png"));
            h.commands.spawn(h.test.screenshot()).observe(save_to_disk(path)).observe(not_black);
        });
        self.wait(0.15);
    }

    /// Presses a key for a moment.
    fn tap(&mut self, key: KeyCode) {
        self.once(move |h| h.keys.press(key));
        self.wait(0.05);
        self.once(move |h| h.keys.release(key));
        self.wait(0.05);
    }

    /// Clicks on a row of a menu.
    fn click(&mut self, row: usize) {
        self.until(move |h, t| {
            let at = h.rows.iter().find(|r| r.0.0 == row).map(|r| r.1.translation);
            if let (Some(at), Some(picture)) = (at, h.test.picture.clone()) {
                let target = ImageRenderTarget { handle: picture, scale_factor: 1.0 };
                h.pointer.write(PointerInput::new(
                    PointerId::Mouse,
                    Location { target: NormalizedRenderTarget::Image(target), position: at },
                    PointerAction::Move { delta: Vec2::ONE },
                ));
            }
            t > 0.3
        });
        self.once(move |h| {
            // There is nothing to point at in a window that somebody watches.
            if h.test.picture.is_some() {
                h.mouse.press(MouseButton::Left);
            } else if *h.screen.get() == Screen::Menu {
                h.creation.page = Page::Character;
            } else {
                h.controls.captured = true;
            }
        });
        self.wait(0.1);
        self.once(|h| h.mouse.release(MouseButton::Left));
        self.wait(0.05);
    }

    /// Types on the character screen.
    fn type_key(&mut self, key_code: KeyCode, key: Key, text: Option<&'static str>) {
        self.once(move |h| {
            for state in [ButtonState::Pressed, ButtonState::Released] {
                h.typed.write(KeyboardInput {
                    key_code,
                    logical_key: key.clone(),
                    state,
                    text: text.map(Into::into),
                    repeat: false,
                    window: *h.window,
                });
            }
        });
    }

    /// Walks up to someone and starts talking.
    fn talk_to(&mut self, role: Role) {
        self.once(move |h| {
            let found = h.find(role);
            h.test.subject = found.map(|f| f.0);
            h.check(found.is_some(), format!("{role:?} is around"));
            if let Some((entity, at)) = found {
                // Nor may anybody nearby step in between.
                for (_, mut npc, place, _, _) in &mut h.npcs {
                    if place.translation.distance(at) < 5.0 {
                        npc::hold_still(&mut npc);
                    }
                }
                // Stand on the side that is most likely to be open ground.
                let center = terrain::SITES
                    .into_iter()
                    .map(|s| s.ground())
                    .min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)))
                    .unwrap();
                let side = (center - at).with_y(0.0).normalize_or(Vec3::X) * 1.7;
                // Otherwise the first side without a tree in between.
                let sides = (0..8).map(|i| Quat::from_rotation_y(i as f32 * PI / 4.0) * side);
                let clear = sides.clone().find(|s| h.blocker(at + *s, at) == Some(entity));
                h.put((at + clear.unwrap_or(side)).with_y(at.y - 0.9));
            }
        });
        self.until(move |h, t| {
            if let Some(at) = h.subject_at() {
                h.aim(at + Vec3::Y * 0.4);
            }
            t > 0.7
        });
        self.tap(KeyCode::KeyE);
        self.once(move |h| {
            let with = h.talk.0.as_ref().map(|talk| talk.npc);
            let ok = h.controls.panel == Panel::Talk && with == h.test.subject;
            h.check(ok, format!("talking to {role:?}"));
            if !ok {
                let at = h.subject_at().unwrap_or_default();
                let hit = h.blocker(h.at(), at).map(|e| h.names.get(e).ok());
                println!("  from {:.1}, they are at {at:.1}, first in between: {hit:?}", h.at());
            }
        });
    }

    /// Picks an option in a conversation by its number key.
    fn say(&mut self, choice: Choice) {
        self.once(move |h| {
            let i = h.says(choice);
            h.check(i.is_some(), format!("can say {choice:?}"));
            if let Some(i) = i {
                h.keys.press(DIGITS[i]);
            }
        });
        self.wait(0.05);
        self.once(|h| DIGITS.iter().for_each(|&d| h.keys.release(d)));
        self.wait(0.05);
    }

    /// Goes to a place, looks at another and takes a picture.
    fn look_into(&mut self, from: Vec3, to: Vec3, name: &'static str) {
        self.once(move |h| h.put(on_floor(from)));
        self.until(move |h, t| {
            h.aim(to);
            t > 0.9
        });
        self.shot(name);
    }

    /// Has someone look the player in the face from `far` away, and looks at
    /// what is `up` above their middle.
    fn stand_before(&mut self, role: Role, far: f32, up: f32) {
        self.once(move |h| {
            h.test.subject = h.find(role).map(|n| n.0);
            let found = h.test.subject.is_some();
            h.check(found, format!("there is a {role:?}"));
        });
        let mut placed = false;
        self.until(move |h, t| {
            let Some(at) = h.subject_at() else { return true };
            // From wherever nothing is in the way.
            let feet = at - Vec3::Y * 0.92;
            let spot = (0..16)
                .map(|i| feet + Quat::from_rotation_y(i as f32 * PI / 8.0) * Vec3::X * far)
                .find(|spot| h.blocker(*spot + Vec3::Y * 0.9, at) == h.test.subject);
            if !placed && let Some(spot) = spot {
                h.put(spot);
                placed = true;
                h.test.elapsed = 0.0;
            }
            h.aim(at + Vec3::Y * up);
            let here = h.at();
            let subject = h.test.subject.unwrap();
            let (_, mut npc, .., mut body) = h.npcs.get_mut(subject).unwrap();
            npc.mind = npc::Mind::Stay;
            npc.home = at;
            body.wish = Vec3::ZERO;
            body.face(here - at);
            if t > 4.0 {
                h.check(false, format!("found room before the {role:?}"));
            }
            placed && t > 1.0 || t > 4.0
        });
    }

    /// Stands next to the nearest one of an item, and takes it.
    fn fetch(&mut self, wanted: Item) {
        self.take(wanted.name().leak(), move |_, item, _| item == wanted);
    }

    /// Takes the nearest thing that will do.
    fn take(
        &mut self,
        what: &'static str,
        will_do: impl Fn(&Hands, Item, Vec3) -> bool + Send + Sync + 'static,
    ) {
        let mut found = None;
        self.until(move |h, t| {
            let here = h.at();
            if found.is_none() {
                let near = |t: &Transform| t.translation.distance(here);
                let all = h.pickups.iter().filter(|p| will_do(h, p.2.0, p.1.translation));
                let Some(best) = all.min_by(|a, b| near(a.1).total_cmp(&near(b.1))) else {
                    h.check(false, format!("there is a {what}"));
                    return true;
                };
                let (item, at) = (best.0, best.1.translation);
                // Whichever side leaves room to stand and nothing in between.
                let spots = (0..48).map(|i| {
                    let far = if i < 24 { 1.25 } else { 0.85 };
                    at + Quat::from_rotation_y(i as f32 * PI / 12.0) * Vec3::X * far
                });
                let clear = spots.map(|s| s.with_y(here.y)).find(|s| h.room(*s, at, item));
                if let Some(spot) = clear {
                    h.put(spot - Vec3::Y * 0.85);
                    found = Some(at);
                    h.test.elapsed = 0.0;
                    return false;
                }
                if t > 6.0 {
                    println!("  no room around the {what} at {at:.1}");
                    return true;
                }
                return false;
            }
            h.aim(found.unwrap());
            t > 0.4
        });
        self.once(move |h| h.test.count = h.bag.iter().map(|i| i.1).sum());
        self.tap(KeyCode::KeyE);
        self.once(move |h| {
            let now = h.bag.iter().map(|i| i.1).sum::<u32>();
            let ok = now > h.test.count;
            h.check(ok, format!("took the {what}"));
        });
    }

    /// Finds something in the list of recipes and makes it.
    fn make(&mut self, wanted: Item) {
        self.tap(KeyCode::KeyC);
        for _ in 0..RECIPES.iter().position(|r| r.makes == wanted).unwrap() {
            self.tap(KeyCode::KeyS);
        }
        self.wait(0.1);
        self.tap(KeyCode::KeyE);
        self.tap(KeyCode::Tab);
    }

    /// Keeps looking at a point for a while, then presses E.
    fn press_e_at(&mut self, at: impl Fn(&Hands) -> Vec3 + Send + Sync + 'static) {
        self.until(move |h, t| {
            let at = at(h);
            h.aim(at);
            t > 0.4
        });
        self.tap(KeyCode::KeyE);
    }

    fn walk_and_press_e(&mut self, wanted: Item, seconds: f32) {
        self.until(move |h, t| {
            let here = h.at();
            let nearest = h
                .pickups
                .iter()
                .filter(|p| p.2.0 == wanted && p.1.translation.distance(here) < 12.0)
                .map(|p| p.1.translation)
                .min_by(|a, b| a.distance(here).total_cmp(&b.distance(here)));
            if let Some(at) = nearest {
                h.aim(at + Vec3::Y * 0.05);
                if here.xz().distance(at.xz()) > 1.2 {
                    h.keys.press(KeyCode::KeyW);
                } else {
                    h.keys.release(KeyCode::KeyW);
                }
                // Tap E a few times a second.
                if (t * 4.0).fract() < 0.5 {
                    h.keys.press(KeyCode::KeyE);
                } else {
                    h.keys.release(KeyCode::KeyE);
                }
            }
            let done = nearest.is_none() || t > seconds;
            if done {
                h.keys.release_all();
            }
            done
        });
    }
}

fn create_character(s: &mut Script) {
    s.wait(4.0);
    s.shot("0-menu");
    s.type_key(KeyCode::ArrowDown, Key::ArrowDown, None);
    s.type_key(KeyCode::Enter, Key::Enter, None);
    s.wait(0.3);
    s.shot("0-settings");
    s.once(|h| h.check(h.creation.page == Page::Settings, "the menu shows the settings"));
    s.type_key(KeyCode::Enter, Key::Enter, None);
    s.wait(0.3);
    s.shot("0-keys");
    s.once(|h| h.check(h.creation.page == Page::Keys, "they show the keybindings"));
    s.type_key(KeyCode::Escape, Key::Escape, None);
    s.type_key(KeyCode::Escape, Key::Escape, None);
    s.wait(0.3);
    // Start with the mouse.
    s.click(0);
    s.once(|h| {
        h.check(h.creation.page == Page::Character, "clicked on Start");
    });
    s.wait(0.5);
    for (code, c) in [(KeyCode::KeyR, "R"), (KeyCode::KeyO, "o"), (KeyCode::KeyK, "k")] {
        s.type_key(code, Key::Character(c.into()), Some(c));
    }
    s.type_key(KeyCode::ArrowDown, Key::ArrowDown, None);
    for _ in 0..7 {
        s.type_key(KeyCode::ArrowDown, Key::ArrowDown, None);
    }
    s.wait(0.6);
    s.shot("0-creation");
    s.type_key(KeyCode::Enter, Key::Enter, None);
    s.until(|h, t| *h.screen.get() == Screen::Playing && !h.player.is_empty() || t > 5.0);
    s.once(|h| {
        let ok = *h.screen.get() == Screen::Playing && h.story.player == "Rok";
        h.check(ok, "created a character and started the game");
        // Keep chance out of it, except where a script asks for it.
        h.director.countdown = 1e9;
        let nothing = h.bag.iter().count() == 0 && h.bag.equipped.is_none();
        h.check(nothing, "starting with nothing at all");
        for (item, count) in [(Item::Axe, 1), (Item::Bread, 3), (Item::Coin, 10)] {
            h.bag.add(item, count);
        }
        h.bag.equipped = Some(Item::Axe);
    });
    s.wait(0.8);
}

fn gather(s: &mut Script) {
    s.shot("1-first-person");
    s.once(|h| {
        let ok = h.player.single().unwrap().1.grounded;
        h.check(ok, "standing on the ground");
        h.keys.press(KeyCode::KeyW);
    });
    s.wait(1.0);
    s.once(|h| {
        h.keys.release(KeyCode::KeyW);
        let walked = h.at().xz().distance(terrain::START);
        h.check((2.0..5.0).contains(&walked), format!("walked {walked:.1} m in a second"));
        h.keys.press(KeyCode::Space);
    });
    let mut top = f32::MIN;
    s.until(move |h, t| {
        if t > 0.1 {
            h.keys.release(KeyCode::Space);
        }
        let above = h.at().y - terrain::height(h.at().x, h.at().z) - 0.9;
        top = top.max(above);
        if t > 1.2 {
            h.check(top > 0.6 && above < 0.2, format!("jumped {top:.1} m and landed"));
        }
        t > 1.2
    });
    // Chop down a tree, starting in first person and finishing in third.
    let mut tree = (Entity::PLACEHOLDER, Vec3::ZERO);
    let mut gone = 0;
    s.until(move |h, t| {
        if tree.0 == Entity::PLACEHOLDER {
            let here = h.at();
            let near = |t: &Transform| t.translation.distance(here);
            let (entity, at) =
                h.trees.iter().min_by(|a, b| near(a.1).total_cmp(&near(b.1))).unwrap();
            tree = (entity, at.translation);
            let spot = tree.1 + (here - tree.1).with_y(0.0).normalize() * 1.8;
            h.put(on_ground(spot.x, spot.z));
        }
        h.aim(tree.1 + Vec3::Y * 1.3);
        if t > 0.5 {
            h.mouse.press(MouseButton::Left);
        }
        if (1.6..1.7).contains(&t) {
            h.keys.press(KeyCode::KeyV);
        } else {
            h.keys.release(KeyCode::KeyV);
        }
        // The collider is removed as soon as it starts to fall.
        // Changing the view also loses sight of it, but only for a moment.
        gone = if h.target.0 == Some(tree.0) { 0 } else { gone + 1 };
        let down = t > 1.8 && gone > 15;
        if down || t > 8.0 {
            h.mouse.release(MouseButton::Left);
            h.check(down, format!("felled a tree in {t:.1} s"));
        }
        down || t > 8.0
    });
    s.wait(1.4);
    s.shot("2-falling");
    s.wait(2.5);
    s.tap(KeyCode::KeyV);
    s.walk_and_press_e(Item::Wood, 12.0);
    s.once(|h| {
        let wood = h.bag.count(Item::Wood);
        h.check(wood >= 2, format!("collected {wood} wood"));
        h.bag.add(Item::Stone, 3);
    });
    // Make a pickaxe from it, and wield it.
    s.tap(KeyCode::KeyC);
    s.tap(KeyCode::KeyS);
    s.wait(0.2);
    s.shot("3-crafting");
    s.tap(KeyCode::KeyE);
    s.once(|h| {
        let row = on_tab(&h.bag, Panel::Weapons).iter().position(|t| t.0 == Item::StonePickaxe);
        h.check(row == Some(1), "made a pickaxe");
    });
    // Tab closes that, and then shows everything.
    s.tap(KeyCode::Tab);
    s.tap(KeyCode::Tab);
    s.once(|h| {
        let all = on_tab(&h.bag, Panel::All).len() == h.bag.iter().count();
        h.check(h.controls.panel == Panel::All && all, "all belongings are on the first tab");
    });
    s.wait(0.1);
    s.shot("4-all");
    s.tap(KeyCode::KeyD);
    s.once(|h| h.check(h.controls.panel == Panel::Weapons, "weapons are on the next"));
    s.tap(KeyCode::KeyS);
    s.tap(KeyCode::KeyE);
    s.wait(0.2);
    s.shot("4-belongings");
    s.tap(KeyCode::Tab);
    s.once(|h| {
        let ok = h.bag.equipped == Some(Item::StonePickaxe);
        h.check(ok, "wielding the pickaxe");
    });
    // Mine the nearest iron.
    let mut vein: Option<(Entity, Vec3)> = None;
    s.until(move |h, t| {
        if vein.is_none() {
            let here = h.at();
            let near = |t: &Transform| t.translation.distance(here);
            let found = h
                .rocks
                .iter()
                .filter(|r| r.2.gives == Item::IronOre)
                .min_by(|a, b| near(a.1).total_cmp(&near(b.1)))
                .unwrap();
            vein = Some((found.0, found.1.translation));
            let at = found.1.translation;
            let spot = at + (here - at).with_y(0.0).normalize() * 2.0;
            h.put(on_ground(spot.x, spot.z));
        }
        let (entity, at) = vein.unwrap();
        h.aim(at + Vec3::Y * 0.1);
        if t > 0.6 {
            h.mouse.press(MouseButton::Left);
        }
        let gone = !h.rocks.contains(entity);
        if gone || t > 8.0 {
            h.mouse.release(MouseButton::Left);
            h.check(gone, "broke an iron vein");
        }
        gone || t > 8.0
    });
    s.wait(0.3);
    s.shot("5-ore");
    s.walk_and_press_e(Item::IronOre, 10.0);
    s.once(|h| {
        let ore = h.bag.count(Item::IronOre);
        h.check(ore >= 2, format!("collected {ore} iron ore"));
    });
}

fn village(s: &mut Script) {
    s.once(|h| {
        h.put(on_ground(-128.0, -1.0));
        h.aim(VILLAGE.ground() + Vec3::Y * 2.5);
    });
    s.wait(1.0);
    s.shot("1-approach");
    s.talk_to(Role::Elder);
    s.wait(0.2);
    s.shot("2-elder");
    s.say(Choice::Life);
    s.say(Choice::Bye);
    s.once(|h| {
        let ok = h.controls.active();
        h.check(ok, "conversation ended");
        h.bag.add(Item::Coin, 100);
    });
    s.talk_to(Role::Smith);
    s.say(Choice::Wares);
    s.shot("3-wares");
    s.say(Choice::Buy(Item::IronSword));
    s.wait(0.2);
    s.shot("3-smith");
    s.say(Choice::Back);
    s.say(Choice::Bye);
    s.once(|h| {
        let ok = h.bag.count(Item::IronSword) == 1;
        h.check(ok, "bought a sword");
        // Next to the forge, so iron can be worked.
        h.bag.add(Item::IronOre, 2);
        h.bag.add(Item::Wood, 1);
        h.put(world::smithy() * Vec3::new(0.0, 0.0, 1.0));
    });
    s.wait(0.4);
    s.make(Item::IronIngot);
    s.once(|h| {
        let ok = h.bag.count(Item::IronIngot) == 1;
        h.check(ok, "smelted iron at the forge");
    });
    // Take on a villager's quest and complete it.
    s.talk_to(Role::Villager);
    s.say(Choice::Work);
    s.say(Choice::AcceptWork);
    s.once(|h| {
        let quest = h.story.quests.iter().find(|q| q.stage == crate::story::Stage::Active).cloned();
        h.check(quest.is_some(), "took on a quest");
        match quest.map(|q| q.task) {
            Some(crate::story::Task::Fetch(item, count)) => h.bag.add(item, count),
            Some(crate::story::Task::Find(item, _)) => h.bag.add(item, 1),
            Some(crate::story::Task::Slay(count, _)) => {
                (0..count).for_each(|_| drop(h.story.count_kill()))
            }
            None => {}
        }
    });
    s.say(Choice::Rumour);
    s.say(Choice::HandIn);
    s.once(|h| {
        let done = h.story.quests.iter().any(|q| q.stage == crate::story::Stage::Done);
        h.check(done, "finished the quest");
    });
    s.say(Choice::Bye);
    s.tap(KeyCode::KeyJ);
    s.wait(0.2);
    s.shot("4-journal");
    s.tap(KeyCode::Tab);
    // Inside the forest inn.
    s.once(|h| {
        let inn = world::inn(0);
        h.put(on_floor(inn * Vec3::new(1.5, 0.0, 5.6)));
        h.aim(inn * Vec3::new(1.5, 1.5, 0.0));
    });
    s.wait(0.4);
    s.shot("5-inn");
}

fn on_floor(p: Vec3) -> Vec3 {
    p.with_y(terrain::height(p.x, p.z).max(p.y))
}

/// Drinking everything there is, and pausing.
fn potions(s: &mut Script) {
    s.once(|h| {
        for brew in Brew::ALL {
            h.bag.add(Item::Potion(brew), 1);
        }
        h.bag.add(Item::Mug, 1);
        h.lore.magic.power = 10.0;
        h.player.single_mut().unwrap().4.now = 30.0;
        h.put(on_ground(40.0, 10.0));
        h.aim(on_ground(20.0, 10.0));
    });
    s.tap(KeyCode::Tab);
    for (tab, name) in [
        (Panel::All, "1-all"),
        (Panel::Weapons, "2-weapons"),
        (Panel::Wears, "3-wears"),
        (Panel::Food, "4-food"),
        (Panel::Potions, "5-potions"),
        (Panel::Items, "6-items"),
        (Panel::Magic, "7-magic"),
        (Panel::Journal, "8-journal"),
        (Panel::Map, "9-map"),
    ] {
        s.wait(0.1);
        s.once(move |h| h.check(h.controls.panel == tab, format!("{tab:?} has its own tab")));
        s.shot(name);
        s.tap(KeyCode::KeyD);
    }
    s.once(|h| h.check(h.controls.panel == Panel::All, "and round again"));
    for _ in 0..4 {
        s.tap(KeyCode::KeyD);
    }
    for _ in Brew::ALL {
        s.tap(KeyCode::KeyE);
    }
    s.tap(KeyCode::Tab);
    s.wait(0.3);
    s.once(|h| {
        let left = on_tab(&h.bag, Panel::Potions).len();
        h.check(left == 0, format!("drank all but {left} potions"));
        let health = h.player.single().unwrap().4.now;
        h.check(health >= 90.0 && h.lore.magic.power > 99.0, format!("health is {health:.0}"));
        let b = &h.lore.buffs;
        let ok = b.might() > 1.0 && b.speed() > 1.0 && b.frailty() < 1.0;
        h.check(ok, "stronger, faster and tougher");
        h.keys.press(KeyCode::KeyW);
    });
    s.shot("10-buffs");
    s.once(|h| h.test.count = (h.at().x * 100.0) as u32);
    s.wait(1.0);
    s.once(|h| {
        h.keys.release(KeyCode::KeyW);
        let walked = h.test.count as f32 / 100.0 - h.at().x;
        h.check((4.2..5.3).contains(&walked), format!("walked {walked:.1} m in a second"));
        // Flasks on the ground, side by side.
        for brew in Brew::ALL {
            h.bag.add(Item::Potion(brew), 1);
        }
    });
    s.tap(KeyCode::Tab);
    for i in 0..Brew::ALL.len() {
        s.once(move |h| {
            h.put(world::church() * Vec3::new(i as f32 * 0.25 - 0.5, 0.0, 9.0));
            h.aim(h.at() + world::church().rotation * Vec3::NEG_Z * 5.0);
        });
        s.wait(0.1);
        s.tap(KeyCode::KeyX);
    }
    s.tap(KeyCode::Tab);
    let church = world::church();
    s.look_into(church * Vec3::new(0.0, 0.0, 9.1), church * Vec3::new(0.0, 0.0, 7.9), "11-flasks");
    // The menu while playing.
    s.tap(KeyCode::Escape);
    s.wait(0.3);
    s.shot("12-paused");
    s.once(|h| {
        let ok = !h.controls.captured && h.creation.page == Page::Front;
        h.check(ok, "Esc opens the menu");
    });
    s.tap(KeyCode::ArrowDown);
    s.tap(KeyCode::Enter);
    s.tap(KeyCode::Enter);
    s.wait(0.2);
    s.shot("13-paused-keys");
    s.once(|h| h.check(h.creation.page == Page::Keys, "it shows the keybindings"));
    s.tap(KeyCode::Escape);
    s.tap(KeyCode::ArrowDown);
    s.tap(KeyCode::ArrowLeft);
    s.wait(0.2);
    s.shot("14-paused-settings");
    s.once(|h| {
        let ok = h.creation.page == Page::Settings && *h.lore.graphics == Graphics::Medium;
        h.check(ok, "turned the graphics down");
    });
    s.click(1);
    s.once(|h| h.check(*h.lore.graphics == Graphics::High, "clicked to turn them up again"));
    s.tap(KeyCode::ArrowDown);
    s.tap(KeyCode::Enter);
    for _ in 0..3 {
        s.tap(KeyCode::ArrowLeft);
    }
    s.click(1);
    s.tap(KeyCode::ArrowRight);
    s.wait(0.2);
    s.shot("15-paused-sound");
    s.once(|h| {
        let (fx, ambience) = (h.lore.loud.fx, h.lore.loud.ambience);
        let ok = h.creation.page == Page::Sound && (fx, ambience) == (7, 1);
        h.check(ok, format!("FX are at {fx} and ambience at {ambience}"));
    });
    s.tap(KeyCode::Escape);
    s.once(|h| h.check(h.creation.page == Page::Settings, "Esc goes back to the settings"));
    s.tap(KeyCode::Escape);
    s.once(|h| {
        let ok = !h.controls.captured && h.creation.page == Page::Front;
        h.check(ok, "Esc goes back to the menu");
    });
    s.wait(0.3);
    s.click(0);
    s.once(|h| {
        let ok = h.controls.active() && !h.player.single().unwrap().1.swinging();
        h.check(ok, "clicked on Resume without striking");
    });
    s.tap(KeyCode::Escape);
    s.tap(KeyCode::Escape);
    s.once(|h| h.check(h.controls.active(), "Esc twice is back in the game"));
    s.wait(0.6);
}

/// Getting arms, armour and spells with nothing to start from, and the king.
fn arms(s: &mut Script) {
    s.once(|h| *h.bag = Inventory::default());
    s.talk_to(Role::Smith);
    s.say(Choice::AskArms);
    s.say(Choice::Bye);
    s.look_into(world::smithy() * Vec3::new(0.0, 1.0, 5.4), world::smithy() * Vec3::Y, "1-smithy");
    let lit = |h: &Hands| h.lore.lit.iter().map(|thing| thing.0).collect::<Vec<Item>>();
    s.once(move |h| {
        let lit = lit(h);
        let all = [Item::IronSword, Item::Gambeson].iter().all(|item| lit.contains(item));
        h.check(all, format!("with nothing, all of it lights up: {lit:?}"));
    });
    for item in [Item::IronSword, Item::Gambeson, Item::IronHelm] {
        s.fetch(item);
    }
    s.look_into(world::smithy() * Vec3::new(0.0, 1.0, 5.4), world::smithy() * Vec3::Y, "1-chosen");
    s.once(move |h| {
        let lit = lit(h);
        let fair = lit.iter().all(|&item| h.bag.improved_by(item));
        let worse = lit.contains(&Item::IronSword) || lit.contains(&Item::Dagger);
        h.check(fair && !worse, format!("now only what is better: {lit:?}"));
    });
    s.once(|h| {
        let unhurt = h.story.crimes == 0;
        h.check(unhurt, "the smith doesn't mind");
        for item in [Item::Gambeson, Item::IronHelm] {
            h.bag.wear(item);
        }
        h.bag.equipped = Some(Item::IronSword);
        let stopped = h.bag.protection();
        h.check(stopped > 0.3, format!("armour stops {:.0}% of a blow", stopped * 100.0));
    });
    s.tap(KeyCode::KeyV);
    s.once(|h| h.put(on_floor(world::smithy() * Vec3::new(0.0, 0.0, 6.5))));
    s.wait(0.6);
    s.shot("2-armed");
    s.tap(KeyCode::KeyV);
    // Read a book from the church.
    s.look_into(
        world::church() * Vec3::new(0.0, 0.2, 3.6),
        world::church() * Vec3::new(0.0, 1.2, -4.0),
        "3-church",
    );
    s.talk_to(Role::Priest);
    s.say(Choice::AskBooks);
    s.say(Choice::Bye);
    for (school, what) in [(School::Fire, "book of fire"), (School::Holy, "holy book")] {
        s.take(what, move |_, item, at| {
            let here = at.distance(world::church().translation) < 9.0;
            here && matches!(item, Item::Book(spell) if spell.school == school)
        });
    }
    for i in 0..2 {
        s.tap(KeyCode::Tab);
        // It opens where it was closed.
        if i == 0 {
            // Only the mail is green: there is just one helm.
            s.once(|h| h.bag.add(Item::MailHauberk, 1));
            s.tap(KeyCode::KeyD);
            s.tap(KeyCode::KeyD);
            s.wait(0.1);
            s.shot("4-wears");
            s.once(|h| {
                let best = |item| h.bag.best_of_kind(item);
                let ok = best(Item::MailHauberk) && !best(Item::Gambeson) && !best(Item::IronHelm);
                h.check(ok, "the best of several wears stands out");
                h.bag.take(Item::MailHauberk, 1);
            });
            for _ in 0..4 {
                s.tap(KeyCode::KeyD);
            }
        }
        s.once(|h| {
            h.check(h.controls.panel == Panel::Magic, "the magic tab is open");
            // Books come after the spells.
            h.test.row = h.lore.magic.known.len();
        });
        s.until(|h, _| {
            // Down, one press at a time.
            let down = h.keys.pressed(KeyCode::KeyS);
            if down {
                h.keys.release(KeyCode::KeyS);
            } else if h.test.row > 0 {
                h.keys.press(KeyCode::KeyS);
                h.test.row -= 1;
            }
            !down && h.test.row == 0 && !h.keys.pressed(KeyCode::KeyS)
        });
        s.tap(KeyCode::KeyE);
        s.wait(0.1);
        s.shot("4-reading");
        s.tap(KeyCode::Tab);
    }
    s.once(|h| {
        let known = h.lore.magic.known.clone();
        let schools: Vec<School> = known.iter().map(|spell| spell.school).collect();
        let names: Vec<String> = known.iter().map(|spell| spell.name()).collect();
        let ok = schools.len() == 2 && schools.contains(&School::Fire);
        h.check(ok && schools.contains(&School::Holy), format!("learnt {names:?}"));
        let books = h.bag.iter().filter(|(item, _)| matches!(item, Item::Book(_))).count();
        h.check(books == 0, "the books are used up");
        let active = h.lore.magic.chosen();
        h.check(active == known.last().copied(), "what was read last is active");
    });
    // Go back to the first spell.
    s.tap(KeyCode::Tab);
    s.tap(KeyCode::KeyE);
    s.wait(0.1);
    s.shot("4-spells");
    s.tap(KeyCode::Tab);
    s.once(|h| {
        let first = h.lore.magic.known.first().copied();
        h.check(h.lore.magic.chosen() == first, "chose the active spell");
        // The rest needs the one that was read last.
        h.keys.press(KeyCode::KeyR);
    });
    s.wait(0.1);
    s.once(|h| {
        h.keys.release(KeyCode::KeyR);
        h.director.force = Some(Event::Ambush);
        h.put(on_ground(-100.0, 2.0));
    });
    s.until(|h, t| {
        // Some of them don't bother with talking.
        h.controls.panel == Panel::Talk
            || h.npcs.iter().any(|n| n.1.foe.is_some() && n.1.side == Side::Bandit)
            || t > 14.0
    });
    s.once(|h| {
        // Never mind what they want.
        if let Some(i) = h.says(Choice::Refuse) {
            h.keys.press(DIGITS[i]);
        }
    });
    s.wait(0.1);
    s.once(|h| DIGITS.iter().for_each(|&d| h.keys.release(d)));
    // Keys do nothing until the conversation is over.
    s.until(|h, t| h.controls.panel == Panel::None || t > 5.0);
    s.wait(0.1);
    s.once(|h| {
        h.test.row = h.lore.magic.chosen().map_or(0, |spell| spell.school as usize);
    });
    s.tap(KeyCode::KeyR);
    s.once(|h| {
        let chosen = h.lore.magic.chosen().map(|spell| spell.school);
        h.check(chosen.is_some_and(|c| c as usize != h.test.row), "changed the spell");
    });
    // Whichever it was before, burn them.
    s.until(|h, t| {
        let fire = h.lore.magic.chosen().is_some_and(|spell| spell.school == School::Fire);
        if fire || t < 0.1 {
            h.keys.release(KeyCode::KeyR);
        } else {
            h.keys.press(KeyCode::KeyR);
        }
        fire || t > 2.0
    });
    let (mut shots, mut seen, mut before) = (0, false, None);
    s.until(move |h, t| {
        let here = h.at();
        let foe = h
            .npcs
            .iter()
            .filter(|n| n.1.side == Side::Bandit && !n.4.dead && npc::is_passing(n.1.group))
            .map(|n| (n.2.translation, n.3.now))
            .min_by(|a, b| a.0.distance(here).total_cmp(&b.0.distance(here)));
        h.player.single_mut().unwrap().4.now = 100.0;
        if let Some((at, health)) = foe {
            before = before.or(Some(health));
            seen |= before.is_some_and(|b| health < b - 20.0);
            h.aim(at + Vec3::Y * 0.2);
        }
        h.keys.release(KeyCode::KeyQ);
        if t > shots as f32 * 0.8 + 0.3 {
            h.keys.press(KeyCode::KeyQ);
            shots += 1;
            if shots == 1 {
                let path = h.test.dir.join("5-fire.png");
                h.commands
                    .spawn(h.test.screenshot())
                    .observe(save_to_disk(path))
                    .observe(not_black);
            }
        }
        let done = seen || foe.is_none() || t > 8.0;
        if done {
            h.keys.release(KeyCode::KeyQ);
            let power = h.lore.magic.power;
            h.check(seen, format!("fire burns, and {power:.0} power is left"));
        }
        done
    });
    // Shoot one of them as well.
    s.once(|h| {
        h.bag.add(Item::Bow, 1);
        h.bag.add(Item::Arrow, 20);
        h.bag.equipped = Some(Item::Bow);
        h.test.subject = h
            .npcs
            .iter()
            .find(|n| n.1.side == Side::Bandit && !n.4.dead && npc::is_passing(n.1.group))
            .map(|n| n.0);
        let foe = h.test.subject;
        h.check(foe.is_some(), "one is left to shoot at");
        if let Some((_, mut npc, _, mut health, _)) = foe.and_then(|e| h.npcs.get_mut(e).ok()) {
            npc::hold_still(&mut npc);
            npc.foe = None;
            health.now = health.max;
        }
        // They may be far away by now, and behind a tree.
        if let (Some(foe), Some(at)) = (foe, h.subject_at()) {
            let sides = (0..12).map(|i| Quat::from_rotation_y(i as f32 * PI / 6.0) * Vec3::X * 6.0);
            let stand = |side: Vec3| on_ground(at.x + side.x, at.z + side.z);
            let mut clear =
                sides.map(stand).filter(|p| h.blocker(*p + Vec3::Y * 1.5, at) == Some(foe));
            if let Some(feet) = clear.next() {
                h.put(feet);
            }
        }
    });
    let mut full = 0.0;
    s.until(move |h, t| {
        h.player.single_mut().unwrap().4.now = 100.0;
        let Some((at, health)) =
            h.test.subject.and_then(|e| h.npcs.get(e).ok()).map(|n| (n.2.translation, n.3.now))
        else {
            return true;
        };
        // They may still be burning when the arrow leaves.
        if h.bag.count(Item::Arrow) == 20 {
            full = health;
        }
        h.aim(at + Vec3::Y * 0.15);
        // Draw for a second, then let go.
        if t % 1.6 < 1.2 {
            h.mouse.press(MouseButton::Left);
        } else {
            h.mouse.release(MouseButton::Left);
        }
        if h.test.row != 99 && t > 1.0 {
            h.test.row = 99;
            let path = h.test.dir.join("5-bow.png");
            h.commands.spawn(h.test.screenshot()).observe(save_to_disk(path)).observe(not_black);
        }
        let hit = health < full - 8.0;
        if hit || t > 12.0 {
            h.mouse.release(MouseButton::Left);
            let left = h.bag.count(Item::Arrow);
            h.check(hit && left < 20, format!("hit with an arrow, {left} are left"));
        }
        hit || t > 12.0
    });
    // Now the king.
    s.once(|h| {
        for (_, mut npc, ..) in &mut h.npcs {
            if npc::is_passing(npc.group) {
                npc.foe = None;
                npc.calm = true;
                npc.mind = npc::Mind::Leave;
            }
        }
        h.story.met_elder = true;
    });
    s.look_into(
        world::keep() * Vec3::new(0.0, 0.6, 5.5),
        world::keep() * Vec3::new(0.0, 1.8, -6.0),
        "6-hall",
    );
    s.talk_to(Role::King);
    s.wait(0.2);
    s.shot("7-king");
    s.say(Choice::AskGuards);
    s.once(|h| {
        let friends = h.npcs.iter().filter(|n| n.1.side == Side::Friend).count();
        h.check(friends == 2, format!("{friends} guards come along"));
    });
    // Steal from someone who is looking.
    s.once(|h| h.put(on_floor(world::inn(0) * Vec3::new(-2.6, 0.2, 0.4))));
    s.wait(1.0);
    s.once(|h| {
        // The innkeeper keeps an eye on the counter.
        let inn = world::inn(0);
        let counter = h.lore.buildings.spot("inn", "counter", inn).translation;
        for (_, mut npc, at, _, mut body) in &mut h.npcs {
            if npc.role == Role::Innkeeper && at.translation.distance(counter) < 5.0 {
                npc.mind = npc::Mind::Stay;
                body.face(counter - at.translation);
            }
        }
        h.aim(counter);
    });
    s.wait(0.3);
    s.shot("8-counter");
    s.take("something off the counter", |h, _, at| {
        let counter = h.lore.buildings.spot("inn", "counter", world::inn(0)).translation;
        at.distance(counter) < 0.8
    });
    s.once(|h| {
        let crimes = h.story.crimes;
        h.check(crimes == 1, format!("the innkeeper saw it ({crimes} crimes)"));
    });
}

/// Walks into every kind of building the way people do: not quite in the
/// middle, and not quite straight, without correcting anything.
fn doors(s: &mut Script) {
    // How far the front wall is from the middle of each building.
    for (name, home, front) in [
        ("cottage1", world::cottage(1).1, 2.5),
        ("cottage2", world::cottage(0).1, 2.8),
        ("cottage3", world::cottage(2).1, 2.4),
        ("church", world::church(), 5.0),
        ("inn", world::inn(0), 3.6),
        ("inn2", world::inn(1), 3.6),
        ("keep", world::keep(), 8.5),
    ] {
        s.once(|h| h.test.count = 0);
        s.once(move |h| {
            let from = home * Vec3::new(0.0, 0.0, front + 3.5);
            h.put(on_ground(from.x, from.z));
            h.aim(home * Vec3::new(0.0, 1.2, front));
        });
        s.wait(0.6);
        s.shot(name);
        let tries = [
            (0.0, 0.0),
            (0.3, 0.0),
            (-0.45, 0.0),
            (0.0, 30.0),
            (0.3, 30.0),
            (-0.45, 30.0),
            (0.3, -30.0),
        ];
        for (aside, angle) in tries {
            let way = Quat::from_rotation_y(f32::to_radians(angle)) * Vec3::NEG_Z;
            let door = Vec3::new(aside, 0.0, front);
            s.once(move |h| {
                let from = home * (door - way * 2.4);
                h.put(on_ground(from.x, from.z));
                let (_, mut body, ..) = h.player.single_mut().unwrap();
                body.face(home.rotation * way);
            });
            s.until(move |h, t| {
                h.keys.press(KeyCode::KeyW);
                let at = home.rotation.inverse() * (h.at() - home.translation);
                let inside = at.z < front - 0.8;
                if inside {
                    h.test.count += 1;
                } else if t > 2.2 {
                    println!("  {name}: {aside} aside at {angle} degrees got stuck at {at:.2}");
                }
                inside || t > 2.2
            });
            s.once(|h| h.keys.release(KeyCode::KeyW));
        }
        s.once(move |h| {
            let ok = h.test.count;
            h.check(
                ok == tries.len() as u32,
                format!("{name}: in at once {ok} of {} times", tries.len()),
            );
        });
    }
}

/// Walks through different places and checks what can be heard.
fn sounds(s: &mut Script) {
    use crate::sound::Surface;
    for (name, x, z, way, surface) in [
        ("the road", -115.0, -2.5, Vec3::NEG_X, Some(Surface::Dirt)),
        ("the beach", -200.0, 2.0, Vec3::Z, Some(Surface::Sand)),
        ("the woods", -92.0, 36.0, Vec3::X, None),
    ] {
        s.once(move |h| {
            h.put(on_ground(x, z));
            h.test.steps_heard = h.lore.heard.own_steps;
            h.keys.press(KeyCode::KeyW);
        });
        s.until(move |h, t| {
            h.aim(h.at() + way * 5.0);
            t > 2.6
        });
        s.once(move |h| {
            h.keys.release(KeyCode::KeyW);
            let steps = h.lore.heard.own_steps - h.test.steps_heard;
            h.check((4..12).contains(&steps), format!("{steps} footsteps on {name}"));
            let ground = h.lore.heard.underfoot;
            h.check(surface.is_none() || ground == surface, format!("they sound like {ground:?}"));
            let [wind, rustle, birds, sea, _] = h.lore.heard.around;
            println!("  wind {wind:.2}, leaves {rustle:.2}, birds {birds:.2}, sea {sea:.2}");
            let ok = match name {
                "the beach" => sea > 0.35 && birds < 0.2,
                "the woods" => birds > 0.3 && rustle > 0.2 && sea < 0.15,
                _ => true,
            };
            h.check(ok, format!("{name} sounds like {name}"));
        });
    }
    // Stand among people who go about their day.
    s.once(|h| {
        let at = VILLAGE.center + world::COMMONS;
        h.put(on_ground(at.x + 3.5, at.y));
    });
    s.until(|h, t| (h.lore.heard.mutters > 0 && h.lore.heard.other_steps > 3) || t > 25.0);
    s.once(|h| {
        let (steps, mutters) = (h.lore.heard.other_steps, h.lore.heard.mutters);
        h.check(steps > 3 && mutters > 0, format!("heard {steps} steps and {mutters} mumbles"));
        h.test.steps_heard = mutters;
    });
    s.talk_to(Role::Elder);
    s.wait(0.2);
    s.once(|h| {
        let spoke = h.lore.heard.mutters > h.test.steps_heard;
        h.check(spoke, "the elder mumbles when spoken to");
    });
}

fn fight(s: &mut Script) {
    s.once(|h| {
        h.bag.add(Item::IronSword, 1);
        h.bag.equipped = Some(Item::IronSword);
        h.director.force = Some(Event::Ambush);
    });
    s.until(|h, t| {
        h.controls.panel == Panel::Talk
            || h.npcs.iter().any(|n| n.1.foe.is_some() && n.1.side == Side::Bandit)
            || t > 14.0
    });
    s.wait(0.2);
    s.shot("1-robbers");
    s.once(|h| {
        let bandits = h.npcs.iter().filter(|n| npc::is_passing(n.1.group)).count();
        h.check(bandits >= 2, format!("{bandits} robbers turned up"));
        if let Some(i) = h.says(Choice::Refuse) {
            h.keys.press(DIGITS[i]);
        }
    });
    s.wait(0.1);
    s.once(|h| DIGITS.iter().for_each(|&d| h.keys.release(d)));
    // Take some blows on the sword first.
    let (mut before, mut blocks, mut worst, mut most) = (100.0, 0, 0.0f32, 0.0f32);
    s.until(move |h, t| {
        let here = h.at();
        let foe = h
            .npcs
            .iter()
            .filter(|n| n.1.foe.is_some() && !n.4.dead && npc::is_passing(n.1.group))
            .map(|n| n.2.translation)
            .min_by(|a, b| a.distance(here).total_cmp(&b.distance(here)));
        if let Some(at) = foe {
            h.aim(at + Vec3::Y * 0.3);
        }
        h.mouse.press(MouseButton::Right);
        let health = h.player.single().unwrap().4.now;
        let heard = h.lore.heard.blocks;
        // Only frames with a single blow can be told apart.
        if heard == blocks + 1 {
            worst = worst.max(before - health);
        } else if heard == blocks {
            most = most.max(before - health);
        }
        if heard > blocks && blocks == 0 {
            let path = h.test.dir.join("2-block.png");
            h.commands.spawn(h.test.screenshot()).observe(save_to_disk(path)).observe(not_black);
        }
        blocks = heard;
        h.player.single_mut().unwrap().4.now = 100.0;
        before = 100.0;
        let done = blocks >= 4 || t > 20.0;
        if done {
            h.mouse.release(MouseButton::Right);
            h.check(blocks >= 4, format!("blocked {blocks} blows"));
            h.check(
                worst > 0.0 && worst < 7.0,
                format!("they took {worst:.1} at most, others {most:.1}"),
            );
        }
        done
    });
    let mut wounded = false;
    let mut pictured = false;
    s.until(move |h, t| {
        let here = h.at();
        let foe = h
            .npcs
            .iter()
            .filter(|n| n.1.side == Side::Bandit && !n.4.dead && npc::is_passing(n.1.group))
            .map(|n| n.2.translation)
            .min_by(|a, b| a.distance(here).total_cmp(&b.distance(here)));
        let mut health = h.player.single_mut().unwrap().4;
        wounded |= health.now < health.max;
        // Stay on our feet long enough to see it through.
        health.now = health.now.max(45.0);
        if let Some(at) = foe {
            h.aim(at + Vec3::Y * 0.3);
            h.mouse.press(MouseButton::Left);
            if at.distance(here) > 2.0 {
                h.keys.press(KeyCode::KeyW);
            } else {
                h.keys.release(KeyCode::KeyW);
            }
        }
        if t > 2.0 && !pictured {
            pictured = true;
            let path = h.test.dir.join("2-fight.png");
            h.commands.spawn(h.test.screenshot()).observe(save_to_disk(path)).observe(not_black);
        }
        let done = foe.is_none() || t > 25.0;
        if done {
            h.mouse.release(MouseButton::Left);
            h.keys.release_all();
            h.check(foe.is_none(), format!("beat the robbers in {t:.0} s"));
            h.check(wounded, "got hurt along the way");
        }
        done
    });
    s.wait(1.2);
    s.once(|h| {
        let here = h.at();
        let body = h
            .npcs
            .iter()
            .filter(|n| n.4.dead)
            .map(|n| n.2.translation)
            .min_by(|a, b| a.distance(here).total_cmp(&b.distance(here)));
        if let Some(at) = body {
            let side = (here - at).with_y(0.0).normalize_or(Vec3::X) * 1.6;
            h.put(on_ground(at.x + side.x, at.z + side.z));
            h.aim(at);
        }
    });
    s.wait(0.4);
    s.shot("3-body");
    s.until(|h, t| {
        let here = h.at();
        let body = h
            .loot
            .iter()
            .filter(|l| !l.2.0.is_empty())
            .map(|l| l.1.translation)
            .min_by(|a, b| a.distance(here).total_cmp(&b.distance(here)));
        if let Some(at) = body {
            h.aim(at);
        }
        t > 0.3
    });
    s.once(move |h| {
        h.keys.press(KeyCode::KeyE);
        h.test.elapsed = 0.0;
    });
    s.wait(0.1);
    s.once(|h| {
        h.keys.release(KeyCode::KeyE);
        let ok = h.controls.panel == Panel::Loot;
        h.check(ok, "a window shows what the body carries");
        let body = h.target.0.and_then(|body| h.loot.get(body).ok());
        let things: Vec<Item> = body.iter().flat_map(|b| b.2.0.iter().map(|t| t.0)).collect();
        let armed = things.iter().any(|item| item.weapon().is_some());
        let worn = |slot| things.iter().any(|item| item.armor().is_some_and(|a| a.0 == slot));
        let dressed = [Slot::Clothes, Slot::Body, Slot::Feet].into_iter().all(worn);
        h.check(armed && dressed, format!("everything they had is there: {things:?}"));
    });
    s.wait(0.2);
    s.shot("3-pockets");
    s.tap(KeyCode::KeyF);
    s.once(|h| {
        let ok = h.controls.panel == Panel::None;
        h.check(ok, "it closes when nothing is left");
        let coins = h.bag.count(Item::Coin);
        h.check(coins > 10, format!("searched a body and have {coins} coins"));
    });
    s.wait(0.4);
    s.shot("3-stripped");
    // Put on what they wore.
    s.once(|h| {
        for (item, _) in on_tab(&h.bag, Panel::Wears) {
            h.bag.wear(item);
        }
        let worn = h.bag.worn.len();
        h.check(worn >= 3, format!("wearing {worn} things of theirs"));
    });
    s.tap(KeyCode::KeyV);
    s.wait(0.5);
    s.shot("3-dressed");
    s.tap(KeyCode::KeyV);
    s.once(|h| {
        // Now lose a fight: death ends the game, and a new one is different.
        h.player.single_mut().unwrap().4.now = 1.0;
        h.director.force = Some(Event::Chase);
    });
    s.until(|h, t| {
        // Let the hunters turn on us, and don't fight back.
        let Ok(me) = h.player_id.single() else { return true };
        for (_, mut npc, _, _, body) in &mut h.npcs {
            if npc.side == Side::Bandit && npc::is_passing(npc.group) && !body.dead {
                npc.foe = Some(me);
            }
        }
        *h.screen.get() == Screen::Dead || t > 20.0
    });
    s.once(|h| {
        let ok = *h.screen.get() == Screen::Dead;
        h.check(ok, "died");
    });
    s.wait(1.5);
    s.shot("4-dead");
    s.tap(KeyCode::Enter);
    s.wait(1.0);
    s.once(|h| {
        let ok = *h.screen.get() == Screen::Menu && h.story.journal.is_empty();
        h.check(ok, "back at the start with a clean slate");
        let people = h.npcs.iter().count();
        h.check((180..260).contains(&people), format!("{people} people in the new world"));
    });
}

fn main_story(s: &mut Script) {
    s.talk_to(Role::Elder);
    s.say(Choice::Plot);
    s.say(Choice::AcceptPlot);
    s.say(Choice::Bye);
    s.once(|h| h.put(world::ruin_inside(0.0, 9.0)));
    s.until(|h, t| {
        h.aim(RUIN.ground() + Vec3::Y * 1.2);
        t > 0.7
    });
    s.shot("1-ruin");
    s.talk_to(Role::RunawayLeader);
    s.say(Choice::AskCamp);
    s.say(Choice::Gift(Item::Bread));
    s.say(Choice::Gift(Item::Bread));
    s.say(Choice::AskCamp);
    s.wait(0.2);
    s.shot("2-runaways");
    s.say(Choice::Bye);
    s.once(|h| {
        let ok = h.story.secret_known;
        h.check(ok, "learned the chief's secret");
        h.put(on_ground(-82.0, 48.0));
    });
    s.until(|h, t| {
        h.aim(CAMP.ground() + Vec3::Y * 1.2);
        t > 1.5
    });
    s.shot("3-camp");
    s.once(|h| {
        let ok = h.npcs.iter().all(|n| n.1.foe.is_none());
        h.check(ok, "the camp lets a stranger walk in");
    });
    s.talk_to(Role::Chief);
    s.wait(0.2);
    s.shot("4-chief");
    s.say(Choice::UseSecret);
    s.once(|h| {
        let ok = h.bag.count(h.story.relic) == 1;
        h.check(ok, "got the relic without a fight");
    });
    s.talk_to(Role::Elder);
    s.say(Choice::ReturnRelic);
    s.wait(0.2);
    s.shot("5-ending");
    s.once(|h| {
        let ending = h.story.ending.clone();
        h.check(ending.is_some(), format!("ending: {}", ending.as_deref().unwrap_or("none")));
    });
    s.say(Choice::Bye);
}

/// The places in the woods, and those who live there.
fn wilds(s: &mut Script) {
    s.once(|h| {
        for kind in Kind::WOODS.into_iter().chain(Kind::ISLAND) {
            let count = h.lore.places.all.iter().filter(|p| p.kind == kind).count();
            h.check(count > 0, format!("{kind:?}: {count} in this world"));
        }
        h.bag.add(Item::IronSword, 1);
        h.bag.equipped = Some(Item::IronSword);
        // `faith` has the ones that don't want to talk.
        let faithful = |n: &Npc| matches!(n.role, Role::Prophet | Role::Cultist);
        h.npcs.iter_mut().filter(|n| faithful(&n.1)).for_each(|mut n| n.1.calm = true);
    });
    let find = |h: &Hands, kind: Kind| {
        let place = h.lore.places.all.iter().find(|p| p.kind == kind);
        place.map(|p| (p.at, p.group)).unwrap_or_default()
    };
    for (kind, far, name) in [
        (Kind::Hermit, 7.5, "1-hermit"),
        (Kind::Cult, 9.0, "2-cult"),
        (Kind::Bandits, 14.5, "4-bandits"),
        (Kind::Graves, 14.5, "5-graves"),
    ] {
        let mut spot = None;
        s.until(move |h, t| {
            let (at, _) = find(h, kind);
            let from = *spot.get_or_insert_with(|| {
                let p = at + Vec3::new(-far, 0.0, 0.0);
                on_ground(p.x, p.z)
            });
            if t < 0.1 {
                h.put(from);
            }
            h.player.single_mut().unwrap().4.now = 100.0;
            h.aim(at + Vec3::Y * 0.7);
            // Look past the trees that happen to be in the way.
            if t > 0.3 && t < 1.2 && h.blocker(from + Vec3::Y * 0.9, at).is_some() {
                let p = at + Quat::from_rotation_y(t * 5.0) * Vec3::X * far;
                spot = Some(on_ground(p.x, p.z));
                h.put(spot.unwrap());
            }
            t > 2.2
        });
        s.shot(name);
        if kind != Kind::Cult {
            continue;
        }
        // Bring what they ask for, and take the book.
        s.once(move |h| {
            let (_, group) = find(h, Kind::Cult);
            let cult = h.story.cults.iter().find(|c| c.group == group).unwrap().clone();
            println!("  {}: {}", cult.name, cult.creed);
            println!("  their book: {} ({})", cult.book.name(), cult.book.about());
            h.bag.add(cult.offering.0, cult.offering.1);
            // The same one as in the picture.
            let others: Vec<Entity> = h
                .npcs
                .iter()
                .filter(|n| n.1.role == Role::Prophet && n.1.group != group)
                .map(|n| n.0)
                .collect();
            others.into_iter().for_each(|e| h.commands.entity(e).despawn());
        });
        s.wait(0.1);
        s.talk_to(Role::Prophet);
        s.say(Choice::Creed);
        s.say(Choice::AskBook);
        s.wait(0.2);
        s.shot("3-prophet");
        s.say(Choice::Offering);
        s.say(Choice::Bye);
        s.take("book on the altar", move |h, item, at| {
            let (place, _) = find(h, Kind::Cult);
            matches!(item, Item::Book(_)) && at.distance(place) < 6.0
        });
        s.once(|h| {
            let calm = h.npcs.iter().all(|n| n.1.role != Role::Cultist || n.1.foe.is_none());
            h.check(calm, "they don't mind");
        });
    }
    // The dead are slow, but they come.
    s.until(move |h, t| {
        let (at, group) = find(h, Kind::Graves);
        if t < 0.1 {
            h.put(on_ground(at.x, at.z));
        }
        h.player.single_mut().unwrap().4.now = 100.0;
        let here = h.at();
        let dead = h
            .npcs
            .iter()
            .filter(|n| n.1.group == group && !n.4.dead)
            .map(|n| n.2.translation)
            .min_by(|a, b| a.distance(here).total_cmp(&b.distance(here)));
        if let Some(at) = dead {
            h.aim(at + Vec3::Y * 0.3);
            h.mouse.press(MouseButton::Left);
            if at.distance(here) > 1.9 {
                h.keys.press(KeyCode::KeyW);
            } else {
                h.keys.release(KeyCode::KeyW);
            }
        }
        if t > 0.8 && h.test.row == 0 {
            h.test.row = 1;
            let path = h.test.dir.join("6-dead.png");
            h.commands.spawn(h.test.screenshot()).observe(save_to_disk(path)).observe(not_black);
        }
        let done = dead.is_none() || t > 40.0;
        if done {
            h.mouse.release(MouseButton::Left);
            h.keys.release_all();
            h.check(dead.is_none(), format!("laid the dead to rest in {t:.0} s"));
        }
        done
    });
    // And they leave a chest behind.
    s.until(move |h, t| {
        let (at, _) = find(h, Kind::Graves);
        let chest = h
            .loot
            .iter()
            .find(|l| l.3.as_str() == "Dead Man's Chest" && l.1.translation.distance(at) < 9.0);
        let Some((_, chest, loot, _)) = chest else {
            h.check(false, "there is a chest");
            return true;
        };
        let (chest, things) = (*chest, loot.0.clone());
        if t < 0.1 {
            let names: Vec<String> = things.iter().map(|(item, _)| item.name()).collect();
            println!("  in the chest: {names:?}");
            h.put(on_floor(chest * Vec3::new(0.0, 0.0, 1.5)));
        }
        h.aim(chest.translation + Vec3::Y * 0.3);
        t > 0.6
    });
    let inside = |h: &Hands| {
        let chest = h.target.0.and_then(|e| h.loot.get(e).ok());
        chest.map_or(0, |chest| chest.2.0.len())
    };
    s.once(move |h| h.test.count = inside(h) as u32);
    s.tap(KeyCode::KeyE);
    s.tap(KeyCode::KeyS);
    s.wait(0.2);
    s.shot("7-chest");
    s.tap(KeyCode::KeyE);
    s.once(move |h| {
        let left = inside(h) as u32;
        let ok = h.controls.panel == Panel::Loot && left + 1 == h.test.count;
        h.check(ok, format!("took one of {} things out of the chest", h.test.count));
    });
    s.tap(KeyCode::Tab);
    s.once(move |h| {
        let ok = h.controls.panel == Panel::None && inside(h) as u32 + 1 == h.test.count;
        h.check(ok, "left the rest in there");
    });
    s.tap(KeyCode::KeyE);
    s.tap(KeyCode::KeyF);
    s.once(move |h| {
        let ok = h.controls.panel == Panel::None && inside(h) == 0;
        h.check(ok, "came back for the rest");
    });
    s.wait(1.2);
    s.once(move |h| {
        // Nobody is left there, so something new turns up. In five minutes.
        let (at, group) = find(h, Kind::Graves);
        h.test.row = group as usize;
        let places = &mut h.lore.places.all;
        h.test.count = places.len() as u32;
        let i = places.iter().position(|p| p.group == group).unwrap();
        let quiet = places[i].quiet;
        let others = places.iter().filter(|p| p.quiet.is_some()).count();
        places[i].quiet = quiet.map(|_| 1.0);
        let ok = quiet.is_some_and(|t| (290.0..=300.0).contains(&t)) && others == 1;
        h.check(ok, format!("only this place is destroyed, for {quiet:?} more seconds"));
        let ends = [terrain::START, Vec2::new(96.0, 10.0)];
        let away = if at.xz().distance(ends[0]) > 100.0 { ends[0] } else { ends[1] };
        h.put(on_ground(away.x, away.y));
    });
    let gone = |h: &Hands| {
        let old = h.lore.places.all.iter().any(|p| p.group as usize == h.test.row);
        !old && !h.npcs.iter().any(|n| n.1.group as usize == h.test.row)
    };
    s.until(move |h, t| gone(h) || t > 25.0);
    s.once(move |h| {
        let gone = gone(h);
        h.check(gone, "the graves are gone after a while");
        let now = h.lore.places.all.len() as u32;
        h.check(now == h.test.count, format!("something else turned up ({now} places)"));
    });
}

/// Healing, and people in the woods who don't want to talk about their beliefs.
fn faith(s: &mut Script) {
    s.once(|h| {
        let waits = h.director.countdown;
        h.check(waits > 1e8, "nothing else is going to happen");
    });
    s.talk_to(Role::Priest);
    s.say(Choice::AskHeal);
    s.wait(0.2);
    s.shot("1-priest");
    s.say(Choice::Bye);
    s.once(|h| {
        let heal = h.lore.magic.chosen().is_some_and(|spell| spell.school == School::Heal);
        h.check(heal, "the priest taught us to heal");
        h.player.single_mut().unwrap().4.now = 40.0;
    });
    s.wait(0.2);
    s.once(|h| h.keys.press(KeyCode::KeyQ));
    s.wait(0.1);
    s.once(|h| {
        h.keys.release(KeyCode::KeyQ);
        let now = h.player.single().unwrap().4.now;
        h.check(now > 60.0, format!("healed from 40 to {now:.0}"));
        h.player.single_mut().unwrap().4.now = 100.0;
        h.bag.add(Item::Longsword, 1);
        h.bag.equipped = Some(Item::Longsword);
        // Those of the first faith don't want to listen.
        let place = h.lore.places.all.iter().find(|p| p.kind == Kind::Cult).unwrap();
        let (at, group) = (place.at, place.group);
        h.test.row = group as usize;
        h.npcs.iter_mut().filter(|n| n.1.group == group).for_each(|mut n| n.1.calm = false);
        h.put(on_ground(at.x - 9.0, at.z));
    });
    let mut hits = 0;
    let mut last = 100.0;
    s.until(move |h, t| {
        let group = h.test.row as u32;
        let at = h.lore.places.all.iter().find(|p| p.group == group).unwrap().at;
        h.aim(at + Vec3::Y);
        let now = h.player.single().unwrap().4.now;
        hits += (now < last - 3.0) as u32;
        last = now.max(60.0);
        h.player.single_mut().unwrap().4.now = last;
        let casting = h.npcs.iter().any(|n| n.1.group == group && n.4.gesture > 0.35);
        if h.test.count == 0 && casting {
            h.test.count = 1;
            let path = h.test.dir.join("2-spells.png");
            h.commands.spawn(h.test.screenshot()).observe(save_to_disk(path)).observe(not_black);
        }
        let done = t > 9.0;
        if done {
            h.check(hits > 0, format!("their magic hit us {hits} times from afar"));
            let hurt = h.npcs.iter().filter(|n| n.1.group == group && n.3.now < n.3.max).count();
            h.check(hurt == 0, "they don't hit each other");
        }
        done
    });
    s.until(|h, t| {
        h.player.single_mut().unwrap().4.now = 100.0;
        let here = h.at();
        let foe = h
            .npcs
            .iter()
            .filter(|n| n.1.group as usize == h.test.row && !n.4.dead)
            .map(|n| n.2.translation)
            .min_by(|a, b| a.distance(here).total_cmp(&b.distance(here)));
        if let Some(at) = foe {
            h.aim(at + Vec3::Y * 0.3);
            h.mouse.press(MouseButton::Left);
            h.keys.press(KeyCode::KeyW);
        }
        let done = foe.is_none() || t > 30.0;
        if done {
            h.mouse.release(MouseButton::Left);
            h.keys.release_all();
            h.check(foe.is_none(), format!("beat them in {t:.0} s"));
        }
        done
    });
    s.wait(1.5);
    s.once(|h| {
        let group = h.test.row as u32;
        let quiet = h.lore.places.all.iter().any(|p| p.group == group && p.quiet.is_some());
        h.check(quiet, "nobody is left to pray");
        let free = h.story.may_take(world::Owned::Place(group));
        h.check(free, "their book belongs to nobody now");
    });
    s.shot("3-silence");
    s.wait(0.6);
}

/// Pictures of weapons in use, and of people who dress in their own way.
fn looks(s: &mut Script) {
    let weapons = [
        (Item::Longsword, ["1-longsword", "1-longsword-behind"]),
        (Item::MorningStar, ["2-morningstar", "2-morningstar-behind"]),
        (Item::Spear, ["3-spear", "3-spear-behind"]),
        (Item::Bow, ["4-bow", "4-bow-behind"]),
        (Item::Crossbow, ["5-crossbow", "5-crossbow-behind"]),
    ];
    s.once(|h| {
        h.bag.add(Item::Arrow, 9);
        h.bag.add(Item::Quarrel, 9);
        h.put(on_ground(-126.0, -1.0));
        h.aim(on_ground(-150.0, 4.0) + Vec3::Y);
    });
    for (item, names) in weapons {
        s.once(move |h| {
            h.bag.add(item, 1);
            h.bag.equipped = Some(item);
        });
        s.wait(0.4);
        for (i, name) in names.into_iter().enumerate() {
            let shoots = item.weapon().is_some_and(|w| w.style.ammo().is_some());
            let button = MouseButton::Left;
            s.once(move |h| {
                h.test.count = h.bag.count(Item::Arrow) + h.bag.count(Item::Quarrel);
                h.mouse.press(button);
            });
            if item == Item::Bow && i == 0 {
                s.wait(0.35);
                s.shot("4-bow-half");
            }
            s.wait(if shoots { 0.9 } else { 0.25 + 0.12 * i as f32 });
            s.shot(name);
            s.once(move |h| {
                let left = h.bag.count(Item::Arrow) + h.bag.count(Item::Quarrel);
                h.check(left == h.test.count, "nothing is shot while the button is held");
                h.mouse.release(button);
            });
            s.wait(0.1);
            s.once(move |h| {
                let left = h.bag.count(Item::Arrow) + h.bag.count(Item::Quarrel);
                let shot = h.test.count - left;
                h.check(shot == shoots as u32, format!("{} shot {shot}", item.name()));
            });
            s.wait(if item == Item::Crossbow { 1.6 } else { 0.9 });
            s.tap(KeyCode::KeyV);
            s.wait(0.4);
        }
    }
    for (role, name) in [
        (Role::Noble, "6-noble"),
        (Role::Magician, "7-magician"),
        (Role::Builder, "8-builder"),
        (Role::Zombie, "9-zombie"),
    ] {
        if role != Role::Zombie {
            s.talk_to(role);
            s.say(if role == Role::Magician { Choice::Wares } else { Choice::Life });
        } else {
            s.once(|h| {
                let at = h.find(Role::Zombie).map_or(Vec3::ZERO, |z| z.1);
                h.put(on_ground(at.x + 5.0, at.z));
            });
            s.until(|h, t| {
                h.player.single_mut().unwrap().4.now = 100.0;
                let at = h.find(Role::Zombie).map_or(Vec3::ZERO, |z| z.1);
                h.aim(at);
                t > 0.8
            });
        }
        s.shot(name);
        s.tap(KeyCode::Escape);
        s.tap(KeyCode::Escape);
        s.once(|h| h.controls.captured = true);
    }
    // Clothes on the ground, side by side.
    s.once(|h| *h.bag = Inventory::default());
    s.tap(KeyCode::Tab);
    s.once(|h| h.controls.panel = Panel::Wears);
    for (i, cut) in Cut::ALL.into_iter().enumerate() {
        s.once(move |h| {
            h.bag.add(Item::Clothes(Garment::new(cut, CLOTHS[i % CLOTHS.len()])), 1);
            h.put(on_ground(40.0 + i as f32 * 0.8, 10.0));
            h.aim(on_ground(40.0 + i as f32 * 0.8, 5.0));
        });
        s.wait(0.1);
        s.tap(KeyCode::KeyX);
    }
    s.tap(KeyCode::Tab);
    s.once(|h| {
        let lying = h.pickups.iter().filter(|p| matches!(p.2.0, Item::Clothes(_))).count();
        h.check(lying == 6 && h.bag.iter().count() == 0, format!("dropped {lying} clothes"));
    });
    s.look_into(on_ground(42.0, 11.6), on_ground(42.0, 8.9), "10-clothes");
    s.wait(0.6);
}

/// Faces from close by, and every blow in slow motion.
fn moves(s: &mut Script) {
    for (role, name) in [
        (Role::Smith, "1-smith"),
        (Role::Priest, "1-priest"),
        (Role::Villager, "1-villager"),
        (Role::Elder, "1-elder"),
        (Role::Merchant, "1-merchant"),
    ] {
        s.stand_before(role, 1.0, 0.62);
        s.shot(name);
    }
    s.stand_before(Role::Guard, 2.3, 0.0);
    let moments = [
        ["2-slash-a", "2-slash-b", "2-slash-c"],
        ["3-backhand-a", "3-backhand-b", "3-backhand-c"],
        ["4-chop-a", "4-chop-b", "4-chop-c"],
    ];
    for names in moments {
        s.once(|h| {
            let guard = h.test.subject.unwrap();
            h.npcs.get_mut(guard).unwrap().4.attack(3.0);
        });
        // While it is raised, as it hits, and afterwards.
        for (name, wait) in names.into_iter().zip([0.6, 0.65, 0.5]) {
            s.until(move |h, t| {
                let (here, at) = (h.at(), h.subject_at().unwrap());
                h.npcs.get_mut(h.test.subject.unwrap()).unwrap().4.face(here - at);
                t > wait
            });
            s.shot(name);
        }
        s.wait(1.6);
    }
    s.until(|h, t| {
        let (here, at) = (h.at(), h.subject_at().unwrap());
        let mut guard = h.npcs.get_mut(h.test.subject.unwrap()).unwrap().4;
        guard.face(here - at);
        guard.blocking = true;
        t > 0.8
    });
    s.shot("4-block");
    s.once(|h| h.npcs.get_mut(h.test.subject.unwrap()).unwrap().4.blocking = false);
    // Drawing a bow, from the side. A guard who isn't an `Npc` does nothing else.
    s.once(|h| {
        let (here, at) = (h.at(), h.subject_at().unwrap());
        let guard = h.test.subject.unwrap();
        h.npcs.get_mut(guard).unwrap().4.face((here - at).cross(Vec3::Y));
        h.commands.entity(guard).insert(Held(Some(Item::Bow))).remove::<Npc>();
    });
    for (draw, name) in
        [(0.05, "4-draw-a"), (0.5, "4-draw-b"), (1.0, "4-draw-c"), (0.0, "4-draw-d")]
    {
        s.once(move |h| {
            let mut guard = h.commands.entity(h.test.subject.unwrap());
            guard.entry::<Character>().and_modify(move |mut body| body.draw = draw);
        });
        s.wait(0.7);
        s.shot(name);
    }
    // The same through the player's own eyes.
    s.once(|h| {
        h.bag.add(Item::IronSword, 1);
        h.bag.add(Item::Longsword, 1);
        h.bag.equipped = Some(Item::IronSword);
        h.put(on_ground(-126.0, -1.0));
        h.aim(on_ground(-150.0, 4.0) + Vec3::Y);
    });
    s.wait(0.6);
    s.shot("5-ready");
    let mine = [
        (Some(Item::IronSword), ["5-first-a", "5-first-b", "5-first-c"]),
        (Some(Item::IronSword), ["5-second-a", "5-second-b", "5-second-c"]),
        (Some(Item::Longsword), ["6-great-a", "6-great-b", "6-great-c"]),
        (None, ["7-fists-a", "7-fists-b", "7-fists-c"]),
    ];
    for (item, names) in mine {
        s.once(move |h| h.bag.equipped = item);
        s.wait(0.4);
        s.once(move |h| {
            let mut me = h.player.single_mut().unwrap().1;
            let before = me.blow();
            me.attack(3.0);
            let after = me.blow();
            h.check(before != after, format!("blow {after} is not the same as the last"));
        });
        for (name, wait) in names.into_iter().zip([0.8, 0.5, 0.35]) {
            s.wait(wait);
            s.shot(name);
        }
        s.wait(1.8);
    }
    // Stopping blows, from the inside and from behind.
    for (item, names) in [
        (None, ["9-block-fists", "9-block-fists-behind"]),
        (Some(Item::IronSword), ["9-block-sword", "9-block-sword-behind"]),
        (Some(Item::Longsword), ["9-block-great", "9-block-great-behind"]),
        (Some(Item::Spear), ["9-block-spear", "9-block-spear-behind"]),
    ] {
        s.once(move |h| {
            h.bag.add(Item::Spear, 1);
            h.bag.equipped = item;
            h.mouse.press(MouseButton::Right);
        });
        for name in names {
            s.wait(0.6);
            s.once(move |h| {
                let up = h.player.single().unwrap().1.stops();
                h.check(up > 0.0, format!("{item:?} stops {:.0}%", up * 100.0));
            });
            s.shot(name);
            s.tap(KeyCode::KeyV);
        }
        s.once(|h| h.mouse.release(MouseButton::Right));
        s.wait(0.4);
        s.once(|h| {
            let down = h.player.single().unwrap().1.stops() == 0.0;
            h.check(down, "and nothing once it is lowered");
        });
    }
    s.once(|h| h.bag.equipped = None);
    s.tap(KeyCode::KeyV);
    s.once(|h| h.keys.press(KeyCode::KeyW));
    s.wait(1.0);
    s.shot("8-walking");
    s.once(|h| h.keys.press(KeyCode::ShiftLeft));
    s.wait(1.0);
    s.shot("8-running");
    s.once(|h| h.keys.release_all());
}

/// Making a living: a field, a fire, the anvil and a night's sleep.
fn craft(s: &mut Script) {
    let field = Vec2::new(40.0, 10.0);
    s.once(move |h| {
        h.bag.add(Item::Hoe, 1);
        h.bag.add(Item::Seeds(Crop::Wheat), 2);
        h.bag.add(Item::Seeds(Crop::Cabbage), 1);
        h.bag.equipped = Some(Item::Hoe);
        h.put(on_ground(field.x, field.y));
    });
    s.wait(0.5);
    for i in 0..3 {
        let place = field + Vec2::new(i as f32 * 1.6, 0.0);
        s.once(move |h| h.put(on_ground(place.x, place.y)));
        s.until(move |h, t| {
            h.aim(on_ground(place.x, place.y - 1.6));
            if t > 0.3 {
                h.mouse.press(MouseButton::Left);
            }
            let done = h.lore.plots.iter().count() > i || t > 3.0;
            if done {
                h.mouse.release(MouseButton::Left);
            }
            done
        });
        s.wait(0.7);
        s.press_e_at(move |h| {
            let near = |t: &Transform| t.translation.xz().distance(place);
            let plots = h.lore.plots.iter().filter(|p| p.1.crop.is_none());
            plots
                .map(|p| *p.0)
                .min_by(|a, b| near(a).total_cmp(&near(b)))
                .map_or(Vec3::ZERO, |t| t.translation)
        });
    }
    s.once(|h| {
        let (all, sown) = (
            h.lore.plots.iter().count(),
            h.lore.plots.iter().filter(|p| p.1.crop.is_some()).count(),
        );
        h.check(all == 3 && sown == 3, format!("tilled {all} beds and sowed {sown}"));
        h.lore.plots.iter_mut().for_each(|mut p| p.1.growth = 0.55);
    });
    let from = field + Vec2::new(1.6, 1.8);
    let look = move |s: &mut Script, name| {
        let to = on_ground(field.x + 1.6, field.y - 1.8);
        s.look_into(on_ground(from.x, from.y), to, name);
    };
    look(s, "1-green");
    s.once(|h| h.lore.plots.iter_mut().for_each(|mut p| p.1.growth = 0.999));
    s.wait(1.5);
    look(s, "2-ripe");
    s.press_e_at(|h| {
        let here = h.at();
        let near = |t: &Transform| t.translation.distance(here);
        let plots = h.lore.plots.iter().map(|p| *p.0);
        plots.min_by(|a, b| near(a).total_cmp(&near(b))).map_or(Vec3::ZERO, |t| t.translation)
    });
    s.once(|h| {
        let count: u32 = Crop::ALL.iter().map(|&c| h.bag.count(Item::Produce(c))).sum();
        h.check(count >= 2, format!("harvested {count}"));
        // A fire of one's own, to bake at.
        h.bag.add(Item::Wood, 4);
        h.bag.add(Item::Produce(Crop::Wheat), 2);
        h.put(on_ground(14.0, 8.0));
        h.aim(on_ground(10.0, 8.0));
    });
    s.wait(1.0);
    s.make(Item::Campfire);
    s.wait(0.5);
    s.shot("3-campfire");
    s.once(|h| h.test.count = h.bag.count(Item::Bread));
    s.make(Item::Bread);
    s.once(|h| {
        let baked = h.bag.count(Item::Bread) - h.test.count;
        h.check(baked == 2, format!("baked {baked} bread at the fire"));
        let here = h.at();
        let near = |t: &GlobalTransform| t.translation().distance(here) < 5.0;
        for (_, mut fire) in h.lore.fires.iter_mut().filter(|f| near(f.0)) {
            fire.fuel = 0.1;
        }
    });
    s.wait(0.6);
    s.press_e_at(|h| {
        let here = h.at();
        let fires = h.lore.fires.iter().map(|f| f.0.translation());
        fires.min_by(|a, b| a.distance(here).total_cmp(&b.distance(here))).unwrap()
    });
    s.once(|h| {
        let here = h.at();
        let lit =
            h.lore.fires.iter().any(|f| f.0.translation().distance(here) < 5.0 && f.1.fuel > 60.0);
        h.check(lit, "lit it again with wood");
        // Someone who knows the trade makes better things.
        h.lore.trades.practise(Trade::Smithing, 100.0);
        h.bag.add(Item::IronIngot, 3);
        h.bag.add(Item::Wood, 1);
    });
    let find = |h: &Hands, wanted: Use, near: Vec3| {
        let all = h.lore.uses.iter().filter(|u| *u.2 == wanted).map(|u| (u.0, *u.1));
        let far = |t: &GlobalTransform| t.translation().distance(near);
        all.min_by(|a, b| far(&a.1).total_cmp(&far(&b.1))).unwrap()
    };
    // Stands where nothing and nobody is in between.
    let reach = move |s: &mut Script, wanted: Use, home: Transform| {
        s.once(move |h| h.put(on_floor(home * Vec3::new(0.0, 0.0, 6.5))));
        s.wait(0.5);
        s.until(move |h, t| {
            let (thing, at) = find(h, wanted, home.translation);
            let at = at.translation();
            let spots = (0..48).map(|i| {
                let far = [1.3, 1.6, 1.0][i / 16];
                at + Quat::from_rotation_y(i as f32 * PI / 8.0) * Vec3::X * far
            });
            let clear = spots.map(|p| p.with_y(home.translation.y + 1.05)).find(|p| {
                let inside = (home.rotation.inverse() * (*p - home.translation)).abs();
                inside.z < 3.3 && inside.x < 6.0 && h.room(*p, at, thing)
            });
            if let Some(spot) = clear {
                h.put(spot - Vec3::Y * 0.9);
            } else if t > 5.0 {
                h.check(false, format!("there is room to use the {wanted:?}"));
            }
            clear.is_some() || t > 5.0
        });
        s.press_e_at(move |h| find(h, wanted, home.translation).1.translation());
    };
    reach(s, Use::Anvil, world::smithy());
    s.wait(0.2);
    s.once(|h| {
        let ok = h.controls.panel == Panel::Craft;
        h.check(ok, "the anvil shows what can be made");
    });
    s.shot("4-anvil");
    s.tap(KeyCode::Tab);
    s.make(Item::IronSword);
    s.once(|h| {
        let made = h
            .bag
            .iter()
            .find(|(item, _)| matches!(item, Item::Unique(_)) && item.plain() == Item::IronSword);
        let name = made.map(|(item, _)| format!("{}: {}", item.name(), item.about()));
        h.check(name.is_some(), format!("a master forged {}", name.unwrap_or_default()));
    });
    // A chair and a bed, at the inn.
    let inn = world::inn(0);
    reach(s, Use::Seat, inn);
    s.wait(0.4);
    s.once(|h| {
        let ok = h.player.single().unwrap().1.seated;
        h.check(ok, "sitting on a bench");
    });
    s.tap(KeyCode::KeyV);
    s.wait(0.4);
    s.shot("5-seated");
    s.tap(KeyCode::KeyV);
    s.tap(KeyCode::KeyW);
    s.wait(0.3);
    s.once(move |h| {
        let ok = !h.player.single().unwrap().1.seated;
        h.check(ok, "got up again");
        h.player.single_mut().unwrap().4.now = 30.0;
        h.bag.add(Item::Coin, 10);
        h.test.count = h.bag.count(Item::Coin);
    });
    reach(s, Use::Bed, inn);
    s.wait(1.3);
    s.once(|h| {
        let path = h.test.dir.join("6-asleep.png");
        h.commands.spawn(h.test.screenshot()).observe(save_to_disk(path));
    });
    s.wait(2.5);
    s.once(|h| {
        let health = h.player.single().unwrap().4.now;
        let paid = h.test.count - h.bag.count(Item::Coin);
        h.check(health > 99.0 && paid == 5, format!("slept well for {paid} coins"));
    });
    s.shot("7-awake");
}

fn events(s: &mut Script) {
    // The rest go on in peace, so only one bandit fight can interfere.
    for (event, choice, name) in [
        (Event::Traveller, Choice::Life, "1-traveller"),
        (Event::Peddler, Choice::Wares, "2-peddler"),
        (Event::Magician, Choice::Wares, "2-magician"),
        (Event::Duelist, Choice::Bye, "3-duelist"),
    ] {
        s.once(move |h| h.director.force = Some(event));
        s.until(|h, t| h.controls.panel == Panel::Talk || t > 16.0);
        s.wait(0.6);
        s.once(|h| {
            let speaker = h.talk.0.as_ref().map(|t| t.npc);
            if let Some(at) = speaker.and_then(|e| h.npcs.get(e).ok()).map(|n| n.2.translation) {
                h.aim(at + Vec3::Y * 0.45);
            }
        });
        s.wait(0.2);
        s.shot(name);
        s.once(move |h| {
            let ok = h.controls.panel == Panel::Talk;
            h.check(ok, format!("{event:?} came up to talk"));
        });
        s.say(choice);
        s.tap(KeyCode::Escape);
        s.tap(KeyCode::Escape);
        s.once(|h| h.controls.captured = true);
    }
    s.once(|h| h.director.force = Some(Event::Wounded));
    s.wait(0.5);
    s.once(|h| {
        let found = h.npcs.iter().find(|n| matches!(n.1.role, Role::Wounded { .. })).map(|n| n.0);
        h.check(found.is_some(), "someone is lying hurt nearby");
        if let Some(entity) = found {
            h.npcs.get_mut(entity).unwrap().1.role = Role::Wounded { bait: false };
        }
        h.bag.add(Item::Bandage, 1);
    });
    s.talk_to(Role::Wounded { bait: false });
    s.say(Choice::Tend);
    s.once(|h| {
        h.talk
            .0
            .as_ref()
            .map(|t| t.npc)
            .into_iter()
            .for_each(|e| h.npcs.get_mut(e).unwrap().1.opinion = 100)
    });
    s.say(Choice::Invite);
    s.wait(0.2);
    s.once(|h| {
        let friends = h.npcs.iter().filter(|n| n.1.side == Side::Friend).count();
        h.check(friends == 1, "made a friend");
        h.put(on_ground(-116.0, 4.0));
    });
    s.wait(3.0);
    s.once(|h| {
        let here = h.at();
        let friend = h.npcs.iter().find(|n| n.1.side == Side::Friend).map(|n| n.2.translation);
        let near = friend.is_some_and(|at| at.distance(here) < 12.0);
        h.check(near, "the friend keeps up");
        if let Some(at) = friend {
            h.aim(at + Vec3::Y * 0.4);
        }
        h.director.force = Some(Event::Chase);
    });
    s.wait(1.5);
    s.shot("4-friend");
    s.until(|h, t| {
        let bandits = h
            .npcs
            .iter()
            .filter(|n| n.1.side == Side::Bandit && npc::is_passing(n.1.group))
            .count();
        if t > 1.0 {
            h.check(bandits == 2, "a fugitive is being chased");
        }
        t > 1.0
    });
}

/// Sails to the island, meets whoever is there, and comes back.
fn island(s: &mut Script) {
    let boat = |h: &Hands| h.lore.boat.single().unwrap().0.compute_transform();
    // Someone comes along.
    s.once(|h| {
        h.put(on_floor(world::jetty() * Vec3::new(0.0, 1.5, 5.0)));
        h.director.force = Some(Event::Traveller);
    });
    s.until(|h, t| h.find(Role::Traveller).is_some() || t > 3.0);
    s.once(|h| {
        let mut friend = None;
        for (entity, mut npc, ..) in &mut h.npcs {
            if npc.role == Role::Traveller && npc::is_passing(npc.group) {
                (npc.side, npc.mind) = (Side::Friend, npc::Mind::Follow);
                friend = Some(entity);
            }
        }
        h.test.subject = friend;
        h.check(friend.is_some(), "a friend comes along");
    });
    s.until(|h, t| {
        let here = h.at();
        h.subject_at().is_none_or(|at| at.distance(here) < 5.0) || t > 15.0
    });
    s.until(move |h, t| {
        h.aim(boat(h).translation + Vec3::Y * 0.9);
        t > 0.6
    });
    s.shot("1-boat");
    s.once(move |h| {
        let hit = h.target.0.and_then(|t| h.names.get(t).ok()).map(|n| n.to_string());
        h.check(hit.as_deref() == Some("Boat"), format!("can reach the boat ({hit:?})"));
    });
    s.tap(KeyCode::KeyE);
    s.wait(0.3);
    s.once(move |h| {
        let (aboard, from) = (h.lore.voyage.aboard, boat(h).translation);
        h.check(aboard, "got in");
        let friend = h.subject_at().is_some_and(|at| at.distance(from) < 3.0);
        h.check(friend, "the friend got in too");
        let ok = h.player.single().unwrap().1.seated;
        h.check(ok, "sits at the helm");
    });
    s.shot("2-aboard");
    // Towards the middle of the eastern beach.
    let beach = terrain::shore(terrain::ISLE.center, Vec2::X);
    let steer = move |h: &mut Hands, to: Vec2| {
        let (at, _) = h.lore.boat.single().unwrap();
        let at = at.compute_transform();
        let ahead = (at.rotation * Vec3::Z).xz();
        let way = to - at.translation.xz();
        let turn = ahead.angle_to(way);
        for (key, on) in [(KeyCode::KeyD, turn > 0.06), (KeyCode::KeyA, turn < -0.06)] {
            if on { h.keys.press(key) } else { h.keys.release(key) }
        }
        h.keys.press(KeyCode::KeyW);
        h.aim(Vec3::new(beach.x, 5.0, beach.y));
    };
    s.until(move |h, t| {
        steer(h, beach);
        t > 5.0
    });
    s.shot("3-at-sea");
    s.once(|h| {
        h.keys.press(KeyCode::KeyV);
        let speed = h.lore.boat.single().unwrap().1.speed;
        h.check(speed > 5.0, format!("the boat makes {speed:.1} m/s"));
        let (_, body, _, velocity, _) = h.player.single().unwrap();
        let ok = body.seated && velocity.length() < 0.1;
        h.check(ok, "stays seated under way");
    });
    s.until(move |h, t| {
        h.keys.release(KeyCode::KeyV);
        steer(h, beach);
        t > 2.0
    });
    s.shot("4-from-behind");
    s.tap(KeyCode::KeyV);
    s.until(move |h, t| {
        steer(h, beach);
        let near = h.lore.voyage.landing.is_some_and(|at| terrain::on_island(at.xz()));
        near || t > 40.0
    });
    s.once(|h| h.keys.release_all());
    s.wait(0.4);
    s.shot("5-the-island");
    s.tap(KeyCode::KeyE);
    s.until(|h, t| {
        h.aim(terrain::ISLE.ground() + Vec3::Y * 2.0);
        t > 0.8
    });
    s.once(move |h| {
        let at = h.at();
        let ok = terrain::on_island(at.xz()) && !h.lore.voyage.aboard;
        h.check(ok, format!("went ashore at {at:.0}"));
        let friend = h.subject_at().is_some_and(|f| f.distance(at) < 4.0);
        h.check(friend, "the friend went ashore too");
        let strangers = h.npcs.iter().filter(|n| {
            terrain::on_island(n.2.translation.xz())
                && !matches!(n.1.side, Side::Pirate | Side::Undead | Side::Friend)
        });
        let strangers = strangers.count();
        h.check(strangers == 0, format!("nobody lives here ({strangers})"));
    });
    s.shot("6-ashore");
    s.until(move |h, t| {
        h.aim(boat(h).translation + Vec3::Y * 1.6);
        t > 0.6
    });
    s.shot("6-boat-from-shore");
    s.once(|h| {
        for item in [Item::Longsword, Item::MailHauberk, Item::IronHelm] {
            h.bag.add(item, 1);
        }
        h.bag.equipped = Some(Item::Longsword);
        h.bag.wear(Item::MailHauberk);
        h.bag.wear(Item::IronHelm);
    });
    for (event, role, name) in
        [(Event::Landing, Role::Pirate, "7-landing"), (Event::Bones, Role::Skeleton, "8-bones")]
    {
        let new = move |h: &Hands| {
            let here = h.at();
            let all = h
                .npcs
                .iter()
                .filter(|n| n.1.role == role && npc::is_passing(n.1.group) && !n.4.dead);
            let near = all.map(|n| (n.0, n.2.translation));
            near.min_by(|a, b| a.1.distance(here).total_cmp(&b.1.distance(here)))
        };
        s.once(move |h| h.director.force = Some(event));
        s.until(move |h, t| {
            h.player.single_mut().unwrap().4.now = 100.0;
            let near = new(h);
            if let Some((_, at)) = near {
                h.aim(at + Vec3::Y * 0.3);
            }
            let here = h.at();
            near.is_some_and(|n| n.1.distance(here) < 3.6) || t > 14.0
        });
        s.shot(name);
        // Hits them until nobody is left.
        s.until(move |h, t| {
            h.player.single_mut().unwrap().4.now = 100.0;
            let near = new(h);
            if let Some((_, at)) = near {
                h.aim(at + Vec3::Y * 0.3);
                h.mouse.press(MouseButton::Left);
                if at.distance(h.at()) > 2.4 {
                    h.keys.press(KeyCode::KeyW);
                } else {
                    h.keys.release(KeyCode::KeyW);
                }
            }
            let done = near.is_none() || t > 40.0;
            if done {
                h.mouse.release_all();
                h.keys.release_all();
                h.check(near.is_none(), format!("beat every {role:?} of the {event:?}"));
            }
            done
        });
        s.wait(1.5);
    }
    // One of them can be searched.
    s.once(|h| {
        let here = h.at();
        let bodies = h.loot.iter().filter(|l| l.3.as_str() == "Skeleton");
        let near = bodies.min_by(|a, b| {
            a.1.translation.distance(here).total_cmp(&b.1.translation.distance(here))
        });
        let coins = near.is_some_and(|l| l.2.0.iter().any(|t| t.0 == Item::Coin));
        let at = near.map(|l| l.1.translation);
        h.check(coins, "the dead still have coins");
        if let Some(at) = at {
            h.put(on_ground(at.x + 1.4, at.z));
            h.aim(at - Vec3::Y * 0.4);
        }
    });
    s.wait(0.4);
    s.shot("9-searching-bones");
    for (kind, far, name) in [
        (Kind::Pirates, 10.0, "10-pirates"),
        (Kind::Barrow, 9.0, "11-barrow"),
        (Kind::Hoard, 5.0, "12-hoard"),
    ] {
        s.until(move |h, t| {
            let at = h.lore.places.all.iter().find(|p| p.kind == kind).unwrap().at;
            if t < 0.1 {
                h.put(on_ground(at.x + far, at.z));
            }
            h.player.single_mut().unwrap().4.now = 100.0;
            h.aim(at + Vec3::Y * 0.6);
            t > 1.0
        });
        s.shot(name);
    }
    let wreck = world::wreck().translation;
    let from = wreck + Vec3::new(5.0, 0.0, 6.0);
    s.look_into(on_ground(from.x, from.z), wreck + Vec3::Y, "13-wreck");
    // Nobody can just walk home.
    s.once(move |h| h.put(on_ground(beach.x - 1.0, beach.y)));
    s.until(|h, t| {
        h.player.single_mut().unwrap().4.now = 100.0;
        h.aim(h.at() + Vec3::X * 9.0);
        h.keys.press(KeyCode::KeyW);
        t > 6.0
    });
    s.once(|h| {
        h.keys.release_all();
        let at = h.at();
        let ok = terrain::height(at.x, at.z) > -1.1;
        h.check(ok, format!("the sea stops them at {at:.1}"));
    });
    s.once(move |h| {
        let at = boat(h).translation;
        let side = (terrain::ISLE.ground() - at).with_y(0.0).normalize() * 2.1;
        h.put((at + side).with_y(terrain::height(at.x + side.x, at.z + side.z)));
    });
    s.until(move |h, t| {
        h.aim(boat(h).translation + Vec3::Y * 0.9);
        t > 0.5
    });
    s.tap(KeyCode::KeyE);
    s.wait(0.2);
    s.once(|h| {
        let aboard = h.lore.voyage.aboard;
        h.check(aboard, "got in again");
        h.keys.press(KeyCode::KeyS);
        h.test.row = (h.at().x * 10.0).abs() as usize;
    });
    s.wait(4.0);
    s.once(|h| {
        h.keys.release_all();
        let moved = h.test.row as f32 / 10.0 - h.at().x.abs();
        h.check(moved.abs() > 2.0, format!("backed away from the beach, {moved:.1} m"));
    });
}

/// Meets every kind of animal, and lives off one of them.
fn hunt(s: &mut Script) {
    let role = Role::Beast;
    let woods = on_ground(-100.0, 34.0);
    s.once(|h| {
        // Robbers would scare them off before anyone can look at them.
        let others = h.npcs.iter().filter(|n| n.1.group >= npc::FIRST_PLACE_GROUP).map(|n| n.0);
        for entity in others.collect::<Vec<_>>() {
            h.commands.entity(entity).despawn();
        }
        for item in [Item::Longsword, Item::MailHauberk] {
            h.bag.add(item, 1);
        }
        h.bag.equipped = Some(Item::Longsword);
        h.bag.wear(Item::MailHauberk);
    });
    // Puts the player `far` away from the nearest one, with a clear view.
    let meet = |s: &mut Script, species: Species, far: f32| {
        s.once(move |h| {
            h.put(woods);
            h.lore.wilds.force = Some(species);
        });
        s.until(move |h, t| h.find(role(species)).is_some() || t > 6.0);
        s.wait(0.3);
        s.once(move |h| {
            let found = h.find(role(species));
            h.check(found.is_some(), format!("a {species:?} turned up"));
            let Some((entity, at)) = found else { return };
            h.test.subject = Some(entity);
            let spots = (0..24).map(|i| {
                let p = at + Quat::from_rotation_y(i as f32 * PI / 12.0) * Vec3::X * far;
                on_ground(p.x, p.z)
            });
            let clear = spots.clone().find(|p| {
                let eye = *p + Vec3::Y * 1.6;
                let walls = SpatialQueryFilter::from_mask(crate::Layer::World);
                Dir3::new(at - eye).is_ok_and(|way| {
                    h.space.cast_ray(eye.real(), way, at.distance(eye), true, &walls).is_none()
                })
            });
            let spot = clear.or_else(|| spots.into_iter().next()).unwrap();
            h.put(spot);
        });
        s.until(move |h, t| {
            if let Some(at) = h.subject_at() {
                h.aim(at);
            }
            t > 1.2
        });
    };
    let away = |h: &Hands| h.subject_at().map_or(0.0, |at| at.distance(h.at()));
    for (species, near, running) in
        [(Species::Deer, "1-deer", "2-deer-running"), (Species::Fox, "3-fox", "4-fox-running")]
    {
        meet(s, species, if species == Species::Deer { 7.5 } else { 6.6 });
        s.shot(near);
        s.once(move |h| {
            let calm = h.test.subject.and_then(|e| h.npcs.get(e).ok()).map(|n| at_ease(n.1));
            h.check(calm == Some(true), format!("the {species:?} doesn't mind who stands still"));
            h.test.row = away(h) as usize;
            h.keys.press(KeyCode::KeyW);
            h.keys.press(KeyCode::ShiftLeft);
        });
        s.until(move |h, t| {
            if let Some(at) = h.subject_at() {
                h.aim(at);
            }
            t > 0.9
        });
        s.shot(running);
        s.once(|h| h.keys.release_all());
        s.wait(1.6);
        s.once(move |h| {
            let (now, before) = (away(h), h.test.row as f32);
            h.check(now > before + 4.0, format!("and runs from who comes near, {now:.0} m"));
        });
    }
    // Kills whatever the script is dealing with.
    let slay = |s: &mut Script, what: &'static str| {
        s.until(move |h, t| {
            h.player.single_mut().unwrap().4.now = 100.0;
            let alive = h.test.subject.and_then(|e| h.npcs.get(e).ok()).filter(|n| !n.4.dead);
            let at = alive.map(|n| n.2.translation);
            if let Some(at) = at {
                h.aim(at + Vec3::Y * 0.1);
                h.mouse.press(MouseButton::Left);
                if at.distance(h.at()) > 1.9 {
                    h.keys.press(KeyCode::KeyW);
                } else {
                    h.keys.release(KeyCode::KeyW);
                }
            }
            let done = at.is_none() || t > 30.0;
            if done {
                h.mouse.release_all();
                h.keys.release_all();
                h.check(at.is_none(), format!("killed the {what}"));
            }
            done
        });
        s.wait(1.4);
    };
    for (species, what, names) in [
        (Species::Wolf, "wolf", ["5-wolf", "6-wolf-biting", "7-wolf-dead"]),
        (Species::Lion, "lion", ["8-lion", "9-lion-striking", "10-lion-dead"]),
        (Species::BlackWolf, "black wolf", ["12-black", "13-black-biting", "14-black-dead"]),
        (Species::Bear, "bear", ["15-bear", "16-bear-striking", "17-bear-dead"]),
    ] {
        // It would rather have a deer, if one is closer.
        s.once(|h| {
            let prey = h.npcs.iter().filter(|n| n.1.side == Side::Game).map(|n| n.0);
            for entity in prey.collect::<Vec<_>>() {
                h.commands.entity(entity).despawn();
            }
        });
        meet(s, species, 13.0);
        s.shot(names[0]);
        s.once(|h| h.player.single_mut().unwrap().4.now = 100.0);
        s.until(move |h, t| {
            if let Some(at) = h.subject_at() {
                h.aim(at);
            }
            // In the middle of a blow.
            let blow = h.test.subject.and_then(|e| h.npcs.get(e).ok()).and_then(|n| n.4.swing());
            blow.is_some_and(|t| (0.36..0.5).contains(&t)) || t > 12.0
        });
        s.shot(names[1]);
        s.until(move |h, t| {
            if let Some(at) = h.subject_at() {
                h.aim(at);
            }
            h.player.single().unwrap().4.now < 100.0 || t > 6.0
        });
        s.once(move |h| {
            let left = h.player.single().unwrap().4.now;
            h.check(left < 100.0, format!("the {what} hurts ({left:.0} left)"));
        });
        slay(s, what);
        s.until(move |h, t| {
            if let Some(at) = h.subject_at() {
                h.aim(at - Vec3::Y * 0.2);
            }
            t > 0.6
        });
        s.shot(names[2]);
        s.once(move |h| {
            let loot = h.test.subject.and_then(|e| h.loot.get(e).ok()).map(|l| l.2.0.clone());
            let ok = loot.as_ref().is_some_and(|l| l.iter().any(|t| t.0 == Item::Pelt(species)));
            h.check(ok, format!("it leaves its fur: {loot:?}"));
        });
        // The rest of the pack must not follow into the next scene.
        s.once(|h| {
            let wild = h.npcs.iter().filter(|n| n.1.side == Side::Beast).map(|n| n.0);
            for entity in wild.collect::<Vec<_>>() {
                h.commands.entity(entity).despawn();
            }
        });
    }
    s.once(move |h| {
        h.bag.add(Item::RawMeat, 2);
        h.bag.add(Item::Wood, 3);
        for species in Species::WILD {
            h.bag.add(Item::Pelt(species), 1);
        }
        h.bag.add(Item::Antlers, 1);
        h.put(woods);
    });
    s.wait(0.5);
    s.make(Item::Campfire);
    s.wait(0.5);
    s.make(Item::Roast);
    s.once(|h| {
        let ok = h.bag.count(Item::Roast) == 1;
        h.check(ok, "roasted some meat over a fire");
    });
    // Puts all of it on the ground to look at.
    s.once(|h| h.bag.equipped = None);
    s.tap(KeyCode::KeyI);
    s.wait(0.3);
    s.shot("11-belongings");
    s.tap(KeyCode::Tab);
    s.once(|h| {
        let heard = h.lore.heard.cries;
        h.check(heard > 0, format!("heard {heard} howls and roars"));
    });
}

/// Pictures of the scenery, for judging how it looks and how fast it runs.
fn views(s: &mut Script) {
    let at = |x: f32, z: f32| on_ground(x, z) + Vec3::Y * 1.7;
    for (name, from, to) in [
        ("01-start", at(-126.0, -1.0), at(-150.0, 4.0)),
        ("02-village", at(-138.0, 3.0), at(-165.0, 6.0)),
        ("03-square", at(-158.0, 14.0), at(-172.0, -12.0)),
        ("04-shore", at(-190.0, 6.0), at(-210.0, 16.0)),
        ("05-forest", at(-100.0, 34.0), at(-80.0, 40.0)),
        ("06-inn", at(-60.0, 2.0), at(-67.0, 16.0)),
        ("07-ruin", at(-72.0, -54.0), at(-62.0, -70.0)),
        ("08-camp", at(-81.0, 52.0), at(-78.0, 72.0)),
        ("09-mill", at(-16.0, -8.0), at(-2.0, -26.0) + Vec3::Y * 4.0),
        ("10-meadow", at(6.0, 4.0), at(40.0, 8.0)),
        ("11-forsaken", at(96.0, 10.0), at(104.0, 21.0)),
        ("12-city", at(122.0, 0.0), at(150.0, 0.0) + Vec3::Y * 5.0),
        ("13-street", at(158.0, 0.0), at(190.0, 0.0) + Vec3::Y * 2.0),
        ("14-keep", at(196.0, 4.0), at(216.0, 0.0) + Vec3::Y * 5.0),
        ("15-hills", at(20.0, 10.0), at(10.0, 90.0) + Vec3::Y * 4.0),
        ("19-sea", at(-204.0, 24.0), at(-400.0, 0.0)),
        ("20-isle", at(-345.0, 6.0), at(-400.0, 0.0)),
        ("21-hilltop", at(-400.0, 0.0), at(-345.0, 20.0)),
    ] {
        s.once(move |h| h.put(from - Vec3::Y * 1.7));
        s.until(move |h, t| {
            h.aim(to);
            // Time for the grass around here to grow.
            t > 2.0
        });
        s.once(move |h| time_it(h, name));
        s.shot(name);
    }
    // The places that are somewhere else in every life.
    for (kind, far, name) in [
        (Kind::Cult, 9.0, "16-cult"),
        (Kind::Graves, 16.0, "17-graves"),
        (Kind::Bandits, 16.0, "18-robbers"),
        (Kind::Pirates, 14.0, "22-pirates"),
        (Kind::Barrow, 12.0, "23-barrow"),
    ] {
        s.until(move |h, t| {
            let at = h.lore.places.all.iter().find(|p| p.kind == kind).unwrap().at;
            if t < 0.1 {
                h.put(on_ground(at.x - far, at.z));
            }
            h.player.single_mut().unwrap().4.now = 100.0;
            h.aim(at + Vec3::Y);
            t > 2.0
        });
        s.once(move |h| time_it(h, name));
        s.shot(name);
    }
}

/// Who lives in the four lands, what waits there, and getting across the river.
fn lands(s: &mut Script) {
    for (site, role, count, name) in [
        (&terrain::ORCHARD, Role::Innkeeper, 6, "1-orchard"),
        (&terrain::ABBEY, Role::Priest, 2, "2-abbey"),
        (&terrain::MARKET, Role::Merchant, 10, "3-market"),
        (&terrain::HARBOUR, Role::Merchant, 3, "4-harbour"),
        (&terrain::MANOR, Role::Noble, 2, "5-manor"),
        (&terrain::HUNTERS, Role::Smith, 6, "6-hunters"),
        (&terrain::MINERS, Role::Innkeeper, 6, "7-miners"),
        (&terrain::HOSPICE, Role::Priest, 2, "8-hospice"),
    ] {
        s.until(move |h, t| {
            let from = site.center + Vec2::new(-0.35, 0.1) * site.radius;
            if t < 0.1 {
                h.put(on_ground(from.x, from.y));
            }
            h.aim(site.ground() + Vec3::Y * 2.0);
            t > 1.6
        });
        s.shot(name);
        s.once(move |h| {
            let near = |at: Vec3| at.xz().distance(site.center) < site.radius + 8.0;
            let folk = h.npcs.iter().filter(|n| near(n.2.translation) && !n.4.dead);
            let roles: Vec<Role> = folk.map(|n| n.1.role).collect();
            let ok = roles.len() >= count && roles.contains(&role);
            h.check(ok, format!("{name} has {} people, one a {role:?}", roles.len()));
        });
    }
    for (site, name) in [
        (&terrain::STONES, "9-stones"),
        (&terrain::COVE, "10-cove"),
        (&terrain::BARROWS, "11-barrows"),
        (&terrain::SUNKEN, "12-sunken"),
        (&terrain::RING, "13-ring"),
        (&terrain::OLD_KEEP, "14-keep"),
    ] {
        s.until(move |h, t| {
            if t < 0.1 {
                h.put(on_ground(site.center.x - 11.0, site.center.y + 3.0));
            }
            h.player.single_mut().unwrap().4.now = 100.0;
            h.aim(site.ground() + Vec3::Y);
            t > 1.2
        });
        s.shot(name);
        s.once(move |h| {
            let place = h.lore.places.all.iter().find(|p| p.at.xz() == site.center);
            let group = place.map(|p| p.group);
            let there = h.npcs.iter().filter(|n| Some(n.1.group) == group && !n.4.dead).count();
            h.check(there >= 3, format!("{there} wait at {name}"));
        });
    }
    // Over the river without getting wet.
    s.once(|h| {
        let at = terrain::BRIDGE + Vec2::Y * 14.0;
        h.put(on_ground(at.x, at.y));
        h.keys.press(KeyCode::KeyW);
    });
    let mut lowest = f32::MAX;
    s.until(move |h, t| {
        h.player.single_mut().unwrap().4.now = 100.0;
        let far = terrain::BRIDGE - Vec2::Y * 40.0;
        h.aim(on_ground(far.x, far.y) + Vec3::Y * 1.7);
        lowest = lowest.min(h.at().y);
        let over = h.at().z < terrain::BRIDGE.y - 14.0;
        if over || t > 14.0 {
            h.keys.release_all();
            h.check(over && lowest > 0.9, format!("crossed the bridge, never below {lowest:.1} m"));
            return true;
        }
        false
    });
    s.shot("15-across");
    // The map knows where that is, and where the others are.
    s.once(|h| h.controls.panel = Panel::Map);
    for (site, name) in [
        (None, "16-map-river"),
        (Some(&terrain::HARBOUR), "17-map-harbour"),
        (Some(&terrain::HOSPICE), "18-map-hospice"),
        (Some(&terrain::ISLE), "19-map-island"),
    ] {
        s.once(move |h| {
            if let Some(site) = site {
                h.put(site.ground());
            }
        });
        s.wait(0.2);
        s.once(move |h| {
            let (arrow, parent) = h.lore.here.single().unwrap();
            let map = h.lore.charts.get(parent.parent()).unwrap();
            let shown = map.1.affine().inverse().transform_point2(arrow.translation);
            let shown = shown / map.0.size() + 0.5;
            let off = (shown - on_map(h.at().xz())).length();
            h.check(off < 0.01, format!("{name}: the arrow is {:.1}% off", off * 100.0));
        });
        s.shot(name);
    }
    s.once(|h| h.controls.panel = Panel::None);
    s.wait(0.5);
}

/// Points of the road from the village to the city, as in `art/land.py`.
const ROAD: [Vec2; 8] = [
    Vec2::new(-116.0, -3.0),
    Vec2::new(-92.0, 3.0),
    Vec2::new(-66.0, 2.0),
    Vec2::new(-40.0, -8.0),
    Vec2::new(-14.0, -6.0),
    Vec2::new(16.0, 6.0),
    Vec2::new(44.0, 4.0),
    Vec2::new(66.0, -2.0),
];

/// Rides a donkey and a horse, and flies on a dragon.
fn ride(s: &mut Script) {
    let find = |h: &Hands, species: Species| {
        let mount = h.lore.mounts.iter().find(|m| m.1.species == species).unwrap();
        (mount.0, mount.2.translation(), mount.3.0)
    };
    s.once(|h| {
        let count = h.lore.mounts.iter().count();
        h.check(count == 3, format!("{count} mounts are waiting"));
    });
    // Walks up to one and gets on.
    let mount = |s: &mut Script, species: Species, side: Vec2, name: &'static str| {
        s.once(move |h| {
            let at = find(h, species).1.xz() + side;
            h.put(on_ground(at.x, at.y));
        });
        s.until(move |h, t| {
            h.aim(find(h, species).1);
            t > 1.2
        });
        s.shot(name);
        s.once(move |h| {
            let ok = h.target.0 == Some(find(h, species).0);
            h.check(ok, format!("the {species:?} is within reach"));
        });
        s.tap(KeyCode::KeyE);
        s.wait(0.3);
        s.once(move |h| {
            let ok = h.lore.riding.on == Some(find(h, species).0);
            h.check(ok && h.player.single().unwrap().1.seated, format!("sits on the {species:?}"));
        });
    };
    // Rides on for a while, and checks how fast that goes.
    let gallop = |s: &mut Script, species: Species, to: Vec2, hurry: bool, name: &'static str| {
        s.once(move |h| {
            h.keys.press(KeyCode::KeyW);
            if hurry {
                h.keys.press(KeyCode::ShiftLeft);
            }
        });
        let mut best = 0.0f32;
        s.until(move |h, t| {
            // Along the road, where nothing is in the way.
            let at = h.at().xz();
            let next =
                ROAD.into_iter().find(|p| p.x > at.x + 7.0).filter(|_| species == Species::Horse);
            let to = next.unwrap_or(to);
            h.aim(on_ground(to.x, to.y) + Vec3::Y * 2.0);
            best = best.max(find(h, species).2.xz().length());
            if t > 2.8 {
                let wanted = gaits(species, false)[hurry as usize];
                let ok = (wanted * 0.8..wanted * 1.05).contains(&best);
                h.check(ok, format!("{species:?} makes {best:.1} of {wanted} m/s"));
                let apart = find(h, species).1.distance(h.at());
                h.check(apart < 1.2, format!("still in the saddle, {apart:.2} m off"));
                return true;
            }
            false
        });
        s.shot(name);
        s.once(|h| h.keys.release_all());
    };
    let east = Vec2::new(-20.0, 5.0);
    mount(s, Species::Donkey, Vec2::new(-1.6, 1.4), "1-donkey");
    s.shot("2-on-the-donkey");
    s.tap(KeyCode::KeyV);
    gallop(s, Species::Donkey, east, false, "3-donkey-walks");
    gallop(s, Species::Donkey, east, true, "4-donkey-runs");
    s.wait(1.5);
    s.tap(KeyCode::KeyE);
    s.wait(0.6);
    s.once(move |h| {
        let feet = h.at().y - 0.9;
        let ground = terrain::height(h.at().x, h.at().z);
        let body = h.player.single().unwrap().1;
        let ok = h.lore.riding.on.is_none() && !body.seated && (feet - ground).abs() < 0.3;
        h.check(ok, "got off, and stands beside it");
    });
    s.shot("5-got-off");
    s.tap(KeyCode::KeyV);
    mount(s, Species::Horse, Vec2::new(-1.4, 2.0), "6-horse");
    s.shot("7-on-the-horse");
    gallop(s, Species::Horse, east, false, "8-horse-trots");
    s.tap(KeyCode::KeyV);
    gallop(s, Species::Horse, east, true, "9-horse-gallops");
    s.wait(1.5);
    s.once(|h| {
        let me = h.player_id.single().unwrap();
        h.commands.write_message(Hurt { push: 9.0, ..Hurt::new(me, me, 5.0) });
    });
    s.wait(0.3);
    s.once(move |h| {
        let apart = find(h, Species::Horse).1.distance(h.at());
        let ok = apart < 1.1 && h.player.single().unwrap().1.seated;
        h.check(ok, "a blow doesn't throw anyone off");
    });
    // From the front, standing still.
    s.until(move |h, t| {
        let (_, at, _) = find(h, Species::Horse);
        h.aim(at - Vec3::X * 20.0 + Vec3::Z * 12.0 + Vec3::Y * 1.0);
        t > 1.0
    });
    s.shot("10-from-ahead");
    s.tap(KeyCode::KeyE);
    s.wait(0.4);
    s.tap(KeyCode::KeyV);
    mount(s, Species::Dragon, Vec2::new(-2.6, 2.6), "11-dragon");
    s.shot("12-on-the-dragon");
    s.tap(KeyCode::KeyV);
    // From the side.
    s.until(move |h, t| {
        let (_, at, _) = find(h, Species::Dragon);
        h.aim(at + Vec3::new(6.0, 0.2, -12.0));
        t > 1.0
    });
    s.shot("13-dragon-with-rider");
    gallop(s, Species::Dragon, Vec2::new(80.0, -30.0), false, "14-dragon-walks");
    s.once(|h| h.keys.press(KeyCode::Space));
    s.wait(1.1);
    s.shot("15-taking-off");
    s.wait(2.6);
    s.once(move |h| {
        h.keys.release_all();
        let (_, at, _) = find(h, Species::Dragon);
        let high = at.y - terrain::height(at.x, at.z);
        h.check(high > 15.0, format!("{high:.0} m up"));
    });
    s.tap(KeyCode::KeyE);
    s.once(|h| {
        let ok = h.lore.riding.on.is_some();
        h.check(ok, "nobody gets off in the air");
        h.keys.press(KeyCode::KeyW);
        h.keys.press(KeyCode::ShiftLeft);
    });
    let city = terrain::CITY.center;
    s.until(move |h, t| {
        let level = h.at().y;
        h.aim(Vec3::new(city.x, level, city.y));
        t > 2.4
    });
    s.shot("16-over-the-city");
    s.once(|h| {
        let at = h.at();
        h.aim(at + Vec3::new(0.0, -1.5, -10.0));
    });
    s.shot("16-turning");
    s.once(move |h| {
        let speed = find(h, Species::Dragon).2.length();
        h.check(speed > 20.0, format!("the dragon flies at {speed:.1} m/s"));
        let flaps = h.lore.heard.flaps;
        h.check(flaps > 2, format!("heard {flaps} beats of its wings"));
    });
    // Out over everything, as far as it goes.
    s.until(move |h, t| {
        let level = h.at().y;
        h.aim(Vec3::new(300.0, level + 3.0, -300.0));
        h.player.single_mut().unwrap().4.now = 100.0;
        t > 11.0
    });
    s.once(|h| {
        let at = h.at();
        h.check(at.x < 370.0 && at.z > -370.0 && at.y < 90.0, format!("stays on the map: {at:.0}"));
        h.keys.release(KeyCode::ShiftLeft);
    });
    s.shot("17-winter-from-above");
    s.tap(KeyCode::KeyV);
    s.until(move |h, t| {
        let level = h.at().y;
        h.aim(Vec3::new(200.0, level - 6.0, -206.0));
        t > 2.0
    });
    s.shot("18-from-the-saddle");
    s.tap(KeyCode::KeyV);
    // Down again on firm ground.
    s.once(|h| {
        h.keys.release_all();
        h.keys.press(KeyCode::ControlLeft);
    });
    s.until(move |h, t| h.lore.mounts.iter().all(|m| !m.1.flying) || t > 14.0);
    s.once(|h| h.keys.release_all());
    s.wait(1.0);
    s.once(|h| {
        let ok = h.lore.mounts.iter().all(|m| !m.1.flying);
        h.check(ok, "the dragon landed");
    });
    s.shot("19-landed");
    s.tap(KeyCode::KeyE);
    s.wait(0.6);
    s.once(|h| h.check(h.lore.riding.on.is_none(), "got off the dragon"));
    s.shot("20-beside-the-dragon");
    // They wait where they are left.
    s.once(move |h| {
        let far = find(h, Species::Dragon).1.xz().distance(STABLE[2].1);
        h.check(far > 60.0, format!("it stays here, {far:.0} m from the castle"));
    });
    s.wait(0.3);
}

/// The same as `views` for the four lands around the middle.
fn seasons(s: &mut Script) {
    let at = |x: f32, z: f32| on_ground(x, z) + Vec3::Y * 1.7;
    for (name, from, to) in [
        ("01-pass", at(-80.0, -120.0), at(-88.0, -160.0)),
        ("02-orchard", at(-94.0, -178.0), at(-112.0, -215.0)),
        ("03-river", at(-138.0, -246.0), at(-150.0, -276.0)),
        ("04-stones", at(-151.0, -314.0), at(-150.0, -332.0)),
        ("05-abbey", at(-40.0, -214.0), at(-28.0, -192.0)),
        ("06-market", at(-128.0, 184.0), at(-112.0, 222.0)),
        ("07-fields", at(-112.0, 196.0), at(-60.0, 196.0)),
        ("08-harbour", at(-184.0, 262.0), at(-215.0, 285.0)),
        ("09-manor", at(-30.0, 262.0), at(-10.0, 292.0)),
        ("10-cove", at(-60.0, 300.0), at(-90.0, 312.0)),
        ("11-hunters", at(138.0, 174.0), at(148.0, 215.0)),
        ("12-barrows", at(242.0, 264.0), at(252.0, 290.0)),
        ("13-bog", at(112.0, 276.0), at(112.0, 306.0)),
        ("14-ring", at(298.0, 194.0), at(318.0, 206.0)),
        ("15-miners", at(176.0, -188.0), at(210.0, -204.0)),
        ("16-mine", at(158.0, -276.0), at(146.0, -298.0)),
        ("17-lake", at(246.0, -238.0), at(286.0, -250.0)),
        ("18-keep", at(280.0, -307.0), at(304.0, -328.0)),
        ("19-hospice", at(308.0, -84.0), at(324.0, -66.0)),
        ("20-heights", at(250.0, -300.0), at(212.0, -206.0)),
    ] {
        s.once(move |h| h.put(from - Vec3::Y * 1.7));
        s.until(move |h, t| {
            h.player.single_mut().unwrap().4.now = 100.0;
            h.aim(to);
            t > 2.0
        });
        s.once(move |h| time_it(h, name));
        s.shot(name);
    }
}

/// Frame times from the back of a dragon, where most of the map is in view.
fn sky(s: &mut Script) {
    let dragon =
        |h: &Hands| h.lore.mounts.iter().find(|m| m.1.species == Species::Dragon).unwrap().0;
    s.once(|h| {
        let at = STABLE[2].1 + Vec2::new(-2.6, 2.6);
        h.put(on_ground(at.x, at.y));
    });
    s.until(move |h, t| {
        let at = STABLE[2].1;
        h.aim(on_ground(at.x, at.y) + Vec3::Y * 1.3);
        t > 1.2
    });
    s.tap(KeyCode::KeyE);
    s.tap(KeyCode::KeyV);
    s.once(|h| h.keys.press(KeyCode::Space));
    s.wait(1.0);
    s.once(|h| h.keys.release_all());
    for (name, from, to) in [
        ("1-city", Vec3::new(120.0, 45.0, 30.0), Vec3::new(192.0, 10.0, 0.0)),
        ("2-forest", Vec3::new(60.0, 50.0, 10.0), Vec3::new(-100.0, 10.0, 20.0)),
        ("3-spring", Vec3::new(-60.0, 80.0, -100.0), Vec3::new(-140.0, 10.0, -260.0)),
        ("4-fall", Vec3::new(180.0, 80.0, 90.0), Vec3::new(220.0, 10.0, 260.0)),
        ("5-everything", Vec3::new(360.0, 85.0, -360.0), Vec3::new(-100.0, 0.0, 100.0)),
    ] {
        s.once(move |h| {
            let id = dragon(h);
            h.commands.entity(id).insert(Transform::from_translation(from));
        });
        s.until(move |h, t| {
            h.player.single_mut().unwrap().4.now = 100.0;
            h.aim(to);
            t > 3.0
        });
        s.once(move |h| {
            let up = h.lore.mounts.iter().any(|m| m.1.flying) && h.at().distance(from) < 12.0;
            h.check(up, format!("hovers for {name}"));
            time_it(h, name);
        });
        s.shot(name);
    }
}

/// The same views with every graphics setting, and how fast they are.
fn graphics(s: &mut Script) {
    let at = |x: f32, z: f32| on_ground(x, z) + Vec3::Y * 1.7;
    let views = [
        ("forest", at(-100.0, 34.0), at(-80.0, 40.0)),
        ("street", at(158.0, 0.0), at(190.0, 0.0) + Vec3::Y * 2.0),
        ("hilltop", at(-400.0, 0.0), at(-345.0, 20.0)),
    ];
    // Back to the best at the end, which must look as it did.
    for (i, level) in
        [Graphics::High, Graphics::Medium, Graphics::Low, Graphics::High].into_iter().enumerate()
    {
        s.once(move |h| *h.lore.graphics = level);
        for (name, from, to) in views {
            let name: &'static str = format!("{i}-{level:?}-{name}").to_lowercase().leak();
            s.once(move |h| h.put(from - Vec3::Y * 1.7));
            s.until(move |h, t| {
                h.aim(to);
                t > 2.5
            });
            s.once(move |h| time_it(h, name));
            s.shot(name);
        }
    }
}

/// Has a portal open, goes there and steps through.
fn step_through(s: &mut Script, seed: u64, before: Option<&'static str>) {
    s.once(move |h| h.lore.passage.force = Some(seed));
    s.until(move |h, t| {
        let there = h.lore.portals.iter().any(|p| p.1.seed == Some(seed));
        if t > 8.0 {
            h.check(false, "a portal opens");
        }
        there || t > 8.0
    });
    s.wait(1.6);
    enter_portal(s, true, before);
    s.once(move |h| {
        let there = realm::beyond(h.at().x) && h.lore.passage.inside.is_some();
        h.check(there, "stepped through into another world");
        calm(h);
    });
}

/// Nobody there takes notice of the player.
fn calm(h: &mut Hands) {
    for (_, mut npc, ..) in &mut h.npcs {
        if npc.role == Role::Strange {
            (npc.calm, npc.foe) = (true, None);
            npc::hold_still(&mut npc);
        }
    }
}

fn enter_portal(s: &mut Script, away: bool, picture: Option<&'static str>) {
    let gate = move |h: &Hands| {
        let all = h.lore.portals.iter().filter(|p| p.1.seed.is_some() == away);
        let near = |p: &GlobalTransform| p.translation().distance(h.at());
        let all = all.min_by(|a, b| near(b.2).total_cmp(&near(a.2)));
        all.map(|p| (p.0, p.2.compute_transform()))
    };
    s.once(move |h| {
        let Some((_, at)) = gate(h) else { return h.check(false, "there is a portal") };
        let far = if picture.is_some() { 6.5 } else { 1.9 };
        let p = at.translation + at.rotation * Vec3::new(0.0, 0.0, far);
        h.put(on_ground(p.x, p.z));
    });
    let look = move |h: &mut Hands, t: f32| {
        if let Some((_, at)) = gate(h) {
            h.aim(at.translation + Vec3::Y * 1.7);
        }
        t > 1.0
    };
    s.until(look);
    if let Some(name) = picture {
        s.shot(name);
        s.once(move |h| {
            if let Some((_, at)) = gate(h) {
                let p = at.translation + at.rotation * Vec3::Z * 1.9;
                h.put(on_ground(p.x, p.z));
            }
        });
        s.until(look);
    }
    s.once(move |h| {
        let ok = h.target.0.is_some() && h.target.0 == gate(h).map(|g| g.0);
        h.check(ok, "the portal is within reach");
    });
    s.tap(KeyCode::KeyE);
    s.until(|h, t| t > 0.7 && h.lore.passage.dark() < 0.02 || t > 12.0);
}

/// Into another world with a friend, past those who live there, to the chest
/// at the end and back. And then in again, to die there.
fn portal(s: &mut Script) {
    const SEED: u64 = 11;
    // One is there from the start, and another opens whenever its time is up.
    for turn in 0..4 {
        s.once(move |h| {
            if turn > 0 {
                h.lore.passage.wait = 0.0;
            }
        });
        s.wait(2.0);
        s.once(|h| {
            let left = h.lore.passage.wait;
            h.check((580.0..=600.0).contains(&left), format!("{left:.0} s until the next portal"));
            let all: Vec<Vec3> = h.lore.portals.iter().map(|p| p.2.translation()).collect();
            h.check(all.len() == 1, format!("{} portal is open, at {all:.0?}", all.len()));
        });
    }
    s.once(|h| h.lore.passage.force = Some(SEED));
    s.wait(2.0);
    s.once(|h| {
        // Someone from the village comes along.
        let gate = h.lore.portals.iter().next().map(|p| p.2.translation());
        let (friend, _) = h.find(Role::Villager).unwrap();
        h.test.subject = Some(friend);
        let mut npc = h.npcs.get_mut(friend).unwrap().1;
        (npc.side, npc.mind) = (Side::Friend, Mind::Follow);
        h.check(gate.is_some(), "a portal has opened");
        let at = gate.unwrap_or_default() + Vec3::new(3.0, 1.2, 3.0);
        h.commands.entity(friend).insert(Transform::from_translation(at));
        h.controls.panel = Panel::Map;
    });
    s.wait(0.4);
    s.shot("1-map");
    s.once(|h| h.controls.panel = Panel::None);
    enter_portal(s, true, Some("2-portal"));
    s.once(move |h| {
        let there = realm::beyond(h.at().x) && h.lore.passage.inside.is_some();
        h.check(there, "stepped through into another world");
        calm(h);
        let friend = h.subject_at().unwrap_or_default().distance(h.at());
        h.check(friend < 6.0, format!("a friend came along, {friend:.1} m away"));
        let hidden = h.lore.unseen.iter().filter(|t| realm::beyond(t.translation().x)).count();
        let far = h.lore.unseen.iter().count() - hidden;
        h.check(hidden == 0 && far > 100, format!("{hidden} hidden here, {far} at home"));
        h.keys.press(KeyCode::KeyW);
    });
    s.shot("3-arrival");
    s.wait(1.2);
    s.once(move |h| {
        h.keys.release_all();
        let feet = h.at() - Vec3::Y * 0.9;
        let off = feet.y - terrain::height(feet.x, feet.z);
        let far = feet.xz().distance(Realm::new(SEED).start().xz());
        h.check(off.abs() < 0.4 && far > 1.5, format!("walks {far:.1} m on the new ground"));
        let count = h.npcs.iter().filter(|n| n.1.role == Role::Strange).count();
        h.check((6..=16).contains(&count), format!("{count} beings live there"));
        h.controls.panel = Panel::Map;
    });
    s.wait(0.3);
    s.shot("4-map-inside");
    s.once(|h| h.controls.panel = Panel::None);
    // One of them attacks.
    s.once(|h| {
        let me = h.player_id.single().unwrap();
        let (one, at) = h.find(Role::Strange).unwrap();
        h.test.subject = Some(one);
        h.npcs.get_mut(one).unwrap().1.enrage(me);
        let path = Realm::new(SEED).path;
        let near = path.iter().min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)));
        h.put(*near.unwrap() + Vec3::X * 0.3);
        h.player.single_mut().unwrap().4.now = 100.0;
    });
    s.until(|h, t| {
        if let Some(at) = h.subject_at() {
            h.aim(at);
        }
        h.player.single().unwrap().4.now < 100.0 || t > 14.0
    });
    s.once(|h| {
        let left = h.player.single().unwrap().4.now;
        h.check(left < 100.0, format!("it strikes, and leaves {left:.0} health"));
    });
    s.shot("5-attack");
    s.once(|h| {
        let me = h.player_id.single().unwrap();
        let all: Vec<Entity> =
            h.npcs.iter().filter(|n| n.1.role == Role::Strange).map(|n| n.0).collect();
        for who in all {
            h.commands.write_message(Hurt::new(who, me, 900.0));
        }
        let end = h.lore.passage.inside.as_ref().unwrap().end;
        h.put(end);
    });
    s.wait(1.5);
    s.once(|h| {
        let left = h.npcs.iter().filter(|n| n.1.role == Role::Strange && !n.4.dead).count();
        h.check(left == 0, "all of them can die");
    });
    let chest = |h: &Hands| {
        let mut all = h.loot.iter().filter(|l| l.3.as_str() == "Chest from Elsewhere");
        all.next().map(|l| l.1.translation).unwrap_or_default()
    };
    s.once(move |h| {
        let (end, at) = (h.lore.passage.inside.as_ref().unwrap().end, chest(h));
        h.put(at + (end - at).with_y(0.0).normalize() * 1.5);
    });
    s.press_e_at(move |h| chest(h) + Vec3::Y * 0.3);
    s.wait(0.2);
    s.shot("6-chest");
    s.tap(KeyCode::KeyF);
    s.once(|h| {
        let strange =
            |item: &Item| matches!(item, Item::Unique(u) if u.grade == Grade::Otherworldly);
        let found: Vec<Item> = h.bag.iter().map(|i| i.0).filter(strange).collect();
        h.check(found.len() == 2, "took what can't be found anywhere else");
        for item in &found {
            println!("  {}: {}", item.name(), item.about());
        }
        let arm = found.into_iter().find(|item| item.weapon().is_some());
        h.bag.equipped = arm;
    });
    s.wait(0.8);
    s.shot("7-in-hand");
    enter_portal(s, false, Some("8-way-back"));
    s.once(|h| {
        let here = h.at();
        let ok = !realm::beyond(here.x) && h.lore.passage.inside.is_none();
        h.check(ok, format!("back in the main world at {here:.0}"));
        let off = here.y - 0.9 - terrain::height(here.x, here.z);
        h.check(off.abs() < 0.5, format!("stands on the ground, {off:.2} m off"));
        let left = h.npcs.iter().filter(|n| realm::beyond(n.2.translation.x)).count();
        h.check(left == 0, "nobody is left behind");
        let friend = h.npcs.iter().find(|n| n.1.mind == Mind::Follow);
        let far = friend.map_or(f32::MAX, |n| n.2.translation.distance(here));
        h.check(far < 8.0, format!("the friend is back too, {far:.1} m away"));
    });
    s.shot("9-back");
    s.wait(2.0);
    s.once(|h| {
        let open = h.lore.portals.iter().count();
        h.check(open == 0, "the portal is gone");
        h.check(h.lore.unseen.is_empty(), "the main world can be seen again");
    });
    // Whoever dies there leaves nothing of it to the next life.
    step_through(s, 5, None);
    s.once(|h| {
        let me = h.player_id.single().unwrap();
        h.commands.write_message(Hurt::new(me, me, 5000.0));
    });
    s.until(|h, t| *h.screen.get() == Screen::Dead || t > 6.0);
    s.wait(1.0);
    s.shot("10-died-there");
    s.tap(KeyCode::Enter);
    s.wait(1.0);
    s.once(|h| {
        let menu = *h.screen.get() == Screen::Menu;
        let gone = h.npcs.iter().all(|n| n.1.role != Role::Strange);
        h.check(menu && gone && h.lore.passage.inside.is_none(), "the next life starts afresh");
    });
    s.shot("11-menu");
}

/// What several worlds look like, and how fast they are.
fn worlds(s: &mut Script) {
    for seed in 2..=5u64 {
        let name = |what: &str| -> &'static str { format!("{seed}-{what}").leak() };
        step_through(s, seed, None);
        let [a, b, c, d] = ["a-arrival", "b-way", "c-being", "d-end"].map(name);
        s.wait(1.0);
        s.once(move |h| {
            let realm = Realm::new(seed);
            println!("{seed}: {}, {:?}, flooded: {}", realm.name, realm.shape, realm.flooded);
            time_it(h, a);
        });
        s.shot(a);
        s.once(move |h| {
            let path = Realm::new(seed).path;
            h.put(path[path.len() * 2 / 5]);
        });
        let mut goal = None;
        s.until(move |h, t| {
            // Working it out takes longer than drawing a picture.
            let goal = goal.get_or_insert_with(|| {
                let path = Realm::new(seed).path;
                path[path.len() * 3 / 5] + Vec3::Y * 2.5
            });
            h.aim(*goal);
            t > 2.0
        });
        s.once(move |h| time_it(h, b));
        s.shot(b);
        s.once(|h| {
            let (one, at) = h.find(Role::Strange).unwrap();
            h.test.subject = Some(one);
            let far = 2.0 + 2.6 * h.npcs.get(one).unwrap().4.size.half;
            let p = at + Vec3::new(0.6, 0.0, 0.8) * far;
            h.put(on_ground(p.x, p.z));
        });
        s.until(|h, t| {
            if let Some(at) = h.subject_at() {
                h.aim(at + Vec3::Y * 0.2);
            }
            t > 1.6
        });
        s.once(|h| {
            let npc = h.npcs.get(h.test.subject.unwrap()).unwrap().1;
            println!("  {}", npc.name);
        });
        s.shot(c);
        s.once(move |h| {
            let path = Realm::new(seed).path;
            h.put(path[path.len() - 15]);
        });
        s.until(move |h, t| {
            let end = h.lore.passage.inside.as_ref().unwrap().end;
            h.aim(end + Vec3::Y * 2.0);
            t > 2.0
        });
        s.once(move |h| time_it(h, d));
        s.shot(d);
        enter_portal(s, false, None);
        s.once(|h| h.check(!realm::beyond(h.at().x), "back again"));
        s.wait(1.8);
    }
}

fn time_it(h: &mut Hands, name: &str) {
    let frame = h.diagnostics.get(&FrameTimeDiagnosticsPlugin::FRAME_TIME);
    // Only the last second, so that arriving here doesn't count.
    let times: Vec<f64> = frame.unwrap().values().copied().collect();
    let recent = &times[times.len().saturating_sub(40)..];
    let mean = recent.iter().sum::<f64>() / recent.len() as f64;
    println!("{name}: {mean:.1} ms per frame");
}

fn run(
    mut hands: Hands,
    mut motion: ResMut<AccumulatedMouseMotion>,
    time: Res<Time<Real>>,
    mut exit: MessageWriter<AppExit>,
) {
    // Someone moving the real mouse must not turn the player.
    motion.delta = Vec2::ZERO;
    hands.test.elapsed += time.delta_secs().min(0.1);
    let i = hands.test.at;
    if i == hands.test.steps.len() {
        hands.test.at += 1;
        // Let the last screenshot finish.
        return;
    }
    if i > hands.test.steps.len() {
        if hands.test.elapsed > 1.5 {
            let ok = hands.test.failures == 0;
            exit.write(if ok { AppExit::Success } else { AppExit::error() });
        }
        return;
    }
    let mut step: Step = std::mem::replace(&mut hands.test.steps[i], Box::new(|_, _| true));
    let elapsed = hands.test.elapsed;
    let done = step(&mut hands, elapsed);
    hands.test.steps[i] = step;
    if done {
        hands.test.at += 1;
        hands.test.elapsed = 0.0;
    }
}
