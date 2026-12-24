//! Models from files: single pieces of a file for scattering, and the size of
//! each piece, which is needed before the file has finished loading.

use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    io::Read,
    path::Path,
    sync::Arc,
};

use bevy::{
    asset::RenderAssetUsages,
    camera::{primitives::MeshAabb, visibility::VisibilityRange},
    gltf::{Gltf, GltfExtras, GltfMaterial, GltfMesh, GltfNode, GltfPrimitive},
    image::ImageType,
    prelude::*,
    world_serialization::WorldInstanceReady,
};
use serde_json::Value;

use crate::{
    camera::{Eye, Orbit, is_light},
    materials::{SceneLook, SurfaceMaterial},
    shell::{Mask, Sheet},
    simpler::Alone,
    sway,
    upscale::Upscale,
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

/// The cut-out parts of each part of each mesh in a GLB file, where it has any.
pub fn masks(file: &str) -> Vec<Vec<Option<Arc<Mask>>>> {
    let Some((about, data)) = read_whole(file) else { return Vec::new() };
    let get = |value: &Value| value.as_u64().unwrap_or(0) as usize;
    let mut made: BTreeMap<usize, Option<Arc<Mask>>> = BTreeMap::new();
    let mut of = |part: &Value| {
        let i = part["material"].as_u64()? as usize;
        made.entry(i)
            .or_insert_with(|| {
                let material = &about["materials"][i];
                if material["alphaMode"].as_str() != Some("MASK") {
                    return None;
                }
                let texture = &material["pbrMetallicRoughness"]["baseColorTexture"]["index"];
                let image = &about["images"][get(&about["textures"][texture.as_u64()? as usize]["source"])];
                let view = &about["bufferViews"][image["bufferView"].as_u64()? as usize];
                let start = get(&view["byteOffset"]);
                let picture = Image::from_buffer(
                    data.get(start..start + get(&view["byteLength"]))?,
                    ImageType::MimeType(image["mimeType"].as_str()?),
                    default(),
                    false,
                    default(),
                    RenderAssetUsages::MAIN_WORLD,
                )
                .ok()?;
                let (wide, high) = (picture.width() as usize, picture.height() as usize);
                let data = picture.data.filter(|data| data.len() == wide * high * 4)?;
                // Half as fine is fine enough.
                let step = if wide.min(high) > 512 { 2 } else { 1 };
                let rows = (0..high / step).map(|y| y * step * wide);
                let alpha = rows
                    .flat_map(|row| (0..wide / step).map(move |x| (row + x * step) * 4 + 3))
                    .map(|i| data[i])
                    .collect();
                let least = (material["alphaCutoff"].as_f64().unwrap_or(0.5) * 255.0) as u8;
                Some(Arc::new(Mask { wide: wide / step, high: high / step, alpha, least }))
            })
            .clone()
    };
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    list(&about["meshes"])
        .iter()
        .map(|mesh| list(&mesh["primitives"]).iter().map(&mut of).collect())
        .collect()
}

/// How much a colour is that of a petal: strong, and neither green nor brown.
fn is_petal([r, g, b, a]: [u8; 4]) -> bool {
    let [r, g, b] = [r, g, b].map(f32::from);
    let most = r.max(g).max(b);
    let strong = most > 95.0 && most - r.min(g).min(b) > most * 0.4;
    let brown = r > g && g > b && g > r * 0.45 && r < 190.0;
    a > 128 && strong && g < most * 0.8 && !brown
}

/// Where the flowers of each piece in a GLB file are, found by their colour:
/// places on top of petals, the highest first.
pub fn flowers(file: &str, sheets: &BTreeMap<String, Vec<Sheet>>) -> BTreeMap<String, Vec<Vec3>> {
    let mut found = BTreeMap::new();
    let Some((about, data)) = read_whole(file) else { return found };
    let get = |value: &Value| value.as_u64().unwrap_or(0) as usize;
    // Pieces share one picture, with the leaves beside the petals.
    let material = &about["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["index"];
    let Some(texture) = material.as_u64() else { return found };
    let image = &about["images"][get(&about["textures"][texture as usize]["source"])];
    let view = &about["bufferViews"][get(&image["bufferView"])];
    let start = get(&view["byteOffset"]);
    let Some(bytes) = data.get(start..start + get(&view["byteLength"])) else { return found };
    let Some(kind) = image["mimeType"].as_str() else { return found };
    let usage = RenderAssetUsages::MAIN_WORLD;
    let kind = ImageType::MimeType(kind);
    let Ok(picture) = Image::from_buffer(bytes, kind, default(), false, default(), usage) else {
        return found;
    };
    let (wide, high) = (picture.width() as usize, picture.height() as usize);
    let Some(pixels) = picture.data.filter(|data| data.len() == wide * high * 4) else { return found };
    let color = |uv: Vec2| {
        let at = |part: f32, size: usize| ((part.rem_euclid(1.0) * size as f32) as usize).min(size - 1);
        let i = (at(uv.y, high) * wide + at(uv.x, wide)) * 4;
        [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
    };
    for (name, sheets) in sheets {
        let mut petals = Vec::new();
        for sheet in sheets.iter().filter(|sheet| !sheet.uvs.is_empty()) {
            for all in &sheet.triangles {
                let [a, b, c] = all.map(|i| i as usize);
                let uv = (sheet.uvs[a] + sheet.uvs[b] + sheet.uvs[c]) / 3.0;
                if is_petal(color(uv)) {
                    let [a, b, c] = [a, b, c].map(|i| sheet.points[i]);
                    petals.push(((a + b + c) / 3.0, (b - a).cross(c - a).length()));
                }
            }
        }
        found.insert(name.clone(), apart(petals, 6));
    }
    found
}

/// Up to so many places that are not beside each other, the highest first.
/// Each comes with its area, and what is tiny doesn't count.
pub fn apart(mut places: Vec<(Vec3, f32)>, most: usize) -> Vec<Vec3> {
    places.sort_by(|a, b| b.0.y.total_cmp(&a.0.y));
    let mean = places.iter().map(|(_, area)| area).sum::<f32>() / places.len().max(1) as f32;
    let mut chosen: Vec<Vec3> = Vec::new();
    for (at, area) in places {
        if chosen.len() == most {
            break;
        }
        if area > mean * 0.3 && chosen.iter().all(|other| other.distance(at) > 0.08) {
            chosen.push(at);
        }
    }
    chosen
}

/// The triangles of each piece in a GLB file, by name, as they are drawn. Empty
/// for an animated model.
pub fn sheets(file: &str) -> BTreeMap<String, Vec<Sheet>> {
    let mut found: BTreeMap<String, Vec<Sheet>> = BTreeMap::new();
    let Some((about, data)) = read_whole(file) else { return found };
    let has = |name: &str| about[name].as_array().is_some_and(|list| !list.is_empty());
    if has("animations") || has("skins") {
        return found;
    }
    let masks = masks(file);
    let get = |value: &Value| value.as_u64().unwrap_or(0) as usize;
    // The bytes of one value after the other, and what kind of number they are.
    let values = |index: &Value, wide: usize| -> Option<(Vec<&[u8]>, usize)> {
        let accessor = &about["accessors"][index.as_u64()? as usize];
        let kind = get(&accessor["componentType"]);
        let size = wide
            * match kind {
                5121 => 1,
                5123 => 2,
                _ => 4,
            };
        let view = &about["bufferViews"][accessor["bufferView"].as_u64()? as usize];
        let first = get(&view["byteOffset"]) + get(&accessor["byteOffset"]);
        let step = get(&view["byteStride"]).max(size);
        let all = (0..get(&accessor["count"])).map(|i| data.get(first + i * step..first + i * step + size));
        Some((all.collect::<Option<Vec<_>>>()?, kind))
    };
    let number = |bytes: &[u8], kind: usize| match (kind, bytes) {
        (5126, &[a, b, c, d]) => f32::from_le_bytes([a, b, c, d]),
        (5123, &[a, b]) => f32::from(u16::from_le_bytes([a, b])) / 65535.0,
        (5121, &[a]) => f32::from(a) / 255.0,
        _ => 0.0,
    };
    for node in about["nodes"].as_array().into_iter().flatten() {
        let (Some(name), Some(mesh)) = (node["name"].as_str(), node["mesh"].as_u64()) else { continue };
        if is_simpler(name) {
            continue;
        }
        let vector = |value: &Value, or: f32| {
            Vec3::from_array(std::array::from_fn(|i| value[i].as_f64().map_or(or, |n| n as f32)))
        };
        let (scale, at) = (vector(&node["scale"], 1.0), vector(&node["translation"], 0.0));
        let parts = about["meshes"][mesh as usize]["primitives"].as_array();
        for (i, part) in parts.into_iter().flatten().enumerate() {
            let Some((points, 5126)) = values(&part["attributes"]["POSITION"], 3) else { continue };
            let points: Vec<_> = points
                .iter()
                .map(|at| Vec3::from_array(std::array::from_fn(|i| number(&at[i * 4..i * 4 + 4], 5126))))
                .map(|point| point * scale + at)
                .collect();
            let list: Vec<u32> = match values(&part["indices"], 1) {
                Some((list, _)) => list
                    .iter()
                    .map(|bytes| bytes.iter().rev().fold(0, |all, &byte| (all << 8) | u32::from(byte)))
                    .collect(),
                None => (0..points.len() as u32).collect(),
            };
            let uvs = values(&part["attributes"]["TEXCOORD_0"], 2).map_or(Vec::new(), |(all, kind)| {
                all.iter()
                    .map(|at| {
                        let (u, v) = at.split_at(at.len() / 2);
                        Vec2::new(number(u, kind), number(v, kind))
                    })
                    .collect()
            });
            let most = points.len() as u32;
            let triangles = list.as_chunks::<3>().0.iter().filter(|all| all.iter().all(|&i| i < most));
            let triangles = triangles.copied().collect();
            let mask = masks.get(mesh as usize).and_then(|parts| parts.get(i)?.clone());
            found.entry(name.into()).or_default().push(Sheet { points, triangles, uvs, mask });
        }
    }
    found
}

/// The description and the data of a GLB file.
fn read_whole(file: &str) -> Option<(Value, Vec<u8>)> {
    let mut bytes = std::fs::read(Path::new("assets").join(file)).ok()?;
    let size = u32::from_le_bytes(bytes.get(12..16)?.try_into().ok()?) as usize;
    let about = serde_json::from_slice(bytes.get(20..20 + size)?).ok()?;
    let data = bytes.split_off((28 + size).min(bytes.len()));
    Some((about, data))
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
        app.init_resource::<Unseen>().add_systems(Update, (follow_quality, fill).chain());
    }
}

/// How far a simpler version may be off, in points of the picture.
#[derive(Resource, Clone, Copy, PartialEq)]
pub struct Unseen(f32);

const UNSEEN: Unseen = Unseen(1.0);
/// In light quality, where a drawn point covers four of the picture's.
const UNSEEN_IN_LIGHT: Unseen = Unseen(2.0);

impl Default for Unseen {
    fn default() -> Self {
        UNSEEN
    }
}

/// Moves the distances where versions take over when the quality changes.
fn follow_quality(
    eye: Query<&Upscale, (With<Eye>, Changed<Upscale>)>,
    mut unseen: ResMut<Unseen>,
    mut ranges: Query<&mut VisibilityRange>,
) {
    let Ok(upscale) = eye.single() else { return };
    let wanted = if is_light(upscale) { UNSEEN_IN_LIGHT } else { UNSEEN };
    if *unseen == wanted {
        return;
    }
    let by = unseen.0 / wanted.0;
    *unseen = wanted;
    for mut range in &mut ranges {
        *range = moved(&range, by);
    }
}

/// The same version, drawn from and up to so many times the distance.
fn moved(range: &VisibilityRange, by: f32) -> VisibilityRange {
    let at = |at: f32| if at == f32::MAX { at } else { at * by };
    VisibilityRange {
        start_margin: at(range.start_margin.start)..at(range.start_margin.end),
        end_margin: at(range.end_margin.start)..at(range.end_margin.end),
        use_aabb: range.use_aabb,
    }
}

/// Points of the picture for something one unit large, one unit away.
pub fn sharpness(orbit: &Orbit, windows: &Query<&Window>) -> f32 {
    let high = windows.iter().map(Window::physical_height).max().unwrap_or(1080).max(720) as f32;
    high / (2.0 * (orbit.fov().to_radians() / 2.0).tan())
}

/// How far away the versions of something take over from each other. The file
/// says how much each has lost, so that is where it is too little to be seen.
/// Without that, it follows from the size.
pub fn borders(losses: &[Option<f32>], size: f32, scale: f32, sharpness: f32, unseen: Unseen) -> Vec<f32> {
    let mut before: f32 = 0.0;
    losses
        .iter()
        .enumerate()
        .map(|(i, loss)| {
            let usual = SIMPLER.get(i).map_or(f32::MAX, |times| times * size / unseen.0);
            let at = loss.map_or(usual, |loss| loss * scale * sharpness / unseen.0);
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
pub fn range(borders: &[f32], level: usize) -> VisibilityRange {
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
/// same skeleton. A file with a single version gets simpler ones later.
#[expect(clippy::too_many_arguments, reason = "each is something Bevy hands in")]
pub fn layer(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    nodes: Query<(&Name, Option<&GltfExtras>)>,
    places: Query<&Transform>,
    (drawn, meshes): (Query<&Mesh3d>, Res<Assets<Mesh>>),
    (orbit, windows, unseen): (Res<Orbit>, Query<&Window>, Res<Unseen>),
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
    let Some(&(first, _)) = versions.first() else { return };
    let scale: f32 = parents
        .iter_ancestors(first)
        .filter_map(|above| places.get(above).ok())
        .map(|place| place.scale.abs().max_element())
        .product();
    if last == 0 {
        let model: Arc<[_]> =
            versions.iter().filter_map(|&(part, _)| Some(drawn.get(part).ok()?.0.clone())).collect();
        for (part, _) in versions {
            commands.entity(part).insert(Alone { model: model.clone(), scale });
        }
        return;
    }
    let size = low.distance(high) * scale;
    let borders = borders(&losses[..last], size, scale, sharpness(&orbit, &windows), *unseen);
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
    (orbit, windows, unseen): (Res<Orbit>, Query<&Window>, Res<Unseen>),
    (mut shapes, mut hung): (ResMut<Assets<Mesh>>, Local<HashSet<AssetId<Mesh>>>),
) {
    if !waiting.is_empty() {
        hung.retain(|id| shapes.contains(*id));
    }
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
        let borders = borders(&losses, part.size, part.scale, sharpness(&orbit, &windows), *unseen);
        let last = versions.len().saturating_sub(1);
        let whole = versions.first().filter(|_| last == 0);
        let whole: Option<Arc<[_]>> =
            whole.map(|(_, mesh)| mesh.primitives.iter().map(|part| part.mesh.clone()).collect());
        for (level, (node, mesh)) in versions.into_iter().enumerate() {
            let range = range(&borders, level);
            let is_cut_out = |part: &GltfPrimitive| {
                let own = part.material.as_ref().and_then(|own| materials.get(own));
                own.is_some_and(|own| matches!(own.alpha_mode, AlphaMode::Mask(_)))
            };
            // The first part of a plant is its wood, unless it is cut out, and all
            // others grow on it. One part with nothing cut out is no plant, but a
            // stone. `pieces` tells trees in the same way.
            let is_plant = part.material.is_none()
                && (mesh.primitives.len() > 1 || mesh.primitives.iter().any(is_cut_out));
            let wood = mesh.primitives.first().filter(|first| is_plant && !is_cut_out(first));
            for (number, primitive) in mesh.primitives.iter().enumerate() {
                let is_leaves = is_plant && (number > 0 || wood.is_none());
                if is_leaves && hung.insert(primitive.mesh.id()) {
                    let wood = wood.and_then(|wood| shapes.get(&wood.mesh)).cloned();
                    if let Some(mut leaves) = shapes.get_mut(&primitive.mesh) {
                        sway::hang(&mut leaves, wood.as_ref());
                    }
                }
                let own = primitive.material.as_ref();
                let surface = match (&part.material, own.and_then(|own| materials.get(own))) {
                    (Some(chosen), _) => chosen.clone(),
                    (None, Some(material)) => {
                        let id = own.map(|own| own.id()).unwrap_or_default();
                        look.surface(
                            id,
                            is_leaves,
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
                if let Some(model) = &whole {
                    let scale = part.scale * node.transform.scale.abs().max_element();
                    made.insert(Alone { model: model.clone(), scale });
                } else {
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
        let borders = borders(&[Some(0.001), None, Some(0.0001)], 0.38, 1.0, 2000.0, UNSEEN);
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
        for unseen in [UNSEEN, UNSEEN_IN_LIGHT] {
            let at = borders(&[Some(0.002)], 0.4, 1.5, 2015.0, unseen)[0];
            let points = 0.002 * 1.5 * 2015.0 / at;
            assert!((points / unseen.0 - 1.0).abs() < 0.08, "{points}");
        }
    }

    #[test]
    fn versions_move_together_and_back_again() {
        let borders = borders(&[Some(0.001), Some(0.004)], 0.38, 1.0, 2000.0, UNSEEN);
        let ranges = [0, 1, 2].map(|level| range(&borders, level));
        let near = [0, 1, 2].map(|level| moved(&ranges[level], 0.5));
        assert_eq!(near[0].end_margin.end, ranges[0].end_margin.end / 2.0);
        assert_eq!(near[0].end_margin, near[1].start_margin);
        assert_eq!(near[2].end_margin, f32::MAX..f32::MAX);
        for (near, range) in near.iter().zip(&ranges) {
            assert!(moved(near, 2.0) == *range);
        }
    }

    #[test]
    fn a_name_says_which_version_it_is() {
        assert_eq!(["fish study", "fish study-1", "frog-2", "wing-7"].map(level_of), [0, 1, 2, 0]);
    }

    #[test]
    fn only_a_model_without_versions_of_its_own_gets_more() {
        for (names, alone) in [(&["body"][..], 1), (&["body", "body-1", "body-2"][..], 0)] {
            let mut app = App::new();
            app.add_plugins((
                MinimalPlugins,
                AssetPlugin::default(),
                bevy::world_serialization::WorldSerializationPlugin,
            ));
            app.init_asset::<Mesh>().init_resource::<Orbit>().init_resource::<Unseen>();
            app.register_type::<(Name, Transform, Mesh3d, ChildOf, Children)>();
            let ball = app.world_mut().resource_mut::<Assets<Mesh>>().add(Sphere::new(1.0));
            let mut model = World::new();
            for &name in names {
                let node = model.spawn((Name::new(name), Transform::default())).id();
                model.spawn((ChildOf(node), Transform::default(), Mesh3d(ball.clone())));
            }
            let model = app.world_mut().resource_mut::<Assets<WorldAsset>>().add(WorldAsset::new(model));
            app.world_mut().spawn(WorldAssetRoot(model)).observe(layer);
            for _ in 0..5 {
                app.update();
            }
            let count = |app: &mut App| app.world_mut().query::<&Mesh3d>().iter(app.world()).count();
            assert_eq!(count(&mut app), names.len());
            assert_eq!(app.world_mut().query::<&Alone>().iter(app.world()).count(), alone);
            let ranges = app.world_mut().query::<&VisibilityRange>().iter(app.world()).count();
            assert_eq!(ranges, if alone == 1 { 0 } else { names.len() });
        }
    }
}
