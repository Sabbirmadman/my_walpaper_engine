//! What everything weighs, touches and rests on. The work is done by Rapier, an
//! open-source physics engine; this decides what goes into it.

use bevy::{platform::collections::HashMap, prelude::*};
use rapier3d::parry::query::RayCast;
use rapier3d::{
    parry::{query::ShapeCastOptions, shape::HeightFieldFlags, utils::Array2},
    prelude::{
        CoefficientCombineRule, Collider, ColliderBuilder, ColliderHandle, InteractionGroups,
        InteractionTestMode, PhysicsWorld, Pose, QueryFilter, Ray, RigidBody, RigidBodyBuilder,
        RigidBodyHandle, SharedShape, TriMeshFlags,
    },
};

use crate::{beside::Beside, leaves::Leaves, soil::Soil, solids::Inside};

pub use rapier3d::prelude::Group;

/// Ground, stones, wood and glass.
pub const FIXED: Group = Group::GROUP_1;
pub const ANIMAL: Group = Group::GROUP_2;
/// Things that can be pushed around.
pub const LOOSE: Group = Group::GROUP_3;
/// The soft outside of animals.
pub const FLESH: Group = Group::GROUP_4;
/// The glass around it all. Nothing stands on it.
pub const WALL: Group = Group::GROUP_5;

/// Where something can be stood on.
#[derive(Clone, Copy, Debug)]
pub struct Footing {
    pub height: f32,
    pub up: Vec3,
}

#[derive(Resource)]
pub struct Physics {
    pub world: PhysicsWorld,
    /// The room between the panes, which nothing ever leaves.
    pub inside: Option<Inside>,
    pub leaves: Leaves,
    ground: Option<ColliderHandle>,
    soil_version: u32,
}

pub fn groups(own: Group, with: Group) -> InteractionGroups {
    InteractionGroups::new(own, with, InteractionTestMode::And)
}

pub fn filter<'a>(with: Group) -> QueryFilter<'a> {
    QueryFilter::default().groups(groups(Group::ALL, with))
}

/// The size of an animal's body, as a rounded length along the way it faces.
#[derive(Clone, Copy, Debug)]
pub struct Build {
    pub radius: f32,
    /// Half the length of the straight part.
    pub half: f32,
    /// Half of all the room it takes up, without legs stretched far out.
    pub all: Vec3,
}

impl Build {
    pub fn new(size: Vec3) -> Self {
        let radius = (size.x.min(size.y) * 0.46).max(0.005);
        let wide = size.x.min(size.z * 0.75);
        let all = Vec3::new(wide * 0.45, size.y * 0.45, size.z * 0.5).max(Vec3::splat(0.005));
        Self { radius, half: (size.z * 0.42 - radius).max(0.0), all }
    }

    /// How high its middle can be while it still stands on something.
    pub fn stands(self) -> f32 {
        self.radius * 1.9 + self.half * 1.1
    }

    pub fn shape(self) -> SharedShape {
        if self.half > 0.0 {
            SharedShape::capsule_z(self.half, self.radius)
        } else {
            SharedShape::ball(self.radius)
        }
    }
}

fn block(place: Transform, half: Vec3) -> ColliderBuilder {
    let half = half * place.scale;
    ColliderBuilder::cuboid(half.x, half.y, half.z)
        .position(Pose::from_parts(place.translation, place.rotation))
}

impl Physics {
    pub fn new(gravity: f32) -> Self {
        let mut world = PhysicsWorld { gravity: Vec3::NEG_Y * gravity, ..PhysicsWorld::default() };
        // The things here are about this large, which sets how exact it has to be.
        world.integration_parameters.length_unit = 0.1;
        Self { world, inside: None, leaves: Leaves::default(), ground: None, soil_version: 0 }
    }

    pub fn gravity(&self) -> f32 {
        -self.world.gravity.y
    }

    fn fixed(&mut self, collider: ColliderBuilder) -> ColliderHandle {
        let all = ANIMAL | LOOSE | FLESH;
        self.world.insert_collider(collider.friction(1.0).collision_groups(groups(FIXED, all)), None)
    }

    /// Follows the soil's open surface.
    pub fn follow(&mut self, soil: &Soil) {
        if self.soil_version == soil.version {
            return;
        }
        self.soil_version = soil.version;
        let size = soil.size();
        let mut heights = Vec::with_capacity((size.x * size.z) as usize);
        for x in 0..size.x {
            heights.extend((0..size.z).map(|z| soil.column_top(x, z)));
        }
        let heights = Array2::new(size.z as usize, size.x as usize, heights);
        let extent = (size - 1).as_vec3() * soil.cell;
        let middle = (soil.low() + extent / 2.0).with_y(0.0);
        let shape = SharedShape::heightfield_with_flags(
            heights,
            extent.with_y(1.0),
            HeightFieldFlags::FIX_INTERNAL_EDGES,
        );
        if let Some(old) = self.ground.take() {
            self.world.remove_collider(old);
        }
        self.ground = Some(self.fixed(ColliderBuilder::new(shape).translation(middle)));
        self.world.wake_up_all(true);
    }

    pub fn add_box(&mut self, place: Transform, half: Vec3) {
        self.fixed(block(place, half));
    }

    pub fn add_wall(&mut self, place: Transform, half: Vec3) {
        let all = groups(WALL, ANIMAL | LOOSE | FLESH);
        self.world.insert_collider(block(place, half).friction(0.2).collision_groups(all), None);
    }

    /// Something with exactly this surface.
    pub fn add_surface(&mut self, points: Vec<Vec3>, triangles: Vec<[u32; 3]>) {
        let flags = TriMeshFlags::FIX_INTERNAL_EDGES | TriMeshFlags::DELETE_DEGENERATE_TRIANGLES;
        if let Ok(collider) = ColliderBuilder::trimesh_with_flags(points, triangles, flags) {
            self.fixed(collider);
        }
    }

    /// How far a place is from the nearest thing it could stand on, below zero
    /// inside of it.
    pub fn away(&self, at: Vec3, soil: Option<&Soil>, reach: f32) -> f32 {
        let ground = soil.map_or(reach, |soil| {
            // Beside a slope the nearest soil is nearer than what is below.
            let up = soil.outward(at);
            (at.y - soil.height(at.x, at.z)) * up.y.max(0.3)
        });
        let not_soil = |handle: ColliderHandle, _: &Collider| Some(handle) != self.ground;
        let filter = filter(FIXED | LOOSE | WALL).predicate(&not_soil);
        let found = self.world.query_pipeline_with_filter(filter).project_point(at, reach, false);
        let stone = found.map_or(reach, |(_, near)| {
            let away = near.point.distance(at);
            if near.is_inside { -away } else { away }
        });
        ground.min(stone)
    }

    /// Everything solid in reach of a place, for when it is asked very often.
    pub fn beside<'a>(&'a self, at: Vec3, reach: f32, soil: Option<&'a Soil>) -> Beside<'a> {
        let is_near = move |handle: ColliderHandle, collider: &Collider| {
            let solid = (FIXED | LOOSE | WALL).intersects(collider.collision_groups().memberships);
            let room = collider.compute_aabb();
            let off = (room.mins - at).max(at - room.maxs).max(Vec3::ZERO);
            Some(handle) != self.ground && collider.is_enabled() && solid && off.length() < reach
        };
        let all = self.world.colliders.iter();
        Beside::new(
            all.filter(move |(handle, collider)| is_near(*handle, collider)).map(|(_, collider)| collider),
            soil,
        )
    }

    /// Everything solid but the ground, and the room it takes up.
    pub fn solids(&self) -> HashMap<ColliderHandle, (Vec3, Vec3)> {
        let solid = |collider: &Collider| {
            collider.is_enabled() && (FIXED | LOOSE).intersects(collider.collision_groups().memberships)
        };
        let all = self.world.colliders.iter();
        all.filter(|(handle, collider)| Some(*handle) != self.ground && solid(collider))
            .map(|(handle, collider)| {
                let room = collider.compute_aabb();
                (handle, (room.mins, room.maxs))
            })
            .collect()
    }

    /// Something without deep hollows, which nothing can ever be inside of.
    pub fn add_lump(&mut self, points: &[Vec3]) {
        if let Some(collider) = ColliderBuilder::convex_hull(points) {
            self.fixed(collider);
        }
    }

    /// A stone or stick that rolls, falls and can be pushed.
    pub fn add_loose(&mut self, points: &[Vec3], place: Transform, density: f32) -> Option<RigidBodyHandle> {
        let points: Vec<_> = points.iter().map(|&at| at * place.scale).collect();
        let collider = ColliderBuilder::convex_hull(&points)?
            .density(density)
            .friction(0.9)
            .collision_groups(groups(LOOSE, FIXED | WALL | ANIMAL | LOOSE | FLESH));
        let body = RigidBodyBuilder::dynamic()
            .pose(Pose::from_parts(place.translation, place.rotation))
            .angular_damping(1.5)
            .linear_damping(0.1)
            .ccd_enabled(true);
        let body = self.world.insert(body, collider).0;
        // What hardly moves any more comes to rest, and then costs nothing.
        let rest = self.world.bodies[body].activation_mut();
        rest.normalized_linear_threshold = 1.5;
        rest.angular_threshold = 1.5;
        rest.time_until_sleep = 0.4;
        Some(body)
    }

    pub fn add_animal(&mut self, build: Build, at: Vec3) -> RigidBodyHandle {
        // It never pushes with its full weight, and slides off other animals.
        let collider = ColliderBuilder::new(build.shape())
            .density(1.0)
            .friction(0.0)
            .friction_combine_rule(CoefficientCombineRule::Min)
            .collision_groups(groups(ANIMAL, FIXED | WALL | LOOSE));
        let body =
            RigidBodyBuilder::dynamic().translation(at).lock_rotations().can_sleep(false).ccd_enabled(true);
        let body = self.world.insert(body, collider).0;
        // That one is slim, to get along between stones. For each other they
        // are as large as they look.
        let round = build.all.min_element() * 0.4;
        let straight = build.all - round;
        let shell = ColliderBuilder::round_cuboid(straight.x, straight.y, straight.z, round)
            .density(0.0)
            .friction(0.0)
            .friction_combine_rule(CoefficientCombineRule::Min)
            .collision_groups(groups(ANIMAL, ANIMAL));
        self.world.insert_collider(shell, Some(body));
        body
    }

    pub fn body(&self, handle: RigidBodyHandle) -> &RigidBody {
        &self.world.bodies[handle]
    }

    pub fn body_mut(&mut self, handle: RigidBodyHandle) -> &mut RigidBody {
        &mut self.world.bodies[handle]
    }

    pub fn grip(&mut self, handle: RigidBodyHandle, friction: f32) {
        let colliders = self.world.bodies[handle].colliders().to_vec();
        for collider in colliders {
            if let Some(collider) = self.world.colliders.get_mut(collider)
                && collider.friction() != friction
            {
                collider.set_friction(friction);
            }
        }
    }

    /// The first thing below a place.
    pub fn below(&self, at: Vec3, reach: f32, with: Group) -> Option<Footing> {
        let ray = Ray::new(at, Vec3::NEG_Y);
        let (_, hit) =
            self.world.query_pipeline_with_filter(filter(with)).cast_ray_and_get_normal(&ray, reach, true)?;
        // The ground can be met from either side.
        let up = if hit.normal.y < 0.0 { -hit.normal } else { hit.normal };
        Some(Footing { height: at.y - hit.time_of_impact, up })
    }

    /// The height of what is below a place, apart from some things.
    pub fn below_other(&self, at: Vec3, reach: f32, but: &[ColliderHandle]) -> Option<f32> {
        let others = |handle: ColliderHandle, one: &Collider| one.is_enabled() && !but.contains(&handle);
        let filter = filter(FIXED).predicate(&others);
        let ray = Ray::new(at, Vec3::NEG_Y);
        let (_, far) = self.world.query_pipeline_with_filter(filter).cast_ray(&ray, reach, true)?;
        Some(at.y - far)
    }

    /// The first surface along a line, and which way it faces.
    pub fn touch(&self, from: Vec3, way: Vec3, reach: f32, with: Group) -> Option<(f32, Vec3)> {
        let ray = Ray::new(from, way);
        let mut filter = filter(with);
        filter.exclude_collider = self.ground;
        let hit = self.world.query_pipeline_with_filter(filter).cast_ray_and_get_normal(&ray, reach, true);
        let hit = hit.map(|(_, hit)| (hit.time_of_impact, hit.normal));
        let reach = hit.map_or(reach, |(far, _)| far);
        let ground = if with.contains(FIXED) { self.touch_ground(&ray, reach) } else { None };
        // The ground can be met from either side.
        let (far, normal) = ground.or(hit)?;
        Some((far, if normal.dot(way) > 0.0 { -normal } else { normal }))
    }

    /// Where a line meets the open ground. Rapier's own search misses it now and
    /// then if the line is slanted, so this looks at every cell on the way.
    fn touch_ground(&self, ray: &Ray, reach: f32) -> Option<(f32, Vec3)> {
        let ground = self.world.colliders.get(self.ground?)?;
        let field = ground.shape().as_heightfield()?;
        let ray = ray.inverse_transform_by(ground.position());
        let step =
            field.unit_cell_width().min(field.unit_cell_height()) * field.scale().x.min(field.scale().z);
        let level = ray.dir.with_y(0.0).length();
        let steps = (reach * level / (step * 0.25)).ceil().min(4000.0) as u32;
        let mut before = None;
        for i in 0..=steps {
            let at = ray.origin + ray.dir * reach * (i as f32 / steps.max(1) as f32);
            let cell = field.cell_at_point(at.with_y(0.0));
            if cell == before {
                continue;
            }
            before = cell;
            let Some((row, column)) = cell else { continue };
            let (one, two) = field.triangles_at(row, column);
            let hits = [one, two].into_iter().flatten();
            let hits = hits.filter_map(|side| side.cast_local_ray_and_get_normal(&ray, reach, true));
            if let Some(hit) = hits.min_by(|a, b| a.time_of_impact.total_cmp(&b.time_of_impact)) {
                return Some((hit.time_of_impact, hit.normal));
            }
        }
        None
    }

    /// Whether nothing is between two places. What starts inside of a stone
    /// isn't free either, because its far side is in the way.
    pub fn is_free(&self, from: Vec3, to: Vec3, with: Group) -> bool {
        let way = to - from;
        let long = way.length();
        long < 1e-5 || self.touch(from, way / long, long, with).is_none()
    }

    /// What a small thing meets on its way: how far along, and which way that
    /// side faces.
    pub fn first_hit(&self, from: Vec3, way: Vec3, with: Group) -> Option<(f32, Vec3)> {
        let ray = Ray::new(from, way);
        let (_, hit) =
            self.world.query_pipeline_with_filter(filter(with)).cast_ray_and_get_normal(&ray, 1.0, false)?;
        // The ground can be met from either side. From inside of something, the
        // way out is free.
        (hit.normal.dot(way) < 0.0).then_some((hit.time_of_impact, hit.normal))
    }

    /// Whether a body fits here without touching anything.
    pub fn fits(&self, build: Build, at: Vec3, turn: Quat, except: Option<RigidBodyHandle>) -> bool {
        let mut filter = filter(FIXED | WALL | ANIMAL | LOOSE);
        if let Some(own) = except {
            filter = filter.exclude_rigid_body(own);
        }
        let shape = build.shape();
        self.world
            .query_pipeline_with_filter(filter)
            .intersect_shape(Pose::from_parts(at, turn), &*shape.0)
            .next()
            .is_none()
    }

    /// How much of the way from one place to another is clear, from 0 to 1.
    pub fn clear_way(&self, build: Build, from: Vec3, to: Vec3) -> f32 {
        let options = ShapeCastOptions { max_time_of_impact: 1.0, ..Default::default() };
        let shape = SharedShape::ball(build.radius);
        self.world
            .cast_shape(&Pose::from_translation(from), to - from, &*shape.0, options, filter(FIXED | WALL))
            .map_or(1.0, |(_, hit)| hit.time_of_impact)
    }

    /// Whether an animal that is turned like this can fly from one place to
    /// another without so much as its nose touching something.
    pub fn flies_free(&self, build: Build, from: Vec3, to: Vec3, turn: Quat) -> bool {
        // It leaves the ground that it still touches.
        let options =
            ShapeCastOptions { max_time_of_impact: 1.0, stop_at_penetration: false, ..Default::default() };
        let from = Pose::from_parts(from, turn);
        let filter = filter(FIXED | WALL);
        self.world.cast_shape(&from, to - from.translation, &*build.shape().0, options, filter).is_none()
    }

    /// Whether an animal's body rests on something, and not only against it.
    pub fn touches_down(&self, handle: RigidBodyHandle) -> bool {
        let body = &self.world.bodies[handle];
        body.colliders().iter().any(|&own| {
            self.world.contact_pairs_with(own).any(|pair| {
                let below = pair.manifolds().iter().any(|manifold| manifold.data.normal.y.abs() > 0.35);
                below && pair.has_any_active_contact()
            })
        })
    }

    /// The way off another animal that this one is standing on.
    pub fn standing_on_animal(&self, handle: RigidBodyHandle) -> Option<Vec3> {
        let body = &self.world.bodies[handle];
        let own = *body.colliders().last()?;
        self.world.contact_pairs_with(own).find_map(|pair| {
            let other = if pair.collider1 == own { pair.collider2 } else { pair.collider1 };
            let other = self.world.colliders.get(other)?;
            if other.collision_groups().memberships != ANIMAL || !pair.has_any_active_contact() {
                return None;
            }
            let away = body.translation() - other.position().translation;
            let on_top = away.y > away.xz().length() * 0.6;
            on_top.then(|| away.with_y(0.0).normalize_or(body.rotation() * Vec3::X))
        })
    }

    /// How hard something loose has just hit it, as the speed that gave it.
    /// `was` is its own speed before, since landing on a stone is not a hit.
    pub fn is_hit(&self, handle: RigidBodyHandle, was: Vec3) -> f32 {
        let body = &self.world.bodies[handle];
        let hits = body.colliders().iter().flat_map(|&own| {
            self.world.contact_pairs_with(own).filter_map(move |pair| {
                let is_first = pair.collider1 == own;
                let other =
                    self.world.colliders.get(if is_first { pair.collider2 } else { pair.collider1 })?;
                if other.collision_groups().memberships != LOOSE {
                    return None;
                }
                // The way it points is from the first to the second.
                let push = pair.total_impulse() / body.mass().max(1e-9);
                let push = if is_first { -push } else { push };
                Some(push.length() - (-was).dot(push.normalize_or_zero()).max(0.0))
            })
        });
        hits.fold(0.0, f32::max)
    }

    /// Keeps the whole width of an animal off the glass, not only its body.
    pub fn keep_in(&mut self, handle: RigidBodyHandle, half: Vec3) {
        let Some(inside) = self.inside else { return };
        let body = &mut self.world.bodies[handle];
        let at = body.translation();
        let (way, _) = inside.push_in(at - half, at + half);
        if way != Vec3::ZERO {
            body.set_translation(at + way, true);
            let speed = body.linvel();
            let against = |axis: usize| if speed[axis] * way[axis] < 0.0 { 0.0 } else { speed[axis] };
            body.set_linvel(Vec3::new(against(0), speed.y, against(2)), true);
        }
    }

    /// How far bodies are inside of the glass and of each other, in words.
    pub fn audit(&self) -> String {
        let (mut count, mut through, mut most, mut deepest, mut deep) = (0, 0, 0.0_f32, 0.0_f32, 0);
        for (_, body) in self.world.bodies.iter() {
            for &handle in body.colliders() {
                let Some(collider) = self.world.colliders.get(handle) else { continue };
                count += 1;
                if let Some(inside) = self.inside {
                    let bounds = collider.compute_aabb();
                    let over = (inside.low - bounds.mins).max(bounds.maxs - inside.high).with_y(0.0);
                    most = most.max(over.max_element());
                    through += usize::from(over.max_element() > 0.01);
                }
                let into = self
                    .world
                    .contact_pairs_with(handle)
                    .filter_map(|pair| pair.find_deepest_contact().map(|(_, contact)| -contact.dist))
                    .fold(0.0, f32::max);
                deepest = deepest.max(into);
                deep += usize::from(into > 0.02);
            }
        }
        format!(
            "{count} bodies: {through} reach into the glass (at most {:.1} mm), {deep} are over 2 mm deep in \
             something else (at most {:.1} mm)",
            most * 100.0,
            deepest * 100.0
        )
    }

    pub fn step(&mut self, seconds: f32) {
        self.world.integration_parameters.dt = seconds;
        self.world.step();
    }
}

/// On something that is moved by physics alone.
#[derive(Component)]
pub struct Loose {
    pub body: RigidBodyHandle,
    pub volume: f32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Terrain;

    #[test]
    fn stones_fall_onto_the_ground_and_stay_on_it() {
        let terrain = Terrain {
            size: [4.0, 2.0],
            round: false,
            height: 0.6,
            hills: vec![],
            streams: vec![],
            shelves: vec![],
            rough: 0.05,
            seed: 1,
        };
        let mut soil = Soil::new("ground", &terrain, Vec3::ZERO);
        let mut physics = Physics::new(30.0);
        physics.follow(&soil);
        let corners: Vec<_> = (0..8)
            .map(|i| Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2 & 1) as f32) * 0.1 - 0.05)
            .collect();
        let stones: Vec<_> = (0..12)
            .map(|i| {
                let at = Transform::from_xyz(0.5 + (i % 3) as f32 * 0.06, 1.0 + i as f32 * 0.12, 0.0);
                physics.add_loose(&corners, at, 2.5).unwrap()
            })
            .collect();
        for _ in 0..240 {
            physics.step(1.0 / 60.0);
        }
        for &stone in &stones {
            let at = physics.body(stone).translation();
            let ground = soil.height(at.x, at.z);
            assert!(at.y > ground + 0.03, "a stone sank to {at}, ground {ground}");
        }
        // The ground is dug away under them.
        soil.dig(Vec3::new(0.56, 0.6, 0.0), 0.35, false);
        physics.follow(&soil);
        for _ in 0..240 {
            physics.step(1.0 / 60.0);
        }
        let lowest = stones.iter().map(|&stone| physics.body(stone).translation().y).fold(9.0, f32::min);
        assert!(lowest < 0.5, "they hang in the air at {lowest}");
    }
}
