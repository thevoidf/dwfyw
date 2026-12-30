//! Houses, walls and everything else people have put up. They are modelled by
//! `art/buildings.py`; this loads them and puts them in the world.
//!
//! In a model file, meshes are named after their material, `solid` boxes are
//! what people bump into, and `spot_` markers are places with a use, such as
//! where a fire burns.

use crate::{
    Layer, Screen, comfort::Use, items::Station, terrain, textures::Materials, world::Workplace,
};
use avian3d::{math::*, prelude::*};
use bevy::{
    camera::visibility::VisibilityRange,
    gltf::{Gltf, GltfMesh, GltfNode},
    prelude::*,
};
use std::collections::HashMap;

const NAMES: [&str; 41] = [
    "barrow",
    "bridge",
    "mine",
    "waterwheel",
    "abandoned",
    "barrel",
    "boat",
    "cart",
    "chest",
    "church",
    "city_wall",
    "cottage1",
    "cottage2",
    "cottage3",
    "crate",
    "fire_pit",
    "gatehouse",
    "grave",
    "hay",
    "hurdle",
    "inn",
    "jetty",
    "keep",
    "log_seat",
    "menhir",
    "mill",
    "ruin",
    "sailboat",
    "sails",
    "shrine",
    "signpost",
    "smithy",
    "stakes",
    "stall",
    "tent",
    "tower",
    "town1",
    "town2",
    "town3",
    "well",
    "wreck",
];

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, |mut commands: Commands, server: Res<AssetServer>| {
        let names = NAMES.into_iter();
        commands.insert_resource(Arriving(
            names.map(|name| (name, server.load(format!("models/{name}.glb")))).collect(),
        ));
    })
    .add_systems(Update, unpack.run_if(in_state(Screen::Loading)));
}

#[derive(Resource)]
struct Arriving(Vec<(&'static str, Handle<Gltf>)>);

#[derive(Default)]
struct Model {
    parts: Vec<(Handle<Mesh>, String)>,
    solids: Vec<Transform>,
    spots: Vec<(String, Transform)>,
}

/// Every building there is a model of.
#[derive(Resource)]
pub struct Buildings(HashMap<&'static str, Model>);

fn unpack(
    mut commands: Commands,
    arriving: Res<Arriving>,
    server: Res<AssetServer>,
    files: Res<Assets<Gltf>>,
    nodes: Res<Assets<GltfNode>>,
    meshes: Res<Assets<GltfMesh>>,
    mut next: ResMut<NextState<Screen>>,
) {
    for (name, file) in &arriving.0 {
        if let bevy::asset::LoadState::Failed(e) = server.load_state(file) {
            panic!("can't load the model of {name}: {e}. Make it with art/buildings.py");
        }
        if !server.is_loaded_with_dependencies(file) {
            return;
        }
    }
    let models = arriving.0.iter().map(|(name, file)| {
        let mut model = Model::default();
        for node in files.get(file).unwrap().nodes.iter().filter_map(|n| nodes.get(n)) {
            if node.name.starts_with("solid") {
                model.solids.push(node.transform);
            } else if let Some(spot) = node.name.strip_prefix("spot_") {
                model.spots.push((spot.into(), node.transform));
            } else if let Some(mesh) = node.mesh.as_ref().and_then(|m| meshes.get(m)) {
                let part = |p: &bevy::gltf::GltfPrimitive| (p.mesh.clone(), node.name.clone());
                model.parts.extend(mesh.primitives.iter().map(part));
            }
        }
        (*name, model)
    });
    commands.insert_resource(Buildings(models.collect()));
    commands.remove_resource::<Arriving>();
    next.set(Screen::Menu);
}

impl Buildings {
    /// Where something is in a building that stands at `at`.
    pub fn spot(&self, name: &str, spot: &str, at: Transform) -> Transform {
        let found = self.0[name].spots.iter().find(|s| s.0 == spot);
        at * found.unwrap_or_else(|| panic!("{name} has no {spot}")).1
    }

    pub fn put(
        &self,
        commands: &mut Commands,
        materials: &Materials,
        name: &str,
        title: &'static str,
        at: Transform,
    ) -> Entity {
        let model = &self.0[name];
        let root = commands.spawn((Name::new(title), at, Visibility::default())).id();
        if !model.solids.is_empty() {
            let solids = model.solids.iter().map(|t| {
                let size = t.scale.abs();
                (t.translation.real(), t.rotation, Collider::cuboid(size.x, size.y, size.z))
            });
            commands
                .entity(root)
                .insert((RigidBody::Static, Collider::compound(solids.collect::<Vec<_>>())));
        }
        for (spot, at) in &model.spots {
            let Some(kind) = Use::of(spot) else { continue };
            // Above the thing itself, which would be in the way otherwise.
            let shape = match kind {
                Use::Seat => Collider::cylinder(0.24, 0.16),
                Use::Bed => Collider::cuboid(1.0, 0.24, 2.0),
                Use::Anvil => Collider::cuboid(0.7, 0.2, 0.4),
            };
            let mut place = commands.spawn((
                Name::new(format!("{kind:?}")),
                kind,
                *at,
                shape,
                CollisionLayers::new(Layer::Item, LayerMask::NONE),
                ChildOf(root),
            ));
            if kind == Use::Anvil {
                place.insert(Workplace(Station::Anvil));
            }
        }
        // Small things can't be made out from far away.
        let far = match name {
            "barrel" | "crate" | "chest" | "log_seat" | "fire_pit" => Some(70.0),
            "hurdle" | "grave" | "well" | "cart" | "stall" | "signpost" | "boat" | "shrine" => {
                Some(130.0)
            }
            _ => None,
        };
        let snowy = terrain::snowy(at.translation.x, at.translation.z) > 0.5;
        for (mesh, material) in &model.parts {
            let roof = materials.under_snow(material).filter(|_| snowy);
            let mut part = commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(roof.unwrap_or(materials.named(material)).clone()),
                ChildOf(root),
            ));
            if let Some(far) = far {
                part.insert(VisibilityRange {
                    start_margin: 0.0..0.0,
                    end_margin: far..far + 12.0,
                    use_aabb: false,
                });
            }
        }
        root
    }
}
