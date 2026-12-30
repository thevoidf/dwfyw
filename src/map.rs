//! The map among the belongings. It is painted once, from the land itself, so
//! that it always shows what is really there.

use crate::{
    Screen, lands,
    people::Character,
    player::Player,
    portal::{Passage, Portal},
    story::Story,
    terrain::{
        self, ABBEY, BOG, BRIDGE, CITY, CORNER, Crop, HARBOUR, HOSPICE, HUNTERS, ISLE, MANOR,
        MARKET, MINE, MINERS, ORCHARD, Rng, Season, TALL, VILLAGE, WIDE, height, smoothstep,
    },
    world,
};
use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

pub fn plugin(app: &mut App) {
    app.add_systems(OnExit(Screen::Loading), make)
        .add_systems(Update, point.after(crate::interact::InteractSystems))
        .add_observer(unfold);
}

/// Points of the picture for each metre.
const FINE: usize = 2;
const SIZE: [usize; 2] = [WIDE * FINE, TALL * FINE];
/// How wide the map is for its height.
const SHAPE: f32 = WIDE as f32 / TALL as f32;
/// Points across the arrow's picture.
const ARROW: usize = 64;
const INK: Color = Color::srgb(0.13, 0.08, 0.04);

/// What to write near which place, and how far from its middle.
const NAMES: [(&terrain::Site, &str, Vec2); 11] = [
    (&CITY, "City", Vec2::new(0.0, 42.0)),
    (&ISLE, "Island", Vec2::new(0.0, 60.0)),
    (&ORCHARD, "Orchard Village", Vec2::new(-10.0, 26.0)),
    (&ABBEY, "Abbey", Vec2::new(40.0, -8.0)),
    (&MARKET, "Market Town", Vec2::new(-6.0, 32.0)),
    (&HARBOUR, "Harbour", Vec2::new(-4.0, 20.0)),
    (&MANOR, "Manor", Vec2::new(0.0, 16.0)),
    (&HUNTERS, "Hunters' Village", Vec2::new(0.0, 24.0)),
    (&MINERS, "Miners' Town", Vec2::new(0.0, 26.0)),
    (&MINE, "Silver Mine", Vec2::new(0.0, 12.0)),
    (&HOSPICE, "Hospice", Vec2::new(0.0, 14.0)),
];

/// Where to write the names of the lands, away from everything else.
const LANDS: [(Season, Vec2); 4] = [
    (Season::Spring, Vec2::new(-60.0, -322.0)),
    (Season::Summer, Vec2::new(-90.0, 166.0)),
    (Season::Fall, Vec2::new(210.0, 160.0)),
    (Season::Winter, Vec2::new(200.0, -350.0)),
];

#[derive(Resource)]
struct Pictures {
    map: Handle<Image>,
    arrow: Handle<Image>,
}

/// Turns into the map, wherever it is put.
#[derive(Component)]
pub struct Chart;

/// The arrow where the player is.
#[derive(Component)]
pub struct Here;

/// Where a portal is open.
#[derive(Component)]
struct Gate;

/// How far a point is from the left and the top of the map, 0..1.
pub fn on_map(p: Vec2) -> Vec2 {
    (p - CORNER) / Vec2::new(WIDE as f32, TALL as f32)
}

fn make(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let picture = |size: [usize; 2], data| {
        let extent =
            Extent3d { width: size[0] as u32, height: size[1] as u32, depth_or_array_layers: 1 };
        let format = TextureFormat::Rgba8UnormSrgb;
        Image::new(extent, TextureDimension::D2, data, format, RenderAssetUsages::RENDER_WORLD)
    };
    commands.insert_resource(Pictures {
        map: images.add(picture(SIZE, paint())),
        arrow: images.add(picture([ARROW; 2], arrow())),
    });
}

/// An arrowhead that points up, with a dark edge.
fn arrow() -> Vec<u8> {
    let half = ARROW as f32 / 2.0;
    let pixel = |i: usize| {
        let p = Vec2::new((i % ARROW) as f32 + 0.5, (i / ARROW) as f32 + 0.5) / half - 1.0;
        // Its sides, and the notch at the back.
        let side = Vec2::new(0.90, -0.42).normalize().dot(Vec2::new(p.x.abs(), p.y + 0.95));
        let back = Vec2::new(-0.45, 0.9).normalize().dot(Vec2::new(p.x.abs(), p.y - 0.42));
        let out = side.max(back);
        let color =
            Vec3::new(0.78, 0.07, 0.04).lerp(Vec3::splat(0.98), smoothstep(-0.17, -0.13, out));
        let color = color.lerp(Vec3::new(0.10, 0.03, 0.02), smoothstep(-0.07, -0.03, out));
        let c = color.extend(1.0 - smoothstep(-0.03, 0.01, out)) * 255.0;
        [c.x as u8, c.y as u8, c.z as u8, c.w as u8]
    };
    (0..ARROW * ARROW).flat_map(pixel).collect()
}

fn paint() -> Vec<u8> {
    let [wide, tall] = SIZE;
    let mut colors = vec![Vec3::ZERO; wide * tall];
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    let rows = tall.div_ceil(workers);
    std::thread::scope(|scope| {
        for (n, part) in colors.chunks_mut(rows * wide).enumerate() {
            scope.spawn(move || {
                for (i, color) in part.iter_mut().enumerate() {
                    let at = Vec2::new((i % wide) as f32, (n * rows + i / wide) as f32);
                    let p = CORNER + (at + 0.5) / FINE as f32;
                    *color = ground(p.x, p.y);
                }
            });
        }
    });
    let mut canvas = Canvas(colors);
    plant(&mut canvas);
    build(&mut canvas);
    // As if it were drawn on old paper.
    let paper = Vec3::new(0.86, 0.76, 0.58);
    let aged =
        |color: Vec3| (color.lerp(paper, 0.20) * 255.0).clamp(Vec3::ZERO, Vec3::splat(255.0));
    canvas.0.into_iter().map(aged).flat_map(|c| [c.x as u8, c.y as u8, c.z as u8, 255]).collect()
}

/// Colour of the bare land or the sea, in sRGB as all colours here.
fn ground(x: f32, z: f32) -> Vec3 {
    let deep = height(x, z);
    let ink = Vec3::new(0.25, 0.20, 0.14);
    if deep < 0.0 {
        let water = Vec3::new(0.60, 0.74, 0.71)
            .lerp(Vec3::new(0.40, 0.57, 0.60), smoothstep(0.0, 6.0, -deep));
        return ink.lerp(water, smoothstep(0.0, 0.12, -deep));
    }
    let share = |season: Season| season.share(x, z);
    let mut color = Vec3::new(0.58, 0.63, 0.36)
        .lerp(Vec3::new(0.54, 0.72, 0.34), share(Season::Spring))
        .lerp(Vec3::new(0.77, 0.73, 0.40), share(Season::Summer))
        .lerp(Vec3::new(0.77, 0.58, 0.32), share(Season::Fall).max(terrain::autumn(x, z) * 0.5))
        .lerp(Vec3::new(0.55, 0.49, 0.42), terrain::withered(x, z) * 0.7)
        .lerp(Vec3::new(0.91, 0.94, 0.96), terrain::snowy(x, z));
    // The soil of fields counts as trodden too.
    let mut bare = 1.0;
    if let Some((crop, _)) = terrain::crop(x, z) {
        bare = 0.0;
        color = match crop {
            Crop::Wheat => Vec3::new(0.90, 0.76, 0.36),
            Crop::Lavender => Vec3::new(0.62, 0.50, 0.72),
            Crop::Vines => Vec3::new(0.48, 0.60, 0.28),
        };
    }
    color = color.lerp(Vec3::new(0.90, 0.83, 0.62), terrain::sandy(x, z));
    let normal = terrain::normal(x, z);
    // Steep ground is rocky, and the light comes from the north-west.
    color = color.lerp(Vec3::new(0.58, 0.55, 0.51), smoothstep(0.80, 0.62, normal.y) * 0.8);
    color *= (0.55 + 0.45 * normal.dot(Vec3::new(-0.5, 0.707, -0.5)) / 0.707).clamp(0.45, 1.25);
    if terrain::on_ice(x, z) {
        return Vec3::new(0.62, 0.82, 0.90);
    }
    let (middle, half, level) = BOG;
    if deep < level && ((Vec2::new(x, z) - middle) / half).length() < 1.3 {
        return Vec3::new(0.24, 0.27, 0.20);
    }
    color.lerp(Vec3::new(0.70, 0.53, 0.34), smoothstep(0.25, 0.6, terrain::trodden(x, z)) * bare)
}

struct Canvas(Vec<Vec3>);

impl Canvas {
    /// Mixes a colour into every point up to `reach` metres from another. How
    /// much is up to `paint`, which is told how far away it is.
    fn dab(&mut self, at: Vec2, reach: f32, paint: impl Fn(Vec2) -> Option<(Vec3, f32)>) {
        let [wide, tall] = SIZE;
        let middle = (at - CORNER) * FINE as f32;
        let end = Vec2::new(wide as f32, tall as f32);
        let low = (middle - reach * FINE as f32).clamp(Vec2::ZERO, end);
        let high = (middle + reach * FINE as f32).clamp(Vec2::ZERO, end);
        for y in low.y as usize..high.y as usize {
            for x in low.x as usize..high.x as usize {
                let from = (Vec2::new(x as f32, y as f32) + 0.5 - middle) / FINE as f32;
                if let Some((color, much)) = paint(from) {
                    let old = &mut self.0[y * wide + x];
                    *old = old.lerp(color, much);
                }
            }
        }
    }

    /// A box seen from above, `size` wide and deep.
    fn slab(&mut self, at: Transform, size: Vec2, color: Vec3) {
        let turn = at.rotation.inverse();
        let within = |p: Vec2, more: f32| {
            let q = (turn * Vec3::new(p.x, 0.0, p.y)).xz();
            q.abs().cmplt(size / 2.0 + more).all().then_some(q)
        };
        let ink = Vec3::new(0.22, 0.14, 0.09);
        self.dab(at.translation.xz(), size.length() / 2.0 + 2.0, |p| {
            if let Some(q) = within(p, 0.0) {
                // One side of the roof lies in the shade.
                return Some((color * if q.x < 0.0 { 1.08 } else { 0.82 }, 1.0));
            }
            within(p, 0.6).map(|_| (ink, 0.9)).or(within(p - 1.0, 0.6).map(|_| (ink, 0.35)))
        });
    }
}

/// Trees, about where the forests are.
fn plant(canvas: &mut Canvas) {
    const GAP: f32 = 7.0;
    let mut rng = Rng::new(12);
    for row in 0..(TALL as f32 / GAP) as usize {
        for column in 0..(WIDE as f32 / GAP) as usize {
            let jitter = Vec2::new(rng.unit(), rng.unit());
            let at = CORNER + (Vec2::new(column as f32, row as f32) + jitter) * GAP;
            let (chance, kind, size) = (rng.unit(), rng.unit(), rng.range(2.0, 3.0));
            let (x, z) = (at.x, at.y);
            let open = terrain::trodden(x, z) < 0.2 && terrain::crop(x, z).is_none();
            if chance > terrain::forest(x, z) || !open || height(x, z) < 0.5 {
                continue;
            }
            let color = match Season::at(at) {
                Some(Season::Spring) if kind < 0.45 => Vec3::new(0.90, 0.66, 0.71),
                Some(Season::Spring) => Vec3::new(0.40, 0.58, 0.25),
                Some(Season::Summer) => Vec3::new(0.38, 0.48, 0.21),
                Some(Season::Fall) if kind < 0.4 => Vec3::new(0.70, 0.27, 0.13),
                Some(Season::Fall) => Vec3::new(0.82, 0.49, 0.16),
                Some(Season::Winter) => Vec3::new(0.33, 0.45, 0.42),
                None if kind < terrain::withered(x, z) => Vec3::new(0.47, 0.40, 0.33),
                None if kind < terrain::autumn(x, z) => Vec3::new(0.78, 0.50, 0.20),
                None => Vec3::new(0.36, 0.47, 0.23),
            };
            canvas.dab(at, size + 1.5, |p| {
                if p.length() < size {
                    let light = 1.0 - 0.13 * (p.x + p.y) / size;
                    let edge = 1.0 - 0.4 * smoothstep(size - 0.8, size, p.length());
                    return Some((color * light * edge, 1.0));
                }
                ((p - 0.9).length() < size).then_some((Vec3::new(0.16, 0.15, 0.10), 0.35))
            });
        }
    }
}

fn build(canvas: &mut Canvas) {
    let stone = Vec3::new(0.60, 0.58, 0.55);
    let wall = |canvas: &mut Canvas, at: Vec2, out: f32| {
        canvas.dab(at, out + 3.0, |p| {
            let off = (p.length() - out).abs();
            // Open where the road comes in from the west.
            let gate = p.x < 0.0 && p.y.abs() < 3.0;
            (off < 1.9 && !gate).then_some(if off < 1.2 {
                (stone * 1.15, 1.0)
            } else {
                (Vec3::new(0.22, 0.17, 0.13), 0.9)
            })
        });
    };
    wall(canvas, CITY.center, 43.0);
    let bridge = Transform::from_xyz(BRIDGE.x, 0.0, BRIDGE.y);
    canvas.slab(bridge, Vec2::new(4.0, 15.0), Vec3::new(0.62, 0.46, 0.29));
    for (at, size) in world::houses().into_iter().chain(lands::houses()) {
        let p = at.translation;
        let roof = if terrain::snowy(p.x, p.z) > 0.5 {
            Vec3::new(0.80, 0.85, 0.90)
        } else {
            Vec3::new(0.72, 0.34, 0.22)
        };
        canvas.slab(at, size, roof);
    }
    canvas.slab(world::keep(), Vec2::new(17.0, 19.0), stone);
}

/// Something written on the map, with its middle at a point and `down` below.
fn label(name: &str, p: Vec2, down: f32, size: f32) -> impl Bundle {
    let at = on_map(p);
    (
        Node {
            position_type: PositionType::Absolute,
            left: percent(at.x * 100.0),
            top: percent(at.y * 100.0),
            width: px(160),
            margin: UiRect { left: px(-80), top: px(down), ..default() },
            justify_content: JustifyContent::Center,
            ..default()
        },
        children![(
            Text::new(name),
            TextFont::from_font_size(size),
            TextColor(INK),
            Node {
                padding: UiRect::horizontal(px(4)),
                border_radius: BorderRadius::all(px(4)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.94, 0.87, 0.70, 0.62)),
        )],
    )
}

fn unfold(new: On<Add<Chart>>, mut commands: Commands, pictures: Res<Pictures>, story: Res<Story>) {
    let node = Node {
        height: vh(68),
        aspect_ratio: Some(SHAPE),
        border: UiRect::all(px(2)),
        align_self: AlignSelf::Center,
        flex_shrink: 0.0,
        ..default()
    };
    commands
        .entity(new.entity)
        .insert((node, ImageNode::new(pictures.map.clone()), BorderColor::all(INK)))
        .with_children(|map| {
            for (season, at) in LANDS {
                let name = format!("{season:?}").to_uppercase();
                map.spawn(label(&name, at, -10.0, 19.0));
            }
            let home = (&VILLAGE, story.village.as_str(), Vec2::new(0.0, 32.0));
            for (site, name, off) in NAMES.into_iter().chain([home]) {
                map.spawn(label(name, site.center + off, 0.0, 13.0));
            }
            map.spawn((
                Gate,
                Node {
                    position_type: PositionType::Absolute,
                    width: px(16),
                    height: px(22),
                    margin: UiRect { left: px(-8), top: px(-11), ..default() },
                    border: UiRect::all(px(3)),
                    border_radius: BorderRadius::all(percent(50)),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.75, 0.45, 1.0)),
                BorderColor::all(Color::srgb(0.25, 0.05, 0.45)),
                Visibility::Hidden,
            ));
            map.spawn((
                Here,
                ImageNode::new(pictures.arrow.clone()),
                Node {
                    position_type: PositionType::Absolute,
                    width: px(26),
                    height: px(26),
                    margin: UiRect { left: px(-13), top: px(-13), ..default() },
                    ..default()
                },
            ));
        });
}

/// Keeps the arrow where the player is, turned the way they look.
fn point(
    passage: Res<Passage>,
    portals: Query<(&Portal, &Transform)>,
    mut gate: Query<(&mut Node, &mut Visibility), (With<Gate>, Without<Here>)>,
    player: Query<(&Transform, &Character), With<Player>>,
    mut here: Query<(&mut Node, &mut UiTransform), With<Here>>,
) {
    let (Ok((me, body)), Ok((mut node, mut turn))) = (player.single(), here.single_mut()) else {
        return;
    };
    // Whoever is in another world will come back to where they left this one.
    let me_at = passage.inside.as_ref().map_or(me.translation, |visit| visit.back);
    let at = on_map(me_at.xz()).clamp(Vec2::ZERO, Vec2::ONE) * 100.0;
    node.left = percent(at.x);
    node.top = percent(at.y);
    // North is up, and yaw goes the other way round than turns on the screen.
    turn.rotation = Rot2::radians(-body.yaw);
    if let Ok((mut node, mut shown)) = gate.single_mut() {
        let open = portals.iter().find(|p| p.0.seed.is_some());
        shown.set_if_neq(if open.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        if let Some((_, there)) = open {
            let at = on_map(there.translation.xz()) * 100.0;
            (node.left, node.top) = (percent(at.x), percent(at.y));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_shows_the_land_where_it_is() {
        assert_eq!(on_map(CORNER), Vec2::ZERO);
        assert_eq!(on_map(CORNER + Vec2::new(WIDE as f32, TALL as f32)), Vec2::ONE);
        let picture = paint();
        assert_eq!(picture.len(), SIZE[0] * SIZE[1] * 4);
        let color = |x: f32, z: f32| {
            let at = on_map(Vec2::new(x, z)) * Vec2::new(SIZE[0] as f32, SIZE[1] as f32);
            let i = (at.y as usize * SIZE[0] + at.x as usize) * 4;
            [picture[i] as i32, picture[i + 1] as i32, picture[i + 2] as i32]
        };
        let [r, _, b] = color(-280.0, 0.0);
        assert!(b > r + 20, "the sea isn't blue");
        let [_, g, b] = color(-61.0, 196.0);
        assert!(b > g + 10, "the lavender isn't purple");
        let [r, _, b] = color(-85.0, 195.0);
        assert!(r > b + 40, "the wheat isn't yellow");
    }
}
