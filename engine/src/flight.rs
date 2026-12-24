//! Flying as birds and pterosaurs do, held up by their own speed. It banks to
//! turn, flaps to climb and to keep its speed, and glides the rest of the time.
//! When it wants to eat and nothing is near its food, it comes down, walks up to
//! it, feeds and leaps back into the air.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use crate::{
    physics::{Build, FIXED},
    roam::Around,
    scene::{Flight, Roam},
    shapes::Random,
};

/// The most it banks, about 35 degrees, and how fast it rolls into that.
const MOST_BANK: f32 = 0.61;
const ROLL: f32 = 1.6;
/// Below this share of its cruising speed its wings can't hold it up.
const STALL: f32 = 0.6;
/// The most its wings carry, in times its weight.
const MOST_LIFT: f32 = 2.5;
/// Drag at cruising speed and the push of its wingbeats, as shares of its
/// weight. Their difference is what it has left to climb with.
const DRAG: f32 = 0.1;
const THRUST: f32 = 0.33;
/// How long the leap into the air takes, in seconds.
pub const LEAP: f32 = 1.6;

/// What is played.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Clip {
    Flap,
    Glide,
    Walk,
    Stand,
    Takeoff,
    /// The animation of one of its habits.
    Eat(usize),
}

/// One thing it has come down for.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Meal {
    habit: usize,
    food: Vec3,
    /// Half the width of the food.
    room: f32,
    /// Where it sets down, a few steps from it.
    spot: Vec3,
    seconds: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Doing {
    Soaring,
    /// Just off the ground, climbing hard.
    Leaving {
        left: f32,
    },
    /// On its way down to above its spot.
    Coming {
        meal: Meal,
        left: f32,
    },
    Landing {
        meal: Meal,
    },
    Walking {
        meal: Meal,
    },
    Feeding {
        meal: Meal,
        left: f32,
    },
}

/// What a step of flight asks of the body.
pub struct Step {
    pub velocity: Vec3,
    /// How much gravity acts on it: the air carries it while it flies.
    pub weight: f32,
    /// How fast the body takes up the velocity.
    pub quick: f32,
    pub facing: Quat,
}

pub struct Wings {
    flight: Flight,
    /// Radians round from +z, climb angle and bank, and speed through the air.
    heading: f32,
    path: f32,
    bank: f32,
    speed: f32,
    flapping: bool,
    /// Seconds since it started or stopped flapping.
    beat: f32,
    goal: Vec3,
    doing: Doing,
    /// Seconds until it wants to eat again.
    hunger: f32,
    /// What it is about to come down for: the habit, the food, half its width
    /// and how long it feeds.
    wanted: Option<(usize, Vec3, f32, f32)>,
    /// Something came too near while it was down.
    scared: bool,
    /// Where it last got on, and for how long it hasn't since.
    progress: (Vec3, f32),
    walking: bool,
    /// How much it is down on its feet, from 0 to 1.
    down: f32,
}

/// An angle brought to the half turn each way.
fn wrapped(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

fn towards(from: Vec3, to: Vec3) -> f32 {
    (to.x - from.x).atan2(to.z - from.z)
}

fn ahead(heading: f32) -> Vec3 {
    Vec3::new(heading.sin(), 0.0, heading.cos())
}

/// Its weight in the air, chosen so that it turns in about a third of its area
/// at its cruising speed. A tank is far smaller than the sky.
fn weight(roam: &Roam) -> f32 {
    let size = roam.within[1] - roam.within[0];
    let turn = (size.x.min(size.z) * 0.28).clamp(0.8, 4.0);
    roam.speed * roam.speed / (turn * MOST_BANK.tan())
}

impl Wings {
    pub fn new(flight: &Flight, speed: f32, random: &mut Random) -> Self {
        Self {
            flight: flight.clone(),
            heading: random.between(0.0, TAU),
            path: 0.0,
            bank: 0.0,
            speed,
            flapping: true,
            beat: 0.0,
            goal: Vec3::ZERO,
            doing: Doing::Soaring,
            hunger: random.between(0.2, 0.6) * flight.every,
            wanted: None,
            scared: false,
            progress: (Vec3::INFINITY, 0.0),
            walking: false,
            down: 0.0,
        }
    }

    pub fn clip(&self) -> Clip {
        match self.doing {
            Doing::Soaring | Doing::Coming { .. } if self.flapping => Clip::Flap,
            Doing::Soaring | Doing::Coming { .. } => Clip::Glide,
            Doing::Leaving { .. } => Clip::Takeoff,
            Doing::Landing { .. } => Clip::Flap,
            Doing::Walking { .. } if self.walking => Clip::Walk,
            Doing::Walking { .. } => Clip::Stand,
            Doing::Feeding { meal, .. } => Clip::Eat(meal.habit),
        }
    }

    /// How fast it walks.
    pub fn walk_speed(&self, roam: &Roam) -> f32 {
        self.flight.walk_speed.unwrap_or(roam.speed * 0.15)
    }

    pub fn stride(&self) -> Option<f32> {
        self.flight.stride
    }

    /// How much it is down on its feet, which changes over a moment.
    pub fn down(&self) -> f32 {
        self.down
    }

    pub fn on_ground(&self) -> bool {
        matches!(self.doing, Doing::Walking { .. } | Doing::Feeding { .. })
    }

    /// Looks at what there is to eat and at who is about. `foods` has, for each
    /// habit that is done at a thing, where it is and half its width.
    pub fn notice(
        &mut self,
        foods: &[Option<(Vec3, f32)>],
        roam: &Roam,
        crowd: &[Vec3],
        random: &mut Random,
    ) {
        let near = |food: Vec3| crowd.iter().any(|other| other.xz().distance(food.xz()) < self.flight.wary);
        match self.doing {
            Doing::Soaring if self.hunger <= 0.0 && self.wanted.is_none() => {
                let free: Vec<_> = foods
                    .iter()
                    .enumerate()
                    .filter_map(|(habit, food)| food.map(|food| (habit, food)))
                    .filter(|(_, (food, _))| !near(*food))
                    .collect();
                if let Some(&(habit, (food, room))) =
                    free.get((random.unit() * free.len() as f32) as usize).or(free.first())
                {
                    self.wanted = Some((habit, food, room, roam.habits[habit].seconds));
                } else {
                    // Looks again in a while.
                    self.hunger = 3.0;
                }
            }
            Doing::Coming { meal, .. } | Doing::Landing { meal } if near(meal.food) => self.scared = true,
            // Down at its food it is bolder, until one comes right up to it.
            Doing::Walking { meal } | Doing::Feeding { meal, .. } => {
                let close = self.flight.wary * 0.6;
                if crowd.iter().any(|other| other.xz().distance(meal.food.xz()) < close) {
                    self.scared = true;
                }
            }
            _ => {}
        }
    }

    /// Somewhere open and level a few steps from the food, with a clear walk to it.
    fn spot(
        &self,
        around: &Around,
        build: Build,
        high: f32,
        food: Vec3,
        room: f32,
        random: &mut Random,
    ) -> Option<Vec3> {
        (0..40).find_map(|_| {
            let way = ahead(random.between(0.0, TAU));
            let at = food + way * (room + build.radius * 2.0 + random.between(0.4, 1.2));
            let ground = around.physics.below(at.with_y(high), high + 2.0, FIXED)?;
            let soil = around.soil.map_or(ground.height, |soil| soil.height(at.x, at.z));
            let wet = around.pool.level(at.x, at.z).is_some_and(|level| level > ground.height - 0.02);
            if wet || ground.up.y < 0.85 || ground.height - soil > 0.3 {
                return None;
            }
            let place = at.with_y(ground.height + build.radius * 1.1);
            let open = around.physics.clear_way(build, place + Vec3::Y * 2.5, place) > 0.95;
            let near = place.lerp(food.with_y(place.y), 0.6);
            let walk = around.physics.clear_way(build, place, near) > 0.95;
            (open && walk).then_some(place)
        })
    }

    /// Flies for a moment towards `target`, trying to keep `pace`, in a sky
    /// with its `middle` there.
    #[expect(clippy::too_many_arguments, reason = "where, how fast and for how long")]
    fn soar(
        &mut self,
        g: f32,
        cruise: f32,
        at: Vec3,
        target: Vec3,
        pace: f32,
        middle: Vec3,
        seconds: f32,
    ) -> Vec3 {
        let to = target - at;
        let mut turn = wrapped(towards(at, target) - self.heading);
        // A wide turn goes round by the middle, where there is room for it.
        let inward = wrapped(towards(at, middle) - self.heading);
        if turn.abs() > 1.2 && inward.abs() > 0.2 {
            turn = turn.abs() * inward.signum();
        }
        let bank = (turn * 1.5).clamp(-MOST_BANK, MOST_BANK);
        self.bank += (bank - self.bank).clamp(-ROLL * seconds, ROLL * seconds);
        let speed = self.speed.max(cruise * 0.3);
        self.heading = wrapped(self.heading + g * self.bank.tan() / speed * seconds);

        // The nose follows where it wants to go, as fast as its wings can turn it.
        let slope = (to.y / to.xz().length().max(cruise)).atan().clamp(-0.5, 0.35);
        let most = (speed / (cruise * STALL)).powi(2).min(MOST_LIFT);
        let up = (g * (most - self.path.cos()) / speed).max(-g / speed);
        let down = g * self.path.cos() / speed;
        self.path += ((slope - self.path) * 2.5).clamp(-down, up.max(-down)) * seconds;

        let load = (self.path.cos() / self.bank.cos()).min(most);
        let part = speed / cruise;
        let mut drag = g * DRAG * 0.5 * (part * part + load * load / (part * part));
        // Slowing down, with wings and feet spread.
        if speed > pace * 1.15 {
            drag *= 3.0;
        }
        self.beat += seconds;
        let needs = slope > 0.06 || speed < pace * if self.flapping { 1.08 } else { 0.9 };
        if needs != self.flapping && self.beat > 1.2 {
            (self.flapping, self.beat) = (needs, 0.0);
        }
        // It flaps only as hard as it has to.
        let wanted = drag + g * self.path.sin() + (pace - speed);
        let thrust = if self.flapping { wanted.clamp(0.0, g * THRUST) } else { 0.0 };
        self.speed =
            (speed + (thrust - drag - g * self.path.sin()) * seconds).clamp(cruise * 0.35, cruise * 1.5);
        (ahead(self.heading) * self.path.cos() + Vec3::Y * self.path.sin()) * self.speed
    }

    /// Nose along the way it flies, rolled into its turns.
    fn facing(&self, pitch: f32) -> Quat {
        Quat::from_rotation_y(self.heading)
            * Quat::from_rotation_x(-pitch)
            * Quat::from_rotation_z(-self.bank)
    }

    fn somewhere(&self, around: &Around, roam: &Roam, build: Build, at: Vec3, random: &mut Random) -> Vec3 {
        let [low, high] = roam.within;
        let mut goal = (low + high) / 2.0;
        for _ in 0..20 {
            let next = Vec3::new(
                random.between(low.x, high.x),
                random.between(low.y, high.y),
                random.between(low.z, high.z),
            );
            // Far enough to be worth the turn, with nothing in the way.
            if next.xz().distance(at.xz()) > (high.x - low.x).min(high.z - low.z) * 0.4
                && around.physics.clear_way(build, at, next) > 0.98
            {
                goal = next;
                break;
            }
        }
        goal
    }

    fn take_off(&mut self, cruise: f32) {
        self.doing = Doing::Leaving { left: LEAP };
        // Away from where it faced, so that it leaves what frightened it.
        if self.scared {
            self.heading = wrapped(self.heading + PI * 0.8);
        }
        self.scared = false;
        self.wanted = None;
        (self.speed, self.path, self.bank) = (cruise * 0.7, 0.6, 0.0);
        (self.flapping, self.beat) = (true, 0.0);
        self.hunger = self.flight.every;
    }

    /// Whether it has been held up for `long`.
    fn stuck(&mut self, at: Vec3, radius: f32, long: f32, seconds: f32) -> bool {
        if at.distance(self.progress.0) > radius * 0.5 {
            self.progress = (at, 0.0);
            return false;
        }
        self.progress.1 += seconds;
        self.progress.1 > long
    }

    /// One moment. `at` and `velocity` are the body's, as physics has them.
    #[expect(clippy::too_many_arguments, reason = "the body and what is around it")]
    pub fn fly(
        &mut self,
        around: &Around,
        roam: &Roam,
        build: Build,
        at: Vec3,
        velocity: Vec3,
        seconds: f32,
        random: &mut Random,
    ) -> Step {
        let cruise = roam.speed;
        let g = weight(roam);
        let [low, high] = roam.within;
        let turn = roam.turn;
        self.hunger -= seconds;
        let feet = match self.doing {
            Doing::Walking { .. } | Doing::Feeding { .. } => 1.0,
            Doing::Landing { meal } => 1.0 - (at.distance(meal.spot) - 0.3).clamp(0.0, 1.0),
            _ => 0.0,
        };
        self.down += (feet - self.down).clamp(-4.0 * seconds, 4.0 * seconds);
        match self.doing {
            Doing::Soaring | Doing::Leaving { .. } => {
                if let Doing::Leaving { left } = self.doing {
                    let left = left - seconds;
                    self.doing = if left > 0.0 { Doing::Leaving { left } } else { Doing::Soaring };
                } else if let Some((habit, food, room, long)) = self.wanted.take() {
                    match self.spot(around, build, high.y, food, room, random) {
                        Some(spot) => {
                            let meal = Meal { habit, food: food.with_y(spot.y), room, spot, seconds: long };
                            self.doing = Doing::Coming { meal, left: 30.0 };
                            self.scared = false;
                        }
                        None => self.hunger = 5.0,
                    }
                }
                let reach = cruise * cruise / (g * MOST_BANK.tan());
                if self.goal == Vec3::ZERO
                    || at.xz().distance(self.goal.xz()) < reach * 0.8
                    || self.stuck(at, build.radius, 2.0, seconds)
                {
                    self.goal = self.somewhere(around, roam, build, at, random);
                    self.progress = (at, 0.0);
                }
                let mut target = self.goal;
                // Turns back in time, the width of its turn before the edge.
                let soon = at + ahead(self.heading) * reach;
                let out = |at: Vec3| at.xz().cmplt(low.xz()).any() || at.xz().cmpgt(high.xz()).any();
                if out(soon) {
                    target = ((low + high) / 2.0).with_y(target.y);
                }
                if at.y < low.y && !matches!(self.doing, Doing::Leaving { .. }) {
                    target.y = high.y;
                }
                if around.physics.clear_way(build, at, at + velocity * 0.8) < 1.0 {
                    target.y = at.y + 3.0;
                }
                let velocity = self.soar(g, cruise, at, target, cruise, (low + high) / 2.0, seconds);
                Step { velocity, weight: 0.0, quick: 8.0, facing: self.facing(self.path) }
            }
            Doing::Coming { meal, left } => {
                let left = left - seconds;
                // First to above and beyond its spot, so that it comes in towards the food.
                let back = (meal.spot - meal.food).with_y(0.0).normalize_or(Vec3::X);
                let gate = meal.spot + back * 1.6 + Vec3::Y * 1.6;
                let gate = gate.clamp(low.with_y(gate.y), high.with_y(gate.y));
                let flat = at.xz().distance(gate.xz());
                let reach = cruise * cruise / (g * MOST_BANK.tan());
                let mut target = gate;
                // Too high to get down in one go: round it, going down.
                if at.y - gate.y > flat * 0.45 && flat < reach * 2.0 {
                    let out = (at - gate).with_y(0.0).normalize_or(Vec3::X);
                    let round = Vec3::new(out.z, 0.0, -out.x);
                    target = gate + (out * 0.5 + round) * reach;
                    target.y = at.y - reach;
                }
                let arrived = flat < 1.2 && at.y - gate.y < 0.9;
                self.doing = Doing::Coming { meal, left };
                if arrived {
                    self.doing = Doing::Landing { meal };
                    self.progress = (at, 0.0);
                } else if self.scared || left < 0.0 || self.stuck(at, build.radius, 1.5, seconds) {
                    self.take_off(cruise);
                }
                let velocity = self.soar(g, cruise, at, target, cruise * 0.7, (low + high) / 2.0, seconds);
                Step { velocity, weight: 0.0, quick: 8.0, facing: self.facing(self.path) }
            }
            Doing::Landing { meal } => {
                let to = meal.spot - at;
                let far = to.length();
                let pace = (far * 1.6).clamp(0.15, self.speed.max(0.15));
                self.speed += (pace - self.speed) * (1.0 - (-3.0 * seconds).exp());
                let wanted = wrapped(towards(at, meal.spot) - self.heading);
                if to.xz().length() > build.radius {
                    self.heading = wrapped(self.heading + wanted.clamp(-3.0 * seconds, 3.0 * seconds));
                }
                self.bank *= (-6.0 * seconds).exp();
                self.path = 0.0;
                self.flapping = true;
                let down = around.physics.below(at, build.stands() * 1.3, FIXED);
                if down.is_some() && to.xz().length() < 0.5 {
                    self.doing = Doing::Walking { meal };
                    self.progress = (at, 0.0);
                    self.speed = 0.0;
                } else if self.scared || self.stuck(at, build.radius, 2.0, seconds) {
                    self.take_off(cruise);
                }
                let velocity = to.normalize_or_zero() * pace;
                // Rears back, braking with its wings.
                Step { velocity, weight: 0.0, quick: 10.0, facing: self.facing(0.3) }
            }
            Doing::Walking { meal } => {
                let to = (meal.food - at).with_y(0.0);
                let reach = meal.room + build.radius + build.half + 0.1;
                let wanted = wrapped(to.x.atan2(to.z) - self.heading);
                let most = turn.to_radians() * seconds;
                self.heading = wrapped(self.heading + wanted.clamp(-most, most));
                self.bank = 0.0;
                self.walking = wanted.abs() < 0.8 && to.length() > reach;
                let pace = if self.walking { self.walk_speed(roam) } else { 0.0 };
                self.speed = pace;
                let below = around.physics.below(at, build.stands() * 2.5, FIXED);
                let stuck = self.stuck(at, build.radius, 3.0, seconds);
                if to.length() <= reach || (stuck && to.length() < reach + 0.8) {
                    self.doing = Doing::Feeding { meal, left: meal.seconds };
                    self.walking = false;
                } else if self.scared || stuck || below.is_none() {
                    self.take_off(cruise);
                }
                Step {
                    velocity: ahead(self.heading) * pace,
                    weight: 1.0,
                    quick: 20.0,
                    facing: self.facing(0.0),
                }
            }
            Doing::Feeding { meal, left } => {
                let to = meal.food - at;
                let wanted = wrapped(to.x.atan2(to.z) - self.heading);
                let most = turn.to_radians() * seconds;
                self.heading = wrapped(self.heading + wanted.clamp(-most, most));
                self.speed = 0.0;
                self.doing = Doing::Feeding { meal, left: left - seconds };
                if left <= seconds || self.scared {
                    self.take_off(cruise);
                }
                Step { velocity: Vec3::ZERO, weight: 1.0, quick: 20.0, facing: self.facing(0.0) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        physics::Physics,
        roam::Roamer,
        scene::{Habit, Terrain},
        soil::Soil,
        water::Pool,
    };

    fn flat() -> (Physics, Soil, Pool) {
        let terrain = Terrain {
            size: [16.0, 10.0],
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
        physics.step(1.0 / 60.0);
        (physics, soil, Pool::default())
    }

    const SKY: [Vec3; 2] = [Vec3::new(-6.0, 3.0, -3.0), Vec3::new(6.0, 5.0, 3.0)];

    fn flier(every: f32) -> Roam {
        let flight = Flight { walk_speed: Some(0.5), wary: 2.0, every, ..default() };
        let habit = Habit { animation: "bite".into(), at: Some("egg".into()), often: 1.0, seconds: 3.0 };
        Roam { within: SKY, speed: 2.0, turn: 120.0, flight: Some(flight), habits: vec![habit], ..default() }
    }

    /// Flies for `seconds` with food on the ground and others standing at `crowd`.
    fn run(seconds: f32, every: f32, crowd: &[Vec3], mut each: impl FnMut(&Wings, Vec3)) {
        let (mut physics, soil, mut pool) = flat();
        let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
        let roam = flier(every);
        let mut animal = Roamer::new(&roam, Vec3::new(1.6, 0.7, 0.6), &mut around, 5);
        animal.knows(|_| Some((Vec3::new(1.0, 0.5, 0.0), 0.2)));
        for _ in 0..(seconds * 60.0) as usize {
            animal.notice(crowd);
            animal.act(&mut around, 1.0 / 60.0);
            around.physics.step(1.0 / 60.0);
            let at = around.physics.body(animal.body).translation();
            each(animal.wings.as_ref().unwrap(), at);
        }
    }

    #[test]
    fn it_stays_up_by_its_speed_and_keeps_to_its_sky() {
        let (mut flapped, mut glided, mut banked) = (0, 0, 0);
        run(90.0, 1000.0, &[], |wings, at| {
            assert!(wings.speed > 0.6 && wings.speed < 3.1, "it flies at {}", wings.speed);
            assert!(at.x.abs() < 8.0 && at.z.abs() < 5.0 && at.y > 1.5 && at.y < 7.5, "it got to {at}");
            flapped += usize::from(wings.clip() == Clip::Flap);
            glided += usize::from(wings.clip() == Clip::Glide);
            banked += usize::from(wings.bank.abs() > 0.3);
        });
        assert!(flapped > 300 && glided > 300, "it flapped {flapped} and glided {glided} frames");
        assert!(banked > 300, "it only banked for {banked} frames");
    }

    #[test]
    fn it_comes_down_walks_up_and_eats_when_nothing_is_near() {
        let (mut walked, mut ate, mut left) = (0, 0, false);
        run(120.0, 40.0, &[], |wings, at| {
            walked += usize::from(wings.clip() == Clip::Walk);
            if wings.clip() == Clip::Eat(0) {
                ate += 1;
                let away = at.xz().distance(Vec2::new(1.0, 0.0));
                assert!(away < 1.3 && at.y < 1.4, "it eats from {away} away, at {at}");
            }
            left |= ate > 0 && wings.clip() == Clip::Takeoff;
        });
        assert!(walked > 30, "it only walked for {walked} frames");
        assert!(ate > 150 && left, "it ate for {ate} frames and left: {left}");
    }

    #[test]
    fn it_stays_up_while_others_are_at_the_food() {
        run(90.0, 10.0, &[Vec3::new(1.2, 0.5, 0.3)], |wings, _| {
            assert!(matches!(wings.doing, Doing::Soaring), "it came down: {:?}", wings.doing);
        });
    }
}
