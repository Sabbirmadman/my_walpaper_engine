//! What is beside a plant, ready to be asked very often how far away it is.
//!
//! The physics engine can say that for anything, but its search takes its time,
//! and a scene's leaves ask millions of times. Most of what they lie against are
//! pebbles without hollows, for which it is enough to look which of their sides
//! a place is furthest in front of. And of everything in a scene, only few
//! things are near one plant.

use bevy::prelude::*;
use rapier3d::prelude::{Collider, Pose, Shape};

use crate::soil::Soil;

/// One solid thing and the room it takes up.
struct Solid<'a> {
    low: Vec3,
    high: Vec3,
    form: Form<'a>,
}

enum Form<'a> {
    /// Its flat sides: which way each looks, and how far out it is.
    Sides(Vec<Vec4>),
    Any(&'a dyn Shape, Pose),
}

#[derive(Default)]
pub struct Beside<'a> {
    solids: Vec<Solid<'a>>,
    soil: Option<&'a Soil>,
}

impl<'a> Solid<'a> {
    fn new(collider: &'a Collider) -> Self {
        let (pose, shape) = (*collider.position(), collider.shape());
        let room = collider.compute_aabb();
        let side = |normal: Vec3, on: Vec3| {
            let normal = pose.rotation * normal;
            normal.extend(normal.dot(pose.rotation * on + pose.translation))
        };
        let form = if let Some(lump) = shape.as_convex_polyhedron() {
            let around = lump.vertices_adj_to_face();
            let sides = lump.faces().iter().filter_map(|face| {
                let corner = *around.get(face.first_vertex_or_edge as usize)?;
                Some(side(face.normal, *lump.points().get(corner as usize)?))
            });
            Form::Sides(sides.collect())
        } else if let Some(block) = shape.as_cuboid() {
            let half = block.half_extents;
            let all = [Vec3::X, Vec3::Y, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Y, Vec3::NEG_Z];
            Form::Sides(all.map(|way| side(way, way * half)).to_vec())
        } else {
            Form::Any(shape, pose)
        };
        Self { low: room.mins, high: room.maxs, form }
    }

    /// How far away it is and the way out of it, if it is nearer than `most`.
    fn away(&self, at: Vec3, most: f32) -> Option<(f32, Vec3)> {
        let outside = (self.low - at).max(at - self.high).max(Vec3::ZERO);
        if outside != Vec3::ZERO && outside.length_squared() >= most.max(0.0).powi(2) {
            return None;
        }
        let (far, way) = match &self.form {
            Form::Sides(sides) => sides
                .iter()
                .map(|side| (side.truncate().dot(at) - side.w, side.truncate()))
                .max_by(|a, b| a.0.total_cmp(&b.0))?,
            Form::Any(shape, pose) => {
                // Deep inside something large, its surface may be far.
                let reach = if outside == Vec3::ZERO { 0.6 } else { most };
                let near = shape.project_point_with_max_dist(pose, at, false, reach)?;
                let off = at - near.point;
                let way = if near.is_inside { -off } else { off };
                let far = off.length();
                (if near.is_inside { -far } else { far }, way.normalize_or(Vec3::Y))
            }
        };
        (far < most).then_some((far, way))
    }
}

impl<'a> Beside<'a> {
    pub fn new(all: impl Iterator<Item = &'a Collider>, soil: Option<&'a Soil>) -> Self {
        Self { solids: all.map(Solid::new).collect(), soil }
    }

    /// The nearest of everything, or what a place is deepest inside of: how far
    /// away it is, less than 0 inside, and the way out.
    fn nearest(&self, at: Vec3, reach: f32) -> (f32, Vec3) {
        let ground = self.soil.map(|soil| {
            // Beside a slope the nearest soil is nearer than what is below.
            let up = soil.outward(at);
            ((at.y - soil.height(at.x, at.z)) * up.y.max(0.3), up)
        });
        let first = ground.filter(|ground| ground.0 < reach).unwrap_or((reach, Vec3::Y));
        self.solids.iter().fold(first, |best, solid| solid.away(at, best.0).unwrap_or(best))
    }

    /// How far a place is from everything, less than 0 inside, and at most `reach`.
    pub fn away(&self, at: Vec3, reach: f32) -> f32 {
        self.nearest(at, reach).0
    }

    /// The nearest place with some room to everything, or else the best one that
    /// it came by, and how far that is from everything.
    pub fn out_of(&self, from: Vec3, room: f32) -> (Vec3, f32) {
        let (mut at, mut best) = (from, (from, f32::MIN));
        // Out of one thing it can come into the next.
        for _ in 0..10 {
            let (far, way) = self.nearest(at, room);
            if far > best.1 {
                best = (at, far);
            }
            if far >= room * 0.5 {
                break;
            }
            at += way * (room - far) * 1.02;
        }
        if best.1 < 0.0 { self.above(from, room, best) } else { best }
    }

    /// The first place straight above that is outside. Out of a pebble that is
    /// half in the ground, the nearest side only leads into the ground, and from
    /// there back into the pebble.
    fn above(&self, from: Vec3, room: f32, mut best: (Vec3, f32)) -> (Vec3, f32) {
        let mut at = from;
        while at.y < from.y + 0.35 {
            let (far, _) = self.nearest(at, room);
            if far > best.1 {
                best = (at, far);
            }
            if far >= room * 0.5 {
                break;
            }
            at.y += (room - far).max(0.01);
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::Physics;

    fn lumps() -> Physics {
        let mut physics = Physics::new(30.0);
        let ball = |middle: Vec3, wide: f32| -> Vec<Vec3> {
            (0..60)
                .map(|i| {
                    let (up, turn) = (1.0 - (i as f32 + 0.5) / 30.0, i as f32 * 2.4);
                    let flat = (1.0 - up * up).sqrt();
                    middle + Vec3::new(turn.cos() * flat, up, turn.sin() * flat) * wide
                })
                .collect()
        };
        physics.add_lump(&ball(Vec3::ZERO, 0.3));
        physics.add_lump(&ball(Vec3::new(0.65, 0.0, 0.0), 0.3));
        physics.add_box(Transform::from_xyz(0.0, -0.5, 0.0), Vec3::new(2.0, 0.1, 2.0));
        physics.step(1.0 / 60.0);
        physics
    }

    #[test]
    fn it_agrees_with_the_physics_about_what_is_inside() {
        let physics = lumps();
        let beside = physics.beside(Vec3::ZERO, 2.0, None);
        for i in 0..4000 {
            let part = |by: f32| (i as f32 * by).fract() - 0.5;
            let at = Vec3::new(part(0.618) * 2.0 + 0.3, part(0.414), part(0.732));
            let (fast, sure) = (beside.away(at, 0.3), physics.away(at, None, 0.3));
            assert_eq!(fast < 0.0, sure < 0.0, "{fast} but {sure} at {at}");
            // In front of an edge it may say a little less.
            assert!(fast < sure + 1e-3 && fast > sure.min(sure * 0.6) - 0.01, "{fast} but {sure} at {at}");
        }
    }

    #[test]
    fn what_is_inside_gets_out() {
        let physics = lumps();
        let beside = physics.beside(Vec3::ZERO, 2.0, None);
        for at in [Vec3::new(0.2, 0.05, 0.0), Vec3::new(0.5, -0.1, 0.1), Vec3::new(0.0, -0.45, 0.0)] {
            let (out, _) = beside.out_of(at, 0.01);
            assert!(physics.away(out, None, 0.3) > 0.0, "{at} only got to {out}");
        }
    }
}
