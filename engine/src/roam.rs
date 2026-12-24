//! Moves animals around by themselves. Each has a real body: it decides where to
//! go, and physics decides what happens. So animals never enter stones or each
//! other, fall when there is nothing under them, and float or swim in water.

use std::time::Duration;

use bevy::{gltf::Gltf, prelude::*, world_serialization::WorldInstanceReady};
use rapier3d::prelude::RigidBodyHandle;

use crate::{
    hunt::{Hunting, Tongue},
    legs::{Legs, plane},
    physics::{ANIMAL, Build, FIXED, Group, LOOSE, Physics},
    scene::{Hop, Hunt, Roam},
    shapes::Random,
    soil::Soil,
    water::Pool,
};

mod climb;

/// Moves an object around. Its transform is the place where it stands, or the
/// middle of something that swims or flies.
#[derive(Component)]
pub struct Roamer {
    roam: Roam,
    kind: Kind,
    pub body: RigidBodyHandle,
    pub build: Build,
    /// From nose to tail.
    length: f32,
    /// From side to side.
    wide: f32,
    random: Random,
    goal: Vec3,
    pub facing: Quat,
    speed: f32,
    /// Seconds left to rest.
    rest: f32,
    doing: Doing,
    /// Leaps so far, which tells the animation when to start one.
    leaps: u32,
    /// Where the next one goes, seen from here.
    leap_by: Vec3,
    /// How fast it really gets on, which is less than it wants when it's held up.
    gets_on: f32,
    /// Where someone is carrying it to, in the sandbox.
    carried: Option<Vec3>,
    /// Whether it was put where it is, and so should start from there.
    put: bool,
    /// Where it was when it last got on, and how long ago that is.
    got_to: (Vec3, f32),
    in_water: bool,
    /// Seconds since it was last on top of something.
    aloft: f32,
    /// Where its feet are while it rests on level ground, as soon as its model
    /// has told.
    stance: Vec<[Vec3; 2]>,
    /// The length of its shortest leg.
    leg: f32,
    /// Which part of its feet have a hold, and how long it has sat badly.
    holds: f32,
    uneasy: f32,
    /// How its body lies now, with all the leaning.
    lies: Quat,
    /// Looks for its first place again, now that it knows how it stands.
    lost: bool,
    /// The object it is a copy of.
    pub name: String,
    pub hunting: Hunting,
    pub prey: Option<Prey>,
    /// Seconds until it is hungry.
    hungry: f32,
    /// For fliers: on its way to settle somewhere, or sitting there.
    landing: bool,
    landed: bool,
    /// A sudden start, and the seconds left of it.
    dash: Option<(Vec3, f32)>,
    /// The place on something steep that it wants to climb.
    wall: Option<Vec3>,
    /// How fast it turns on the spot, in radians a second, and how fast it will
    /// at most this time.
    spin: f32,
    hurry: f32,
    /// Left to physics until it has come to rest.
    limp: bool,
    /// Its speed before the last step.
    pub was: Vec3,
    /// Stuck to a tongue.
    held: bool,
    /// Seconds until another one like it comes along.
    away: f32,
}

/// What a hunter creeps up to: the way there along the ground, and how much
/// farther it still has to go before its tongue would reach.
#[derive(Clone, Copy, Debug)]
pub struct Prey {
    pub to: Vec3,
    pub off: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Walks,
    Hops(Hop),
    Swims,
    Flies,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Doing {
    Going,
    /// Pulled along by the arms and legs, in water it can't stand in.
    Paddling,
    /// Steps round on the spot, and what for.
    Turning(Then),
    /// Part of the crouch that has passed, from 0 to 1.
    Crouching(f32),
    /// Gets up from the crouch again, because the way is no longer free.
    Easing(f32),
    /// Seconds in the air, and how long it should take.
    Flying(f32, f32),
    Landing(f32),
    Creeping,
    /// Seconds since the start of the lunge.
    Striking(f32),
    /// On foot to something it wants to climb.
    Nearing,
    /// Holding on to something steep.
    Climbing(climb::Hold),
}

/// What it does once it faces the right way.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Then {
    Leap,
    /// Goes to what it wants to climb.
    Near,
    /// Whatever comes.
    Look,
}

/// The parts of the hopping animation at which the feet leave the ground and
/// touch it again.
const TAKE_OFF: f32 = 0.25;
const LANDING: f32 = 0.75;

/// Where leaves cover its body more often than this, an animal has no room.
const CROWDED: f32 = 1.5;

/// What an animal can feel and see.
pub struct Around<'a> {
    pub physics: &'a mut Physics,
    pub soil: Option<&'a Soil>,
    pub pool: &'a mut Pool,
}

/// The names of the animations to play while moving, resting, swimming,
/// creeping up and striking.
#[derive(Component)]
pub struct Clips {
    file: Handle<Gltf>,
    names: [Option<String>; 6],
}

/// On the part of a model that plays, once it has loaded.
#[derive(Component)]
struct Playing {
    owner: Entity,
    moving: AnimationNodeIndex,
    resting: AnimationNodeIndex,
    swimming: AnimationNodeIndex,
    creeping: AnimationNodeIndex,
    striking: AnimationNodeIndex,
    climbing: AnimationNodeIndex,
    now: Option<AnimationNodeIndex>,
    /// Lengths of the moving and the creeping animation in seconds.
    seconds: f32,
    creep_seconds: f32,
    climb_seconds: f32,
    leaps: u32,
}

pub struct RoamPlugin;

impl Plugin for RoamPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, animate.after(crate::nature::live));
    }
}

/// The room that a planned leap has on all sides.
const SPARE: f32 = 0.02;

/// Whether a leap is one, or only ends about where it began.
fn gets_on(hop: Hop, at: Vec3, land: Vec3) -> bool {
    (land - at).xz().length() > hop.length * 0.4
}

fn turned_to(way: Vec3) -> Quat {
    Transform::default().looking_to(-way, Vec3::Y).rotation
}

impl Roamer {
    /// `size` is the model's, as it stands in the scene.
    pub fn new(roam: &Roam, size: Vec3, around: &mut Around, seed: u32) -> Self {
        let [low, high] = roam.within;
        let middle = (low + high) / 2.0;
        let kind = match roam.hop {
            Some(hop) => Kind::Hops(hop),
            None if roam.walk => Kind::Walks,
            None if around.pool.level(middle.x, middle.z).is_some_and(|level| middle.y < level) => {
                Kind::Swims
            }
            None => Kind::Flies,
        };
        let build = Build::new(size);
        let mut random = Random::new(seed);
        let facing = Quat::from_rotation_y(random.between(0.0, std::f32::consts::TAU));
        let rest = random.between(0.0, roam.rest);
        let hungry = roam.hunt.as_ref().map_or(0.0, |hunt| random.between(0.1, 0.8) * hunt.hungry);
        let body = around.physics.add_animal(build, middle);
        let mut roamer = Self {
            roam: roam.clone(),
            kind,
            body,
            build,
            length: size.z.max(0.001),
            // Some are modelled with their legs stretched far out.
            wide: size.x.min(size.z * 1.2),
            random,
            goal: middle,
            facing,
            speed: 0.0,
            rest,
            doing: Doing::Going,
            leaps: 0,
            leap_by: Vec3::ZERO,
            gets_on: 0.0,
            carried: None,
            put: false,
            got_to: (middle, 0.0),
            in_water: kind == Kind::Swims,
            aloft: 0.0,
            stance: Vec::new(),
            leg: 0.0,
            holds: 1.0,
            uneasy: 0.0,
            lies: facing,
            lost: false,
            name: String::new(),
            hunting: Hunting::default(),
            prey: None,
            hungry,
            landing: false,
            landed: false,
            dash: None,
            wall: None,
            spin: 0.0,
            hurry: 1.2,
            limp: false,
            was: Vec3::ZERO,
            held: false,
            away: 0.0,
        };
        let start = roamer.somewhere(around, None);
        let body = around.physics.body_mut(body);
        body.set_translation(start, true);
        body.set_rotation(facing, true);
        roamer.goal = start;
        roamer
    }

    pub fn named(mut self, name: &str) -> Self {
        self.name = name.into();
        self
    }

    pub fn length(&self) -> f32 {
        self.length
    }

    pub fn hunt(&self) -> Option<&Hunt> {
        self.roam.hunt.as_ref()
    }

    /// Whether it is ready to go after something now.
    pub fn wants_to_hunt(&self) -> bool {
        self.hungry <= 0.0
            && !self.limp
            && self.aloft < 0.1
            && matches!(self.doing, Doing::Going | Doing::Creeping)
    }

    /// Seconds since it lunged, while it does.
    pub fn striking(&self) -> Option<f32> {
        match self.doing {
            Doing::Striking(gone) => Some(gone),
            _ => None,
        }
    }

    pub fn give_up(&mut self, seconds: f32) {
        self.hungry = seconds;
        self.prey = None;
        if self.doing == Doing::Creeping {
            self.doing = Doing::Going;
            self.speed = 0.0;
        }
    }

    /// Whether it sits still where a hunter could get it.
    pub fn has_settled(&self) -> bool {
        self.landed && !self.held && self.away <= 0.0
    }

    /// Whether it has been eaten, and no other has come yet.
    pub fn is_away(&self) -> bool {
        self.away > 0.0
    }

    /// Takes off in a hurry.
    pub fn dash(&mut self, speed: Vec3, seconds: f32) {
        self.dash = Some((speed, seconds));
        self.landed = false;
        self.landing = false;
    }

    /// Puts it somewhere, from where it goes on by itself.
    pub fn put(&mut self, physics: &mut Physics, at: Vec3) {
        self.put = true;
        self.carry(None);
        self.goal = at;
        self.got_to = (at, 0.0);
        let body = physics.body_mut(self.body);
        body.set_translation(at, true);
        body.set_linvel(Vec3::ZERO, true);
    }

    /// Takes it along, or lets it go.
    pub fn carry(&mut self, to: Option<Vec3>) {
        if self.carried.is_some() && to.is_none() {
            // It needs a moment to collect itself.
            self.rest = self.random.between(0.8, 2.0);
        }
        self.carried = to;
        self.limp = false;
        self.doing = Doing::Going;
        self.landed = false;
        self.landing = false;
        self.dash = None;
        self.prey = None;
        self.speed = 0.0;
        self.aloft = 1.0;
    }

    pub fn is_limp(&self) -> bool {
        self.limp
    }

    /// Some direction.
    pub fn any_way(&mut self) -> Vec3 {
        Vec3::from_array([0; 3].map(|_| self.random.between(-1.0, 1.0)))
    }

    /// Goes on by itself. With how it lies, it first gets up from there.
    pub fn gets_up(&mut self, physics: &mut Physics, lies: Option<(Vec3, Quat)>) {
        self.limp = false;
        self.speed = 0.0;
        self.doing = Doing::Going;
        self.aloft = 0.0;
        self.rest = self.random.between(1.0, 2.5);
        let (radius, height) = (self.build.radius, |physics: &Physics, at: Vec3| {
            physics.below(at + Vec3::Y * 0.05, 1.0, FIXED).map(|ground| ground.height)
        });
        let body = physics.body(self.body);
        let (mut at, mut ahead) = (body.translation(), self.facing * Vec3::Z);
        if let Some((middle, turn)) = lies {
            at = middle;
            let along = turn * Vec3::Z;
            // On its nose, its back says which way it falls.
            ahead = if along.y.abs() < 0.9 { along } else { turn * Vec3::Y * -along.y.signum() };
            if let Some(ground) = height(physics, at) {
                at.y = at.y.max(ground + radius * 1.15);
            }
        }
        self.facing = turned_to(ahead.with_y(0.0).normalize_or(Vec3::Z));
        self.lies = self.facing;
        self.goal = at;
        self.got_to = (at, 0.0);
        let body = physics.body_mut(self.body);
        body.set_enabled(true);
        body.set_translation(at, true);
        body.set_rotation(self.facing, true);
        body.set_linvel(Vec3::ZERO, true);
    }

    /// Whether its legs give way now: it falls, and hasn't leapt, or something
    /// has hit it.
    fn gives_way(&self, physics: &Physics, speed: Vec3, is_wet: bool) -> bool {
        if !self.on_foot() || self.stance.is_empty() || is_wet {
            return false;
        }
        let leaps = matches!(self.doing, Doing::Flying(gone, time) if gone < time + 0.25);
        // It lands on its feet, unless it falls further than it is long.
        let fast = (2.0 * physics.gravity() * self.length() * 1.3).sqrt();
        let falls = speed.y < -fast && !leaps && self.climbing().is_none();
        falls || physics.is_hit(self.body, self.was) > 1.2
    }

    pub fn hold(&mut self, physics: &mut Physics) {
        self.held = true;
        self.dash = None;
        self.landed = false;
        physics.body_mut(self.body).set_enabled(false);
    }

    /// Eaten. After a while another one flies in.
    pub fn leave(&mut self, physics: &mut Physics) {
        self.held = false;
        self.away = self.random.between(15.0, 40.0);
        physics.body_mut(self.body).set_enabled(false);
    }

    pub fn on_foot(&self) -> bool {
        matches!(self.kind, Kind::Walks | Kind::Hops(_))
    }

    fn leaps_about(&self) -> bool {
        matches!(self.kind, Kind::Hops(_))
    }

    /// From the middle of the body down to where the model stands.
    fn foot(&self) -> f32 {
        if self.on_foot() || self.roam.lands { self.build.radius } else { 0.0 }
    }

    /// Whether deep water makes it swim. What lives in both just walks on.
    fn floats(&self, level: f32) -> bool {
        matches!(self.kind, Kind::Hops(_)) || self.kind == Kind::Walks && self.roam.within[0].y > level
    }

    /// A free place to go, as the middle of the body. With `from`, one that it
    /// can go to in a straight line.
    fn somewhere(&mut self, around: &Around, from: Option<Vec3>) -> Vec3 {
        let [low, high] = self.roam.within;
        let mut best = from;
        for _ in 0..40 {
            let mut at = Vec3::new(
                self.random.between(low.x, high.x),
                self.random.between(low.y, high.y),
                self.random.between(low.z, high.z),
            );
            if self.on_foot() {
                let reach = high.y - low.y + 1.0;
                let Some(ground) = around.physics.below(at.with_y(high.y + 0.4), reach, FIXED) else {
                    continue;
                };
                let soil = around.soil.map_or(ground.height, |soil| soil.height(at.x, at.z));
                // Stones will do, but nothing up in a tree.
                if ground.up.y < 0.7
                    || ground.height < low.y
                    || ground.height > high.y
                    || ground.height - soil > 0.45
                {
                    continue;
                }
                at.y = ground.height + self.build.radius * 1.15 / ground.up.y;
                if let Some((height, _)) = self.rests(around, at, self.facing) {
                    at.y = height;
                } else if around.physics.fits(self.build, at, self.facing, Some(self.body)) {
                    // Only if there is nothing better.
                    best = best.or(Some(at));
                    if self.leaps_about() {
                        continue;
                    }
                } else {
                    continue;
                }
            } else {
                let floor = around.physics.below(at.with_y(high.y), high.y - low.y + 3.0, FIXED);
                if floor.is_some_and(|floor| at.y < floor.height + self.build.radius + self.roam.clear) {
                    continue;
                }
                if self.kind == Kind::Swims {
                    let level = around.pool.level(at.x, at.z);
                    if level.is_none_or(|level| at.y > level - self.build.radius * 1.4) {
                        continue;
                    }
                }
            }
            if !self.on_foot() && !around.physics.fits(self.build, at, self.facing, Some(self.body)) {
                continue;
            }
            best = Some(at);
            let Some(from) = from else { break };
            if self.on_foot() {
                break;
            }
            // Stops short of what is in the way.
            let clear = around.physics.clear_way(self.build, from, at);
            let near = from.lerp(at, (clear - 0.05).max(0.0));
            if near.distance(from) > self.build.radius * 4.0 {
                best = Some(near);
                break;
            }
        }
        best.unwrap_or((low + high) / 2.0)
    }

    fn turn_to(&mut self, way: Vec3, seconds: f32) {
        if let Some(way) = way.try_normalize() {
            let most = self.roam.turn.to_radians() * seconds;
            self.facing = self.facing.rotate_towards(turned_to(way), most);
        }
    }

    fn next_goal(&mut self, around: &Around, at: Vec3) {
        self.got_to = (at, 0.0);
        self.landing = false;
        if self.roam.lands
            && self.random.unit() < 0.7
            && let Some(place) = self.perch(around, at)
        {
            self.landing = true;
            self.goal = place;
            return;
        }
        self.goal = self.somewhere(around, Some(at));
    }

    /// Away from where it got stuck, to a side that is open. If none is, it
    /// waits, rather than walk on the spot.
    fn goes_where_free(&mut self, around: &Around, at: Vec3) {
        self.got_to = (at, 0.0);
        let far = self.length.max(self.build.radius * 3.0) * 2.0;
        let first = self.random.between(0.0, std::f32::consts::TAU);
        let from = at + Vec3::Y * self.build.radius * 0.4;
        let ways = (0..12).map(|i| Quat::from_rotation_y(first + i as f32 * 0.5236) * Vec3::Z);
        let [low, high] = self.roam.within;
        let found = ways
            .filter(|way| {
                let to = at + *way * far;
                to.xz().clamp(low.xz(), high.xz()) == to.xz()
                    && around
                        .physics
                        .below(to + Vec3::Y * 0.2, 0.6, FIXED)
                        .is_some_and(|ground| ground.up.y > 0.5)
            })
            .map(|way| (around.physics.clear_way(self.build, from, from + way * far), way))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match found {
            Some((free, way)) if free > 0.4 => {
                self.goal = at + way * far * self.random.between(1.0, 2.5);
            }
            _ => self.rest = self.random.between(1.5, 5.0),
        }
    }

    /// Somewhere dry and fairly level to settle, that it can fly to.
    fn perch(&mut self, around: &Around, from: Vec3) -> Option<Vec3> {
        let [low, high] = self.roam.within;
        (0..30).find_map(|_| {
            let (x, z) = (self.random.between(low.x, high.x), self.random.between(low.z, high.z));
            let ground = around.physics.below(Vec3::new(x, high.y, z), high.y - low.y + 3.0, FIXED)?;
            let wet = around.pool.level(x, z).is_some_and(|level| level > ground.height - 0.03);
            let place = Vec3::new(x, ground.height + self.build.radius * 1.1, z);
            let above = place + Vec3::Y * self.build.radius * 3.0;
            let free = around.physics.clear_way(self.build, from, above) > 0.98;
            (!wet && free && ground.up.y > 0.75).then_some(place)
        })
    }

    /// The last bit of the way down, and sitting there. Returns the speed.
    fn settle(&mut self, around: &Around, at: Vec3, seconds: f32) -> Option<Vec3> {
        if self.landed {
            self.rest -= seconds;
            self.speed = 0.0;
            let lost_hold = around.physics.below(at, self.build.stands() * 3.0, FIXED).is_none();
            if self.rest > 0.0 && !lost_hold {
                return Some(Vec3::ZERO);
            }
            self.landed = false;
            self.rest = 0.0;
            self.goal = self.somewhere(around, Some(at));
            self.landing = false;
            self.got_to = (at, 0.0);
            return None;
        }
        let to = self.goal - at;
        if !self.landing || to.length() > 0.3 {
            return None;
        }
        // It comes down level and slowly.
        let level = (self.facing * Vec3::Z).with_y(0.0);
        self.turn_to(level, seconds);
        if to.length() < self.build.radius * 1.2 + 0.004 {
            self.landed = true;
            self.rest = self.random.between(0.4, 1.0) * self.roam.rest.max(3.0);
        } else if self.held_up(at, seconds) {
            self.next_goal(around, at);
        }
        Some((to * 5.0).clamp_length(0.05, self.roam.speed * 0.6))
    }

    /// Whether it has been held up for a while.
    fn held_up(&mut self, at: Vec3, seconds: f32) -> bool {
        let (from, waited) = self.got_to;
        if at.distance(from) > self.build.radius * 1.5 {
            self.got_to = (at, 0.0);
            return false;
        }
        self.got_to.1 = waited + seconds;
        self.got_to.1 > 1.2
    }

    /// Decides what to do for one step, and gives the body that speed.
    pub fn act(&mut self, around: &mut Around, seconds: f32) {
        if self.held {
            return;
        }
        if self.away > 0.0 {
            self.away -= seconds;
            if self.away <= 0.0 {
                let start = self.somewhere(around, None);
                let body = around.physics.body_mut(self.body);
                body.set_enabled(true);
                body.set_translation(start, true);
                body.set_linvel(Vec3::ZERO, true);
                self.next_goal(around, start);
            }
            return;
        }
        self.hungry -= seconds;
        if let Some((speed, left)) = self.dash {
            // Out of reach, it still flutters on the spot for a moment.
            let body = around.physics.body_mut(self.body);
            body.set_gravity_scale(0.0, true);
            body.set_linvel(if left > 0.0 { speed } else { Vec3::ZERO }, true);
            self.dash = (left > -0.25).then_some((speed, left - seconds));
            if self.dash.is_none() {
                self.rest = 0.0;
                let at = around.physics.body(self.body).translation();
                self.goal = self.somewhere(around, Some(at));
            }
            return;
        }
        if let Some(to) = self.carried {
            let body = around.physics.body_mut(self.body);
            let way = (to - body.translation()) * 14.0;
            body.set_gravity_scale(0.0, true);
            body.set_linvel(way.clamp_length_max(12.0), true);
            return;
        }
        if self.limp {
            return;
        }
        let body = around.physics.body(self.body);
        let (at, speed) = (body.translation(), body.linvel());
        let [low, high] = self.roam.within;
        let lost =
            std::mem::take(&mut self.lost) || !at.is_finite() || at.y < low.y - 3.0 || at.y > high.y + 6.0;
        if lost || (at.xz() - at.xz().clamp(low.xz() - 1.0, high.xz() + 1.0)).length() > 0.5 {
            let start = self.somewhere(around, None);
            let body = around.physics.body_mut(self.body);
            body.set_translation(start, true);
            body.set_linvel(Vec3::ZERO, true);
            return;
        }
        self.gets_on += (speed.xz().length() - self.gets_on) * (1.0 - (-8.0 * seconds).exp());
        let level = around.pool.level(at.x, at.z);
        let under = level.map_or(-1.0, |level| level - (at.y - self.build.radius));
        self.touch_water(around, at, speed, under);
        if self.gives_way(around.physics, speed, under > 0.0) {
            self.limp = true;
            return;
        }

        let (wanted, weight, quick) = match self.kind {
            Kind::Swims if level.is_none_or(|level| at.y > level + self.build.radius * 0.4) => {
                // Out of the water: all a fish can do is flap.
                self.rest -= seconds;
                let below = around.physics.below(at, self.build.radius * 1.6, FIXED);
                if self.rest < 0.0 && below.is_some() {
                    self.rest = self.random.between(0.3, 1.2);
                    let way = self.random.between(0.0, std::f32::consts::TAU);
                    let push = Vec3::new(way.cos() * 0.5, 1.6, way.sin() * 0.5);
                    around.physics.body_mut(self.body).set_linvel(push, true);
                }
                (None, 1.0, 0.0)
            }
            Kind::Swims | Kind::Flies => match self.settle(around, at, seconds) {
                Some(speed) if self.landed => (Some(speed), 1.0, 20.0),
                Some(speed) => (Some(speed), 0.0, 12.0),
                None => (Some(self.glide(around, at, level, seconds)), 0.0, 7.0),
            },
            Kind::Walks | Kind::Hops(_) => {
                let holds_on = self.climbing();
                let deep = level.is_some_and(|level| self.floats(level)) && under > self.build.radius * 1.5;
                let rising = matches!(self.doing, Doing::Flying(..)) && speed.y > 0.0;
                if let Some(hold) = holds_on {
                    self.climb(hold, around, at, seconds)
                } else if deep && !rising {
                    self.paddle(around, at, speed, level.unwrap_or(at.y), seconds)
                } else {
                    if self.doing == Doing::Paddling {
                        self.doing = Doing::Going;
                        self.rest = self.rest.min(0.3);
                    }
                    match self.kind {
                        _ if self.doing == Doing::Nearing => self.nearing(around, at, seconds),
                        Kind::Hops(hop) => self.hop(hop, around, at, seconds),
                        _ => self.walk(around, at, seconds),
                    }
                }
            }
        };
        let off = around.physics.standing_on_animal(self.body).filter(|_| self.climbing().is_none());
        let still = wanted.is_none_or(|wanted| wanted.length() < 0.01) && off.is_none();
        around.physics.grip(self.body, if still && (self.on_foot() || self.landed) { 1.2 } else { 0.0 });
        let lies = if self.stands() && !self.stance.is_empty() { self.lies } else { self.facing };
        let body = around.physics.body_mut(self.body);
        body.set_gravity_scale(weight, true);
        body.set_rotation(lies, true);
        if let Some(wanted) = wanted {
            // On foot, gravity looks after up and down.
            let wanted = if weight > 0.0 { wanted.with_y(speed.y) } else { wanted };
            body.set_linvel(speed.lerp(wanted, 1.0 - (-quick * seconds).exp()), true);
        }
        if let Some(off) = off {
            // Nobody stays sitting on somebody else.
            body.set_linvel(off * 0.7 + Vec3::Y * speed.y, true);
        }
    }

    fn touch_water(&mut self, around: &mut Around, at: Vec3, speed: Vec3, under: f32) {
        let radius = self.build.radius;
        let inside = under > radius * 0.7;
        if inside != self.in_water && (under > 0.0 || self.in_water) {
            self.in_water = inside;
            let strength = (speed.length() * 0.012).min(0.05) * (radius / 0.08).min(1.5);
            around.pool.splash(at.x, at.z, radius * 1.3, strength);
        }
        // What moves just below the surface leaves a wake.
        let near = under > 0.0 && under < radius * 3.0;
        if near && speed.xz().length() > 0.1 {
            let ahead = at.xz() + speed.xz().normalize_or_zero() * radius;
            around.pool.splash(
                ahead.x,
                ahead.y,
                radius,
                0.0011 * speed.xz().length().min(2.0) * radius / 0.08,
            );
        }
    }

    /// Swimming and flying.
    fn glide(&mut self, around: &Around, at: Vec3, level: Option<f32>, seconds: f32) -> Vec3 {
        if self.rest > 0.0 {
            self.rest -= seconds;
            self.speed *= (-3.0 * seconds).exp();
            if self.rest <= 0.0 {
                self.next_goal(around, at);
            }
        } else {
            self.speed += (self.roam.speed - self.speed) * (1.0 - (-2.0 * seconds).exp());
        }
        let to = self.goal - at;
        if self.moving() {
            // Slow turners circle a goal they can't reach, so near is enough.
            if !self.landing && to.length() < (self.roam.speed * 0.6).max(0.08) {
                self.rest = self.random.between(0.0, self.roam.rest).max(0.001);
            } else if self.held_up(at, seconds) {
                self.next_goal(around, at);
            }
            // It turns towards the goal, keeping mostly level.
            let level = to.xz().length() * 0.6;
            self.turn_to(to.with_y(to.y.clamp(-level, level)), seconds);
        }
        let mut wanted = self.facing * Vec3::Z * self.speed;
        if self.moving() {
            // What is left of the climb once the body has pitched as far as it will.
            wanted.y += (to.y - wanted.y).clamp(-0.25, 0.25) * self.speed;
        }
        let ground = around.physics.below(at, self.roam.clear + self.build.radius, FIXED);
        if let Some(ground) = ground
            && !self.landing
        {
            wanted.y += (ground.height + self.build.radius + self.roam.clear - at.y).max(0.0) * 4.0;
        }
        match (self.kind, level) {
            (Kind::Swims, Some(level)) => {
                wanted.y = wanted.y.min((level - self.build.radius * 1.2 - at.y) * 4.0);
                let flow = around.pool.flow(at.x, at.z) * 0.5;
                wanted += Vec3::new(flow.x, 0.0, flow.y);
            }
            (_, Some(level)) => wanted.y = wanted.y.max((level + self.build.radius * 2.0 - at.y) * 4.0),
            _ => {}
        }
        wanted
    }

    fn walk(&mut self, around: &Around, at: Vec3, seconds: f32) -> (Option<Vec3>, f32, f32) {
        let stands = around.physics.below(at, self.build.stands(), FIXED | LOOSE | ANIMAL).is_some();
        self.aloft = if stands { 0.0 } else { self.aloft + seconds };
        if self.rest > 0.0 {
            self.rest -= seconds;
            self.speed *= (-6.0 * seconds).exp();
            if self.rest <= 0.0 && !self.wants_to_climb(around, at) {
                self.next_goal(around, at);
            }
            return (Some(Vec3::ZERO), 1.0, 20.0);
        }
        let low = self.roam.within[0].y;
        let reach = self.build.radius + self.build.half + 0.05;
        let ground = |way: Vec3| {
            let from = at + way * reach + Vec3::Y * self.build.radius;
            around.physics.below(from, 1.5, FIXED).map_or(f32::MIN, |ground| ground.height)
        };
        let mut to = (self.goal - at).with_y(0.0);
        // Pushed down where it doesn't belong, it climbs back up first.
        let astray = ground(Vec3::ZERO) < low - 0.02;
        if astray {
            let ways = (0..8).map(|i| Quat::from_rotation_y(i as f32 * 0.785) * Vec3::Z);
            to = ways.max_by(|&a, &b| ground(a).total_cmp(&ground(b))).unwrap_or(to);
        }
        let ahead = (self.facing * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
        // It stops at the edge of where it may go, such as a shore, and turns.
        let edge = !astray && ground(ahead) < low;
        // Nor does it push into dense leaves, but it may always get out of them.
        let leaves = |at: Vec3| around.physics.leaves.crowd(self.build, at, self.facing);
        let ahead_of_it = leaves(at + ahead * reach);
        let edge = edge || ahead_of_it > CROWDED && ahead_of_it > leaves(at);
        if astray {
        } else if to.length() < (self.roam.speed * 0.5).max(self.build.radius) {
            self.rest = self.random.between(0.0, self.roam.rest).max(0.001);
        } else if edge && ahead.dot(to.normalize_or_zero()) > 0.95 {
            self.next_goal(around, at);
        } else if self.held_up(at, seconds / (1.0 + 0.1 / self.roam.speed)) {
            // Another goal might be behind the same stone.
            self.goes_where_free(around, at);
        }
        self.turn_to(to, seconds);
        if edge {
            self.speed = 0.0;
        } else {
            self.speed += (self.roam.speed - self.speed) * (1.0 - (-3.0 * seconds).exp());
        }
        // Its feet hold on, so a slope neither slows it nor makes it slide.
        match around.physics.below(at, self.build.stands(), FIXED) {
            Some(ground) if ground.up.y > 0.5 => {
                let along = ahead.reject_from_normalized(ground.up).normalize_or(ahead);
                (Some(along * self.speed - ground.up * 0.2), 0.0, 20.0)
            }
            _ => (Some(ahead * self.speed), 1.0, 20.0),
        }
    }

    /// One moment of an animal that travels in leaps.
    fn hop(&mut self, hop: Hop, around: &mut Around, at: Vec3, seconds: f32) -> (Option<Vec3>, f32, f32) {
        let stay = (Some(Vec3::ZERO), 1.0, 20.0);
        let ground = around.physics.below(at, self.build.stands(), FIXED | LOOSE | ANIMAL);
        self.aloft = if ground.is_some() { 0.0 } else { self.aloft + seconds };
        let to = (self.goal - at).with_y(0.0);
        if let Some(prey) = self.prey
            && matches!(self.doing, Doing::Going | Doing::Creeping)
        {
            return self.stalk(hop, prey, around, at, seconds);
        }
        match self.doing {
            Doing::Striking(gone) => {
                let whole = self.hunt().map_or(0.0, |hunt| hunt.seconds);
                self.doing = Doing::Striking(gone + seconds);
                if gone > whole {
                    self.doing = Doing::Going;
                    self.rest = self.random.between(1.5, 4.0);
                    self.hungry = self.hunt().map_or(0.0, |hunt| hunt.hungry) * self.random.between(0.7, 1.3);
                    self.prey = None;
                }
                stay
            }
            Doing::Creeping => {
                self.doing = Doing::Going;
                self.speed = 0.0;
                self.rest = self.random.between(0.5, 2.0);
                stay
            }
            Doing::Going | Doing::Paddling => {
                self.rest -= seconds;
                // It doesn't stay where it can't sit well.
                if self.uneasy > 0.5 {
                    self.rest = self.rest.min(0.0);
                }
                if self.rest <= 0.0 && self.wants_to_climb(around, at) {
                    return stay;
                }
                if self.rest <= 0.0 {
                    if to.length() < hop.length * 0.6 {
                        self.goal = self.somewhere(around, Some(at));
                    }
                    let to = (self.goal - at).with_y(0.0);
                    if !self.gets_ready(hop, around, at, to) {
                        // Nowhere to go for now, so it goes on sitting.
                        self.goal = self.somewhere(around, Some(at));
                        self.rest = self.random.between(0.6, 2.0);
                        self.uneasy = 0.0;
                    }
                }
                stay
            }
            Doing::Turning(then) => {
                let way = match (then, self.prey, self.wall) {
                    (Then::Look, Some(prey), _) => prey.to,
                    (Then::Near, _, Some(wall)) => wall - at,
                    _ => self.leap_by,
                };
                let Some(aside) = self.turns_round(way, seconds) else {
                    self.got_to = (at, 0.0);
                    // Turning took it a little aside, where there may be less
                    // room. Then it looks again, before it crouches.
                    if then == Then::Leap {
                        let land = self.landing(hop, around, at, self.leap_by, SPARE);
                        if !land.is_some_and(|land| gets_on(hop, at, land)) {
                            if !self.gets_ready(hop, around, at, self.goal - at) {
                                self.doing = Doing::Going;
                                self.goal = self.somewhere(around, Some(at));
                                self.rest = self.random.between(0.3, 1.0);
                            }
                            return stay;
                        }
                    }
                    self.doing = match then {
                        Then::Leap => Doing::Crouching(0.0),
                        Then::Near => Doing::Nearing,
                        Then::Look => Doing::Going,
                    };
                    return stay;
                };
                (Some(aside), 1.0, 20.0)
            }
            Doing::Crouching(part) => {
                self.turn_to(self.leap_by, seconds * 0.3);
                let part = part + seconds / (hop.seconds * TAKE_OFF);
                if part < 1.0 {
                    self.doing = Doing::Crouching(part);
                    return stay;
                }
                // Something may have got in the way in the meantime.
                let land = self.landing(hop, around, at, self.leap_by, 0.0);
                let Some(land) = land.filter(|&land| gets_on(hop, at, land)) else {
                    self.doing = Doing::Easing(1.0);
                    return stay;
                };
                let (speed, time) = self.leap_to(hop, at, land, around.physics.gravity());
                around.physics.body_mut(self.body).set_linvel(speed, true);
                self.doing = Doing::Flying(0.0, time);
                (None, 1.0, 0.0)
            }
            Doing::Easing(part) => {
                let part = part - seconds / (hop.seconds * TAKE_OFF * 1.6);
                self.doing = Doing::Easing(part);
                if part <= 0.0 {
                    self.doing = Doing::Going;
                    self.rest = self.random.between(0.3, 1.0);
                }
                stay
            }
            Doing::Flying(gone, time) => {
                let gone = gone + seconds;
                let falling = around.physics.body(self.body).linvel().y <= 0.05;
                // Not before it is really there, or it would brake in the air.
                let down = falling && around.physics.touches_down(self.body);
                self.doing = if down || gone > time * 1.6 + 0.4 {
                    Doing::Landing(0.0)
                } else {
                    Doing::Flying(gone, time)
                };
                (None, 1.0, 0.0)
            }
            Doing::Landing(part) => {
                let part = part + seconds / (hop.seconds * (1.0 - LANDING));
                self.doing = Doing::Landing(part);
                if part >= 1.0 {
                    self.doing = Doing::Going;
                    // Usually a few leaps in a row, and then a longer wait.
                    let long = self.random.unit() < 0.35;
                    self.rest = self.random.between(0.05, if long { self.roam.rest.max(0.1) } else { 0.6 });
                }
                stay
            }
            // Both are looked after elsewhere.
            Doing::Nearing | Doing::Climbing(_) => stay,
        }
    }

    /// Looks for a leap that ends well, before it crouches for one: the way it
    /// wants to go, or else as near to that as there is room. Says whether there
    /// is one.
    fn gets_ready(&mut self, hop: Hop, around: &Around, at: Vec3, to: Vec3) -> bool {
        let to = to.with_y(0.0);
        let way = to.normalize_or(self.facing * Vec3::Z);
        // Never less than a real leap, even if that is a little too far.
        let far = (to.length() * self.random.between(0.8, 1.0)).clamp(hop.length * 0.5, hop.length);
        // It has no favourite side.
        let side = if self.random.unit() < 0.5 { 1.0 } else { -1.0 };
        let found = [0.0, 25.0, -25.0, 50.0, -50.0, 80.0, -80.0, 115.0, -115.0, 150.0, -150.0, 180.0]
            .into_iter()
            .map(|turn: f32| (turn, Quat::from_rotation_y((turn * side).to_radians()) * way * far))
            .find_map(|(turn, leap)| {
                let land = self.landing(hop, around, at, leap, SPARE)?;
                // A leap that ends where it began, in front of something high,
                // is none.
                let far_enough = (land - at).xz().length() > hop.length * 0.45;
                far_enough.then(|| (turn, leap.normalize(), land))
            });
        let Some((turn, way, land)) = found else { return false };
        if turn.abs() > 40.0 && self.prey.is_none() {
            // Something is in the way. It goes somewhere else, or it would only
            // come back here.
            let [low, high] = self.roam.within;
            self.goal = (at + way * hop.length * self.random.between(1.5, 3.0)).clamp(low, high);
        }
        // Aimed at just that place, or a little farther along there is a wall.
        self.leap_by = way * (land - at).with_y(0.0).length();
        self.starts_to_turn(Then::Leap);
        self.leaps += 1;
        true
    }

    fn starts_to_turn(&mut self, then: Then) {
        self.spin = 0.0;
        self.speed = 0.0;
        // After prey it is quicker than when it only looks round.
        self.hurry = self.random.between(0.8, 1.5) + if then == Then::Look { 0.4 } else { 0.0 };
        self.doing = Doing::Turning(then);
    }

    /// One moment of turning on the spot, which its feet follow in small steps.
    /// A frog swings its front round and leaves its hind feet where they are for
    /// as long as it can, so it turns about its hips. Says how its middle moves,
    /// or nothing once it faces that way.
    fn turns_round(&mut self, way: Vec3, seconds: f32) -> Option<Vec3> {
        let ahead = (self.facing * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
        let way = way.with_y(0.0).normalize_or(ahead);
        let left = ahead.cross(way).y.atan2(ahead.dot(way));
        if left.abs() < 0.05 {
            self.spin = 0.0;
            return None;
        }
        let wanted = (left * 4.0).clamp(-self.hurry, self.hurry);
        self.spin += (wanted - self.spin) * (1.0 - (-7.0 * seconds).exp());
        // Never so slow that it takes for ever.
        let least = 0.25 * left.signum();
        let spin = if self.spin * left.signum() < 0.25 { least } else { self.spin };
        let by = (spin * seconds).clamp(-left.abs(), left.abs());
        self.facing = Quat::from_rotation_y(by) * self.facing;
        Some(Vec3::Y.cross(ahead) * spin * self.length * 0.2)
    }

    /// How fast it turns while its feet have to find their own way.
    pub fn spin(&self) -> f32 {
        if matches!(self.doing, Doing::Turning(_)) { self.spin } else { 0.0 }
    }

    /// Whether its feet are where they are of themselves, and no animation
    /// moves them.
    pub fn steps_itself(&self) -> bool {
        let sits =
            matches!(self.doing, Doing::Going | Doing::Turning(_) | Doing::Crouching(_) | Doing::Easing(_));
        self.still() || self.leaps_about() && sits
    }

    /// The push that gravity turns into just the right arc, and how long that
    /// takes.
    fn leap_to(&self, hop: Hop, from: Vec3, land: Vec3, gravity: f32) -> (Vec3, f32) {
        let far = (land - from).xz().length() / hop.length;
        let climb = land.y - from.y;
        let top = (hop.height * far.clamp(0.4, 1.0)).max(climb + 0.08);
        let up = (2.0 * gravity * top).sqrt();
        let time = (up + (up * up - 2.0 * gravity * climb).max(0.0).sqrt()) / gravity;
        (((land - from) / time).with_y(up), time)
    }

    /// Gets to where its tongue would reach: in leaps while that is far, and
    /// then step by step.
    fn stalk(
        &mut self,
        hop: Hop,
        prey: Prey,
        around: &Around,
        at: Vec3,
        seconds: f32,
    ) -> (Option<Vec3>, f32, f32) {
        let stay = (Some(Vec3::ZERO), 1.0, 20.0);
        let way = prey.to.normalize_or(self.facing * Vec3::Z);
        let ahead = (self.facing * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
        let turned = ahead.angle_between(way);
        self.rest = (self.rest - seconds).min(0.5);
        if prey.off > hop.length * 0.5 && self.doing != Doing::Creeping {
            self.doing = Doing::Going;
            if self.rest > 0.0 {
                return stay;
            }
            self.goal = at + way * prey.off;
            if self.gets_ready(hop, around, at, way * prey.off) {
                return stay;
            }
            // No room to leap: it goes on foot.
        }
        if turned < 0.05 && prey.off.abs() < 0.02 {
            self.doing = Doing::Striking(0.0);
            self.speed = 0.0;
            return stay;
        }
        if turned > 0.35 {
            self.starts_to_turn(Then::Look);
            return stay;
        }
        if self.doing != Doing::Creeping {
            self.doing = Doing::Creeping;
            self.got_to = (at, 0.0);
        }
        self.turn_to(way, seconds * 0.4);
        let most = self.length * 0.55;
        // It turns on the spot first, and then goes straight.
        let wanted = if turned > 0.4 { 0.0 } else { (prey.off * 3.0).clamp(-most, most) };
        self.speed += (wanted - self.speed) * (1.0 - (-8.0 * seconds).exp());
        let step = ahead * (self.build.radius + self.build.half) * self.speed.signum();
        let next = around.physics.below(at + step + Vec3::Y * self.build.radius, 1.0, FIXED);
        let edge = next.is_none_or(|next| next.height < self.roam.within[0].y);
        if edge || self.held_up(at, seconds * 0.15) {
            self.give_up(5.0);
            return stay;
        }
        match around.physics.below(at, self.build.stands(), FIXED) {
            Some(ground) if ground.up.y > 0.5 => {
                let along = ahead.reject_from_normalized(ground.up).normalize_or(ahead);
                (Some(along * self.speed - ground.up * 0.2), 0.0, 20.0)
            }
            _ => (Some(ahead * self.speed), 1.0, 20.0),
        }
    }

    /// Where a leap ends: nearer if something is in the way. A leap that is only
    /// planned needs some room to spare, or it would not fit any more when the
    /// animal has moved by a hair until it takes off.
    fn landing(&self, hop: Hop, around: &Around, from: Vec3, leap: Vec3, spare: f32) -> Option<Vec3> {
        let [low, high] = self.roam.within;
        let edge = Vec3::splat(0.02 - spare);
        let (low, high) = (low - edge.with_y(0.0), high + edge.with_y(0.0));
        let build = Build { radius: self.build.radius + spare * 0.3, ..self.build };
        let inside = |height: f32| (low.y..=high.y).contains(&height);
        [1.0, 0.85, 0.7, 0.55, 0.42, 0.3].into_iter().find_map(|part| {
            let at = from + leap * part;
            if at.xz().clamp(low.xz(), high.xz()) != at.xz() {
                return None;
            }
            let ground = around.physics.below(at + Vec3::Y * 0.4, 1.4, FIXED)?;
            let allowed = inside(ground.height) || !inside(from.y - self.build.radius);
            if !allowed || ground.up.y < 0.5 {
                return None;
            }
            let land = at.with_y(ground.height + self.build.radius * 1.2 / ground.up.y);
            let (height, _) = self.rests(around, land, turned_to(leap))?;
            let land = land.with_y(height);
            // The arc has to pass over what is between.
            let gravity = around.physics.gravity();
            let (speed, time) = self.leap_to(hop, from, land, gravity);
            let place = |part: f32| {
                let gone = time * part;
                from + speed * gone - Vec3::Y * gravity * gone * gone / 2.0
            };
            let clear = (0..6).all(|i| {
                let (a, b) = (0.08 + i as f32 * 0.14, 0.22 + i as f32 * 0.14);
                around.physics.flies_free(build, place(a), place(b), turned_to(leap))
            });
            clear.then_some(land)
        })
    }

    /// Swimming at the surface to the nearest way out.
    fn paddle(
        &mut self,
        around: &Around,
        at: Vec3,
        speed: Vec3,
        level: f32,
        seconds: f32,
    ) -> (Option<Vec3>, f32, f32) {
        if self.doing != Doing::Paddling {
            self.doing = Doing::Paddling;
            self.goal = self.somewhere(around, Some(at));
        }
        let to = (self.goal - at).with_y(0.0);
        if to.length() < self.build.radius * 2.0 || self.held_up(at, seconds * 0.5) {
            self.next_goal(around, at);
        }
        self.turn_to(to, seconds * 0.5);
        let ahead = (self.facing * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
        // The body hangs in the water with the eyes above it.
        let rise = (level - self.build.radius * 0.15 - at.y) * 9.0;
        let flow = around.pool.flow(at.x, at.z) * 0.7;
        let wanted = ahead * self.roam.speed * 0.8 + Vec3::new(flow.x, rise, flow.y);
        (Some(wanted.with_y(speed.y.lerp(rise, 0.3))), 0.0, 5.0)
    }

    fn moving(&self) -> bool {
        self.rest <= 0.0
    }

    /// How fast the moving animation plays, so that it keeps pace.
    fn pace(&self, seconds: f32) -> f32 {
        let Some(stride) = self.roam.stride else { return 1.0 };
        // Held up by something, it stands rather than walking on the spot.
        let speed = self.speed.min(self.gets_on * 1.3);
        (speed * seconds / (stride * self.length).max(0.001)).min(2.5)
    }

    /// How much of the hopping animation has passed, while it leaps.
    fn leap(&self) -> Option<f32> {
        match self.doing {
            Doing::Crouching(part) | Doing::Easing(part) => Some(part.clamp(0.0, 1.0) * TAKE_OFF),
            Doing::Flying(gone, time) => Some(TAKE_OFF + (gone / time).min(1.0) * (LANDING - TAKE_OFF)),
            Doing::Landing(part) => Some(LANDING + part.min(1.0) * (1.0 - LANDING)),
            Doing::Going
            | Doing::Paddling
            | Doing::Creeping
            | Doing::Striking(_)
            | Doing::Nearing
            | Doing::Turning(_)
            | Doing::Climbing(_) => None,
        }
    }

    /// Half the room it takes, the way it faces now.
    pub fn half(&self) -> Vec3 {
        if self.climbing().is_some() {
            let [side, up, ahead] =
                Mat3::from_quat(self.facing).to_cols_array_2d().map(|way| Vec3::from(way).abs());
            let all = side * self.wide + up * self.build.radius + ahead * self.length;
            return all.with_y(0.0) * 0.5;
        }
        let ahead = self.facing * Vec3::Z;
        let (x, z) = (ahead.x.abs(), ahead.z.abs());
        Vec3::new(x * self.length + z * self.wide, 0.0, z * self.length + x * self.wide) * 0.5
    }

    /// Names of the joints at the end of its legs.
    pub fn feet(&self) -> &[String] {
        &self.roam.feet
    }

    fn lies(&self) -> bool {
        self.carried.is_none() && !matches!(self.doing, Doing::Paddling | Doing::Flying(..))
    }

    /// Whether its feet carry it now.
    pub fn stands(&self) -> bool {
        self.on_foot() && !self.limp && self.lies() && self.aloft < 0.15 && self.carried.is_none()
    }

    /// What its feet can stand on.
    pub fn stands_on(&self) -> Group {
        if self.climbing().is_some() { self.climbs_on() } else { FIXED | LOOSE }
    }

    /// Told by its model: where its knees and feet are when it rests, and how long its
    /// shortest leg is.
    pub fn knows_its_legs(&mut self, stance: Vec<[Vec3; 2]>, leg: f32) {
        self.stance = stance;
        self.leg = leg;
        self.lost = self.on_foot() && !self.put;
    }

    /// Told by its legs: which part of its feet have a hold, and how far the
    /// worst one is from where it should be.
    pub fn feels_its_feet(&mut self, holds: f32, miss: f32, lies: Quat, seconds: f32) {
        self.holds = holds;
        self.lies = lies;
        let badly = self.still() && (holds < 0.99 || miss > self.leg * 0.04);
        self.uneasy = if badly { self.uneasy + seconds } else { 0.0 };
    }

    /// Whether it can stand here: there is ground for every foot, near enough
    /// to one plane for its legs, and room for its body above that. Says how
    /// the body would lie, and how high its middle would be.
    fn rests(&self, around: &Around, at: Vec3, facing: Quat) -> Option<(f32, Quat)> {
        if self.stance.is_empty() {
            let free = around.physics.fits(self.build, at, facing, Some(self.body));
            return free.then_some((at.y, facing));
        }
        let base = at - Vec3::Y * self.foot();
        let reach = self.leg * 0.9;
        let mut found = Vec::with_capacity(self.stance.len());
        // Its back, from where every knee and foot can be reached unless there is
        // a stone in between.
        let back = at + Vec3::Y * self.build.radius;
        for &[_, foot] in &self.stance {
            let above = base + facing * foot.with_y(0.0) + Vec3::Y * reach;
            if !around.physics.is_free(back, above, self.stands_on()) {
                return None;
            }
            let (far, up) = around.physics.touch(above, Vec3::NEG_Y, reach * 2.0, self.stands_on())?;
            if up.y < 0.45 {
                return None;
            }
            found.push((above - Vec3::Y * far - base, 1.0));
        }
        let (height, up) = plane(&found);
        let off = |at: Vec3| ((at - Vec3::Y * height).dot(up)).abs();
        // Not in the middle of a bush, or on top of one that wouldn't carry it.
        if around.physics.leaves.crowd(self.build, at, facing) > CROWDED {
            return None;
        }
        if up.y < 0.6 || found.iter().any(|&(at, _)| off(at) > self.leg * 0.3) {
            return None;
        }
        let lies = Quat::from_rotation_arc(Vec3::Y, up) * facing;
        let middle = base + Vec3::Y * height + up * self.build.radius * 1.12;
        let free = around.physics.fits(self.build, middle, lies, Some(self.body));
        let knees = self.stance.iter().map(|&[knee, _]| middle + lies * (knee - Vec3::Y * self.foot()));
        let has_room = |knee: Vec3| around.physics.is_free(middle, knee, self.stands_on());
        (free && knees.into_iter().all(has_room)).then_some((middle.y, lies))
    }

    /// Whether it sits or stands in one place.
    pub fn still(&self) -> bool {
        let sits = matches!(self.doing, Doing::Going | Doing::Climbing(_));
        self.stands() && sits && self.rest > 0.0 && self.speed < 0.02
    }

    /// Whether there is nothing under it although it isn't leaping.
    pub fn hangs(&self) -> bool {
        self.on_foot()
            && !self.limp
            && self.aloft > 0.15
            && !matches!(self.doing, Doing::Flying(..) | Doing::Paddling)
    }

    /// Whether it holds on to something steep.
    pub fn is_climbing(&self) -> bool {
        self.climbing().is_some()
    }

    /// What it does at this moment, for the check.
    pub fn does(&self) -> String {
        let what = format!("{:?}", self.doing);
        let what = what.split('(').next().unwrap_or_default();
        let ahead = self.facing * Vec3::Z;
        format!(
            "{what} ahead {ahead:.2} lies {:.2} length {:.2} build {:?}",
            self.lies * Vec3::Y,
            self.length,
            self.build
        )
    }

    /// How fast it means to go, for the check.
    pub fn means_to_go(&self) -> f32 {
        let walks = matches!(self.doing, Doing::Going | Doing::Nearing | Doing::Climbing(_));
        if walks && self.on_foot() { self.speed } else { 0.0 }
    }

    /// What it does, for the check.
    pub fn moves(&self) -> &'static str {
        match self.kind {
            Kind::Walks => "walks",
            Kind::Hops(_) => "hops",
            Kind::Swims => "swims",
            Kind::Flies => "flies",
        }
    }

    /// Where the model goes, leaning with what is underfoot.
    pub fn shown(&self, physics: &Physics, now: Transform, seconds: f32) -> Transform {
        let at = physics.body(self.body).translation();
        let mut place = now.with_translation(at - Vec3::Y * self.foot());
        let quick = 1.0 - (-10.0 * seconds).exp();
        if self.held || self.away > 0.0 {
            return now;
        }
        if !self.on_foot() && !self.landed {
            place.rotation = self.facing;
            return place;
        }
        if let Some(hold) = self.climbing() {
            place.translation = at - hold.up * self.hugs();
            place.rotation = now.rotation.slerp(self.facing, quick);
            return place;
        }
        let mut up = Vec3::Y;
        if self.lies() {
            let step = (self.build.half + self.build.radius) * 0.8;
            let feet = [Vec3::Z * step, Vec3::X * step, Vec3::NEG_Z * step, Vec3::NEG_X * step].map(|to| {
                let near = at + self.facing * to + Vec3::Y * self.build.radius;
                let ground = physics.below(near, self.build.radius * 4.0, FIXED);
                ground.map_or(near.with_y(place.translation.y), |ground| near.with_y(ground.height))
            });
            up = (feet[0] - feet[2]).cross(feet[1] - feet[3]).normalize_or(Vec3::Y);
            // A long body lies higher on a slope than its feet stand.
            let stood = feet.iter().map(|foot| foot.y).sum::<f32>() / 4.0;
            if at.y - stood < self.build.stands() {
                place.translation.y =
                    now.translation.y.lerp(stood, if now.translation == Vec3::ZERO { 1.0 } else { quick });
            }
        }
        let ahead = self.facing * Vec3::Z;
        let ahead = ahead.reject_from_normalized(up).normalize_or(Vec3::Z);
        let wanted = Quat::from_mat3(&Mat3::from_cols(up.cross(ahead), up, ahead));
        place.rotation = now.rotation.slerp(wanted, quick);
        place
    }
}

impl Clips {
    /// Without a name for moving, the first animation is played.
    pub fn new(file: Handle<Gltf>, names: [Option<String>; 6]) -> Self {
        Self { file, names }
    }
}

/// Connects a model's animations as soon as it appears.
#[expect(clippy::too_many_arguments, reason = "each is something Bevy hands in")]
pub fn connect(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    clips: Query<&Clips>,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    players: Query<(), With<AnimationPlayer>>,
    files: Res<Assets<Gltf>>,
    lengths: Res<Assets<AnimationClip>>,
    (roamers, names, places): (Query<&Roamer>, Query<&Name>, Query<&Transform>),
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    let Ok(clips) = clips.get(ready.entity) else { return };
    let Some(file) = files.get(&clips.file) else { return };
    let find = |name: &Option<String>| {
        let Some(name) = name else { return file.animations.first().cloned() };
        let found = file.named_animations.get(name.as_str()).cloned();
        if found.is_none() {
            let mut names: Vec<_> = file.named_animations.keys().map(|name| name.to_string()).collect();
            names.sort();
            eprintln!(
                "@problem There is no animation \"{name}\" in the model. It has: {}.",
                names.join(", ")
            );
        }
        found
    };
    let [moving, others @ ..] = &clips.names;
    let Some(moving) = find(moving) else { return };
    let [resting, swimming, creeping, striking, climbing] =
        others.each_ref().map(|name| if name.is_some() { find(name) } else { None });
    let resting = resting.unwrap_or(moving.clone());
    let creeping = creeping.unwrap_or(moving.clone());
    if let Ok(roamer) = roamers.get(parents.get(ready.entity).map_or(ready.entity, |parent| parent.parent()))
        && roamer.climbs().is_some()
        && roamer.leaps_about()
        && climbing.is_none()
        && clips.names[3].is_none()
    {
        eprintln!("@problem \"{}\" leaps, so its \"climb\" needs an \"animation\" for walking.", roamer.name);
    }
    let climbing = climbing.unwrap_or(creeping.clone());
    let [seconds, creep_seconds, climb_seconds] =
        [&moving, &creeping, &climbing].map(|clip| lengths.get(clip).map_or(1.0, AnimationClip::duration));
    let [swimming, striking] = [swimming, striking].map(|clip| clip.unwrap_or(resting.clone()));
    let (graph, nodes) =
        AnimationGraph::from_clips([moving, resting, swimming, creeping, striking, climbing]);
    let graph = graphs.add(graph);
    let owner = parents.get(ready.entity).map_or(ready.entity, |parent| parent.parent());
    if let Ok(roamer) = roamers.get(owner)
        && let Ok(&place) = places.get(ready.entity)
    {
        let joint = |wanted: &String| {
            let found = children
                .iter_descendants(ready.entity)
                .find(|&child| names.get(child).is_ok_and(|name| name.as_str() == wanted));
            if found.is_none() {
                eprintln!(
                    "@problem There is no joint \"{wanted}\" in the model, so what depends on it does nothing."
                );
            }
            found
        };
        if let Some(tongue) = roamer.hunt().and_then(|hunt| joint(&hunt.tongue)) {
            commands.entity(owner).insert(Tongue(tongue));
        }
        if roamer.on_foot() {
            let feet = roamer.feet().iter().filter_map(joint);
            commands.entity(owner).insert(Legs::new(ready.entity, place, feet.collect()));
        }
    }
    for child in children.iter_descendants(ready.entity) {
        if players.contains(child) {
            commands.entity(child).insert((
                AnimationGraphHandle(graph.clone()),
                AnimationTransitions::new(),
                Playing {
                    owner,
                    moving: nodes[0],
                    resting: nodes[1],
                    swimming: nodes[2],
                    creeping: nodes[3],
                    striking: nodes[4],
                    climbing: nodes[5],
                    now: None,
                    seconds,
                    creep_seconds,
                    climb_seconds,
                    leaps: 0,
                },
            ));
        }
    }
}

fn animate(
    mut players: Query<(Entity, &mut AnimationPlayer, &mut AnimationTransitions, &mut Playing)>,
    roamers: Query<(&Roamer, Option<&Legs>)>,
) {
    for (entity, mut player, mut transitions, mut playing) in &mut players {
        let (roamer, legs) = roamers.get(playing.owner).ok().unzip();
        // Its build is read from how it rests.
        let resting = legs.flatten().is_some_and(|legs| !legs.ready());
        if let Some(part) = roamer.and_then(Roamer::leap).filter(|_| !resting) {
            // Each leap plays once, in step with the way through the air.
            let leaps = roamer.map_or(0, |roamer| roamer.leaps);
            if playing.leaps != leaps || playing.now != Some(playing.moving) {
                playing.leaps = leaps;
                playing.now = Some(playing.moving);
                transitions.play(&mut player, playing.moving, Duration::from_millis(100)).set_speed(0.0);
            }
            let at = part * playing.seconds;
            if let Some(clip) = player.animation_mut(playing.moving) {
                clip.seek_to(at);
            }
            continue;
        }
        if let Some(gone) = roamer.and_then(Roamer::striking) {
            // In step with the moment at which the tongue has to be there.
            if playing.now != Some(playing.striking) {
                playing.now = Some(playing.striking);
                transitions.play(&mut player, playing.striking, Duration::from_millis(150)).set_speed(0.0);
            }
            if let Some(clip) = player.animation_mut(playing.striking) {
                clip.seek_to(gone);
            }
            continue;
        }
        let wanted = match roamer {
            _ if resting => playing.resting,
            Some(roamer) if roamer.doing == Doing::Paddling => playing.swimming,
            Some(roamer) if roamer.doing == Doing::Creeping => playing.creeping,
            Some(roamer) if roamer.climbs_along() => playing.climbing,
            Some(roamer) if roamer.roam.lands => {
                if roamer.landed {
                    playing.resting
                } else {
                    playing.moving
                }
            }
            Some(roamer) if roamer.moving() && !matches!(roamer.kind, Kind::Hops(_)) => playing.moving,
            _ => playing.resting,
        };
        if playing.now != Some(wanted) {
            // Copies start at different moments, so they don't move in step.
            let start = entity.to_bits() as f32 * 0.618 % 3.0;
            transitions
                .play(&mut player, wanted, Duration::from_millis(300))
                .set_speed(1.0)
                .repeat()
                .seek_to(start);
            playing.now = Some(wanted);
        }
        let Some(roamer) = roamer else { continue };
        if let Some(clip) = player.animation_mut(wanted) {
            if wanted == playing.climbing && roamer.climbs_along() {
                let round = roamer.climbing_stride().max(0.001);
                clip.set_speed((roamer.speed * playing.climb_seconds / round).min(2.5));
            } else if roamer.doing == Doing::Creeping
                && let Some(hunt) = roamer.hunt()
            {
                // Backwards too, when it has come too near.
                let round = (hunt.stride * roamer.length).max(0.001);
                clip.set_speed(roamer.speed * playing.creep_seconds / round);
            } else if wanted == playing.moving {
                clip.set_speed(roamer.pace(playing.seconds));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        scene::{Hill, Terrain},
        water::Basin,
    };

    /// A hill beside a pool, with a stone on its side.
    fn world() -> (Physics, Soil, Pool) {
        let hills = vec![Hill { at: [-2.0, 0.0], radius: 2.0, height: 1.2 }];
        let terrain = Terrain {
            size: [6.0, 3.0],
            round: false,
            height: 0.3,
            hills,
            streams: vec![],
            shelves: vec![],
            rough: 0.1,
            seed: 1,
        };
        let soil = Soil::new("ground", &terrain, Vec3::ZERO);
        let mut physics = Physics::new(30.0);
        physics.follow(&soil);
        let corners: Vec<_> = (0..8)
            .map(|i| Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2 & 1) as f32) * 0.8 - 0.4)
            .map(|at| at + Vec3::new(-0.8, 0.8, 0.2))
            .collect();
        physics.add_lump(&corners);
        for side in [Vec3::X * 3.1, Vec3::NEG_X * 3.1, Vec3::Z * 1.6, Vec3::NEG_Z * 1.6] {
            let half = if side.x != 0.0 { Vec3::new(0.1, 3.0, 2.0) } else { Vec3::new(4.0, 3.0, 0.1) };
            physics.add_box(Transform::from_translation(side), half);
        }
        physics.step(1.0 / 60.0);
        let size = Vec3::new(5.98, 0.6, 2.98);
        let basin = Basin { middle: Vec3::ZERO, size, round: false, springs: &[], gravity: 30.0 };
        let pool = Pool::new(&basin, Some(&soil), |_| None);
        (physics, soil, pool)
    }

    fn area(low: Vec3, high: Vec3) -> Roam {
        Roam { within: [low, high], speed: 0.4, turn: 180.0, rest: 2.0, clear: 0.05, ..default() }
    }

    /// Runs four of them together for some minutes and checks every step.
    fn follow(roam: Roam, size: Vec3, check: impl Fn(&Roamer, Vec3, &Soil, &Pool)) {
        let (mut physics, soil, mut pool) = world();
        let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
        let mut animals: Vec<_> = (0..4)
            .map(|seed| {
                let animal = Roamer::new(&roam, size, &mut around, seed);
                around.physics.step(1.0 / 60.0);
                animal
            })
            .collect();
        let mut travelled = vec![0.0; animals.len()];
        for frame in 0..60 * 150 {
            let before: Vec<_> = animals.iter().map(|a| around.physics.body(a.body).translation()).collect();
            for animal in &mut animals {
                animal.act(&mut around, 1.0 / 60.0);
            }
            around.physics.step(1.0 / 60.0);
            if frame % 2 == 0 {
                around.pool.step(1.0 / 30.0, Some(&soil));
            }
            let places: Vec<_> = animals.iter().map(|a| around.physics.body(a.body).translation()).collect();
            for (i, animal) in animals.iter().enumerate() {
                let (at, radius) = (places[i], animal.build.radius);
                travelled[i] += at.distance(before[i]);
                assert!(at.is_finite());
                let stone = (at - Vec3::new(-0.8, 0.8, 0.2)).abs().max_element();
                assert!(stone > 0.4 + radius * 0.6, "animal {i} is inside the stone at {at}, frame {frame}");
                assert!(at.y > soil.height(at.x, at.z) + radius * 0.3, "animal {i} is in the ground at {at}");
                for (j, other) in places.iter().enumerate().take(i) {
                    let apart = at.distance(*other);
                    assert!(apart > radius * 1.5, "animals {i} and {j} overlap at {at}, frame {frame}");
                }
                check(animal, at, &soil, around.pool);
            }
        }
        for (i, far) in travelled.iter().enumerate() {
            assert!(*far > 6.0, "animal {i} only went {far} of {travelled:.1?}");
        }
    }

    #[test]
    fn fish_stay_in_the_water() {
        let roam = area(Vec3::new(0.3, 0.1, -1.3), Vec3::new(2.8, 0.6, 1.3));
        follow(roam, Vec3::new(0.06, 0.1, 0.25), |animal, at, _, pool| {
            assert_eq!(animal.kind, Kind::Swims);
            let level = pool.level(at.x, at.z).unwrap_or(0.6);
            assert!(at.y < level + 0.03, "a fish is out of the water at {at}");
        });
    }

    #[test]
    fn frogs_leap_and_never_sit_in_each_other() {
        let hop = Hop { length: 0.5, height: 0.3, seconds: 0.7 };
        let low = Vec3::new(-2.8, 0.5, -1.3);
        let roam = Roam { hop: Some(hop), ..area(low, Vec3::new(2.8, 3.0, 1.3)) };
        follow(roam, Vec3::new(0.2, 0.18, 0.3), |_, _, _, _| {});
    }

    /// Between two walls and with its goal behind one of them, it has to look for
    /// another way, and never begins a leap that it doesn't make.
    #[test]
    fn a_frog_never_makes_half_a_leap() {
        let (mut physics, soil, mut pool) = world();
        for z in [-0.5, 0.5] {
            let wall = Transform::from_xyz(1.0, 0.8, z);
            physics.add_box(wall, Vec3::new(1.6, 0.8, 0.05));
        }
        physics.step(1.0 / 60.0);
        let hop = Hop { length: 0.7, height: 0.24, seconds: 0.8 };
        let low = Vec3::new(-2.8, 0.2, -1.3);
        let roam = Roam { hop: Some(hop), ..area(low, Vec3::new(2.8, 3.0, 1.3)) };
        let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
        let mut dry = Pool::default();
        around.pool = &mut dry;
        let mut frog = Roamer::new(&roam, Vec3::new(0.2, 0.15, 0.3), &mut around, 3);
        let ground = soil.height(1.0, 0.0);
        frog.put(around.physics, Vec3::new(1.0, ground + 0.15, 0.0));
        let (mut flights, mut broken, mut far) = (0, 0, 0.0_f32);
        let mut before = Doing::Going;
        let mut from = Vec3::ZERO;
        let mut trail = String::new();
        for _ in 0..60 * 60 {
            frog.act(&mut around, 1.0 / 60.0);
            around.physics.step(1.0 / 60.0);
            let at = around.physics.body(frog.body).translation();
            if matches!(frog.doing, Doing::Flying(..) | Doing::Landing(_)) {
                let speed = around.physics.body(frog.body).linvel();
                trail += &format!("{at:.3} {speed:.2} ground {:.3}; ", soil.height(at.x, at.z));
            } else {
                trail.clear();
            }
            match (before, frog.doing) {
                (Doing::Crouching(_), Doing::Flying(..)) => (flights, from) = (flights + 1, at),
                (Doing::Crouching(_), Doing::Crouching(_)) | (Doing::Going, _) => {}
                (Doing::Crouching(_), _) => broken += 1,
                (Doing::Flying(..), Doing::Landing(_)) => {
                    let leap = (at - from).xz().length();
                    assert!(
                        leap > 0.25,
                        "it came down {leap} from where it was, {from}, by {}: {trail}",
                        frog.leap_by
                    );
                    far += leap;
                }
                _ => {}
            }
            before = frog.doing;
        }
        assert_eq!(broken, 0, "of {flights} leaps");
        assert!(flights > 10 && far > 3.0, "only {flights} leaps, {far} far");
    }

    #[test]
    fn walkers_stay_out_of_the_water() {
        let low = Vec3::new(-2.8, 0.66, -1.3);
        let roam = Roam { walk: true, ..area(low, Vec3::new(2.8, 3.0, 1.3)) };
        follow(roam, Vec3::new(0.15, 0.12, 0.3), |animal, at, soil, _| {
            let above = at.y - soil.height(at.x, at.z);
            assert!(above < animal.build.radius * 3.0 + 0.85, "{above} above the ground");
            assert!(at.y > 0.55, "a walker is in the water at {at}");
        });
    }

    #[test]
    fn a_fish_falls_when_the_water_is_gone() {
        let (mut physics, soil, mut pool) = world();
        let roam = area(Vec3::new(0.3, 0.1, -1.3), Vec3::new(2.8, 0.6, 1.3));
        let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
        let mut fish = Roamer::new(&roam, Vec3::new(0.06, 0.1, 0.25), &mut around, 1);
        let mut dry = Pool::default();
        let mut around = Around { physics: around.physics, soil: Some(&soil), pool: &mut dry };
        for _ in 0..240 {
            fish.act(&mut around, 1.0 / 60.0);
            around.physics.step(1.0 / 60.0);
        }
        let at = around.physics.body(fish.body).translation();
        assert!(at.y < soil.height(at.x, at.z) + 0.25, "it still floats at {at}");
    }
}
