//! Finds what the eye sees and the physics doesn't: leaves through stones,
//! stones in each other, things that hang in the air or stick out of the tank.
//!
//! It looks at the triangles as they are drawn, animals in the pose they have
//! now. What may touch is allowed: roots, moss and stems go into the ground,
//! moss grows up against stones, and leaves brush each other. Lengths are in
//! millimetres, places in the units of the scene file (1 is 100 mm).

use std::{
    collections::{BTreeMap, HashMap},
    fmt::Write,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::Duration,
};

use bevy::{
    camera::{primitives::Aabb, visibility::VisibilityRange},
    ecs::system::SystemParam,
    math::Affine3A,
    mesh::{
        VertexAttributeValues,
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    },
    prelude::*,
};
use serde::Serialize;

use crate::{
    camera::Eye,
    edit::Flat,
    fit::{self, BRUSH, Deep, LEAN, Near, Rooted, TOUCH, is_cushion},
    library::{self, Part},
    physics::Physics,
    roam::Roamer,
    shell::{Mask, Sheet, Shell, Spot},
    soil::Soil,
    solids::Inside,
    water::Pool,
};

const MM: f32 = 100.0;
/// Animals are looked at more closely.
const FIRM: f32 = 0.02;
/// While the grid is open, the time between two looks at the animals.
const AGAIN: Duration = Duration::from_secs(1);
/// After so many looks without it, a trouble is gone. One would make it flicker
/// where an animal breathes against a stone.
const GONE: u8 = 2;

/// What a thing is, which decides what it may touch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Stone, wood and anything else that is hard.
    Solid,
    /// Hard wood with leaves on it.
    Tree,
    Plant,
    /// Lies on the water.
    Floating,
    /// An animal that has to stand on something.
    Walker,
    /// An animal that flies or, if `wet`, swims.
    Free {
        wet: bool,
    },
    /// Glass that holds the scene. Others lean on it, but don't go through.
    Glass,
}

impl Kind {
    pub fn is_animal(self) -> bool {
        matches!(self, Self::Walker | Self::Free { .. })
    }
}

/// Says which object of the scene something that is drawn belongs to.
#[derive(Component, Clone, Debug)]
pub struct Tag {
    pub object: usize,
    pub name: Arc<str>,
    /// Counted from 1, on through objects that share a name.
    pub copy: usize,
    /// Which copy of this one object it is, from 0.
    pub nth: usize,
    /// Things put exactly into each other from the same material are parts of
    /// one, like the arm of a cactus.
    pub part_of: Option<Arc<str>>,
    pub kind: Kind,
}

#[derive(Clone, Serialize)]
pub struct Trouble {
    pub name: String,
    pub copy: usize,
    /// `inside`, `floats`, `hangs`, `outside`, `buried`, `underground` or `dry`.
    pub what: &'static str,
    /// What it is in.
    pub other: String,
    /// Where the trouble is, in the units of the scene file.
    pub at: [f32; 3],
    /// How deep it is inside, or how far it is from where it should be.
    pub mm: f32,
    /// How much of its surface that concerns, from 0 to 1.
    pub part: f32,
    /// About how large it looks in the picture, in points across. What is
    /// hidden behind stones and soil counts for little.
    pub seen: f32,
    #[serde(skip)]
    tag: Tag,
    /// Where to point at it, as the thing itself has it, wherever it goes. For
    /// an animal that is the middle of its body.
    #[serde(skip)]
    on: Vec3,
    /// In how many looks since it was found it wasn't there.
    #[serde(skip)]
    missed: u8,
}

/// How one thing sits.
#[derive(Clone, Serialize)]
struct Sits {
    name: String,
    copy: usize,
    /// Its middle, in the units of the scene file.
    at: [f32; 3],
    /// From what it rests on, or below zero if it is let into the ground.
    gap_mm: f32,
    /// How much of its underside is in the air, from 0 to 1.
    hangs: f32,
}

#[derive(Default)]
pub struct Report {
    pub things: usize,
    pub seconds: f32,
    pub troubles: Vec<Trouble>,
    sits: Vec<Sits>,
}

impl Tag {
    /// The same for every part of one thing, and for no other.
    pub fn key(&self) -> (usize, usize) {
        (self.object, self.copy)
    }
}

impl Trouble {
    /// Where it is now that the thing has moved to `place`.
    pub fn place(&self, place: &GlobalTransform) -> Vec3 {
        place.transform_point(self.on)
    }

    fn is_same(&self, other: &Self) -> bool {
        self.tag.key() == other.tag.key() && self.what == other.what && self.other == other.other
    }

    fn say(&self) -> String {
        let Self { name, copy, other, at: [x, y, z], mm, part, seen, .. } = self;
        let share = part * 100.0;
        let what = match self.what {
            "inside" => format!("is {mm:.0} mm inside \"{other}\" ({share:.0}% of it)"),
            "floats" => format!("floats {mm:.0} mm above what it should rest on"),
            "hangs" => format!("hangs over the ground, {mm:.0} mm above it ({share:.0}% of its width)"),
            "outside" => format!("sticks {mm:.0} mm out of the glass ({share:.0}% of it)"),
            "buried" => format!("is buried ({share:.0}% of it, {mm:.0} mm deep)"),
            "underground" => format!("has {share:.0}% of it in the ground, {mm:.0} mm deep"),
            "dry" => format!("is {mm:.0} mm above the water"),
            other => other.to_string(),
        };
        format!("{name} {copy} at ({x:.2}, {y:.2}, {z:.2}) {what}, {seen:.0} points wide in the picture")
    }

    /// The same in a few words.
    pub fn short(&self) -> String {
        let (mm, share) = (self.mm.max(1.0), self.part * 100.0);
        match self.what {
            "inside" => format!("{mm:.0} mm in {}", self.other),
            "hangs" => format!("hangs, {mm:.0} mm of air"),
            "outside" => format!("{mm:.0} mm out of the glass"),
            "underground" => format!("{share:.0}% in the ground"),
            "dry" => format!("{mm:.0} mm above the water"),
            what => format!("{what} {mm:.0} mm"),
        }
    }
}

impl Report {
    /// Takes over what a new look at the animals found. What was known already
    /// keeps its place in the list, so that it can be read.
    fn renew(&mut self, mut new: Vec<Trouble>, sits: Vec<Sits>) {
        self.troubles.retain_mut(|old| {
            if !old.tag.kind.is_animal() {
                return true;
            }
            if let Some(i) = new.iter().position(|one| one.is_same(old)) {
                *old = new.swap_remove(i);
            } else {
                old.missed += 1;
            }
            old.missed < GONE
        });
        for one in new {
            let before = self.troubles.iter().position(|other| other.seen < one.seen);
            self.troubles.insert(before.unwrap_or(self.troubles.len()), one);
        }
        for one in sits {
            if let Some(old) = self.sits.iter_mut().find(|old| old.name == one.name && old.copy == one.copy) {
                *old = one;
            }
        }
    }

    /// The whole report in lines of plain text, the most visible trouble first.
    pub fn text(&self, most: usize) -> Vec<String> {
        let mut kinds = BTreeMap::new();
        for trouble in &self.troubles {
            *kinds.entry(trouble.what).or_insert(0) += 1;
        }
        let mut first = format!(
            "{} things looked at in {:.1} s, {} problems",
            self.things,
            self.seconds,
            self.troubles.len()
        );
        for (i, (what, count)) in kinds.iter().enumerate() {
            let _ = write!(first, "{} {count} {what}", if i == 0 { ":" } else { "," });
        }
        let mut lines = vec![first];
        lines.extend(
            self.troubles.iter().take(most).enumerate().map(|(i, one)| format!("{}. {}", i + 1, one.say())),
        );
        if self.troubles.len() > most {
            lines.push(format!("and {} smaller ones", self.troubles.len() - most));
        }
        lines
    }

    pub fn json(&self) -> String {
        let about = serde_json::json!({
            "things": self.things, "seconds": self.seconds,
            "count": self.troubles.len(), "problems": self.troubles,
            "sits": self.sits,
        });
        about.to_string()
    }
}

/// What was asked for.
#[derive(Resource, Default)]
pub struct Checks {
    pub grid: bool,
    /// Print the report when it is ready, as text or as JSON.
    pub say: Option<Say>,
    /// Look again, even if there is a report already.
    pub again: bool,
    report: Option<Report>,
    coming: Option<Mutex<mpsc::Receiver<Looked>>>,
    /// While the grid is open: everything as it was last looked at, the models
    /// of the animals, and when they were looked at.
    kept: Option<Kept>,
    animals: Known,
    last: Duration,
}

/// Everything in its place, ready to look at some of it again.
struct Kept {
    things: Vec<Thing>,
    around: Around,
}

/// What a look at the scene brings back.
struct Looked {
    report: Report,
    kept: Kept,
    /// Whether it was only at the animals.
    animals: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Say {
    Text,
    Json,
}

/// `alone` looks at the scene once, says what it found and stops.
pub struct CheckPlugin {
    pub alone: bool,
}

#[derive(Resource)]
struct Alone {
    frames: u32,
}

impl Plugin for CheckPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Checks>().add_systems(Last, (gather, receive).chain());
        if self.alone {
            app.insert_resource(Alone { frames: 0 });
        }
    }
}

/// The triangles of a model as they were loaded.
struct Raw {
    sheet: Sheet,
    joints: Vec<[u16; 4]>,
    weights: Vec<[f32; 4]>,
}

enum Pose {
    Still(Affine3A),
    /// Where each joint has moved the surface.
    Bent(Vec<Affine3A>),
}

/// One thing, still to be looked at.
struct Job {
    tag: Tag,
    origin: Affine3A,
    parts: Vec<(Arc<Raw>, Pose)>,
    /// Whether an animal should have its feet on something now.
    stands: bool,
    /// Height of the water where it is.
    level: Option<f32>,
}

fn raw(mesh: &Mesh) -> Option<Raw> {
    let points: Vec<Vec3> =
        mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()?.as_float3()?.iter().map(|&at| at.into()).collect();
    let list: Vec<u32> = match mesh.try_indices_option().ok()? {
        Some(list) => list.iter().map(|i| i as u32).collect(),
        None => (0..points.len() as u32).collect(),
    };
    let uvs = match mesh.try_attribute(Mesh::ATTRIBUTE_UV_0) {
        Ok(VertexAttributeValues::Float32x2(all)) => all.iter().map(|&uv| uv.into()).collect(),
        _ => Vec::new(),
    };
    let joints = match mesh.try_attribute(Mesh::ATTRIBUTE_JOINT_INDEX) {
        Ok(VertexAttributeValues::Uint16x4(all)) => all.clone(),
        _ => Vec::new(),
    };
    let weights = match mesh.try_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT) {
        Ok(VertexAttributeValues::Float32x4(all)) => all.clone(),
        _ => Vec::new(),
    };
    let sheet = Sheet { points, triangles: list.as_chunks::<3>().0.to_vec(), uvs, mask: None };
    Some(Raw { sheet, joints, weights })
}

/// The triangles of a mesh that was just made.
pub fn sheet(mesh: &Mesh) -> Option<Sheet> {
    Some(raw(mesh)?.sheet)
}

impl Raw {
    fn posed(&self, pose: &Pose) -> Sheet {
        let moves = match pose {
            Pose::Still(place) => return self.sheet.moved(*place),
            Pose::Bent(moves) => moves,
        };
        let bent = self.sheet.points.iter().enumerate().map(|(i, &at)| {
            let (Some(joints), Some(weights)) = (self.joints.get(i), self.weights.get(i)) else { return at };
            let parts = joints.iter().zip(weights).filter(|(_, weight)| **weight > 0.0);
            parts
                .filter_map(|(&joint, &weight)| {
                    Some(moves.get(joint as usize)?.transform_point3(at) * weight)
                })
                .sum()
        });
        Sheet { points: bent.collect(), ..self.sheet.clone() }
    }
}

/// Collects everything that is drawn, once all of it is there, and has it
/// looked at beside the drawing. While the grid is open, the animals are looked
/// at again and again, as nothing else goes anywhere.
#[expect(clippy::too_many_arguments, clippy::type_complexity, reason = "each is something Bevy hands in")]
fn gather(
    mut checks: ResMut<Checks>,
    mut alone: Option<ResMut<Alone>>,
    tags: Query<(Entity, &Tag, &GlobalTransform, Option<&ChildOf>)>,
    drawn: Drawn,
    (waiting, roamers): (Query<(), With<Part>>, Query<&Roamer>),
    (soil, pool, physics): (Option<Res<Soil>>, Res<Pool>, Option<Res<Physics>>),
    camera: Option<Single<(&GlobalTransform, &Projection), With<Eye>>>,
    time: Res<Time<Real>>,
    mut settled: Local<u32>,
) {
    let (Some(physics), Some(camera)) = (physics, camera) else { return };
    let checks = &mut *checks;
    if checks.coming.is_some() {
        return;
    }
    if !checks.grid && checks.kept.is_some() {
        // The animals go on, so what was found is soon wrong.
        checks.forget();
    }
    let first = checks.grid && checks.kept.is_none();
    let all = checks.again || first || (checks.say.is_some() && checks.report.is_none()) || alone.is_some();
    if !all && (!checks.grid || time.elapsed().saturating_sub(checks.last) < AGAIN) {
        return;
    }
    if all {
        let ready =
            !tags.is_empty() && waiting.is_empty() && tags.iter().all(|(entity, ..)| drawn.is_there(entity));
        if let Some(alone) = &mut alone {
            alone.frames += 1;
            // Something that never loads shouldn't keep it waiting for ever.
            if alone.frames < 3600 && !ready {
                return;
            }
        } else if !ready {
            return;
        }
        // Animals need a moment to stand properly.
        *settled += 1;
        if alone.is_some() && *settled < 90 {
            return;
        }
        checks.again = false;
    }
    checks.last = time.elapsed();

    // The models of animals are needed again soon.
    let (mut known, mut animals) = (Known::default(), std::mem::take(&mut checks.animals));
    let mut jobs: BTreeMap<(usize, usize), Job> = BTreeMap::new();
    for (entity, tag, place, parent) in tags.iter().filter(|(_, tag, ..)| all || tag.kind.is_animal()) {
        let at = place.translation();
        let roamer = parent.and_then(|parent| roamers.get(parent.parent()).ok());
        let job = jobs.entry(tag.key()).or_insert_with(|| Job {
            tag: tag.clone(),
            origin: place.affine(),
            parts: Vec::new(),
            stands: roamer.is_some_and(Roamer::stands),
            level: pool.level(at.x, at.z),
        });
        let known = if tag.kind.is_animal() { &mut animals } else { &mut known };
        job.parts.extend(drawn.parts(entity, known));
    }
    if checks.grid {
        checks.animals = animals;
    }
    if jobs.is_empty() {
        return;
    }
    let jobs: Vec<_> = jobs.into_values().collect();
    let (view, lens) = *camera;
    let fov = if let Projection::Perspective(lens) = lens { lens.fov } else { 0.6 };
    let (eye, points) = (view.translation(), 1080.0 / (2.0 * (fov / 2.0).tan()));
    let (sender, coming) = mpsc::channel();
    let kept = checks.kept.take();
    if let Some(mut kept) = kept.filter(|_| !all) {
        (kept.around.eye, kept.around.points) = (eye, points);
        std::thread::spawn(move || sender.send(look_again(jobs, kept)));
    } else {
        let around = Around {
            solids: Vec::new(),
            cushions: Vec::new(),
            soil: soil.as_deref().cloned(),
            inside: physics.inside,
            eye,
            points,
        };
        std::thread::spawn(move || sender.send(look(jobs, around)));
    }
    checks.coming = Some(Mutex::new(coming));
}

/// The triangles of what is drawn, in the pose it has now.
#[derive(SystemParam)]
#[expect(clippy::type_complexity, reason = "it is what Bevy calls these")]
pub struct Drawn<'w, 's> {
    drawn: Query<
        'w,
        's,
        (
            &'static Mesh3d,
            &'static GlobalTransform,
            Option<&'static SkinnedMesh>,
            Option<&'static VisibilityRange>,
            Option<&'static Aabb>,
        ),
        Without<Flat>,
    >,
    children: Query<'w, 's, &'static Children>,
    places: Query<'w, 's, &'static GlobalTransform>,
    meshes: Res<'w, Assets<Mesh>>,
    binds: Res<'w, Assets<SkinnedMeshInverseBindposes>>,
    server: Res<'w, AssetServer>,
}

/// Models that were read already.
#[derive(Default)]
pub struct Known {
    raw: HashMap<AssetId<Mesh>, Option<Arc<Raw>>>,
    masks: Masks,
}

impl Drawn<'_, '_> {
    fn all(&self, entity: Entity) -> impl Iterator<Item = Entity> + '_ {
        std::iter::once(entity).chain(self.children.iter_descendants(entity))
    }

    /// Whether its model is loaded.
    fn is_there(&self, entity: Entity) -> bool {
        self.all(entity).any(|one| self.drawn.contains(one))
    }

    fn part(&self, one: Entity, known: &mut Known) -> Option<(Arc<Raw>, Pose)> {
        let (mesh, place, skin, range, _) = self.drawn.get(one).ok()?;
        // The simpler versions for further away are the same thing again.
        if range.is_some_and(|range| range.start_margin.start > 0.0) {
            return None;
        }
        let Known { raw: all, masks } = known;
        let raw = all.entry(mesh.id()).or_insert_with(|| {
            let mut raw = raw(self.meshes.get(mesh)?)?;
            raw.sheet.mask = self.server.get_path(mesh.id()).and_then(|path| masks.of(&path.to_string()));
            Some(Arc::new(raw))
        });
        let raw = raw.clone()?;
        let bent = skin.and_then(|skin| {
            let binds = self.binds.get(&skin.inverse_bindposes)?;
            let joint = |(joint, bind): (&Entity, &Mat4)| {
                Some(self.places.get(*joint).ok()?.affine() * Affine3A::from_mat4(*bind))
            };
            skin.joints.iter().zip(binds.iter()).map(joint).collect::<Option<Vec<_>>>()
        });
        Some((raw, bent.map_or(Pose::Still(place.affine()), Pose::Bent)))
    }

    fn parts(&self, entity: Entity, known: &mut Known) -> Vec<(Arc<Raw>, Pose)> {
        self.all(entity).filter_map(|one| self.part(one, known)).collect()
    }

    /// How far it is to where a line first meets it.
    pub fn hit(&self, entity: Entity, from: Vec3, way: Vec3, known: &mut Known) -> Option<f32> {
        let near = |one: &Entity| {
            let Ok((_, place, skin, _, Some(aabb))) = self.drawn.get(*one) else { return true };
            let middle = place.transform_point(aabb.center.into());
            let off = middle - from;
            let size = place.scale().max_element() * Vec3::from(aabb.half_extents).length();
            // An animal can reach out of the box around its first pose.
            let size = if skin.is_some() { 2.0 * size + 0.1 } else { size };
            (off - way * off.dot(way)).length() < size
        };
        let parts: Vec<_> = self.all(entity).filter(near).filter_map(|one| self.part(one, known)).collect();
        parts.iter().filter_map(|(raw, pose)| raw.posed(pose).first_hit(from, way)).min_by(f32::total_cmp)
    }
}

/// The cut-out parts of leaves, from the pictures in the model files.
#[derive(Default)]
struct Masks(HashMap<String, Vec<Vec<Option<Arc<Mask>>>>>);

impl Masks {
    /// `path` is like `library/fern.glb#Mesh3/Primitive0`.
    fn of(&mut self, path: &str) -> Option<Arc<Mask>> {
        let (file, label) = path.split_once("#Mesh")?;
        let (mesh, part) = label.split_once("/Primitive")?;
        let all = self.0.entry(file.into()).or_insert_with(|| library::masks(file));
        all.get(mesh.parse::<usize>().ok()?)?.get(part.parse::<usize>().ok()?)?.clone()
    }
}

/// A thing in its place, with what is needed to judge it.
struct Thing {
    key: (usize, usize),
    tag: Tag,
    origin: Affine3A,
    stands: bool,
    level: Option<f32>,
    /// Spots on wood and stone, and on leaves and animals.
    hard: Vec<Spot>,
    soft: Vec<Spot>,
    shells: Vec<Shell>,
    low: Vec3,
    high: Vec3,
    middle: Vec3,
    /// Lies on the ground like moss, over most of its width.
    cushion: bool,
}

/// What things are looked at against.
struct Around {
    solids: Vec<usize>,
    cushions: Vec<usize>,
    soil: Option<Soil>,
    inside: Option<Inside>,
    eye: Vec3,
    /// How many points of the picture something 1 wide takes, 1 away.
    points: f32,
}

/// Does the same with everything in a list, on every processor. The results come
/// in the order of the list.
pub fn all_at_once<T: Send, U: Send>(list: Vec<T>, work: impl Fn(T) -> U + Sync) -> Vec<U> {
    let next = AtomicUsize::new(0);
    let list: Vec<_> = list.into_iter().map(|one| Mutex::new(Some(one))).collect();
    let done = Mutex::new(Vec::with_capacity(list.len()));
    // Two are left for the drawing.
    let workers = std::thread::available_parallelism().map_or(4, |all| all.get()).saturating_sub(2).max(1);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let which = next.fetch_add(1, Ordering::Relaxed);
                    let Some(one) = list.get(which) else { break };
                    let Some(one) = one.lock().ok().and_then(|mut one| one.take()) else { continue };
                    let made = work(one);
                    if let Ok(mut done) = done.lock() {
                        done.push((which, made));
                    }
                }
            });
        }
    });
    // Whichever was ready first: the same scene has to look the same every time.
    let mut done = done.into_inner().unwrap_or_default();
    done.sort_by_key(|&(which, _)| which);
    done.into_iter().map(|(_, made)| made).collect()
}

fn look(jobs: Vec<Job>, mut around: Around) -> Looked {
    let since = std::time::Instant::now();
    let mut things: Vec<Thing> = all_at_once(jobs, prepare);
    things.sort_by_key(|thing| thing.key);
    let which = |test: fn(&Thing) -> bool| {
        things.iter().enumerate().filter(|(_, thing)| test(thing)).map(|(i, _)| i).collect::<Vec<_>>()
    };
    around.solids = which(|thing| !thing.shells.is_empty());
    around.cushions = which(|thing| thing.cushion);
    let found = all_at_once((0..things.len()).collect(), |i| judge(&things, i, &around));
    let mut sits = Vec::new();
    let mut troubles = Vec::new();
    for (one, found) in found {
        sits.push(one);
        troubles.extend(found);
    }
    let mut troubles = once_each(troubles, &things);
    troubles.sort_by(|a, b| b.seen.total_cmp(&a.seen));
    let report = Report { things: things.len(), seconds: since.elapsed().as_secs_f32(), troubles, sits };
    Looked { report, kept: Kept { things, around }, animals: false }
}

/// Looks at the animals in their new places. Nothing else has to know about
/// them, as nothing rests on an animal. One processor is enough for the few.
fn look_again(jobs: Vec<Job>, mut kept: Kept) -> Looked {
    let since = std::time::Instant::now();
    let mut moved = Vec::new();
    for thing in jobs.into_iter().map(prepare) {
        if let Ok(i) = kept.things.binary_search_by_key(&thing.key, |old| old.key) {
            kept.things[i] = thing;
            moved.push(i);
        }
    }
    let (mut sits, mut troubles) = (Vec::new(), Vec::new());
    for (one, found) in moved.iter().map(|&i| judge(&kept.things, i, &kept.around)) {
        sits.push(one);
        troubles.extend(found.into_iter().map(|(trouble, _)| trouble));
    }
    let report = Report { things: moved.len(), seconds: since.elapsed().as_secs_f32(), troubles, sits };
    Looked { report, kept, animals: true }
}

/// Two stones in each other are found from both sides. The smaller one is said
/// to be in the larger.
fn once_each(troubles: Vec<(Trouble, Option<usize>)>, things: &[Thing]) -> Vec<Trouble> {
    let mut pairs: BTreeMap<((usize, usize), (usize, usize)), Trouble> = BTreeMap::new();
    let mut found = Vec::new();
    let size = |key| {
        things.iter().find(|thing| thing.key == key).map_or(0.0, |thing| thing.low.distance(thing.high))
    };
    for (trouble, other) in troubles {
        let Some(other) = other.map(|i| things[i].key) else {
            found.push(trouble);
            continue;
        };
        let pair = (trouble.tag.key().min(other), trouble.tag.key().max(other));
        let smaller = size(trouble.tag.key()) <= size(other);
        match pairs.entry(pair) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(trouble);
            }
            std::collections::btree_map::Entry::Occupied(mut entry) => {
                let old = entry.get();
                let (mm, seen) = (old.mm.max(trouble.mm), old.seen.max(trouble.seen));
                if smaller {
                    entry.insert(trouble);
                }
                let kept = entry.get_mut();
                (kept.mm, kept.seen) = (mm, seen);
            }
        }
    }
    found.extend(pairs.into_values());
    found
}

fn prepare(job: Job) -> Thing {
    let Job { tag, origin, parts, stands, level } = job;
    let mut thing = Thing {
        key: tag.key(),
        origin,
        stands,
        level,
        hard: Vec::new(),
        soft: Vec::new(),
        shells: Vec::new(),
        low: Vec3::INFINITY,
        high: Vec3::NEG_INFINITY,
        middle: Vec3::ZERO,
        cushion: false,
        tag,
    };
    let sheets: Vec<_> = parts.iter().map(|(raw, pose)| raw.posed(pose)).collect();
    let whole: f32 = sheets.iter().map(Sheet::area).sum();
    // A spot for every 3 by 3 mm, within reason.
    let count = (whole / 0.0009).clamp(400.0, 5000.0);
    for sheet in sheets {
        let hard = match thing.tag.kind {
            Kind::Solid | Kind::Glass => true,
            Kind::Tree => sheet.is_closed(),
            _ => false,
        };
        let spots = sheet.spots((count * sheet.area() / whole.max(1e-9)).ceil() as usize);
        if hard { &mut thing.hard } else { &mut thing.soft }.extend(spots);
        if hard {
            thing.shells.push(Shell::new(sheet));
        }
    }
    let mut weight = 0.0;
    for spot in thing.hard.iter().chain(&thing.soft) {
        thing.low = thing.low.min(spot.at);
        thing.high = thing.high.max(spot.at);
        thing.middle += spot.at * spot.area;
        weight += spot.area;
    }
    thing.middle /= weight.max(1e-9);
    thing.cushion = thing.tag.kind == Kind::Plant
        && is_cushion(&thing.soft, origin.transform_vector3(Vec3::Y).normalize_or(Vec3::Y));
    thing
}

impl Around {
    /// Whether nothing solid is between a place and the camera.
    fn sees(&self, things: &[Thing], at: Vec3, but: Option<usize>) -> bool {
        let way = self.eye - at;
        let far = way.length();
        let way = way / far.max(1e-6);
        let from = at + way * 0.02;
        let far = (far - 0.02).min(20.0);
        let tank = |thing: &Thing| thing.tag.kind == Kind::Glass;
        let behind_soil = self.soil.as_ref().is_some_and(|soil| soil.hit(from, way, far.min(8.0)).is_some());
        !behind_soil
            && !self
                .solids
                .iter()
                .filter(|&&i| Some(i) != but)
                .map(|&i| &things[i])
                .filter(|thing| !tank(thing))
                .flat_map(|thing| &thing.shells)
                .any(|shell| shell.hit(from, way, far).is_some())
    }

    /// How large something looks in the picture. A thing that is in the wrong
    /// place as a whole (`but`) doesn't hide itself.
    fn seen(&self, things: &[Thing], places: &[Vec3], size: f32, but: Option<usize>) -> f32 {
        let few: Vec<_> = places.iter().step_by((places.len() / 12).max(1)).collect();
        let open =
            few.iter().filter(|&&&at| self.sees(things, at, but)).count() as f32 / few.len().max(1) as f32;
        let away = places.first().map_or(10.0, |at| at.distance(self.eye)).max(0.1);
        size * self.points / away * (0.1 + 0.9 * open)
    }
}

type Found = (Sits, Vec<(Trouble, Option<usize>)>);

#[expect(clippy::too_many_lines, reason = "one rule after the other, each short")]
fn judge(things: &[Thing], i: usize, around: &Around) -> Found {
    let thing = &things[i];
    let kind = thing.tag.kind;
    let mut found = Vec::new();
    let whole: f32 = thing.hard.iter().chain(&thing.soft).map(|spot| spot.area).sum::<f32>().max(1e-9);
    let mut tell = |what, other: Option<usize>, at: Vec3, far: f32, area: f32, seen: f32| {
        let trouble = Trouble {
            name: thing.tag.name.to_string(),
            copy: thing.tag.copy,
            what,
            other: other.map_or(String::new(), |i| {
                let tag = &things[i].tag;
                if tag.copy > 1 { format!("{} {}", tag.name, tag.copy) } else { tag.name.to_string() }
            }),
            at: at.to_array(),
            mm: far * MM,
            part: (area / whole).min(1.0),
            seen,
            tag: thing.tag.clone(),
            // A leg is soon somewhere else, the body is not.
            on: thing.origin.inverse().transform_point3(if kind.is_animal() { thing.middle } else { at }),
            missed: 0,
        };
        let pair = other.filter(|&i| !things[i].shells.is_empty() && !thing.shells.is_empty());
        found.push((trouble, pair));
    };
    let near: Vec<usize> = around
        .solids
        .iter()
        .copied()
        .filter(|&j| j != i && things[j].shells.iter().any(|shell| shell.near(thing.low, thing.high, 1.2)))
        .collect();
    let beside = Near {
        soil: around.soil.as_ref(),
        inside: around.inside,
        shells: near.iter().flat_map(|&j| &things[j].shells).collect(),
    };
    let size = thing.low.distance(thing.high);
    let is_animal = kind.is_animal();
    // Where a plant grows out of something.
    let rooted = Rooted::new(&thing.origin, &thing.soft);
    let plant = matches!(kind, Kind::Plant | Kind::Tree | Kind::Floating).then_some(&rooted);
    let spots = || thing.hard.iter().chain(&thing.soft);

    if kind != Kind::Glass {
        let is_apart = |other: &Tag| other.part_of.is_none() || other.part_of != thing.tag.part_of;
        for &j in near.iter().filter(|&&j| things[j].tag.kind != Kind::Glass && is_apart(&things[j].tag)) {
            let mut deep = Deep::default();
            for shell in things[j].shells.iter().filter(|shell| shell.near(thing.low, thing.high, 0.0)) {
                let more = fit::clip(shell, spots(), plant);
                if more.most > deep.most {
                    (deep.most, deep.at) = (more.most, more.at);
                }
                deep.area += more.area;
                deep.out.extend(more.out);
            }
            let part = deep.area / whole;
            let wrong = match kind {
                // It grows up against stones and over them.
                _ if thing.cushion => part > 0.6,
                Kind::Solid | Kind::Tree => deep.most > LEAN,
                Kind::Walker | Kind::Free { .. } => deep.most > FIRM && part > 0.004,
                _ => deep.most > BRUSH && part > 0.004,
            };
            if wrong {
                let seen = around.seen(things, &deep.out, deep.size(), None);
                tell("inside", Some(j), deep.at, deep.most, deep.area, seen);
            }
        }
        // Out through the panes, or through the wall of a jar.
        let mut out = Deep::default();
        if let Some(inside) = around.inside.filter(|inside| inside.holds(thing.middle)) {
            for spot in thing.hard.iter().chain(&thing.soft) {
                let over = (inside.low - spot.at).max(spot.at - inside.high.with_y(f32::MAX)).max_element();
                if over > 0.0 {
                    out.add(spot, over, spot.at);
                }
            }
        }
        for &j in near.iter().filter(|&&j| things[j].tag.kind == Kind::Glass && around.inside.is_none()) {
            for shell in things[j].shells.iter().filter(|shell| shell.holds(thing.middle)) {
                for spot in thing.hard.iter().chain(&thing.soft) {
                    if !shell.holds(spot.at)
                        && let Some((far, _)) = shell.nearest(spot.at, 0.4)
                    {
                        out.add(spot, far, spot.at);
                    }
                }
            }
        }
        if out.most > TOUCH && out.area > 0.002 * whole {
            let seen = around.seen(things, &out.out, out.size(), None);
            tell("outside", None, out.at, out.most, out.area, seen);
        }
    }

    // What it stands on.
    let (mut rests, mut hangs) = (0.0, 0.0);
    let all: Vec<_> = thing.hard.iter().chain(&thing.soft).map(|spot| spot.at).collect();
    let some: Vec<_> = all.iter().copied().step_by((all.len() / 12).max(1)).collect();
    match kind {
        Kind::Glass => {}
        Kind::Solid | Kind::Tree => {
            let (mut least, mut lowest, mut sunk, mut deepest) = (f32::MAX, thing.middle, 0.0, 0.0_f32);
            for spot in &thing.hard {
                let far = beside.gap(spot.at, 1.0);
                if far < least {
                    (least, lowest) = (far, spot.at);
                }
                if far < 0.0 {
                    sunk += spot.area;
                    deepest = deepest.min(far);
                }
            }
            // Beside the ground and the tank things stand on tables of their own.
            let known = least < f32::MAX;
            if known && least > TOUCH {
                let seen = around.seen(things, &some, (least * size).sqrt(), Some(i));
                tell("floats", None, lowest, least, whole, seen);
            } else if known {
                // Of a tree it is the roots that should lie on the ground.
                let tall = thing.high.y - thing.low.y;
                let part_of = |spot: &&Spot| spot.at.y < thing.low.y + 0.12 * tall;
                let feet: Vec<_> = thing.hard.iter().filter(part_of).copied().collect();
                let tree = kind == Kind::Tree;
                let found = beside.hanging(if tree { &feet } else { &thing.hard });
                hangs = found.part;
                if if tree { found.part > 0.1 } else { found.is_wrong() } {
                    let at = found.places.get(found.places.len() / 2).copied().unwrap_or(lowest);
                    let share = found.part;
                    let seen = around.seen(
                        things,
                        &found.places,
                        (found.far.min(size) * size * share).sqrt(),
                        Some(i),
                    );
                    tell("hangs", None, at, found.far, share * whole, seen);
                }
            }
            rests = least;
            if sunk > 0.985 * whole {
                tell("buried", None, thing.middle, -deepest, sunk, 1.0);
            }
        }
        Kind::Plant | Kind::Floating => {
            let (least, lowest) = beside.root_gap(&thing.soft, &rooted, thing.cushion);
            rests = least;
            if kind == Kind::Floating {
                let off = thing.level.map_or(least, |level| (thing.low.y - level).abs());
                if off > 0.12 {
                    let seen = around.seen(things, &some, (off * size).sqrt(), Some(i));
                    tell(
                        if thing.level.is_some() { "dry" } else { "floats" },
                        None,
                        rooted.root,
                        off,
                        whole,
                        seen,
                    );
                }
            } else {
                // Moss under it is as good as soil.
                let on_moss = || {
                    around.cushions.iter().filter(|&&j| j != i).map(|&j| &things[j]).any(|moss| {
                        moss.low.cmple(lowest + 0.05).all()
                            && moss.high.cmpge(lowest - 0.05).all()
                            && moss.soft.iter().any(|spot| spot.at.distance(lowest) < 0.05)
                    })
                };
                if least > TOUCH && !on_moss() {
                    let seen = around.seen(things, &some, (least * size).sqrt(), Some(i));
                    tell("floats", None, lowest, least, whole, seen);
                }
                if thing.cushion {
                    // Its rim should lie down everywhere.
                    let (part, loose) = beside.loose_rim(&thing.soft, &rooted);
                    hangs = part;
                    if part > 0.25 {
                        let far = loose.iter().map(|(far, _)| *far).sum::<f32>() / loose.len() as f32;
                        let places: Vec<_> = loose.iter().map(|(_, spot)| spot.at).collect();
                        let area = loose.iter().map(|(_, spot)| spot.area).sum();
                        let seen = around.seen(things, &places, (far * size * 0.5).sqrt(), Some(i));
                        tell("floats", None, places[places.len() / 2], far, area, seen);
                    }
                }
            }
        }
        Kind::Walker => {
            let (mut least, mut lowest) = (f32::MAX, thing.middle);
            for spot in &thing.soft {
                let far = beside.gap(spot.at, 1.0);
                if far < least {
                    (least, lowest) = (far, spot.at);
                }
            }
            rests = least;
            if thing.stands && least > TOUCH {
                let seen = around.seen(things, &some, (least * size).sqrt(), Some(i));
                tell("floats", None, lowest, least, whole, seen);
            }
        }
        Kind::Free { wet } => {
            if wet && thing.level.is_none_or(|level| thing.middle.y > level) {
                let far = thing.level.map_or(0.0, |level| thing.middle.y - level);
                let seen = around.seen(things, &some, size, Some(i));
                tell("dry", None, thing.middle, far, whole, seen);
            }
        }
    }
    // Leaves and animals don't go into the ground.
    if !matches!(kind, Kind::Solid | Kind::Glass) {
        let deep = beside.sunk(&thing.soft, plant);
        let part = deep.area / whole;
        if thing.cushion || kind == Kind::Tree {
            if part > 0.8 {
                tell("buried", None, thing.middle, deep.most, deep.area, 1.0);
            }
        } else if is_animal && deep.most > FIRM && part > 0.004 || deep.most > 0.05 && part > 0.04 {
            let seen = around.seen(things, &deep.out, deep.size(), None);
            tell("underground", None, deep.at, deep.most, deep.area, seen);
        }
    }
    let sits = Sits {
        name: thing.tag.name.to_string(),
        copy: thing.tag.copy,
        at: thing.middle.to_array(),
        gap_mm: rests * MM,
        hangs,
    };
    (sits, found)
}

fn receive(mut checks: ResMut<Checks>, alone: Option<Res<Alone>>, mut exit: MessageWriter<AppExit>) {
    let Some(looked) = checks.coming.as_ref().and_then(|coming| coming.lock().ok()?.try_recv().ok()) else {
        return;
    };
    let Looked { report, kept, animals } = looked;
    checks.coming = None;
    checks.kept = checks.grid.then_some(kept);
    if animals {
        if let Some(old) = &mut checks.report {
            old.renew(report.troubles, report.sits);
        }
        return;
    }
    if alone.is_some() {
        for line in report.text(60) {
            println!("{line}");
        }
        println!("{}", report.json());
        exit.write(AppExit::Success);
    }
    match checks.say.take() {
        Some(Say::Json) => eprintln!("@check {}", report.json()),
        Some(Say::Text) => {
            for line in report.text(40) {
                eprintln!("@check {line}");
            }
        }
        None => {}
    }
    checks.report = Some(report);
}

impl Checks {
    /// Forgets what it found, because the scene is another one now.
    pub fn forget(&mut self) {
        (self.report, self.coming, self.kept) = (None, None, None);
        self.animals = Known::default();
    }

    /// Whether it knows how a thing sits at the moment. Animals move on, and are
    /// only followed while the grid is open.
    pub fn knows(&self, kind: Kind) -> bool {
        self.is_ready() && (self.grid || !kind.is_animal())
    }

    pub fn is_ready(&self) -> bool {
        self.report.is_some()
    }

    pub fn things(&self) -> usize {
        self.report.as_ref().map_or(0, |report| report.things)
    }

    /// What is wrong and with which thing, the most visible trouble first.
    pub fn wrong(&self) -> impl Iterator<Item = (&Tag, &Trouble)> {
        self.report.iter().flat_map(|report| &report.troubles).map(|one| (&one.tag, one))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block of this size, 1 by 1 by 1 if it is 1, standing at `at`.
    fn block(object: usize, kind: Kind, size: f32, at: Vec3) -> Job {
        let raw = raw(&Cuboid::from_length(size).into()).unwrap();
        let place = Affine3A::from_translation(at + Vec3::Y * size / 2.0);
        let name = if kind.is_animal() { "frog" } else { "stone" }.into();
        Job {
            tag: Tag { object, name, copy: 1, nth: 0, part_of: None, kind },
            origin: place,
            parts: vec![(Arc::new(raw), Pose::Still(place))],
            stands: true,
            level: None,
        }
    }

    fn frog(x: f32) -> Job {
        block(1, Kind::Walker, 0.2, Vec3::new(x, 1.0, 0.0))
    }

    #[test]
    fn a_frog_is_followed_out_of_a_stone_and_back() {
        let around = Around {
            solids: Vec::new(),
            cushions: Vec::new(),
            soil: None,
            inside: None,
            eye: Vec3::new(0.0, 2.0, 9.0),
            points: 1000.0,
        };
        let stone = || block(0, Kind::Solid, 1.0, Vec3::ZERO);
        let wall = || block(2, Kind::Solid, 1.0, Vec3::new(1.0, 0.5, 0.0));
        let Looked { mut report, mut kept, .. } = look(vec![stone(), frog(0.45), wall()], around);
        let of_frog = |report: &Report| report.troubles.iter().filter(|one| one.name == "frog").count();
        assert_eq!(of_frog(&report), 1);
        let found = report.troubles.iter().find(|one| one.name == "frog").unwrap();
        let there = GlobalTransform::from(frog(0.45).origin);
        assert!(found.place(&there).distance(there.translation()) < 0.02);
        let away = GlobalTransform::from(frog(-3.0).origin);
        assert!(found.place(&away).distance(away.translation()) < 0.02);

        for (x, count) in [(0.0, 1), (0.0, 0), (0.45, 1), (0.46, 1)] {
            let looked = look_again(vec![frog(x)], kept);
            kept = looked.kept;
            report.renew(looked.report.troubles, looked.report.sits);
            assert_eq!(of_frog(&report), count, "at {x}");
        }
        assert_eq!(report.things, 3);
    }

    #[test]
    fn what_is_known_keeps_its_place_in_the_list() {
        let one = |object, seen| Trouble {
            name: "frog".into(),
            copy: object,
            what: "inside",
            other: "stone".into(),
            at: [0.0; 3],
            mm: 3.0,
            part: 0.1,
            seen,
            tag: block(object, Kind::Walker, 1.0, Vec3::ZERO).tag,
            on: Vec3::ZERO,
            missed: 0,
        };
        let mut report = Report { troubles: vec![one(1, 9.0), one(2, 5.0)], ..default() };
        report.renew(vec![one(3, 7.0), one(2, 20.0), one(1, 4.0)], Vec::new());
        let order: Vec<_> = report.troubles.iter().map(|one| one.tag.object).collect();
        assert_eq!(order, [3, 1, 2]);
    }

    #[test]
    fn results_keep_their_order() {
        // The first ones take longest, so they are ready last.
        let made = all_at_once((0..40_u64).collect(), |i| {
            std::thread::sleep(std::time::Duration::from_millis(40 - i));
            i
        });
        assert_eq!(made, (0..40).collect::<Vec<_>>());
    }
}
