//! Reads an animal's build from its model. Nobody has to say where its legs
//! are: a leg is a chain of joints, on one side of the body, whose skin touches
//! the ground while the animal rests. So a frog, a spider and a human are all
//! understood in the same way.

use bevy::prelude::*;

/// A joint, in an order where parents come first.
#[derive(Clone, Copy, Debug)]
pub struct Joint {
    pub parent: Option<usize>,
    /// Where it is while the animal rests on level ground at height 0.
    pub at: Vec3,
}

/// A point of the skin, and the joint that moves it most.
#[derive(Clone, Copy, Debug)]
pub struct Skin {
    pub joint: usize,
    pub at: Vec3,
}

/// One leg. Everything from the foot on lies along the ground.
#[derive(Clone, Debug, PartialEq)]
pub struct Limb {
    pub hip: usize,
    /// The joint that bends most, or the best one to bend.
    pub knee: usize,
    pub foot: usize,
    /// The foot and all joints below it, parents first.
    pub parts: Vec<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct Build {
    pub limbs: Vec<Limb>,
    /// Points on the outside of the body, without its legs.
    pub hull: Vec<Skin>,
    /// How much of a slope the body leans with: all of it for something low and
    /// broad, and little for something that stands upright on two legs.
    pub leans: f32,
}

fn below(joints: &[Joint], top: usize) -> Vec<usize> {
    let mut found = vec![top];
    for (i, joint) in joints.iter().enumerate().skip(top + 1) {
        if joint.parent.is_some_and(|parent| found.contains(&parent)) {
            found.push(i);
        }
    }
    found
}

/// The joints from `top` down to `end`.
fn path(joints: &[Joint], top: usize, end: usize) -> Vec<usize> {
    let mut way = vec![end];
    while let Some(parent) = joints[way[way.len() - 1]].parent
        && way[way.len() - 1] != top
    {
        way.push(parent);
    }
    way.reverse();
    way
}

/// Finds the legs. `feet` may name joints that are known to be feet. Then only
/// those are, or theirs on the other side, and not a hand that hangs low.
pub fn read(joints: &[Joint], skin: &[Skin], feet: &[usize]) -> Build {
    let bounds = |pick: fn(f32, f32) -> f32, start: f32| {
        skin.iter().fold(Vec3::splat(start), |sum, point| {
            Vec3::new(pick(sum.x, point.at.x), pick(sum.y, point.at.y), pick(sum.z, point.at.z))
        })
    };
    let (low, high) = (bounds(f32::min, f32::MAX), bounds(f32::max, f32::MIN));
    if skin.is_empty() || joints.is_empty() {
        return Build::default();
    }
    let size = (high - low).length();
    let (near, aside) = (size * 0.03, size * 0.02);
    // The lowest skin that each joint moves.
    let mut lowest = vec![Vec3::MAX; joints.len()];
    for point in skin {
        if point.at.y < lowest[point.joint].y {
            lowest[point.joint] = point.at;
        }
    }
    let touches = |i: usize| lowest[i].y < low.y + near;
    // On which sides the ground is touched by a joint and all below it.
    let mut sides = vec![[false; 2]; joints.len()];
    for i in (0..joints.len()).rev() {
        if touches(i) {
            let middle = lowest[i].x.abs() < aside;
            sides[i][0] |= lowest[i].x > 0.0 || middle;
            sides[i][1] |= lowest[i].x < 0.0 || middle;
        }
        if let Some(parent) = joints[i].parent {
            sides[parent] = [sides[parent][0] || sides[i][0], sides[parent][1] || sides[i][1]];
        }
    }
    let one_side = |i: usize| sides[i][0] != sides[i][1];
    let mut limbs = Vec::new();
    for top in 0..joints.len() {
        if !one_side(top) || joints[top].parent.is_some_and(one_side) {
            continue;
        }
        let all = below(joints, top);
        // The way to where it touches the ground furthest along the leg.
        let along = |end: usize| -> f32 {
            path(joints, top, end)
                .windows(2)
                .map(|pair| joints[pair[0]].at.distance(joints[pair[1]].at))
                .sum()
        };
        let named = feet.iter().copied().find(|foot| all.contains(foot));
        if !feet.is_empty() && named.is_none() {
            continue;
        }
        let end = all
            .iter()
            .copied()
            .filter(|&i| touches(i))
            // Some skeletons end in a joint without skin, which is the tip.
            .flat_map(|i| below(joints, i).into_iter().filter(move |&j| j == i || !has_skin(skin, j)))
            .filter(|&i| named.is_none_or(|foot| path(joints, top, i).contains(&foot)))
            .max_by(|&a, &b| along(a).total_cmp(&along(b)));
        let Some(end) = end.or(named) else { continue };
        let way = path(joints, top, end);
        if way.len() < 3 {
            continue;
        }
        let height = |i: usize| (joints[way[i]].at.y - low.y).max(0.0);
        let foot = named.and_then(|foot| way.iter().position(|&i| i == foot)).filter(|&i| i >= 2);
        // From its first joint near the ground on, it is foot.
        let foot = foot.unwrap_or_else(|| {
            let is_low = |i: usize| {
                let above = (0..i).map(height).fold(0.0, f32::max);
                (i..way.len()).all(|j| height(j) < above * 0.4)
            };
            (2..way.len()).find(|&i| is_low(i)).unwrap_or(way.len() - 1)
        });
        let (from, to) = (joints[way[0]].at, joints[way[foot]].at);
        let line = (to - from).normalize_or(Vec3::NEG_Y);
        let off = |i: usize| {
            let at = joints[way[i]].at - from;
            let bent = at.reject_from_normalized(line).length();
            // A nearly straight leg bends in its middle.
            let share = at.length() / (at.length() + (to - joints[way[i]].at).length()).max(1e-6);
            bent + 0.02 * size * (1.0 - (share - 0.5).abs() * 2.0)
        };
        let Some(knee) = (1..foot).max_by(|&a, &b| off(a).total_cmp(&off(b))) else { continue };
        limbs.push(Limb { hip: way[0], knee: way[knee], foot: way[foot], parts: below(joints, way[foot]) });
    }

    // A leg that is lifted just now has a partner on the other side.
    let partner = |i: usize| {
        let at = joints[i].at * Vec3::new(-1.0, 1.0, 1.0);
        let depth = |i: usize| std::iter::successors(Some(i), |&i| joints[i].parent).count();
        (0..joints.len())
            .filter(|&j| joints[j].at.x * at.x > 0.0 && depth(j) == depth(i))
            .min_by(|&a, &b| joints[a].at.distance(at).total_cmp(&joints[b].at.distance(at)))
    };
    for limb in limbs.clone() {
        let Some(hip) = partner(limb.hip) else { continue };
        let taken = |i: usize| limbs.iter().any(|other| below(joints, other.hip).contains(&i));
        if taken(hip) || joints[hip].parent != joints[limb.hip].parent {
            continue;
        }
        // The same steps down on the other side.
        let mut way = vec![hip];
        for &joint in path(joints, limb.hip, limb.foot).iter().skip(1) {
            let last = way[way.len() - 1];
            let at = joints[joint].at * Vec3::new(-1.0, 1.0, 1.0);
            let next = (0..joints.len())
                .filter(|&j| joints[j].parent == Some(last))
                .min_by(|&a, &b| joints[a].at.distance(at).total_cmp(&joints[b].at.distance(at)));
            let Some(next) = next else { break };
            way.push(next);
        }
        let knee = path(joints, limb.hip, limb.knee).len() - 1;
        if way.len() == path(joints, limb.hip, limb.foot).len() && way.len() > knee + 1 {
            let foot = way[way.len() - 1];
            limbs.push(Limb { hip, knee: way[knee], foot, parts: below(joints, foot) });
        }
    }

    let legs: Vec<_> = limbs.iter().flat_map(|limb| below(joints, limb.hip)).collect();
    let body: Vec<_> = skin.iter().filter(|point| !legs.contains(&point.joint)).copied().collect();
    // The outermost points in many directions, more of them below.
    let mut hull: Vec<Skin> = Vec::new();
    for i in 0..48 {
        let y = 0.55 - 1.5 * (i as f32 + 0.5) / 48.0;
        let (sin, cos) = (i as f32 * 2.399_963).sin_cos();
        let way = Vec3::new(cos, 0.0, sin) * (1.0 - y * y).max(0.0).sqrt() + Vec3::Y * y;
        let far = body.iter().max_by(|a, b| a.at.dot(way).total_cmp(&b.at.dot(way)));
        if let Some(&far) = far
            && hull.iter().all(|other| other.at.distance(far.at) > size * 0.02)
        {
            hull.push(far);
        }
    }
    let spread = |axis: fn(Vec3) -> f32| {
        let feet = limbs.iter().map(|limb| axis(joints[limb.foot].at));
        feet.clone().fold(f32::MIN, f32::max) - feet.fold(f32::MAX, f32::min)
    };
    let tall =
        limbs.iter().map(|limb| joints[limb.hip].at.y - low.y).sum::<f32>() / limbs.len().max(1) as f32;
    let leans = if limbs.is_empty() {
        1.0
    } else {
        // A line of two feet can't hold a leaning body.
        let stance =
            if limbs.len() < 3 { spread(|at| at.z) } else { spread(|at| at.z).max(spread(|at| at.x)) };
        (stance / (1.6 * tall).max(1e-4)).clamp(0.1, 1.0)
    };
    Build { limbs, hull, leans }
}

fn has_skin(skin: &[Skin], joint: usize) -> bool {
    skin.iter().any(|point| point.joint == joint)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Joints from a list of parents and places, with skin along every bone.
    fn made(list: &[(Option<usize>, [f32; 3])]) -> (Vec<Joint>, Vec<Skin>) {
        let joints: Vec<_> = list.iter().map(|&(parent, at)| Joint { parent, at: at.into() }).collect();
        let mut skin = Vec::new();
        for (i, joint) in joints.iter().enumerate() {
            skin.push(Skin { joint: i, at: joint.at - Vec3::Y * 0.01 });
            if let Some(parent) = joint.parent {
                skin.push(Skin { joint: parent, at: joints[parent].at.lerp(joint.at, 0.8) });
            }
        }
        (joints, skin)
    }

    #[test]
    fn a_human_has_two_legs_and_stays_upright() {
        let mut list = vec![(None, [0.0, 1.0, 0.0]), (Some(0), [0.0, 1.4, 0.0]), (Some(1), [0.0, 1.7, 0.0])];
        for side in [-1.0, 1.0] {
            let first = list.len();
            list.push((Some(0), [0.1 * side, 0.95, 0.0]));
            list.push((Some(first), [0.1 * side, 0.5, 0.04]));
            list.push((Some(first + 1), [0.1 * side, 0.08, 0.0]));
            list.push((Some(first + 2), [0.1 * side, 0.02, 0.15]));
            // Arms, which don't touch the ground.
            list.push((Some(1), [0.2 * side, 1.4, 0.0]));
            list.push((Some(first + 4), [0.25 * side, 1.1, 0.0]));
            list.push((Some(first + 5), [0.27 * side, 0.85, 0.05]));
        }
        let (joints, skin) = made(&list);
        let build = read(&joints, &skin, &[]);
        assert_eq!(build.limbs.len(), 2, "{:?}", build.limbs);
        assert_eq!((build.limbs[0].hip, build.limbs[0].knee, build.limbs[0].foot), (3, 4, 5));
        assert_eq!(build.limbs[0].parts, vec![5, 6]);
        assert!(build.leans < 0.3, "{}", build.leans);
    }

    #[test]
    fn a_spider_has_eight_legs_of_many_joints() {
        let mut list = vec![(None, [0.0, 0.1, 0.0])];
        for leg in 0..8 {
            let side = if leg % 2 == 0 { 1.0 } else { -1.0 };
            let z = (leg / 2) as f32 * 0.1 - 0.15;
            let first = list.len();
            for (i, (x, y)) in
                [(0.05, 0.1), (0.1, 0.16), (0.2, 0.18), (0.28, 0.1), (0.32, 0.01)].into_iter().enumerate()
            {
                let parent = if i == 0 { 0 } else { first + i - 1 };
                list.push((Some(parent), [x * side, y, z * (1.0 + i as f32 * 0.4)]));
            }
        }
        let (joints, skin) = made(&list);
        let build = read(&joints, &skin, &[]);
        assert_eq!(build.limbs.len(), 8);
        for limb in &build.limbs {
            assert_eq!(limb.foot - limb.hip, 4);
            assert_eq!(joints[limb.hip].parent, Some(0));
        }
        assert!(build.leans > 0.9);
    }

    #[test]
    fn a_snail_has_no_legs() {
        let list = [(None, [0.0, 0.05, 0.0]), (Some(0), [0.0, 0.02, 0.1]), (Some(0), [0.0, 0.02, -0.1])];
        let (joints, skin) = made(&list);
        let build = read(&joints, &skin, &[]);
        assert!(build.limbs.is_empty() && !build.hull.is_empty());
    }
}
