//! Where leaves are, and how many. Leaves are far too thin and too many to be
//! bodies, and they give way, but nobody sits in the middle of a bush. So this
//! only knows how much leaf there is in each small part of the room.

use std::collections::HashMap;

use bevy::prelude::*;

use crate::physics::Build;

/// How wide one part of the room is.
const CELL: f32 = 0.06;
/// A plant is known by about so many points.
const SAMPLES: usize = 1500;

/// One plant: places on its leaves, seen from itself, and how much leaf each
/// stands for.
struct Plant {
    samples: Vec<(Vec3, f32)>,
    place: Transform,
}

#[derive(Default)]
pub struct Leaves {
    plants: Vec<Option<Plant>>,
    room: HashMap<IVec3, f32>,
}

fn cell(at: Vec3) -> IVec3 {
    (at / CELL).floor().as_ivec3()
}

/// How large all the triangles are together.
pub fn area(points: &[Vec3], triangles: &[[u32; 3]]) -> f32 {
    let corner = |i: u32| points.get(i as usize).copied().unwrap_or_default();
    let one = |&[a, b, c]: &[u32; 3]| (corner(b) - corner(a)).cross(corner(c) - corner(a)).length() / 2.0;
    triangles.iter().map(one).sum()
}

/// Places all over a surface, each with the area it stands for.
pub fn samples(points: &[Vec3], triangles: &[[u32; 3]]) -> Vec<(Vec3, f32)> {
    let corners = |triangle: &[u32; 3]| triangle.map(|i| points.get(i as usize).copied().unwrap_or_default());
    let large = |[a, b, c]: [Vec3; 3]| (b - a).cross(c - a).length() / 2.0;
    let each = area(points, triangles) / SAMPLES as f32;
    if each <= 0.0 {
        return Vec::new();
    }
    let mut found = Vec::with_capacity(SAMPLES + 1);
    let mut left = each / 2.0;
    for triangle in triangles {
        let [a, b, c] = corners(triangle);
        left -= large([a, b, c]);
        while left <= 0.0 {
            // Spread evenly, but always in the same way.
            let n = found.len() as f32;
            let (mut u, mut v) = ((n * 0.754_877_7).fract(), (n * 0.569_840_3).fract());
            if u + v > 1.0 {
                (u, v) = (1.0 - u, 1.0 - v);
            }
            found.push((a + (b - a) * u + (c - a) * v, each));
            left += each;
        }
    }
    found
}

impl Leaves {
    /// Says under which number the plant can be moved or taken away.
    pub fn add(&mut self, samples: Vec<(Vec3, f32)>, place: Transform) -> usize {
        self.plants.push(Some(Plant { samples, place }));
        self.count(self.plants.len() - 1, 1.0);
        self.plants.len() - 1
    }

    /// How many numbers were given so far.
    pub fn plants(&self) -> usize {
        self.plants.len()
    }

    pub fn put(&mut self, which: usize, place: Transform) {
        self.count(which, -1.0);
        if let Some(Some(plant)) = self.plants.get_mut(which) {
            plant.place = place;
        }
        self.count(which, 1.0);
    }

    pub fn remove(&mut self, which: usize) {
        self.count(which, -1.0);
        if let Some(plant) = self.plants.get_mut(which) {
            *plant = None;
        }
    }

    fn count(&mut self, which: usize, times: f32) {
        let Some(Some(plant)) = self.plants.get(which) else { return };
        let larger = plant.place.scale.x * plant.place.scale.x;
        for &(at, area) in &plant.samples {
            let one = self.room.entry(cell(plant.place.transform_point(at))).or_default();
            *one = (*one + area * larger * times).max(0.0);
        }
    }

    /// How often a small thing that falls through this place meets a leaf, for
    /// each unit of its way.
    pub fn thick(&self, at: Vec3) -> f32 {
        // Half of the leaf is seen from any side, more or less.
        self.room.get(&cell(at)).map_or(0.0, |area| area / (CELL * CELL * CELL) * 0.5)
    }

    /// Whether there are so many leaves here that they hide what is between.
    pub fn is_dense(&self, at: Vec3) -> bool {
        self.room.get(&cell(at)).is_some_and(|area| *area > CELL * CELL * 0.8)
    }

    /// How much leaf is where a body would be, compared with how large it is
    /// from above: 1 covers it once.
    pub fn crowd(&self, build: Build, middle: Vec3, turn: Quat) -> f32 {
        if self.room.is_empty() {
            return 0.0;
        }
        let half = build.all;
        let steps = (half * 2.0 / CELL).ceil().max(Vec3::ONE).min(Vec3::splat(12.0));
        // Each cell counts once, however the body lies in it.
        let mut seen: Vec<IVec3> = Vec::with_capacity(64);
        let mut sum = 0.0;
        for x in 0..steps.x as u32 {
            for y in 0..steps.y as u32 {
                for z in 0..steps.z as u32 {
                    let part = (UVec3::new(x, y, z).as_vec3() + 0.5) / steps * 2.0 - 1.0;
                    if part.length_squared() > 1.5 {
                        continue;
                    }
                    let one = cell(middle + turn * (part * half));
                    if !seen.contains(&one) {
                        seen.push(one);
                        sum += self.room.get(&one).copied().unwrap_or(0.0);
                    }
                }
            }
        }
        // Cells reach out of the body at its sides.
        let around = seen.len() as f32 * CELL.powi(3) / (8.0 * half.x * half.y * half.z).max(1e-6);
        sum / around.max(1.0) / (4.0 * half.x * half.z).max(1e-5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square leaf, lying flat.
    fn leaf(wide: f32) -> Vec<(Vec3, f32)> {
        let half = wide / 2.0;
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let points = corners.map(|(x, z)| Vec3::new(x, 0.0, z) * half);
        samples(&points, &[[0, 1, 2], [0, 2, 3]])
    }

    #[test]
    fn samples_stand_for_the_whole_leaf() {
        let samples = leaf(0.5);
        let area: f32 = samples.iter().map(|(_, area)| area).sum();
        assert!((area - 0.25).abs() < 0.01, "{area}");
        assert!(samples.iter().all(|(at, _)| at.x.abs() <= 0.25 && at.z.abs() <= 0.25));
    }

    #[test]
    fn what_falls_through_leaves_meets_some_of_them() {
        let mut leaves = Leaves::default();
        leaves.add(leaf(0.5), Transform::from_xyz(1.0, 1.0, 1.0));
        let met: f32 =
            (0..100).map(|i| leaves.thick(Vec3::new(1.0, 1.3 - i as f32 * 0.006, 1.0)) * 0.006).sum();
        assert!((0.3..0.8).contains(&met), "{met}");
        assert_eq!(leaves.thick(Vec3::ZERO), 0.0);
    }

    #[test]
    fn a_bush_is_crowded_and_moves_along() {
        let mut leaves = Leaves::default();
        let build = Build::new(Vec3::new(0.3, 0.2, 0.4));
        let one = Transform::from_xyz(0.0, 0.01, 0.0);
        leaves.add(leaf(1.0), one);
        let crowd = |leaves: &Leaves, x: f32| leaves.crowd(build, Vec3::new(x, 0.02, 0.0), Quat::IDENTITY);
        let once = crowd(&leaves, 0.0);
        assert!((0.4..1.6).contains(&once), "{once}");
        assert!(crowd(&leaves, 3.0) < 1e-6);
        // Three more on top of it.
        let more: Vec<_> = (0..3).map(|_| leaves.add(leaf(1.0), one)).collect();
        assert!(crowd(&leaves, 0.0) > once * 3.5);
        for &which in &more {
            leaves.put(which, Transform::from_xyz(3.0, 0.01, 0.0));
        }
        assert!((crowd(&leaves, 0.0) - once).abs() < 0.01 && crowd(&leaves, 3.0) > once * 2.0);
        leaves.remove(more[0]);
        leaves.remove(more[1]);
        leaves.remove(more[2]);
        assert!(crowd(&leaves, 3.0) < 0.01);
    }
}
