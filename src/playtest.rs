//! Scripted play sessions, for checking the real game without a person.
//!
//! A script feeds fake key presses into the normal input systems, checks that
//! they have the expected effect and saves screenshots along the way. The
//! process exits with an error if any check fails.

use crate::{
    Screen,
    buildings::Buildings,
    dialogue::{Choice, Talk},
    events::{Director, Event},
    interact::{Choppable, Health, Loot, Mineable, Pickup, Target},
    items::{Inventory, Item},
    magic::{Magic, Spell},
    menu::Seed,
    npc::{self, Npc, Role, Side},
    people::Character,
    player::{Controls, Panel, Player, View},
    sound::{Heard, Loudness},
    story::Story,
    terrain::{self, CAMP, RUIN, VILLAGE, on_ground},
    world,
};
use avian3d::{
    math::ToRealPrecision,
    prelude::{LinearVelocity, SpatialQuery, SpatialQueryFilter},
};
use bevy::{
    app::ScheduleRunnerPlugin,
    camera::{ImageRenderTarget, RenderTarget, ShadowLodOrigin},
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    ecs::system::SystemParam,
    input::{
        ButtonState, InputSystems,
        keyboard::{Key, KeyboardInput},
        mouse::AccumulatedMouseMotion,
    },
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
        "arms" => arms(&mut script),
        "sounds" => sounds(&mut script),
        "doors" => doors(&mut script),
        "views" => views(&mut script),
        _ => panic!("unknown scenario {scenario}"),
    }
    let full = scenario == "views";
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
            .insert_resource(Loudness(0.0))
            .insert_resource(Seed(Some(2024)))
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
struct Lore<'w> {
    magic: Res<'w, Magic>,
    heard: Res<'w, Heard>,
    buildings: Res<'w, Buildings>,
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
    lore: Lore<'w>,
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
        self.npcs.iter().find(|n| n.1.role == role && !n.4.dead).map(|n| (n.0, n.2.translation))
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
                npc::hold_still(&mut h.npcs.get_mut(entity).unwrap().1);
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
            let ok = h.controls.panel == Panel::Talk;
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

    /// Stands next to the nearest one of an item, and takes it.
    fn fetch(&mut self, wanted: Item) {
        self.take(wanted.name(), move |_, item, _| item == wanted);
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
            let ok = now == h.test.count + 1;
            h.check(ok, format!("took the {what}"));
        });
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
    for (code, c) in [(KeyCode::KeyR, "R"), (KeyCode::KeyO, "o"), (KeyCode::KeyK, "k")] {
        s.type_key(code, Key::Character(c.into()), Some(c));
    }
    s.type_key(KeyCode::ArrowDown, Key::ArrowDown, None);
    for _ in 0..6 {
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
        let down = t > 1.8 && h.target.0 != Some(tree.0);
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
    s.tap(KeyCode::KeyA);
    s.until(|h, t| {
        // Move down the list to the pickaxe.
        let row = h.bag.iter().position(|(item, _)| item == Item::StonePickaxe);
        h.check(row.is_some(), "made a pickaxe");
        let _ = t;
        true
    });
    s.tap(KeyCode::KeyS);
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
    s.tap(KeyCode::KeyC);
    for _ in 0..5 {
        s.tap(KeyCode::KeyS);
    }
    s.tap(KeyCode::KeyE);
    s.tap(KeyCode::Tab);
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

/// Getting arms, armour and spells with nothing to start from, and the king.
fn arms(s: &mut Script) {
    s.once(|h| *h.bag = Inventory::default());
    s.talk_to(Role::Smith);
    s.say(Choice::AskArms);
    s.say(Choice::Bye);
    s.look_into(world::smithy() * Vec3::new(0.0, 1.0, 5.4), world::smithy() * Vec3::Y, "1-smithy");
    for item in [Item::IronSword, Item::Gambeson, Item::IronHelm] {
        s.fetch(item);
    }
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
    s.fetch(Item::Book(Spell::Fire));
    s.fetch(Item::Book(Spell::Gust));
    for _ in 0..2 {
        s.tap(KeyCode::Tab);
        s.once(|h| {
            // Books come after the sword and the armour.
            let known = h.lore.magic.known.len();
            let books = h.bag.iter().position(|(item, _)| matches!(item, Item::Book(_)));
            h.test.row = books.unwrap_or(0) + known;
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
        h.check(known == [Spell::Fire, Spell::Gust], format!("learnt {known:?}"));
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
    s.tap(KeyCode::KeyR);
    s.once(|h| {
        let chosen = h.lore.magic.chosen();
        h.check(chosen == Some(Spell::Fire), "changed the spell to fire");
    });
    let (mut shots, mut seen, mut before) = (0, false, None);
    s.until(move |h, t| {
        let here = h.at();
        let foe = h
            .npcs
            .iter()
            .filter(|n| {
                n.1.side == Side::Bandit && !n.4.dead && n.1.group >= npc::FIRST_EVENT_GROUP
            })
            .map(|n| (n.2.translation, n.3.now))
            .min_by(|a, b| a.0.distance(here).total_cmp(&b.0.distance(here)));
        h.player.single_mut().unwrap().4.now = 100.0;
        if let Some((at, health)) = foe {
            before = before.or(Some(health));
            seen |= before.is_some_and(|b| health < b - 20.0);
            h.aim(at + Vec3::Y * 0.2);
        }
        h.mouse.release(MouseButton::Right);
        if t > shots as f32 * 0.8 + 0.3 {
            h.mouse.press(MouseButton::Right);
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
            h.mouse.release(MouseButton::Right);
            let power = h.lore.magic.power;
            h.check(seen, format!("fire burns, and {power:.0} power is left"));
        }
        done
    });
    // Now the king.
    s.once(|h| {
        for (_, mut npc, ..) in &mut h.npcs {
            if npc.group >= npc::FIRST_EVENT_GROUP {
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
        ("the road", -118.0, -2.5, Vec3::NEG_X, Some(Surface::Dirt)),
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
            let [wind, rustle, birds, sea] = h.lore.heard.around;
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
        let bandits = h.npcs.iter().filter(|n| n.1.group >= npc::FIRST_EVENT_GROUP).count();
        h.check(bandits >= 2, format!("{bandits} robbers turned up"));
        if let Some(i) = h.says(Choice::Refuse) {
            h.keys.press(DIGITS[i]);
        }
    });
    s.wait(0.1);
    s.once(|h| DIGITS.iter().for_each(|&d| h.keys.release(d)));
    let mut wounded = false;
    let mut pictured = false;
    s.until(move |h, t| {
        let here = h.at();
        let foe = h
            .npcs
            .iter()
            .filter(|n| {
                n.1.side == Side::Bandit && !n.4.dead && n.1.group >= npc::FIRST_EVENT_GROUP
            })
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
        let coins = h.bag.count(Item::Coin);
        h.check(coins > 10, format!("searched a body and have {coins} coins"));
        // Now lose a fight: death ends the game, and a new one is different.
        h.player.single_mut().unwrap().4.now = 1.0;
        h.director.force = Some(Event::Chase);
    });
    s.until(|h, t| {
        // Let the hunters turn on us, and don't fight back.
        let Ok(me) = h.player_id.single() else { return true };
        for (_, mut npc, _, _, body) in &mut h.npcs {
            if npc.side == Side::Bandit && npc.group >= npc::FIRST_EVENT_GROUP && !body.dead {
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
        h.check((34..46).contains(&people), format!("{people} people in the new world"));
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

fn events(s: &mut Script) {
    // The rest go on in peace, so only one bandit fight can interfere.
    for (event, choice, name) in [
        (Event::Traveller, Choice::Life, "1-traveller"),
        (Event::Peddler, Choice::Wares, "2-peddler"),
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
            .filter(|n| n.1.side == Side::Bandit && n.1.group >= npc::FIRST_EVENT_GROUP)
            .count();
        if t > 1.0 {
            h.check(bandits == 2, "a fugitive is being chased");
        }
        t > 1.0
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
    ] {
        s.once(move |h| h.put(from - Vec3::Y * 1.7));
        s.until(move |h, t| {
            h.aim(to);
            // Time for the grass around here to grow.
            t > 2.0
        });
        s.once(move |h| {
            let frame = h.diagnostics.get(&FrameTimeDiagnosticsPlugin::FRAME_TIME);
            // Only the last second, so that arriving here doesn't count.
            let times: Vec<f64> = frame.unwrap().values().copied().collect();
            let recent = &times[times.len().saturating_sub(40)..];
            let mean = recent.iter().sum::<f64>() / recent.len() as f64;
            println!("{name}: {mean:.1} ms per frame");
        });
        s.shot(name);
    }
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
