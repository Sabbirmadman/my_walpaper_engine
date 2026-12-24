//! Water that obeys gravity. In the open it is a height in every column of the
//! ground, pushed towards wherever it stands lower, so it runs downhill, fills
//! hollows, falls over edges and carries waves. Inside tunnels it is a level in
//! every opened cell, which falls, spreads and rises under pressure. The two
//! flow into each other where a tunnel comes out under water.
//!
//! How much there should be can change. What is missing then stands in a store
//! beside the tank, from which the springs pour, and what is too much runs out
//! through a hole at the lowest place.

use std::{collections::VecDeque, sync::Arc};

use bevy::{
    asset::RenderAssetUsages, mesh::Indices, platform::collections::HashMap, prelude::*,
    render::render_resource::PrimitiveTopology,
};

use crate::{
    scene::Spring,
    soil::{self, Soil},
    tide::{HEADER, Orders, SPRINGS, Task},
};

/// Shallower than this counts as damp ground.
const FILM: f32 = 0.002;
/// Fuller than this, a cell passes on the pressure of the water above it.
const FULL: f32 = 0.97;
/// How wide the hole at the lowest place is, for a pool that is one wide.
const HOLE: f32 = 0.04;
/// How much of a hole's width a jet fills that squeezes through it.
const JET: f32 = 0.62;
/// How fast water seeps away through gravel with a drain under it.
const SEEP: f32 = 0.002;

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
    /// What passes across and along in one step, and which part of what wants
    /// to leave a column can. Only kept so that the room is used again.
    flows: [Vec<f32>; 3],
    gravity: f32,
    springs: Vec<Spring>,
    /// How much all springs bring together while water is missing.
    pump: f32,
    /// The water that is in the tank, and how much there should be.
    volume: f32,
    wanted: f32,
    /// How high it stands when it is full.
    top: f32,
    hole: Hole,
    /// Water that is falling through the air, which will come back. Only the
    /// graphics card lets water fall.
    aloft: f32,
    /// How many drops, bubbles and puffs of fog there are, and edges they fall
    /// from. Only the graphics card counts them.
    pub falling: [u32; 4],
    soil_version: u32,
    pub burrow: Burrow,
    /// Set when the graphics card moves the water. Then the numbers here are
    /// what it last said, and what has happened since.
    card: Option<Card>,
}

/// Where the water leaves the tank, and comes in when there is no spring.
#[derive(Default)]
struct Hole {
    /// Column in its middle, and how many columns it reaches from there.
    at: Vec2,
    reach: f32,
    columns: Vec<usize>,
}

/// What the card has not told yet.
struct Sent {
    /// The picture it was sent for.
    number: u32,
    /// What came or went in single columns.
    changes: Vec<(u32, f32)>,
    /// What came from the store.
    poured: f32,
}

#[derive(Default)]
struct Card {
    orders: Orders,
    steps: u32,
    /// How many pictures there have been.
    number: u32,
    /// The depth when the last changes were sent.
    before: Vec<f32>,
    sent: VecDeque<Sent>,
    /// What comes from the store in this picture.
    pouring: f32,
    /// The last picture in which the hole was open.
    drained: u32,
    new_ground: bool,
    /// So many seconds at most in one picture.
    longest: f32,
}

pub struct Basin<'a> {
    pub middle: Vec3,
    /// Width, depth of water and width the other way.
    pub size: Vec3,
    pub round: bool,
    pub springs: &'a [Spring],
    /// How much all springs bring together while the pool fills up, if that is
    /// more than usual.
    pub pump: Option<f32>,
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
            flows: Default::default(),
            gravity: basin.gravity,
            springs: Vec::new(),
            pump: 0.0,
            volume: 0.0,
            wanted: 0.0,
            top: 0.0,
            hole: Hole::default(),
            aloft: 0.0,
            falling: [0; 4],
            soil_version: 0,
            burrow: Burrow::default(),
            card: None,
        };
        for i in 0..columns {
            let at = pool.place(i);
            pool.walled[i] = pool.outside(at) > 0.0;
            let ground = soil.map_or(basin.middle.y, |soil| soil.height(at.x, at.y));
            pool.stones[i] = stone(Vec3::new(at.x, ground, at.y)).unwrap_or(f32::MIN);
        }
        pool.find_floor(soil);
        pool.want(Some(basin));
        pool.stand_at(pool.top);
        pool
    }

    /// Whether this is the place for the water of a basin, however high.
    pub fn is_for(&self, basin: &Basin) -> bool {
        self.is_there()
            && self.middle == basin.middle.xz()
            && self.half == basin.size.xz() / 2.0
            && self.round == basin.round
    }

    /// Changes how much water there should be. It takes its time to come and go.
    pub fn want(&mut self, basin: Option<&Basin>) {
        if let Some(basin) = basin {
            self.springs = basin.springs.to_vec();
            let usual = basin.springs.iter().map(|spring| spring.flow.max(0.0)).sum();
            self.pump = basin.pump.unwrap_or(0.0).max(usual);
            self.top = basin.middle.y + basin.size.y;
        }
        self.wanted = if basin.is_some() { self.room_below(self.top) } else { 0.0 };
        self.find_hole();
    }

    /// Lets the water stand level, as if it had always been there.
    pub fn stand_at(&mut self, level: f32) {
        for i in 0..self.depth.len() {
            self.depth[i] = if self.walled[i] { 0.0 } else { (level - self.floor[i]).max(0.0) };
        }
        self.volume = self.depth.iter().sum();
    }

    /// How much water fits below a level, in columns' depths.
    fn room_below(&self, level: f32) -> f32 {
        let open = self.floor.iter().zip(&self.walled).filter(|(_, walled)| !**walled);
        open.map(|(floor, _)| (level - floor).max(0.0)).sum()
    }

    fn find_hole(&mut self) {
        let open = (0..self.floor.len()).filter(|&i| !self.walled[i]);
        let Some(lowest) = open.min_by(|&a, &b| self.floor[a].total_cmp(&self.floor[b])) else { return };
        let wide = self.wide.x as usize;
        let at = Vec2::new((lowest % wide) as f32, (lowest / wide) as f32);
        let reach = (HOLE * (self.half.x * self.half.y * 4.0).sqrt() / self.cell).max(1.5);
        let is_near = |i: &usize| Vec2::new((i % wide) as f32, (i / wide) as f32).distance(at) <= reach;
        let columns = (0..self.floor.len()).filter(is_near).filter(|&i| !self.walled[i]).collect();
        self.hole = Hole { at, reach, columns };
    }

    /// Whether water is still coming or going.
    pub fn is_changing(&self) -> bool {
        self.is_there() && (self.wanted - self.volume).abs() > self.speck()
    }

    /// So little water that it doesn't matter, in columns' depths.
    fn speck(&self) -> f32 {
        1e-4 * self.depth.len() as f32
    }

    /// Whether there is no water, and none on its way.
    pub fn is_dry(&self) -> bool {
        self.wanted <= 0.0 && self.volume <= 0.0
    }

    /// How high the water stands above its lowest place.
    pub fn stands(&self) -> f32 {
        let wide = self.wide.x as usize;
        let i = self.hole.at.y as usize * wide + self.hole.at.x as usize;
        self.floor.get(i).map_or(f32::MIN, |floor| floor + self.depth[i])
    }

    /// Takes over how far another pool in the same place has filled up.
    pub fn go_on_from(&mut self, other: &Pool) {
        let is_same = (self.middle, self.half, self.round) == (other.middle, other.half, other.round);
        if is_same && self.is_there() && other.is_filling() && other.is_changing() {
            self.stand_at(other.stands().min(self.top));
        }
    }

    /// How high it stands when it is full.
    pub fn top(&self) -> f32 {
        self.top
    }

    fn is_open(&self) -> bool {
        self.volume - self.wanted > 0.0 && !self.is_filling()
    }

    fn is_filling(&self) -> bool {
        self.wanted > self.volume
    }

    /// How much comes out of the store now, in columns' depths. From the hole it
    /// only comes with what the store stands higher than the pool.
    fn pours(&self, seconds: f32) -> f32 {
        let flow = if self.pump > 0.0 {
            self.pump
        } else {
            let higher = (self.top - self.stands()).max(0.01);
            let area = self.hole.columns.len() as f32 * self.cell * self.cell;
            JET * area * (2.0 * self.gravity * higher).sqrt()
        };
        (flow * seconds / (self.cell * self.cell)).clamp(0.0, (self.wanted - self.volume).max(0.0))
    }

    /// Lets water in or out, where the processor moves it.
    fn exchange(&mut self, seconds: f32) {
        if self.is_filling() {
            let amount = self.pours(seconds);
            self.volume += amount;
            if self.pump > 0.0 {
                let all: f32 = self.springs.iter().map(|spring| spring.flow.max(0.0)).sum();
                for spring in self.springs.clone() {
                    let part = spring.flow.max(0.0) / all;
                    self.add(spring.at[0], spring.at[1], amount * part * self.cell * self.cell);
                }
            } else {
                for &i in &self.hole.columns {
                    self.depth[i] += amount / self.hole.columns.len() as f32;
                }
            }
        } else if self.is_open() {
            // As fast as the water above it presses.
            let pull = JET * (2.0 * self.gravity).sqrt() * seconds;
            for &i in &self.hole.columns {
                let depth = self.depth[i];
                self.depth[i] = (depth - pull * depth.sqrt()).max(0.0);
            }
            if self.wanted <= 0.0 {
                for depth in &mut self.depth {
                    *depth = (*depth - SEEP * seconds).max(0.0);
                }
            }
            self.volume = self.held();
            self.dry_up();
        } else {
            self.spring(seconds);
        }
    }

    /// All the water that is in the tank now, in columns' depths.
    fn held(&self) -> f32 {
        let on_its_way: f32 =
            self.card.iter().flat_map(|card| &card.sent).map(|sent| sent.poured).sum::<f32>();
        self.depth.iter().sum::<f32>() + self.burrow.held() + self.aloft + on_its_way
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
        self.wanted += amount / (self.cell * self.cell);
    }

    /// The columns that something poured in here spreads over.
    fn near(&self, x: f32, z: f32) -> Vec<usize> {
        (-3..=3)
            .flat_map(|dz| (-3..=3).map(move |dx| Vec2::new(dx as f32, dz as f32)))
            .filter(|step| step.length() <= 2.5)
            .filter_map(|step| self.column(x + step.x * self.cell, z + step.y * self.cell))
            .collect()
    }

    fn add(&mut self, x: f32, z: f32, amount: f32) {
        let near = self.near(x, z);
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
        if let Some(mut card) = self.card.take() {
            self.step_beside_the_card(seconds, &mut card);
            self.card = Some(card);
            return;
        }
        let deepest = self.depth.iter().copied().fold(0.05, f32::max);
        // A wave may not pass a whole column in one step, or they pile up into
        // spikes. When pictures come slowly, the water runs slower instead.
        let fine = self.cell / ((self.gravity * deepest).sqrt() * 1.7);
        let seconds = seconds.min(fine * 16.0);
        let steps = (seconds / fine).ceil().max(1.0);
        let part = seconds / steps;
        for _ in 0..steps as u32 {
            self.exchange(part);
            self.push(part);
            self.run(part);
        }
        self.run_burrow(seconds);
        self.settle(seconds);
    }

    /// Whether there is a place for water at all.
    pub fn is_there(&self) -> bool {
        !self.depth.is_empty()
    }

    /// Gives the graphics card the work of moving the water from now on. Says
    /// how deep it stands.
    pub fn hand_over(&mut self) -> Vec<f32> {
        self.card = Some(Card { before: self.depth.clone(), new_ground: true, longest: 0.1, ..default() });
        self.depth.clone()
    }

    /// What is left to do here when the card moves the water: the tunnels, and
    /// saying how it should go on.
    fn step_beside_the_card(&mut self, seconds: f32, card: &mut Card) {
        let deepest = self.depth.iter().copied().fold(0.05, f32::max);
        let fine = self.cell / ((self.gravity * deepest).sqrt() * 1.7);
        let seconds = seconds.min(fine * 16.0);
        card.longest = (fine * 16.0).min(0.1);
        let steps = ((seconds / fine).ceil().max(1.0) as u32).next_multiple_of(2);
        let step = seconds / steps as f32;
        // Where there is nothing, nothing moves.
        let still = self.is_dry() && self.depth.iter().all(|&depth| depth <= 0.0);
        let mut orders =
            Orders { wide: self.wide, cell: self.cell, gravity: self.gravity, step, seconds, ..default() };
        let stored: f32 = self.depth.iter().map(|&depth| (depth - 0.08).max(0.0)).sum();
        let (filling, open) = (self.is_filling(), self.is_open());
        let poured = if filling { self.pours(seconds) } else { 0.0 };
        let all: f32 = self.springs.iter().map(|spring| spring.flow.max(0.0)).sum();
        card.pouring = 0.0;
        for spring in self.springs.iter().take(if open && self.wanted <= 0.0 { 0 } else { SPRINGS }) {
            let taken = if filling {
                poured / steps as f32 * spring.flow.max(0.0) / all.max(1e-9)
            } else {
                (spring.flow * step / (self.cell * self.cell)).min(stored * 0.2)
            };
            let near = self.near(spring.at[0], spring.at[1]).len();
            if taken <= 0.0 || near == 0 {
                continue;
            }
            let at = ((Vec2::from(spring.at) - self.low) / self.cell).round();
            orders.spring[orders.springs as usize] = at.extend(taken / near as f32).extend(2.51);
            orders.springs += 1;
            if filling {
                card.pouring += taken * steps as f32;
            } else {
                orders.pumped += taken / stored;
            }
        }
        if filling && self.pump <= 0.0 && !self.hole.columns.is_empty() {
            let each = poured / steps as f32 / self.hole.columns.len() as f32;
            orders.spring[0] = self.hole.at.extend(each).extend(self.hole.reach);
            orders.springs = 1;
            card.pouring = poured;
        }
        if open {
            let pull = JET * (2.0 * self.gravity).sqrt() * step;
            orders.hole = self.hole.at.extend(self.hole.reach).extend(pull);
            orders.seep = if self.wanted <= 0.0 { SEEP * step } else { 0.0 };
            // This is the picture that these orders are for.
            card.drained = card.number + 1;
        } else {
            orders.missing = self.missing(seconds, card);
        }
        (card.orders, card.steps) = (orders, if still { 0 } else { steps });
        self.run_burrow(seconds);
    }

    fn run_burrow(&mut self, seconds: f32) {
        let mut burrow = std::mem::take(&mut self.burrow);
        for _ in 0..3 {
            burrow.run(self);
        }
        burrow.press(self, seconds);
        self.burrow = burrow;
    }

    /// Everything that happened to the water since the last time, for the card.
    pub fn task(&mut self) -> Option<Task> {
        let card = self.card.as_mut()?;
        card.number += 1;
        let number = card.number;
        card.orders.number = number;
        let mut change = vec![0.0; self.depth.len()];
        let mut sent = Vec::new();
        for (i, (now, before)) in self.depth.iter().zip(&card.before).enumerate() {
            if now != before {
                change[i] = now - before;
                sent.push((i as u32, now - before));
            }
        }
        card.before.clone_from(&self.depth);
        let poured = std::mem::take(&mut card.pouring);
        self.volume += poured;
        card.sent.push_back(Sent { number, changes: sent, poured });
        let ground = std::mem::take(&mut card.new_ground).then(|| {
            let walled = self.walled.iter().map(|&walled| if walled { 1.0 } else { 0.0 });
            Arc::new(
                self.floor
                    .iter()
                    .copied()
                    .zip(walled)
                    .map(|(floor, walled)| Vec2::new(floor, walled))
                    .collect(),
            )
        });
        let task = Task {
            orders: card.orders.clone(),
            steps: card.steps,
            change: Arc::new(change),
            ground,
            ..default()
        };
        // Until the next step the water stands still.
        card.steps = 0;
        (card.orders.missing, card.orders.pumped, card.orders.springs) = (0.0, 0.0, 0);
        (card.orders.hole, card.orders.seep) = (Vec4::ZERO, 0.0);
        Some(task)
    }

    /// The card says how the water stood a few pictures ago. What was sent
    /// after that is still on its way, so it is added here.
    pub fn hear(&mut self, told: &[u8]) {
        let Some(card) = &mut self.card else { return };
        let number =
            |at: usize| told.get(at * 4..at * 4 + 4).map(|n| f32::from_le_bytes([n[0], n[1], n[2], n[3]]));
        let size = (HEADER + self.depth.len() * 3) * 4;
        let Some(until) = number(0).filter(|_| told.len() == size) else { return };
        // Nothing has been moved yet.
        if until < 1.0 {
            return;
        }
        let drained = card.drained;
        card.sent.retain(|sent| sent.number > until as u32);
        self.aloft = number(1).unwrap_or(0.0);
        self.falling = std::array::from_fn(|n| number(2 + n).unwrap_or(0.0) as u32);
        for (i, column) in told[HEADER * 4..].as_chunks::<12>().0.iter().enumerate() {
            let [depth, across, along] =
                std::array::from_fn(|n| f32::from_le_bytes(std::array::from_fn(|byte| column[n * 4 + byte])));
            (self.depth[i], self.across[i], self.along[i]) = (depth, across, along);
        }
        for sent in &card.sent {
            for &(i, change) in &sent.changes {
                self.depth[i as usize] = (self.depth[i as usize] + change).max(0.0);
            }
        }
        card.before.clone_from(&self.depth);
        // Only the card knows how much has run out.
        if until as u32 <= drained {
            self.volume = self.held();
            self.dry_up();
        }
    }

    /// Wipes away the last film. What stands in tunnels stays there.
    fn dry_up(&mut self) {
        let left = self.depth.iter().sum::<f32>() + self.aloft;
        if self.wanted > 0.0 || left > self.speck() {
            return;
        }
        self.depth.fill(0.0);
        self.across.fill(0.0);
        self.along.fill(0.0);
        self.volume = 0.0;
    }

    /// All the water there is, wherever it is, in columns' depths.
    #[cfg(test)]
    pub fn total(&self) -> f32 {
        self.held()
    }

    /// Ground or stone under the water here.
    pub fn floor_at(&self, x: f32, z: f32) -> Option<f32> {
        self.column(x, z).map(|i| self.floor[i])
    }

    /// Where the walls stand: their middle, half of the width, and whether they
    /// are round.
    pub fn walls(&self) -> (Vec2, Vec2, bool) {
        (self.middle, self.half, self.round)
    }

    /// The water runs for no longer than this in one picture.
    pub fn longest(&self) -> f32 {
        self.card.as_ref().map_or(0.1, |card| card.longest)
    }

    pub fn cell(&self) -> f32 {
        self.cell
    }

    /// Water in the tank that it always comes back to, in columns' depths.
    pub fn total_volume(&self) -> f32 {
        self.wanted
    }

    /// How much water there is, and how much there should be.
    pub fn amounts(&self) -> (f32, f32) {
        let area = self.cell * self.cell;
        (self.held() * area, self.wanted * area)
    }

    /// How much more or less water there is than there should be, of one.
    pub fn drift(&self) -> f32 {
        self.held() / self.volume.max(1e-6) - 1.0
    }

    /// The lowest and the highest place of the ground.
    pub fn reach(&self) -> (Vec3, Vec3) {
        let far = (self.wide - 1).as_vec2() * self.cell;
        let lowest = self.floor.iter().copied().fold(f32::MAX, f32::min) - 2.0 * self.cell;
        let highest = self.floor.iter().copied().fold(f32::MIN, f32::max);
        (
            Vec3::new(self.low.x, lowest, self.low.y),
            Vec3::new(self.low.x + far.x, highest, self.low.y + far.y),
        )
    }

    /// Columns along x and z, and the middle of the first one.
    pub fn grid(&self) -> (UVec2, Vec2) {
        (self.wide, self.low)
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
        if let Some(card) = &mut self.card {
            card.new_ground = true;
        }
    }

    /// Pumps water round from where it is deep to where it comes out.
    fn spring(&mut self, seconds: f32) {
        for i in 0..self.springs.len() {
            let spring = self.springs[i].clone();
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
        let count = self.depth.len();
        for (speeds, before) in [(&mut self.across, 1), (&mut self.along, wide)] {
            // Columns and the ones before them, side by side, so that the
            // processor can work on several at once.
            let here = self.depth[before..].iter().zip(&self.floor[before..]).zip(&self.walled[before..]);
            let there = self.depth[..count - before].iter().zip(&self.floor).zip(&self.walled);
            for ((speed, ((&here, &floor), &wall)), ((&there, &floor_last), &wall_last)) in
                speeds[before..].iter_mut().zip(here).zip(there)
            {
                let (level, level_last) = (floor + here, floor_last + there);
                let closed = wall | wall_last | ((here <= 0.0) & (there <= 0.0));
                // Dry ground that stands higher is a shore.
                let shore = ((here < FILM) & (floor > level_last)) | ((there < FILM) & (floor_last > level));
                let faster = (*speed + (level_last - level) * pull) * slow;
                // Thin water drags along the ground.
                let drag = 1.0 + seconds * (0.02 * faster.abs() + 0.004) / here.max(there).max(0.004);
                let moving = (faster / drag).max(-limit).min(limit);
                *speed = if closed | shore { 0.0 } else { moving };
            }
        }
    }

    /// Moves the water at those speeds, without losing a drop.
    fn run(&mut self, seconds: f32) {
        let wide = self.wide.x as usize;
        let part = seconds / self.cell;
        let count = self.depth.len();
        let [across, along, share] = &mut self.flows;
        for flows in [&mut *across, &mut *along, &mut *share] {
            flows.clear();
            flows.resize(count, 0.0);
        }
        // How much passes between each column and the one before it.
        for (flows, speeds, before) in [(&mut *across, &self.across, 1), (&mut *along, &self.along, wide)] {
            let here = self.depth[before..].iter().zip(&self.floor[before..]);
            let there = self.depth[..count - before].iter().zip(&self.floor);
            for (((flow, &speed), (&here, &floor)), (&there, &floor_last)) in
                flows[before..].iter_mut().zip(&speeds[before..]).zip(here).zip(there)
            {
                let sill = floor.max(floor_last);
                let (depth, from) = if speed > 0.0 { (there, floor_last) } else { (here, floor) };
                *flow = speed * (from + depth - sill).max(0.0).min(depth) * part;
            }
        }
        // No column can give more than it has. Then all shares are smaller.
        for i in 0..count {
            let after = |flows: &[f32], step: usize| flows.get(i + step).map_or(0.0, |flow| flow.max(0.0));
            let leaving =
                (-across[i]).max(0.0) + (-along[i]).max(0.0) + after(across, 1) + after(along, wide);
            let had = self.depth[i].max(0.0);
            share[i] = if leaving > had { had / leaving } else { 1.0 };
        }
        for (flows, before) in [(across, 1), (along, wide)] {
            for i in before..count {
                let flow = flows[i];
                if flow != 0.0 {
                    let amount = flow * if flow > 0.0 { share[i - before] } else { share[i] };
                    self.depth[i - before] -= amount;
                    self.depth[i] += amount;
                }
            }
        }
        // What rounding leaves below nothing.
        for depth in &mut self.depth {
            *depth = depth.max(0.0);
        }
    }

    /// Puts back what has soaked away or dried up.
    fn settle(&mut self, seconds: f32) {
        if self.is_open() {
            return;
        }
        let missing = self.missing(seconds, &Card::default());
        for depth in self.depth.iter_mut().filter(|depth| **depth > 0.05) {
            *depth += missing;
        }
    }

    /// What every column with some depth should get back now.
    fn missing(&self, seconds: f32, card: &Card) -> f32 {
        // While a step is made the card is not in its place.
        let now = self.held() + card.sent.iter().map(|sent| sent.poured).sum::<f32>();
        let wet = self.depth.iter().filter(|depth| **depth > 0.05).count();
        ((self.volume - now) * (seconds * 0.5).min(1.0) / wet.max(1) as f32).clamp(-0.01, 0.01)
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

    /// The surface and the sides that show through the glass. The shader puts
    /// each point at its height: UV_0 is the column it belongs to, and UV_1 says
    /// whether it is on the surface (0), or at the foot (1) or head (2) of a side.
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
        let count = self.depth.len();
        let mut points = Vec::with_capacity(count + 1200);
        let mut normals = vec![Vec3::Y; count];
        let mut columns = Vec::with_capacity(count + 1200);
        let mut kinds = vec![Vec2::ZERO; count];
        for i in 0..count {
            let at = self.inside(self.place(i));
            points.push(Vec3::new(at.x, 0.0, at.y));
            columns.push(UVec2::new(i as u32 % wide, i as u32 / wide).as_vec2());
        }
        for (at, face) in self.rim() {
            // Just inside, where the drawn heights are the water's own.
            let near = at - face * self.cell * 1.1;
            for kind in [1.0, 2.0] {
                points.push(Vec3::new(at.x, 0.0, at.y));
                normals.push(Vec3::new(face.x, 0.0, face.y));
                columns.push((near - self.low) / self.cell);
                kinds.push(Vec2::new(kind, 0.0));
            }
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, points);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, columns);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, kinds);
        mesh
    }

    /// Columns along x and z, and how wide one is.
    pub fn columns(&self) -> Vec3 {
        self.wide.as_vec2().extend(self.cell)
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
        let basin = Basin { middle: Vec3::ZERO, size, round: false, springs, pump: None, gravity: 30.0 };
        Pool::new(&basin, Some(soil), |_| None)
    }

    fn total(pool: &Pool) -> f32 {
        pool.total()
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

    /// Runs until the water has come or gone, and says how many seconds it took.
    fn wait(pool: &mut Pool, soil: &Soil) -> f32 {
        for i in 0..30 * 600 {
            if !pool.is_changing() {
                return i as f32 / 30.0;
            }
            pool.step(1.0 / 30.0, Some(soil));
            assert!(pool.depth.iter().all(|depth| depth.is_finite() && *depth >= 0.0));
            let off = (pool.held() - pool.volume).abs();
            assert!(off < 0.002 * pool.wanted.max(1000.0), "{off} more or less than came and went");
        }
        panic!("it never ends: {} of {}", pool.volume, pool.wanted);
    }

    fn hollow() -> Soil {
        // A hollow, and another one that the hole is not in.
        ground(vec![
            Hill { at: [-1.4, 0.0], radius: 1.6, height: 0.7 },
            Hill { at: [1.2, 0.0], radius: 0.7, height: -0.35 },
            Hill { at: [-0.2, 0.7], radius: 0.25, height: -0.12 },
        ])
    }

    #[test]
    fn a_pool_runs_out_and_its_springs_fill_it_again() {
        let soil = hollow();
        let springs = [Spring { at: [-1.2, 0.0], flow: 0.05 }];
        let mut pool = pool(&soil, 0.75, &springs);
        let full = total(&pool);
        assert!(!pool.is_changing(), "it opens full");
        pool.want(None);
        pool.step(1.0 / 30.0, Some(&soil));
        assert!(pool.is_changing() && total(&pool) > full * 0.98, "it is gone at once");
        let gone = wait(&mut pool, &soil);
        assert!(pool.is_dry() && total(&pool) == 0.0, "{} is left", total(&pool));
        assert!(gone > 5.0, "gone after {gone} s");

        let basin = Basin {
            middle: Vec3::ZERO,
            size: Vec3::new(3.98, 0.75, 1.98),
            round: false,
            springs: &springs,
            pump: None,
            gravity: 30.0,
        };
        assert!(pool.is_for(&basin));
        pool.want(Some(&basin));
        for _ in 0..90 {
            pool.step(1.0 / 30.0, Some(&soil));
        }
        assert!(pool.level(-1.2, 0.0).is_some(), "nothing comes from the spring");
        let poured = 3.0 * 0.05 / (pool.cell * pool.cell);
        assert!((total(&pool) - poured).abs() < poured * 0.05, "the pump brings something else");
        let took = 3.0 + wait(&mut pool, &soil);
        let expected = full * pool.cell * pool.cell / 0.05;
        assert!((took - expected).abs() < expected * 0.05, "{took} s and not {expected}");
        for _ in 0..600 {
            pool.step(1.0 / 30.0, Some(&soil));
        }
        assert!((total(&pool) - full).abs() < full * 0.005, "{} instead of {full}", total(&pool));
        assert!((pool.level(1.2, 0.0).unwrap() - 0.75).abs() < 0.03);
    }

    #[test]
    fn without_a_spring_it_comes_from_below() {
        let soil = hollow();
        let mut pool = pool(&soil, 0.75, &[]);
        let full = total(&pool);
        pool.stand_at(f32::MIN);
        assert_eq!(total(&pool), 0.0);
        pool.step(1.0 / 30.0, Some(&soil));
        assert!(pool.stands() > pool.floor_at(1.2, 0.0).unwrap(), "it doesn't start at the lowest place");
        wait(&mut pool, &soil);
        for _ in 0..900 {
            pool.step(1.0 / 30.0, Some(&soil));
        }
        assert!((total(&pool) - full).abs() < full * 0.005);
        assert!((pool.level(1.2, 0.0).unwrap() - 0.75).abs() < 0.01);
    }

    #[test]
    fn a_lower_level_is_reached_and_kept() {
        let soil = hollow();
        let mut pool = pool(&soil, 0.75, &[]);
        let size = Vec3::new(3.98, 0.5, 1.98);
        let basin = Basin { middle: Vec3::ZERO, size, round: false, springs: &[], pump: None, gravity: 30.0 };
        pool.want(Some(&basin));
        wait(&mut pool, &soil);
        for _ in 0..900 {
            pool.step(1.0 / 30.0, Some(&soil));
        }
        let level = pool.level(1.2, 0.0).unwrap();
        assert!((level - 0.5).abs() < 0.02, "it stands at {level}");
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

    /// `cargo test how_long -- --ignored --nocapture`
    #[test]
    #[ignore = "only measures"]
    fn how_long_a_step_takes() {
        let soil = ground(vec![Hill { at: [-1.4, 0.0], radius: 1.6, height: 0.7 }]);
        let mut pool = pool(&soil, 0.75, &[Spring { at: [-1.2, 0.0], flow: 0.05 }]);
        let mut best = f32::MAX;
        for _ in 0..400 {
            let since = std::time::Instant::now();
            pool.step(1.0 / 60.0, Some(&soil));
            best = best.min(since.elapsed().as_secs_f32() * 1000.0);
        }
        println!("{} columns, {best:.2} ms at best", pool.depth.len());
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
