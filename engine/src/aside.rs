//! Leaves lie against stones, wood, glass and the ground, and never go through
//! them.
//!
//! A leaf that would go into something turns about its stem, by as little as
//! will do, and takes along all that grows on it. What still doesn't fit is laid
//! along the surface. Only such plants get a shape of their own. All others go
//! on sharing theirs, which is what keeps many plants light. It is done again
//! when a plant or something beside it has been moved and lies still.

use std::{
    cell::RefCell,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

use bevy::{mesh::VertexAttributeValues, platform::collections::HashMap, prelude::*, tasks::ComputeTaskPool};
use rapier3d::prelude::ColliderHandle;

use crate::{
    physics::Physics,
    soil::Soil,
    sway::{Grown, points_of},
};

/// Room between a leaf and what it lies on: a millimetre.
const ROOM: f32 = 0.01;
/// Seconds between two looks at what has moved.
const LOOKS: f32 = 0.4;
/// Seconds in one picture that this may take, unless one plant takes longer.
const MOST: f32 = 0.004;
/// Seconds that a scene takes to open, in which it may take longer.
const OPENS: f32 = 4.0;

/// Leaves of a plant, and their shape when nothing is in the way.
#[derive(Component)]
pub struct Foliage {
    pub free: Handle<Mesh>,
    pub grown: Arc<Grown>,
    /// Which plant it is, for the check.
    pub name: String,
    /// Where it was the last time someone looked.
    seen: Option<GlobalTransform>,
    /// Where it was when its leaves were laid.
    laid: Option<GlobalTransform>,
}

impl Foliage {
    pub fn new(name: String, free: Handle<Mesh>, grown: Arc<Grown>) -> Self {
        Self { name, free, grown, seen: None, laid: None }
    }
}

impl Foliage {
    /// Whether its leaves were laid since it, or something beside it, moved.
    pub fn is_laid(&self) -> bool {
        self.laid.is_some()
    }
}

/// Microseconds that laying leaves took, for the check.
pub static TOOK: AtomicU64 = AtomicU64::new(0);

/// How many places were compared with the real surfaces, for the check.
pub static ASKED: AtomicU64 = AtomicU64::new(0);

/// Distances to everything solid, on a grid that is only filled in where leaves
/// are and where something is near. Finding the nearest triangle is slow, and
/// the leaves of a plant ask about much the same places again and again. It
/// lasts as long as one plant is being laid.
struct Field<F: Fn(Vec3) -> f32> {
    real: F,
    known: RefCell<HashMap<IVec3, f32>>,
}

/// Three millimetres, less than a leaf is wide.
const FINE: f32 = 0.03;

impl<F: Fn(Vec3) -> f32> Field<F> {
    fn new(real: F) -> Self {
        Self { real, known: default() }
    }

    fn corner(&self, at: IVec3) -> f32 {
        *self.known.borrow_mut().entry(at).or_insert_with(|| {
            ASKED.fetch_add(1, Ordering::Relaxed);
            (self.real)(at.as_vec3() * FINE)
        })
    }

    /// How far a place is from anything solid, less than 0 inside. It is only
    /// exact where that is less than a few millimetres.
    fn away(&self, at: Vec3) -> f32 {
        let low = (at / FINE).floor();
        let part = at / FINE - low;
        let low = low.as_ivec3();
        // Distances never differ by more than the way between two places, so
        // far from everything one corner says enough.
        let first = self.corner(low);
        if first > FINE * 2.5 {
            return first - at.distance(low.as_vec3() * FINE);
        }
        let edge = |y: i32, z: i32| {
            let (a, b) = (IVec3::new(0, y, z), IVec3::new(1, y, z));
            self.corner(low + a).lerp(self.corner(low + b), part.x)
        };
        let side = |z: i32| edge(0, z).lerp(edge(1, z), part.y);
        side(0).lerp(side(1), part.z)
    }

    /// How far the nearest of many places is from anything solid, or something
    /// less than `enough` if it is less. Whole groups that are further away than
    /// they are large need to be looked at only once.
    /// More than `plenty` doesn't matter.
    fn least(&self, all: &[Vec3], enough: f32, plenty: f32) -> f32 {
        let Some((middle, wide)) = ball(all) else { return f32::MAX };
        let away = self.away(middle);
        if all.len() == 1 {
            return away;
        }
        if away - wide >= plenty {
            return away - wide;
        }
        if away + wide < enough {
            return away + wide;
        }
        let (one, other) = all.split_at(all.len() / 2);
        let first = self.least(one, enough, plenty);
        if first < enough { first } else { first.min(self.least(other, enough, plenty)) }
    }
}

impl<F: Fn(Vec3) -> f32> Field<F> {
    /// How much room is missing in all of many places together, or something
    /// more than `most` if it is more.
    fn missing(&self, all: &[Vec3], most: f32) -> f32 {
        let Some((middle, wide)) = ball(all) else { return 0.0 };
        let away = self.away(middle);
        if all.len() == 1 {
            return (ROOM - away).max(0.0);
        }
        if away - wide >= ROOM {
            return 0.0;
        }
        let (one, other) = all.split_at(all.len() / 2);
        let first = self.missing(one, most);
        if first > most { first } else { first + self.missing(other, most - first) }
    }
}

/// The middle of some places, and how far the furthest is from it.
fn ball(all: &[Vec3]) -> Option<(Vec3, f32)> {
    let low = all.iter().copied().reduce(Vec3::min)?;
    let high = all.iter().copied().reduce(Vec3::max)?;
    let middle = (low + high) / 2.0;
    Some((middle, all.iter().map(|at| at.distance_squared(middle)).fold(0.0, f32::max).sqrt()))
}

type Span = (Vec3, Vec3);

/// Where everything solid was: at the last look, and when it last lay still.
#[derive(Default)]
struct Seen {
    /// When the scene was opened.
    opened: f32,
    since: f32,
    last: HashMap<ColliderHandle, Span>,
    known: HashMap<ColliderHandle, Span>,
}

impl Seen {
    /// The places where something came to rest or went away.
    fn changes(&mut self, now: HashMap<ColliderHandle, Span>) -> Vec<Span> {
        let same = |a: &Span, b: &Span| a.0.distance(b.0) < 2e-3 && a.1.distance(b.1) < 2e-3;
        let mut changed = Vec::new();
        self.known.retain(|handle, span| {
            let stays = now.contains_key(handle);
            if !stays {
                changed.push(*span);
            }
            stays
        });
        for (handle, span) in &now {
            let rests = self.last.get(handle).is_some_and(|before| same(before, span));
            if rests && !self.known.get(handle).is_some_and(|known| same(known, span)) {
                changed.extend(self.known.insert(*handle, *span));
                changed.push(*span);
            }
        }
        self.last = now;
        changed
    }
}

fn lie_aside(
    mut plants: Query<(Entity, &GlobalTransform, &mut Foliage, &mut Mesh3d)>,
    mut meshes: ResMut<Assets<Mesh>>,
    physics: Option<Res<Physics>>,
    soil: Option<Res<Soil>>,
    time: Res<Time>,
    mut seen: Local<Seen>,
) {
    let Some(physics) = physics else { return };
    if physics.is_added() {
        *seen = Seen { since: LOOKS, opened: time.elapsed_secs(), ..default() };
    }
    seen.since += time.delta_secs();
    if seen.since >= LOOKS {
        seen.since = 0.0;
        let changed = seen.changes(physics.solids());
        for (_, place, mut plant, _) in &mut plants {
            let plant = plant.bypass_change_detection();
            let rests = plant.seen.is_some_and(|before| is_near(&before, place));
            plant.seen = Some(*place);
            if !rests {
                // Water lilies are never still, and nothing is where they are.
                continue;
            }
            let reach = Vec3::splat(plant.grown.long * place.scale().max_element() + ROOM * 2.0);
            let (low, high) = (place.translation() - reach, place.translation() + reach);
            let touches = |span: &Span| span.0.cmple(high).all() && span.1.cmpge(low).all();
            if plant.laid.is_some_and(|laid| !is_near(&laid, place)) || changed.iter().any(touches) {
                plant.laid = None;
            }
        }
    }
    let begun = Instant::now();
    let pool = ComputeTaskPool::get();
    loop {
        // As many at once as the processor can do.
        let mut some = Vec::new();
        for (entity, place, plant, _) in &plants {
            let rests = plant.seen.is_some_and(|before| is_near(&before, place));
            if plant.laid.is_none() && rests && meshes.contains(&plant.free) {
                some.push((entity, *place, plant.free.clone(), plant.grown.clone()));
                if some.len() >= pool.thread_num().max(1) {
                    break;
                }
            }
        }
        if some.is_empty() {
            break;
        }
        let (free, physics, soil) = (&*meshes, &*physics, soil.as_deref());
        let found = pool.scope(|scope| {
            for (_, place, mesh, grown) in &some {
                scope.spawn(async move {
                    let free = free.get(mesh)?;
                    let reach = grown.long * place.scale().max_element() + 0.3;
                    let beside = physics.beside(place.translation(), reach, soil);
                    let away = |at: Vec3| beside.away(at, 0.25);
                    let out = |at: Vec3| beside.out_of(at, ROOM);
                    let own = lay(&points_of(free), grown, place.affine().into(), away, out);
                    own.map(|laid| laid.shape(free))
                });
            }
        });
        for ((entity, place, free, _), own) in some.into_iter().zip(found) {
            let Ok((_, _, mut plant, mut shape)) = plants.get_mut(entity) else { continue };
            let wanted = own.map_or(free, |own| meshes.add(own));
            if shape.0 != wanted {
                shape.0 = wanted;
            }
            plant.laid = Some(place);
        }
        // While a scene opens nobody sees it yet.
        let most = if time.elapsed_secs() - seen.opened < OPENS { MOST * 5.0 } else { MOST };
        if begun.elapsed().as_secs_f32() > most {
            break;
        }
    }
    TOOK.fetch_add(begun.elapsed().as_micros() as u64, Ordering::Relaxed);
}

fn is_near(a: &GlobalTransform, b: &GlobalTransform) -> bool {
    a.affine().abs_diff_eq(b.affine(), 1e-3)
}

/// How the leaves of one plant lie, as it sees them itself.
struct Laid {
    points: Vec<Vec3>,
    turns: Vec<Quat>,
    hinges: Vec<[f32; 2]>,
}

impl Laid {
    fn shape(self, free: &Mesh) -> Mesh {
        let mut mesh = free.clone();
        if let Some(VertexAttributeValues::Float32x3(all)) = mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL) {
            for (normal, turn) in all.iter_mut().zip(&self.turns) {
                *normal = (*turn * Vec3::from(*normal)).into();
            }
        }
        if let Some(VertexAttributeValues::Float32x4(all)) = mesh.attribute_mut(Mesh::ATTRIBUTE_TANGENT) {
            for (tangent, turn) in all.iter_mut().zip(&self.turns) {
                let along = *turn * Vec3::new(tangent[0], tangent[1], tangent[2]);
                *tangent = along.extend(tangent[3]).into();
            }
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.points);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, self.hinges);
        mesh
    }
}

/// Lays the leaves of a plant that stands at `place`, or says nothing if none
/// is in the way of anything. `away` is how far a place is from everything
/// solid, less than 0 inside, and `out` the best place near it that is outside,
/// with how far that one is from everything.
fn lay(
    points: &[Vec3],
    grown: &Grown,
    place: Mat4,
    away: impl Fn(Vec3) -> f32,
    out: impl Fn(Vec3) -> (Vec3, f32),
) -> Option<Laid> {
    let back = place.inverse();
    let turned = place.to_scale_rotation_translation().1;
    let mut found = points.to_vec();
    let mut turns = vec![Quat::IDENTITY; points.len()];
    let mut hinges = grown.hinges.clone();
    // What was done to each leaf, in the room, and how freely it still moves.
    let mut done: Vec<(Mat4, f32)> = Vec::with_capacity(grown.leaves.len());
    let mut any = false;
    let field = Field::new(away);
    for leaf in &grown.leaves {
        let (carried, freely) =
            leaf.held_by.and_then(|by| done.get(by)).copied().unwrap_or((Mat4::IDENTITY, 1.0));
        let seen = carried * place;
        let stem = seen.transform_point3(leaf.stem);
        let all: Vec<Vec3> = leaf.points.iter().map(|&i| seen.transform_point3(points[i as usize])).collect();
        let long = all.iter().map(|at| at.distance(stem)).fold(0.0, f32::max);
        // It has to begin somewhere, which is in the ground or in the wood.
        let begins =
            if leaf.held_by.is_some() { long * 0.1 } else { (long * 0.15).max(0.04).min(long * 0.5) };
        let mut checked: Vec<Vec3> = all.iter().copied().filter(|at| at.distance(stem) > begins).collect();
        // Those that are close to each other come after each other.
        checked.sort_by(|a, b| a.distance_squared(stem).total_cmp(&b.distance_squared(stem)));
        // How far it swings in the breeze.
        let swings = (0.1 * long / (1.0 + long)).max(ROOM);
        let mut turn = Quat::IDENTITY;
        let mut free = field.least(&checked, f32::MIN, swings);
        if free < ROOM && !checked.is_empty() {
            let some: Vec<Vec3> = checked.iter().copied().step_by(checked.len().div_ceil(24)).collect();
            turn = least_turn(&some, stem, |turn, most| {
                let turned: Vec<Vec3> = some.iter().map(|&at| stem + turn * (at - stem)).collect();
                field.missing(&turned, most)
            });
            for at in &mut checked {
                *at = stem + turn * (*at - stem);
            }
            free = field.least(&checked, 0.0, swings);
        }
        let turned_by = Mat4::from_translation(stem) * Mat4::from_quat(turn) * Mat4::from_translation(-stem);
        let whole = turned_by * carried;
        // Beside something it can't swing as far as it would.
        let freely = freely.min((free / swings).clamp(0.03, 1.0));
        done.push((whole, freely));
        if whole == Mat4::IDENTITY && freely >= 1.0 {
            continue;
        }
        any = true;
        let rotation = turned.inverse() * whole.to_scale_rotation_translation().1 * turned;
        for (&i, at) in leaf.points.iter().zip(&all) {
            let i = i as usize;
            let mut at = turned_by.transform_point3(*at);
            if free < ROOM * 2.0 && at.distance(stem) > begins && (field.real)(at) < ROOM * 0.5 {
                // Between two things that touch there may be no way out but back
                // towards where the leaf comes from.
                let mut best = out(at);
                for i in 1..5 {
                    if best.1 >= 0.0 {
                        break;
                    }
                    let nearer = out(at.lerp(stem, i as f32 * 0.18));
                    if nearer.1 > best.1 {
                        best = nearer;
                    }
                }
                at = best.0;
            }
            found[i] = back.transform_point3(at);
            turns[i] = rotation;
            hinges[i][0] *= freely;
        }
    }
    any.then_some(Laid { points: found, turns, hinges })
}

/// The smallest turn about its stem that gets a leaf out of everything, or the
/// one that leaves the least of it inside. `missing` says how much of its places
/// is still missing room, and may stop once that is more than what it is given.
fn least_turn(all: &[Vec3], stem: Vec3, missing: impl Fn(Quat, f32) -> f32) -> Quat {
    let middle = all.iter().sum::<Vec3>() / all.len().max(1) as f32;
    let along = (middle - stem).normalize_or(Vec3::Y);
    let side = along.any_orthonormal_vector();
    let axes: [Vec3; 8] =
        std::array::from_fn(|i| Quat::from_axis_angle(along, i as f32 * std::f32::consts::FRAC_PI_4) * side);
    let mut best = (missing(Quat::IDENTITY, f32::MAX), Quat::IDENTITY);
    for step in 1..=11 {
        if best.0 < 1e-3 {
            break;
        }
        // Small turns in small steps. A larger one has to be worth it.
        let angle = 0.05 * step as f32 + 0.011 * (step * step) as f32;
        let most = best.0 * 0.97 - 1e-4;
        for axis in axes {
            let turn = Quat::from_axis_angle(axis, angle);
            let left = missing(turn, best.0.min(most));
            if left < best.0.min(most) {
                best = (left, turn);
            }
        }
    }
    best.1
}

/// Counts points of leaves that are inside of something, for the check.
pub fn inside(
    points: &[Vec3],
    grown: &Grown,
    place: Mat4,
    away: impl Fn(Vec3) -> f32,
) -> (usize, usize, f32) {
    let (mut all, mut bad, mut deepest) = (0, 0, 0.0_f32);
    for leaf in &grown.leaves {
        let stem = leaf.stem;
        let long = leaf.points.iter().map(|&i| points[i as usize].distance(stem)).fold(0.0, f32::max);
        for &i in &leaf.points {
            let at = points[i as usize];
            if at.distance(stem) > long * 0.25 {
                let deep = -away(place.transform_point3(at));
                all += 1;
                bad += usize::from(deep > 0.01);
                deepest = deepest.max(deep);
            }
        }
    }
    (all, bad, deepest)
}

pub struct AsidePlugin;

impl Plugin for AsidePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, lie_aside.after(crate::nature::live));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sway;

    /// A long leaf that leans over, seen as two rows of points.
    fn leaf() -> Mesh {
        let mut points = Vec::new();
        for i in 0..=20 {
            let t = i as f32 / 20.0;
            for side in [-0.03, 0.03] {
                points.push(Vec3::new(t * 0.8, t * 0.4, side * (1.0 - t)));
            }
        }
        let corners = (0..20).flat_map(|i| [0, 1, 2, 1, 3, 2].map(|corner| i * 2 + corner)).collect();
        Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
            .with_inserted_indices(bevy::mesh::Indices::U32(corners))
    }

    fn laid(stone: Vec3, half: Vec3) -> (Vec<Vec3>, Option<Laid>, Physics) {
        let mut physics = Physics::new(30.0);
        physics.add_box(Transform::from_translation(stone), half);
        physics.step(1e-5);
        let mut mesh = leaf();
        let grown = sway::hang(&mut mesh, None);
        let points = points_of(&mesh);
        let beside = physics.beside(Vec3::ZERO, 3.0, None);
        let found =
            lay(&points, &grown, Mat4::IDENTITY, |at| beside.away(at, 0.25), |at| beside.out_of(at, ROOM));
        (points, found, physics)
    }

    #[test]
    fn a_leaf_lies_beside_a_stone_and_not_in_it() {
        let (points, found, physics) = laid(Vec3::new(0.6, 0.25, 0.1), Vec3::new(0.2, 0.25, 0.2));
        let deep =
            |points: &[Vec3]| points.iter().map(|&at| -physics.away(at, None, 0.12)).fold(0.0, f32::max);
        assert!(deep(&points) > 0.1, "it was never in the way");
        let found = found.expect("nothing was done");
        assert!(deep(&found.points) < 1e-3, "still {} deep", deep(&found.points));
        assert!(found.points[0].distance(points[0]) < 0.02, "it came off its stem");
        for (i, (before, after)) in points.windows(3).zip(found.points.windows(3)).enumerate() {
            let (before, after) = (before[0].distance(before[2]), after[0].distance(after[2]));
            assert!((0.5..1.6).contains(&(after / before)), "piece {i} is {after} long and was {before}");
        }
    }

    #[test]
    fn a_leaf_with_room_keeps_its_shape() {
        let (_, found, _) = laid(Vec3::new(-1.0, 0.0, 0.0), Vec3::splat(0.2));
        assert!(found.is_none());
    }

    #[test]
    fn only_what_came_to_rest_counts_as_moved() {
        let mut seen = Seen::default();
        let handle = ColliderHandle::from_raw_parts(1, 0);
        let at = |x: f32| HashMap::from_iter([(handle, (Vec3::X * x, Vec3::X * x + 1.0))]);
        assert!(seen.changes(at(0.0)).is_empty());
        assert_eq!(seen.changes(at(0.0)).len(), 1);
        assert!(seen.changes(at(0.5)).is_empty(), "it is still moving");
        assert_eq!(seen.changes(at(0.5)).len(), 2, "where it was and where it is");
        assert!(seen.changes(at(0.5)).is_empty());
        assert_eq!(seen.changes(HashMap::default()).len(), 1);
    }
}
