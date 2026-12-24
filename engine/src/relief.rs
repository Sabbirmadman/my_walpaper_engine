//! A map of how far every place is from the nearest solid thing. The graphics
//! card needs it, so that falling water, bubbles and fog can meet ground,
//! stones and wood there. Below zero is inside of something.

use std::collections::VecDeque;

use bevy::{
    asset::RenderAssetUsages,
    platform::collections::HashMap,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages},
};
use half::f16;
use rapier3d::{
    parry::{query::PointQueryWithLocation, shape::Shape},
    prelude::{Collider, RigidBodyHandle},
};

use crate::{
    physics::{FIXED, LOOSE, Physics},
    soil::Soil,
    water::Pool,
};

/// Further away than so many cells doesn't matter.
const FAR: f32 = 3.0;
/// More distances than this are not worth their room.
const MOST: f32 = 3.0e6;

/// A thing has to move so many cells before the map shows it.
const MOVED: f32 = 0.2;
/// At most so many distances are found again for one picture. The rest waits.
pub const AT_ONCE: u32 = 1000;

/// Distances in a part of the map that has changed.
#[derive(Clone)]
pub struct Patch {
    pub first: UVec3,
    pub size: UVec3,
    pub values: Vec<f16>,
}

#[derive(Resource)]
pub struct Relief {
    /// Place of the first distance.
    pub low: Vec3,
    pub cell: f32,
    pub size: UVec3,
    /// Whether glass stands around it all.
    pub closed: bool,
    /// Where things that can move were when they were last put in.
    seen: HashMap<RigidBodyHandle, Vec3>,
    /// Parts where the ground has changed: middle and radius.
    pub stale: Vec<(Vec3, f32)>,
    /// Parts of the map that are still to be found again, the oldest first.
    waiting: VecDeque<Part>,
}

/// First cell, and how many.
#[derive(Clone, Copy, Debug)]
struct Part {
    first: UVec3,
    size: UVec3,
}

impl Part {
    fn cells(self) -> u32 {
        self.size.element_product()
    }

    /// Both in one, if that is not more work than each on its own.
    fn with(self, other: Self) -> Option<Self> {
        let first = self.first.min(other.first);
        let size = (self.first + self.size).max(other.first + other.size) - first;
        let both = Self { first, size };
        (both.cells() <= self.cells() + other.cells()).then_some(both)
    }

    /// Cuts off a half where it is longest.
    fn halve(&mut self) -> Self {
        let long = self.size.max_position();
        let mut other = *self;
        self.size[long] /= 2;
        other.first[long] += self.size[long];
        other.size[long] -= self.size[long];
        other
    }
}

impl Relief {
    /// Covers all of the pool, up to the top of the tank.
    pub fn new(pool: &Pool, physics: &Physics, soil: Option<&Soil>) -> (Self, Image) {
        let (map, values) = Self::with(pool, physics, soil, None);
        let image = map.image(&values);
        (map, image)
    }

    /// The same, from the distances that were kept, if they fit.
    pub fn with(
        pool: &Pool,
        physics: &Physics,
        soil: Option<&Soil>,
        kept: Option<Vec<u8>>,
    ) -> (Self, Vec<u8>) {
        let (low, high) = pool.reach();
        let high = high.with_y(physics.inside.map_or(high.y + 2.0, |inside| inside.high.y));
        let room = high - low;
        let cell = pool.cell().max((room.element_product() / MOST).cbrt());
        let size = (room / cell).ceil().as_uvec3() + 1;
        let closed = physics.inside.is_some() || pool.total_volume() > 0.0;
        let mut map = Self {
            low,
            cell,
            size,
            closed,
            seen: HashMap::default(),
            stale: Vec::new(),
            waiting: VecDeque::new(),
        };
        let kept = kept.filter(|kept| kept.len() == size.element_product() as usize * 2);
        let values = kept.unwrap_or_else(|| {
            let all = map.measure(UVec3::ZERO, size, physics, soil);
            all.values.iter().flat_map(|value| value.to_le_bytes()).collect()
        });
        for (handle, body) in physics.world.bodies.iter() {
            map.seen.insert(handle, body.translation());
        }
        (map, values)
    }

    /// The whole map as the graphics card gets it.
    pub fn image(&self, values: &[u8]) -> Image {
        let size = self.size;
        let mut image = Image::new(
            Extent3d { width: size.x, height: size.y, depth_or_array_layers: size.z },
            TextureDimension::D3,
            values.to_vec(),
            TextureFormat::R16Float,
            RenderAssetUsages::RENDER_WORLD,
        );
        image.texture_descriptor.usage |= TextureUsages::COPY_DST;
        image
    }

    /// Finds the distances again wherever something has moved or was dug, a
    /// little for each picture.
    pub fn changes(&mut self, physics: &Physics, soil: Option<&Soil>) -> Vec<Patch> {
        let _timed = crate::times::rest_of("map for drops");
        let least = MOVED * self.cell;
        let mut parts: Vec<_> = self.stale.drain(..).map(|(at, radius)| (at - radius, at + radius)).collect();
        for (handle, body) in physics.world.bodies.iter() {
            // Those that still roll are looked at again when they lie.
            let Some(before) = self.seen.get_mut(&handle) else { continue };
            let at = body.translation();
            if at.distance_squared(*before) < least * least || body.linvel().length_squared() > 0.09 {
                continue;
            }
            let Some(&collider) = body.colliders().first() else { continue };
            let Some(collider) = physics.world.colliders.get(collider) else { continue };
            if collider.collision_groups().memberships != LOOSE {
                continue;
            }
            let bounds = collider.compute_aabb();
            let moved = *before - at;
            parts.push((bounds.mins.min(bounds.mins + moved), bounds.maxs.max(bounds.maxs + moved)));
            *before = at;
        }
        for (low, high) in parts {
            let far = FAR * self.cell;
            let first = ((low - far - self.low) / self.cell).floor().max(Vec3::ZERO).as_uvec3();
            let last = ((high + far - self.low) / self.cell).ceil().max(Vec3::ZERO).as_uvec3();
            let last = last.min(self.size - 1);
            if first.cmple(last).all() {
                self.wait(Part { first, size: last + 1 - first });
            }
        }
        let mut left = AT_ONCE;
        let mut found = Vec::new();
        while let Some(mut part) = self.waiting.pop_front() {
            while part.cells() > left && part.cells() > 1 {
                self.waiting.push_front(part.halve());
            }
            if part.cells() > left {
                self.waiting.push_front(part);
                break;
            }
            left -= part.cells();
            found.push(self.measure(part.first, part.size, physics, soil));
            // What is smaller than this is hardly worth a patch of its own.
            if left < AT_ONCE / 8 {
                break;
            }
        }
        found
    }

    /// Stones beside each other become one part.
    fn wait(&mut self, mut part: Part) {
        while let Some((i, both)) =
            self.waiting.iter().enumerate().find_map(|(i, &other)| Some((i, part.with(other)?)))
        {
            self.waiting.remove(i);
            part = both;
        }
        self.waiting.push_back(part);
    }

    fn measure(&self, first: UVec3, size: UVec3, physics: &Physics, soil: Option<&Soil>) -> Patch {
        let far = FAR * self.cell;
        let low = self.low + first.as_vec3() * self.cell;
        let high = low + (size - 1).as_vec3() * self.cell;
        // The ground itself comes from the soil, with its tunnels.
        let solids: Vec<_> = physics
            .world
            .colliders
            .iter()
            .map(|(_, collider)| collider)
            .filter(|collider| [FIXED, LOOSE].contains(&collider.collision_groups().memberships))
            .filter(|collider| collider.shape().as_heightfield().is_none())
            .map(|collider| (collider, collider.compute_aabb()))
            .filter(|(_, bounds)| {
                (bounds.mins - far).cmple(high).all() && (bounds.maxs + far).cmpge(low).all()
            })
            .map(|(collider, bounds)| (collider, bounds, sides(collider)))
            .collect();
        let layer = (size.x * size.y) as usize;
        let mut values = vec![f16::ZERO; layer * size.z as usize];
        let work = |z: usize, values: &mut [f16]| {
            let place = |x: u32, y: u32| low + Vec3::new(x as f32, y as f32, z as f32) * self.cell;
            let mut found = vec![far; layer];
            if let Some(soil) = soil {
                for (i, value) in found.iter_mut().enumerate() {
                    let at = place(i as u32 % size.x, i as u32 / size.x);
                    *value = soil.distance(at).clamp(-far, far);
                }
            }
            let depth = low.z + z as f32 * self.cell;
            for (collider, bounds, sides) in &solids {
                if depth < bounds.mins.z - far || depth > bounds.maxs.z + far {
                    continue;
                }
                let from = ((bounds.mins - far - low) / self.cell).floor().max(Vec3::ZERO).as_uvec3();
                let to = ((bounds.maxs + far - low) / self.cell).ceil().max(Vec3::ZERO).as_uvec3();
                for y in from.y..=to.y.min(size.y - 1) {
                    for x in from.x..=to.x.min(size.x - 1) {
                        let value = &mut found[(y * size.x + x) as usize];
                        *value = value.min(distance(collider, sides, place(x, y), far));
                    }
                }
            }
            for (value, found) in values.iter_mut().zip(found) {
                *value = f16::from_f32(found);
            }
        };
        let mut layers: Vec<_> = values.chunks_mut(layer).enumerate().collect();
        if layers.len() * layer < 30_000 {
            layers.into_iter().for_each(|(z, values)| work(z, values));
        } else {
            // In turns, because most things stand near each other.
            let cores = std::thread::available_parallelism().map_or(4, |count| count.get());
            let mut shares: Vec<Vec<_>> = (0..cores).map(|_| Vec::new()).collect();
            while let Some(layer) = layers.pop() {
                shares[layers.len() % cores].push(layer);
            }
            std::thread::scope(|scope| {
                for share in shares {
                    scope.spawn(|| share.into_iter().for_each(|(z, values)| work(z, values)));
                }
            });
        }
        Patch { first, size, values }
    }
}

/// The flat sides of a stone: which way each looks, and how far it is out. How
/// far a place is from its surface takes much longer to find out.
fn sides(collider: &Collider) -> Vec<Vec4> {
    let Some(hull) = collider.shape().as_convex_polyhedron() else { return Vec::new() };
    let (corners, points) = (hull.vertices_adj_to_face(), hull.points());
    hull.faces()
        .iter()
        .map(|side| {
            let on_it = points[corners[side.first_vertex_or_edge as usize] as usize];
            side.normal.extend(-side.normal.dot(on_it))
        })
        .collect()
}

/// How far a place is from this thing, or `far` if it is further than that.
fn distance(collider: &Collider, sides: &[Vec4], at: Vec3, far: f32) -> f32 {
    let at = collider.position().inverse_transform_point(at);
    if !sides.is_empty() {
        // No place is nearer than the furthest side says, and inside it is exact.
        let least = sides.iter().map(|side| side.dot(at.extend(1.0))).fold(f32::MIN, f32::max);
        if least >= far || least <= 0.0 {
            return least.clamp(-far, far);
        }
    }
    let shape: &dyn Shape = collider.shape();
    if let Some(mesh) = shape.as_trimesh() {
        let Some((near, (triangle, _))) =
            mesh.project_local_point_and_get_location_with_max_dist(at, false, far)
        else {
            return far;
        };
        // Not every scanned surface is closed. Only right behind it is inside.
        let away = at - near.point;
        let behind = mesh.triangle(triangle).normal().is_some_and(|normal| normal.dot(away) < 0.0);
        let far = away.length();
        return if behind && far < 0.06 { -far } else { far };
    }
    match shape.project_local_point_with_max_dist(at, false, far) {
        Some(near) if near.is_inside => -(at - near.point).length(),
        Some(near) => (at - near.point).length(),
        // Too far from its surface, on one side or the other.
        None if shape.contains_local_point(at) => -far,
        None => far,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{scene::Terrain, water::Basin};

    #[test]
    fn the_sides_of_a_stone_say_the_same_as_its_surface() {
        let corners: Vec<_> = (0..40)
            .map(|i| {
                let i = i as f32;
                Vec3::new((i * 2.4).sin(), (i * 1.7).cos(), (i * 0.9).sin()).normalize()
                    * Vec3::new(0.3, 0.2, 0.25)
            })
            .collect();
        let mut physics = Physics::new(30.0);
        physics.add_loose(&corners, Transform::from_xyz(0.2, 0.1, 0.0), 2.5).unwrap();
        physics.step(1e-4);
        let (_, stone) = physics.world.colliders.iter().next().unwrap();
        let sides = sides(stone);
        assert!(sides.len() > 10);
        for i in 0..4000 {
            let at = Vec3::new((i % 20) as f32, (i / 20 % 20) as f32, (i / 400) as f32 * 2.0) * 0.05 - 0.4;
            let [quick, slow] =
                [&sides[..], &[]].map(|sides| distance(stone, sides, at, 0.15).clamp(-0.15, 0.15));
            assert!((quick - slow).abs() < 2e-3, "{quick} at {at}, and {slow} from its surface");
        }
    }

    #[test]
    fn the_map_knows_how_far_things_are_and_follows_them() {
        let terrain = Terrain {
            size: [4.0, 2.0],
            round: false,
            height: 0.5,
            hills: vec![],
            streams: vec![],
            shelves: vec![],
            rough: 0.0,
            seed: 1,
        };
        let soil = Soil::new("ground", &terrain, Vec3::ZERO);
        let mut physics = Physics::new(30.0);
        physics.follow(&soil);
        physics.add_box(Transform::from_xyz(1.0, 0.9, 0.0), Vec3::splat(0.2));
        let half = 0.1;
        let corners: Vec<_> = (0..8)
            .map(|i| (Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2 & 1) as f32) * 2.0 - 1.0) * half)
            .collect();
        let stone = physics.add_loose(&corners, Transform::from_xyz(-1.0, 0.65, 0.0), 2.5).unwrap();
        physics.step(1e-4);
        let size = Vec3::new(3.98, 0.0, 1.98);
        let basin = Basin { middle: Vec3::ZERO, size, round: false, springs: &[], pump: None, gravity: 30.0 };
        let pool = Pool::new(&basin, Some(&soil), |_| None);
        let (mut map, image) = Relief::new(&pool, &physics, Some(&soil));
        let first = image.data.as_ref().unwrap().as_chunks::<2>().0;
        let mut values: Vec<_> = first.iter().map(|value| f16::from_le_bytes(*value).to_f32()).collect();
        let index = |map: &Relief, at: Vec3| {
            let at = ((at - map.low) / map.cell).round().as_uvec3();
            ((at.z * map.size.y + at.y) * map.size.x + at.x) as usize
        };
        for (at, wanted) in [
            (Vec3::new(1.0, 0.9, 0.0), -FAR * map.cell),
            (Vec3::new(1.0, 1.13, 0.0), 0.03),
            (Vec3::new(1.2, 0.9, 0.0), 0.0),
            (Vec3::new(-1.0, 0.76, 0.0), 0.01),
            (Vec3::new(0.0, 0.5, 0.0), 0.0),
            (Vec3::new(0.0, 0.47, 0.0), -0.03),
            (Vec3::new(0.0, 0.9, 0.0), FAR * map.cell),
        ] {
            let found = values[index(&map, at)];
            assert!((found - wanted).abs() < map.cell * 0.6, "{found} at {at}, not {wanted}");
        }
        assert!(map.changes(&physics, Some(&soil)).is_empty());
        physics.body_mut(stone).set_translation(Vec3::new(-0.5, 0.65, 0.0), true);
        physics.body_mut(stone).set_linvel(Vec3::ZERO, true);
        physics.step(1e-4);
        let mut pictures = 0;
        loop {
            let patches = map.changes(&physics, Some(&soil));
            let cells: u32 = patches.iter().map(|patch| patch.size.element_product()).sum();
            assert!(cells <= AT_ONCE, "{cells} distances for one picture");
            if patches.is_empty() {
                break;
            }
            pictures += 1;
            for patch in patches {
                for (i, value) in patch.values.iter().enumerate() {
                    let i = i as u32;
                    let own = UVec3::new(
                        i % patch.size.x,
                        i / patch.size.x % patch.size.y,
                        i / (patch.size.x * patch.size.y),
                    );
                    let at = patch.first + own;
                    values[((at.z * map.size.y + at.y) * map.size.x + at.x) as usize] = value.to_f32();
                }
            }
        }
        assert!(pictures > 1, "it all fitted into one picture, which tests nothing");
        let (_, fresh) = Relief::new(&pool, &physics, Some(&soil));
        let fresh = fresh.data.as_ref().unwrap().as_chunks::<2>().0;
        for (i, (kept, new)) in values.iter().zip(fresh).enumerate() {
            let new = f16::from_le_bytes(*new).to_f32();
            assert!((kept - new).abs() < 1e-3, "{kept} was kept at {i}, and {new} is right");
        }
        assert!(values[index(&map, Vec3::new(-0.5, 0.65, 0.0))] < 0.0, "the stone is not where it went");
        assert!(values[index(&map, Vec3::new(-1.0, 0.65, 0.0))] > 0.0, "it is still where it was");
    }
}
