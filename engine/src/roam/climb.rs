//! Going up trees, stones and glass. For an animal that climbs, "up" is away
//! from whatever it holds on to. It feels for what comes ahead of it, for what
//! is under its front, and round the edge if there is nothing, so it gets from
//! the ground onto a trunk, along it, and down again, by the same few rules.
//! Its feet find their holds in the same way as on the ground.

use super::*;
use crate::physics::WALL;

/// How it holds on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Hold {
    /// Away from the surface.
    pub up: Vec3,
    /// Where it heads, along the surface.
    way: Vec3,
    /// How far it still goes before it rests.
    left: f32,
    /// Seconds since it left the ground, and since it last had a hold.
    since: f32,
    loose: f32,
    /// Whether it is on its way back down.
    down: bool,
    /// How often it couldn't get on.
    held: u8,
}

/// How far away it notices something to climb.
const SEES: f32 = 1.6;

/// Steeper than this isn't ground.
pub(super) const STEEP: f32 = 0.55;

type Move = (Option<Vec3>, f32, f32);

impl Roamer {
    pub(super) fn climbs(&self) -> Option<&crate::scene::Climbs> {
        self.roam.climb.as_ref().filter(|_| self.on_foot())
    }

    /// Loose stones would only roll away.
    pub(super) fn climbs_on(&self) -> Group {
        FIXED | WALL
    }

    pub(super) fn climbing(&self) -> Option<Hold> {
        match self.doing {
            Doing::Climbing(hold) => Some(hold),
            _ => None,
        }
    }

    /// Whether it is on its way up something, and not just sitting there.
    pub(super) fn climbs_along(&self) -> bool {
        matches!(self.doing, Doing::Nearing | Doing::Strolling(_)) && self.leaps_about()
            || self.climbing().is_some() && self.speed > 0.02
    }

    /// How far its middle is from the surface it holds on to.
    pub(super) fn hugs(&self) -> f32 {
        self.build.radius * 1.15
    }

    pub(super) fn climbing_speed(&self) -> f32 {
        let own = if self.leaps_about() { self.length * 0.5 } else { self.roam.speed * 0.7 };
        self.climbs().and_then(|climbs| climbs.speed).unwrap_or(own)
    }

    /// How far one round of the climbing animation goes.
    pub(super) fn climbing_stride(&self) -> f32 {
        let own = self.climbs().and_then(|climbs| climbs.stride).or(self.roam.stride);
        own.or(self.hunt().map(|hunt| hunt.stride)).unwrap_or(1.0) * self.length
    }

    /// Now and then it wants to go up something near. Says whether it does.
    pub(super) fn wants_to_climb(&mut self, around: &Around, at: Vec3) -> bool {
        let Some(often) = self.climbs().map(|climbs| climbs.often) else { return false };
        // First it goes somewhere else, or it would try the same one for ever.
        let is_here = self.climbed.is_some_and(|from| from.distance(at) < self.length * 2.5);
        if is_here || self.random.unit() >= often {
            return false;
        }
        self.wall = self.something_steep(around, at);
        if self.wall.is_none() {
            return false;
        }
        self.got_to = (at, 0.0);
        self.speed = 0.0;
        if self.leaps_about() {
            self.starts_to_turn(Then::Near);
        } else {
            self.doing = Doing::Nearing;
        }
        true
    }

    /// A steep side that is wide and tall enough, with a free way to it.
    pub(super) fn something_steep(&mut self, around: &Around, at: Vec3) -> Option<Vec3> {
        let first = self.random.between(0.0, std::f32::consts::TAU);
        let with = self.climbs_on();
        let from = at + Vec3::Y * self.build.radius * 0.5;
        let mut found: Vec<(f32, Vec3)> = Vec::new();
        for i in 0..16 {
            let way = Quat::from_rotation_y(first + i as f32 * std::f32::consts::FRAC_PI_8) * Vec3::Z;
            let Some((far, up)) = around.physics.touch(from, way, SEES, with) else { continue };
            if up.y.abs() > STEEP || -up.dot(way) < 0.4 {
                continue;
            }
            let side = way.cross(Vec3::Y) * self.build.radius * 0.6;
            let tall = Vec3::Y * self.length * 1.3;
            let is_there = |off: &Vec3| {
                around.physics.touch(from + *off, way, far + self.build.radius * 4.0, with).is_some()
            };
            // There has to be ground on the way.
            let ground = (1..4).all(|part| {
                let on_the_way = from + way * far * part as f32 / 4.0;
                around.physics.below(on_the_way, 0.5, FIXED).is_some_and(|ground| {
                    let wet = around.pool.level(on_the_way.x, on_the_way.z);
                    ground.up.y > STEEP && wet.is_none_or(|level| level < ground.height + 0.02)
                })
            });
            if ground && [side, -side, tall].iter().all(is_there) {
                // Wood is better than glass.
                let is_wood = around.physics.touch(from, way, far + 0.02, FIXED).is_some();
                found.push((if is_wood { far } else { far + SEES }, from + way * far));
            }
        }
        found.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, at)| at)
    }

    /// Whether the steep side that it swims to is right ahead of it.
    pub(super) fn reaches(&self, around: &Around, at: Vec3) -> bool {
        self.wall.is_some() && self.leaps_about() && self.steep_ahead(around, at, self.length * 1.2)
    }

    fn steep_ahead(&self, around: &Around, at: Vec3, reach: f32) -> bool {
        let ahead = (self.facing * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
        let steep = around.physics.touch(at, ahead, reach, self.climbs_on());
        steep.is_some_and(|(_, up)| up.y.abs() < STEEP && -up.dot(ahead) > 0.6)
    }

    /// Takes hold of a steep bank, a stone or a root and pulls itself out of the
    /// water. Says whether it has a hold.
    pub(super) fn hauls_out(&mut self, around: &Around, at: Vec3) -> bool {
        if !self.steep_ahead(around, at, self.build.radius + self.build.half + 0.04) {
            return false;
        }
        self.wall = None;
        self.doing = Doing::Climbing(Hold {
            up: Vec3::Y,
            way: (self.facing * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z),
            left: self.length * 3.0,
            since: 0.0,
            loose: 0.0,
            down: false,
            held: 0,
        });
        self.got_to = (at, 0.0);
        self.rest = 0.0;
        true
    }

    /// On foot up to what it wants to climb.
    pub(super) fn nearing(&mut self, around: &Around, at: Vec3, seconds: f32) -> Move {
        let stay = (Some(Vec3::ZERO), 1.0, 20.0);
        let Some(wall) = self.wall else {
            self.doing = Doing::Going;
            return stay;
        };
        let to = (wall - at).with_y(0.0);
        self.turn_to(to, seconds * 0.6);
        let ahead = (self.facing * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
        let turned = ahead.angle_between(to.normalize_or(ahead));
        let reach = self.build.radius + self.build.half + 0.04;
        let steep = around.physics.touch(at, ahead, reach, self.climbs_on());
        if steep.is_some_and(|(_, up)| up.y.abs() < STEEP) && turned < 0.5 {
            self.wall = None;
            self.doing = Doing::Climbing(Hold {
                up: Vec3::Y,
                way: ahead,
                left: self.random.between(0.5, 1.6),
                since: 0.0,
                loose: 0.0,
                down: false,
                held: 0,
            });
            return stay;
        }
        // Something low may be in the way, or it would walk on the spot.
        if self.held_up(at, if turned < 0.5 { seconds * 1.5 } else { seconds * 0.3 }) {
            self.wall = None;
            self.climbed = Some(at);
            self.doing = Doing::Going;
            self.rest = self.random.between(0.5, 2.0);
            // And not to the same place again.
            let [low, high] = self.roam.within;
            self.goal = (at - ahead * self.length * self.random.between(4.0, 8.0)).clamp(low, high);
            return stay;
        }
        let wanted = if turned > 0.5 { 0.0 } else { self.climbing_speed() };
        self.speed += (wanted - self.speed) * (1.0 - (-6.0 * seconds).exp());
        match around.physics.below(at, self.build.stands(), FIXED) {
            Some(ground) if ground.up.y > 0.5 => {
                let along = ahead.reject_from_normalized(ground.up).normalize_or(ahead);
                (Some(along * self.speed - ground.up * 0.2), 0.0, 20.0)
            }
            _ => (Some(ahead * self.speed), 1.0, 20.0),
        }
    }

    /// One moment of holding on to something steep.
    pub(super) fn climb(&mut self, mut hold: Hold, around: &mut Around, at: Vec3, seconds: f32) -> Move {
        let with = self.climbs_on();
        let hugs = self.hugs();
        hold.since += seconds;
        self.aloft = 0.0;
        if self.rest > 0.0 {
            self.got_to = (at, 0.0);
            self.rest -= seconds;
            self.speed *= (-8.0 * seconds).exp();
            if self.rest <= 0.0 {
                if let Some(jump) = self.lets_go(hold, around, at) {
                    return jump;
                }
                hold.left = self.random.between(0.3, 1.2);
                // After a while it goes back to the ground.
                hold.down = hold.down || hold.since > 25.0 && self.random.unit() < 0.4;
                let up = if hold.down { Vec3::NEG_Y } else { Vec3::Y };
                let aside = hold.up.cross(Vec3::Y).normalize_or(Vec3::X) * self.random.between(-0.8, 0.8);
                hold.way = up + aside;
            }
        } else {
            let wanted = self.climbing_speed();
            self.speed += (wanted - self.speed) * (1.0 - (-5.0 * seconds).exp());
            hold.left -= self.speed * seconds;
            if self.held_up(at, seconds) {
                // Something juts out above it, or it is in a corner. It tries
                // another way, and in the end it leaps off or lets go.
                self.got_to = (at, 0.0);
                hold.held += 1;
                if hold.held > 2 {
                    if let Some(jump) = self.leaps_off(hold, around, at) {
                        return jump;
                    }
                    self.stands_up(at);
                    return (Some(hold.up * 0.6), 1.0, 20.0);
                }
                let side = if self.random.unit() < 0.5 { 1.0 } else { -1.0 };
                let turn = Quat::from_axis_angle(hold.up, side * self.random.between(1.4, 2.6));
                hold.way = turn * hold.way;
                hold.left = self.random.between(0.5, 1.2);
            }
            if hold.left <= 0.0 && hold.up.y < 0.4 {
                self.rest = self.random.between(0.4, 1.0) * self.roam.rest.max(4.0);
            }
        }
        // It neither leaves the tank nor goes into the water.
        let top = around.physics.inside.map_or(f32::MAX, |inside| inside.high.y) - self.length;
        let wet = around.pool.level(at.x, at.z).is_some_and(|level| at.y < level + self.length * 0.8);
        if at.y > top && hold.way.y > 0.0 || wet && hold.way.y < 0.0 && hold.up.y < STEEP {
            hold.way.y *= -1.0;
        }
        let way = hold.way.reject_from_normalized(hold.up).try_normalize();
        let mut way = way.unwrap_or_else(|| hold.up.any_orthonormal_vector());

        let moves = self.speed > 0.01;
        let front = self.build.half + self.build.radius * 0.7;
        let look = |from: Vec3, to: Vec3, reach: f32| around.physics.touch(from, to, reach, with);
        let under = look(at, -hold.up, hugs * 2.5);
        let ahead = look(at, way, front + self.build.radius * 0.6);
        let below_front = look(at + way * front * 0.8, -hold.up, hugs * 2.5);
        let mut wanted = under.map_or(hold.up, |(_, up)| up);
        if let Some((_, up)) = ahead {
            // An inner corner, such as from the ground to a trunk.
            wanted = up;
        } else if let Some((_, up)) = below_front {
            // Bark is bumpy, so it goes by more than one place. In a corner,
            // though, it goes by where it is going, or it would stay halfway.
            wanted = if wanted.dot(up) > 0.75 { (wanted + up).normalize_or(up) } else { up };
        } else if moves {
            // Round an outer edge, if there is something to hold on to.
            let round = look(at + way * front - hold.up * hugs * 1.7, -way, front * 2.0);
            match round.filter(|(_, up)| up.y > -0.5) {
                Some((_, up)) => wanted = up,
                None => {
                    way = -way;
                    hold.left = hold.left.min(self.length);
                }
            }
        }
        // Nothing here clings to a ceiling.
        if wanted.y < -0.5 {
            wanted = hold.up;
            way = if moves { -way } else { way };
        }
        let before = hold.up;
        let angle = before.angle_between(wanted);
        if angle > 1e-3 && (moves || angle > 0.3) {
            let part = (seconds * 3.0 / angle).min(1.0 - (-9.0 * seconds).exp());
            hold.up = before.lerp(wanted, part).normalize_or(before);
            way = Quat::from_rotation_arc(before, hold.up) * way;
        }
        // Having got onto it, it goes up rather than along.
        let is_new = before.y >= STEEP && hold.up.y < STEEP;
        hold.way = if is_new && !hold.down { Vec3::Y } else { way };

        hold.loose = if under.is_some() || ahead.is_some() { 0.0 } else { hold.loose + seconds };
        let ahead_of_it = way.reject_from_normalized(hold.up).normalize_or(way);
        let turned = Quat::from_mat3(&Mat3::from_cols(hold.up.cross(ahead_of_it), hold.up, ahead_of_it));
        self.facing = self.facing.rotate_towards(turned, seconds * 4.0).normalize();
        let is_ground = |(_, up): (f32, Vec3)| up.y > 0.75;
        if hold.up.y > 0.8 && hold.since > 1.5 && under.is_some_and(is_ground) && ahead.is_none()
            || hold.loose > 0.25
        {
            self.stands_up(at);
            return (None, 1.0, 0.0);
        }
        self.doing = Doing::Climbing(hold);
        let off = under.map_or(0.0, |(far, _)| hugs - far);
        // It turns first, and goes where it faces.
        let faces = (self.facing * Vec3::Z).dot(ahead_of_it).max(0.0);
        let speed = ahead_of_it * self.speed * faces * faces + hold.up * (off * 10.0).clamp(-0.6, 0.6);
        (Some(speed), 0.0, 25.0)
    }

    /// Back on level ground, or nothing left to hold on to.
    fn stands_up(&mut self, at: Vec3) {
        self.climbed = Some(at);
        let ahead = (self.facing * Vec3::Z).with_y(0.0);
        // Straight up or down, its back or its belly says which way.
        let ahead = if ahead.length() > 0.2 { ahead } else { (self.facing * Vec3::Y).with_y(0.0) };
        self.facing = turned_to(ahead.normalize_or(Vec3::Z));
        self.doing = Doing::Going;
        self.rest = self.random.between(0.3, 1.5);
        self.speed = 0.0;
    }

    /// Something that leaps may also come down in one leap.
    fn lets_go(&mut self, hold: Hold, around: &mut Around, at: Vec3) -> Option<Move> {
        // Over water there may be no way down but this one.
        let is_long = hold.since > 45.0;
        if hold.up.y > STEEP || self.random.unit() > 0.35 && !is_long {
            return None;
        }
        let leap = self.leaps_off(hold, around, at);
        if leap.is_none() && is_long && self.leaps_about() {
            self.stands_up(at);
            return Some((Some(hold.up * 0.6), 1.0, 20.0));
        }
        leap
    }

    fn leaps_off(&mut self, hold: Hold, around: &mut Around, at: Vec3) -> Option<Move> {
        let Kind::Hops(hop) = self.kind else { return None };
        let away = hold.up.with_y(0.0).try_normalize()?;
        let first = self.random.between(-50.0, 50.0);
        let (way, land) = [first, -first, 0.0].into_iter().find_map(|turn: f32| {
            let way = Quat::from_rotation_y(turn.to_radians()) * away;
            Some((way, self.landing(hop, around, at, way * hop.length, SPARE)?))
        })?;
        let (speed, time) = self.leap_to(hop, at, land, around.physics.gravity());
        around.physics.body_mut(self.body).set_linvel(speed, true);
        self.climbed = Some(land);
        self.facing = turned_to(way);
        self.leaps += 1;
        self.doing = Doing::Flying(0.0, time);
        Some((None, 1.0, 0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Climbs, Terrain};

    /// Level ground with a square trunk on it, that ends high above.
    fn tank() -> (Physics, Soil, Pool) {
        let terrain = Terrain {
            size: [6.0, 3.0],
            round: false,
            height: 0.3,
            hills: vec![],
            streams: vec![],
            shelves: vec![],
            rough: 0.0,
            seed: 1,
        };
        let soil = Soil::new("ground", &terrain, Vec3::ZERO);
        let mut physics = Physics::new(30.0);
        physics.follow(&soil);
        physics.add_box(Transform::from_xyz(0.0, 2.0, 0.0), Vec3::new(0.3, 2.0, 0.3));
        physics.step(1.0 / 60.0);
        (physics, soil, Pool::default())
    }

    fn climber(hop: Option<Hop>) -> Roam {
        let climb = Some(Climbs { often: 1.0, speed: None, animation: None, stride: None });
        let within = [Vec3::new(-0.9, 0.0, -0.9), Vec3::new(0.9, 3.0, 0.9)];
        Roam { within, speed: 0.4, turn: 240.0, rest: 1.0, walk: hop.is_none(), hop, climb, ..default() }
    }

    /// Lets one live, and says how high it got, how often it came back down, and
    /// how long nothing was near it.
    fn live(roam: &Roam, seed: u32, remove: bool) -> (f32, u32, f32, bool) {
        let (mut physics, soil, mut pool) = tank();
        let size = Vec3::new(0.3, 0.15, 0.4);
        let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
        let mut roamer = Roamer::new(roam, size, &mut around, seed);
        let (mut highest, mut times, mut alone, mut falls) = (0.0_f32, 0, 0.0, false);
        for step in 0..60 * 90 {
            let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
            let held = roamer.climbing().is_some();
            roamer.act(&mut around, 1.0 / 60.0);
            physics.step(1.0 / 60.0);
            times += u32::from(held && roamer.climbing().is_none());
            let at = physics.body(roamer.body).translation();
            highest = highest.max(at.y);
            let away = at.xz().abs() - 0.3;
            let near = away.max_element() < 0.25 && at.y < 4.3 || at.y < soil.height(at.x, at.z) + 0.25;
            let leaps = matches!(roamer.doing, Doing::Flying(..));
            alone += if near || leaps { 0.0 } else { 1.0 / 60.0 };
            assert!(at.xz().abs().max_element() > 0.29 || at.y > 3.9, "in the trunk at {at}, step {step}");
            if remove && at.y > 1.2 && held {
                // The trunk is taken away under it.
                let trunk = physics.world.colliders.iter().find(|(_, one)| one.shape().as_cuboid().is_some());
                if let Some(trunk) = trunk.map(|(handle, _)| handle) {
                    physics.world.remove_collider(trunk);
                    for _ in 0..90 {
                        let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
                        roamer.act(&mut around, 1.0 / 60.0);
                        physics.step(1.0 / 60.0);
                    }
                    falls = physics.body(roamer.body).translation().y < soil.height(at.x, at.z) + 0.3;
                }
                break;
            }
        }
        (highest, times, alone, falls)
    }

    fn frog() -> Option<Hop> {
        Some(Hop { length: 0.8, height: 0.2, seconds: 0.8 })
    }

    /// A pool with upright sides, and a block in it that hardly shows.
    #[test]
    fn frogs_get_out_of_a_steep_pool() {
        use crate::water::Basin;
        for (seed, sticky) in (0..6).flat_map(|seed| [(seed, true), (seed, false)]) {
            let (mut physics, soil, _) = tank();
            physics.add_box(Transform::from_xyz(-1.5, 0.75, 0.0), Vec3::new(0.7, 0.25, 0.7));
            for side in [Vec3::X * 3.0, Vec3::NEG_X * 3.0, Vec3::Z * 1.5, Vec3::NEG_Z * 1.5] {
                let half = if side.x != 0.0 { Vec3::new(0.1, 3.0, 2.0) } else { Vec3::new(4.0, 3.0, 0.1) };
                physics.add_box(Transform::from_translation(side), half);
            }
            physics.step(1.0 / 60.0);
            let size = Vec3::new(5.8, 0.9, 2.8);
            let basin =
                Basin { middle: Vec3::ZERO, size, round: false, springs: &[], pump: None, gravity: 30.0 };
            let mut pool = Pool::new(&basin, Some(&soil), |_| None);
            let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
            let mut roam = climber(frog());
            roam.within = [Vec3::new(-2.8, 0.95, -1.3), Vec3::new(2.8, 3.0, 1.3)];
            roam.climb = roam.climb.filter(|_| sticky).map(|climb| Climbs { often: 0.0, ..climb });
            let mut roamer = Roamer::new(&roam, Vec3::new(0.3, 0.15, 0.4), &mut around, seed);
            let level = around.pool.level(1.2, 0.9).unwrap_or(0.0);
            roamer.put(around.physics, Vec3::new(1.2, level, 0.9));
            let mut swims = 0.0;
            let mut goals = 0;
            let mut goal = roamer.goal;
            for _ in 0..60 * 30 {
                roamer.act(&mut around, 1.0 / 60.0);
                around.physics.step(1.0 / 60.0);
                if !roamer.paddles() && swims > 0.5 {
                    break;
                }
                swims += 1.0 / 60.0;
                goals += u32::from(goal != roamer.goal);
                goal = roamer.goal;
            }
            let at = around.physics.body(roamer.body).translation();
            assert!(swims < 20.0 && goals < 8, "{seed} {sticky}: {swims} s, {goals} goals, at {at}, {level}");
            let mut told = String::new();
            for step in 0..60 * 8 {
                roamer.act(&mut around, 1.0 / 60.0);
                around.physics.step(1.0 / 60.0);
                if step % 15 == 0 {
                    let at = around.physics.body(roamer.body).translation();
                    told += &format!("{at:.2} {:?}\n", roamer.doing);
                }
            }
            let at = around.physics.body(roamer.body).translation();
            assert!(
                at.y > level,
                "{seed} {sticky}: back in the water at {at}, {level}, {:?}\n{told}",
                roamer.doing
            );
        }
    }

    #[test]
    fn animals_climb_up_and_come_down_again() {
        for hop in [None, frog()] {
            let all: Vec<_> = (0..4).map(|seed| live(&climber(hop), seed, false)).collect();
            assert!(all.iter().filter(|(highest, ..)| *highest > 1.0).count() >= 3, "{all:?}");
            assert!(all.iter().map(|(_, times, ..)| times).sum::<u32>() >= 2, "{all:?}");
            assert!(all.iter().all(|(_, _, alone, _)| *alone < 1.0), "{all:?}");
        }
    }

    #[test]
    fn what_loses_its_hold_falls() {
        assert!((0..4).any(|seed| live(&climber(None), seed, true).3));
    }
}
