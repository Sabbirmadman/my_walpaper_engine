//! Turns the shapes named in a scene file into meshes.

use std::f32::consts::{PI, TAU};

use bevy::{asset::RenderAssetUsages, mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology};

use crate::scene::{Plant, Shelf, Stream, Terrain, Tree};

/// Repeatable random numbers, so a scene always looks the same.
pub struct Random(u32);

impl Random {
    pub fn new(seed: u32) -> Self {
        Self(scramble(seed.wrapping_add(0x9e37_79b9)) | 1)
    }

    /// From 0 to 1.
    pub fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }

    pub fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit()
    }

    fn direction(&mut self) -> Vec3 {
        let y = self.between(-1.0, 1.0);
        let angle = self.between(0.0, TAU);
        let across = (1.0 - y * y).sqrt();
        Vec3::new(across * angle.cos(), y, across * angle.sin())
    }
}

fn scramble(value: u32) -> u32 {
    let state = value.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let word = ((state >> ((state >> 28) + 4)) ^ state).wrapping_mul(277_803_737);
    (word >> 22) ^ word
}

/// Smooth random bumps between -1 and 1.
fn noise(at: Vec3, seed: u32) -> f32 {
    let cell = at.floor();
    let f = at - cell;
    let f = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let corner = |x: i32, y: i32, z: i32| {
        let cell = cell.as_ivec3() + IVec3::new(x, y, z);
        let mixed = scramble(cell.x as u32 ^ scramble(cell.y as u32 ^ scramble(cell.z as u32 ^ seed)));
        mixed as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    let edge = |y, z| corner(0, y, z).lerp(corner(1, y, z), f.x);
    let side = |z| edge(0, z).lerp(edge(1, z), f.y);
    side(0).lerp(side(1), f.z)
}

fn layered_noise(at: Vec3, seed: u32) -> f32 {
    let mut total = 0.0;
    let mut strength = 0.5;
    let mut at = at;
    for octave in 0..4 {
        total += strength * noise(at, seed + octave);
        at *= 2.07;
        strength *= 0.5;
    }
    total
}

#[derive(Default)]
struct Builder {
    points: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<Vec2>,
    triangles: Vec<u32>,
}

impl Builder {
    fn point(&mut self, at: Vec3, normal: Vec3, uv: Vec2) -> u32 {
        self.points.push(at);
        self.normals.push(normal);
        self.uvs.push(uv);
        self.points.len() as u32 - 1
    }

    /// Corners go anticlockwise seen from the front.
    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.triangles.extend([a, b, c, a, c, d]);
    }

    fn flat_quad(&mut self, corners: [Vec3; 4]) {
        let normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]).normalize_or_zero();
        let uvs = [Vec2::new(0.0, 1.0), Vec2::ONE, Vec2::new(1.0, 0.0), Vec2::ZERO];
        let [a, b, c, d] = std::array::from_fn(|i| self.point(corners[i], normal, uvs[i]));
        self.quad(a, b, c, d);
    }

    fn block(&mut self, low: Vec3, high: Vec3) {
        let at = |x: bool, y: bool, z: bool| {
            Vec3::new(
                if x { high.x } else { low.x },
                if y { high.y } else { low.y },
                if z { high.z } else { low.z },
            )
        };
        let (o, i) = (false, true);
        self.flat_quad([at(o, o, i), at(i, o, i), at(i, i, i), at(o, i, i)]);
        self.flat_quad([at(i, o, o), at(o, o, o), at(o, i, o), at(i, i, o)]);
        self.flat_quad([at(i, o, i), at(i, o, o), at(i, i, o), at(i, i, i)]);
        self.flat_quad([at(o, o, o), at(o, o, i), at(o, i, i), at(o, i, o)]);
        self.flat_quad([at(o, i, i), at(i, i, i), at(i, i, o), at(o, i, o)]);
        self.flat_quad([at(o, o, o), at(i, o, o), at(i, o, i), at(o, o, i)]);
    }

    /// Smooths the normals of the points from `first` on.
    fn smooth_from(&mut self, first: usize, first_triangle: usize) {
        for normal in &mut self.normals[first..] {
            *normal = Vec3::ZERO;
        }
        for corners in self.triangles[first_triangle..].as_chunks::<3>().0 {
            let [a, b, c] = [corners[0], corners[1], corners[2]].map(|i| i as usize);
            let normal = (self.points[b] - self.points[a]).cross(self.points[c] - self.points[a]);
            for i in [a, b, c] {
                self.normals[i] += normal;
            }
        }
        for normal in &mut self.normals[first..] {
            *normal = normal.normalize_or(Vec3::Y);
        }
    }

    fn mesh(self) -> Mesh {
        // Kept, so that the checker can look at it.
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.points)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
            .with_inserted_indices(Indices::U32(self.triangles))
    }

    /// A round length through `path`, with a radius for each point.
    /// Its picture repeats every `grain` along it, and a whole number of times around.
    #[expect(clippy::too_many_arguments, reason = "a tube really has this many measurements")]
    fn tube(&mut self, path: &[Vec3], radii: &[f32], sides: u32, gnarl: f32, seed: u32, grain: f32) {
        let widest = radii.iter().copied().fold(0.0, f32::max);
        let around = (TAU * widest / grain).round().max(1.0);
        let (first, first_triangle) = (self.points.len(), self.triangles.len());
        let mut across = (path[1] - path[0]).any_orthogonal_vector().normalize_or(Vec3::X);
        let mut along = 0.0;
        for (i, (&at, &radius)) in path.iter().zip(radii).enumerate() {
            let direction =
                (path[(i + 1).min(path.len() - 1)] - path[i.saturating_sub(1)]).normalize_or(Vec3::Y);
            // Carry the same side along so the tube doesn't twist.
            across =
                across.reject_from_normalized(direction).normalize_or(direction.any_orthonormal_vector());
            let other = direction.cross(across);
            if i > 0 {
                along += at.distance(path[i - 1]);
            }
            for side in 0..=sides {
                let angle = side as f32 / sides as f32 * TAU;
                let out = across * angle.cos() + other * angle.sin();
                let lumps =
                    1.0 + gnarl * layered_noise((at + out * radius) * (0.7 / radii[0].max(0.01)), seed);
                let uv = Vec2::new(side as f32 / sides as f32 * around, along / grain);
                self.point(at + out * radius * lumps, out, uv);
            }
        }
        let ring = sides + 1;
        for i in 0..path.len() as u32 - 1 {
            for side in 0..sides {
                let a = first as u32 + i * ring + side;
                self.quad(a, a + 1, a + ring + 1, a + ring);
            }
        }
        // Close both ends.
        for (end, flip) in [(0, true), (path.len() - 1, false)] {
            let middle = self.point(path[end], Vec3::Y, Vec2::ZERO);
            for side in 0..sides {
                let a = first as u32 + end as u32 * ring + side;
                self.triangles.extend(if flip { [middle, a + 1, a] } else { [middle, a, a + 1] });
            }
        }
        if gnarl > 0.0 {
            self.smooth_from(first, first_triangle);
            // The first and last point of each ring are the same place.
            for i in 0..path.len() {
                let (a, b) = (first + i * ring as usize, first + (i + 1) * ring as usize - 1);
                let normal = (self.normals[a] + self.normals[b]).normalize_or(Vec3::Y);
                self.normals[a] = normal;
                self.normals[b] = normal;
            }
        }
    }

    #[expect(clippy::too_many_arguments, reason = "a leaf really has this many measurements")]
    /// One leaf from `base`, growing along `direction` with its face to `up`,
    /// bending over by `bend` radians.
    fn leaf(&mut self, base: Vec3, direction: Vec3, up: Vec3, length: f32, width: f32, bend: f32, stem: f32) {
        let rows = if length > 0.5 { 9 } else { 4 };
        let side = direction.cross(up).normalize_or(direction.any_orthonormal_vector());
        let up = side.cross(direction);
        let (mut at, mut previous) = (base, u32::MAX);
        for row in 0..=rows {
            let t = row as f32 / rows as f32;
            let turn = Quat::from_axis_angle(side, -bend * t);
            let (forward, face) = (turn * direction, turn * up);
            if row > 0 {
                at += forward * length / rows as f32;
            }
            // Bare stem first, then a leaf shape ending in a point.
            let along = ((t - stem) / (1.0 - stem).max(0.01)).clamp(0.0, 1.0);
            let half =
                width * 0.5 * (along.powf(0.65) * PI).sin().max(if t < stem + 0.01 { 0.08 } else { 0.0 });
            let fold = face * half * 0.35;
            let tilt = side * 0.35;
            let left = self.point(at - side * half + fold, (face + tilt).normalize(), Vec2::new(0.0, t));
            self.point(at, face, Vec2::new(0.5, t));
            self.point(at + side * half + fold, (face - tilt).normalize(), Vec2::new(1.0, t));
            if row > 0 {
                self.quad(previous, previous + 1, left + 1, left);
                self.quad(previous + 1, previous + 2, left + 2, left + 1);
            }
            previous = left;
        }
    }
}

/// Five sheets of an open box, and separately its corners and rim.
pub fn tank(size: Vec3, thickness: f32) -> [Mesh; 2] {
    let (half, t) = (Vec3::new(size.x / 2.0, size.y, size.z / 2.0), thickness);
    let mut sheets = Builder::default();
    sheets.block(Vec3::new(-half.x, -t, -half.z), Vec3::new(half.x, 0.0, half.z));
    for side in [-1.0, 1.0] {
        let (x, z) = (side * (half.x + t / 2.0), side * (half.z + t / 2.0));
        sheets.block(Vec3::new(x - t / 2.0, -t, -half.z), Vec3::new(x + t / 2.0, half.y, half.z));
        sheets.block(Vec3::new(-half.x - t, -t, z - t / 2.0), Vec3::new(half.x + t, half.y, z + t / 2.0));
    }

    let mut edges = Builder::default();
    let e = t * 0.22;
    for x in [-1.0, 1.0] {
        for z in [-1.0, 1.0] {
            let corner = Vec3::new(x * half.x, 0.0, z * (half.z + t / 2.0));
            edges
                .block(corner - Vec3::new(e, t, t / 2.0 - e), corner + Vec3::new(e, half.y - e, t / 2.0 - e));
        }
        let rim = |middle: Vec3, half: Vec3| (middle - half, middle + half);
        let (low, high) =
            rim(Vec3::new(x * (half.x + t / 2.0), half.y, 0.0), Vec3::new(t * 0.52, e, half.z + t));
        edges.block(low, high);
        let (low, high) = rim(Vec3::new(0.0, half.y, x * (half.z + t / 2.0)), Vec3::new(half.x, e, t * 0.52));
        edges.block(low, high);
    }
    [sheets.mesh(), edges.mesh()]
}

/// A solid frame around the base and the rim of a tank.
pub fn frame(size: Vec3, thickness: f32) -> Mesh {
    let mut builder = Builder::default();
    let half = Vec3::new(size.x / 2.0, size.y, size.z / 2.0);
    let (out, bar) = (thickness * 1.5, size.y * 0.035);
    for (low, high) in [(-thickness - 0.02, bar * 0.8), (half.y - bar * 0.7, half.y + bar * 0.5)] {
        let inner = Vec2::new(half.x, half.z);
        for side in [-1.0_f32, 1.0] {
            let (near, far) = ((side * inner.y), side * (inner.y + out));
            builder.block(
                Vec3::new(-inner.x - out, low, near.min(far)),
                Vec3::new(inner.x + out, high, near.max(far)),
            );
            let (near, far) = ((side * inner.x), side * (inner.x + out));
            builder.block(Vec3::new(near.min(far), low, -inner.y), Vec3::new(near.max(far), high, inner.y));
        }
    }
    builder.mesh()
}

/// A closed box or oval column standing on its base.
pub fn water(size: Vec3, round: bool) -> Mesh {
    let mut builder = Builder::default();
    let (x, z) = (size.x / 2.0, size.z / 2.0);
    if !round {
        builder.block(Vec3::new(-x, 0.0, -z), Vec3::new(x, size.y, z));
        return builder.mesh();
    }
    let sides = 96;
    let rim = |i: u32, y: f32| {
        let (sin, cos) = (i as f32 / sides as f32 * TAU).sin_cos();
        (Vec3::new(x * cos, y, z * sin), Vec3::new(cos / x, 0.0, sin / z).normalize())
    };
    for i in 0..sides {
        let corners = [(i + 1, 0.0), (i, 0.0), (i, size.y), (i + 1, size.y)].map(|(i, y)| rim(i, y));
        let [a, b, c, d] = corners.map(|(at, normal)| builder.point(at, normal, Vec2::ZERO));
        builder.quad(a, b, c, d);
        for (y, normal) in [(size.y, Vec3::Y), (0.0, Vec3::NEG_Y)] {
            let middle = builder.point(Vec3::Y * y, normal, Vec2::ZERO);
            let a = builder.point(rim(i, y).0, normal, Vec2::ZERO);
            let b = builder.point(rim(i + 1, y).0, normal, Vec2::ZERO);
            builder.triangles.extend(if y > 0.0 { [middle, b, a] } else { [middle, a, b] });
        }
    }
    builder.mesh()
}

pub fn lathe(outline: &[[f32; 2]], ribs: u32, rib_depth: f32) -> Mesh {
    let outline =
        rounded(&outline.iter().map(|&[r, y]| Vec3::new(r.max(0.0), y, 0.0)).collect::<Vec<_>>(), 5);
    let sides = if ribs > 0 { ribs * 8 } else { 96 };
    let mut builder = Builder::default();
    for (i, at) in outline.iter().enumerate() {
        for side in 0..=sides {
            let turn = side as f32 / sides as f32;
            let (sin, cos) = (turn * TAU).sin_cos();
            // Rounded ridges with sharp valleys between them.
            let rib = (turn * ribs as f32 * PI).sin().abs().sqrt();
            let radius = at.x * (1.0 - rib_depth * (1.0 - if ribs > 0 { rib } else { 1.0 }));
            let uv = Vec2::new(turn, i as f32 / (outline.len() - 1) as f32);
            builder.point(Vec3::new(radius * cos, at.y, radius * sin), Vec3::Y, uv);
        }
    }
    let ring = sides + 1;
    for i in 0..outline.len() as u32 - 1 {
        for side in 0..sides {
            let a = i * ring + side;
            builder.quad(a + 1, a, a + ring, a + ring + 1);
        }
    }
    builder.smooth_from(0, 0);
    for i in 0..outline.len() {
        let (a, b) = (i * ring as usize, (i + 1) * ring as usize - 1);
        let normal = (builder.normals[a] + builder.normals[b]).normalize_or(Vec3::Y);
        builder.normals[a] = normal;
        builder.normals[b] = normal;
    }
    builder.mesh()
}

/// A smooth curve through every point.
fn rounded(path: &[Vec3], steps: usize) -> Vec<Vec3> {
    let at = |i: isize| path[i.clamp(0, path.len() as isize - 1) as usize];
    let mut curve = Vec::with_capacity(path.len() * steps);
    for i in 0..path.len() as isize - 1 {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for step in 0..steps {
            let t = step as f32 / steps as f32;
            curve.push(
                0.5 * (2.0 * b
                    + (c - a) * t
                    + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t
                    + (3.0 * b - a - 3.0 * c + d) * t * t * t),
            );
        }
    }
    curve.push(at(path.len() as isize - 1));
    curve
}

pub fn tube(path: &[Vec3], radius: f32, end: f32, gnarl: f32, seed: u32, grain: f32) -> Mesh {
    let path = rounded(path, 14);
    let last = (path.len() - 1) as f32;
    let mut radii: Vec<f32> = (0..path.len()).map(|i| radius.lerp(end, i as f32 / last)).collect();
    let mut path = path;
    // Rounded ends rather than sawn-off ones.
    for _ in 0..2 {
        let (tip, size) = (path[path.len() - 1], radii[radii.len() - 1]);
        let forward = (tip - path[path.len() - 2]).normalize_or(Vec3::Y);
        for step in 1..=6 {
            let (out, across) = (step as f32 / 6.0 * PI / 2.0).sin_cos();
            path.push(tip + forward * size * out);
            radii.push(size * across.max(0.01));
        }
        path.reverse();
        radii.reverse();
    }
    let mut builder = Builder::default();
    builder.tube(&path, &radii, 28, gnarl, seed, grain);
    builder.mesh()
}

pub fn rock(size: Vec3, smooth: f32, seed: u32, detail: u32) -> Mesh {
    let mut random = Random::new(seed);
    // Cutting a ball with random flat faces gives a natural broken shape.
    let cuts: Vec<(Vec3, f32)> = (0..14).map(|_| (random.direction(), random.between(0.62, 0.95))).collect();
    let ball = Sphere::new(1.0).mesh().ico(detail).expect("the detail is within limits");
    let mut builder = Builder::default();
    let points =
        ball.attribute(Mesh::ATTRIBUTE_POSITION).and_then(|points| points.as_float3()).unwrap_or_default();
    for &point in points {
        let out = Vec3::from(point).normalize();
        let mut reach: f32 = 1.0;
        for &(face, distance) in &cuts {
            let toward = out.dot(face);
            if toward > 0.05 {
                reach = reach.min(distance / toward);
            }
        }
        let reach = reach.lerp(0.9, smooth.clamp(0.0, 1.0) * 0.8);
        let bumps = layered_noise(out * 1.8, seed) * 0.28
            + layered_noise(out * 6.0, seed + 9) * 0.05 * (1.0 - smooth);
        let at = out * (reach + bumps) * size / 2.0;
        builder.point(at, out, Vec2::new(out.x.atan2(out.z) / TAU + 0.5, out.y * 0.5 + 0.5));
    }
    builder.triangles = ball.indices().map(|all| all.iter().map(|i| i as u32).collect()).unwrap_or_default();
    builder.smooth_from(0, 0);
    builder.mesh()
}

/// Height of the ground above its base, at a distance from its middle.
pub fn ground_height(terrain: &Terrain, x: f32, z: f32) -> f32 {
    let mut height = ground_without_streams(terrain, x, z);
    for stream in &terrain.streams {
        let Some((away, bed)) = stream_near(terrain, stream, x, z) else { continue };
        let half = stream.width.max(0.01) / 2.0;
        // A flat bed with banks as wide again as half of it.
        let part = ((1.5 * half - away) / half).clamp(0.0, 1.0);
        let part = part * part * (3.0 - 2.0 * part);
        height = height.min(height + (bed - height) * part);
    }
    height.max(0.02)
}

/// Whether a stream runs here, so that nothing should grow.
pub fn in_stream(terrain: &Terrain, x: f32, z: f32) -> bool {
    terrain
        .streams
        .iter()
        .any(|stream| stream_near(terrain, stream, x, z).is_some_and(|(away, _)| away < stream.width * 0.6))
}

/// How far the middle of a stream is, if it is near, and the height of its bed.
fn stream_near(terrain: &Terrain, stream: &Stream, x: f32, z: f32) -> Option<(f32, f32)> {
    let at = Vec2::new(x, z);
    let reach = stream.width * 0.75;
    let points = || stream.path.iter().map(|&point| Vec2::from(point));
    let low = points().fold(Vec2::INFINITY, Vec2::min) - reach;
    let high = points().fold(Vec2::NEG_INFINITY, Vec2::max) + reach;
    if at.cmplt(low).any() || at.cmpgt(high).any() {
        return None;
    }
    let mut nearest = (f32::MAX, 0.0);
    let mut above = f32::MAX;
    for (from, to) in points().zip(points().skip(1)) {
        let line = to - from;
        let steps = (line.length() / 0.12).ceil().max(1.0) as u32;
        for i in 0..steps {
            let (a, b) =
                (from + line * (i as f32 / steps as f32), from + line * ((i + 1) as f32 / steps as f32));
            // Water can't climb, so the bed never does.
            let start = above.min(ground_without_streams(terrain, a.x, a.y) - stream.depth);
            let end = start.min(ground_without_streams(terrain, b.x, b.y) - stream.depth);
            above = start;
            let part = ((at - a).dot(b - a) / (b - a).length_squared().max(1e-6)).clamp(0.0, 1.0);
            let away = at.distance(a.lerp(b, part));
            if away < nearest.0 {
                nearest = (away, start + (end - start) * part);
            }
        }
    }
    (nearest.0 < reach).then_some(nearest)
}

fn ground_without_streams(terrain: &Terrain, x: f32, z: f32) -> f32 {
    let mut height = terrain.height;
    for hill in &terrain.hills {
        let away = Vec2::new(x - hill.at[0], z - hill.at[1]).length() / hill.radius.max(0.01);
        let near = (1.0 - away * away).max(0.0);
        height += hill.height * near * near * (3.0 - 2.0 * near);
    }
    height += terrain.rough * layered_noise(Vec3::new(x, 0.0, z) * 1.6, terrain.seed);
    for shelf in &terrain.shelves {
        height = on_shelf(shelf, x, z, height, terrain.seed);
    }
    height
}

/// The ground where a shelf stands on it. Its edge is broken, not straight.
fn on_shelf(shelf: &Shelf, x: f32, z: f32, height: f32, seed: u32) -> f32 {
    const EDGE: f32 = 0.09;
    let half = Vec2::from(shelf.size) / 2.0;
    let from = Vec2::new(x - shelf.at[0], z - shelf.at[1]);
    let from = Vec2::from_angle(shelf.turn.to_radians()).rotate(from);
    let out = from.abs() - half;
    let away = out.max(Vec2::ZERO).length() + out.max_element().min(0.0);
    if away > EDGE * 2.0 {
        return height;
    }
    let broken = away + 0.16 * layered_noise(Vec3::new(x, shelf.height, z) * 3.1, seed);
    let part = (0.5 - broken / EDGE).clamp(0.0, 1.0);
    let top = shelf.height + 0.05 * layered_noise(Vec3::new(x, 9.0, z) * 2.3, seed);
    height.max(height + (top - height) * part * part * (3.0 - 2.0 * part))
}

pub fn terrain(terrain: &Terrain) -> Mesh {
    let cells = 192u32;
    let (half_x, half_z) = (terrain.size[0] / 2.0, terrain.size[1] / 2.0);
    let place = |i: u32, j: u32| {
        let (u, v) = (i as f32 / cells as f32 * 2.0 - 1.0, j as f32 / cells as f32 * 2.0 - 1.0);
        let (u, v) = if terrain.round {
            (u * (1.0 - v * v / 2.0).sqrt(), v * (1.0 - u * u / 2.0).sqrt())
        } else {
            (u, v)
        };
        let (x, z) = (u * half_x, v * half_z);
        Vec3::new(x, ground_height(terrain, x, z), z)
    };
    let mut builder = Builder::default();
    for j in 0..=cells {
        for i in 0..=cells {
            let at = place(i, j);
            builder.point(at, Vec3::Y, Vec2::new(at.x, at.z));
        }
    }
    let ring = cells + 1;
    for j in 0..cells {
        for i in 0..cells {
            let a = j * ring + i;
            builder.quad(a, a + ring, a + ring + 1, a + 1);
        }
    }
    builder.smooth_from(0, 0);
    // The cut sides, going once around the edge.
    let around: Vec<Vec3> = (0..cells)
        .map(|i| place(i, cells))
        .chain((0..cells).map(|j| place(cells, cells - j)))
        .chain((0..cells).map(|i| place(cells - i, 0)))
        .chain((0..cells).map(|j| place(0, j)))
        .collect();
    for (i, &a) in around.iter().enumerate() {
        let b = around[(i + 1) % around.len()];
        builder.flat_quad([a.with_y(0.0), b.with_y(0.0), b, a]);
    }
    builder.mesh()
}

/// The wood, and separately the leaves. `ground` moves a point beside the tree
/// down to the ground, for the roots to follow.
pub fn tree(tree: &Tree, grain: f32, ground: Option<impl Fn(Vec3) -> Vec3>) -> [Mesh; 2] {
    let mut parts = [Builder::default(), Builder::default()];
    let mut random = Random::new(tree.seed);
    let trunk =
        Branch { from: Vec3::ZERO, direction: Vec3::Y, length: tree.height, radius: tree.radius, level: 0 };
    grow(tree, trunk, &mut random, &mut parts, grain);
    if let Some(ground) = ground {
        roots(tree, &mut random, &mut parts[0], grain, ground);
    }
    parts.map(Builder::mesh)
}

/// Roots that leave the trunk like buttresses, then run over the ground and
/// sink into it.
fn roots(tree: &Tree, random: &mut Random, wood: &mut Builder, grain: f32, ground: impl Fn(Vec3) -> Vec3) {
    let thick = tree.radius;
    for i in 0..tree.roots {
        let mut around = (i as f32 + random.between(-0.3, 0.3)) / tree.roots as f32 * TAU;
        let reach = random.between(4.5, 8.5) * thick;
        let way = |around: f32| Vec3::new(around.cos(), 0.0, around.sin());
        let mut path = vec![way(around) * thick * 0.3 + Vec3::Y * thick * 2.6];
        path.push(way(around) * thick * 1.0 + Vec3::Y * thick * 1.2);
        for step in 1..=5 {
            let t = step as f32 / 5.0;
            around += random.between(-0.22, 0.22) * tree.crooked.max(0.2) * 2.0;
            let at = ground(way(around) * thick.lerp(reach, t) * 1.5_f32.min(1.0 + t));
            path.push(at + Vec3::Y * thick * (0.3 - 0.75 * t * t));
        }
        let path = rounded(&path, 5);
        let last = (path.len() - 1) as f32;
        let radii: Vec<f32> = (0..path.len())
            .map(|i| {
                let t = i as f32 / last;
                // It swells out of the trunk rather than starting beside it.
                let swell = (t / 0.22).min(1.0);
                thick * (0.62 * (1.0 - t).powf(0.8) + 0.07) * (0.2 + 0.8 * swell * (2.0 - swell))
            })
            .collect();
        wood.tube(&path, &radii, 14, 0.3, tree.seed + i, grain);
    }
}

struct Branch {
    from: Vec3,
    direction: Vec3,
    length: f32,
    radius: f32,
    level: u32,
}

fn grow(tree: &Tree, branch: Branch, random: &mut Random, parts: &mut [Builder; 2], grain: f32) {
    let last = branch.level == tree.levels;
    let steps = [22, 12, 8, 6, 5][branch.level as usize];
    let (mut at, mut direction) = (branch.from, branch.direction);
    let mut path = vec![at];
    let mut radii = Vec::new();
    for step in 0..steps {
        let t = step as f32 / steps as f32;
        // Wider where the trunk meets the ground.
        let flare = if branch.level == 0 { 0.9 * (1.0 - t * 5.0).max(0.0).powi(2) } else { 0.0 };
        radii.push(branch.radius * (1.0 - 0.72 * t + flare));
        let bend =
            random.direction() * tree.crooked * 0.42 + Vec3::NEG_Y * tree.droop * 0.22 * branch.level as f32;
        direction = (direction + bend).normalize_or(Vec3::Y);
        at += direction * branch.length / steps as f32;
        path.push(at);
    }
    radii.push(branch.radius * 0.22);
    let sides = [28, 14, 8, 6, 5][branch.level as usize];
    let gnarl = if branch.level < 2 { 0.35 * tree.crooked + 0.1 } else { 0.0 };
    parts[0].tube(&path, &radii, sides, gnarl, tree.seed, grain);

    let along = |t: f32| {
        let step = (t * steps as f32).min(steps as f32 - 0.001);
        let i = step as usize;
        (path[i].lerp(path[i + 1], step.fract()), (path[i + 1] - path[i]).normalize_or(Vec3::Y), radii[i])
    };
    if last {
        for i in 0..tree.leaves {
            let t = 0.15 + 0.85 * (i as f32 + random.unit()) / tree.leaves as f32;
            let (at, direction, _) = along(t);
            let out = random.direction().reject_from_normalized(direction).normalize_or(Vec3::X);
            let grows = (direction * 0.5 + out + Vec3::Y * 0.15).normalize_or(Vec3::Y);
            let size = random.between(0.7, 1.2);
            let up = (Vec3::Y + random.direction() * 0.5).normalize_or(Vec3::Y);
            let bend = random.between(0.2, 0.9);
            parts[1].leaf(at, grows, up, tree.leaf[0] * size, tree.leaf[1] * size, bend, 0.08);
        }
        return;
    }
    let turn = random.between(0.0, TAU);
    for i in 0..tree.branches {
        let low = if branch.level == 0 { 0.42 } else { 0.25 };
        let t = low + (0.98 - low) * (i as f32 + random.unit() * 0.8) / tree.branches as f32;
        let (from, direction, radius) = along(t);
        // Successive branches turn by the golden angle, as real ones tend to.
        let around = turn + i as f32 * 2.4 + random.between(-0.4, 0.4);
        let side = Quat::from_axis_angle(direction, around) * direction.any_orthonormal_vector();
        let lean = (tree.spread * random.between(0.75, 1.25)).to_radians();
        let next = Branch {
            from,
            direction: (direction * lean.cos() + side * lean.sin()).normalize_or(Vec3::Y),
            length: branch.length * random.between(0.42, 0.62) * (1.15 - 0.45 * t),
            radius: radius * random.between(0.5, 0.68),
            level: branch.level + 1,
        };
        grow(tree, next, random, parts, grain);
    }
}

pub fn plant(plant: &Plant) -> Mesh {
    let mut builder = Builder::default();
    let mut random = Random::new(plant.seed);
    for i in 0..plant.leaves {
        let outward = ((i as f32 + 0.5) / plant.leaves as f32).sqrt();
        let around = i as f32 * 2.4 + random.between(-0.3, 0.3);
        let away = Vec3::new(around.cos(), 0.0, around.sin());
        let lean = (plant.spread * outward * random.between(0.7, 1.2)).to_radians();
        let direction = (Vec3::Y * lean.cos() + away * lean.sin()).normalize();
        // Leaves face the light, so the upper side is away from the lean.
        let up = (Vec3::Y * lean.sin() - away * lean.cos()).normalize();
        let base = away * plant.width * 0.25 * outward;
        let length = plant.length * random.between(0.65, 1.0);
        let bend = plant.bend * random.between(0.6, 1.3);
        if plant.leaflets == 0 {
            builder.leaf(base, direction, up, length, plant.width, bend, plant.stem.clamp(0.0, 0.95));
            continue;
        }
        let side = direction.cross(up);
        let mut at = base;
        let mut path = vec![at];
        for leaflet in 0..plant.leaflets {
            let t = (leaflet as f32 + 1.0) / plant.leaflets as f32;
            let turn = Quat::from_axis_angle(side, -bend * t);
            let (forward, face) = (turn * direction, turn * up);
            at += forward * length / plant.leaflets as f32;
            path.push(at);
            if t < plant.stem {
                continue;
            }
            let along = (t - plant.stem) / (1.0 - plant.stem).max(0.01);
            let reach = plant.width * 0.5 * ((along * 0.88 + 0.12).powf(0.7) * PI).sin().max(0.12);
            let thick = (length / plant.leaflets as f32 * 1.25).min(reach);
            for way in [-1.0, 1.0] {
                let grows = (side * way + forward * 0.45 + face * 0.1).normalize();
                builder.leaf(at, grows, face, reach, thick, random.between(0.2, 0.6), 0.0);
            }
        }
        let thick = plant.width * 0.018;
        let radii: Vec<f32> =
            (0..path.len()).map(|i| thick * (1.0 - 0.8 * i as f32 / path.len() as f32)).collect();
        builder.tube(&path, &radii, 5, 0.0, 0, 1.0);
    }
    builder.mesh()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Hill;

    fn check(name: &str, mesh: &Mesh) {
        let points = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
        let normals = mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap().as_float3().unwrap();
        assert!(!points.is_empty(), "{name} is empty");
        assert!(points.iter().flatten().all(|n| n.is_finite()), "{name} has a broken point");
        assert!(
            normals.iter().all(|&n| (Vec3::from(n).length() - 1.0).abs() < 0.01),
            "{name} has a broken normal"
        );
        assert!(mesh.indices().unwrap().iter().all(|i| i < points.len()), "{name} has a broken triangle");
    }

    /// Volume is only positive when the triangles face outwards.
    fn volume(mesh: &Mesh) -> f32 {
        let points = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
        let corners: Vec<Vec3> = mesh.indices().unwrap().iter().map(|i| points[i].into()).collect();
        corners.as_chunks::<3>().0.iter().map(|c| c[0].dot(c[1].cross(c[2])) / 6.0).sum()
    }

    fn ground(round: bool) -> Terrain {
        let hills = vec![Hill { at: [1.0, 0.0], radius: 1.0, height: 0.5 }];
        Terrain {
            size: [4.0, 3.0],
            round,
            height: 1.0,
            hills,
            streams: vec![],
            shelves: vec![],
            rough: 0.1,
            seed: 3,
        }
    }

    #[test]
    fn solid_shapes_are_sound_and_face_outwards() {
        let path = [Vec3::ZERO, Vec3::new(1.0, 1.0, 0.0), Vec3::new(2.0, 1.0, 1.0)];
        let [sheets, edges] = tank(Vec3::new(4.0, 2.0, 2.0), 0.1);
        for (name, mesh) in [
            ("tank", sheets),
            ("tank edges", edges),
            ("water", water(Vec3::ONE, false)),
            ("round water", water(Vec3::ONE, true)),
            ("lathe", lathe(&[[0.0, 0.0], [1.0, 0.5], [0.0, 1.0]], 0, 0.0)),
            ("ribbed lathe", lathe(&[[0.0, 0.0], [1.0, 0.5], [0.0, 1.0]], 12, 0.3)),
            ("tube", tube(&path, 0.2, 0.1, 0.5, 1, 0.5)),
            ("rock", rock(Vec3::ONE, 0.2, 7, 12)),
        ] {
            check(name, &mesh);
            assert!(volume(&mesh) > 0.0, "{name} is inside out");
        }
        // The ground has no underside, so measure it from its base.
        for round in [false, true] {
            let mesh = terrain(&ground(round));
            check("terrain", &mesh);
            assert!(volume(&mesh) > 0.0, "the terrain is inside out");
        }
    }

    #[test]
    fn plants_are_sound() {
        let mut fern = Plant {
            leaves: 9,
            length: 1.0,
            width: 0.3,
            spread: 60.0,
            bend: 1.0,
            stem: 0.2,
            leaflets: 20,
            seed: 1,
        };
        check("fern", &plant(&fern));
        fern.leaflets = 0;
        check("grass", &plant(&fern));
        let oak = Tree {
            height: 3.0,
            radius: 0.2,
            levels: 2,
            branches: 4,
            spread: 50.0,
            crooked: 0.6,
            droop: 0.2,
            leaves: 12,
            leaf: [0.2, 0.1],
            leaf_material: None,
            roots: 5,
            seed: 5,
        };
        for (name, mesh) in
            ["wood", "leaves"].into_iter().zip(tree(&oak, 0.5, Some(|at: Vec3| at.with_y(0.0))))
        {
            check(name, &mesh);
        }
    }

    #[test]
    fn hills_rise_from_flat_ground() {
        let mut terrain = ground(false);
        terrain.rough = 0.0;
        assert_eq!(ground_height(&terrain, -1.5, 0.0), 1.0);
        assert_eq!(ground_height(&terrain, 1.0, 0.0), 1.5);
    }
}
