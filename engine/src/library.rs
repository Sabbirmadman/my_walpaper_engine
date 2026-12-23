//! Models from files: single pieces of a file for scattering, and the size of
//! each piece, which is needed before the file has finished loading.

use std::{collections::BTreeMap, fs::File, io::Read, path::Path};

use bevy::{
    camera::{primitives::MeshAabb, visibility::VisibilityRange},
    gltf::{Gltf, GltfExtras, GltfMaterial, GltfMesh, GltfNode},
    prelude::*,
    world_serialization::WorldInstanceReady,
};
use serde_json::Value;

use crate::{
    camera::Orbit,
    materials::{SceneLook, SurfaceMaterial},
};

/// How much of a piece is in the way of other things.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Body {
    /// Leaves, moss and grass.
    Soft,
    /// Stones and wood.
    Lump,
    /// A tree: only its foot.
    Trunk,
}

#[derive(Clone, Debug)]
pub struct Piece {
    pub low: Vec3,
    pub high: Vec3,
    pub body: Body,
}

/// Whether a name stands for a simpler version of a piece, for further away.
/// Those of `fern` are `fern-1` and `fern-2`.
fn is_simpler(name: &str) -> bool {
    level_of(name) > 0
}

/// Which version of something a node is by its name, the fullest being 0.
fn level_of(name: &str) -> usize {
    (1..=MOST_LEVELS).find(|level| name.ends_with(&format!("-{level}"))).unwrap_or(0)
}

const MOST_LEVELS: usize = 4;

/// The pieces in a model file by name, or none if it is an animated whole.
pub fn pieces(file: &str) -> Result<BTreeMap<String, Piece>, String> {
    let path = Path::new("assets").join(file);
    let about = read_about(&path).map_err(|error| format!("the model \"{file}\" can't be read: {error}"))?;
    let list = |name: &str| about[name].as_array().cloned().unwrap_or_default();
    let mut found = BTreeMap::new();
    if !list("animations").is_empty() || !list("skins").is_empty() {
        return Ok(found);
    }
    let point = |value: &Value, or: f32| {
        let at = |i: usize| value[i].as_f64().map_or(or, |n| n as f32);
        Vec3::new(at(0), at(1), at(2))
    };
    let (meshes, materials, accessors) = (list("meshes"), list("materials"), list("accessors"));
    for node in list("nodes") {
        let (Some(name), Some(mesh)) = (node["name"].as_str(), node["mesh"].as_u64()) else { continue };
        if is_simpler(name) {
            continue;
        }
        let parts = meshes[mesh as usize]["primitives"].as_array().cloned().unwrap_or_default();
        let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        let mut cut_out = false;
        for part in &parts {
            let points = &accessors[part["attributes"]["POSITION"].as_u64().unwrap_or(0) as usize];
            low = low.min(point(&points["min"], 0.0));
            high = high.max(point(&points["max"], 0.0));
            let material = part["material"].as_u64().and_then(|i| materials.get(i as usize));
            cut_out |= material.is_some_and(|m| m["alphaMode"].as_str().unwrap_or("OPAQUE") != "OPAQUE");
        }
        let (scale, at) = (point(&node["scale"], 1.0), point(&node["translation"], 0.0));
        let body = match parts.len() {
            _ if cut_out => Body::Soft,
            0 | 1 => Body::Lump,
            _ => Body::Trunk,
        };
        found.insert(name.into(), Piece { low: low * scale + at, high: high * scale + at, body });
    }
    Ok(found)
}

/// The descriptive part of a glTF or GLB file, without its geometry.
fn read_about(path: &Path) -> Result<Value, String> {
    let mut file = File::open(path).map_err(|error| error.to_string())?;
    let mut start = [0u8; 20];
    file.read_exact(&mut start).map_err(|error| error.to_string())?;
    let mut text = Vec::new();
    if start.starts_with(b"glTF") {
        let length = u32::from_le_bytes([start[12], start[13], start[14], start[15]]);
        file.take(length.into()).read_to_end(&mut text).map_err(|error| error.to_string())?;
    } else {
        text.extend(start);
        file.read_to_end(&mut text).map_err(|error| error.to_string())?;
    }
    serde_json::from_slice(&text).map_err(|error| error.to_string())
}

/// The corners of each piece in a GLB file, by name. An animated model is one
/// piece without a name, in the pose it was made in.
pub fn corners(file: &str) -> BTreeMap<String, Vec<Vec3>> {
    let mut found: BTreeMap<String, Vec<Vec3>> = BTreeMap::new();
    let Ok(bytes) = std::fs::read(Path::new("assets").join(file)) else { return found };
    let number =
        |at: usize| -> Option<u32> { Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?)) };
    let Some(about_size) = number(12).filter(|_| bytes.starts_with(b"glTF")) else { return found };
    let start = 20 + about_size as usize;
    let Some(about) = bytes.get(20..start).and_then(|text| serde_json::from_slice::<Value>(text).ok()) else {
        return found;
    };
    let whole = about["animations"].as_array().is_some_and(|list| !list.is_empty())
        || about["skins"].as_array().is_some_and(|list| !list.is_empty());
    for node in about["nodes"].as_array().into_iter().flatten() {
        let Some(mesh) = node["mesh"].as_u64() else { continue };
        let vector = |value: &Value, or: f32| {
            Vec3::from_array(std::array::from_fn(|i| value[i].as_f64().map_or(or, |n| n as f32)))
        };
        let (scale, at) = (vector(&node["scale"], 1.0), vector(&node["translation"], 0.0));
        let name = if whole { "" } else { node["name"].as_str().unwrap_or_default() };
        if is_simpler(name) {
            continue;
        }
        let points = found.entry(name.into()).or_default();
        for part in about["meshes"][mesh as usize]["primitives"].as_array().into_iter().flatten() {
            let accessor = &about["accessors"][part["attributes"]["POSITION"].as_u64().unwrap_or(0) as usize];
            let view = &about["bufferViews"][accessor["bufferView"].as_u64().unwrap_or(0) as usize];
            if accessor["componentType"].as_u64() != Some(5126) {
                continue;
            }
            let get = |value: &Value| value.as_u64().unwrap_or(0) as usize;
            let first = start + 8 + get(&view["byteOffset"]) + get(&accessor["byteOffset"]);
            let step = get(&view["byteStride"]).max(12);
            for i in 0..get(&accessor["count"]) {
                let part = |axis: usize| number(first + i * step + axis * 4).map(f32::from_bits);
                let (Some(x), Some(y), Some(z)) = (part(0), part(1), part(2)) else { break };
                points.push(Vec3::new(x, y, z) * scale + at);
            }
        }
    }
    found
}

/// Becomes the named piece of a file once that has loaded.
#[derive(Component)]
pub struct Part {
    pub file: Handle<Gltf>,
    pub name: String,
    /// Used instead of the file's own materials.
    pub material: Option<Handle<SurfaceMaterial>>,
    /// How large it is in the scene, which decides from how far away a simpler
    /// version will do.
    pub size: f32,
    /// How many times larger it is than in its file.
    pub scale: f32,
}

/// How many times its own size away a piece is drawn with fewer triangles, and
/// with fewer still. There they are smaller than the points of the picture.
const SIMPLER: [f32; 2] = [16.0, 48.0];

pub struct LibraryPlugin;

impl Plugin for LibraryPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, fill);
    }
}

/// How far a simpler version may be off, in points of the picture.
const UNSEEN: f32 = 0.7;

/// Points of the picture for something one unit large, one unit away.
fn sharpness(orbit: &Orbit, windows: &Query<&Window>) -> f32 {
    let high = windows.iter().map(Window::physical_height).max().unwrap_or(1080).max(720) as f32;
    high / (2.0 * (orbit.fov().to_radians() / 2.0).tan())
}

/// How far away the versions of something take over from each other. The file
/// says how much each has lost, so that is where it is too little to be seen.
/// Without that, it follows from the size.
fn borders(losses: &[Option<f32>], size: f32, scale: f32, sharpness: f32) -> Vec<f32> {
    let mut before: f32 = 0.0;
    losses
        .iter()
        .enumerate()
        .map(|(i, loss)| {
            let usual = SIMPLER.get(i).unwrap_or(&f32::MAX) * size;
            let at = loss.map_or(usual, |loss| loss * scale * sharpness / UNSEEN);
            // Few different distances, as each takes some room.
            let at = 1.15_f32.powf(at.max(0.001).log(1.15).round());
            before = at.max(before * 1.15);
            before
        })
        .collect()
}

/// From where to where one of the versions is drawn. One takes over from the
/// other at once: a fade draws both, each in half of the points, and where the
/// camera stands still that would stay to be seen as a pattern of dots.
fn range(borders: &[f32], level: usize) -> VisibilityRange {
    let switch = |at: f32| at..at;
    VisibilityRange {
        start_margin: if level == 0 { 0.0..0.0 } else { switch(borders[level - 1]) },
        end_margin: borders.get(level).map_or(f32::MAX..f32::MAX, |&at| switch(at)),
        use_aabb: false,
    }
}

/// How much a version has lost, from what is written beside its node.
fn loss(extras: Option<&GltfExtras>) -> Option<f32> {
    let about: Value = serde_json::from_str(&extras?.value).ok()?;
    about["loss"].as_f64().map(|loss| loss as f32)
}

/// Shows only one of the versions in an animal's file, which all hang on the
/// same skeleton. A file with a single version stays as it is.
#[expect(clippy::too_many_arguments, reason = "each is something Bevy hands in")]
pub fn layer(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    nodes: Query<(&Name, Option<&GltfExtras>)>,
    places: Query<&Transform>,
    (drawn, meshes): (Query<&Mesh3d>, Res<Assets<Mesh>>),
    (orbit, windows): (Res<Orbit>, Query<&Window>),
) {
    let mut versions = Vec::new();
    let mut losses = vec![None; MOST_LEVELS];
    let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for part in children.iter_descendants(ready.entity) {
        let Ok(mesh) = drawn.get(part) else { continue };
        let node = parents.get(part).ok().and_then(|parent| nodes.get(parent.parent()).ok());
        let level = node.map_or(0, |(name, _)| level_of(name));
        versions.push((part, level));
        if let Some((_, extras)) = node.filter(|_| level > 0) {
            losses[level - 1] = loss(extras);
        } else if let Some(bounds) = meshes.get(&mesh.0).and_then(MeshAabb::get_aabb) {
            low = low.min(bounds.min().into());
            high = high.max(bounds.max().into());
        }
    }
    let last = versions.iter().map(|&(_, level)| level).max().unwrap_or(0);
    let Some(&(first, _)) = versions.first().filter(|_| last > 0) else { return };
    let scale: f32 = parents
        .iter_ancestors(first)
        .filter_map(|above| places.get(above).ok())
        .map(|place| place.scale.abs().max_element())
        .product();
    let borders = borders(&losses[..last], low.distance(high) * scale, scale, sharpness(&orbit, &windows));
    for (part, level) in versions {
        commands.entity(part).insert(range(&borders, level));
    }
}

#[expect(clippy::too_many_arguments, reason = "each is something Bevy hands in")]
fn fill(
    mut commands: Commands,
    waiting: Query<(Entity, &Part)>,
    files: Res<Assets<Gltf>>,
    nodes: Res<Assets<GltfNode>>,
    meshes: Res<Assets<GltfMesh>>,
    materials: Res<Assets<GltfMaterial>>,
    mut surfaces: ResMut<Assets<SurfaceMaterial>>,
    mut look: ResMut<SceneLook>,
    (orbit, windows): (Res<Orbit>, Query<&Window>),
) {
    for (entity, part) in &waiting {
        let Some(file) = files.get(&part.file) else { continue };
        commands.entity(entity).remove::<Part>();
        let find = |name: &str| {
            let node = file.named_nodes.get(name).and_then(|node| nodes.get(node))?;
            Some((node, meshes.get(node.mesh.as_ref()?)?))
        };
        let simpler = (1..=MOST_LEVELS).map(|level| format!("{}-{level}", part.name));
        let versions: Vec<_> =
            [part.name.clone()].into_iter().chain(simpler).map_while(|name| find(&name)).collect();
        let losses: Vec<_> = versions.iter().skip(1).map(|(node, _)| loss(node.extras.as_ref())).collect();
        let borders = borders(&losses, part.size, part.scale, sharpness(&orbit, &windows));
        let last = versions.len().saturating_sub(1);
        for (level, (node, mesh)) in versions.into_iter().enumerate() {
            let range = range(&borders, level);
            for primitive in &mesh.primitives {
                let own = primitive.material.as_ref();
                let surface = match (&part.material, own.and_then(|own| materials.get(own))) {
                    (Some(chosen), _) => chosen.clone(),
                    (None, Some(material)) => {
                        let id = own.map(|own| own.id()).unwrap_or_default();
                        look.surface(
                            id,
                            || bevy::pbr::gltf::standard_material_from_gltf_material(material),
                            &mut surfaces,
                        )
                    }
                    (None, None) => continue,
                };
                let mut made = commands.spawn((
                    ChildOf(entity),
                    Mesh3d(primitive.mesh.clone()),
                    MeshMaterial3d(surface),
                    node.transform,
                ));
                if last > 0 {
                    made.insert(range.clone());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_follow_each_other_without_a_gap() {
        let borders = borders(&[Some(0.001), None, Some(0.0001)], 0.38, 1.0, 2000.0);
        let ranges = [0, 1, 2, 3].map(|level| range(&borders, level));
        assert_eq!(ranges[0].start_margin, 0.0..0.0);
        for pair in ranges.windows(2) {
            assert_eq!(pair[0].end_margin, pair[1].start_margin);
            assert!(pair[0].is_abrupt());
            assert!(pair[0].end_margin.end < pair[1].end_margin.start);
        }
        assert_eq!(ranges[3].end_margin, f32::MAX..f32::MAX);
    }

    #[test]
    fn a_simpler_version_is_shown_where_its_loss_cannot_be_seen() {
        let at = borders(&[Some(0.002)], 0.4, 1.5, 2015.0)[0];
        let points = 0.002 * 1.5 * 2015.0 / at;
        assert!((points / UNSEEN - 1.0).abs() < 0.08, "{points}");
    }

    #[test]
    fn a_name_says_which_version_it_is() {
        assert_eq!(["fish study", "fish study-1", "frog-2", "wing-7"].map(level_of), [0, 1, 2, 0]);
    }
}
