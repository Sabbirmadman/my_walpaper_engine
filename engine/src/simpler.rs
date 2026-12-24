//! Makes simpler versions of a model that comes without any, for further away.
//! They leave out triangles and use the points of the full model, so its joints
//! and the picture on it stay where they are. One thread makes them while the
//! full model is shown, and they are kept on disk for the next time.

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{Receiver, TryRecvError, channel},
    },
    time::Instant,
};

use bevy::{
    camera::visibility::VisibilityRange,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    platform::collections::{HashMap, HashSet},
    prelude::*,
};
use meshopt::{SimplifyOptions, VertexDataAdapter, simplify_scale, simplify_with_attributes_and_locks};

use crate::{
    camera::Orbit,
    library::{Unseen, borders, range, sharpness},
    materials::Skin,
    mips::hash,
    pace::Pace,
    stages::{self, Key, Stage},
    times,
};

/// A part with fewer triangles stays as it is.
const FEW: usize = 400;
/// How much of the triangles each version has.
const SHARES: [f32; 4] = [0.4, 0.15, 0.06, 0.025];
/// A version has to leave out so much of the one before to be worth its room.
const WORTH: f32 = 0.75;
/// The most a version may be off, as a share of the size of the model.
const MOST: f32 = 0.06;
/// What the shading and the picture on it have lost shows less than an outline.
const SHADING: f32 = 0.5;
/// So much of the surface may be further off than its loss says.
const REST: f32 = 0.01;
/// How much a change counts next to one of the shape: which way the surface
/// faces, where the picture lies on it, and which joints pull at it.
const COUNTS: [f32; 8] = [0.4, 0.4, 0.4, 0.8, 0.8, 0.6, 0.6, 0.6];

/// A part of a model without simpler versions. It gets them once they are made.
#[derive(Component)]
pub struct Alone {
    /// All parts of the model, which must stay joined.
    pub model: Arc<[Handle<Mesh>]>,
    /// How many times larger it is than in its file.
    pub scale: f32,
}

/// Triangles as a list of points, and how far off they are.
#[derive(Clone, Debug, PartialEq)]
struct Level {
    loss: f32,
    list: Vec<u32>,
}

type Made = Vec<(AssetId<Mesh>, Vec<(f32, Mesh)>)>;

#[derive(Resource, Default)]
struct Simpler {
    /// The versions of each mesh and what they lose, or none yet.
    known: HashMap<AssetId<Mesh>, Option<Vec<(f32, Handle<Mesh>)>>>,
    coming: Option<Mutex<Receiver<Made>>>,
}

pub struct SimplerPlugin;

impl Plugin for SimplerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Simpler>().add_systems(Update, (receive, order, give).chain());
    }
}

/// Takes what is finished, and forgets what is no longer there.
fn receive(
    mut simpler: ResMut<Simpler>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut events: MessageReader<AssetEvent<Mesh>>,
    mut pace: ResMut<Pace>,
) {
    for event in events.read() {
        if let AssetEvent::Removed { id } = event {
            simpler.known.remove(id);
        }
    }
    let Some(coming) = &simpler.coming else { return };
    let mut done = Vec::new();
    let over = {
        let coming = coming.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            match coming.try_recv() {
                Ok(made) => done.extend(made),
                Err(problem) => break problem == TryRecvError::Disconnected,
            }
        }
    };
    if over {
        simpler.coming = None;
    }
    for (id, levels) in done {
        // Its scene may have been closed in the meantime.
        if simpler.known.contains_key(&id) {
            let levels = levels.into_iter().map(|(loss, mesh)| (loss, meshes.add(mesh))).collect();
            simpler.known.insert(id, Some(levels));
            pace.wake();
        }
    }
}

/// Has the versions made that are not known yet, one model after the other.
fn order(mut simpler: ResMut<Simpler>, alone: Query<&Alone>, meshes: Res<Assets<Mesh>>) {
    if simpler.coming.is_some() {
        return;
    }
    let mut models: Vec<Vec<(AssetId<Mesh>, Mesh)>> = Vec::new();
    for Alone { model, .. } in &alone {
        if model.iter().all(|mesh| simpler.known.contains_key(&mesh.id())) {
            continue;
        }
        let parts = model.iter().map(|mesh| Some((mesh.id(), meshes.get(mesh)?.clone())));
        let Some(parts) = parts.collect::<Option<Vec<_>>>() else { continue };
        simpler.known.extend(parts.iter().map(|(id, _)| (*id, None)));
        models.push(parts);
    }
    if models.is_empty() {
        return;
    }
    let (sender, receiver) = channel();
    simpler.coming = Some(Mutex::new(receiver));
    std::thread::spawn(move || {
        for parts in models {
            if sender.send(versions(parts)).is_err() {
                return;
            }
        }
    });
}

/// Puts the versions beside the full part, each at its distance.
fn give(
    mut commands: Commands,
    alone: Query<(Entity, &Alone, &Mesh3d)>,
    simpler: Res<Simpler>,
    (above, mut skins): (Query<&ChildOf>, Query<&mut Skin>),
    (orbit, windows, unseen): (Res<Orbit>, Query<&Window>, Res<Unseen>),
) {
    for (part, about, mesh) in &alone {
        let Some(Some(levels)) = simpler.known.get(&mesh.id()) else { continue };
        commands.entity(part).remove::<Alone>();
        if levels.is_empty() {
            continue;
        }
        let losses: Vec<_> = levels.iter().map(|(loss, _)| Some(*loss)).collect();
        let borders = borders(&losses, 0.0, about.scale, sharpness(&orbit, &windows), *unseen);
        for (i, (_, mesh)) in levels.iter().enumerate() {
            let range: VisibilityRange = range(&borders, i + 1);
            let version = commands.entity(part).clone_and_spawn().insert((Mesh3d(mesh.clone()), range)).id();
            for above in above.iter_ancestors(part) {
                if let Ok(mut skin) = skins.get_mut(above) {
                    skin.share(part, version);
                }
            }
        }
        commands.entity(part).insert(range(&borders, 0));
    }
}

/// The simpler versions of all parts of a model, from disk if they are there.
fn versions(parts: Vec<(AssetId<Mesh>, Mesh)>) -> Made {
    let since = Instant::now();
    let shapes: Vec<_> = parts.iter().map(|(_, mesh)| Shape::of(mesh)).collect();
    let key = key(&shapes);
    let points: Vec<_> =
        shapes.iter().map(|shape| shape.as_ref().map_or(0, |shape| shape.points.len())).collect();
    let known = stages::find(Stage::Simpler, &key).and_then(|data| read(&data, &points));
    let from_disk = known.is_some();
    let levels = known.unwrap_or_else(|| {
        let levels = simplify(&shapes);
        stages::keep(Stage::Simpler, &key, write(&levels));
        levels
    });
    if times::wanted() {
        let counts: Vec<_> = shapes
            .iter()
            .zip(&levels)
            .map(|(shape, levels)| {
                let full = shape.as_ref().map_or(0, |shape| shape.list.len() / 3);
                let less: Vec<_> =
                    levels.iter().map(|l| format!("{} (off {:.5})", l.list.len() / 3, l.loss)).collect();
                format!("{full} to {}", less.join(", "))
            })
            .collect();
        let how = if from_disk { "read" } else { "make" };
        eprintln!(
            "@time {} ms to {how} simpler versions: {}",
            since.elapsed().as_millis(),
            counts.join("; ")
        );
    }
    let made = parts.into_iter().zip(levels);
    made.map(|((id, mesh), levels)| {
        (id, levels.into_iter().map(|level| (level.loss, with_triangles(&mesh, &level.list))).collect())
    })
    .collect()
}

/// What the versions of a model are made from.
fn key(shapes: &[Option<Shape>]) -> Key {
    let mut about = Vec::new();
    for shape in shapes {
        match shape {
            Some(shape) => shape.write(&mut about),
            None => about.push(0),
        }
    }
    Key::default().with(hash([&*about]))
}

/// What of a mesh matters when triangles are left out.
struct Shape {
    points: Vec<[f32; 3]>,
    /// For each point, what `COUNTS` weighs.
    beside: Vec<[f32; 8]>,
    list: Vec<u32>,
}

impl Shape {
    /// None for what can't be made simpler.
    fn of(mesh: &Mesh) -> Option<Self> {
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList || mesh.has_morph_targets() {
            return None;
        }
        let points = mesh.attribute(Mesh::ATTRIBUTE_POSITION)?.as_float3()?.to_vec();
        let list: Vec<u32> = mesh.indices()?.iter().map(|i| i as u32).collect();
        if !list.len().is_multiple_of(3)
            || list.iter().any(|&i| i as usize >= points.len())
            || points.iter().flatten().any(|n| !n.is_finite())
        {
            return None;
        }
        let mut beside = vec![[0.0; 8]; points.len()];
        if let Some(normals) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL).and_then(|all| all.as_float3()) {
            for (to, from) in beside.iter_mut().zip(normals) {
                to[..3].copy_from_slice(from);
            }
        }
        if let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
            for (to, from) in beside.iter_mut().zip(uvs) {
                to[3..5].copy_from_slice(from);
            }
        }
        if let (
            Some(VertexAttributeValues::Uint16x4(joints)),
            Some(VertexAttributeValues::Float32x4(weights)),
        ) = (mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX), mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT))
        {
            for (to, (joints, weights)) in beside.iter_mut().zip(joints.iter().zip(weights)) {
                let pull: Vec3 =
                    joints.iter().zip(weights).map(|(&joint, &weight)| direction(joint) * weight).sum();
                to[5..].copy_from_slice(&pull.to_array());
            }
        }
        if beside.iter().flatten().any(|n| !n.is_finite()) {
            return None;
        }
        Some(Self { points, beside, list })
    }

    fn write(&self, to: &mut Vec<u8>) {
        to.extend((self.points.len() as u64).to_le_bytes());
        to.extend_from_slice(bytemuck::cast_slice(&self.points));
        to.extend_from_slice(bytemuck::cast_slice(&self.beside));
        to.extend((self.list.len() as u64).to_le_bytes());
        to.extend_from_slice(bytemuck::cast_slice(&self.list));
    }
}

/// Each joint gets a direction of its own, spread evenly over a ball. Points that
/// other joints pull at then differ, and those between two lie between.
fn direction(joint: u16) -> Vec3 {
    let part = |by: f32| (f32::from(joint) * by + 0.5).fract();
    let (up, turn) = (part(0.754_877_7) * 2.0 - 1.0, part(0.569_840_3) * std::f32::consts::TAU);
    let wide = (1.0 - up * up).max(0.0).sqrt();
    Vec3::new(turn.cos() * wide, up, turn.sin() * wide)
}

fn simplify(shapes: &[Option<Shape>]) -> Vec<Vec<Level>> {
    let all = || shapes.iter().flatten().flat_map(|shape| &shape.points).map(|&point| Vec3::from(point));
    let size = all().fold(Vec3::NEG_INFINITY, Vec3::max).distance(all().fold(Vec3::INFINITY, Vec3::min));
    // Where two parts meet, neither may move, or there would be a gap.
    let key = |point: &[f32; 3]| point.map(|n| (n + 0.0).to_bits());
    let mut owners: HashMap<_, usize> = HashMap::default();
    let mut shared = HashSet::new();
    if shapes.len() > 1 {
        for (i, shape) in shapes.iter().enumerate() {
            for point in shape.iter().flat_map(|shape| &shape.points) {
                if *owners.entry(key(point)).or_insert(i) != i {
                    shared.insert(key(point));
                }
            }
        }
    }
    let of = |shape: &Shape| {
        let full = shape.list.len() / 3;
        let mut levels: Vec<Level> = Vec::new();
        if full < FEW {
            return levels;
        }
        let Ok(points) = VertexDataAdapter::new(bytemuck::cast_slice(&shape.points), 12, 0) else {
            return levels;
        };
        let locked: Vec<bool> = shape.points.iter().map(|point| shared.contains(&key(point))).collect();
        let (front, back) = sides(shape);
        let behind = |i: &u32| back.get(i).copied();
        let mut before = full;
        for share in SHARES {
            let wanted = (front.len() as f32 / 3.0 * share) as usize * 3;
            let make = |how: SimplifyOptions| {
                let mut lost = 0.0;
                let list = simplify_with_attributes_and_locks(
                    &front,
                    &points,
                    bytemuck::cast_slice(&shape.beside),
                    &COUNTS,
                    size_of::<[f32; 8]>(),
                    &locked,
                    wanted,
                    1.0,
                    how,
                    Some(&mut lost),
                );
                (list, lost * simplify_scale(&points))
            };
            // It may work across the seams of the picture, which hold it up. Thin
            // things have to keep the edge between their sides, or they shrink away.
            let how = SimplifyOptions::Permissive | SimplifyOptions::PreserveFolds;
            let (mut list, mut lost) = make(how);
            if list.len() as f32 > wanted as f32 * 1.3 {
                // Many small pieces, such as leaves: some have to go.
                (list, lost) = make(how | SimplifyOptions::Prune);
            }
            let backs: Vec<_> = list
                .as_chunks::<3>()
                .0
                .iter()
                .filter(|all| all.iter().filter_map(behind).count() > 1)
                .flat_map(|[a, b, c]| [a, c, b].map(|i| behind(i).unwrap_or(*i)))
                .collect();
            list.extend(backs);
            let count = list.len() / 3;
            if count == 0 || count as f32 > before as f32 * WORTH {
                continue;
            }
            let before_it = levels.last().map_or(0.0, |level| level.loss);
            let loss = apart(shape, &list).max(lost * SHADING).max(before_it);
            if loss > size * MOST {
                break;
            }
            before = count;
            levels.push(Level { loss, list });
        }
        levels
    };
    shapes.iter().map(|shape| shape.as_ref().map(of).unwrap_or_default()).collect()
}

/// Leaves often have a front and a back in the same place, between which there
/// is no edge to be kept. This gives the triangles without such backs, and for
/// each point of a front the one behind it.
fn sides(shape: &Shape) -> (Vec<u32>, HashMap<u32, u32>) {
    let triangles = shape.list.as_chunks::<3>().0;
    let at = |i: u32| shape.points[i as usize].map(|n| (n + 0.0).to_bits());
    // Starts at the same corner, so that only the way round can differ.
    let sorted = |[a, b, c]: [u32; 3]| {
        let ways = [[a, b, c], [b, c, a], [c, a, b]];
        ways.into_iter().min_by_key(|way| at(way[0])).unwrap_or([a, b, c])
    };
    // Which sheet each triangle belongs to.
    let mut above: Vec<u32> = (0..shape.points.len() as u32).collect();
    for &[a, b, c] in triangles {
        for other in [b, c] {
            let (one, other) = (sheet(&mut above, a), sheet(&mut above, other));
            above[one.max(other) as usize] = one.min(other);
        }
    }
    let sheets: Vec<_> = triangles.iter().map(|all| sheet(&mut above, all[0])).collect();
    // Which triangle lies on the back of which.
    let mut open: HashMap<_, Vec<usize>> = HashMap::default();
    let mut behind = vec![None; triangles.len()];
    for (i, &all) in triangles.iter().enumerate() {
        let [a, b, c] = sorted(all).map(at);
        if let Some(other) = open.get_mut(&[a, c, b]).and_then(Vec::pop) {
            (behind[i], behind[other]) = (Some(other), Some(i));
        } else {
            open.entry([a, b, c]).or_default().push(i);
        }
    }
    // Only sheets that have another one behind them everywhere.
    let mut single = HashSet::new();
    let mut back: HashMap<u32, u32> = HashMap::default();
    for (i, &all) in triangles.iter().enumerate() {
        let Some(other) = behind[i].filter(|&other| sheets[other] != sheets[i]) else {
            single.insert(sheets[i]);
            continue;
        };
        let ([a, b, c], [x, z, y]) = (sorted(all), sorted(triangles[other]));
        for (front, behind) in [(a, x), (b, y), (c, z)] {
            if *back.entry(front).or_insert(behind) != behind {
                single.insert(sheets[i]);
            }
        }
    }
    let paired = |i: usize| {
        behind[i].filter(|&other| !single.contains(&sheets[i]) && !single.contains(&sheets[other]))
    };
    let is_front = |i: &usize| paired(*i).is_none_or(|other| sheets[*i] < sheets[other]);
    let front: Vec<_> = (0..triangles.len()).filter(is_front).collect();
    let doubled: HashSet<u32> =
        front.iter().filter(|i| paired(**i).is_some()).flat_map(|&i| triangles[i]).collect();
    back.retain(|point, _| doubled.contains(point));
    (front.into_iter().flat_map(|i| triangles[i]).collect(), back)
}

/// The first point of all that are joined to this one.
fn sheet(above: &mut [u32], mut i: u32) -> u32 {
    while above[i as usize] != i {
        above[i as usize] = above[above[i as usize] as usize];
        i = above[i as usize];
    }
    i
}

/// How far the full surface and the simpler one are apart, but for a small rest.
fn apart(shape: &Shape, list: &[u32]) -> f32 {
    let corners = |list: &[u32]| -> Vec<[Vec3; 3]> {
        list.as_chunks::<3>().0.iter().map(|all| all.map(|i| shape.points[i as usize].into())).collect()
    };
    let (full, less) = (corners(&shape.list), corners(list));
    let one_way = |from: &[[Vec3; 3]], to: &[[Vec3; 3]]| {
        // Enough of them, but not more than can be looked at in a moment.
        let most = (5_000_000 / to.len()).clamp(200, 6000);
        let step = (from.len() * 2).div_ceil(most).max(1);
        let middles = from.iter().flat_map(|&[a, b, c]| [(a + b + c) / 3.0, a]).step_by(step);
        let nearest = |at: Vec3| to.iter().map(|other| off(at, other)).fold(f32::MAX, f32::min);
        let mut all: Vec<_> = middles.map(nearest).collect();
        all.sort_by(f32::total_cmp);
        all.get(((all.len() as f32 * (1.0 - REST)) as usize).min(all.len().max(1) - 1))
            .copied()
            .unwrap_or(0.0)
    };
    one_way(&full, &less).max(one_way(&less, &full)).sqrt()
}

/// How far a point is from a triangle, squared.
fn off(at: Vec3, &[a, b, c]: &[Vec3; 3]) -> f32 {
    let (ab, bc, ca) = (b - a, c - b, a - c);
    let normal = ab.cross(-ca);
    let inside = |edge: Vec3, from: Vec3| edge.cross(at - from).dot(normal) >= 0.0;
    if normal != Vec3::ZERO && inside(ab, a) && inside(bc, b) && inside(ca, c) {
        let up = (at - a).dot(normal);
        return up * up / normal.length_squared();
    }
    let to_edge = |edge: Vec3, from: Vec3| {
        let along = ((at - from).dot(edge) / edge.length_squared().max(1e-20)).clamp(0.0, 1.0);
        at.distance_squared(from + edge * along)
    };
    to_edge(ab, a).min(to_edge(bc, b)).min(to_edge(ca, c))
}

/// The same mesh with these triangles, and only the points they need.
fn with_triangles(mesh: &Mesh, list: &[u32]) -> Mesh {
    let mut places: HashMap<u32, u32> = HashMap::default();
    let mut needed = Vec::new();
    let list: Vec<u32> = list
        .iter()
        .map(|&old| {
            *places.entry(old).or_insert_with(|| {
                needed.push(old);
                needed.len() as u32 - 1
            })
        })
        .collect();
    let mut made = mesh.clone();
    made.insert_indices(Indices::U32(needed));
    // Writes out the point that each number stands for, so here each needed one.
    made.duplicate_vertices();
    made.insert_indices(if places.len() <= usize::from(u16::MAX) {
        Indices::U16(list.into_iter().map(|i| i as u16).collect())
    } else {
        Indices::U32(list)
    });
    made
}

fn write(parts: &[Vec<Level>]) -> Vec<u8> {
    let mut data = Vec::new();
    for levels in parts {
        data.extend((levels.len() as u32).to_le_bytes());
        for level in levels {
            data.extend(level.loss.to_le_bytes());
            data.extend((level.list.len() as u32).to_le_bytes());
            data.extend(level.list.iter().flat_map(|i| i.to_le_bytes()));
        }
    }
    data
}

/// Reads a kept file for parts with so many points. None if it is not whole.
fn read(data: &[u8], points: &[usize]) -> Option<Vec<Vec<Level>>> {
    let (numbers, []) = data.as_chunks::<4>() else { return None };
    let mut numbers = numbers.iter().map(|bytes| u32::from_le_bytes(*bytes));
    let mut parts = Vec::new();
    for &points in points {
        let mut levels = Vec::new();
        for _ in 0..Some(numbers.next()?).filter(|&count| count as usize <= SHARES.len())? {
            let loss =
                Some(f32::from_bits(numbers.next()?)).filter(|loss| loss.is_finite() && *loss >= 0.0)?;
            let count = Some(numbers.next()? as usize).filter(|count| count.is_multiple_of(3))?;
            let list: Vec<_> = numbers.by_ref().take(count).collect();
            if list.len() != count || list.iter().any(|&i| i as usize >= points) {
                return None;
            }
            levels.push(Level { loss, list });
        }
        parts.push(levels);
    }
    numbers.next().is_none().then_some(parts)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// A bumpy ball that two joints pull at, or the upper or lower half of one.
    fn ball(from: f32, to: f32, rows: u32) -> Mesh {
        let around = 64;
        let (mut points, mut normals, mut uvs) = (Vec::new(), Vec::new(), Vec::new());
        let (mut joints, mut weights, mut list) = (Vec::new(), Vec::new(), Vec::new());
        for y in 0..=rows {
            let down = (from + (to - from) * y as f32 / rows as f32) * std::f32::consts::PI;
            for x in 0..=around {
                let turn = (x % around) as f32 / around as f32 * std::f32::consts::TAU;
                let normal = Vec3::new(turn.cos() * down.sin(), down.cos(), turn.sin() * down.sin());
                let bump = 1.0 + 0.02 * (turn * 5.0).sin() * (down * 4.0).sin();
                points.push((normal * bump).to_array());
                normals.push(normal.to_array());
                uvs.push([x as f32 / around as f32, down / std::f32::consts::PI]);
                joints.push([0, 1, 0, 0]);
                weights.push([1.0 - uvs[uvs.len() - 1][1], uvs[uvs.len() - 1][1], 0.0, 0.0]);
                if x < around && y < rows {
                    let i = y * (around + 1) + x;
                    list.extend([i, i + 1, i + around + 1, i + 1, i + around + 2, i + around + 1]);
                }
            }
        }
        Mesh::new(PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
            .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, VertexAttributeValues::Uint16x4(joints))
            .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights)
            .with_inserted_indices(Indices::U32(list))
    }

    fn triangles(mesh: &Mesh) -> usize {
        mesh.indices().unwrap().len() / 3
    }

    fn points(mesh: &Mesh) -> Vec<[u32; 3]> {
        let points = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
        points.iter().map(|point| point.map(f32::to_bits)).collect()
    }

    /// For each point where it is, which joints pull at it and how much.
    fn pulls(mesh: &Mesh) -> Vec<([u32; 3], [u16; 4], [u32; 4])> {
        let Some(VertexAttributeValues::Uint16x4(joints)) = mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
        else {
            panic!("no joints")
        };
        let Some(VertexAttributeValues::Float32x4(weights)) = mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
        else {
            panic!("no weights")
        };
        let rest = joints.iter().zip(weights);
        points(mesh).into_iter().zip(rest).map(|(at, (j, w))| (at, *j, w.map(f32::to_bits))).collect()
    }

    fn place_of(mesh: &Mesh) -> std::path::PathBuf {
        key(&[Shape::of(mesh)]).place(Stage::Simpler)
    }

    /// Waits for the thread that writes it.
    fn kept(mesh: &Mesh) -> Vec<u8> {
        for _ in 0..500 {
            if let Some(data) = stages::find(Stage::Simpler, &key(&[Shape::of(mesh)])) {
                return data;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("it was not kept")
    }

    #[test]
    fn versions_lose_more_and_more_and_keep_their_joints() {
        let full = ball(0.0, 1.0, 41);
        let place = place_of(&full);
        let _ = fs::remove_file(&place);
        let mut meshes = Assets::<Mesh>::default();
        let id = meshes.add(full.clone()).id();
        let made = versions(vec![(id, full.clone())]).remove(0).1;
        assert!(made.len() >= 3, "{}", made.len());
        let (mut before, mut lost) = (triangles(&full), 0.0);
        let known: HashSet<_> = pulls(&full).into_iter().collect();
        for (loss, mesh) in &made {
            assert!(triangles(mesh) as f32 <= before as f32 * WORTH && *loss >= lost && *loss < 0.2);
            assert!(pulls(mesh).iter().all(|point| known.contains(point)));
            assert!(mesh.count_vertices() < full.count_vertices());
            (before, lost) = (triangles(mesh), *loss);
        }

        // The next time they come from disk, and a broken file is made again.
        let kept_file = kept(&full);
        let count = full.count_vertices();
        assert_eq!(read(&kept_file, &[count]).unwrap()[0].len(), made.len());
        assert!(read(&kept_file[..kept_file.len() - 4], &[count]).is_none());
        assert!(read(&kept_file, &[3]).is_none() && read(&kept_file, &[count, count]).is_none());
        fs::write(&place, b"broken").unwrap();
        let again = versions(vec![(id, full.clone())]).remove(0).1;
        assert_eq!(again.len(), made.len());
        assert!(kept(&full) == kept_file);
        fs::remove_file(&place).unwrap();
    }

    #[test]
    fn parts_that_meet_leave_no_gap() {
        let halves = [ball(0.0, 0.5, 20), ball(0.5, 1.0, 20)];
        let sets = halves.each_ref().map(|half| points(half).into_iter().collect::<HashSet<_>>());
        let edge: HashSet<_> = sets[0].intersection(&sets[1]).copied().collect();
        assert!(edge.len() >= 64);
        let levels = simplify(&halves.each_ref().map(Shape::of));
        for (half, levels) in halves.iter().zip(levels) {
            assert!(!levels.is_empty());
            for level in levels {
                let left: HashSet<_> = points(&with_triangles(half, &level.list)).into_iter().collect();
                assert!(edge.is_subset(&left));
            }
        }
    }

    #[test]
    fn a_leaf_with_two_sides_keeps_its_outline() {
        let (wide, long) = (12, 48);
        let (mut points, mut beside, mut list) = (Vec::new(), Vec::new(), Vec::new());
        for side in [1.0, -1.0] {
            let first = points.len() as u32;
            for y in 0..=long {
                let far = y as f32 / long as f32;
                let half = 0.02 + 0.18 * (far * std::f32::consts::PI).sin();
                points.extend((0..=wide).map(|x| [(x as f32 / wide as f32 * 2.0 - 1.0) * half, far, 0.0]));
                beside.extend((0..=wide).map(|_| [0.0, 0.0, side, 0.0, 0.0, 0.0, 0.0, 0.0]));
            }
            for (y, x) in (0..long).flat_map(|y| (0..wide).map(move |x| (y, x))) {
                let i = first + y * (wide + 1) + x;
                let [a, b, c, d] = [i, i + 1, i + wide + 1, i + wide + 2];
                list.extend(if side > 0.0 { [a, b, c, b, d, c] } else { [a, c, b, b, c, d] });
            }
        }
        let area = |list: &[u32]| -> f32 {
            let at = |i: u32| Vec3::from(points[i as usize]);
            let of = |&[a, b, c]: &[u32; 3]| (at(b) - at(a)).cross(at(c) - at(a)).length() / 2.0;
            list.as_chunks::<3>().0.iter().map(of).sum()
        };
        let full = area(&list);
        let levels = simplify(&[Some(Shape { points: points.clone(), beside, list })]);
        assert!(levels[0].len() >= 2);
        let lost: Vec<_> = levels[0].iter().map(|level| (area(&level.list) / full - 1.0).abs()).collect();
        assert!(lost[0] < 0.02, "{lost:?}");
        for (level, lost) in levels[0].iter().zip(lost) {
            // Along both edges of both sides no more is gone than it says.
            assert!(level.loss < 0.04 && lost * full < 4.2 * level.loss, "{lost} at {}", level.loss);
        }
    }

    #[test]
    fn a_small_part_stays_as_it_is() {
        assert_eq!(simplify(&[Shape::of(&ball(0.0, 1.0, 3))]), [Vec::new()]);
    }

    #[test]
    fn a_part_gets_its_versions_while_it_runs() {
        let full = ball(0.0, 1.0, 43);
        let _ = fs::remove_file(place_of(&full));
        let mut app = App::new();
        app.add_message::<AssetEvent<Mesh>>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Orbit>()
            .init_resource::<Unseen>()
            .init_resource::<Pace>()
            .add_plugins(SimplerPlugin);
        let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(full.clone());
        let model: Arc<[_]> = [mesh.clone()].into();
        // Two of the same animal, of which one is larger.
        let holder = app.world_mut().spawn_empty().id();
        let mut parts = Vec::new();
        for scale in [1.0, 3.0] {
            let about = Alone { model: model.clone(), scale };
            let part = app.world_mut().spawn((about, Mesh3d(mesh.clone()), ChildOf(holder))).id();
            parts.push(part);
        }
        app.world_mut().entity_mut(holder).insert(Skin::of(parts));
        let mut waited = 0;
        while app.world_mut().query::<&Alone>().iter(app.world()).count() > 0 {
            app.update();
            std::thread::sleep(std::time::Duration::from_millis(10));
            waited += 1;
            assert!(waited < 3000);
        }
        let mut shown = app.world_mut().query::<(&Mesh3d, &VisibilityRange, &ChildOf)>();
        let shown: Vec<_> = shown.iter(app.world()).collect();
        let kinds: HashSet<_> = shown.iter().map(|(mesh, ..)| mesh.id()).collect();
        assert!(kinds.len() >= 4 && shown.len() == kinds.len() * 2);
        assert!(shown.iter().all(|(.., above)| above.parent() == holder));
        // All of them get wet together.
        assert_eq!(app.world().get::<Skin>(holder).unwrap().count(), shown.len());
        // At any distance exactly one version of each is drawn.
        for far in [0.5, 3.0, 9.0, 40.0, 900.0] {
            assert_eq!(shown.iter().filter(|(_, range, _)| range.is_visible_at_all(far)).count(), 2);
        }
        kept(&full);
        fs::remove_file(place_of(&full)).unwrap();
    }
}
