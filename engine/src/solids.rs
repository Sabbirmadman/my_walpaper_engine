//! Keeps things out of each other. Before the scene is built, everything gets a
//! place where its real shape fits: inside the glass, and not in a stone, a
//! trunk or anything else that is solid.

use bevy::prelude::*;
use rapier3d::{
    parry::{bounding_volume::BoundingVolume, query::contact},
    prelude::{Aabb, Pose, SharedShape},
};

use crate::scene::{Scene, Shape};

/// The room between the panes.
#[derive(Clone, Copy, Debug)]
pub struct Inside {
    pub low: Vec3,
    pub high: Vec3,
}

/// So near to the glass and no nearer, or the two would flicker.
const GAP: f32 = 0.004;

impl Inside {
    pub fn of(scene: &Scene) -> Option<Self> {
        scene.objects.iter().find_map(|object| match &object.shape {
            Shape::Tank { size, thickness, .. } if object.scatter.is_none() => {
                let scale = Vec3::from(object.scale);
                let half = (size.xz() / 2.0 - thickness) * scale.xz();
                Some(Self {
                    low: object.position - Vec3::new(half.x, 0.0, half.y),
                    high: object.position + Vec3::new(half.x, size.y * scale.y, half.y),
                })
            }
            _ => None,
        })
    }

    pub fn holds(&self, at: Vec3) -> bool {
        at.cmpge(self.low - 0.3).all() && at.cmple(self.high + Vec3::new(0.3, 0.0, 0.3)).all()
    }

    /// How far something has to move sideways to be clear of the glass, and how
    /// much smaller it has to be if there is no room for it at all.
    pub fn push_in(&self, low: Vec3, high: Vec3) -> (Vec3, f32) {
        let room = self.high - self.low - 2.0 * GAP;
        let size = (high - low).max(Vec3::splat(1e-4));
        let smaller = (room.x / size.x).min(room.z / size.z).min(1.0);
        let over = (self.low + GAP - low).max(Vec3::ZERO) + (self.high - GAP - high).min(Vec3::ZERO);
        (over.with_y(0.0), smaller)
    }

    /// Ground and water reach the glass, but don't go into it.
    fn cut(&self, middle: Vec3, wide: f32, deep: f32) -> [f32; 2] {
        let room = |axis: usize| {
            2.0 * (self.high[axis] - middle[axis]).min(middle[axis] - self.low[axis]).max(0.05) - GAP
        };
        [wide.min(room(0)), deep.min(room(2))]
    }
}

/// The scene with its ground and water cut to the inside of the glass.
pub fn fitted(scene: &Scene) -> Scene {
    let mut scene = scene.clone();
    let Some(inside) = Inside::of(&scene) else { return scene };
    for object in &mut scene.objects {
        if object.scatter.is_some() || !inside.holds(object.position) {
            continue;
        }
        match &mut object.shape {
            Shape::Terrain(ground) if !ground.round => {
                ground.size = inside.cut(object.position, ground.size[0], ground.size[1]);
            }
            Shape::Water(water) if !water.round => {
                // A hair less than the ground, which would flicker through its side.
                let [wide, deep] = inside.cut(object.position, water.size.x, water.size.z);
                [water.size.x, water.size.z] = [wide - 2.0 * GAP, deep - 2.0 * GAP];
            }
            _ => {}
        }
    }
    scene
}

/// Something solid, in its place.
pub struct Body {
    pub name: String,
    shape: SharedShape,
    pose: Pose,
    bounds: Aabb,
}

impl Body {
    /// The tightest closed shape around some points.
    pub fn around(name: &str, points: &[Vec3], place: Transform) -> Option<Self> {
        let points: Vec<_> = points.iter().map(|&at| at * place.scale).collect();
        let shape = SharedShape::convex_hull(&points)?;
        let pose = Pose::from_parts(place.translation, place.rotation);
        let bounds = shape.compute_aabb(&pose);
        Some(Self { name: name.into(), shape, pose, bounds })
    }

    pub fn shift(&mut self, by: Vec3) {
        self.pose.translation += by;
        self.bounds = self.shape.compute_aabb(&self.pose);
    }

    /// The width of its narrowest side.
    pub fn narrow(&self) -> f32 {
        self.bounds.extents().min_element()
    }
}

#[derive(Default)]
pub struct Solids(Vec<Body>);

impl Solids {
    pub fn add(&mut self, body: Body) {
        self.0.push(body);
    }

    /// The deepest that something is inside of another: how far, the way out,
    /// and what it is in.
    pub fn overlap(&self, body: &Body) -> Option<(f32, Vec3, &str)> {
        self.0
            .iter()
            .filter(|other| other.bounds.intersects(&body.bounds))
            .filter_map(|other| {
                let met = contact(&other.pose, &*other.shape.0, &body.pose, &*body.shape.0, 0.0).ok()??;
                (met.dist < 0.0).then_some((-met.dist, met.normal1, other.name.as_str()))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// Which part of some points is inside anything solid.
    pub fn covers(&self, points: &[Vec3]) -> f32 {
        let inside = |at: &&Vec3| {
            self.0.iter().any(|body| {
                body.bounds.contains_local_point(**at) && body.shape.contains_point(&body.pose, **at)
            })
        };
        points.iter().filter(inside).count() as f32 / points.len().max(1) as f32
    }
}

/// A few of many points, spread evenly through the list.
pub fn some_of(points: &[Vec3], count: usize) -> impl Iterator<Item = Vec3> + '_ {
    points.iter().step_by((points.len() / count).max(1)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(at: Vec3) -> Body {
        let corner = |i: u32| Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32) - 0.5;
        let corners: Vec<_> = (0..8).map(corner).collect();
        Body::around("cube", &corners, Transform::from_translation(at)).unwrap()
    }

    #[test]
    fn things_know_how_deep_they_are_in_each_other() {
        let mut solids = Solids::default();
        solids.add(cube(Vec3::ZERO));
        assert!(solids.overlap(&cube(Vec3::X * 1.1)).is_none());
        let mut other = cube(Vec3::X * 0.8);
        let (deep, way, name) = solids.overlap(&other).unwrap();
        assert!((deep - 0.2).abs() < 0.01 && way.x > 0.99 && name == "cube", "{deep} {way}");
        other.shift(way * deep * 1.01);
        assert!(solids.overlap(&other).is_none());
        assert_eq!(solids.covers(&[Vec3::ZERO, Vec3::splat(2.0)]), 0.5);
    }

    #[test]
    fn things_are_pushed_away_from_the_glass_and_shrunk_only_if_they_must() {
        let inside = Inside { low: Vec3::new(-1.0, 0.0, -1.0), high: Vec3::ONE };
        let (way, smaller) = inside.push_in(Vec3::new(0.5, 0.0, -0.2), Vec3::new(1.3, 0.5, 0.2));
        assert!((way.x + 0.304).abs() < 1e-4 && way.z == 0.0 && smaller == 1.0, "{way}");
        let (_, smaller) = inside.push_in(Vec3::new(-2.0, 0.0, 0.0), Vec3::new(2.0, 0.5, 0.2));
        assert!(smaller < 0.5);
    }
}
