//! The real surface of a thing, triangle by triangle, and questions about it:
//! is this point inside, how deep, and what is the first thing on this line.
//!
//! The physics uses simple bodies, which is right for moving things about but
//! misses what the eye sees. The checker and the placing of things use this.

use std::sync::Arc;

use bevy::{math::Affine3A, prelude::*};
use rapier3d::parry::{
    bounding_volume::Aabb,
    partitioning::{Bvh, BvhBuildStrategy, BvhNode},
    query::Ray,
    shape::Triangle,
};

/// Which parts of a leaf's picture are cut away.
#[derive(Clone, Debug)]
pub struct Mask {
    pub wide: usize,
    pub high: usize,
    /// How solid each point is, row by row.
    pub alpha: Vec<u8>,
    /// Less than this isn't drawn.
    pub least: u8,
}

impl Mask {
    fn shows(&self, uv: Vec2) -> bool {
        let at = |part: f32, size: usize| ((part.rem_euclid(1.0) * size as f32) as usize).min(size - 1);
        let i = at(uv.y, self.high) * self.wide + at(uv.x, self.wide);
        self.alpha.get(i).is_none_or(|&alpha| alpha >= self.least)
    }
}

/// Triangles as they are drawn, before they are moved to their place.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    pub uvs: Vec<Vec2>,
    pub mask: Option<Arc<Mask>>,
}

/// A spot on a surface.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub at: Vec3,
    /// How much of the surface it stands for.
    pub area: f32,
}

impl Sheet {
    pub fn area(&self) -> f32 {
        self.triangles.iter().map(|&corners| self.across(corners).length() * 0.5).sum()
    }

    /// The way a triangle faces, twice as long as its area.
    fn across(&self, corners: [u32; 3]) -> Vec3 {
        let [a, b, c] = corners.map(|i| self.points[i as usize]);
        (b - a).cross(c - a)
    }

    pub fn moved(&self, place: Affine3A) -> Self {
        let points = self.points.iter().map(|&at| place.transform_point3(at)).collect();
        Self { points, ..self.clone() }
    }

    /// About `count` spots spread evenly over what can be seen of it.
    pub fn spots(&self, count: usize) -> Vec<Spot> {
        let step = self.area() / count.max(1) as f32;
        if step <= 0.0 {
            return Vec::new();
        }
        let mut found = Vec::with_capacity(count);
        let mut gone = 0.5 * step;
        let mut turn = 0u32;
        for &corners in &self.triangles {
            gone += self.across(corners).length() * 0.5;
            while gone >= step {
                gone -= step;
                // Steps that fill the triangle evenly instead of in clumps.
                turn += 1;
                let (mut u, mut v) =
                    ((turn as f32 * 0.754_877_7).fract(), (turn as f32 * 0.569_840_3).fract());
                if u + v > 1.0 {
                    (u, v) = (1.0 - u, 1.0 - v);
                }
                let mix =
                    |values: [Vec3; 3]| values[0] + (values[1] - values[0]) * u + (values[2] - values[0]) * v;
                if let Some(mask) = &self.mask {
                    let uv =
                        corners.map(|i| self.uvs.get(i as usize).map_or(Vec3::ZERO, |uv| uv.extend(0.0)));
                    if !mask.shows(mix(uv).truncate()) {
                        continue;
                    }
                }
                found.push(Spot { at: mix(corners.map(|i| self.points[i as usize])), area: step });
            }
        }
        found
    }

    /// How far it is to the first triangle on a line. For a single question;
    /// a shell is faster for many.
    pub fn first_hit(&self, from: Vec3, way: Vec3) -> Option<f32> {
        let hit = |corners: &[u32; 3]| {
            let [a, b, c] = corners.map(|i| self.points[i as usize]);
            let (side, other) = (b - a, c - a);
            let across = way.cross(other);
            let flat = side.dot(across);
            if flat.abs() < 1e-12 {
                return None;
            }
            let u = (from - a).dot(across) / flat;
            let turned = (from - a).cross(side);
            let (v, far) = (way.dot(turned) / flat, other.dot(turned) / flat);
            if u < 0.0 || v < 0.0 || u + v > 1.0 || far <= 0.0 {
                return None;
            }
            if let Some(mask) = &self.mask {
                let [p, q, r] = corners.map(|i| self.uvs.get(i as usize).copied().unwrap_or_default());
                return mask.shows(p + (q - p) * u + (r - p) * v).then_some(far);
            }
            Some(far)
        };
        self.triangles.iter().filter_map(hit).min_by(f32::total_cmp)
    }

    /// Whether it closes around something, as wood and stone do and leaves
    /// don't. A few gaps are fine.
    pub fn is_closed(&self) -> bool {
        let volume: f32 = self
            .triangles
            .iter()
            .map(|corners| {
                let [a, b, c] = corners.map(|i| self.points[i as usize]);
                a.dot(b.cross(c)) / 6.0
            })
            .sum();
        if volume < 0.002 * self.area().powf(1.5) {
            return false;
        }
        // Corners are doubled where the picture on them has a seam.
        let grain = 1e4 / self.points.iter().fold(1e-6_f32, |most, at| most.max(at.abs().max_element()));
        let mut ids = std::collections::HashMap::new();
        let same: Vec<usize> = self
            .points
            .iter()
            .map(|at| {
                let count = ids.len();
                *ids.entry((*at * grain).round().as_ivec3()).or_insert(count)
            })
            .collect();
        let mut edges = std::collections::HashMap::new();
        for corners in &self.triangles {
            for i in 0..3 {
                let (a, b) = (same[corners[i] as usize], same[corners[(i + 1) % 3] as usize]);
                *edges.entry((a.min(b), a.max(b))).or_insert(0u32) += 1;
            }
        }
        let open = edges.values().filter(|&&count| count == 1).count();
        (open as f32) < 0.1 * edges.len() as f32
    }
}

/// A surface in its place, sorted so that questions about it are quick.
pub struct Shell {
    points: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    tree: Bvh,
    pub low: Vec3,
    pub high: Vec3,
}

/// Slanted, so that they don't run along the edges of anything.
const WAYS: [Vec3; 5] = [
    Vec3::new(0.267, 0.921, 0.284),
    Vec3::new(-0.817, 0.331, 0.472),
    Vec3::new(0.391, -0.287, -0.875),
    Vec3::new(0.741, 0.183, -0.646),
    Vec3::new(-0.313, -0.859, 0.405),
];

impl Shell {
    pub fn new(sheet: Sheet) -> Self {
        let Sheet { points, triangles, .. } = sheet;
        let boxes: Vec<Aabb> = triangles
            .iter()
            .map(|corners| {
                let [a, b, c] = corners.map(|i| points[i as usize]);
                Aabb::new(a.min(b).min(c), a.max(b).max(c))
            })
            .collect();
        let tree = Bvh::from_leaves(BvhBuildStrategy::default(), &boxes);
        let low = boxes.iter().fold(Vec3::INFINITY, |low, one| low.min(one.mins));
        let high = boxes.iter().fold(Vec3::NEG_INFINITY, |high, one| high.max(one.maxs));
        Self { points, triangles, tree, low, high }
    }

    /// Whether it comes this near to a box.
    pub fn near(&self, low: Vec3, high: Vec3, room: f32) -> bool {
        self.low.cmple(high + room).all() && self.high.cmpge(low - room).all()
    }

    fn corners(&self, triangle: u32) -> [Vec3; 3] {
        self.triangles[triangle as usize].map(|i| self.points[i as usize])
    }

    /// How far along a line a triangle is, and whether the line goes in there
    /// (below zero) or comes out.
    fn cross(&self, triangle: u32, from: Vec3, way: Vec3) -> Option<(f32, f32)> {
        let [a, b, c] = self.corners(triangle);
        let (ab, ac) = (b - a, c - a);
        let side = way.cross(ac);
        let lean = ab.dot(side);
        if lean.abs() < 1e-12 {
            return None;
        }
        let to = from - a;
        let u = to.dot(side) / lean;
        let up = to.cross(ab);
        let v = way.dot(up) / lean;
        let far = ac.dot(up) / lean;
        (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && far > 0.0).then_some((far, -lean))
    }

    /// Whether a point is inside. Lines are drawn from it, and on each one more
    /// surfaces must be left than entered, so parts that overlap don't matter.
    /// A line can slip through a gap in the model, so most of them decide.
    pub fn holds(&self, at: Vec3) -> bool {
        if at.cmplt(self.low).any() || at.cmpgt(self.high).any() {
            return false;
        }
        let mut votes: i32 = 0;
        for (i, &way) in WAYS.iter().enumerate() {
            let ray = Ray::new(at, way);
            let mut left = 0;
            for triangle in self.tree.leaves(|node: &BvhNode| node.cast_ray(&ray, f32::MAX) < f32::MAX) {
                if let Some((_, out)) = self.cross(triangle, at, way) {
                    left += if out > 0.0 { 1 } else { -1 };
                }
            }
            votes += if left > 0 { 1 } else { -1 };
            if (i == 2 && votes.abs() == 3) || (i == 3 && votes.abs() == 2) {
                break;
            }
        }
        votes > 0
    }

    /// The nearest place on the surface, if there is one within reach.
    pub fn nearest(&self, at: Vec3, reach: f32) -> Option<(f32, Vec3)> {
        use rapier3d::parry::query::PointQuery;
        let (_, (away, found)) = self.tree.project_point(at, reach, |triangle, _| {
            let [a, b, c] = self.corners(triangle);
            Some(Triangle::new(a, b, c).project_local_point(at, false))
        })?;
        Some((away, found.point))
    }

    /// How deep a point is inside, and the nearest way out.
    pub fn depth(&self, at: Vec3) -> Option<(f32, Vec3)> {
        if !self.holds(at) { None } else { self.nearest(at, f32::MAX) }
    }

    /// How far it is to the surface along a line.
    pub fn hit(&self, from: Vec3, way: Vec3, reach: f32) -> Option<f32> {
        let ray = Ray::new(from, way);
        self.tree
            .cast_ray(&ray, reach, |triangle, _| Some(self.cross(triangle, from, way)?.0))
            .map(|(_, far)| far)
    }
}

/// How far a point is outside of the smallest outline around others, seen from
/// above. Below zero it is inside, which means that they can carry it.
pub fn beyond(points: &[Vec2], at: Vec2) -> f32 {
    let mut far = f32::NEG_INFINITY;
    if points.is_empty() {
        return f32::INFINITY;
    }
    // Whichever way it is seen from, something has to stand further out.
    for i in 0..48 {
        let way = Vec2::from_angle(i as f32 / 48.0 * std::f32::consts::TAU);
        let reach = points.iter().map(|point| point.dot(way)).fold(f32::NEG_INFINITY, f32::max);
        far = far.max(at.dot(way) - reach);
    }
    far
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn cube(at: Vec3, size: f32) -> Sheet {
        let points = (0..8u32)
            .map(|i| (Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32) - 0.5) * size + at)
            .collect();
        let sides = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        let triangles = sides.iter().flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]]).collect();
        Sheet { points, triangles, ..default() }
    }

    #[test]
    fn a_shell_knows_what_is_inside_and_how_deep() {
        let sheet = cube(Vec3::ZERO, 2.0);
        assert!(sheet.is_closed() && (sheet.area() - 24.0).abs() < 1e-3);
        let shell = Shell::new(sheet);
        assert!(shell.holds(Vec3::new(0.3, -0.2, 0.1)) && !shell.holds(Vec3::new(0.3, 1.2, 0.1)));
        let (deep, out) = shell.depth(Vec3::new(0.1, 0.8, 0.0)).unwrap();
        assert!((deep - 0.2).abs() < 1e-4 && out.distance(Vec3::new(0.1, 1.0, 0.0)) < 1e-4, "{deep} {out}");
        let far = shell.hit(Vec3::new(0.2, 3.0, 0.1), Vec3::NEG_Y, 9.0).unwrap();
        assert!((far - 2.0).abs() < 1e-4);
        assert!(shell.hit(Vec3::new(0.2, 3.0, 0.1), Vec3::NEG_Y, 1.0).is_none());
    }

    #[test]
    fn parts_that_overlap_and_a_missing_side_do_not_confuse_it() {
        let mut sheet = cube(Vec3::ZERO, 2.0);
        let other = cube(Vec3::X, 2.0);
        sheet.points.extend(other.points);
        sheet.triangles.extend(other.triangles.iter().map(|corners| corners.map(|i| i + 8)));
        let shell = Shell::new(sheet.clone());
        assert!(shell.holds(Vec3::new(0.5, 0.1, 0.2)), "in both of them");
        sheet.triangles.pop();
        assert!(Shell::new(sheet).holds(Vec3::new(0.5, 0.1, 0.2)), "with a hole");
    }

    #[test]
    fn spots_cover_what_is_drawn_and_leave_out_what_is_cut_away() {
        let mut sheet = Sheet {
            points: vec![Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Z, Vec3::Z],
            triangles: vec![[0, 2, 1], [0, 3, 2]],
            uvs: vec![Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y],
            mask: None,
        };
        assert!(!sheet.is_closed());
        assert!((395..=405).contains(&sheet.spots(400).len()));
        sheet.mask = Some(Arc::new(Mask { wide: 2, high: 1, alpha: vec![0, 255], least: 128 }));
        let spots = sheet.spots(400);
        assert!((190..=210).contains(&spots.len()) && spots.iter().all(|spot| spot.at.x >= 0.499));
    }

    #[test]
    fn a_thing_stands_only_with_its_middle_over_what_carries_it() {
        let feet = [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE];
        assert!(beyond(&feet, Vec2::splat(0.5)) < -0.4);
        assert!((beyond(&feet, Vec2::new(1.5, 0.5)) - 0.5).abs() < 0.01);
        assert!(beyond(&feet[..1], Vec2::ZERO).abs() < 1e-6);
    }
}
