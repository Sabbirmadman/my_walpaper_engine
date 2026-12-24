//! The ground as a real volume: it can be dug into from any side, tunnels run
//! through it, and what is dug out can be piled up again.
//!
//! It is a grid of distances to the nearest surface, below zero inside the
//! soil. The surface is drawn in chunks, and only chunks that change are made
//! again.

use bevy::{
    asset::RenderAssetUsages, mesh::Indices, platform::collections::HashSet, prelude::*,
    render::render_resource::PrimitiveTopology,
};

use crate::{scene::Terrain, shapes};

/// Cells along each side of a chunk.
const CHUNK: usize = 24;
/// Distances beyond this many cells don't matter.
const FAR: f32 = 3.0;

#[derive(Resource, Clone)]
pub struct Soil {
    pub name: String,
    /// The first sample, in the world.
    low: Vec3,
    pub cell: f32,
    /// Samples along each axis.
    size: UVec3,
    field: Vec<f32>,
    /// Height of the open ground in each column. Narrow holes don't count.
    top: Vec<f32>,
    /// 1 where a stream runs, which washes the soil off the stone.
    beds: Vec<f32>,
    round: bool,
    middle: Vec3,
    half: Vec2,
    changed: HashSet<UVec3>,
    /// Goes up with every change to the open ground.
    pub version: u32,
}

impl Soil {
    pub fn new(name: &str, terrain: &Terrain, at: Vec3) -> Self {
        Self::with(name, terrain, at, None)
    }

    /// All its numbers, to keep them.
    pub fn numbers(&self) -> Vec<f32> {
        [&*self.field, &self.top, &self.beds].concat()
    }

    /// The same ground again, from the numbers that were kept, if they fit.
    pub fn with(name: &str, terrain: &Terrain, at: Vec3, numbers: Option<Vec<f32>>) -> Self {
        let highest = terrain.height
            + terrain.rough
            + terrain.hills.iter().map(|hill| hill.height.max(0.0)).sum::<f32>();
        let highest = terrain.shelves.iter().map(|shelf| shelf.height + 0.05).fold(highest, f32::max);
        let wide = terrain.size[0].max(terrain.size[1]);
        let cell = (wide / 224.0).max(0.01);
        let extent = Vec3::new(terrain.size[0], highest + cell * 12.0, terrain.size[1]);
        let size = (extent / cell).ceil().as_uvec3() + 4;
        let low = at - Vec3::new(extent.x / 2.0, 0.0, extent.z / 2.0) - 1.5 * cell;
        let columns = (size.x * size.z) as usize;
        let mut soil = Self {
            name: name.into(),
            low,
            cell,
            size,
            field: vec![0.0; columns * size.y as usize],
            top: vec![0.0; columns],
            beds: vec![0.0; columns],
            round: terrain.round,
            middle: at,
            half: Vec2::from(terrain.size) / 2.0,
            changed: HashSet::default(),
            version: 1,
        };
        if let Some(numbers) = numbers.filter(|all| all.len() == soil.field.len() + 2 * columns) {
            let (field, rest) = numbers.split_at(soil.field.len());
            let (top, beds) = rest.split_at(columns);
            (soil.field, soil.top, soil.beds) = (field.to_vec(), top.to_vec(), beds.to_vec());
            soil.changed.extend(soil.chunks());
            return soil;
        }
        let slice = |soil: &Self, z: u32| {
            let (mut field, mut tops) = (vec![0.0; (size.x * size.y) as usize], Vec::new());
            for x in 0..size.x {
                let place = soil.place(UVec3::new(x, 0, z)) - at;
                let near = place.xz().clamp(-soil.half, soil.half);
                let height = |x: f32, z: f32| shapes::ground_height(terrain, x, z);
                let here = height(near.x, near.y);
                let slope = Vec2::new(
                    height(near.x + cell, near.y) - height(near.x - cell, near.y),
                    height(near.x, near.y + cell) - height(near.x, near.y - cell),
                ) / (2.0 * cell);
                let steep = (1.0 + slope.length_squared()).sqrt();
                tops.push((at.y + here, if shapes::in_stream(terrain, near.x, near.y) { 1.0 } else { 0.0 }));
                for y in 0..size.y {
                    let sample = UVec3::new(x, y, z);
                    let above = (soil.place(sample).y - at.y - here) / steep;
                    field[(y * size.x + x) as usize] =
                        above.max(soil.outside(sample)).clamp(-FAR * cell, FAR * cell);
                }
            }
            (field, tops)
        };
        // Every processor works out its own share of the slices.
        let workers = std::thread::available_parallelism().map_or(4, |all| all.get()) as u32;
        let share = size.z.div_ceil(workers).max(1);
        let slices: Vec<_> = std::thread::scope(|scope| {
            let (soil, slice) = (&soil, &slice);
            let work = |first: u32| {
                scope.spawn(move || {
                    (first..(first + share).min(size.z)).map(|z| slice(soil, z)).collect::<Vec<_>>()
                })
            };
            let working: Vec<_> = (0..size.z).step_by(share as usize).map(work).collect();
            // One that failed says so here, too.
            working
                .into_iter()
                .flat_map(|one| one.join().unwrap_or_else(|why| std::panic::resume_unwind(why)))
                .collect()
        });
        soil.field.clear();
        for (column, (field, tops)) in slices.into_iter().enumerate() {
            soil.field.extend(field);
            for (x, (top, bed)) in tops.into_iter().enumerate() {
                soil.top[column * size.x as usize + x] = top;
                soil.beds[column * size.x as usize + x] = bed;
            }
        }
        for chunk in soil.chunks() {
            soil.changed.insert(chunk);
        }
        soil
    }

    /// How far a sample is outside the walls that hold the soil.
    fn outside(&self, sample: UVec3) -> f32 {
        let at = self.place(sample) - self.middle;
        let side = if self.round {
            ((at.xz() / self.half).length() - 1.0) * self.half.min_element()
        } else {
            (at.xz().abs() - self.half).max_element()
        };
        side.max(-at.y)
    }

    fn chunks(&self) -> Vec<UVec3> {
        let count = (self.size - 1).map(|cells| cells.div_ceil(CHUNK as u32));
        let mut all = Vec::new();
        for z in 0..count.z {
            for y in 0..count.y {
                all.extend((0..count.x).map(|x| UVec3::new(x, y, z)));
            }
        }
        all
    }

    fn column(&self, x: u32, z: u32) -> usize {
        (z * self.size.x + x) as usize
    }

    pub fn index(&self, sample: UVec3) -> usize {
        ((sample.z * self.size.y + sample.y) * self.size.x + sample.x) as usize
    }

    pub fn sample(&self, index: usize) -> UVec3 {
        let (i, x, y) = (index as u32, self.size.x, self.size.y);
        UVec3::new(i % x, i / x % y, i / (x * y))
    }

    pub fn place(&self, sample: UVec3) -> Vec3 {
        self.low + sample.as_vec3() * self.cell
    }

    pub fn size(&self) -> UVec3 {
        self.size
    }

    pub fn low(&self) -> Vec3 {
        self.low
    }

    /// The middle of its foot, how wide it is, and whether it is round.
    pub fn room(&self) -> (Vec3, Vec3, bool) {
        (self.middle, Vec3::new(self.half.x, 0.0, self.half.y) * 2.0, self.round)
    }

    /// Whether the soil and its walls leave this sample open.
    pub fn open(&self, sample: UVec3) -> bool {
        self.field[self.index(sample)] > 0.0
    }

    pub fn within(&self, sample: UVec3) -> bool {
        self.outside(sample) < 0.0
    }

    fn blend(&self, at: Vec3, value: impl Fn(UVec3) -> f32) -> f32 {
        let at = ((at - self.low) / self.cell).clamp(Vec3::ZERO, (self.size - 2).as_vec3() + 0.999);
        let (corner, part) = (at.floor().as_uvec3(), at.fract());
        let mut sum = 0.0;
        for i in 0..8 {
            let step = UVec3::new(i & 1, i >> 1 & 1, i >> 2 & 1);
            let share = Vec3::select(step.cmpeq(UVec3::ONE), part, Vec3::ONE - part);
            sum += value(corner + step) * share.element_product();
        }
        sum
    }

    /// How far from a surface the distance is still right.
    pub fn knows(&self) -> f32 {
        FAR * self.cell
    }

    /// Distance to the nearest surface, below zero inside the soil.
    pub fn distance(&self, at: Vec3) -> f32 {
        self.blend(at, |sample| self.field[self.index(sample)])
    }

    /// The way out of the soil.
    pub fn outward(&self, at: Vec3) -> Vec3 {
        let step = self.cell * 0.6;
        let along = |axis: Vec3| self.distance(at + axis * step) - self.distance(at - axis * step);
        Vec3::new(along(Vec3::X), along(Vec3::Y), along(Vec3::Z)).normalize_or(Vec3::Y)
    }

    /// Height of the open ground, as if narrow holes weren't there.
    pub fn height(&self, x: f32, z: f32) -> f32 {
        let at = ((Vec2::new(x, z) - self.low.xz()) / self.cell)
            .clamp(Vec2::ZERO, (self.size.xz() - 2).as_vec2() + 0.999);
        let (corner, part) = (at.floor().as_uvec2(), at.fract());
        let top = |x, z| self.top[self.column(corner.x + x, corner.y + z)];
        let near = top(0, 0).lerp(top(1, 0), part.x);
        near.lerp(top(0, 1).lerp(top(1, 1), part.x), part.y)
    }

    /// Whether a stream runs here.
    pub fn is_bed(&self, x: f32, z: f32) -> bool {
        let at = ((Vec2::new(x, z) - self.low.xz()) / self.cell).round();
        let at = at.clamp(Vec2::ZERO, (self.size.xz() - 1).as_vec2()).as_uvec2();
        self.beds[self.column(at.x, at.y)] > 0.5
    }

    pub fn column_top(&self, x: u32, z: u32) -> f32 {
        self.top[self.column(x, z)]
    }

    /// Takes away a ball of soil. `narrow` holes leave the open ground as it
    /// was, so that water and animals go on over them. Returns the samples that
    /// were opened.
    pub fn dig(&mut self, at: Vec3, radius: f32, narrow: bool) -> Vec<usize> {
        let mut opened = Vec::new();
        self.reach(at, radius, |soil, sample, away| {
            let i = soil.index(sample);
            if radius - away > soil.field[i] {
                if soil.field[i] <= 0.0 && away < radius {
                    opened.push(i);
                }
                soil.field[i] = (radius - away).min(FAR * soil.cell);
            }
        });
        if !narrow {
            self.settle(at, radius);
        }
        opened
    }

    /// Adds a low heap of soil.
    pub fn pile(&mut self, at: Vec3, radius: f32) {
        self.reach(at, radius, |soil, sample, away| {
            let i = soil.index(sample);
            let heap = (away - radius).max(soil.outside(sample));
            // A soft join, as loose soil makes.
            let join = soil.cell * 1.5;
            let part = (0.5 + 0.5 * (soil.field[i] - heap) / join).clamp(0.0, 1.0);
            let joined = soil.field[i].lerp(heap, part) - join * part * (1.0 - part);
            soil.field[i] = joined.max(soil.outside(sample)).clamp(-FAR * soil.cell, FAR * soil.cell);
        });
        self.settle(at, radius);
    }

    fn reach(&mut self, at: Vec3, radius: f32, mut change: impl FnMut(&mut Self, UVec3, f32)) {
        let room = radius + FAR * self.cell;
        let first = ((at - room - self.low) / self.cell).floor().max(Vec3::ZERO).as_uvec3();
        let last = ((at + room - self.low) / self.cell).ceil().max(Vec3::ZERO).as_uvec3().min(self.size - 1);
        for z in first.z..=last.z {
            for y in first.y..=last.y {
                for x in first.x..=last.x {
                    let sample = UVec3::new(x, y, z);
                    let away = self.place(sample).distance(at);
                    change(self, sample, away);
                }
            }
        }
        // A sample is also part of the cells before it, and gives its
        // neighbours their slope.
        let (first, last) = (first.saturating_sub(UVec3::splat(2)), last + 1);
        let chunk = |sample: UVec3| (sample / CHUNK as u32).min((self.size - 2) / CHUNK as u32);
        let (first, last) = (chunk(first), chunk(last));
        for z in first.z..=last.z {
            for y in first.y..=last.y {
                for x in first.x..=last.x {
                    self.changed.insert(UVec3::new(x, y, z));
                }
            }
        }
    }

    /// Finds the open ground again after a change.
    fn settle(&mut self, at: Vec3, radius: f32) {
        let room = radius + FAR * self.cell;
        let flat = |v: Vec3| ((v - self.low) / self.cell).max(Vec3::ZERO).as_uvec3().min(self.size - 1);
        let (first, last) = (flat(at - room), flat(at + room));
        for z in first.z..=last.z {
            for x in first.x..=last.x {
                let value = |y: u32| self.field[self.index(UVec3::new(x, y, z))];
                let found = (0..self.size.y - 1).rev().find(|&y| value(y) <= 0.0 && value(y + 1) > 0.0);
                if let Some(y) = found {
                    let part = value(y) / (value(y) - value(y + 1));
                    let column = self.column(x, z);
                    self.top[column] = self.low.y + (y as f32 + part) * self.cell;
                }
            }
        }
        self.version += 1;
    }

    /// The first place where a line meets the soil.
    pub fn hit(&self, from: Vec3, way: Vec3, reach: f32) -> Option<Vec3> {
        let mut gone = 0.0;
        while gone < reach {
            let at = from + way * gone;
            let near = (at - self.low) / self.cell;
            let inside = near.cmpge(Vec3::ZERO).all() && near.cmple((self.size - 1).as_vec3()).all();
            if inside && self.distance(at) <= 0.0 {
                return Some(at);
            }
            gone += self.cell * 0.4;
        }
        None
    }

    pub fn has_changes(&self) -> bool {
        !self.changed.is_empty()
    }

    /// Meshes for the chunks that changed since the last call. An empty one has
    /// no surface any more.
    pub fn changes(&mut self) -> Vec<(UVec3, Option<Mesh>)> {
        std::mem::take(&mut self.changed).into_iter().map(|chunk| (chunk, self.mesh(chunk))).collect()
    }

    /// The grid rounds corners off. Next to the walls that would leave a gap, so
    /// there the surface goes right up to them.
    fn against_wall(&self, at: Vec3) -> Vec3 {
        if self.round {
            return at;
        }
        let from = at.xz() - self.middle.xz();
        let snap = |from: f32, half: f32| {
            if half - from.abs() < 0.75 * self.cell { half.copysign(from) } else { from }
        };
        let to = self.middle.xz() + Vec2::new(snap(from.x, self.half.x), snap(from.y, self.half.y));
        Vec3::new(to.x, at.y, to.y)
    }

    fn mesh(&self, chunk: UVec3) -> Option<Mesh> {
        let first = chunk * CHUNK as u32;
        let last = (first + CHUNK as u32).min(self.size - 1);
        let surface = surface(first, last, |sample| self.field[self.index(sample)])?;
        let points: Vec<_> =
            surface.points.iter().map(|&at| self.against_wall(self.low + at * self.cell)).collect();
        let normals: Vec<_> = points.iter().map(|&at| self.outward(at)).collect();
        // How deep below the open ground, which keeps moss out of tunnels, and
        // whether it is the bed of a stream.
        let depths: Vec<_> = points
            .iter()
            .map(|at| {
                let near = ((at.xz() - self.low.xz()) / self.cell).round().max(Vec2::ZERO).as_uvec2();
                let near = near.min(self.size.xz() - 1);
                Vec2::new(self.height(at.x, at.z) - at.y, self.beds[self.column(near.x, near.y)])
            })
            .collect();
        Some(
            Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
                .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
                .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, depths)
                .with_inserted_indices(Indices::U32(surface.triangles)),
        )
    }
}

pub struct Surface {
    /// In cells.
    pub points: Vec<Vec3>,
    pub triangles: Vec<u32>,
}

/// The surface where `value` passes zero, from positive (outside) to negative.
/// Covers the cells from `first` up to `last`, and joins its neighbours without
/// a gap.
pub fn surface(first: UVec3, last: UVec3, value: impl Fn(UVec3) -> f32) -> Option<Surface> {
    // One point in every cell the surface passes, with a cell to spare before
    // the first, which the neighbour also has.
    let start = first.saturating_sub(UVec3::ONE);
    let wide = last - start;
    let mut ids = vec![u32::MAX; (wide.x * wide.y * wide.z) as usize];
    let id = |cell: UVec3| {
        let cell = cell - start;
        ((cell.z * wide.y + cell.y) * wide.x + cell.x) as usize
    };
    let mut points = Vec::new();
    for z in start.z..last.z {
        for y in start.y..last.y {
            for x in start.x..last.x {
                let cell = UVec3::new(x, y, z);
                let corner = |i: u32| UVec3::new(i & 1, i >> 1 & 1, i >> 2 & 1);
                let values: [f32; 8] = std::array::from_fn(|i| value(cell + corner(i as u32)));
                let inside = values.iter().filter(|&&value| value <= 0.0).count();
                if inside == 0 || inside == 8 {
                    continue;
                }
                let (mut sum, mut count) = (Vec3::ZERO, 0.0);
                for a in 0..8u32 {
                    for bit in [1, 2, 4] {
                        let b = a | bit;
                        let (from, to) = (values[a as usize], values[b as usize]);
                        if a & bit != 0 || (from <= 0.0) == (to <= 0.0) {
                            continue;
                        }
                        let (a, b) = (corner(a).as_vec3(), corner(b).as_vec3());
                        sum += a.lerp(b, from / (from - to));
                        count += 1.0;
                    }
                }
                ids[id(cell)] = points.len() as u32;
                points.push(cell.as_vec3() + sum / count);
            }
        }
    }
    if points.is_empty() {
        return None;
    }
    // A square around every edge that the surface crosses.
    let mut triangles = Vec::new();
    let lowest = first.max(UVec3::ONE);
    for z in first.z..last.z {
        for y in first.y..last.y {
            for x in first.x..last.x {
                let at = UVec3::new(x, y, z);
                let here = value(at) <= 0.0;
                for (along, u, v) in [
                    (UVec3::X, UVec3::Y, UVec3::Z),
                    (UVec3::Y, UVec3::Z, UVec3::X),
                    (UVec3::Z, UVec3::X, UVec3::Y),
                ] {
                    let around = lowest * (u + v);
                    if (at * (u + v)).cmplt(around).any() || (value(at + along) <= 0.0) == here {
                        continue;
                    }
                    let corners = [at - u - v, at - v, at, at - u].map(|cell| ids[id(cell)]);
                    let [a, b, c, d] = corners;
                    if corners.contains(&u32::MAX) {
                        continue;
                    }
                    triangles.extend(if here { [a, b, c, a, c, d] } else { [a, c, b, a, d, c] });
                }
            }
        }
    }
    (!triangles.is_empty()).then_some(Surface { points, triangles })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Hill;

    fn soil() -> Soil {
        let hills = vec![Hill { at: [-1.0, 0.0], radius: 1.0, height: 0.5 }];
        let terrain = Terrain {
            size: [4.0, 2.0],
            round: false,
            height: 0.6,
            hills,
            streams: vec![],
            shelves: vec![],
            rough: 0.0,
            seed: 1,
        };
        Soil::new("ground", &terrain, Vec3::ZERO)
    }

    #[test]
    fn the_surface_is_closed_and_faces_outwards() {
        let mut soil = soil();
        soil.dig(Vec3::new(0.5, 0.5, 0.0), 0.2, false);
        soil.dig(Vec3::new(0.5, 0.3, 1.0), 0.08, true);
        let whole = surface(UVec3::ZERO, soil.size() - 1, |at| soil.field[soil.index(at)]).unwrap();
        let mut edges = std::collections::HashMap::new();
        let mut volume = 0.0;
        for corners in whole.triangles.as_chunks::<3>().0 {
            for i in 0..3 {
                *edges.entry((corners[i], corners[(i + 1) % 3])).or_insert(0) += 1;
            }
            let [a, b, c] = corners.map(|i| whole.points[i as usize] * soil.cell);
            volume += a.dot(b.cross(c)) / 6.0;
        }
        assert!(edges.iter().all(|(&(a, b), &count)| edges.get(&(b, a)) == Some(&count)), "it has holes");
        // As much as stands in all its columns, less the narrow hole.
        let columns = (0..soil.size.x).flat_map(|x| (0..soil.size.z).map(move |z| UVec3::new(x, 1, z)));
        let inside = columns.filter(|&at| soil.outside(at + UVec3::Y * 2) < 0.0);
        let wanted: f32 = inside.map(|at| soil.column_top(at.x, at.z) * soil.cell * soil.cell).sum();
        assert!((volume - wanted).abs() < wanted * 0.02, "volume {volume}, not {wanted}");
    }

    #[test]
    fn chunks_make_the_same_surface_as_the_whole() {
        let mut soil = soil();
        let count = |mesh: &Mesh| mesh.indices().unwrap().len();
        let parts: usize = soil.changes().iter().filter_map(|(_, mesh)| mesh.as_ref()).map(count).sum();
        let whole = surface(UVec3::ZERO, soil.size() - 1, |at| soil.field[soil.index(at)]).unwrap();
        assert_eq!(parts, whole.triangles.len());
        assert!(soil.changes().is_empty());
        soil.dig(Vec3::new(0.5, 0.3, 0.0), 0.05, true);
        assert!((1..=8).contains(&soil.changes().len()));
    }

    #[test]
    fn digging_and_piling_change_the_open_ground() {
        let mut soil = soil();
        assert!((soil.height(1.0, 0.0) - 0.6).abs() < 0.01);
        assert!((soil.height(-1.0, 0.0) - 1.1).abs() < 0.02);
        let opened = soil.dig(Vec3::new(1.0, 0.6, 0.0), 0.2, false);
        assert!((soil.height(1.0, 0.0) - 0.4).abs() < 0.03, "{}", soil.height(1.0, 0.0));
        assert!(opened.iter().all(|&i| soil.open(soil.sample(i))));
        soil.pile(Vec3::new(1.0, 0.4, 0.0), 0.15);
        assert!((soil.height(1.0, 0.0) - 0.55).abs() < 0.04, "{}", soil.height(1.0, 0.0));
        let before = soil.height(0.0, 0.0);
        soil.dig(Vec3::new(0.0, 0.6, 0.0), 0.05, true);
        assert_eq!(soil.height(0.0, 0.0), before, "a narrow hole is not open ground");
        assert!(soil.distance(Vec3::new(0.0, 0.6, 0.0)) > 0.0);
        let hit = soil.hit(Vec3::new(2.0 - 1.0, 3.0, 0.5), Vec3::NEG_Y, 5.0).unwrap();
        assert!((hit.y - 0.6).abs() < 0.03);
    }
}
