//! What everything weighs, touches and rests on. The work is done by Rapier, an
//! open-source physics engine; this decides what goes into it.

use std::sync::atomic::{AtomicU32, Ordering};

use bevy::prelude::*;
use rapier3d::parry::query::RayCast;
use rapier3d::{
    parry::{query::ShapeCastOptions, shape::HeightFieldFlags, utils::Array2},
    prelude::{
        CoefficientCombineRule, Collider, ColliderBuilder, ColliderHandle, InteractionGroups,
        InteractionTestMode, PhysicsWorld, Pose, QueryFilter, Ray, RigidBody, RigidBodyBuilder,
        RigidBodyHandle, SharedShape, TriMeshFlags,
    },
};

use crate::{leaves::Leaves, soil::Soil, solids::Inside};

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
    /// Tells it from the one of any scene before.
    pub mark: u32,
    /// The room between the panes, which nothing ever leaves.
    pub inside: Option<Inside>,
    pub leaves: Leaves,
    ground: Option<ColliderHandle>,
    soil_version: u32,
    /// Where the next loose things came to rest the last time.
    known: std::vec::IntoIter<[u32; 7]>,
}

pub fn groups(own: Group, with: Group) -> InteractionGroups {
    InteractionGroups::new(own, with, InteractionTestMode::And)
}

pub fn filter<'a>(with: Group) -> QueryFilter<'a> {
    QueryFilter::default().groups(groups(Group::ALL, with))
}

/// For so many seconds something has to lie still before it sleeps.
const CALM: f32 = 0.4;
/// What is where it shouldn't be is pushed out this many times as fast as it is
/// far in, each second, instead of being put elsewhere.
pub const EASE: f32 = 20.0;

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

    /// The same body when the animal is so much larger.
    pub fn scaled(self, size: f32) -> Self {
        Self { radius: self.radius * size, half: self.half * size, all: self.all * size }
    }

    /// What it is for other animals.
    fn shell(self) -> SharedShape {
        let round = self.all.min_element() * 0.4;
        let straight = self.all - round;
        SharedShape::round_cuboid(straight.x, straight.y, straight.z, round)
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
        static MADE: AtomicU32 = AtomicU32::new(0);
        Self {
            world,
            mark: MADE.fetch_add(1, Ordering::Relaxed),
            inside: None,
            leaves: Leaves::default(),
            ground: None,
            soil_version: 0,
            known: Vec::new().into_iter(),
        }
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
            // Beside a slope the nearest soil is nearer than what is below, and
            // beside a steep bank much nearer.
            let below = (at.y - soil.height(at.x, at.z)) * soil.outward(at).y.max(0.3);
            let nearest = soil.distance(at);
            if nearest.abs() > below.abs() {
                below
            } else if nearest.abs() < soil.knows() * 0.95 {
                nearest
            } else {
                // Further off than that the soil doesn't know.
                let sides = [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z];
                let hits =
                    sides.iter().filter_map(|&side| self.touch_ground(&Ray::new(at, side), below.abs()));
                hits.map(|(far, _)| far).fold(below.abs(), f32::min).copysign(below)
            }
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

    /// Something without deep hollows, which nothing can ever be inside of.
    pub fn add_lump(&mut self, points: &[Vec3]) {
        if let Some(collider) = ColliderBuilder::convex_hull(points) {
            self.fixed(collider);
        }
    }

    /// The next loose things are put in where they came to rest before.
    pub fn lay(&mut self, rest: Vec<[u32; 7]>) {
        self.known = rest.into_iter();
    }

    /// Sends what was put in that way to sleep, if it was as many as there were
    /// places. Whatever touches something for the first time wakes up, so they
    /// have to find each other first. That takes no time worth speaking of, and
    /// nothing moves in it.
    pub fn calm(&mut self, count: usize) -> bool {
        let left = std::mem::take(&mut self.known).len();
        let there = self.world.bodies.iter().filter(|(_, body)| body.is_dynamic()).count();
        let is_right = left == 0 && there == count;
        for _ in 0..if is_right { 8 } else { 0 } {
            self.step(1e-4);
            if self.at_rest() {
                break;
            }
        }
        for (_, body) in self.world.bodies.iter_mut() {
            body.activation_mut().time_until_sleep = CALM;
        }
        is_right
    }

    /// A stone or stick that rolls, falls and can be pushed.
    pub fn add_loose(&mut self, points: &[Vec3], place: Transform, density: f32) -> Option<RigidBodyHandle> {
        let points: Vec<_> = points.iter().map(|&at| at * place.scale).collect();
        let collider = ColliderBuilder::convex_hull(&points)?
            .density(density)
            .friction(0.9)
            .collision_groups(groups(LOOSE, FIXED | WALL | ANIMAL | LOOSE | FLESH));
        let known = self.known.next().map(|bits| bits.map(f32::from_bits));
        let pose = known
            .map_or(Pose::from_parts(place.translation, place.rotation), |[a, b, c, x, y, z, w]| {
                Pose::from_parts(Vec3::new(a, b, c), Quat::from_xyzw(x, y, z, w))
            });
        let body =
            RigidBodyBuilder::dynamic().pose(pose).angular_damping(1.5).linear_damping(0.1).ccd_enabled(true);
        let body = self.world.insert(body, collider).0;
        // What hardly moves any more comes to rest, and then costs nothing.
        let rest = self.world.bodies[body].activation_mut();
        rest.normalized_linear_threshold = 1.5;
        rest.angular_threshold = 1.5;
        rest.time_until_sleep = if known.is_some() { 0.0 } else { CALM };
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
        let shell = ColliderBuilder::new(build.shell())
            .density(0.0)
            .friction(0.0)
            .friction_combine_rule(CoefficientCombineRule::Min)
            .collision_groups(groups(ANIMAL, ANIMAL));
        self.world.insert_collider(shell, Some(body));
        body
    }

    /// Makes an animal's body as large as this one.
    pub fn resize(&mut self, handle: RigidBodyHandle, build: Build) {
        let colliders = self.world.bodies[handle].colliders().to_vec();
        let shapes = [build.shape(), build.shell()];
        for (collider, shape) in colliders.into_iter().zip(shapes) {
            if let Some(collider) = self.world.colliders.get_mut(collider) {
                collider.set_shape(shape);
            }
        }
    }

    /// Whether other animals bump into this one. They don't push the dead.
    pub fn bumps(&mut self, handle: RigidBodyHandle, does: bool) {
        let shell = self.world.bodies[handle].colliders().last().copied();
        if let Some(shell) = shell.and_then(|shell| self.world.colliders.get_mut(shell)) {
            shell.set_enabled(does);
        }
    }

    pub fn remove(&mut self, handle: RigidBodyHandle) {
        self.world.remove_body(handle);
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
    pub fn sees(&self, from: Vec3, to: Vec3, with: Group) -> bool {
        let way = to - from;
        let long = way.length();
        long < 1e-5 || self.touch(from, way / long, long, with).is_none()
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

    /// How much of a line is clear of soil, stones and wood, from 0 to 1, for a
    /// ball of this size. Glass doesn't count.
    pub fn free_way(&self, from: Vec3, to: Vec3, radius: f32) -> f32 {
        // It may start in the ground that an animal lies on.
        let options =
            ShapeCastOptions { max_time_of_impact: 1.0, stop_at_penetration: false, ..Default::default() };
        let shape = SharedShape::ball(radius.max(0.002));
        self.world
            .cast_shape(&Pose::from_translation(from), to - from, &*shape.0, options, filter(FIXED))
            .map_or(1.0, |(_, hit)| hit.time_of_impact)
    }

    /// Whether there is room for a ball here among everything that stands still.
    /// Who moves will be gone, and who is at the goal is who it goes to.
    pub fn has_room(&self, own: RigidBodyHandle, radius: f32, at: Vec3, goal: Vec2) -> bool {
        // Large models are gone through much faster for this than for a ball.
        let shape = SharedShape::capsule_y(radius * 0.1, radius);
        self.is_free(own, &shape, Pose::from_translation(at), radius, goal)
    }

    /// The same for something long that turns round there, flat above ground
    /// that lies this way up.
    pub fn has_room_to_turn(
        &self,
        own: RigidBodyHandle,
        [reach, thick]: [f32; 2],
        at: Vec3,
        up: Vec3,
        goal: Vec2,
    ) -> bool {
        let shape = SharedShape::cylinder(thick, reach);
        let pose = Pose::from_parts(at, Quat::from_rotation_arc(Vec3::Y, up));
        self.is_free(own, &shape, pose, thick, goal)
    }

    fn is_free(
        &self,
        own: RigidBodyHandle,
        shape: &SharedShape,
        pose: Pose,
        radius: f32,
        goal: Vec2,
    ) -> bool {
        let counts = |_: ColliderHandle, collider: &Collider| {
            let groups = collider.collision_groups();
            if groups.memberships != ANIMAL {
                return true;
            }
            let still = collider.parent().is_some_and(|other| self.body(other).linvel().length() < 0.05);
            let there = collider.position().translation.xz().distance(goal) < 0.1 + radius;
            groups.filter == ANIMAL && still && !there
        };
        let filter = filter(FIXED | WALL | ANIMAL | LOOSE).exclude_rigid_body(own).predicate(&counts);
        self.world.query_pipeline_with_filter(filter).intersect_shape(pose, &*shape.0).next().is_none()
    }

    /// Whether another animal is where this one would sit, with so much room all
    /// round it. Much smaller ones don't bother it. The dead, those that aren't
    /// born yet and those that are away have no shell that could be found.
    pub fn has_company(&self, own: RigidBodyHandle, build: Build, at: Vec3, turn: Quat, room: f32) -> bool {
        let size = build.all.length();
        let counts = |_: ColliderHandle, collider: &Collider| {
            collider.collision_groups().filter == ANIMAL
                && collider.shape().compute_local_bounding_sphere().radius() > size * 0.3
        };
        let filter = filter(ANIMAL).exclude_rigid_body(own).predicate(&counts);
        let shape = Build { all: build.all + room, ..build }.shell();
        self.world
            .query_pipeline_with_filter(filter)
            .intersect_shape(Pose::from_parts(at, turn), &*shape.0)
            .next()
            .is_some()
    }

    /// The first animal on this way: where it is and how it moves.
    pub fn who_is_ahead(
        &self,
        own: RigidBodyHandle,
        radius: f32,
        at: Vec3,
        way: Vec3,
    ) -> Option<(Vec3, Vec3)> {
        let options =
            ShapeCastOptions { max_time_of_impact: 1.0, stop_at_penetration: false, ..Default::default() };
        let is_shell = |_: ColliderHandle, collider: &Collider| collider.collision_groups().filter == ANIMAL;
        let filter = filter(ANIMAL).exclude_rigid_body(own).predicate(&is_shell);
        let (hit, _) = self.world.cast_shape(
            &Pose::from_translation(at),
            way,
            &*SharedShape::ball(radius).0,
            options,
            filter,
        )?;
        let other = self.world.colliders.get(hit)?;
        Some((other.position().translation, self.body(other.parent()?).linvel()))
    }

    /// How much speed other animals and loose things that touch it have just
    /// given it. `was` is its own speed before: landing on a stone is no push.
    pub fn push(&self, handle: RigidBodyHandle, was: Vec3) -> Option<f32> {
        let body = &self.world.bodies[handle];
        let pushes = body.colliders().iter().flat_map(|&own| {
            self.world.contact_pairs_with(own).filter_map(move |pair| {
                let is_first = pair.collider1 == own;
                let other = if is_first { pair.collider2 } else { pair.collider1 };
                let others = self.world.colliders.get(other)?.collision_groups().memberships;
                if !(LOOSE | ANIMAL).contains(others) || !pair.has_any_active_contact() {
                    return None;
                }
                // The way it points is from the first to the second.
                let push = pair.total_impulse() / body.mass().max(1e-9);
                let push = if is_first { -push } else { push };
                Some((push.length() - (-was).dot(push.normalize_or_zero()).max(0.0)).max(0.0))
            })
        });
        pushes.reduce(f32::max)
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

    /// Keeps the whole width of an animal off the glass, not only its body.
    pub fn keep_in(&mut self, handle: RigidBodyHandle, half: Vec3) {
        let Some(inside) = self.inside else { return };
        let body = &mut self.world.bodies[handle];
        let at = body.translation();
        let (way, _) = inside.push_in(at - half, at + half);
        if way != Vec3::ZERO {
            // It is pushed back, never put there, which would be seen as a jump.
            let (speed, back) = (body.linvel(), (way * EASE).clamp_length_max(1.5));
            let along = |axis: usize| match back[axis] {
                0.0 => speed[axis],
                back if back > 0.0 => speed[axis].max(back),
                back => speed[axis].min(back),
            };
            body.set_linvel(Vec3::new(along(0), speed.y, along(2)), true);
        }
    }

    /// Both ends of every animal's body and how thick it is, the largest first.
    pub fn animals(&self) -> Vec<(Vec3, Vec3, f32)> {
        let mut all: Vec<_> = self
            .world
            .colliders
            .iter()
            .filter(|(_, collider)| collider.collision_groups().memberships == ANIMAL)
            .filter_map(|(_, collider)| {
                let place = collider.position();
                if let Some(long) = collider.shape().as_capsule() {
                    let ends = [long.segment.a, long.segment.b].map(|end| place.transform_point(end));
                    return Some((ends[0], ends[1], long.radius));
                }
                let ball = collider.shape().as_ball()?;
                Some((place.translation, place.translation, ball.radius))
            })
            .collect();
        all.sort_by(|a, b| b.2.total_cmp(&a.2));
        all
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

    /// Whether nothing that can move still does.
    pub fn at_rest(&self) -> bool {
        self.world.islands.num_active_bodies() == 0
    }

    pub fn step(&mut self, seconds: f32) {
        self.world.integration_parameters.dt = seconds;
        self.world.step();
    }
}

/// On something that is moved by physics alone.
#[derive(Component, Clone)]
pub struct Loose {
    pub body: RigidBodyHandle,
    pub volume: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glass_pushes_and_never_puts() {
        let mut physics = Physics::new(0.0);
        physics.inside = Some(Inside { low: Vec3::new(-2.0, 0.0, -1.0), high: Vec3::new(2.0, 2.0, 1.0) });
        let build = Build { radius: 0.1, half: 0.1, all: Vec3::splat(0.1) };
        let body = physics.add_animal(build, Vec3::new(1.8, 1.0, 0.0));
        let half = Vec3::new(0.5, 0.0, 0.2);
        let mut last = physics.body(body).translation();
        for _ in 0..120 {
            physics.step(1.0 / 60.0);
            physics.keep_in(body, half);
            let at = physics.body(body).translation();
            assert!(at.distance(last) < 0.03, "it jumped from {last} to {at}");
            last = at;
        }
        assert!(last.x + half.x < 2.0, "it is still in the glass at {last}");
    }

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
        // Put in once more where they lie, they go on sleeping.
        let rest = stones.iter().map(|&stone| {
            let (at, turn) = (physics.body(stone).translation(), physics.body(stone).rotation());
            [at.x, at.y, at.z, turn.x, turn.y, turn.z, turn.w].map(f32::to_bits)
        });
        let mut again = Physics::new(30.0);
        again.follow(&soil);
        again.lay(rest.collect());
        let same: Vec<_> =
            stones.iter().map(|_| again.add_loose(&corners, Transform::default(), 2.5).unwrap()).collect();
        assert!(again.calm(stones.len()));
        for _ in 0..30 {
            again.step(1.0 / 60.0);
            assert!(again.at_rest(), "they woke each other");
        }
        for (&stone, &same) in stones.iter().zip(&same) {
            let moved = physics.body(stone).translation().distance(again.body(same).translation());
            assert!(moved < 1e-4, "one moved by {moved}");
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
