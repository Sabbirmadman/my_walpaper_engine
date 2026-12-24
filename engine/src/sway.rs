//! Leaves that live. A light breeze keeps them moving a little. When an animal
//! or a stone lands in them, leaps off or brushes past, they give way and swing
//! until they are at rest again.
//!
//! Each leaf turns about its own stem. How far a point is from there is worked
//! out once from the model and kept with it. The graphics card does the rest:
//! see `bend.wesl`. Here is only a short list of pushes, each of them a spring.

use bevy::{mesh::VertexAttributeValues, platform::collections::HashMap, prelude::*};

use crate::{
    leaves::Leaves,
    physics::{Loose, Physics},
    roam::Roamer,
};

/// As many as the graphics card is told about.
pub const PUSHES: usize = 48;

/// How much of its swing is lost: 1 would be none at all.
const DAMPING: f32 = 0.16;

/// Leaves around one place that were pushed together.
#[derive(Clone, Copy, Debug)]
struct Push {
    at: Vec3,
    reach: f32,
    /// How far they are from where they rest, and how fast they move.
    off: Vec3,
    speed: Vec3,
    /// How far they were off in the last picture.
    was: Vec3,
}

#[derive(Resource, Default)]
pub struct Sway {
    /// How strong the breeze is: 1 is gentle, and 0 none at all.
    pub breeze: f32,
    pushes: Vec<Push>,
    /// The speed at which everything moved in the last picture.
    before: HashMap<Entity, Vec3>,
}

impl Sway {
    pub fn new(breeze: f32) -> Self {
        Self { breeze: breeze.clamp(0.0, 5.0), ..default() }
    }

    /// Something gives the leaves around a place this speed.
    pub fn push(&mut self, at: Vec3, reach: f32, speed: Vec3) {
        if !speed.is_finite() || speed.length() < 0.02 {
            return;
        }
        let same = |push: &&mut Push| {
            push.at.distance(at) < reach.min(push.reach) * 0.5
                && push.reach < reach * 2.0
                && reach < push.reach * 2.0
        };
        if let Some(push) = self.pushes.iter_mut().find(same) {
            push.speed = (push.speed + speed).clamp_length_max(3.0);
            return;
        }
        if self.pushes.len() >= PUSHES {
            // The one that moves least is missed least.
            let power = |push: &Push| push.off.length() * push.pace() + push.speed.length();
            let least = (0..self.pushes.len())
                .min_by(|&a, &b| power(&self.pushes[a]).total_cmp(&power(&self.pushes[b])));
            if let Some(least) = least {
                self.pushes.swap_remove(least);
            }
        }
        self.pushes.push(Push {
            at,
            reach,
            off: Vec3::ZERO,
            was: Vec3::ZERO,
            speed: speed.clamp_length_max(3.0),
        });
    }

    fn swing(&mut self, seconds: f32) {
        self.pushes.retain_mut(|push| {
            let pace = push.pace();
            push.was = push.off;
            // In steps that are short for a spring, however long a picture took.
            let steps = (seconds * pace * 4.0).ceil().clamp(1.0, 20.0);
            let part = seconds / steps;
            for _ in 0..steps as u32 {
                push.speed -= (push.off * pace * pace + push.speed * 2.0 * DAMPING * pace) * part;
                push.off = (push.off + push.speed * part).clamp_length_max(push.reach * 0.6);
            }
            push.off.length() > 5e-4 || push.was.length() > 5e-4 || push.speed.length() > 0.01
        });
    }

    /// For the graphics card: each place and its reach, and how far it is off now
    /// and was before.
    pub fn list(&self) -> impl Iterator<Item = [Vec4; 3]> + '_ {
        let some = self.pushes.iter();
        let some = some.map(|push| [push.at.extend(push.reach), push.off.extend(0.0), push.was.extend(0.0)]);
        some.chain(std::iter::repeat([Vec4::ZERO; 3])).take(PUSHES)
    }
}

impl Push {
    /// How fast it swings, in radians a second: a whole plant slower than one
    /// leaf.
    fn pace(&self) -> f32 {
        5.5 / self.reach.max(0.05).sqrt()
    }
}

/// Animals and stones push the leaves that they move through, and those that
/// they land on or leap off.
fn brush(
    mut sway: ResMut<Sway>,
    animals: Query<(Entity, &Roamer)>,
    stones: Query<(Entity, &Loose)>,
    physics: Option<Res<Physics>>,
    time: Res<Time>,
) {
    let seconds = time.delta_secs().min(0.1);
    let Some(physics) = physics.filter(|_| seconds > 0.0) else {
        return;
    };
    let animals = animals
        .iter()
        .filter(|(_, roamer)| roamer.on_foot() && !roamer.is_away())
        .map(|(entity, roamer)| (entity, roamer.body, roamer.length() * 0.5));
    let stones =
        stones.iter().map(|(entity, stone)| (entity, stone.body, stone.volume.cbrt().clamp(0.03, 0.5)));
    let mut now = HashMap::default();
    for (entity, body, size) in animals.chain(stones) {
        let body = physics.body(body);
        let (at, speed) = (body.translation(), body.linvel());
        let before = sway.before.get(&entity).copied().unwrap_or(speed);
        now.insert(entity, speed);
        let change = before - speed;
        if speed.length() < 0.05 && change.length() < 0.5 || !is_in(&physics.leaves, at, size) {
            continue;
        }
        let drag = speed * (seconds * 5.0).min(0.5);
        let shove = if change.length() > 0.5 { change * 0.3 } else { Vec3::ZERO };
        sway.push(at, (size * 2.2).clamp(0.12, 0.9), drag + shove);
    }
    sway.before = now;
    sway.swing(seconds);
}

/// Whether there are leaves at a body or right around it.
pub fn is_in(leaves: &Leaves, at: Vec3, size: f32) -> bool {
    let ways = [Vec3::ZERO, Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z];
    ways.into_iter().any(|way| leaves.any(at + way * size))
}

pub struct SwayPlugin;

impl Plugin for SwayPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, brush.after(crate::nature::live));
    }
}

/// For every point how far it is from the stem that holds it, along what carries
/// it, and a number that is the same for all that moves together. Its whole part
/// says how long that is, in fingers of a centimetre, as what is long sways
/// slowly. What is left over is different for each.
type Hinges = Vec<[f32; 2]>;

/// The longest that makes a difference.
const LONGEST: f32 = 60.0;

/// A mesh of more leaves than this is a cushion of moss.
const CUSHION: usize = 400;

/// Finds the leaves of a plant and what holds each of them. `wood` is what they
/// grow on. Without any they grow from the origin, which is where a plant stands
/// or hangs.
fn grown(points: &[Vec3], triangles: impl Iterator<Item = [usize; 3]>, wood: Option<&[Vec3]>) -> Hinges {
    // Corners at the same place belong together, even if the file has them
    // more than once.
    let mut same: HashMap<IVec3, usize> = HashMap::default();
    let mut above: Vec<usize> = Vec::with_capacity(points.len());
    for (i, at) in points.iter().enumerate() {
        above.push(*same.entry((at * 1e4).round().as_ivec3()).or_insert(i));
    }
    fn top(above: &mut [usize], mut i: usize) -> usize {
        while above[i] != i {
            above[i] = above[above[i]];
            i = above[i];
        }
        i
    }
    for [a, b, c] in triangles {
        if a.max(b).max(c) < points.len() {
            let to = top(&mut above, a);
            for other in [b, c] {
                let other = top(&mut above, other);
                above[other] = to;
            }
        }
    }
    let mut leaves: HashMap<usize, Vec<u32>> = HashMap::default();
    for i in 0..points.len() {
        leaves.entry(top(&mut above, i)).or_default().push(i as u32);
    }
    if wood.is_none() && leaves.len() > CUSHION {
        // It hardly moves, and the higher up the more.
        return points
            .iter()
            .map(|at| [at.y.max(0.0), 1.0 + (at.x * 7.0 + at.z * 5.0).fract().abs() * 0.99])
            .collect();
    }

    // What can already hold something: one place in every small part of it, how
    // far that is from its own stem, and what it moves with.
    #[derive(Clone, Copy)]
    struct Hold {
        at: Vec3,
        far: f32,
        moves: Option<usize>,
    }
    const CELL: f32 = 0.05;
    let cell = |at: Vec3| (at / CELL).floor().as_ivec3();
    let mut holds: HashMap<IVec3, Vec<Hold>> = HashMap::default();
    let mut taken: HashMap<IVec3, ()> = HashMap::default();
    let mut add = |holds: &mut HashMap<IVec3, Vec<Hold>>, hold: Hold| {
        if taken.insert((hold.at / CELL * 4.0).floor().as_ivec3(), ()).is_none() {
            holds.entry(cell(hold.at)).or_default().push(hold);
        }
    };
    for &at in wood.unwrap_or_default() {
        add(&mut holds, Hold { at, far: 0.0, moves: None });
    }
    let nearest = |holds: &HashMap<IVec3, Vec<Hold>>, at: Vec3| {
        let middle = cell(at);
        let around = (0..27).map(|i| middle + IVec3::new(i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1));
        let all = around.filter_map(|cell| holds.get(&cell)).flatten();
        all.map(|hold| (hold.at.distance(at), *hold)).min_by(|a, b| a.0.total_cmp(&b.0))
    };
    // From the origin outwards, so that what holds a leaf comes before it.
    let mut order: Vec<(f32, Vec<u32>)> = leaves
        .into_values()
        .map(|leaf| (leaf.iter().map(|&i| points[i as usize].length()).fold(f32::MAX, f32::min), leaf))
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1[0].cmp(&b.1[0])));
    let mut hinges = vec![[0.0; 2]; points.len()];
    // What moves together: a number of its own, and how far it reaches.
    let mut groups: Vec<(f32, f32)> = Vec::new();
    let mut group_of = vec![0; points.len()];
    for (_, leaf) in order {
        // A leaf has many points, and some of them will do to find its stem.
        let held = leaf
            .iter()
            .step_by(leaf.len().div_ceil(20))
            .filter_map(|&i| nearest(&holds, points[i as usize]).map(|(far, hold)| (far, i, hold)))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let (stem, before, moves) = match held {
            Some((_, i, hold)) => (points[i as usize], hold.far, hold.moves),
            None => {
                let near = |&&i: &&u32| points[i as usize].length();
                let stem = leaf.iter().min_by(|a, b| near(a).total_cmp(&near(b)));
                (stem.map_or(Vec3::ZERO, |&i| points[i as usize]), 0.0, None)
            }
        };
        // From where it is held, so that a simpler version of it moves the same.
        let moves = moves.unwrap_or_else(|| {
            groups.push((stem.dot(Vec3::new(3.1, 1.7, 2.3)).rem_euclid(1.0) * 0.99, 0.0));
            groups.len() - 1
        });
        for &i in &leaf {
            let at = points[i as usize];
            let far = before + at.distance(stem);
            hinges[i as usize][0] = far;
            group_of[i as usize] = moves;
            groups[moves].1 = groups[moves].1.max(far);
            if wood.is_none() {
                add(&mut holds, Hold { at, far, moves: Some(moves) });
            }
        }
    }
    for (hinge, &group) in hinges.iter_mut().zip(&group_of) {
        let (own, long) = groups[group];
        hinge[1] = own + (long * 10.0).round().clamp(1.0, LONGEST);
    }
    hinges
}

fn points_of(mesh: &Mesh) -> Vec<Vec3> {
    match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(VertexAttributeValues::Float32x3(points)) => points.iter().map(|&at| at.into()).collect(),
        _ => Vec::new(),
    }
}

/// Keeps with a mesh of leaves how each of them is held, in the place for a
/// second set of texture coordinates, which nothing else here uses.
pub fn hang(leaves: &mut Mesh, wood: Option<&Mesh>) {
    let (own, wood) = (points_of(leaves), wood.map(points_of));
    let corners: Vec<usize> = match leaves.indices() {
        Some(indices) => indices.iter().collect(),
        None => (0..own.len()).collect(),
    };
    if own.is_empty() {
        return;
    }
    let triangles = corners.chunks_exact(3).map(|corners| [corners[0], corners[1], corners[2]]);
    let found = grown(&own, triangles, wood.as_deref());
    leaves.insert_attribute(Mesh::ATTRIBUTE_UV_1, found);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pushed_leaf_swings_back_and_comes_to_rest() {
        let mut sway = Sway::default();
        sway.push(Vec3::ZERO, 0.2, Vec3::NEG_Y * 0.8);
        let (mut low, mut high) = (0.0_f32, 0.0_f32);
        for _ in 0..60 {
            sway.swing(1.0 / 30.0);
            let [_, off, _] = sway.list().next().unwrap_or_default();
            (low, high) = (low.min(off.y), high.max(off.y));
        }
        assert!(low < -0.03 && low > -0.121, "{low}");
        assert!(high > 0.01 && high < -low, "it doesn't swing: {high}");
        for _ in 0..300 {
            sway.swing(1.0 / 30.0);
        }
        assert!(sway.pushes.is_empty(), "{:?}", sway.pushes);
    }

    #[test]
    fn there_are_never_too_many_pushes() {
        let mut sway = Sway::default();
        for i in 0..200 {
            sway.push(Vec3::X * i as f32, 0.2, Vec3::Y * (0.1 + (i % 7) as f32 * 0.1));
        }
        assert_eq!(sway.pushes.len(), PUSHES);
        assert_eq!(sway.list().count(), PUSHES);
    }

    /// A stem that stands up, a leaf at its end, and another one by itself.
    #[test]
    fn a_leaf_moves_with_the_stem_that_holds_it() {
        let points = [
            // The stem.
            Vec3::new(-0.01, 0.0, 0.0),
            Vec3::new(0.01, 0.0, 0.0),
            Vec3::new(0.0, 0.5, 0.0),
            // Its leaf, a little beside the end.
            Vec3::new(0.01, 0.5, 0.0),
            Vec3::new(0.2, 0.5, 0.05),
            Vec3::new(0.2, 0.5, -0.05),
        ];
        let found = grown(&points, [[0, 1, 2], [3, 4, 5]].into_iter(), None);
        assert!(found[0][0] < 0.03 && (found[2][0] - 0.5).abs() < 0.03, "{found:?}");
        assert!((found[4][0] - 0.7).abs() < 0.05, "{found:?}");
        assert_eq!(found[2][1], found[4][1], "the leaf doesn't go along");
        assert_eq!(found[2][1].floor(), 7.0, "it doesn't know how long it is");
        // On wood it hangs from there.
        let wood = [Vec3::new(0.02, 0.5, 0.0)];
        let found = grown(&points, [[0, 1, 2], [3, 4, 5]].into_iter(), Some(&wood));
        assert!(found[3][0] < 0.02 && (found[4][0] - 0.19).abs() < 0.02, "{found:?}");
    }

    /// It happens while a scene opens.
    #[test]
    fn plants_are_understood_quickly() {
        for file in ["moss", "old-tree", "small-tree", "periwinkle", "wild-shrub", "bromeliad"] {
            let begun = std::time::Instant::now();
            for parts in crate::library::sheets(&format!("library/{file}.glb")).values() {
                let leaves = &parts[parts.len().min(2) - 1];
                let triangles = leaves.triangles.iter().map(|corners| corners.map(|i| i as usize));
                let wood = parts.first().filter(|_| parts.len() > 1).map(|wood| wood.points.as_slice());
                let plant = grown(&leaves.points, triangles, wood);
                assert_eq!(plant.len(), leaves.points.len());
                assert!(plant.iter().all(|hinge| hinge[0].is_finite() && hinge[1] >= 1.0));
            }
            let took = begun.elapsed().as_secs_f32();
            assert!(took < 1.5, "{file} took {took} s");
        }
    }
}
