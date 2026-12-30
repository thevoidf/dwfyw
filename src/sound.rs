//! What can be heard: feet, muttering, and the place around you. There are no
//! recordings. Every sound is worked out here when the game starts.

use crate::{
    Layer, Screen,
    beast::Species,
    dialogue::Talk,
    interact::{Blocked, InteractSystems},
    mount::Voice,
    npc::{Npc, Role, Side},
    people::{Character, Step},
    player::Player,
    terrain::{self, Rng, smoothstep},
};
use avian3d::{math::*, prelude::*};
use bevy::{
    audio::{AudioSinkPlayback, SpatialScale, Volume},
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
};
use std::f32::consts::{PI, TAU};

const RATE: f32 = 32000.0;

pub fn plugin(app: &mut App) {
    app.init_resource::<Loudness>()
        .init_resource::<Heard>()
        .add_systems(Startup, |mut commands: Commands| {
            let work = AsyncComputeTaskPool::get().spawn(async { Clips::make() });
            commands.insert_resource(Making(work));
        })
        .add_systems(
            Update,
            (
                finish.run_if(resource_exists::<Making>),
                (mute, sample, tread, parry.after(InteractSystems), mutter, wings, surround)
                    .run_if(resource_exists::<Sounds>),
            ),
        );
}

/// What the settings say about sound. Levels are in tenths.
#[derive(Resource, Clone, Copy, Debug)]
pub struct Loudness {
    /// Feet, voices, blows and wings.
    pub fx: i32,
    /// Everything in `Around`.
    pub ambience: i32,
    /// Until M is pressed again.
    pub muted: bool,
    /// For playtests, whatever else is chosen.
    pub silent: bool,
}

impl Default for Loudness {
    fn default() -> Self {
        Self { fx: LOUDEST, ambience: LOUDEST, muted: false, silent: false }
    }
}

pub const LOUDEST: i32 = 10;

impl Loudness {
    pub fn fx(&self) -> f32 {
        self.factor(self.fx)
    }

    pub fn ambience(&self) -> f32 {
        self.factor(self.ambience)
    }

    fn factor(&self, level: i32) -> f32 {
        if self.muted || self.silent {
            return 0.0;
        }
        // Half as loud to the ear is much less than half as strong.
        (level as f32 / LOUDEST as f32).powi(2)
    }
}

/// What has been played so far, for playtests, which can't listen.
#[derive(Resource, Default, Debug)]
pub struct Heard {
    pub own_steps: u32,
    pub other_steps: u32,
    pub mutters: u32,
    /// Howls, roars and rattling bones.
    pub cries: u32,
    pub blocks: u32,
    /// Beats of a dragon's wings.
    pub flaps: u32,
    /// How loud each of the `Around` sounds is now.
    pub around: [f32; 5],
    pub underfoot: Option<Surface>,
}

/// What someone walks on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Grass,
    Leaves,
    Dirt,
    Sand,
    /// Boards and flagstones.
    Floor,
}

const SURFACES: [Surface; 5] =
    [Surface::Grass, Surface::Leaves, Surface::Dirt, Surface::Sand, Surface::Floor];

/// Sounds of the surroundings, which go on all the time at changing volumes.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Around {
    Wind,
    Rustle,
    Birds,
    Sea,
    /// What the air does behind portals.
    Hum,
}

const AROUND: [Around; 5] = [Around::Wind, Around::Rustle, Around::Birds, Around::Sea, Around::Hum];

/// Sounds before they become assets.
struct Clips {
    steps: Vec<Vec<f32>>,
    mutters: Vec<Vec<f32>>,
    cries: Vec<Vec<f32>>,
    /// A blow stopped with bare arms, and with a weapon.
    blocks: Vec<Vec<f32>>,
    flap: Vec<f32>,
    around: Vec<Vec<f32>>,
}

#[derive(Resource)]
struct Making(Task<Clips>);

#[derive(Resource)]
struct Sounds {
    /// Several for each surface.
    steps: Vec<Handle<AudioSource>>,
    mutters: Vec<Handle<AudioSource>>,
    /// In the order of `Cry`.
    cries: Vec<Handle<AudioSource>>,
    blocks: Vec<Handle<AudioSource>>,
    /// One beat of big wings.
    flap: Handle<AudioSource>,
    rng: Rng,
}

const STEPS_EACH: usize = 5;

/// What those have to say who don't speak.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cry {
    Howl,
    Growl,
    Roar,
    Rattle,
}

fn finish(
    mut commands: Commands,
    mut making: ResMut<Making>,
    mut sources: ResMut<Assets<AudioSource>>,
) {
    let Some(clips) = block_on(poll_once(&mut making.0)) else { return };
    let mut add = |clip: &Vec<f32>| sources.add(AudioSource { bytes: wav(clip).into() });
    for (kind, clip) in AROUND.into_iter().zip(&clips.around) {
        commands.spawn((
            Name::new("Surroundings"),
            kind,
            AudioPlayer::new(add(clip)),
            PlaybackSettings::LOOP.with_volume(Volume::SILENT),
        ));
    }
    commands.insert_resource(Sounds {
        flap: add(&clips.flap),
        steps: clips.steps.iter().map(&mut add).collect(),
        mutters: clips.mutters.iter().map(&mut add).collect(),
        cries: clips.cries.iter().map(&mut add).collect(),
        blocks: clips.blocks.iter().map(&mut add).collect(),
        rng: Rng::new(77),
    });
    commands.remove_resource::<Making>();
}

fn mute(keys: Res<ButtonInput<KeyCode>>, screen: Res<State<Screen>>, mut loud: ResMut<Loudness>) {
    // On the character screen, M may be part of a name.
    if *screen.get() == Screen::Playing && keys.just_pressed(KeyCode::KeyM) {
        loud.muted = !loud.muted;
    }
}

/// Lets those in the settings hear how loud they have made it.
fn sample(
    mut commands: Commands,
    mut sounds: ResMut<Sounds>,
    loud: Res<Loudness>,
    mut last: Local<Option<i32>>,
) {
    if last.replace(loud.fx).is_none_or(|last| last == loud.fx) {
        return;
    }
    let clip = sounds.blocks[1].clone();
    let volume = Volume::Linear(0.5 * loud.fx());
    let speed = sounds.rng.range(0.95, 1.05);
    let settings = PlaybackSettings::DESPAWN.with_volume(volume).with_speed(speed);
    commands.spawn((AudioPlayer::new(clip), settings));
}

fn underfoot(feet: Vec3) -> Surface {
    let (x, z) = (feet.x, feet.z);
    if feet.y > terrain::height(x, z) + 0.09 {
        Surface::Floor
    } else if terrain::sandy(x, z) > 0.5 {
        Surface::Sand
    } else if terrain::trodden(x, z) > 0.45 {
        Surface::Dirt
    } else if terrain::littered(x, z) > 0.4 {
        Surface::Leaves
    } else {
        Surface::Grass
    }
}

fn tread(
    mut commands: Commands,
    mut steps: MessageReader<Step>,
    people: Query<(&Transform, &LinearVelocity, &Character, Has<Player>)>,
    player: Query<&Transform, With<Player>>,
    mut sounds: ResMut<Sounds>,
    mut heard: ResMut<Heard>,
    loud: Res<Loudness>,
) {
    let Ok(me) = player.single() else { return steps.clear() };
    for &Step(who) in steps.read() {
        let Ok((at, velocity, body, mine)) = people.get(who) else { continue };
        if at.translation.distance(me.translation) > 24.0 {
            continue;
        }
        let surface = underfoot(at.translation - Vec3::Y * body.size.half);
        let kind = SURFACES.iter().position(|&s| s == surface).unwrap();
        let which = kind * STEPS_EACH + sounds.rng.index(STEPS_EACH);
        let clip = sounds.steps[which].clone();
        // Paws are quieter than boots and hooves.
        let light = if body.beast && body.size.half < 1.0 { 0.45 } else { 1.0 };
        let hurry = 0.6 + 0.4 * smoothstep(2.0, 7.0, velocity.length());
        let volume = Volume::Linear(if mine { 0.42 } else { 0.8 } * light * hurry * loud.fx());
        let speed = sounds.rng.range(0.92, 1.08);
        let settings = PlaybackSettings::DESPAWN.with_volume(volume).with_speed(speed);
        if mine {
            heard.own_steps += 1;
            heard.underfoot = Some(surface);
            commands.spawn((AudioPlayer::new(clip), settings));
        } else {
            heard.other_steps += 1;
            let settings = settings.with_spatial(true).with_spatial_scale(SpatialScale::new(0.3));
            commands.spawn((AudioPlayer::new(clip), settings, *at));
        }
    }
}

/// What a dragon does with its wings and its throat.
fn wings(
    mut commands: Commands,
    mut voices: MessageReader<Voice>,
    mut sounds: ResMut<Sounds>,
    mut heard: ResMut<Heard>,
    loud: Res<Loudness>,
) {
    for voice in voices.read() {
        let (clip, volume, speed) = match voice {
            Voice::Flap => {
                heard.flaps += 1;
                (sounds.flap.clone(), 0.55, sounds.rng.range(0.9, 1.1))
            }
            // Lower than a lion.
            Voice::Roar => {
                heard.cries += 1;
                (sounds.cries[Cry::Roar as usize].clone(), 0.7, 0.62)
            }
        };
        // It is right below the only one who rides it.
        let volume = Volume::Linear(volume * loud.fx());
        let settings = PlaybackSettings::DESPAWN.with_volume(volume).with_speed(speed);
        commands.spawn((AudioPlayer::new(clip), settings));
    }
}

/// Blows that were stopped.
fn parry(
    mut commands: Commands,
    mut blocked: MessageReader<Blocked>,
    people: Query<&Transform, With<Character>>,
    mut sounds: ResMut<Sounds>,
    mut heard: ResMut<Heard>,
    loud: Res<Loudness>,
) {
    for block in blocked.read() {
        let Ok(at) = people.get(block.who) else { continue };
        heard.blocks += 1;
        let speed = sounds.rng.range(0.9, 1.12);
        commands.spawn((
            AudioPlayer::new(sounds.blocks[block.armed as usize].clone()),
            PlaybackSettings::DESPAWN
                .with_volume(Volume::Linear(0.6 * loud.fx()))
                .with_speed(speed)
                .with_spatial(true)
                .with_spatial_scale(SpatialScale::new(0.3)),
            *at,
        ));
    }
}

/// People mumble to themselves now and then, and when they are talked to.
#[allow(clippy::too_many_arguments)]
fn mutter(
    mut commands: Commands,
    npcs: Query<(Entity, &Npc, &Character, &Transform)>,
    player: Query<&Transform, With<Player>>,
    talk: Res<Talk>,
    mut sounds: ResMut<Sounds>,
    mut heard: ResMut<Heard>,
    loud: Res<Loudness>,
    time: Res<Time<bevy::time::Real>>,
    virtual_time: Res<Time<Virtual>>,
    mut said: Local<String>,
    mut wait: Local<f32>,
) {
    let Ok(me) = player.single() else { return };
    let speaker = match &talk.0 {
        // Once for every line of a conversation.
        Some(talk) if *said != talk.line => {
            said.clone_from(&talk.line);
            Some(talk.npc)
        }
        Some(_) => None,
        None => {
            said.clear();
            *wait -= time.delta_secs();
            if *wait > 0.0 || virtual_time.is_paused() {
                return;
            }
            let near = npcs.iter().filter(|(_, npc, body, at)| {
                !body.dead
                    && (npc.foe.is_none()
                        || npc.role.undead()
                        || matches!(npc.side, Side::Beast | Side::Strange))
                    && npc.side != Side::Game
                    && at.translation.distance(me.translation)
                        < if npc.side == Side::Beast { 45.0 } else { 11.0 }
            });
            let near: Vec<Entity> = near.map(|n| n.0).collect();
            if near.is_empty() {
                // Look again soon, so that nobody passes by in silence.
                *wait = 0.5;
                return;
            }
            *wait = sounds.rng.range(2.5, 8.0);
            Some(near[sounds.rng.index(near.len())])
        }
    };
    let Some((_, npc, _, at)) = speaker.and_then(|who| npcs.get(who).ok()) else { return };
    let cry = match npc.role {
        Role::Beast(Species::Lion) => Some(Cry::Roar),
        Role::Beast(Species::Bear) => npc.foe.is_some().then_some(Cry::Roar),
        // They howl to each other, and growl at everyone else.
        Role::Beast(_) if npc.foe.is_none() => Some(Cry::Howl),
        Role::Beast(_) => Some(Cry::Growl),
        Role::Skeleton => Some(Cry::Rattle),
        Role::Strange => Some([Cry::Rattle, Cry::Growl, Cry::Howl][npc.name.len() % 3]),
        _ => None,
    };
    if let Some(cry) = cry {
        // Some of it carries far.
        let (volume, scale) = match cry {
            Cry::Howl | Cry::Roar => (1.0, 0.09),
            _ => (0.9, 0.3),
        };
        let mut speed = sounds.rng.range(0.9, 1.1);
        if npc.role == Role::Strange {
            // Familiar, but wrong.
            speed *= [0.45, 0.6, 1.7][npc.name.len() / 3 % 3];
        }
        heard.cries += 1;
        commands.spawn((
            AudioPlayer::new(sounds.cries[cry as usize].clone()),
            PlaybackSettings::DESPAWN
                .with_volume(Volume::Linear(volume * loud.fx()))
                .with_speed(speed)
                .with_spatial(true)
                .with_spatial_scale(SpatialScale::new(scale)),
            Transform::from_translation(at.translation),
        ));
        return;
    }
    // Everyone keeps their own voice.
    let voice = npc.name.bytes().fold(7u32, |sum, b| sum.wrapping_mul(31).wrapping_add(b as u32));
    let pitch = 0.82 + (voice % 97) as f32 / 97.0 * 0.75;
    let which = sounds.rng.index(MUTTERS);
    let clip = sounds.mutters[which].clone();
    // The dead have voices too, but slow and low ones.
    let pitch = if npc.role == Role::Zombie { 0.42 } else { pitch };
    let speed = pitch * sounds.rng.range(0.97, 1.03);
    let mouth = at.translation + Vec3::Y * 0.7;
    heard.mutters += 1;
    commands.spawn((
        AudioPlayer::new(clip),
        PlaybackSettings::DESPAWN
            .with_volume(Volume::Linear(0.85 * loud.fx()))
            .with_speed(speed)
            .with_spatial(true)
            .with_spatial_scale(SpatialScale::new(0.35)),
        Transform::from_translation(mouth),
    ));
}

/// How loud each sound of the surroundings should be at a place.
fn mix(at: Vec3, sheltered: bool) -> [f32; 5] {
    if crate::realm::beyond(at.x) {
        return [0.14, 0.0, 0.0, 0.0, 0.5];
    }
    let mut woods = 0.0;
    let mut dead = 0.0;
    for i in 0..9 {
        let p = at.xz() + Vec2::from_angle(i as f32 * 0.7) * if i == 0 { 0.0 } else { 15.0 };
        woods += terrain::forest(p.x, p.y) / 9.0;
        dead += terrain::withered(p.x, p.y) / 9.0;
    }
    let woods = smoothstep(0.03, 0.45, woods);
    let alive = 1.0 - 0.9 * smoothstep(0.35, 0.8, dead);
    let sea = if terrain::on_island(at.xz()) {
        // It is never far from there.
        0.62 + 0.38 * smoothstep(30.0, 62.0, at.xz().distance(terrain::ISLE.center))
    } else {
        1.0 - smoothstep(-203.0, -120.0, at.x)
    };
    let walls = if sheltered { 0.35 } else { 1.0 };
    [
        (0.40 - 0.12 * woods) * walls,
        (0.04 + 0.52 * woods * alive) * walls,
        // Nothing sings where the trees have died.
        (0.05 + 0.60 * woods) * alive * walls,
        (0.75 * sea * sea) * walls,
        0.0,
    ]
}

fn surround(
    camera: Single<&Transform, With<Camera3d>>,
    space: SpatialQuery,
    mut playing: Query<(&Around, &mut AudioSink)>,
    mut heard: ResMut<Heard>,
    loud: Res<Loudness>,
    time: Res<Time<bevy::time::Real>>,
) {
    let at = camera.translation;
    let above = SpatialQueryFilter::from_mask(Layer::World);
    let sheltered = space.cast_ray(at.real(), Dir3::Y, 9.0, true, &above).is_some();
    let goal = mix(at, sheltered);
    // Changes over a second or two, as you walk.
    let ease = 1.0 - (-1.4 * time.delta_secs()).exp();
    for (now, goal) in heard.around.iter_mut().zip(goal) {
        *now += (goal - *now) * ease;
    }
    for (kind, mut sink) in &mut playing {
        let i = AROUND.iter().position(|a| a == kind).unwrap();
        sink.set_volume(Volume::Linear(heard.around[i] * loud.ambience()));
    }
}

// ------------------------------------------------------------------ making

const MUTTERS: usize = 14;

impl Clips {
    fn make() -> Self {
        let steps = SURFACES.iter().flat_map(|&surface| {
            (0..STEPS_EACH).map(move |i| footstep(surface, &mut Rng::new(i as u64 + 40)))
        });
        std::thread::scope(|scope| {
            let around: [fn() -> Vec<f32>; 5] = [wind, rustle, birds, sea, hum];
            let around = around.map(|make| scope.spawn(make));
            Self {
                steps: steps.collect(),
                cries: vec![howl(), growl(), roar(), rattle()],
                blocks: vec![thud(), clang()],
                flap: flap(),
                mutters: (0..MUTTERS).map(|i| mumble(&mut Rng::new(i as u64 + 900))).collect(),
                around: around.into_iter().map(|job| job.join().unwrap()).collect(),
            }
        })
    }
}

/// Air pushed down by a wing.
fn flap() -> Vec<f32> {
    let mut rng = Rng::new(77);
    let (mut low, mut high) = (Band::new(95.0, 0.7), Band::new(420.0, 0.8));
    (0..(RATE * 0.55) as usize)
        .map(|i| {
            let t = i as f32 / RATE / 0.55;
            let air = rng.range(-1.0, 1.0);
            let swell = smoothstep(0.0, 0.32, t) * (1.0 - smoothstep(0.32, 1.0, t));
            (low.pass(air) * 3.4 + high.pass(air) * 0.8 * swell) * swell
        })
        .collect()
}

/// 16-bit mono, as a wav file.
fn wav(samples: &[f32]) -> Vec<u8> {
    let size = samples.len() as u32 * 2;
    let rate = RATE as u32;
    let mut file = Vec::with_capacity(44 + size as usize);
    file.extend(b"RIFF");
    file.extend((36 + size).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    file.extend([1u16, 1].iter().flat_map(|n| n.to_le_bytes()));
    file.extend([rate, rate * 2].iter().flat_map(|n| n.to_le_bytes()));
    file.extend([2u16, 16].iter().flat_map(|n| n.to_le_bytes()));
    file.extend(b"data");
    file.extend(size.to_le_bytes());
    file.extend(samples.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32000.0) as i16).to_le_bytes()));
    file
}

/// A filter that lets through what is near one pitch.
struct Band {
    b: f32,
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

impl Band {
    /// The higher `q` is, the narrower it is.
    fn new(pitch: f32, q: f32) -> Self {
        let w = TAU * pitch / RATE;
        let alpha = w.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        let a = [-2.0 * w.cos() / a0, (1.0 - alpha) / a0];
        Self { b: alpha / a0, a, x: [0.0; 2], y: [0.0; 2] }
    }

    fn pass(&mut self, x: f32) -> f32 {
        let y = self.b * (x - self.x[1]) - self.a[0] * self.y[0] - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

fn hiss(rng: &mut Rng) -> f32 {
    rng.range(-1.0, 1.0)
}

fn silence(seconds: f32) -> Vec<f32> {
    vec![0.0; (seconds * RATE) as usize]
}

/// Adds a burst of noise around one pitch, dying away over `fade` seconds.
fn burst(out: &mut [f32], rng: &mut Rng, at: f32, pitch: f32, q: f32, fade: f32, loud: f32) {
    let mut band = Band::new(pitch, q);
    let start = (at.max(0.0) * RATE) as usize;
    // Narrow bands let less through.
    let gain = loud * (q * 6000.0 / pitch).sqrt();
    for (i, sample) in out.iter_mut().skip(start).take((fade * 6.0 * RATE) as usize).enumerate() {
        let t = i as f32 / RATE;
        let rise = (t / (fade * 0.12)).min(1.0);
        *sample += band.pass(hiss(rng)) * rise * (-t / fade).exp() * gain;
    }
}

/// Adds a dull knock.
fn knock(out: &mut [f32], at: f32, pitch: f32, fade: f32, loud: f32) {
    let start = (at.max(0.0) * RATE) as usize;
    for (i, sample) in out.iter_mut().skip(start).take((fade * 6.0 * RATE) as usize).enumerate() {
        let t = i as f32 / RATE;
        let sweep = pitch * (t + 0.6 * fade * (1.0 - (-t / fade).exp()));
        *sample += (sweep * TAU).sin() * (t / 0.002).min(1.0) * (-t / fade).exp() * loud;
    }
}

fn level(mut clip: Vec<f32>, peak: f32) -> Vec<f32> {
    let most = clip.iter().fold(1e-6f32, |m, s| m.max(s.abs()));
    clip.iter_mut().for_each(|s| *s *= peak / most);
    clip
}

fn footstep(surface: Surface, rng: &mut Rng) -> Vec<f32> {
    let mut out = silence(0.42);
    let toe = rng.range(0.065, 0.10);
    // The heel comes down first, then the rest of the foot rolls after it.
    for (at, loud) in [(0.0, 1.0), (toe, rng.range(0.5, 0.75))] {
        let mut grains = |rng: &mut Rng, count: usize, spread: f32, low: f32, high: f32, loud| {
            for _ in 0..count {
                let when = at + spread * rng.unit() * rng.unit();
                let (pitch, fade) = (rng.range(low, high), rng.range(0.002, 0.007));
                let share = rng.range(0.3, 1.0);
                burst(&mut out, rng, when, pitch, 1.5, fade, loud * share);
            }
        };
        match surface {
            Surface::Grass => {
                grains(rng, 9, 0.12, 2200.0, 5200.0, 0.10 * loud);
                let pitch = rng.range(800.0, 1100.0);
                burst(&mut out, rng, at, pitch, 0.6, 0.040, 0.30 * loud);
                knock(&mut out, at, 78.0, 0.022, 0.35 * loud);
            }
            Surface::Leaves => {
                grains(rng, 34, 0.22, 2400.0, 7500.0, 0.42 * loud);
                burst(&mut out, rng, at, 3200.0, 0.5, 0.050, 0.22 * loud);
                knock(&mut out, at, 75.0, 0.020, 0.25 * loud);
            }
            Surface::Dirt => {
                grains(rng, 16, 0.13, 1500.0, 4600.0, 0.30 * loud);
                let pitch = rng.range(420.0, 560.0);
                burst(&mut out, rng, at, pitch, 0.7, 0.028, 0.50 * loud);
                knock(&mut out, at, 88.0, 0.024, 0.55 * loud);
            }
            Surface::Sand => {
                let pitch = rng.range(1100.0, 1500.0);
                burst(&mut out, rng, at, pitch, 0.5, 0.075, 0.40 * loud);
                burst(&mut out, rng, at + 0.02, 3600.0, 0.6, 0.050, 0.16 * loud);
                knock(&mut out, at, 66.0, 0.025, 0.20 * loud);
            }
            Surface::Floor => {
                let pitch = rng.range(1500.0, 2100.0);
                burst(&mut out, rng, at, pitch, 1.2, 0.008, 0.45 * loud);
                knock(&mut out, at, rng.range(135.0, 165.0), 0.034, 0.75 * loud);
                knock(&mut out, at, rng.range(290.0, 340.0), 0.016, 0.30 * loud);
            }
        }
    }
    let end = out.len();
    out.iter_mut()
        .rev()
        .take(end / 6)
        .enumerate()
        .for_each(|(i, s)| *s *= i as f32 * 6.0 / end as f32);
    level(out, 0.8)
}

/// A few syllables of nothing in particular, said into a beard.
fn mumble(rng: &mut Rng) -> Vec<f32> {
    // The pitches at which a mouth rings, for some vowels: uh, oh, eh, oo, ah, mm.
    const VOWELS: [[f32; 3]; 6] = [
        [560.0, 1180.0, 2400.0],
        [450.0, 860.0, 2350.0],
        [500.0, 1650.0, 2450.0],
        [340.0, 900.0, 2200.0],
        [660.0, 1100.0, 2450.0],
        [260.0, 1000.0, 2100.0],
    ];
    let count = 3 + rng.index(7);
    let mut plan = Vec::new();
    let mut at = 0.03;
    for i in 0..count {
        let long = rng.range(0.10, 0.21) * if i + 1 == count { 1.5 } else { 1.0 };
        plan.push((at, long, VOWELS[rng.index(6)], rng.range(0.55, 1.0), rng.range(-14.0, 16.0)));
        // Now and then a breath between words.
        at += long * 0.92 + if rng.unit() < 0.25 { rng.range(0.06, 0.16) } else { 0.0 };
    }
    let total = at + 0.25;
    let mut out = silence(total);
    let mut bands = [Band::new(500.0, 5.0), Band::new(1100.0, 7.0), Band::new(2400.0, 9.0)];
    let mut chest = Band::new(140.0, 0.7);
    let (mut phase, mut now) = (0.0f32, VOWELS[5]);
    let (mut volume, mut drift) = (0.0f32, 0.0f32);
    let question = rng.unit() < 0.25;
    for (i, sample) in out.iter_mut().enumerate() {
        let t = i as f32 / RATE;
        let syllable = plan.iter().rev().find(|s| s.0 <= t);
        let (mut want, mut lift) = (0.0, 0.0);
        if let Some(&(start, long, vowel, loud, bend)) = syllable {
            let u = (t - start) / long;
            if u < 1.0 {
                want = loud * (u * PI).sin().max(0.0).sqrt();
                lift = bend * (1.0 - u);
            }
            for (n, v) in now.iter_mut().zip(vowel) {
                *n += (v - *n) * 0.0011;
            }
        }
        volume += (want - volume) * 0.004;
        drift += (hiss(rng) - drift) * 0.0006;
        if i % 48 == 0 {
            for (band, (pitch, q)) in bands.iter_mut().zip(now.into_iter().zip([5.0, 7.0, 9.0])) {
                let fresh = Band::new(pitch, q);
                (band.a, band.b) = (fresh.a, fresh.b);
            }
        }
        // The voice sinks towards the end, unless it is asking something.
        let along = t / total;
        let end = if question { 22.0 * smoothstep(0.7, 1.0, along) } else { -20.0 * along };
        let pitch = 112.0 + end + lift + drift * 160.0;
        phase = (phase + pitch / RATE).fract();
        // The throat opens slowly and shuts fast.
        let throat = if phase < 0.62 { (phase / 0.62 * PI).sin().powi(2) } else { 0.0 };
        let source = throat - 0.31 + hiss(rng) * 0.05;
        let ring = bands[0].pass(source) * 2.6
            + bands[1].pass(source) * 1.1
            + bands[2].pass(source) * 0.35;
        *sample = (ring + chest.pass(source) * 0.35) * volume;
    }
    // Lips half shut.
    let mut soft = 0.0;
    out.iter_mut().for_each(|s| {
        soft += (*s - soft) * 0.30;
        *s = soft;
    });
    level(out, 0.75)
}

/// One long voice. `pitch` and `strength` change over its length, 0..1, and
/// `rough` is how much it breaks up.
fn voice(
    seed: u64,
    seconds: f32,
    pitch: impl Fn(f32) -> f32,
    strength: impl Fn(f32) -> f32,
    rough: f32,
    mouth: [(f32, f32, f32); 3],
) -> Vec<f32> {
    let mut rng = Rng::new(seed);
    let mut out = silence(seconds);
    let mut bands = mouth.map(|(pitch, q, _)| Band::new(pitch, q));
    let (mut phase, mut shake, mut slow) = (0.0f32, 0.0f32, 0.0f32);
    let count = out.len() as f32;
    for (i, sample) in out.iter_mut().enumerate() {
        let u = i as f32 / count;
        shake += (hiss(&mut rng) - shake) * 0.012;
        slow += (hiss(&mut rng) - slow) * 0.0015;
        let now = pitch(u) * (1.0 + slow * 0.5 + shake * rough * 1.6);
        phase = (phase + now / RATE).fract();
        let throat = if phase < 0.6 { (phase / 0.6 * PI).sin().powi(2) } else { 0.0 };
        let source = (throat - 0.3) * (1.0 + shake * rough * 9.0) + hiss(&mut rng) * 0.25 * rough;
        let ring = bands.iter_mut().zip(mouth).map(|(b, m)| b.pass(source) * m.2).sum::<f32>();
        *sample = ring * strength(u);
    }
    level(out, 0.8)
}

fn howl() -> Vec<f32> {
    let pitch = |u: f32| {
        let rise = 290.0 + 250.0 * smoothstep(0.0, 0.18, u);
        rise - 60.0 * smoothstep(0.3, 0.55, u) - 190.0 * smoothstep(0.72, 1.0, u)
    };
    let strength = |u: f32| smoothstep(0.0, 0.12, u) * (1.0 - smoothstep(0.65, 1.0, u));
    let mouth = [(480.0, 3.0, 2.0), (950.0, 5.0, 0.5), (1500.0, 6.0, 0.12)];
    let mut out = voice(21, 3.4, pitch, strength, 0.05, mouth);
    // The hills answer.
    let d = (0.31 * RATE) as usize;
    out.extend(silence(0.8));
    for i in d..out.len() {
        out[i] += out[i - d] * 0.25;
    }
    level(out, 0.7)
}

fn growl() -> Vec<f32> {
    let strength = |u: f32| smoothstep(0.0, 0.15, u) * (1.0 - smoothstep(0.7, 1.0, u));
    let mouth = [(280.0, 2.0, 1.6), (700.0, 3.0, 1.0), (1700.0, 3.0, 0.35)];
    voice(22, 1.5, |u| 62.0 + 16.0 * (u * PI).sin(), strength, 1.0, mouth)
}

fn roar() -> Vec<f32> {
    let pitch = |u: f32| 74.0 + 70.0 * smoothstep(0.0, 0.2, u) - 78.0 * smoothstep(0.35, 1.0, u);
    let strength = |u: f32| smoothstep(0.0, 0.16, u) * (1.0 - smoothstep(0.45, 1.0, u)).powi(2);
    let mouth = [(230.0, 1.4, 2.2), (520.0, 2.0, 1.5), (1150.0, 2.5, 0.5)];
    voice(23, 2.6, pitch, strength, 0.8, mouth)
}

/// Dry bones knocking against each other.
fn rattle() -> Vec<f32> {
    let mut rng = Rng::new(24);
    let mut out = silence(1.1);
    let mut at = 0.01;
    while at < 0.8 {
        let (pitch, loud) = (rng.range(900.0, 2600.0), rng.range(0.3, 1.0));
        burst(&mut out, &mut rng, at, pitch, 6.0, 0.007, loud);
        knock(&mut out, at, pitch * 0.5, 0.009, loud * 0.5);
        at += rng.range(0.025, 0.11);
    }
    level(out, 0.7)
}

/// An arm in the way of a blow.
fn thud() -> Vec<f32> {
    let mut out = silence(0.3);
    burst(&mut out, &mut Rng::new(31), 0.0, 420.0, 1.2, 0.02, 0.6);
    knock(&mut out, 0.0, 95.0, 0.045, 1.0);
    level(out, 0.7)
}

/// Iron on iron. The pitches don't fit together, as in anything that isn't
/// meant to ring.
fn clang() -> Vec<f32> {
    let mut out = silence(0.8);
    burst(&mut out, &mut Rng::new(32), 0.0, 3800.0, 1.5, 0.008, 0.8);
    knock(&mut out, 0.0, 180.0, 0.03, 0.7);
    for (pitch, fade, loud) in
        [(1130.0, 0.11, 0.45), (1790.0, 0.09, 0.40), (2870.0, 0.07, 0.30), (4310.0, 0.04, 0.22)]
    {
        knock(&mut out, 0.0, pitch, fade, loud);
    }
    level(out, 0.7)
}

const BLEND: f32 = 2.0;

/// Makes the end run into the beginning, so that it can go round for ever.
fn looped(clip: Vec<f32>) -> Vec<f32> {
    let blend = (BLEND * RATE) as usize;
    let length = clip.len() - blend;
    let mut out = clip[..length].to_vec();
    for i in 0..blend {
        let t = i as f32 / blend as f32;
        out[i] = clip[i] * t.sqrt() + clip[length + i] * (1.0 - t).sqrt();
    }
    out
}

/// Slow changes between 0 and 1, about once every `every` seconds.
struct Drift {
    from: f32,
    to: f32,
    at: f32,
    every: f32,
}

impl Drift {
    fn new(every: f32, rng: &mut Rng) -> Self {
        Self { from: rng.unit(), to: rng.unit(), at: 0.0, every }
    }

    fn next(&mut self, rng: &mut Rng) -> f32 {
        self.at += 1.0 / (RATE * self.every);
        if self.at >= 1.0 {
            self.at = 0.0;
            self.from = self.to;
            self.to = rng.unit();
        }
        self.from + (self.to - self.from) * smoothstep(0.0, 1.0, self.at)
    }
}

fn wind() -> Vec<f32> {
    let mut rng = Rng::new(1);
    let mut out = silence(24.0 + BLEND);
    let (mut gust, mut howl) = (Drift::new(3.1, &mut rng), Drift::new(1.7, &mut rng));
    let (mut low, mut lower) = (0.0, 0.0);
    let mut whistle = Band::new(480.0, 3.0);
    for (i, sample) in out.iter_mut().enumerate() {
        let (strength, bend) = (gust.next(&mut rng), howl.next(&mut rng));
        let noise = hiss(&mut rng);
        if i % 64 == 0 {
            let fresh = Band::new(330.0 + 330.0 * bend, 3.0);
            (whistle.a, whistle.b) = (fresh.a, fresh.b);
        }
        low += (noise - low) * (0.02 + 0.05 * strength);
        lower += (low - lower) * 0.10;
        *sample = lower * (0.35 + strength) * 2.2 + whistle.pass(noise) * strength * strength * 0.5;
    }
    level(looped(out), 0.7)
}

/// Low notes that don't quite agree with each other, and now and then a high one.
fn hum() -> Vec<f32> {
    let mut rng = Rng::new(9);
    let mut out = silence(26.0 + BLEND);
    let notes = [55.0, 55.4, 82.1, 110.7, 164.4, 233.5];
    let mut drifts: Vec<Drift> =
        notes.iter().map(|_| Drift::new(rng.range(1.5, 4.0), &mut rng)).collect();
    let mut phases = [0.0f32; 6];
    for sample in &mut out {
        for (i, (phase, drift)) in phases.iter_mut().zip(&mut drifts).enumerate() {
            let swell = drift.next(&mut rng);
            *phase = (*phase + notes[i] * (1.0 + 0.006 * swell) / RATE).fract();
            let loud =
                if i < 2 { 0.5 + 0.5 * swell } else { swell * swell / (1.0 + i as f32 * 0.3) };
            *sample += (*phase * TAU).sin() * loud;
        }
    }
    level(looped(out), 0.55)
}

fn rustle() -> Vec<f32> {
    let mut rng = Rng::new(2);
    let mut out = silence(22.0 + BLEND);
    let (mut gust, mut flutter) = (Drift::new(2.3, &mut rng), Drift::new(0.16, &mut rng));
    let mut bands = [Band::new(2600.0, 0.6), Band::new(5200.0, 0.7)];
    for sample in &mut out {
        let strength = gust.next(&mut rng);
        let shiver = 0.55 + 0.45 * flutter.next(&mut rng);
        let noise = hiss(&mut rng);
        // Single leaves ticking against each other.
        let tick = if rng.unit() < 0.0012 * (0.2 + strength) { hiss(&mut rng) * 9.0 } else { 0.0 };
        let sound = bands[0].pass(noise + tick) + 0.8 * bands[1].pass(noise + tick);
        *sample = sound * (0.10 + strength * strength) * shiver;
    }
    level(looped(out), 0.7)
}

fn birds() -> Vec<f32> {
    let mut rng = Rng::new(3);
    let long = 40.0;
    let mut out = silence(long + BLEND);
    // One note, sliding from one pitch to another.
    let mut note = |at: f32, long: f32, from: f32, to: f32, wobble: f32, loud: f32| {
        let mut phase = 0.0f32;
        for (i, sample) in
            out.iter_mut().skip((at * RATE) as usize).take((long * RATE) as usize).enumerate()
        {
            let u = i as f32 / (long * RATE);
            let shake = 1.0 + wobble * (u * long * 38.0 * TAU).sin();
            phase += from.lerp(to, u) * shake / RATE;
            let tone = (phase * TAU).sin() + 0.18 * (phase * TAU * 2.0).sin();
            *sample += tone * (u * PI).sin().powf(0.7) * loud;
        }
    };
    let mut at = 0.4;
    while at < long - 2.5 {
        // Some sit close by, most are further off.
        let loud = 0.05 + 0.5 * rng.unit().powi(3);
        let p = rng.range(0.9, 1.12);
        match rng.index(6) {
            // A tit: two notes, over and over.
            0 => {
                for i in 0..3 + rng.index(3) {
                    let t = at + i as f32 * 0.30;
                    note(t, 0.10, 5200.0 * p, 5000.0 * p, 0.0, loud * 0.8);
                    note(t + 0.13, 0.12, 3900.0 * p, 3800.0 * p, 0.0, loud * 0.8);
                }
            }
            // A finch running down and ending with a flourish.
            1 => {
                for i in 0..9 {
                    let f = (4600.0 - 230.0 * i as f32) * p;
                    note(at + i as f32 * 0.085, 0.065, f * 1.12, f * 0.9, 0.0, loud * 0.7);
                }
                note(at + 0.80, 0.20, 2700.0 * p, 4100.0 * p, 0.02, loud);
            }
            // A blackbird, low and in no hurry.
            2 | 3 => {
                let mut t = at;
                for _ in 0..4 + rng.index(3) {
                    let f = rng.range(1700.0, 2700.0) * p;
                    let long = rng.range(0.10, 0.26);
                    note(t, long, f, f * rng.range(0.82, 1.22), 0.012, loud);
                    t += long + rng.range(0.02, 0.09);
                }
                note(t, 0.12, 5200.0 * p, 6300.0 * p, 0.03, loud * 0.35);
            }
            // A wren's trill.
            4 => {
                for i in 0..16 {
                    let f = 4900.0 * p;
                    note(at + i as f32 * 0.058, 0.040, f * 1.1, f * 0.93, 0.0, loud * 0.6);
                }
            }
            // A cuckoo, always far away.
            _ => {
                for i in 0..2 + rng.index(3) {
                    let t = at + i as f32 * 1.05;
                    if t < long - 1.2 {
                        note(t, 0.17, 668.0, 655.0, 0.0, 0.10);
                        note(t + 0.33, 0.26, 545.0, 532.0, 0.0, 0.11);
                    }
                }
            }
        }
        at += rng.range(0.5, 2.6);
    }
    // The wood answers.
    for (delay, share) in [(0.083, 0.28), (0.151, 0.20), (0.262, 0.12)] {
        let d = (delay * RATE) as usize;
        for i in d..out.len() {
            out[i] += out[i - d] * share;
        }
    }
    level(looped(out), 0.7)
}

fn sea() -> Vec<f32> {
    let mut rng = Rng::new(4);
    let long = 31.0;
    let mut out = silence(long + BLEND);
    // When each wave breaks, and how big it is.
    let mut waves = Vec::new();
    let mut at = -3.0;
    while at < long + BLEND {
        waves.push((at, rng.range(0.5, 1.0)));
        at += rng.range(3.6, 6.2);
    }
    let (mut low, mut mid) = (0.0, 0.0);
    let mut fizz = Band::new(3800.0, 0.5);
    for (i, sample) in out.iter_mut().enumerate() {
        let t = i as f32 / RATE;
        let (mut swell, mut foam) = (0.10, 0.02);
        for &(at, size) in &waves {
            let u = t - at;
            if u > 0.0 && u < 9.0 {
                swell += size * smoothstep(0.0, 1.3, u) * (-(u - 1.0).max(0.0) / 1.1).exp();
                foam += size * smoothstep(0.9, 1.9, u) * (-(u - 1.6).max(0.0) / 1.5).exp();
            }
        }
        let noise = hiss(&mut rng);
        low += (noise - low) * 0.035;
        mid += (noise - mid) * 0.16;
        *sample = low * swell * 2.4 + mid * swell * 0.35 + fizz.pass(noise) * foam * 0.45;
    }
    level(looped(out), 0.75)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loudness(clip: &[f32]) -> f32 {
        (clip.iter().map(|s| s * s).sum::<f32>() / clip.len() as f32).sqrt()
    }

    #[test]
    fn each_level_only_changes_its_own_sounds() {
        let normal = Loudness::default();
        assert_eq!((normal.fx(), normal.ambience()), (1.0, 1.0));
        let quiet = Loudness { fx: 0, ambience: 5, ..normal };
        assert_eq!((quiet.fx(), quiet.ambience()), (0.0, 0.25));
        let muted = Loudness { muted: true, ..normal };
        assert_eq!((muted.fx(), muted.ambience()), (0.0, 0.0));
    }

    #[test]
    fn every_sound_can_be_heard_and_none_is_broken() {
        let clips = Clips::make();
        assert_eq!(clips.steps.len(), SURFACES.len() * STEPS_EACH);
        for clip in clips
            .steps
            .iter()
            .chain(&clips.mutters)
            .chain(&clips.cries)
            .chain(&clips.blocks)
            .chain(&clips.around)
        {
            assert!(clip.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
            assert!(loudness(clip) > 0.01, "too quiet: {}", loudness(clip));
        }
        // No click where they start again.
        for clip in &clips.around {
            let jump = (clip[0] - clip[clip.len() - 1]).abs();
            let usual = clip.windows(2).map(|w| (w[0] - w[1]).abs()).fold(0.0, f32::max);
            assert!(jump <= usual, "jumps by {jump}");
        }
    }

    #[test]
    fn the_surroundings_sound_like_where_you_are() {
        let hear = |x: f32, z: f32| mix(terrain::on_ground(x, z), false);
        // The usual sound among trees in the first forest.
        let trees = (-110..-30).step_by(3).flat_map(|x| (-50..50).step_by(3).map(move |z| (x, z)));
        let mut trees: Vec<_> = trees
            .map(|(x, z)| (x as f32, z as f32))
            .filter(|p| terrain::forest(p.0, p.1) > 0.4)
            .map(|p| hear(p.0, p.1))
            .collect();
        trees.sort_by(|a, b| a[2].total_cmp(&b[2]));
        let woods = trees[trees.len() / 2];
        let (beach, city) = (hear(-200.0, 14.0), hear(192.0, 0.0));
        assert!(woods[2] > 0.3 && woods[1] > 0.25, "a silent forest: {woods:?}");
        assert!(beach[3] > 0.4 && woods[3] < 0.1, "{beach:?} {woods:?}");
        assert!(city[2] < woods[2] / 3.0 && city[3] == 0.0, "{city:?}");
    }
}
