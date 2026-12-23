//! Water that obeys gravity. In the open it is a height in every column of the
//! ground, pushed towards wherever it stands lower, so it runs downhill, fills
//! hollows, falls over edges and carries waves. Inside tunnels it is a level in
//! every opened cell, which falls, spreads and rises under pressure. The two
//! flow into each other where a tunnel comes out under water.

use bevy::{
    asset::RenderAssetUsages, mesh::Indices, platform::collections::HashMap, prelude::*,
    render::render_resource::PrimitiveTopology,
};

use crate::{
    scene::Spring,
    soil::{self, Soil},
};

/// Shallower than this counts as damp ground.
const FILM: f32 = 0.002;
/// Fuller than this, a cell passes on the pressure of the water above it.
const FULL: f32 = 0.97;

#[derive(Resource, Default)]
pub struct Pool {
    low: Vec2,
    cell: f32,
    wide: UVec2,
    /// The edge of the tank.
    middle: Vec2,
    half: Vec2,
    round: bool,
    /// Ground or stone under each column.
    floor: Vec<f32>,
    /// Tops of stones that stand on the ground.
    stones: Vec<f32>,
    walled: Vec<bool>,
    depth: Vec<f32>,
    /// Speed between this column and the one before it, along x and z.
    across: Vec<f32>,
    along: Vec<f32>,
    /// Bubbles carried by each column, from 0 to 1.
    bubbles: Vec<f32>,
    /// Whether the drawn surface is really there, or only closes the shape.
    real: Vec<bool>,
    /// The current without its quick changes, for water that falls.
    steady: Vec<Vec2>,
    /// How much a column is an edge that water falls over, from 0 to 1.
    lips: Vec<f32>,
    /// Drawn heights, which run on a little under the shore.
    shown: Vec<f32>,
    gravity: f32,
    springs: Vec<Spring>,
    volume: f32,
    soil_version: u32,
    pub burrow: Burrow,
}

/// A ribbon of water in the air, from the edge it left to where it lands.
pub struct Strand {
    /// Places along it, and how many seconds after the edge it gets there.
    pub path: Vec<(Vec3, f32)>,
    pub across: Vec3,
    /// How much there is of it, from 0 to 1.
    pub amount: f32,
}

/// Lower drops than this only run down.
const DROP: f32 = 0.22;

pub struct Basin<'a> {
    pub middle: Vec3,
    /// Width, depth of water and width the other way.
    pub size: Vec3,
    pub round: bool,
    pub springs: &'a [Spring],
    pub gravity: f32,
}

impl Pool {
    /// Fills the ground up to the top of the basin. `stone` gives the top of a
    /// stone that stands at a place.
    pub fn new(basin: &Basin, soil: Option<&Soil>, stone: impl Fn(Vec3) -> Option<f32>) -> Self {
        let (low, cell, wide) = match soil {
            Some(soil) => (soil.low().xz(), soil.cell, soil.size().xz()),
            None => {
                let cell = (basin.size.x.max(basin.size.z) / 184.0).max(0.01);
                let half = basin.size.xz() / 2.0;
                (basin.middle.xz() - half - 1.5 * cell, cell, (basin.size.xz() / cell).ceil().as_uvec2() + 4)
            }
        };
        let columns = (wide.x * wide.y) as usize;
        let mut pool = Self {
            low,
            cell,
            wide,
            middle: basin.middle.xz(),
            half: basin.size.xz() / 2.0,
            round: basin.round,
            floor: vec![basin.middle.y; columns],
            stones: vec![f32::MIN; columns],
            walled: vec![false; columns],
            depth: vec![0.0; columns],
            across: vec![0.0; columns],
            along: vec![0.0; columns],
            bubbles: vec![0.0; columns],
            real: vec![true; columns],
            steady: vec![Vec2::ZERO; columns],
            lips: vec![0.0; columns],
            shown: vec![0.0; columns],
            gravity: basin.gravity,
            springs: basin.springs.to_vec(),
            volume: 0.0,
            soil_version: 0,
            burrow: Burrow::default(),
        };
        for i in 0..columns {
            let at = pool.place(i);
            pool.walled[i] = pool.outside(at) > 0.0;
            let ground = soil.map_or(basin.middle.y, |soil| soil.height(at.x, at.y));
            pool.stones[i] = stone(Vec3::new(at.x, ground, at.y)).unwrap_or(f32::MIN);
        }
        pool.find_floor(soil);
        for i in 0..columns {
            let full = basin.middle.y + basin.size.y - pool.floor[i];
            pool.depth[i] = if pool.walled[i] { 0.0 } else { full.max(0.0) };
        }
        pool.volume = pool.depth.iter().sum();
        pool.show();
        pool
    }

    fn outside(&self, at: Vec2) -> f32 {
        if self.round {
            (((at - self.middle) / self.half).length() - 1.0) * self.half.min_element()
        } else {
            ((at - self.middle).abs() - self.half).max_element()
        }
    }

    fn find_floor(&mut self, soil: Option<&Soil>) {
        let Some(soil) = soil else { return };
        for i in 0..self.floor.len() {
            let (x, z) = (i as u32 % self.wide.x, i as u32 / self.wide.x);
            self.floor[i] = soil.column_top(x, z).max(self.stones[i]);
        }
        self.soil_version = soil.version;
    }

    fn place(&self, i: usize) -> Vec2 {
        self.low + UVec2::new(i as u32 % self.wide.x, i as u32 / self.wide.x).as_vec2() * self.cell
    }

    fn column(&self, x: f32, z: f32) -> Option<usize> {
        if self.depth.is_empty() || self.outside(Vec2::new(x, z)) > 0.0 {
            return None;
        }
        let at = ((Vec2::new(x, z) - self.low) / self.cell).round().as_uvec2();
        Some((at.y * self.wide.x + at.x) as usize).filter(|&i| i < self.depth.len())
    }

    /// Height of the open water's surface here, if there is any.
    pub fn level(&self, x: f32, z: f32) -> Option<f32> {
        let i = self.column(x, z)?;
        (self.depth[i] > FILM * 3.0).then(|| self.floor[i] + self.depth[i])
    }

    /// Which way the water runs here, and how fast.
    pub fn flow(&self, x: f32, z: f32) -> Vec2 {
        self.column(x, z).map_or(Vec2::ZERO, |i| self.speed(i))
    }

    fn speed(&self, i: usize) -> Vec2 {
        let next = |values: &[f32], step: usize| values.get(i + step).copied().unwrap_or(0.0);
        Vec2::new(
            self.across[i] + next(&self.across, 1),
            self.along[i] + next(&self.along, self.wide.x as usize),
        ) / 2.0
    }

    /// Whether a place is under water, in the open or in a tunnel.
    pub fn covers(&self, at: Vec3, soil: Option<&Soil>) -> bool {
        self.level(at.x, at.z).is_some_and(|level| at.y < level)
            && soil.is_none_or(|soil| at.y > soil.height(at.x, at.z) - soil.cell)
            || soil.is_some_and(|soil| self.burrow.wet(at, soil))
    }

    /// Pushes the surface down in the middle and up around it, as something
    /// falling in does.
    pub fn splash(&mut self, x: f32, z: f32, radius: f32, strength: f32) {
        let Some(middle) = self.column(x, z) else { return };
        let reach = (radius * 2.0 / self.cell).ceil() as i32;
        let (mid_x, mid_z) = ((middle as u32 % self.wide.x) as i32, (middle as u32 / self.wide.x) as i32);
        let mut moved = 0.0;
        let mut ring = Vec::new();
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                let (cx, cz) = (mid_x + dx, mid_z + dz);
                if cx < 0 || cz < 0 || cx >= self.wide.x as i32 || cz >= self.wide.y as i32 {
                    continue;
                }
                let i = (cz as u32 * self.wide.x + cx as u32) as usize;
                let away = Vec2::new(dx as f32, dz as f32).length() * self.cell / radius;
                if self.walled[i] || self.depth[i] < FILM {
                    continue;
                }
                if away < 1.0 {
                    let push = (strength * (1.0 - away * away)).min(self.depth[i] * 0.5);
                    self.depth[i] -= push;
                    moved += push;
                } else if away < 2.0 {
                    ring.push(i);
                }
            }
        }
        if ring.is_empty() {
            self.depth[middle] += moved;
            return;
        }
        let share = moved / ring.len() as f32;
        for i in ring {
            self.depth[i] += share;
        }
    }

    /// Adds water, which stays in the tank from then on.
    pub fn pour(&mut self, x: f32, z: f32, amount: f32) {
        self.add(x, z, amount);
        self.volume += amount / (self.cell * self.cell);
    }

    fn add(&mut self, x: f32, z: f32, amount: f32) {
        let radius = self.cell * 2.5;
        let near: Vec<usize> = (-3..=3)
            .flat_map(|dz| (-3..=3).map(move |dx| Vec2::new(dx as f32, dz as f32)))
            .filter(|step| step.length() * self.cell <= radius)
            .filter_map(|step| self.column(x + step.x * self.cell, z + step.y * self.cell))
            .collect();
        for &i in &near {
            self.depth[i] += amount / (self.cell * self.cell) / near.len() as f32;
        }
    }

    pub fn step(&mut self, seconds: f32, soil: Option<&Soil>) {
        if self.depth.is_empty() {
            return;
        }
        if let Some(soil) = soil
            && soil.version != self.soil_version
        {
            self.follow(soil);
        }
        let deepest = self.depth.iter().copied().fold(0.05, f32::max);
        // A wave may not pass a whole column in one step, or they pile up into
        // spikes. When pictures come slowly, the water runs slower instead.
        let fine = self.cell / ((self.gravity * deepest).sqrt() * 1.7);
        let seconds = seconds.min(fine * 16.0);
        let steps = (seconds / fine).ceil().max(1.0);
        let part = seconds / steps;
        for _ in 0..steps as u32 {
            self.spring(part);
            self.push(part);
            self.run(part);
        }
        let mut burrow = std::mem::take(&mut self.burrow);
        for _ in 0..3 {
            burrow.run(self);
        }
        burrow.press(self, seconds);
        self.burrow = burrow;
        self.settle(seconds);
        self.mix_air(seconds);
        self.find_lips(seconds);
        self.show();
    }

    /// How steeply the surface leads from this column down to the next, for
    /// water that runs that way.
    fn fall(&self, i: usize) -> f32 {
        let speed = self.speed(i);
        if self.depth[i] < FILM || speed.length_squared() < 0.01 {
            return 0.0;
        }
        let wide = self.wide.x as usize;
        let (x, z) = (i % wide, i / wide);
        if x == 0 || z == 0 || x + 1 == wide || z + 1 == self.wide.y as usize {
            return 0.0;
        }
        let level = |i: usize| self.floor[i] + self.depth[i];
        let slope = Vec2::new(level(i - 1) - level(i + 1), level(i - wide) - level(i + wide));
        slope.dot(speed.normalize_or_zero()) / (2.0 * self.cell)
    }

    /// Water that tumbles down takes air along. The bubbles drift with it, and
    /// rise and burst.
    fn mix_air(&mut self, seconds: f32) {
        let wide = self.wide.x as usize;
        let old = std::mem::take(&mut self.bubbles);
        let last = |i: usize, size: usize| i % size == 0 || i % size == size - 1;
        self.bubbles = (0..old.len())
            .map(|i| {
                if self.depth[i] < FILM || last(i, wide) || i < wide || i + wide >= old.len() {
                    return 0.0;
                }
                let back = self.speed(i) * seconds / self.cell;
                let from = Vec2::new((i % wide) as f32, (i / wide) as f32) - back;
                let from = from.clamp(Vec2::ZERO, (self.wide - 2).as_vec2());
                let (corner, part) = (from.floor().as_uvec2(), from.fract());
                let value = |x, z| old[((corner.y + z) * self.wide.x + corner.x + x) as usize];
                let came =
                    value(0, 0).lerp(value(1, 0), part.x).lerp(value(0, 1).lerp(value(1, 1), part.x), part.y);
                let around = (old[i - 1] + old[i + 1] + old[i - wide] + old[i + wide]) / 4.0;
                let kept = came.lerp(around, (seconds * 4.0).min(0.5)) * (-1.1 * seconds).exp();
                let churned = ((self.fall(i) - 0.5) * 6.0).clamp(0.0, 12.0) * self.depth[i].min(0.05) / 0.05;
                (kept + churned * seconds).min(1.0)
            })
            .collect();
    }

    /// Places where water drops steeply: where, how it moves there, and how
    /// much of it falls each second.
    pub fn falls(&self) -> Vec<(Vec3, Vec2, f32)> {
        (0..self.depth.len())
            .filter(|&i| self.fall(i) > 1.3)
            .map(|i| {
                let (at, speed) = (self.place(i), self.speed(i));
                let height = self.floor[i] + self.depth[i];
                (Vec3::new(at.x, height, at.y), speed, speed.length() * self.depth[i] * self.cell)
            })
            .collect()
    }

    /// Finds the edges that water leaves into the air.
    fn find_lips(&mut self, seconds: f32) {
        let part = 1.0 - (-3.0 * seconds).exp();
        for i in 0..self.depth.len() {
            let speed = if self.depth[i] > FILM { self.speed(i) } else { Vec2::ZERO };
            self.steady[i] = self.steady[i].lerp(speed, part);
            let way = self.steady[i].normalize_or_zero();
            let mut lip = 0.0;
            if self.depth[i] > FILM && self.steady[i].length_squared() > 0.004 && !self.walled[i] {
                let (at, here) = (self.place(i), self.floor[i] + self.depth[i]);
                let level = |cells: f32| {
                    let at = at + way * cells * self.cell;
                    self.top(at.x, at.y).unwrap_or(here)
                };
                let steep = 0.7 * self.cell;
                if here - level(1.0) > steep && level(-1.0) - here < steep && here - level(7.0) > DROP {
                    lip = 1.0;
                }
            }
            self.lips[i] += (lip - self.lips[i]) * part;
        }
    }

    /// The water that is falling through the air now.
    pub fn strands(&self) -> Vec<Strand> {
        const STEP: f32 = 0.022;
        let mut strands = Vec::new();
        for i in (0..self.lips.len()).filter(|&i| self.lips[i] > 0.04) {
            let way = self.steady[i].normalize_or_zero();
            let from = self.place(i);
            // Some of it always leaves faster than the rest.
            let odd = ((i as f32 * 12.9898).sin() * 43_758.547).rem_euclid(1.0);
            let speed = self.steady[i].length().clamp(0.65, 2.2) * (0.85 + 0.4 * odd);
            let start = self.floor[i] + self.depth[i];
            let mut path = Vec::new();
            for step in 0..40 {
                let time = step as f32 * STEP;
                let at = from + way * speed * time;
                let Some(under) = self.column(at.x, at.y) else { break };
                let top = self.floor[under] + self.depth[under];
                let free = start - self.gravity * time * time / 2.0;
                let next = at + way * self.cell;
                let ends = self.top(next.x, next.y).is_none_or(|next| top - next < 0.7 * self.cell);
                if free < top && ends && start - top > DROP * 0.6 {
                    path.push((Vec3::new(at.x, top - 0.02, at.y), time));
                    break;
                }
                path.push((Vec3::new(at.x, free.max(self.floor[under] + 0.025), at.y), time));
            }
            if path.len() > 2 {
                let amount = self.lips[i] * (self.depth[i] / 0.02).min(1.0);
                strands.push(Strand { path, across: Vec3::new(-way.y, 0.0, way.x), amount });
            }
        }
        strands
    }

    /// Something fell in here and took some air along.
    pub fn stir(&mut self, x: f32, z: f32, amount: f32) {
        if let Some(i) = self.column(x, z) {
            self.bubbles[i] = (self.bubbles[i] + amount).min(1.0);
        }
    }

    /// Height of whatever is on top here: water, stone or soil.
    pub fn top(&self, x: f32, z: f32) -> Option<f32> {
        self.column(x, z).map(|i| self.floor[i] + self.depth[i])
    }

    /// Where the walls stand: lowest x and z, then highest.
    pub fn walls(&self) -> Option<Vec4> {
        let (low, high) = (self.middle - self.half, self.middle + self.half);
        (!self.depth.is_empty()).then(|| Vec4::new(low.x, low.y, high.x, high.y))
    }

    /// Ground that rose lifts its water, and where it sank the water falls.
    fn follow(&mut self, soil: &Soil) {
        let old = std::mem::take(&mut self.floor);
        self.floor.clone_from(&old);
        self.find_floor(Some(soil));
        for (i, old) in old.into_iter().enumerate() {
            if self.floor[i] > old {
                // Pushed aside rather than lifted, unless it was only a film.
                let level = old + self.depth[i];
                self.depth[i] = (level - self.floor[i]).max(self.depth[i].min(FILM));
            }
        }
        self.burrow.follow(soil);
    }

    /// Pumps water round from where it is deep to where it comes out.
    fn spring(&mut self, seconds: f32) {
        for spring in self.springs.clone() {
            let wanted = spring.flow * seconds / (self.cell * self.cell);
            let deep = |depth: f32| (depth - 0.08).max(0.0);
            let stored: f32 = self.depth.iter().map(|&depth| deep(depth)).sum();
            let taken = wanted.min(stored * 0.2);
            if taken <= 0.0 {
                continue;
            }
            for depth in &mut self.depth {
                *depth -= deep(*depth) / stored * taken;
            }
            self.add(spring.at[0], spring.at[1], taken * self.cell * self.cell);
        }
    }

    /// Gravity speeds water up towards where it stands lower.
    fn push(&mut self, seconds: f32) {
        let wide = self.wide.x as usize;
        let limit = self.cell / seconds * 0.45;
        let pull = self.gravity * seconds / self.cell;
        let slow = (-0.12 * seconds).exp();
        for (speeds, before) in [(&mut self.across, 1), (&mut self.along, wide)] {
            for i in before..self.depth.len() {
                let last = i - before;
                let (here, there) = (self.depth[i], self.depth[last]);
                if self.walled[i] || self.walled[last] || (here <= 0.0 && there <= 0.0) {
                    speeds[i] = 0.0;
                    continue;
                }
                let (floor, floor_last) = (self.floor[i], self.floor[last]);
                let (level, level_last) = (floor + here, floor_last + there);
                // Dry ground that stands higher is a shore.
                if (here < FILM && floor > level_last) || (there < FILM && floor_last > level) {
                    speeds[i] = 0.0;
                    continue;
                }
                let speed = (speeds[i] + (level_last - level) * pull) * slow;
                // Thin water drags along the ground.
                let drag = 1.0 + seconds * (0.02 * speed.abs() + 0.004) / here.max(there).max(0.004);
                speeds[i] = (speed / drag).clamp(-limit, limit);
            }
        }
    }

    /// Moves the water at those speeds, without losing a drop.
    fn run(&mut self, seconds: f32) {
        let wide = self.wide.x as usize;
        let part = seconds / self.cell;
        // How much of each column wants to leave.
        let mut leaving = vec![0.0_f32; self.depth.len()];
        let mut flows = [std::mem::take(&mut self.across), std::mem::take(&mut self.along)];
        let mut carried = [vec![0.0_f32; self.depth.len()], vec![0.0_f32; self.depth.len()]];
        for ((speeds, carried), before) in flows.iter_mut().zip(&mut carried).zip([1, wide]) {
            for i in before..self.depth.len() {
                let speed = speeds[i];
                if speed == 0.0 {
                    continue;
                }
                let from = if speed > 0.0 { i - before } else { i };
                let sill = self.floor[i].max(self.floor[i - before]);
                let depth = (self.floor[from] + self.depth[from] - sill).clamp(0.0, self.depth[from]);
                carried[i] = speed * depth * part;
                leaving[from] += carried[i].abs();
            }
        }
        for (carried, before) in carried.iter().zip([1, wide]) {
            for i in before..self.depth.len() {
                if carried[i] == 0.0 {
                    continue;
                }
                let (from, to) = if carried[i] > 0.0 { (i - before, i) } else { (i, i - before) };
                // `leaving` was worked out before anything moved.
                let had = self.depth[from].max(0.0);
                let share = if leaving[from] > had { had / leaving[from] } else { 1.0 };
                let amount = carried[i].abs() * share.min(1.0);
                let amount = amount.min(self.depth[from].max(0.0));
                self.depth[from] -= amount;
                self.depth[to] += amount;
            }
        }
        let [across, along] = flows;
        self.across = across;
        self.along = along;
    }

    /// Puts back what has soaked away or dried up.
    fn settle(&mut self, seconds: f32) {
        let now: f32 = self.depth.iter().sum::<f32>() + self.burrow.held();
        let wet: Vec<usize> = (0..self.depth.len()).filter(|&i| self.depth[i] > 0.05).collect();
        if wet.is_empty() {
            return;
        }
        let missing = (self.volume - now) * (seconds * 0.5).min(1.0) / wet.len() as f32;
        for i in wet {
            self.depth[i] += missing.clamp(-0.01, 0.01);
        }
    }

    fn show(&mut self) {
        let wide = self.wide.x as i32;
        for i in 0..self.depth.len() {
            self.shown[i] = if self.depth[i] > FILM && !self.walled[i] {
                self.floor[i] + self.depth[i]
            } else {
                f32::NAN
            };
        }
        // Drawn on under the shore, so that it ends where the two really meet.
        let mut run_on = Vec::new();
        for i in 0..self.depth.len() {
            self.real[i] = true;
            let (x, z) = (i as i32 % wide, i as i32 / wide);
            if !self.shown[i].is_nan() {
                // On a steep face there is only what falls past it.
                if x > 0 && z > 0 && x + 1 < wide && z + 1 < self.wide.y as i32 {
                    let level = |i: usize| self.floor[i] + self.depth[i];
                    let wide = wide as usize;
                    let slope = Vec2::new(level(i + 1) - level(i - 1), level(i + wide) - level(i - wide));
                    self.real[i] = slope.length() < 2.6 * self.cell;
                }
                continue;
            }
            let (mut sum, mut count) = (0.0, 0.0);
            let (mut low, mut high) = (f32::MAX, f32::MIN);
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let (x, z) = (x + dx, z + dz);
                    if x < 0 || z < 0 || x >= wide || z >= self.wide.y as i32 {
                        continue;
                    }
                    let level = self.shown[(z * wide + x) as usize];
                    if !level.is_nan() {
                        sum += level;
                        (low, high) = (low.min(level), high.max(level));
                        count += 1.0;
                    }
                }
            }
            let height = if count == 0.0 {
                self.floor[i] - 4.0 * self.cell
            } else if self.walled[i] {
                sum / count
            } else {
                (sum / count).min(self.floor[i] - FILM)
            };
            // Beyond an edge there is no shore to run on under.
            // Nor between a pool and what stands above it.
            let edge = count == 0.0
                || high - low > 2.6 * self.cell
                || !self.walled[i] && self.floor[i] < sum / count - 2.0 * self.cell;
            run_on.push((i, height));
            self.real[i] = !edge;
        }
        for (i, height) in run_on {
            self.shown[i] = height;
        }
    }

    /// A place inside the tank, pushed back in if it is over the edge.
    fn inside(&self, at: Vec2) -> Vec2 {
        let from = at - self.middle;
        if self.round {
            let far = (from / self.half).length();
            self.middle + if far > 1.0 { from / far } else { from }
        } else {
            self.middle + from.clamp(-self.half, self.half)
        }
    }

    fn drawn(&self, at: Vec2) -> f32 {
        let at = ((at - self.low) / self.cell).clamp(Vec2::ZERO, (self.wide - 2).as_vec2() + 0.999);
        let (corner, part) = (at.floor().as_uvec2(), at.fract());
        let value = |x, z| self.shown[((corner.y + z) * self.wide.x + corner.x + x) as usize];
        value(0, 0).lerp(value(1, 0), part.x).lerp(value(0, 1).lerp(value(1, 1), part.x), part.y)
    }

    /// Points along the edge of the tank, once around.
    fn rim(&self) -> Vec<(Vec2, Vec2)> {
        let mut rim = Vec::new();
        if self.round {
            for i in 0..=160 {
                let way = Vec2::from_angle(i as f32 / 160.0 * std::f32::consts::TAU);
                rim.push((self.middle + way * self.half, (way / self.half).normalize()));
            }
            return rim;
        }
        let (h, m) = (self.half, self.middle);
        let corners = [Vec2::new(-h.x, h.y), h, Vec2::new(h.x, -h.y), -h];
        let faces = [Vec2::Y, Vec2::X, Vec2::NEG_Y, Vec2::NEG_X];
        for side in 0..4 {
            let (from, to) = (m + corners[side], m + corners[(side + 1) % 4]);
            let steps = (from.distance(to) / self.cell).ceil() as u32;
            rim.extend((0..=steps).map(|i| (from.lerp(to, i as f32 / steps as f32), faces[side])));
        }
        rim
    }

    /// The surface and the sides that show through the glass. Every version has
    /// the same points in the same order.
    pub fn mesh(&self) -> Mesh {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        let mut triangles = Vec::new();
        let wide = self.wide.x;
        for z in 0..self.wide.y - 1 {
            for x in 0..wide - 1 {
                let a = z * wide + x;
                if [a, a + 1, a + wide, a + wide + 1].iter().all(|&i| self.walled[i as usize]) {
                    continue;
                }
                triangles.extend([a, a + wide, a + wide + 1, a, a + wide + 1, a + 1]);
            }
        }
        let first = wide * self.wide.y;
        for (i, pair) in self.rim().windows(2).enumerate() {
            let a = first + i as u32 * 2;
            if pair[0].1 == pair[1].1 || self.round {
                triangles.extend([a, a + 2, a + 3, a, a + 3, a + 1]);
            }
        }
        mesh.insert_indices(Indices::U32(triangles));
        self.draw(&mut mesh);
        mesh
    }

    pub fn draw(&self, mesh: &mut Mesh) {
        let wide = self.wide.x as usize;
        let count = self.shown.len();
        let mut points = Vec::with_capacity(count + 1200);
        let mut normals = Vec::with_capacity(count + 1200);
        // The way it runs, for ripples and foam.
        let mut flows = Vec::with_capacity(count + 1200);
        let mut bubbles = Vec::with_capacity(count + 1200);
        for i in 0..count {
            let at = self.inside(self.place(i));
            points.push(Vec3::new(at.x, self.shown[i], at.y));
            let (x, z) = (i % wide, i / wide);
            let slope = |low: usize, high: usize, wet: bool| {
                if wet { (self.shown[low] - self.shown[high]) / (2.0 * self.cell) } else { 0.0 }
            };
            let wet = |i: usize| self.depth[i] > FILM;
            let mut normal = Vec3::Y;
            if x > 0 && z > 0 && x + 1 < wide && i + wide < count {
                normal.x = slope(i - 1, i + 1, wet(i - 1) && wet(i + 1));
                normal.z = slope(i - wide, i + wide, wet(i - wide) && wet(i + wide));
            }
            normals.push(normal.normalize());
            flows.push(self.speed(i));
            bubbles.push(Vec2::new(self.bubbles[i], if self.real[i] { 1.0 } else { 0.0 }));
        }
        for (at, face) in self.rim() {
            // Just inside, where the drawn heights are the water's own.
            let near = at - face * self.cell * 1.1;
            let level = self.drawn(near);
            let floor = self.column(near.x, near.y).map_or(level, |i| self.floor[i]);
            let floor = (floor - self.cell).min(level);
            for y in [floor, level.max(floor)] {
                points.push(Vec3::new(at.x, y, at.y));
                normals.push(Vec3::new(face.x, 0.0, face.y));
                flows.push(Vec2::ZERO);
                bubbles.push(Vec2::Y);
            }
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, points);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, flows);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, bubbles);
    }
}

/// Water in tunnels and other hollows under the ground.
#[derive(Default)]
pub struct Burrow {
    cells: Vec<Cell>,
    ids: HashMap<usize, u32>,
    /// Height of a cell.
    side: f32,
    /// Which way it was gone through last.
    back: bool,
    /// Something moved since it was last drawn.
    moved: f32,
}

struct Cell {
    index: usize,
    /// Height of its bottom.
    bottom: f32,
    fill: f32,
    /// Below, above, and the four beside it.
    near: [Near; 6],
}

#[derive(Clone, Copy)]
enum Near {
    Soil,
    Cell(u32),
    /// Outside: a column of the pool.
    Open(u32),
}

const BESIDE: [IVec3; 6] = [IVec3::NEG_Y, IVec3::Y, IVec3::NEG_X, IVec3::X, IVec3::NEG_Z, IVec3::Z];

impl Burrow {
    /// Adds samples that were just dug open.
    pub fn open(&mut self, opened: &[usize], soil: &Soil) {
        for &index in opened {
            if !self.ids.contains_key(&index) {
                self.ids.insert(index, self.cells.len() as u32);
                self.cells.push(Cell { index, bottom: 0.0, fill: 0.0, near: [Near::Soil; 6] });
            }
        }
        self.follow(soil);
    }

    /// Finds again what lies beside every cell.
    fn follow(&mut self, soil: &Soil) {
        self.side = soil.cell;
        let under = |sample: UVec3| soil.place(sample).y < soil.column_top(sample.x, sample.z);
        self.cells.retain(|cell| {
            let sample = soil.sample(cell.index);
            soil.open(sample) && soil.within(sample) && under(sample)
        });
        self.ids = self.cells.iter().enumerate().map(|(i, cell)| (cell.index, i as u32)).collect();
        for cell in &mut self.cells {
            let sample = soil.sample(cell.index);
            cell.bottom = soil.place(sample).y - soil.cell / 2.0;
            cell.near = BESIDE.map(|step| {
                let next = (sample.as_ivec3() + step).as_uvec3();
                if !soil.within(next) || !soil.open(next) {
                    return Near::Soil;
                }
                match self.ids.get(&soil.index(next)) {
                    Some(&id) => Near::Cell(id),
                    None => Near::Open(next.z * soil.size().x + next.x),
                }
            });
        }
    }

    /// In the same measure as a column's depth.
    fn held(&self) -> f32 {
        self.cells.iter().map(|cell| cell.fill).sum::<f32>() * self.side
    }

    /// Water falls, and spreads where something holds it up.
    fn run(&mut self, pool: &mut Pool) {
        let side = self.side;
        self.back = !self.back;
        let count = self.cells.len();
        for i in 0..count {
            // Once along the tunnel and once back.
            let i = if self.back { count - 1 - i } else { i };
            let near = self.cells[i].near;
            let held_up = match near[0] {
                Near::Cell(id) => self.cells[id as usize].fill > 0.9,
                _ => true,
            };
            for (way, near) in near.into_iter().enumerate() {
                let here = self.cells[i].fill;
                match near {
                    Near::Soil => {}
                    Near::Cell(id) => {
                        let there = self.cells[id as usize].fill;
                        let out = match way {
                            0 => here.min(1.0 - there).max(0.0),
                            1 => 0.0,
                            _ if held_up => (here - there).max(0.0) / 3.0,
                            _ => 0.0,
                        };
                        self.cells[id as usize].fill += out;
                        self.cells[i].fill -= out;
                        self.moved += out;
                    }
                    Near::Open(column) => {
                        let bottom = self.cells[i].bottom + if way == 1 { side } else { 0.0 };
                        let (floor, depth) = (pool.floor[column as usize], &mut pool.depth[column as usize]);
                        let over =
                            if *depth > FILM { ((floor + *depth - bottom) / side).min(1.0) } else { 0.0 };
                        let out = match way {
                            // Falls in from above.
                            1 if over > 0.0 => here - 1.0,
                            1 => 0.0,
                            _ => (here - over.max(0.0)) / 3.0,
                        };
                        let out = out.clamp(-(*depth / side).max(0.0) * 0.5, here);
                        *depth += out * side;
                        self.cells[i].fill -= out;
                        self.moved += out.abs();
                    }
                }
            }
        }
    }

    /// Connected water stands equally high everywhere: where it is lower, the
    /// pressure lifts it, as fast as water runs out under that much height.
    fn press(&mut self, pool: &mut Pool, seconds: f32) {
        let side = self.side;
        let mut seen = vec![false; self.cells.len()];
        for start in 0..self.cells.len() {
            if seen[start] || self.cells[start].fill < FULL {
                continue;
            }
            seen[start] = true;
            let mut body = vec![start];
            // Surfaces that touch it: height, and where that water is.
            let (mut inner, mut outer) = (Vec::new(), Vec::new());
            let mut next = 0;
            while let Some(&i) = body.get(next) {
                next += 1;
                for (way, near) in self.cells[i].near.into_iter().enumerate() {
                    match near {
                        Near::Soil => {}
                        Near::Open(column) => outer.push(column as usize),
                        Near::Cell(id) => {
                            let id = id as usize;
                            let cell = &self.cells[id];
                            if cell.fill >= FULL {
                                if !seen[id] {
                                    seen[id] = true;
                                    body.push(id);
                                }
                            } else if way != 0 {
                                inner.push((cell.bottom + cell.fill * side, id));
                            }
                        }
                    }
                }
            }
            outer.sort_unstable();
            outer.dedup();
            inner.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            inner.dedup();
            let level = |column: usize, pool: &Pool| pool.floor[column] + pool.depth[column];
            let open = outer.iter().map(|&column| level(column, pool)).fold(f32::MIN, f32::max);
            let closed = inner.last().map_or(f32::MIN, |last| last.0);
            let high = open.max(closed);
            let Some(&(low, _)) = inner.first() else { continue };
            if high - low < side {
                continue;
            }
            // The lowest surfaces rise, by at most a cell at a time.
            let speed = (2.0 * pool.gravity * (high - low)).sqrt() * seconds / side;
            let rising: Vec<usize> =
                inner.iter().take_while(|(height, _)| *height < low + side).map(|&(_, id)| id).collect();
            let wanted: f32 = rising.iter().map(|&id| speed.min(1.0 - self.cells[id].fill)).sum();
            let mut taken = 0.0;
            if open >= closed {
                let giving: Vec<usize> =
                    outer.into_iter().filter(|&column| level(column, pool) > low + side).collect();
                let stored: f32 = giving.iter().map(|&column| pool.depth[column] / side).sum();
                let share = (wanted / stored.max(0.001)).min(0.3);
                for column in giving {
                    taken += pool.depth[column] / side * share;
                    pool.depth[column] *= 1.0 - share;
                }
            } else {
                for &(height, id) in inner.iter().rev() {
                    if height < high - side || taken >= wanted {
                        break;
                    }
                    let out = self.cells[id].fill.min(wanted - taken);
                    self.cells[id].fill -= out;
                    taken += out;
                }
            }
            for id in rising {
                let room = speed.min(1.0 - self.cells[id].fill);
                self.cells[id].fill += room * taken / wanted.max(0.001);
            }
            self.moved += taken;
        }
    }

    pub fn wet(&self, at: Vec3, soil: &Soil) -> bool {
        let near = ((at - soil.low()) / soil.cell).round();
        if near.cmplt(Vec3::ZERO).any() || near.cmpge(soil.size().as_vec3()).any() {
            return false;
        }
        let id = self.ids.get(&soil.index(near.as_uvec3()));
        id.is_some_and(|&id| self.cells[id as usize].fill > 0.45)
    }

    /// Its surface, if it has moved enough to be worth drawing again.
    pub fn changed_mesh(&mut self, soil: &Soil) -> Option<Option<Mesh>> {
        if self.moved < 0.5 {
            return None;
        }
        self.moved = 0.0;
        let wet = || self.cells.iter().filter(|cell| cell.fill > 0.02);
        let (mut low, mut high) = (UVec3::MAX, UVec3::ZERO);
        for cell in wet() {
            let sample = soil.sample(cell.index);
            (low, high) = (low.min(sample), high.max(sample));
        }
        if low.x == u32::MAX {
            return Some(None);
        }
        let low = low.saturating_sub(UVec3::splat(3));
        let high = (high + 3).min(soil.size() - 1);
        let wide = high - low + 1;
        let id = |sample: UVec3| {
            let sample = sample - low;
            ((sample.z * wide.y + sample.y) * wide.x + sample.x) as usize
        };
        // Runs on into the soil beside it, so that no gap shows.
        let mut fills = vec![0.0_f32; wide.element_product() as usize];
        for cell in wet() {
            let sample = soil.sample(cell.index);
            let fill = cell.fill.min(1.0);
            for dz in 0..3 {
                for dx in 0..3 {
                    let next = sample + UVec3::new(dx, 0, dz) - UVec3::new(1, 0, 1);
                    if next == sample || !soil.open(next) {
                        fills[id(next)] = fills[id(next)].max(fill);
                    }
                }
            }
            let below = sample - UVec3::Y;
            if !soil.open(below) {
                fills[id(below)] = 1.0;
            }
        }
        let value = |sample: UVec3| {
            let dry = 0.5 - fills[id(sample)];
            // Flat against the glass.
            if soil.within(sample) { dry } else { dry.max(0.5) }
        };
        let surface = soil::surface(low + 1, high, value);
        Some(surface.map(|surface| {
            let points: Vec<_> = surface.points.iter().map(|&at| soil.low() + at * soil.cell).collect();
            let mut normals = vec![Vec3::ZERO; points.len()];
            for corners in surface.triangles.as_chunks::<3>().0 {
                let [a, b, c] = corners.map(|i| points[i as usize]);
                for &i in corners {
                    normals[i as usize] += (b - a).cross(c - a);
                }
            }
            for normal in &mut normals {
                *normal = normal.normalize_or(Vec3::Y);
            }
            let still = vec![Vec2::ZERO; points.len()];
            Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
                .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
                .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, still)
                .with_inserted_indices(Indices::U32(surface.triangles))
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Hill, Terrain};

    fn ground(hills: Vec<Hill>) -> Soil {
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

    fn pool(soil: &Soil, height: f32, springs: &[Spring]) -> Pool {
        let size = Vec3::new(3.98, height, 1.98);
        let basin = Basin { middle: Vec3::ZERO, size, round: false, springs, gravity: 30.0 };
        Pool::new(&basin, Some(soil), |_| None)
    }

    fn total(pool: &Pool) -> f32 {
        pool.depth.iter().sum::<f32>() + pool.burrow.held()
    }

    #[test]
    fn still_water_stays_still() {
        let soil = ground(vec![Hill { at: [-1.0, 0.0], radius: 0.9, height: 0.6 }]);
        let mut pool = pool(&soil, 0.9, &[]);
        for _ in 0..120 {
            pool.step(1.0 / 30.0, Some(&soil));
        }
        assert!((pool.level(1.0, 0.0).unwrap() - 0.9).abs() < 0.002);
        assert_eq!(pool.level(-1.0, 0.0), None, "the hill stays dry");
        assert!(pool.flow(1.0, 0.2).length() < 0.01);
    }

    #[test]
    fn poured_water_runs_down_and_settles_level() {
        // A slope down into a hollow.
        let hills = vec![
            Hill { at: [-1.6, 0.0], radius: 1.8, height: 0.6 },
            Hill { at: [1.0, 0.0], radius: 0.8, height: -0.4 },
        ];
        let soil = ground(hills);
        let mut pool = pool(&soil, 0.3, &[]);
        let before = total(&pool);
        pool.pour(-1.4, 0.0, 0.06);
        let poured = 0.06 / (soil.cell * soil.cell);
        for _ in 0..600 {
            pool.step(1.0 / 60.0, Some(&soil));
            assert!(pool.depth.iter().all(|depth| depth.is_finite() && *depth >= -1e-4));
        }
        assert!((total(&pool) - before - poured).abs() < poured * 0.05, "water was lost");
        let level = pool.level(1.0, 0.0).expect("the hollow holds water");
        assert!(level > 0.32, "only up to {level}");
        for (x, z) in [(0.8, 0.0), (1.2, 0.1), (1.0, -0.2)] {
            assert!((pool.level(x, z).unwrap() - level).abs() < 0.01, "not level at {x}, {z}");
        }
        assert!(pool.level(-1.4, 0.0).is_none(), "the top has run dry");
    }

    #[test]
    fn a_splash_spreads_out_and_dies_down() {
        let soil = ground(vec![]);
        let mut pool = pool(&soil, 1.1, &[]);
        let before = total(&pool);
        pool.splash(0.0, 0.0, 0.1, 0.05);
        let far = |pool: &Pool| (pool.level(0.6, 0.0).unwrap() - 1.1).abs();
        let mut highest = 0.0_f32;
        for _ in 0..30 {
            pool.step(1.0 / 60.0, Some(&soil));
            highest = highest.max(far(&pool));
        }
        assert!(highest > 0.0005, "nothing arrived");
        for _ in 0..1500 {
            pool.step(1.0 / 60.0, Some(&soil));
        }
        assert!(far(&pool) < 0.002, "still {} high", far(&pool));
        assert!((total(&pool) - before).abs() < before * 0.001);
    }

    #[test]
    fn springs_feed_a_stream_without_making_water() {
        let hills = vec![Hill { at: [-1.4, 0.0], radius: 1.6, height: 0.7 }];
        let soil = ground(hills);
        let spring = Spring { at: [-1.2, 0.0], flow: 0.05 };
        let mut pool = pool(&soil, 0.75, &[spring]);
        let before = total(&pool);
        for _ in 0..900 {
            pool.step(1.0 / 30.0, Some(&soil));
        }
        assert!((total(&pool) - before).abs() < before * 0.02);
        assert!(pool.level(-1.2, 0.0).is_some(), "it is dry at the spring");
        assert!(pool.level(1.5, 0.5).is_some(), "the pool has run empty");
    }

    #[test]
    fn a_tunnel_that_opens_into_the_pool_fills_up() {
        let mut soil = ground(vec![Hill { at: [-1.0, 0.0], radius: 1.0, height: 0.5 }]);
        let mut pool = pool(&soil, 0.9, &[]);
        // Down from the hilltop, along below the pool, and up into it.
        let mut dig = |pool: &mut Pool, from: Vec3, to: Vec3| {
            for i in 0..=30 {
                let opened = soil.dig(from.lerp(to, i as f32 / 30.0), 0.06, true);
                pool.burrow.open(&opened, &soil);
            }
        };
        dig(&mut pool, Vec3::new(-1.0, 1.1, 0.0), Vec3::new(-1.0, 0.3, 0.0));
        dig(&mut pool, Vec3::new(-1.0, 0.3, 0.0), Vec3::new(0.8, 0.3, 0.0));
        for _ in 0..60 {
            pool.step(1.0 / 30.0, None);
        }
        assert_eq!(pool.burrow.held(), 0.0, "it was closed and dry");
        dig(&mut pool, Vec3::new(0.8, 0.3, 0.0), Vec3::new(0.8, 0.62, 0.0));
        let before = total(&pool);
        for _ in 0..600 {
            pool.step(1.0 / 30.0, Some(&soil));
        }
        assert!((total(&pool) - before).abs() < before * 0.01);
        let wet = |y: f32| pool.burrow.wet(Vec3::new(-1.0, y, 0.0), &soil);
        assert!(wet(0.3), "the bottom is dry");
        assert!(wet(0.7), "it hasn't risen in the shaft");
        assert!(!wet(1.03), "it rose above the pool");
        assert!(pool.burrow.changed_mesh(&soil).flatten().is_some());
    }
}
