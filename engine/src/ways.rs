//! Looks ahead for an animal on foot: what it can't get over, and the way
//! around that. The ground is felt out only where a way might go, with the
//! animal's own size, so nothing has to be prepared or kept up to date.

use std::{
    cmp::{Ordering, Reverse},
    collections::BinaryHeap,
};

use bevy::{
    platform::collections::{HashMap, HashSet},
    prelude::*,
};
use rapier3d::prelude::RigidBodyHandle;

use crate::physics::{Build, FIXED, Physics};

/// Most places it feels out before it settles for the nearest it found.
const MOST: usize = 1400;

/// How much ground may rise for each step along it, which is what feet still
/// hold on to.
const STEEP: f32 = 1.0;
/// And what it goes straight up or down without looking for a better way.
const GENTLE: f32 = 0.7;
/// How many times its length a way may be longer, to keep out of places where
/// nose or tail would touch something.
const TIGHT: f32 = 3.0;

/// What gets over what.
#[derive(Clone, Copy, Debug)]
pub struct Walker {
    pub body: RigidBodyHandle,
    pub build: Build,
    /// Highest it gets up from one place to the next, by step or leap, and down.
    pub up: f32,
    pub down: f32,
    /// Heights of ground that it may go on.
    pub heights: [f32; 2],
    /// It keeps inside of this, seen from above.
    pub area: [Vec2; 2],
}

#[derive(Debug, Default)]
pub struct Way {
    /// Where it has to turn, as places on the ground. The last one is the end.
    pub points: Vec<Vec3>,
    /// Whether the end is as near as it was asked to be.
    pub arrives: bool,
    /// Whether nose and tail are clear of everything there.
    pub roomy: bool,
}

/// Why it can't be somewhere: that place is taken or outside, or it only can't
/// get up or down to it from where it came.
#[derive(Clone, Copy, PartialEq)]
enum Shut {
    Always,
    FromHere,
}

struct Place {
    ground: f32,
    /// Whether it can stand there, but not turn round.
    tight: bool,
    cost: f32,
    from: IVec2,
    done: bool,
}

struct Next {
    guess: f32,
    cell: IVec2,
}

impl PartialEq for Next {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for Next {}
impl PartialOrd for Next {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Next {
    fn cmp(&self, other: &Self) -> Ordering {
        self.guess.total_cmp(&other.guess).then_with(|| self.cell.to_array().cmp(&other.cell.to_array()))
    }
}

impl Walker {
    /// A little more than its body, so that it doesn't brush along everything.
    fn wide(&self) -> f32 {
        self.build.radius * 1.2
    }

    /// What it steps over without noticing.
    fn step(&self) -> f32 {
        self.build.radius * 0.5
    }

    /// How far its nose and tail reach, if it is longer than wide.
    fn reach(&self) -> Option<f32> {
        (self.build.half > self.build.radius * 0.5).then_some(self.build.half + self.build.radius)
    }

    /// The ground here, if it can get there from ground at that height and has
    /// room to stand, and whether it could only turn round by touching something.
    fn stand(
        &self,
        physics: &Physics,
        at: Vec2,
        before: f32,
        far: f32,
        steep: f32,
        goal: Vec2,
    ) -> Result<(f32, bool), Shut> {
        if at.clamp(self.area[0], self.area[1]) != at {
            return Err(Shut::Always);
        }
        let up = self.up.max(far * steep);
        let top = before + up + 0.01;
        let deep = up + self.down.max(far * steep) + 0.02;
        let ground = physics.below(at.extend(top).xzy(), deep, FIXED).ok_or(Shut::FromHere)?;
        let allowed = ground.up.y > 0.66
            && ground.height < top - 0.005
            && (self.heights[0]..=self.heights[1]).contains(&ground.height);
        if !allowed {
            return Err(Shut::FromHere);
        }
        // On a slope the ground beside it comes nearer.
        let middle = at.extend(ground.height + self.step() + self.wide() / ground.up.y).xzy();
        if !physics.has_room(self.body, self.wide(), middle, goal) {
            return Err(Shut::Always);
        }
        let tight = self.reach().is_some_and(|reach| {
            let thick = self.build.radius * 0.5;
            let middle = at.extend(ground.height).xzy() + ground.up * (self.step() + thick * 2.0);
            !physics.has_room_to_turn(self.body, [reach, thick], middle, ground.up, goal)
        });
        Ok((ground.height, tight))
    }

    /// Whether ground that rises from here to there is a slope that it can walk
    /// up, and not the upright side of a rock.
    fn is_slope(&self, physics: &Physics, from: Vec3, to: Vec3) -> bool {
        if to.y - from.y <= self.up {
            return true;
        }
        let half = (from + to) / 2.0;
        let most = self.up.max(from.xz().distance(to.xz()) * 0.5 * STEEP * 1.3);
        let ground = physics.below(half.with_y(to.y + self.up), (to.y - from.y) + self.up * 2.0, FIXED);
        ground.is_some_and(|ground| ground.height - from.y <= most && to.y - ground.height <= most)
    }

    /// Whether it could turn round at a place on or a little above the ground.
    fn can_turn(&self, physics: &Physics, at: Vec3) -> bool {
        let deep = self.up + self.down;
        let Some(ground) = physics.below(at + Vec3::Y * self.up, deep, FIXED) else { return false };
        // Somewhere it has nothing to eat or meet, so nothing is left out.
        let nowhere = Vec2::splat(f32::MAX);
        self.stand(physics, at.xz(), ground.height, 0.01, STEEP, nowhere).is_ok_and(|(_, tight)| !tight)
    }

    fn cell(&self) -> f32 {
        // Never so wide that something could be missed between two of them.
        (self.build.radius * 1.5).clamp(0.04, 0.2)
    }

    /// Whether it can go straight from one place on the ground to another, and
    /// if it matters, without brushing past anything on the way.
    pub fn straight(&self, physics: &Physics, from: Vec3, to: Vec2, goal: Vec2, roomy: bool) -> bool {
        let far = from.xz().distance(to);
        let steps = (far / self.cell()).ceil().max(1.0);
        let mut ground = from.y;
        (1..=steps as u32).all(|i| {
            let at = from.xz().lerp(to, i as f32 / steps);
            let next = self.stand(physics, at, ground, far / steps, GENTLE, goal);
            let Ok((height, tight)) = next else { return false };
            let before = from.xz().lerp(to, (i - 1) as f32 / steps).extend(ground).xzy();
            if !self.is_slope(physics, before, at.extend(height).xzy()) {
                return false;
            }
            ground = height;
            // It has to leave where it is and get to what it wants anyway.
            let ends = self.reach().unwrap_or(0.0) * 1.2;
            !roomy || !tight || at.distance(from.xz()) < ends || at.distance(goal) < ends * 1.5
        })
    }

    /// The way from where it stands to within `near` of the goal, or to the
    /// nearest place that it can get to.
    pub fn find(&self, physics: &Physics, from: Vec3, goal: Vec3, near: f32) -> Way {
        let goal_height = goal.y;
        let goal = goal.xz();
        let whole = from.xz().distance(goal);
        let short = goal.lerp(from.xz(), (near * 0.9 / whole.max(0.001)).min(1.0));
        if self.straight(physics, from, short, goal, true) {
            let roomy = self.can_turn(physics, goal.extend(goal_height).xzy());
            return Way { points: vec![goal.extend(goal_height).xzy()], arrives: true, roomy };
        }
        let size = self.cell();
        let spot = |cell: IVec2| from.xz() + cell.as_vec2() * size;
        let guess = |cell: IVec2| (spot(cell).distance(goal) - near).max(0.0);
        let mut places = HashMap::new();
        let mut open = BinaryHeap::new();
        let start = Place { ground: from.y, tight: false, cost: 0.0, from: IVec2::ZERO, done: false };
        places.insert(IVec2::ZERO, start);
        let mut shut = HashSet::new();
        open.push(Reverse(Next { guess: guess(IVec2::ZERO), cell: IVec2::ZERO }));
        let mut best = (guess(IVec2::ZERO), IVec2::ZERO);
        let mut felt = 0;
        while let Some(Reverse(Next { cell, .. })) = open.pop() {
            let Some(place) = places.get_mut(&cell) else { continue };
            if place.done {
                continue;
            }
            place.done = true;
            let (ground, cost) = (place.ground, place.cost);
            let left = guess(cell);
            if left < best.0 {
                best = (left, cell);
            }
            if left <= size * 0.5 || felt > MOST {
                break;
            }
            for way in 0..8 {
                let turn = IVec2::new([1, 1, 0, -1, -1, -1, 0, 1][way], [0, 1, 1, 1, 0, -1, -1, -1][way]);
                let to = cell + turn;
                let far = turn.as_vec2().length() * size;
                let known = places.get(&to);
                if shut.contains(&to) || known.is_some_and(|known| known.done) {
                    continue;
                }
                let next = if let Some(known) = known {
                    let climb = known.ground - ground;
                    let fits = climb <= self.up.max(far * STEEP) && -climb <= self.down.max(far * STEEP);
                    if fits { Ok((known.ground, known.tight)) } else { Err(Shut::FromHere) }
                } else {
                    felt += 1;
                    self.stand(physics, spot(to), ground, far, STEEP, goal)
                };
                let (next, tight) = match next {
                    Ok(next) => next,
                    Err(why) => {
                        if why == Shut::Always {
                            shut.insert(to);
                        }
                        continue;
                    }
                };
                // Rather farther than up and down steep places.
                let brushes = if tight { far * TIGHT } else { 0.0 };
                let cost = cost + far + (next - ground).abs() * 2.0 + brushes;
                if places.get(&to).is_some_and(|known| known.cost <= cost) {
                    continue;
                }
                let [here, there] = [spot(cell).extend(ground), spot(to).extend(next)].map(Vec3::xzy);
                if !self.is_slope(physics, here, there) {
                    continue;
                }
                places.insert(to, Place { ground: next, tight, cost, from: cell, done: false });
                open.push(Reverse(Next { guess: cost + guess(to) * 1.15, cell: to }));
            }
        }
        let arrives = best.0 <= size * 0.5;
        let on =
            |cell: IVec2| spot(cell).extend(places.get(&cell).map_or(from.y, |place| place.ground)).xzy();
        let mut cells = vec![best.1];
        while let Some(place) = places.get(&cells[cells.len() - 1])
            && cells[cells.len() - 1] != IVec2::ZERO
        {
            cells.push(place.from);
        }
        let route: Vec<_> = cells
            .into_iter()
            .rev()
            .map(|cell| (on(cell), places.get(&cell).is_some_and(|place| place.tight)))
            .collect();
        let roomy = route.last().is_some_and(|(_, tight)| !tight);
        Way { points: self.pull_tight(physics, &route, goal), arrives, roomy }
    }

    /// Leaves out the turns that it doesn't need.
    fn pull_tight(&self, physics: &Physics, route: &[(Vec3, bool)], goal: Vec2) -> Vec<Vec3> {
        let mut points = Vec::new();
        let mut at = 0;
        while at + 1 < route.len() {
            // The farthest that can be seen from here, by halves.
            let (mut sure, mut most) = (at + 1, route.len() - 1);
            while sure < most {
                let middle = (sure + most).div_ceil(2);
                let roomy = !route[at..=middle].iter().any(|(_, tight)| *tight);
                if self.straight(physics, route[at].0, route[middle].0.xz(), goal, roomy) {
                    sure = middle;
                } else {
                    most = middle - 1;
                }
            }
            points.push(route[sure].0);
            at = sure;
        }
        points
    }
}
