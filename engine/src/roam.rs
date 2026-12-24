//! Moves animals around by themselves. Each has a real body: it decides where to
//! go, and physics decides what happens. So animals never enter stones or each
//! other, fall when there is nothing under them, and float or swim in water.

use std::time::Duration;

use bevy::{gltf::Gltf, prelude::*, world_serialization::WorldInstanceReady};
use rapier3d::prelude::RigidBodyHandle;

use crate::{
    flight::{self, Wings},
    habits::{self, Mind, Task},
    hunt::{Hunting, Tongue},
    legs::{Legs, plane},
    physics::{ANIMAL, Build, EASE, FIXED, Group, LOOSE, Physics, WALL},
    scene::{Hop, Hunt, Life, Roam},
    shapes::Random,
    soil::Soil,
    triggers::{self, Deed, Event, Facts, Senses, State, When},
    water::Pool,
    ways::Walker,
};

mod climb;

/// Moves an object around. Its transform is the place where it stands, or the
/// middle of something that swims or flies.
#[derive(Component)]
pub struct Roamer {
    pub(crate) roam: Roam,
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
    /// How far a long body on foot points up, in radians.
    pitch: f32,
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
    unplaced: bool,
    /// How often it was put somewhere because it is new there.
    comes: u32,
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
    /// Stuck to a tongue.
    held: bool,
    /// Seconds until another one like it comes along.
    away: f32,
    /// Until then it is held where it was put, while the others are placed.
    started: bool,
    /// Its body and lengths when it is full-grown, and how large it is now.
    full: (Build, f32, f32),
    size: f32,
    /// Somewhere to go and stay for a while, and the last one it finished.
    pub errand: Option<Errand>,
    pub done: Option<Entity>,
    /// Has a piece of food with it.
    pub carries: bool,
    /// Seconds since it died.
    dead: Option<f32>,
    /// Habits, chases and who it follows.
    pub mind: Mind,
    /// For a flier that is held up by its own speed.
    pub wings: Option<Box<Wings>>,
    route: Route,
    /// How many goals in a row it found no way to.
    lost: u8,
    /// Something to eat that it found no way to.
    pub refused: Option<Entity>,
    /// Where it found no way out, and how often.
    penned: (Vec3, u8),
    /// Where it last came down from something steep, or didn't get up it.
    climbed: Option<Vec3>,
    /// What physics finds out about it.
    pub senses: Senses,
    /// How much it needs to sleep: from 1 on it looks for a place.
    tired: f32,
    /// Seconds that lying down and getting up take, if its model can do that.
    bed: Option<[f32; 2]>,
    /// Something has roused it, so it gets up.
    woken: bool,
    /// Its legs have given way: its body and legs are left to physics.
    limp: bool,
    /// Which way it faced before the last step.
    faced: Vec3,
    /// Which of its reactions has a clip that plays now, and how many such
    /// events there were, since each is played once.
    reacting: Option<usize>,
    reacted: u32,
}

/// The way it goes on foot.
#[derive(Default)]
struct Route {
    /// Where it still has to turn, the next one last.
    points: Vec<Vec3>,
    /// What it is a way to, and whether it gets there.
    to: Option<Vec3>,
    arrives: bool,
    /// Whether it has room to turn at the end of it.
    roomy: bool,
    /// How often it was held up on the way.
    held: u8,
    /// How far it turns aside for another animal, and seconds until it looks
    /// for others again.
    lean: f32,
    look: f32,
}

/// A way to something to eat, or home.
#[derive(Clone, Copy, Debug)]
pub struct Errand {
    pub to: Entity,
    at: Vec3,
    /// From how far away its mouth reaches that.
    near: f32,
    /// Seconds it stays there, and whether it has come.
    stay: f32,
    there: bool,
    /// Ways it has tried so far, every second one around something.
    tries: u8,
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
    /// For what can leap: on foot, step by step, and seconds until it feels
    /// again whether it can go on like that.
    Strolling(f32),
}

/// What it does once it faces the right way.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Then {
    Leap,
    /// Goes to what it wants to climb.
    Near,
    /// Whatever comes.
    Look,
    /// Goes there on foot.
    Stroll,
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
/// creeping up, striking, eating, dying and carrying.
#[derive(Component)]
pub struct Clips {
    file: Handle<Gltf>,
    names: [Option<String>; 9],
    /// Those of habits, chases and flights.
    others: Vec<Option<String>>,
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
    eating: AnimationNodeIndex,
    carrying: AnimationNodeIndex,
    /// Not every model has one.
    dying: Option<AnimationNodeIndex>,
    now: Option<AnimationNodeIndex>,
    /// Lengths of the moving and the creeping animation in seconds.
    seconds: f32,
    creep_seconds: f32,
    climb_seconds: f32,
    leaps: u32,
    /// The last event that a clip was played for.
    reacted: u32,
    /// The other animations and how long each lasts.
    others: Vec<(AnimationNodeIndex, f32)>,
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
        let wings = roam.flight.as_ref().filter(|_| kind == Kind::Flies);
        let wings = wings.map(|flight| Box::new(Wings::new(flight, roam.speed, &mut random)));
        // Not all of them get tired at the same time.
        let tired = if roam.sleep.is_some() { random.between(0.0, 0.7) } else { 0.0 };
        let after = roam.chase.as_ref().map_or(0.0, |chase| random.between(0.1, 1.0) * chase.every);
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
            pitch: 0.0,
            speed: 0.0,
            rest,
            doing: Doing::Going,
            leaps: 0,
            leap_by: Vec3::ZERO,
            gets_on: 0.0,
            put: false,
            got_to: (middle, 0.0),
            in_water: kind == Kind::Swims,
            aloft: 0.0,
            stance: Vec::new(),
            leg: 0.0,
            holds: 1.0,
            uneasy: 0.0,
            lies: facing,
            unplaced: false,
            comes: 0,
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
            held: false,
            away: 0.0,
            wings,
            started: false,
            full: (build, size.z.max(0.001), size.x.min(size.z * 1.2)),
            size: 1.0,
            errand: None,
            done: None,
            carries: false,
            dead: None,
            route: Route::default(),
            lost: 0,
            refused: None,
            penned: (Vec3::ZERO, 0),
            climbed: None,
            senses: Senses::default(),
            limp: false,
            faced: facing * Vec3::Z,
            reacting: None,
            reacted: 0,
            mind: Mind { hungry: after, spots: vec![None; roam.habits.len()], ..default() },
            tired,
            bed: None,
            woken: false,
        };
        let start = roamer.somewhere(around, None);
        let body = around.physics.body_mut(body);
        body.set_translation(start, true);
        body.set_rotation(facing, true);
        body.lock_translations(true, true);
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

    /// Tells it where the things are that it has habits at.
    pub fn knows(&mut self, place: impl Fn(&str) -> Option<(Vec3, f32)>) {
        self.mind.spots = self.roam.habits.iter().map(|habit| place(habit.at.as_deref()?)).collect();
    }

    /// Lets a flier see whether it is quiet at its food.
    pub fn notice(&mut self, walkers: &[Vec3]) {
        if let Some(wings) = &mut self.wings {
            wings.notice(&self.mind.spots, &self.roam, walkers, &mut self.random);
        }
    }

    fn set_off(&mut self, task: Task) {
        if crate::times::wanted() {
            let does = match task {
                Task::Going { habit, .. } => format!("goes to {}", self.roam.habits[habit].animation),
                Task::Busy { clip, .. } => {
                    let clips = self.roam.other_clips();
                    format!("plays {}", clips.get(clip).cloned().flatten().unwrap_or_default())
                }
                Task::Chasing { .. } => "chases".into(),
                Task::Fleeing { .. } => "flees".into(),
                Task::ToBed { there, .. } => if there { "stops to lie down" } else { "goes to sleep" }.into(),
                Task::Free => "wanders".into(),
            };
            eprintln!("@time {} {does}", self.name);
        }
        self.mind.task = task;
        self.errand = None;
        self.route = Route::default();
        self.rest = 0.0;
        self.got_to = (Vec3::INFINITY, 0.0);
    }

    /// Back to wandering.
    pub fn wander(&mut self) {
        self.mind.task = Task::Free;
        self.rest = self.random.between(0.2, 1.5);
    }

    pub fn go_after(&mut self, prey: Entity, at: Vec3, reach: f32, seconds: f32) {
        self.mind.after = Some((prey, seconds));
        self.set_off(Task::Chasing { prey, to: at, reach, left: seconds });
    }

    /// Runs to the place, of a few, that is farthest from `from`.
    pub fn flee_from(&mut self, around: &Around, from: Vec3) {
        if !matches!(self.kind, Kind::Walks) {
            return;
        }
        if self.is_abed() {
            // First it has to get up.
            self.rouse(triggers::STARTLED);
            return;
        }
        self.senses.tell(triggers::STARTLED, 1.0);
        let at = around.physics.body(self.body).translation();
        let good = |to: Vec3| to.xz().distance(from.xz()) - 0.4 * to.xz().distance(at.xz());
        let leader = self.mind.leader.take();
        let places: Vec<_> = (0..12).map(|_| self.somewhere(around, None)).collect();
        self.mind.leader = leader;
        if let Some(to) = places.into_iter().max_by(|&a, &b| good(a).total_cmp(&good(b))) {
            self.set_off(Task::Fleeing { to, from, left: 6.0 });
        }
    }

    /// Cuts its rest short, to catch up.
    pub fn hurry_along(&mut self) {
        self.rest = self.rest.min(0.001);
    }

    /// The place among the other animations of what it does because of
    /// something, and for an event how many there were.
    fn reaction(&self) -> Option<(usize, Option<u32>)> {
        let i = self.reacting?;
        let once = !matches!(self.roam.reacts.get(i)?.when, When::Is(_));
        Some((self.roam.reaction_clip(i), once.then_some(self.reacted)))
    }

    /// Its place among the other animations, if it is playing one of them.
    fn other_clip(&self) -> Option<usize> {
        let first = self.roam.habits.len();
        match self.mind.task {
            Task::Busy { clip, .. } => Some(clip),
            Task::Chasing { .. } => Some(first),
            Task::Fleeing { .. } => Some(first + 2),
            Task::Free | Task::Going { .. } | Task::ToBed { .. } => None,
        }
    }

    /// How fast it goes now, and how far one round of the animation carries it.
    fn gait(&self) -> (f32, Option<f32>) {
        let (chase, flee) = (self.roam.chase.as_ref(), self.roam.flee.as_ref());
        match self.mind.task {
            Task::Chasing { .. } => chase.map(|chase| (chase.speed, chase.stride)),
            Task::Fleeing { .. } => flee.map(|flee| (flee.speed, flee.stride)),
            _ => None,
        }
        .unwrap_or(match self.mind.task {
            Task::Fleeing { .. } => (self.roam.speed * 1.6, self.roam.stride),
            _ => (self.roam.speed, self.roam.stride),
        })
    }

    /// Whether it lies down, sleeps or gets up from that.
    pub fn is_abed(&self) -> bool {
        self.bed_stage().is_some()
    }

    /// 0 while it lies down, 1 while it sleeps and 2 while it gets up.
    fn bed_stage(&self) -> Option<usize> {
        let Task::Busy { clip, .. } = self.mind.task else { return None };
        clip.checked_sub(self.roam.bed_clip()?).filter(|stage| *stage < 3)
    }

    /// Tells it once that something disturbs its sleep. What then happens is up
    /// to how it reacts to that.
    pub fn rouse(&mut self, by: &'static str) {
        if !self.woken && self.bed_stage().is_some_and(|stage| stage < 2) {
            self.senses.tell(by, 1.0);
        }
    }

    /// Whether its model can lie down, and how long that and getting up take.
    pub fn knows_its_bed(&mut self, bed: Option<[f32; 2]>) {
        self.bed = bed;
    }

    /// Being up makes it tired, the more it does, and lying down takes that away.
    fn gets_tired(&mut self, seconds: f32) {
        let Some(sleep) = &self.roam.sleep else { return };
        if self.bed_stage().is_some_and(|stage| stage < 2) {
            self.tired -= seconds / sleep.seconds;
            return;
        }
        let eats = match self.mind.task {
            Task::Busy { clip, .. } => {
                let habit = self.roam.habits.get(clip);
                habit.and_then(|habit| habit.at.as_deref()).is_some_and(|at| at != "water")
            }
            _ => self.errand.is_some_and(|errand| errand.there),
        };
        let effort = match self.mind.task {
            Task::Chasing { .. } | Task::Fleeing { .. } => 3.0,
            // A full belly makes sleepy.
            _ if eats => 2.0,
            _ if self.speed > self.roam.speed * 0.2 => 1.0,
            _ => 0.5,
        };
        self.tired = (self.tired + effort * seconds / sleep.every).min(1.5);
    }

    /// Somewhere flat and dry where it can lie, away from the others.
    fn bed(&mut self, around: &Around, at: Vec3) -> Option<Vec3> {
        let half = self.length * 0.45;
        let mut best = None;
        for _ in 0..16 {
            let place = self.somewhere(around, Some(at));
            let ground = |off: Vec3| {
                let ground = around.physics.below(place + off + Vec3::Y * half, half * 3.0, FIXED)?;
                Some(ground.height)
            };
            let Some(middle) = ground(Vec3::ZERO) else { continue };
            let is_flat = (0..8).all(|i| {
                let way = Quat::from_rotation_y(i as f32 * std::f32::consts::FRAC_PI_4) * Vec3::Z;
                let [near, far] = [0.5, 1.0].map(|part| ground(way * half * part));
                near.zip(far).is_some_and(|(near, far)| {
                    (near - middle).abs().max((far - middle).abs()) < self.length * 0.06
                })
            });
            let is_dry = around.pool.level(place.x, place.z).is_none_or(|level| level < middle);
            if !is_flat || !is_dry {
                continue;
            }
            // Three lengths away from anybody is quiet enough, and nearer is better.
            let quiet = (around.physics.nearest_animal(self.body, place) / self.length).min(3.0);
            let good = quiet - place.distance(at) / self.length * 0.1;
            if best.is_none_or(|(before, _)| good > before) {
                best = Some((good, place));
            }
        }
        best.map(|(_, place)| place)
    }

    /// Goes to sleep if it is tired, and says whether it does.
    fn turns_in(&mut self, around: &Around) -> bool {
        if self.tired < 1.0 {
            return false;
        }
        let Some(sleep) = &self.roam.sleep else { return false };
        if self.bed.is_none() {
            // It can't lie down, so it dozes standing.
            (self.rest, self.tired) = (sleep.seconds, 0.0);
            return true;
        }
        let at = around.physics.body(self.body).translation();
        let Some(to) = self.bed(around, at) else { return false };
        self.set_off(Task::ToBed { to, there: false });
        true
    }

    /// Lies down, sleeps or gets up, each once the one before is over.
    fn next_stage(&mut self, stage: usize) {
        let (Some(first), Some([lie, rise])) = (self.roam.bed_clip(), self.bed) else {
            self.wander();
            return;
        };
        let left = [lie, f32::INFINITY, rise][stage.min(2)];
        self.set_off(Task::Busy { clip: first + stage, left, face: None });
        self.woken &= stage > 0;
    }

    /// At the end of a trip: a rest, or one of its habits.
    fn arrive(&mut self, around: &Around) {
        if self.turns_in(around) {
            return;
        }
        let rest = self.random.between(0.0, self.roam.rest).max(0.001);
        let Some(i) = habits::choose(&self.roam.habits, &mut self.random) else {
            self.rest = rest;
            return;
        };
        let habit = &self.roam.habits[i];
        let seconds = habit.seconds * self.random.between(0.8, 1.3);
        match habit.at.as_deref() {
            None => self.set_off(Task::Busy { clip: i, left: seconds, face: None }),
            Some("water") => {
                let reach = self.length * 0.55 + 0.05;
                match habits::shore(around, self.roam.within, reach, &mut self.random) {
                    Some((stand, face)) => self.set_off(Task::Going { habit: i, to: stand, face, room: 0.0 }),
                    None => self.rest = rest,
                }
            }
            Some(_) => match self.mind.spots.get(i).copied().flatten() {
                Some((spot, room)) => self.set_off(Task::Going { habit: i, to: spot, face: spot, room }),
                None => self.rest = rest,
            },
        }
    }

    /// Standing still at what it is busy with.
    fn busy(&mut self, at: Vec3, seconds: f32) -> bool {
        let Task::Busy { clip, left, face } = self.mind.task else { return false };
        if let Some(face) = face {
            self.turn_to((face - at).with_y(0.0), seconds);
        }
        self.speed *= (-6.0 * seconds).exp();
        let stage = self.bed_stage();
        let has_slept = stage == Some(1) && (self.woken || self.tired <= 0.0);
        if left > seconds && !has_slept {
            self.mind.task = Task::Busy { clip, left: left - seconds, face };
        } else if let Some(stage) = stage.filter(|stage| *stage < 2) {
            self.next_stage(stage + 1);
        } else {
            self.wander();
        }
        true
    }

    /// Whether it has got to the end of its way, and what then.
    fn got_there(&mut self, around: &Around, at: Vec3, to: Vec3, held: bool) -> bool {
        let far = (to - at).xz().length();
        let top = self.gait().0;
        match self.mind.task {
            // What it walks to is solid, so being stopped by it is being there.
            Task::Going { habit, face, room, .. } => {
                let near = self.stops_at(room);
                let there = far < near || held && far < near + self.length * 0.6;
                if there {
                    let long = self.roam.habits[habit].seconds * self.random.between(0.8, 1.3);
                    self.set_off(Task::Busy { clip: habit, left: long, face: Some(face) });
                } else if held {
                    self.wander();
                }
                there || held
            }
            Task::Chasing { reach, .. } => {
                if far < reach || held && far < reach * 2.0 {
                    let clip = self.roam.habits.len() + 1;
                    self.set_off(Task::Busy { clip, left: 1.6, face: Some(to) });
                    true
                } else {
                    if held {
                        self.wander();
                    }
                    held
                }
            }
            Task::Fleeing { left, .. } => {
                let done = far < self.build.radius * 2.0 || held || left <= 0.0;
                if done {
                    self.wander();
                }
                done
            }
            Task::ToBed { to, .. } => {
                let there = far < self.build.radius * 2.0;
                if there {
                    // It comes to a stand before it lies down.
                    self.set_off(Task::ToBed { to, there });
                    self.rest = 1.0;
                } else if held {
                    self.wander();
                }
                there || held
            }
            Task::Free | Task::Busy { .. } => {
                // Its nose may be there already, in front of something.
                let nose = (self.build.half + self.build.radius) * 1.1;
                let there = far < (top * 0.5).max(self.build.radius) || held && far < nose;
                if there {
                    self.arrive(around);
                }
                there
            }
        }
    }

    /// Whether it is ready to go after something now.
    pub fn wants_to_hunt(&self) -> bool {
        self.hungry <= 0.0
            && self.dead.is_none()
            && self.aloft < 0.1
            && matches!(self.doing, Doing::Going | Doing::Creeping | Doing::Strolling(_))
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
        self.landed && !self.held && self.away <= 0.0 && self.dead.is_none()
    }

    /// Whether it has been eaten, and no other has come yet.
    pub fn is_away(&self) -> bool {
        self.away > 0.0
    }

    /// Takes off in a hurry.
    pub fn dash(&mut self, speed: Vec3, seconds: f32) {
        self.dash = Some((speed, seconds));
        self.errand = None;
        self.landed = false;
        self.landing = false;
    }

    /// Puts it somewhere, from where it goes on by itself.
    #[cfg(test)]
    pub fn put(&mut self, physics: &mut Physics, at: Vec3) {
        self.put = true;
        self.doing = Doing::Going;
        self.goal = at;
        self.got_to = (at, 0.0);
        let body = physics.body_mut(self.body);
        body.set_translation(at, true);
        body.set_linvel(Vec3::ZERO, true);
    }

    pub fn hold(&mut self, physics: &mut Physics) {
        self.held = true;
        self.dash = None;
        self.errand = None;
        self.landed = false;
        physics.body_mut(self.body).set_enabled(false);
    }

    /// Eaten or rotted. After a while another one flies in, or is born.
    pub fn leave(&mut self, physics: &mut Physics) {
        let is_born =
            self.life().is_some_and(|life| life.born.is_some() || life.becomes.is_some() || life.dead);
        self.held = false;
        self.limp = false;
        self.mind.forget();
        self.away = if is_born { f32::INFINITY } else { self.random.between(15.0, 40.0) };
        physics.body_mut(self.body).set_enabled(false);
    }

    /// A young one that starts its life here. Says whether there was room.
    pub fn come(&mut self, physics: &mut Physics, at: Vec3, size: f32) -> bool {
        let build = self.full.0.scaled(size);
        let at = at + Vec3::Y * build.radius * 0.3;
        if !physics.fits(build, at, self.facing, Some(self.body)) {
            return false;
        }
        self.size = 0.0;
        self.grow(physics, size);
        let body = physics.body_mut(self.body);
        body.set_enabled(true);
        body.set_translation(at, true);
        body.set_linvel(Vec3::ZERO, true);
        body.enable_ccd(false);
        physics.bumps(self.body, true);
        self.comes += 1;
        (self.away, self.dead, self.errand, self.dash) = (0.0, None, None, None);
        (self.landed, self.landing, self.doing) = (false, false, Doing::Going);
        self.rest = self.random.between(1.0, 3.0);
        (self.goal, self.got_to) = (at, (at, 0.0));
        true
    }

    /// Becomes this large, compared to a full-grown one.
    pub fn grow(&mut self, physics: &mut Physics, size: f32) {
        // A little at a time can't be seen.
        if (size - self.size).abs() < 0.01 * size && (size < 1.0 || self.size >= 1.0) {
            return;
        }
        let (build, length, wide) = self.full;
        self.size = size;
        (self.build, self.length, self.wide) = (build.scaled(size), length * size, wide * size);
        physics.resize(self.body, self.build);
    }

    pub fn life(&self) -> Option<&Life> {
        self.roam.life.as_ref()
    }

    /// Hunger that comes faster than time goes by.
    pub fn get_hungry(&mut self, seconds: f32) {
        self.hungry -= seconds;
    }

    pub fn is_dead(&self) -> bool {
        self.dead.is_some()
    }

    /// Whether nothing else is going on with it.
    pub fn can_die(&self) -> bool {
        !self.held
            && self.dash.is_none()
            && matches!(self.doing, Doing::Going | Doing::Paddling | Doing::Strolling(_))
    }

    pub fn die(&mut self, physics: &mut Physics) {
        physics.bumps(self.body, false);
        physics.body_mut(self.body).enable_ccd(true);
        self.dead = Some(0.0);
        self.limp = false;
        self.mind.forget();
        (self.errand, self.done, self.prey, self.carries) = (None, None, None, false);
        self.hunting = Hunting::default();
        self.landed = false;
        self.landing = false;
        self.speed = 0.0;
        self.doing = Doing::Going;
    }

    /// Whether it walks and keeps off the water here.
    pub fn is_of_the_land(&self, pool: &Pool, at: Vec3) -> bool {
        self.walks() && pool.level(at.x, at.z).is_some_and(|level| self.roam.within[0].y > level)
    }

    pub fn walks(&self) -> bool {
        self.kind == Kind::Walks
    }

    pub fn swims(&self) -> bool {
        self.kind == Kind::Swims
    }

    pub fn flies(&self) -> bool {
        self.kind == Kind::Flies
    }

    /// How far its middle is above what it sits on.
    pub fn sits(&self) -> f32 {
        self.foot()
    }

    /// Whether it could go somewhere now.
    pub fn is_free(&self) -> bool {
        self.errand.is_none()
            && self.prey.is_none()
            && self.dash.is_none()
            && !self.held
            && !self.limp
            && self.dead.is_none()
            // Those with wings look for their food themselves.
            && self.wings.is_none()
            && self.mind.task == Task::Free
            && self.doing == Doing::Going
            && !matches!(self.kind, Kind::Hops(_))
    }

    /// Whether this is in or beside its area, and in water only for swimmers.
    pub fn can_eat_at(&self, soil: Option<&Soil>, pool: &Pool, at: Vec3) -> bool {
        let [low, high] = self.roam.within;
        let beside = (at.xz() - at.xz().clamp(low.xz() - 0.4, high.xz() + 0.4)).length() == 0.0;
        let under = pool.level(at.x, at.z).is_some_and(|level| at.y < level - self.build.radius);
        // What walks stays off the bottom of the pool, whatever lies in it.
        let dry = !self.on_foot() || soil.is_none_or(|soil| soil.height(at.x, at.z) > low.y - 0.08);
        beside && dry && under == self.swims() && (self.flies() || at.y > low.y - 0.3 && at.y < high.y + 0.6)
    }

    /// Whether there is room to come down to this place.
    pub fn can_land(&self, physics: &Physics, at: Vec3) -> bool {
        let above = at + Vec3::Y * (self.build.radius * 3.0 + 0.1);
        physics.clear_way(self.build, above, at) > 0.95
    }

    pub fn go_to(&mut self, physics: &Physics, to: Entity, at: Vec3, near: f32, stay: f32) {
        let from = physics.body(self.body).translation();
        self.errand = Some(Errand { to, at, near, stay, there: false, tries: 0 });
        (self.landed, self.rest) = (false, 0.0);
        self.route = Route::default();
        if self.on_foot() {
            (self.goal, self.got_to) = (at, (from, 0.0));
        } else {
            self.take_way(from);
        }
    }

    /// Straight to where it is going, or a little to the side if that didn't
    /// work the last time. Says whether it still goes there.
    fn take_way(&mut self, from: Vec3) -> bool {
        let Some(errand) = &mut self.errand else { return false };
        errand.tries += 1;
        self.got_to = (from, 0.0);
        self.landing = false;
        if errand.tries > 11 {
            self.errand = None;
            return false;
        }
        if errand.tries % 2 == 1 {
            self.goal = errand.at;
            self.landing = self.kind == Kind::Flies;
            return true;
        }
        let side = if self.random.unit() < 0.5 { -1.0 } else { 1.0 };
        let turn = Quat::from_rotation_y(side * self.random.between(0.8, 1.9));
        let way = turn * (errand.at - from).with_y(0.0).normalize_or(Vec3::Z);
        let far = self.random.between(1.0, 3.0) * self.length.max(0.12);
        let up = if self.on_foot() { 0.0 } else { self.random.between(0.0, 0.4) };
        self.goal = from + way * far + Vec3::Y * up;
        true
    }

    /// Whether it is at the place itself, and not only on a way around.
    fn is_there(&mut self, off: f32) -> bool {
        let Some(errand) = &mut self.errand else { return false };
        errand.there = errand.at == self.goal && off < errand.near;
        errand.there
    }

    /// Stays where the food is and eats.
    fn feed(&mut self, around: &mut Around, at: Vec3, errand: Errand, seconds: f32) {
        let to = errand.at - at;
        let level = to.with_y(0.0);
        let on_foot = self.on_foot();
        self.speed = 0.0;
        if on_foot {
            self.feels_ground(around, at, seconds);
        }
        self.turn_to(
            match self.kind {
                Kind::Flies => (self.facing * Vec3::Z).with_y(0.0),
                Kind::Swims => to.with_y(to.y.clamp(-level.length(), level.length())),
                _ => level,
            },
            seconds,
        );
        let speed = match self.kind {
            // Little bites, back and forth.
            Kind::Swims => {
                let off = to.length() - errand.near * 0.8;
                let bite = (errand.stay * 5.5).sin() * self.length * 0.5;
                to.normalize_or_zero() * (off * 2.0 + bite)
            }
            Kind::Flies => (to * 6.0).clamp_length_max(0.3),
            _ => Vec3::ZERO,
        };
        around.physics.grip(self.body, if on_foot { 1.2 } else { 0.0 });
        let facing = self.lies_along(around, at, seconds);
        let body = around.physics.body_mut(self.body);
        body.set_gravity_scale(if on_foot { 1.0 } else { 0.0 }, true);
        body.set_rotation(facing, true);
        let speed = if on_foot { speed.with_y(body.linvel().y) } else { speed };
        body.set_linvel(speed, true);
        let stay = errand.stay - seconds;
        if stay > 0.0 {
            self.errand = Some(Errand { stay, ..errand });
            return;
        }
        (self.done, self.errand) = (Some(errand.to), None);
        (self.landed, self.landing) = (false, false);
        self.got_to = (at, 0.0);
        self.goal = self.somewhere(around, Some(at));
    }

    /// A body does nothing. It falls, and sinks or floats.
    fn lie(&mut self, around: &mut Around, at: Vec3, speed: Vec3, under: f32, seconds: f32) {
        let slower = (-4.0 * seconds).exp();
        let radius = self.build.radius;
        // The smaller it is, the more the air holds it. It also never falls its own
        // size in one step, which would take it through the ground.
        let fall = (radius * 45.0).min(1.6);
        let mut speed = (speed * Vec3::new(slower, 1.0, slower)).max(Vec3::new(-9.0, -fall, -9.0));
        let in_water = under > radius;
        if in_water {
            // Those that live in water sink, and the others stay on top of it.
            let rise = if self.swims() { -0.12 } else { ((under - radius) * 4.0).min(0.3) };
            let flow = around.pool.flow(at.x, at.z) * 0.6;
            speed = speed.lerp(Vec3::new(flow.x, rise, flow.y), 1.0 - slower);
        }
        around.physics.grip(self.body, 1.2);
        let facing = self.lies_along(around, at, seconds);
        let body = around.physics.body_mut(self.body);
        body.set_gravity_scale(if in_water { 0.0 } else { 0.5 }, true);
        body.set_rotation(facing, true);
        body.set_linvel(speed, true);
    }

    /// After others have pushed it: small feet hold on, so it is shoved aside and
    /// not kicked away. A dead one is lifted back out of the ground, which others
    /// press it into when they climb over it.
    pub fn stay_put(&self, physics: &mut Physics, soil: &Soil) {
        if self.away > 0.0 {
            return;
        }
        if self.dead.is_none() {
            let body = physics.body_mut(self.body);
            let speed = body.linvel();
            let most = (self.roam.speed * 2.5).max(0.1);
            if self.kind == Kind::Walks && speed.xz().length() > most {
                let along = speed.xz().clamp_length_max(most);
                body.set_linvel(Vec3::new(along.x, speed.y.min(most), along.y), true);
            }
            return;
        }
        let radius = self.build.radius;
        let body = physics.body_mut(self.body);
        let at = body.translation();
        let top = soil.height(at.x, at.z);
        if at.y < top + radius * 0.6 {
            let speed = body.linvel();
            let up = ((top + radius - at.y) * EASE).min(1.0);
            body.set_linvel(speed.with_y(speed.y.max(up)), true);
        }
    }

    /// Where to put it, if it has got to where it can't come back from by itself:
    /// into the ground, out of the glass, or below everything. That is the
    /// nearest place that will do. One that is only far from its area isn't lost,
    /// its next way leads home.
    fn freed(&mut self, around: &Around, at: Vec3) -> Option<Vec3> {
        let inside = around.physics.inside;
        let [low, high] = self.roam.within;
        let top = inside.map_or(high.y, |inside| inside.high.y.max(high.y)) + 6.0;
        if !at.is_finite() || at.y < low.y.min(0.0) - 3.0 || at.y > top {
            return Some(self.somewhere(around, None));
        }
        let half = self.half();
        let back = inside.filter(|inside| at.xz() != at.xz().clamp(inside.low.xz(), inside.high.xz()));
        let back = back.map(|inside| at + inside.push_in(at - half, at + half).0);
        let deep = |soil: &&Soil| soil.distance(at) < -self.build.radius.min(soil.knows() * 0.9);
        match (back, around.soil) {
            (Some(back), Some(soil)) => {
                let least = soil.height(back.x, back.z) + self.build.radius * 1.1;
                Some(back.with_y(back.y.max(least)))
            }
            (Some(back), None) => Some(back),
            (None, soil) => soil
                .filter(deep)
                .map(|soil| at.with_y(soil.height(at.x, at.z) + self.build.radius * 1.1))
                .filter(|place| place.y > at.y),
        }
    }

    /// Whether something else carries it, so that it isn't where its body is.
    pub fn is_held(&self) -> bool {
        self.held
    }

    /// How often it was put somewhere because it is new there, for the check.
    pub fn comes(&self) -> u32 {
        self.comes
    }

    /// The fastest that it goes by itself.
    pub fn top_speed(&self) -> f32 {
        let runs = [
            self.roam.chase.as_ref().map(|chase| chase.speed),
            self.roam.flee.as_ref().map(|flee| flee.speed),
        ];
        runs.into_iter().flatten().fold(self.roam.speed * 1.6, f32::max)
    }

    /// Whether it lives on the ground.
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

    /// Whether the water is too deep here to stand in. What swims already floats
    /// higher than it would stand, so then the ground below decides, or it would
    /// begin to swim over and over again.
    fn swims_here(&self, around: &Around, at: Vec3, under: f32) -> bool {
        let deep = self.build.radius * 1.5;
        if self.doing != Doing::Paddling || !self.leaps_about() || under < -self.build.radius {
            return under > deep;
        }
        let ground = around.physics.below(at, deep + self.build.radius, FIXED);
        ground.is_none_or(|ground| under + (at.y - self.build.radius - ground.height) > deep)
    }

    /// Whether deep water makes it swim. What lives in both just walks on, and
    /// so does what is as slow as a snail: a current would only take it along.
    fn floats(&self, level: f32) -> bool {
        let swims = self.kind == Kind::Walks && self.roam.within[0].y > level && self.roam.speed > 0.08;
        matches!(self.kind, Kind::Hops(_)) || swims
    }

    /// A free place to go, as the middle of the body. With `from`, one that it
    /// can go to in a straight line.
    fn somewhere(&mut self, around: &Around, from: Option<Vec3>) -> Vec3 {
        let [mut low, mut high] = self.roam.wanders.unwrap_or(self.roam.within);
        // One that follows another keeps to where that one is.
        // On foot most trips are short ones.
        let is_home = |from: &Vec3| from.xz().clamp(low.xz(), high.xz()).distance(from.xz()) < 0.1;
        // From outside of its area it goes back into the middle of that, and not
        // along its edge.
        let near_here = from.filter(is_home).filter(|_| self.on_foot() && self.random.unit() < 0.75);
        let around_it = near_here.map(|from| (from, (self.length * 8.0).max(1.0)));
        if let Some((middle, near)) = self.mind.leader.or(around_it) {
            let [from_x, to_x] = [middle.x - near, middle.x + near].map(|x| x.clamp(low.x, high.x));
            let [from_z, to_z] = [middle.z - near, middle.z + near].map(|z| z.clamp(low.z, high.z));
            (low.x, high.x, low.z, high.z) = (from_x, to_x, from_z, to_z);
        }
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
                if self.is_wet(around, at.with_y(ground.height)) {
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

    /// Forgets what it was after and heads for the nearest ground that is high
    /// enough for it, unless it is on its way to such a place already.
    fn go_ashore(&mut self, around: &Around, at: Vec3) {
        let low = self.roam.within[0].y;
        let Some(soil) = around.soil else { return };
        if self.errand.is_none() && self.goal.y > low {
            return;
        }
        (self.errand, self.rest) = (None, 0.0);
        let ways = (1..=20).flat_map(|far| (0..16).map(move |way| (far as f32 * 0.1, way as f32 * 0.3927)));
        let mut places = ways.map(|(far, way)| {
            let place = at + Quat::from_rotation_y(way) * Vec3::Z * far;
            place.with_y(soil.height(place.x, place.z) + self.build.radius)
        });
        let found = places.find(|place| place.y > low + 0.02 + self.build.radius);
        self.goal = found.unwrap_or_else(|| self.somewhere(around, None));
        self.got_to = (at, 0.0);
    }

    fn next_goal(&mut self, around: &Around, at: Vec3) {
        if self.take_way(at) {
            return;
        }
        self.got_to = (at, 0.0);
        self.route = Route::default();
        self.landing = false;
        if self.roam.lands
            && self.random.unit() < 0.7
            && let Some(place) = self.perch(around, at)
        {
            self.landing = true;
            self.goal = place;
            return;
        }
        if !self.on_foot() {
            self.goal = self.somewhere(around, Some(at));
            return;
        }
        // On foot it only sets off for where it can get, and rather for where it
        // can turn round.
        let mut narrow = None;
        for _ in 0..5 {
            self.goal = self.somewhere(around, Some(at));
            let way = self.next_turn(around, at, self.goal, self.build.radius);
            if way.is_some() && self.route.arrives {
                if self.route.roomy {
                    return;
                }
                narrow = narrow.or(Some(self.goal));
            }
        }
        if let Some(narrow) = narrow {
            (self.goal, self.route.to) = (narrow, None);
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
            if self.is_there(0.0) {
                return Some(Vec3::ZERO);
            }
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
        if !self.started {
            self.started = true;
            around.physics.body_mut(self.body).lock_translations(false, true);
        }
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
                around.physics.bumps(self.body, true);
                self.comes += 1;
                self.dead = None;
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
        let body = around.physics.body(self.body);
        let (at, speed) = (body.translation(), body.linvel());
        let place = if std::mem::take(&mut self.unplaced) {
            self.comes += 1;
            Some(self.somewhere(around, None))
        } else {
            self.freed(around, at)
        };
        if let Some(place) = place {
            let body = around.physics.body_mut(self.body);
            body.set_translation(place, true);
            body.set_linvel(Vec3::ZERO, true);
            return;
        }
        if self.limp {
            return;
        }
        self.gets_on += (speed.xz().length() - self.gets_on) * (1.0 - (-8.0 * seconds).exp());
        let level = around.pool.level(at.x, at.z);
        let under = level.map_or(-1.0, |level| level - (at.y - self.build.radius));
        self.touch_water(around, at, speed, under);
        if let Some(gone) = &mut self.dead {
            *gone += seconds;
            self.lie(around, at, speed, under, seconds);
            return;
        }
        if let Some(errand) = self.errand.filter(|errand| errand.there) {
            self.feed(around, at, errand, seconds);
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
            Kind::Flies if self.wings.is_some() => self.soar(around, at, speed, seconds),
            Kind::Swims | Kind::Flies => match self.settle(around, at, seconds) {
                Some(speed) if self.landed => (Some(speed), 1.0, 20.0),
                Some(speed) => (Some(speed), 0.0, 12.0),
                None => (Some(self.glide(around, at, level, seconds)), 0.0, 7.0),
            },
            Kind::Walks | Kind::Hops(_) => {
                let holds_on = self.climbing();
                let deep =
                    level.is_some_and(|level| self.floats(level)) && self.swims_here(around, at, under);
                let rising = matches!(self.doing, Doing::Flying(..)) && speed.y > 0.0;
                if let Some(hold) = holds_on {
                    self.climb(hold, around, at, seconds)
                } else if deep && !rising {
                    self.paddle(around, at, level.unwrap_or(at.y), seconds)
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
        let down = self.landed || self.wings.as_ref().is_some_and(|wings| wings.on_ground());
        around.physics.grip(self.body, if still && (self.on_foot() || down) { 1.2 } else { 0.0 });
        let lies = self.lies_along(around, at, seconds);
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

    /// After each step of physics: what that did to it, and what follows.
    pub fn feel(&mut self, physics: &Physics, pool: &Pool, seconds: f32) {
        let body = physics.body(self.body);
        if self.away > 0.0 || self.limp || self.dead.is_some() || !(body.is_enabled() || self.held) {
            return;
        }
        let ahead = (self.facing * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
        let ahead_before = std::mem::replace(&mut self.faced, ahead);
        let (at, speed) = (body.translation(), body.linvel());
        let radius = self.build.radius;
        let touches = self.climbing().is_some() || physics.touches_down(self.body);
        let gap = || {
            let below = physics.below(at, self.length + self.build.stands(), FIXED | LOOSE);
            below.map_or(self.length, |ground| at.y - self.foot() - ground.height)
        };
        let under = pool.level(at.x, at.z).map_or(0.0, |level| (level - at.y + radius) / (2.0 * radius));
        let leaps = matches!(self.doing, Doing::Flying(gone, time) if gone < time + 0.25);
        let facts = Facts {
            speed,
            touches,
            gap: if touches || under > 0.0 { 0.0 } else { gap() },
            depth: under.clamp(0.0, 1.0),
            up: (body.rotation() * Vec3::Y).y,
            carried: self.held,
            // What it does of its own will isn't falling.
            falls: self.on_foot() && !leaps,
            turns: ahead_before.cross(ahead).y / seconds.max(1e-4),
            push: physics.push(self.body, self.senses.speed_before()),
        };
        self.senses.feel(facts, self.length, physics.gravity(), seconds);
        self.react();
    }

    /// Does what fits to what has happened. The scene's own reactions come
    /// first, then those that all have.
    fn react(&mut self) {
        // One that lies there has to get up before it plays anything else.
        let is_up = !self.is_abed();
        let playing = self
            .roam
            .reacts
            .iter()
            .position(|reaction| is_up && reaction.animation.is_some() && reaction.answers(&self.senses));
        match playing.map(|i| (i, self.roam.reacts[i].when)) {
            Some((i, When::Happens(_) | When::Told(_))) => {
                (self.reacting, self.reacted) = (Some(i), self.reacted + 1)
            }
            Some((i, _)) => self.reacting = Some(i),
            // The clip of an event goes on to its end.
            None if is_up && self.reaction().is_some_and(|(_, once)| once.is_some()) => {}
            None => self.reacting = None,
        }
        let deeds = self.roam.reacts.iter().filter(|reaction| reaction.deed.is_some());
        let own = deeds.clone().find(|reaction| reaction.answers(&self.senses));
        // What the scene says about something takes the place of what all do.
        let usual = triggers::USUAL
            .iter()
            .filter(|usual| !deeds.clone().any(|own| own.when == usual.when))
            .find(|usual| usual.answers(&self.senses));
        // One whose legs aren't known has nothing that could give way.
        let can = self.on_foot() && !self.stance.is_empty() && !self.senses.is(State::InWater);
        match own.or(usual).and_then(|reaction| reaction.deed) {
            Some(Deed::Limp) if can => {
                self.limp = true;
                self.speed = 0.0;
                if !is_up {
                    self.wander();
                }
            }
            Some(Deed::Limp | Deed::Wake) if !is_up => self.woken = true,
            _ => {}
        }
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
        self.senses.stands_up();
        self.speed = 0.0;
        self.doing = Doing::Going;
        self.aloft = 0.0;
        self.rest = self.random.between(1.0, 2.5);
        let radius = self.build.radius;
        let body = physics.body(self.body);
        let (mut at, mut ahead) = (body.translation(), self.facing * Vec3::Z);
        if let Some((middle, turn)) = lies {
            at = middle;
            let along = turn * Vec3::Z;
            // On its nose, its back says which way it falls.
            ahead = if along.y.abs() < 0.9 { along } else { turn * Vec3::Y * -along.y.signum() };
            if let Some(ground) = physics.below(at + Vec3::Y * 0.05, 1.0, FIXED) {
                at.y = at.y.max(ground.height + radius * 1.15);
            }
        }
        self.facing = turned_to(ahead.with_y(0.0).normalize_or(Vec3::Z));
        self.lies = self.facing;
        self.goal = at;
        self.got_to = (at, 0.0);
        self.route.to = None;
        let body = physics.body_mut(self.body);
        body.set_enabled(true);
        body.set_translation(at, true);
        body.set_rotation(self.facing, true);
        body.set_linvel(Vec3::ZERO, true);
    }

    /// One moment of a flier that is held up by its own speed.
    fn soar(&mut self, around: &Around, at: Vec3, speed: Vec3, seconds: f32) -> (Option<Vec3>, f32, f32) {
        let Some(wings) = &mut self.wings else { return (None, 1.0, 0.0) };
        let before = std::mem::discriminant(&wings.clip());
        let step = wings.fly(around, &self.roam, self.build, at, speed, seconds, &mut self.random);
        let now = wings.clip();
        if crate::times::wanted()
            && before != std::mem::discriminant(&now)
            && !matches!(now, flight::Clip::Flap | flight::Clip::Glide)
        {
            eprintln!("@time {} {now:?} at {at:.1}", self.name);
        }
        self.facing = step.facing;
        self.speed = step.velocity.length();
        (Some(step.velocity), step.weight, step.quick)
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
            // Slower towards the end of a way, or it would circle that.
            let near =
                if self.errand.is_some() { (self.goal.distance(at) * 1.6).clamp(0.3, 1.0) } else { 1.0 };
            self.speed += (self.roam.speed * near - self.speed) * (1.0 - (-2.0 * seconds).exp());
        }
        let to = self.goal - at;
        if self.moving() {
            // Slow turners circle a goal they can't reach, so near is enough.
            if self.is_there(to.length()) {
                return Vec3::ZERO;
            } else if self.errand.is_some() {
                let around_it = self.errand.is_some_and(|errand| errand.at != self.goal);
                if around_it && to.length() < 0.15 || self.held_up(at, seconds) {
                    self.next_goal(around, at);
                }
            } else if !self.landing && to.length() < (self.roam.speed * 0.6).max(0.08) {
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

    /// How it gets along on foot.
    fn walker(&self, at: Vec3, goal: Vec3) -> Walker {
        let [low, high] = self.roam.within;
        let ground = at.y - self.build.radius;
        let radius = self.build.radius;
        let (up, down) = match self.kind {
            Kind::Hops(hop) => (hop.height * 0.8, hop.height * 3.0),
            // On top of something without a way down it lets itself fall.
            _ if self.lost > 2 => (radius * 0.7, 3.0),
            _ => (radius * 0.7, radius * 1.5),
        };
        let area = [low.xz().min(at.xz()).min(goal.xz()) - 0.3, high.xz().max(at.xz()).max(goal.xz()) + 0.3];
        let heights = [low.y.min(ground - 0.02), high.y.max(ground) + 0.3];
        Walker { body: self.body, build: self.build, up, down, heights, area }
    }

    /// The way its body lies: as it faces, and along the ground.
    fn lies_along(&mut self, around: &Around, at: Vec3, seconds: f32) -> Quat {
        if self.stands() && !self.stance.is_empty() {
            // Its feet know better.
            return self.lies;
        }
        self.pitch += (self.slope(around, at) - self.pitch) * (1.0 - (-8.0 * seconds).exp());
        self.facing * Quat::from_rotation_x(-self.pitch)
    }

    /// The speed of a step ahead, along the ground.
    fn stride(&self, around: &Around, at: Vec3, ahead: Vec3) -> (Option<Vec3>, f32, f32) {
        let half = self.build.half;
        let stands = around.physics.below(at, self.build.stands(), FIXED).map(|ground| ground.up);
        let is_long = self.kind == Kind::Walks && half > self.build.radius * 0.5;
        // A long one goes where its front feet go. In a dip the ground under its
        // middle still leads down, and would push its nose into the other side.
        let front = stands.filter(|_| is_long).and_then(|_| {
            let near = at + ahead * half + Vec3::Y * half;
            around.physics.below(near, half * 2.0 + self.build.radius * 2.0, FIXED).map(|ground| ground.up)
        });
        match front.filter(|up| up.y > 0.5).or(stands) {
            Some(up) if up.y > 0.5 => {
                let along = ahead.reject_from_normalized(up).normalize_or(ahead);
                (Some(along * self.speed - up * 0.2), 0.0, 20.0)
            }
            _ => (Some(ahead * self.speed), 1.0, 20.0),
        }
    }

    /// How steeply the ground rises from under its tail to under its nose, for
    /// a long body, which would stick its nose into a bank if it stayed level.
    fn slope(&self, around: &Around, at: Vec3) -> f32 {
        let half = self.build.half;
        if self.kind != Kind::Walks || self.doing != Doing::Going || half < self.build.radius * 0.5 {
            return 0.0;
        }
        let most = half * 1.1;
        let under = |to: f32| {
            let near = at + self.facing * Vec3::Z * to + Vec3::Y * most;
            around.physics.below(near, most * 2.0 + self.build.stands(), FIXED).map(|ground| ground.height)
        };
        let Some(middle) = under(0.0) else { return 0.0 };
        // A wall or a drop is nothing to stand on.
        let [nose, tail] = [half, -half]
            .map(|to| under(to).filter(|height| (height - middle).abs() < most).unwrap_or(middle));
        ((nose - tail) / (2.0 * half)).atan()
    }

    /// Where to head for now on its way to the goal, around what it can't get
    /// over. None where that way ends before it is near enough.
    fn next_turn(&mut self, around: &Around, at: Vec3, goal: Vec3, near: f32) -> Option<Vec3> {
        let moved = self.route.to.map_or(f32::INFINITY, |to| to.distance(goal));
        if moved > 0.05 + 0.25 * goal.distance(at) {
            let ground = around.physics.below(at, self.build.stands(), FIXED);
            let from = at.with_y(ground.map_or(at.y - self.build.radius, |ground| ground.height));
            let start = std::time::Instant::now();
            // Rather on foot, also if that is a little longer.
            let on_foot =
                self.can_stroll().then(|| self.on_steps(at, goal).find(around.physics, from, goal, near));
            let mut way = on_foot
                .filter(|way| way.arrives)
                .unwrap_or_else(|| self.walker(at, goal).find(around.physics, from, goal, near));
            if crate::times::wanted() {
                let long = start.elapsed().as_secs_f32() * 1000.0;
                let ends = if way.arrives { "finds" } else { "finds no" };
                eprintln!("@time {} {ends} way in {long:.2} ms", self.name);
            }
            way.points.reverse();
            self.lost = if way.arrives { 0 } else { self.lost.saturating_add(1) };
            (self.route.points, self.route.arrives, self.route.to) = (way.points, way.arrives, Some(goal));
            self.route.roomy = way.roomy;
        }
        let reach = match self.kind {
            Kind::Hops(hop) => hop.length * 0.35,
            _ => (self.build.radius * 1.2).max(0.04),
        };
        let route = &mut self.route;
        let is_at = |point: &Vec3| point.xz().distance(at.xz()) < reach;
        while route.points.len() > 1 && route.points.last().is_some_and(is_at) {
            route.points.pop();
        }
        if route.arrives && route.points.len() <= 1 {
            return Some(goal);
        }
        // Where the way ends too early, its nose is there before its middle.
        let nose = reach.max(self.build.half + self.build.radius);
        let ends = route.points.len() == 1 && route.points[0].xz().distance(at.xz()) < nose;
        route.points.last().copied().filter(|point| !ends && !is_at(point))
    }

    /// Turns a little to a side for who comes the other way or stands there.
    fn pass_others(&mut self, around: &Around, at: Vec3, to: Vec3, seconds: f32) -> Vec3 {
        self.route.look -= seconds;
        if self.route.look <= 0.0 {
            self.route.look = 0.2;
            self.route.lean = self.lean(around, at, to);
        }
        Quat::from_rotation_y(self.route.lean) * to
    }

    fn lean(&self, around: &Around, at: Vec3, to: Vec3) -> f32 {
        let way = to.normalize_or_zero();
        let far = (self.length + self.speed).min(to.length());
        let wide = self.build.radius.max(self.build.all.x);
        let Some((other, speed)) = around.physics.who_is_ahead(self.body, wide, at, way * far) else {
            return 0.0;
        };
        if speed.dot(way) > self.speed * 0.8 {
            return 0.0;
        }
        // Both turn the same way round, so they pass each other.
        let side = if way.cross(other - at).y > 0.0 { -1.0 } else { 1.0 };
        let walker = self.walker(at, at + to);
        let from = at - Vec3::Y * self.build.radius;
        let is_free = |lean: &f32| {
            let there = at + Quat::from_rotation_y(*lean) * way * far * 0.7;
            walker.straight(around.physics, from, there.xz(), there.xz(), false)
        };
        [0.6, -0.6, 1.1, -1.1].map(|lean| lean * side).into_iter().find(is_free).unwrap_or(0.0)
    }

    /// Whether it is held up for good. The first times it looks for another way.
    fn is_stuck(&mut self, at: Vec3, seconds: f32) -> bool {
        if !self.held_up(at, seconds) {
            return false;
        }
        self.senses.note(Event::Stuck, 0.0);
        self.got_to = (at, 0.0);
        self.route.to = None;
        self.route.held += 1;
        // Its nose may have got to the end already, in front of something.
        let nose = (self.build.half + self.build.radius) * 1.1;
        let ends = self.route.points.first().is_some_and(|end| end.xz().distance(at.xz()) < nose);
        ends || self.route.held > 2
    }

    /// From how far away it has got to where it is going.
    fn near_enough(&self) -> f32 {
        if let Some(errand) = &self.errand {
            return errand.near * 0.9;
        }
        match self.mind.task {
            Task::Going { room, .. } => self.stops_at(room) * 0.9,
            Task::Chasing { reach, .. } => reach * 0.9,
            _ => self.build.radius,
        }
    }

    /// How far from the middle of a thing it stops, with its head at the edge.
    fn stops_at(&self, room: f32) -> f32 {
        if room > 0.0 { room + self.length * 0.5 } else { (self.length * 0.3).max(self.build.radius) }
    }

    fn walk(&mut self, around: &Around, at: Vec3, seconds: f32) -> (Option<Vec3>, f32, f32) {
        let stay = (Some(Vec3::ZERO), 1.0, 20.0);
        self.feels_ground(around, at, seconds);
        self.gets_tired(seconds);
        if self.busy(at, seconds) {
            return stay;
        }
        if let Task::Fleeing { to, from, left } = self.mind.task {
            self.mind.task = Task::Fleeing { to, from, left: left - seconds };
        }
        if self.rest > 0.0 {
            self.rest -= seconds;
            self.speed *= (-6.0 * seconds).exp();
            if self.rest <= 0.0 {
                if matches!(self.mind.task, Task::ToBed { there: true, .. }) {
                    self.next_stage(0);
                } else if !self.wants_to_climb(around, at) {
                    self.next_goal(around, at);
                }
            }
            return stay;
        }
        let low = self.roam.within[0].y;
        let reach = self.build.radius + 0.02;
        let above = Vec3::Y * self.build.radius;
        let ground = |way: Vec3| {
            let from = at + way * reach + above;
            around.physics.below(from, 1.5, FIXED).map_or(f32::MIN, |ground| ground.height)
        };
        // Pushed down where it doesn't belong, it climbs back up first.
        let astray = ground(Vec3::ZERO) < low - 0.02;
        if astray {
            self.go_ashore(around, at);
        }
        let goal = match self.mind.task {
            Task::Going { to, .. }
            | Task::ToBed { to, .. }
            | Task::Chasing { to, .. }
            | Task::Fleeing { to, .. }
                if !astray =>
            {
                to
            }
            _ => self.goal,
        };
        let off = (goal - at).with_y(0.0).length();
        if self.is_there(off) {
            return stay;
        }
        let near = self.near_enough();
        let turn = if astray { Some(goal) } else { self.next_turn(around, at, goal, near) };
        let mut to = (turn.unwrap_or(goal) - at).with_y(0.0);
        if !astray && !matches!(self.mind.task, Task::Chasing { .. }) {
            to = self.pass_others(around, at, to, seconds);
        }
        let ahead = (self.facing * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
        let along = ahead.dot(to.normalize_or_zero());
        // It stops at the edge of where it may go, such as a shore, and turns.
        let edge = !astray && ground(ahead) < low;
        let top = self.gait().0;
        let held = turn.is_none()
            || edge && along > 0.95
            // While it turns it hardly gets on, and that is not being stuck.
            || self.is_stuck(at, seconds / (1.0 + 0.1 / self.roam.speed) * (self.speed / top).clamp(0.0, 1.0));
        if let Some(errand) = self.errand {
            if held && self.is_there(off * 0.5) {
                return stay;
            }
            if held {
                (self.errand, self.refused) = (None, Some(errand.to));
                self.next_goal(around, at);
            }
        } else if astray {
            if held {
                self.next_goal(around, at);
            }
        } else {
            let free = self.mind.task == Task::Free;
            if !self.got_there(around, at, goal, held) && held && free {
                if turn.is_none() {
                    // It looks around before it tries somewhere else.
                    self.rest = self.random.between(0.3, 1.0);
                } else {
                    self.next_goal(around, at);
                }
            }
        }
        // What runs turns sooner.
        self.turn_to(to, if top > self.roam.speed { seconds * 1.6 } else { seconds });
        if edge || matches!(self.mind.task, Task::Busy { .. }) {
            self.speed = 0.0;
        } else {
            // It slows down for a sharp turn, or it would go wide.
            let wanted = top * along.clamp(0.4, 1.0);
            self.speed += (wanted - self.speed) * (1.0 - (-3.0 * seconds).exp());
        }
        // Small feet hold on to stone and wood, so it climbs out over them.
        if astray && to.dot(ahead) > 0.0 {
            let clear = around.physics.clear_way(self.build, at, at + ahead * self.build.radius * 1.5);
            if clear < 0.9 {
                return (Some((Vec3::Y + ahead * 0.4) * self.roam.speed), 0.0, 20.0);
            }
        }
        // Its feet hold on, so a slope neither slows it nor makes it slide.
        self.stride(around, at, ahead)
    }

    /// Notices whether there is something under it.
    fn feels_ground(&mut self, around: &Around, at: Vec3, seconds: f32) {
        let stands = around.physics.below(at, self.build.stands(), FIXED | LOOSE | ANIMAL).is_some();
        self.aloft = if stands { 0.0 } else { self.aloft + seconds };
    }

    /// One moment of an animal that travels in leaps.
    fn hop(&mut self, hop: Hop, around: &mut Around, at: Vec3, seconds: f32) -> (Option<Vec3>, f32, f32) {
        let stay = (Some(Vec3::ZERO), 1.0, 20.0);
        self.feels_ground(around, at, seconds);
        let hop = if self.is_penned(at) {
            Hop { length: hop.length * 1.3, height: hop.height * 1.6, ..hop }
        } else {
            hop
        };
        let to = (self.goal - at).with_y(0.0);
        if let Some(prey) = self.prey
            && matches!(self.doing, Doing::Going | Doing::Creeping | Doing::Strolling(_))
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
                self.speed = 0.0;
                // It doesn't stay where it can't sit well.
                if self.uneasy > 0.5 {
                    self.rest = self.rest.min(0.0);
                }
                if self.rest <= 0.0 && self.wants_to_climb(around, at) {
                    return stay;
                }
                if self.rest <= 0.0 {
                    let near = hop.length * 0.6;
                    if to.length() < near || self.next_turn(around, at, self.goal, near).is_none() {
                        self.next_goal(around, at);
                    }
                    let turn = self.next_turn(around, at, self.goal, near).unwrap_or(self.goal);
                    if !self.sets_off(around, at, turn)
                        && !self.gets_ready(hop, around, at, turn - at)
                        && !self.gets_away(around, at)
                    {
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
                            let turn = self.next_turn(around, at, self.goal, hop.length * 0.6);
                            if !self.gets_ready(hop, around, at, turn.unwrap_or(self.goal) - at) {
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
                        Then::Stroll => Doing::Strolling(0.0),
                    };
                    return stay;
                };
                // Its feet hold on meanwhile, or it would slide down a slope.
                match around.physics.below(at, self.build.stands(), FIXED).map(|ground| ground.up) {
                    Some(up) if up.y > 0.5 => (Some(aside.reject_from_normalized(up) - up * 0.2), 0.0, 20.0),
                    _ => (Some(aside), 1.0, 20.0),
                }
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
                    self.route.to = None;
                    self.route.held += 1;
                    if self.route.held > 2 {
                        self.next_goal(around, at);
                    }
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
            Doing::Strolling(feel) => self.stroll(hop, around, at, feel - seconds, seconds),
            // Both are looked after elsewhere.
            Doing::Nearing | Doing::Climbing(_) => stay,
        }
    }

    /// Whether it can walk as well as leap. That needs an animation for it.
    fn can_stroll(&self) -> bool {
        self.leaps_about() && self.climbs().is_some_and(|climbs| climbs.animation.is_some())
    }

    /// What it gets over step by step, without a leap.
    fn on_steps(&self, at: Vec3, to: Vec3) -> Walker {
        let radius = self.build.radius;
        Walker { up: radius * 0.8, down: radius * 1.2, ..self.walker(at, to) }
    }

    /// Whether what leaps would have to swim at a place on the ground. It
    /// doesn't go there without a reason.
    fn is_wet(&self, around: &Around, ground: Vec3) -> bool {
        let level = if self.leaps_about() { around.pool.level(ground.x, ground.z) } else { None };
        level.is_some_and(|level| level - ground.y > self.build.radius * 1.4)
    }

    /// Whether the next bit of the way can be walked.
    fn can_step(&self, around: &Around, at: Vec3, to: Vec3) -> bool {
        let far = (to - at).with_y(0.0).clamp_length_max(self.length * 0.9);
        let from = around.physics.below(at, self.build.stands() * 1.5, FIXED);
        let Some(from) = from.map(|ground| at.with_y(ground.height)) else { return false };
        let to = (at + far).xz();
        let ends = around.physics.below((at + far).with_y(at.y + self.length), self.length * 3.0, FIXED);
        if ends.is_none_or(|ground| self.is_wet(around, (at + far).with_y(ground.height))) {
            return false;
        }
        self.on_steps(at, at + far).straight(around.physics, from, to, to, false)
    }

    /// Sets off on foot if the way allows it. It leaps only where it has to.
    fn sets_off(&mut self, around: &Around, at: Vec3, turn: Vec3) -> bool {
        if !self.can_stroll() || !self.can_step(around, at, turn) {
            return false;
        }
        self.got_to = (at, 0.0);
        self.leap_by = (turn - at).with_y(0.0);
        let ahead = self.facing * Vec3::Z;
        if ahead.angle_between(self.leap_by.normalize_or(ahead)) > 0.7 {
            self.starts_to_turn(Then::Stroll);
        } else {
            self.doing = Doing::Strolling(0.0);
        }
        true
    }

    /// Out of a place that it doesn't get out of the usual way, such as between
    /// stones: on foot to any side, and in the end up something steep. After two
    /// tries it also leaps further than usual.
    fn gets_away(&mut self, around: &Around, at: Vec3) -> bool {
        let (from, times) = self.penned;
        self.penned = if at.distance(from) > self.length { (at, 1) } else { (from, times.saturating_add(1)) };
        let first = self.random.between(0.0, std::f32::consts::TAU);
        let ways = (0..12).map(|i| Quat::from_rotation_y(first + i as f32 * 0.5236) * Vec3::Z);
        for way in ways {
            if self.sets_off(around, at, at + way * self.length) {
                let [low, high] = self.roam.within;
                self.goal = (at + way * self.length * self.random.between(1.0, 4.0)).clamp(low, high);
                return true;
            }
        }
        // In shallow water below a steep bank, that is the way out.
        let level = around.pool.level(at.x, at.z).filter(|level| *level > at.y - self.build.radius * 0.7);
        let bank = level.and_then(|level| self.way_out(around, at, level));
        self.wall = match bank {
            Some((bank, true)) => Some(bank),
            _ if self.penned.1 > 3 => self.something_steep(around, at),
            _ => None,
        };
        if self.wall.is_some() {
            self.starts_to_turn(Then::Near);
        }
        self.wall.is_some()
    }

    /// One moment of walking, for what can also leap: slowly, to where it wants
    /// to be. In front of something too high or too deep for a step it leaps.
    fn stroll(
        &mut self,
        hop: Hop,
        around: &Around,
        at: Vec3,
        feel: f32,
        seconds: f32,
    ) -> (Option<Vec3>, f32, f32) {
        let stay = (Some(Vec3::ZERO), 1.0, 20.0);
        self.doing = Doing::Strolling(feel);
        let near = hop.length * 0.6;
        let off = (self.goal - at).with_y(0.0).length();
        let turn = self.next_turn(around, at, self.goal, near).filter(|_| off > self.length * 0.5);
        let Some(turn) = turn else {
            self.sits_down(self.roam.rest.max(0.5));
            return stay;
        };
        let to = self.pass_others(around, at, (turn - at).with_y(0.0), seconds);
        let ahead = (self.facing * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
        let turned = ahead.angle_between(to.normalize_or(ahead));
        let held = self.held_up(at, seconds * 0.5);
        if feel <= 0.0 {
            self.doing = Doing::Strolling(0.25);
            if held && off < near {
                self.sits_down(self.roam.rest.max(0.5));
                return stay;
            }
            if held || !self.can_step(around, at, turn) {
                self.speed = 0.0;
                self.got_to = (at, 0.0);
                if !self.gets_ready(hop, around, at, turn - at) {
                    self.goal = self.somewhere(around, Some(at));
                    self.sits_down(1.0);
                }
                return stay;
            }
        }
        if turned > 1.0 {
            self.leap_by = to;
            self.starts_to_turn(Then::Stroll);
            return stay;
        }
        self.turn_to(to, seconds * 0.35);
        let wanted = self.climbing_speed() * (1.0 - turned * 0.6);
        self.speed += (wanted - self.speed) * (1.0 - (-5.0 * seconds).exp());
        self.stride(around, at, ahead)
    }

    /// Sits for about that long at most.
    fn sits_down(&mut self, most: f32) {
        self.doing = Doing::Going;
        self.speed = 0.0;
        self.rest = self.random.between(0.3, 1.0) * most;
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
            self.speed = 0.0;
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
        self.stride(around, at, ahead)
    }

    /// Whether it has looked for a way out of here several times already.
    fn is_penned(&self, at: Vec3) -> bool {
        self.penned.1 > 1 && self.penned.0.distance(at) <= self.length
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
            if self.is_wet(around, at.with_y(ground.height)) && !self.is_penned(from) {
                return None;
            }
            let land = at.with_y(ground.height + self.build.radius * 1.2 / ground.up.y);
            let sits = self.rests(around, land, turned_to(leap)).map(|(height, _)| height);
            // Where it can't stay sitting it still gets on from.
            let fits = || around.physics.fits(self.build, land, turned_to(leap), Some(self.body));
            let height = sits.or_else(|| (self.is_penned(from) && fits()).then_some(land.y))?;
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
    fn paddle(&mut self, around: &Around, at: Vec3, level: f32, seconds: f32) -> (Option<Vec3>, f32, f32) {
        let begins = self.doing != Doing::Paddling;
        self.doing = Doing::Paddling;
        let is_there = (self.goal - at).with_y(0.0).length() < self.build.radius * 2.0;
        if begins || is_there || self.held_up(at, seconds) {
            match self.way_out(around, at, level) {
                Some((shore, hauls)) => {
                    self.got_to = (at, 0.0);
                    self.goal = shore;
                    self.wall = hauls.then_some(shore);
                }
                None => self.next_goal(around, at),
            }
        }
        if self.wall.is_some() && self.leaps_about() && self.hauls_out(around, at) {
            return (Some(Vec3::ZERO), 0.0, 20.0);
        }
        if self.kind == Kind::Walks {
            self.go_ashore(around, at);
        }
        let to = (self.goal - at).with_y(0.0);
        self.turn_to(to, seconds * 0.5);
        let ahead = (self.facing * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
        // The body hangs in the water with the eyes above it.
        // It settles there without bobbing up and down.
        let rise = ((level - self.build.radius * 0.15 - at.y) * 3.0).clamp(-1.0, 1.0);
        let flow = around.pool.flow(at.x, at.z) * 0.7;
        let wanted = ahead * self.roam.speed * 0.8 + Vec3::new(flow.x, rise, flow.y);
        // Its hands reach for what it wants to climb.
        let wanted = if self.reaches(around, at) { wanted } else { self.keeps_off(around, at, wanted) };
        (Some(wanted.with_y(rise)), 0.0, 5.0)
    }

    /// The shore it can swim to and walk up, or a steep bank, stone or root that
    /// it can pull itself up on. Says whether it has to do that.
    fn way_out(&mut self, around: &Around, at: Vec3, level: f32) -> Option<(Vec3, bool)> {
        const STEP: f32 = 0.12;
        let [low, high] = self.roam.within;
        let leaps = self.leaps_about();
        // Sticky toes hold on to anything, other hands need an edge.
        let highest = if self.climbs().is_some() { f32::MAX } else { self.length * 0.8 };
        let first = self.random.between(0.0, std::f32::consts::TAU);
        let mut best: Option<(f32, Vec3, bool)> = None;
        let mut take = |cost: f32, shore: Vec3, hauls: bool| {
            if best.is_none_or(|(least, ..)| cost < least) {
                best = Some((cost, shore, hauls));
            }
        };
        for i in 0..16 {
            // Not always the nearest one, or they would all sit in one place.
            let more = self.random.between(0.0, 12.0);
            let way = Quat::from_rotation_y(first + i as f32 * std::f32::consts::FRAC_PI_8) * Vec3::Z;
            let mut before = f32::MAX;
            if leaps {
                let from = at.with_y(level + self.build.radius * 0.3);
                let with = if highest == f32::MAX { FIXED | WALL } else { FIXED };
                let steep = around.physics.touch(from, way, STEP * 40.0, with);
                if let Some((far, _)) =
                    steep.filter(|(_, up)| up.y.abs() < climb::STEEP && -up.dot(way) > 0.5)
                {
                    let edge = from + way * far;
                    let on = edge + way * self.build.radius;
                    let top = around.physics.below(on.with_y(level + 1.0), 1.0, FIXED);
                    let is_low = top.is_some_and(|top| top.height - level < highest.min(0.9));
                    // Rather onto something than up the glass.
                    if is_low || highest == f32::MAX {
                        take(far / STEP + more + if is_low { 6.0 } else { 40.0 }, edge, true);
                    }
                }
            }
            for step in 1..40 {
                let to = at + way * STEP * step as f32;
                if to.xz().clamp(low.xz(), high.xz()) != to.xz() {
                    break;
                }
                let Some(ground) = around.physics.below(to.with_y(level + 1.0), 4.0, FIXED) else { break };
                let is_steep = ground.height - before > STEP;
                before = ground.height;
                if ground.height < level + self.build.radius * 0.5 {
                    // A stone just under the surface is in the way too.
                    if is_steep && ground.height > level - self.build.radius * 2.0 {
                        break;
                    }
                    continue;
                }
                if !is_steep {
                    take(step as f32 + more, to + way * self.length, false);
                }
                break;
            }
        }
        best.map(|(_, shore, hauls)| (shore, hauls))
    }

    /// Its snout, hands and hips reach further than the body that physics moves,
    /// so in the water it pushes itself off what they would go into.
    fn keeps_off(&self, around: &Around, at: Vec3, mut wanted: Vec3) -> Vec3 {
        let Vec3 { x: wide, z: long, .. } = self.build.all * 1.05;
        let level = turned_to(self.facing * Vec3::Z);
        for i in 0..12 {
            let (side, ahead) = (i as f32 * std::f32::consts::FRAC_PI_6).sin_cos();
            // Behind it are the legs, stretched out after each stroke.
            let to =
                Vec2::new(side * wide, ahead * if ahead < 0.0 { long + self.leg_now() * 0.8 } else { long });
            let reach = to.length();
            let way = level * Vec3::new(to.x, 0.0, to.y) / reach;
            let Some((far, off)) = around.physics.touch(at, way, reach, FIXED | LOOSE | WALL) else {
                continue;
            };
            let off = off.with_y(0.0).normalize_or(-way);
            // As fast as it takes to be out of it within a moment.
            let out = (reach - far) * 10.0;
            wanted += off * (out - wanted.dot(off)).max(0.0);
        }
        wanted
    }

    fn moving(&self) -> bool {
        self.rest <= 0.0
    }

    /// How fast the moving animation plays, so that it keeps pace.
    fn pace(&self, seconds: f32) -> f32 {
        let Some(stride) = self.gait().1 else { return 1.0 };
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
            | Doing::Strolling(_)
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
        !matches!(self.doing, Doing::Paddling | Doing::Flying(..))
    }

    /// Whether it swims with its arms and legs.
    pub fn paddles(&self) -> bool {
        self.doing == Doing::Paddling
    }

    /// Whether its feet carry it now.
    pub fn stands(&self) -> bool {
        self.on_foot() && !self.limp && self.lies() && self.aloft < 0.15 && self.dead.is_none()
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
        // A model that comes anew finds it where it has got to.
        self.unplaced = self.on_foot() && !self.put && self.comes == 0;
    }

    /// The length of its shortest leg at the size it has now.
    fn leg_now(&self) -> f32 {
        self.leg * self.size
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
        let reach = self.leg_now() * 0.9;
        let mut found = Vec::with_capacity(self.stance.len());
        // Its back, from where every knee and foot can be reached unless there is
        // a stone in between.
        let back = at + Vec3::Y * self.build.radius;
        for &[_, foot] in &self.stance {
            let above = base + facing * foot.with_y(0.0) * self.size + Vec3::Y * reach;
            if !around.physics.sees(back, above, self.stands_on() | WALL) {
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
        if up.y < 0.6 || found.iter().any(|&(at, _)| off(at) > self.leg_now() * 0.3) {
            return None;
        }
        let lies = Quat::from_rotation_arc(Vec3::Y, up) * facing;
        let middle = base + Vec3::Y * height + up * self.build.radius * 1.12;
        let free = around.physics.fits(self.build, middle, lies, Some(self.body));
        let knees =
            self.stance.iter().map(|&[knee, _]| middle + lies * (knee * self.size - Vec3::Y * self.foot()));
        let has_room = |knee: Vec3| around.physics.sees(middle, knee, self.stands_on() | WALL);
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
        let walks =
            matches!(self.doing, Doing::Going | Doing::Nearing | Doing::Climbing(_) | Doing::Strolling(_));
        if walks && self.on_foot() { self.speed } else { 0.0 }
    }

    /// What it is up to, for the check.
    pub fn plans(&self) -> String {
        let (goal, way) = (self.goal, self.facing * Vec3::Z);
        let route = &self.route;
        format!(
            "{:?} goal {goal:.2} faces {way:.1} speed {:.2} rest {:.1} route {} arrives {} penned {} lost {}",
            self.doing,
            self.speed,
            self.rest,
            route.points.len(),
            route.arrives,
            self.penned.1,
            self.lost
        )
    }

    /// How fast it goes the way it faces, or backwards.
    pub fn goes_ahead(&self) -> f32 {
        self.gets_on * if self.speed < 0.0 { -1.0 } else { 1.0 }
    }

    /// How fast it really gets along, for the check.
    pub fn gets_on(&self) -> f32 {
        self.gets_on
    }

    /// Whether it walks, or crouches and leaps, and how often it has leapt, for
    /// the check.
    pub fn goes(&self) -> (bool, bool, u32) {
        let leaps = matches!(self.doing, Doing::Crouching(_) | Doing::Flying(..) | Doing::Landing(_));
        let walks = !leaps && self.stands() && self.speed > 0.02;
        (walks, leaps, self.leaps)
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
        let mut place = now.with_translation(at - Vec3::Y * self.foot()).with_scale(Vec3::splat(self.size));
        // Put somewhere else, it is there at once, not on its way through the ground.
        let is_moved = now.translation.distance(place.translation) > self.length;
        let quick = if is_moved { 1.0 } else { 1.0 - (-10.0 * seconds).exp() };
        if self.held || self.away > 0.0 {
            return now;
        }
        if !self.on_foot() && !self.landed && self.dead.is_none() {
            if let Some(wings) = &self.wings {
                // Down on its feet it stands on the ground, as walkers do.
                place.translation.y -= self.build.radius * wings.down();
            }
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
        let Some(gone) = self.dead else {
            place.rotation = now.rotation.slerp(wanted, quick);
            return place;
        };
        // It rolls over around its middle.
        let rolls = self.life().map_or(0.0, |life| life.rolls).to_radians() * (gone / 0.9).min(1.0);
        let middle = place.translation + up * self.foot();
        let wanted = wanted * Quat::from_rotation_z(rolls);
        place.rotation = now.rotation.slerp(wanted, quick);
        place.translation = middle - place.rotation * Vec3::Y * self.foot();
        place
    }
}

impl Clips {
    /// Without a name for moving, the first animation is played.
    pub fn new(file: Handle<Gltf>, names: [Option<String>; 9], others: Vec<Option<String>>) -> Self {
        Self { file, names, others }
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
    (mut roamers, names, places): (Query<(&mut Roamer, Option<&Legs>)>, Query<&Name>, Query<&Transform>),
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
    let [resting, swimming, creeping, striking, eating, dying, carrying, climbing] =
        others.each_ref().map(|name| if name.is_some() { find(name) } else { None });
    let resting = resting.unwrap_or(moving.clone());
    let creeping = creeping.unwrap_or(moving.clone());
    if let Ok((roamer, _)) =
        roamers.get(parents.get(ready.entity).map_or(ready.entity, |parent| parent.parent()))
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
    let eating = eating.unwrap_or(resting.clone());
    let carrying = carrying.unwrap_or(moving.clone());
    let has_death = dying.is_some();
    let dying = dying.unwrap_or(resting.clone());
    let owner = parents.get(ready.entity).map_or(ready.entity, |parent| parent.parent());
    // A model that can't lie down is fine as it is, so nothing is said about it.
    let first = roamers.get(owner).ok().and_then(|(roamer, _)| roamer.roam.bed_clip());
    let bed = first.filter(|&first| {
        let names = clips.others.iter().skip(first).flatten();
        let mut unknown = names.filter(|name| !file.named_animations.contains_key(name.as_str()));
        unknown.next().is_none()
    });
    let none_there = first.filter(|_| bed.is_none()).unwrap_or(usize::MAX);
    let others: Vec<_> = clips
        .others
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let found = if i < none_there && name.is_some() { find(name) } else { None };
            found.unwrap_or(moving.clone())
        })
        .collect();
    let long: Vec<_> =
        others.iter().map(|clip| lengths.get(clip).map_or(1.0, AnimationClip::duration)).collect();
    let all = [moving, resting, swimming, creeping, striking, eating, dying, carrying, climbing];
    let all = all.into_iter().chain(others);
    let (graph, nodes) = AnimationGraph::from_clips(all);
    let graph = graphs.add(graph);
    if let Ok((mut roamer, _)) = roamers.get_mut(owner) {
        roamer.knows_its_bed(bed.map(|first| [long[first], long[first + 2]]));
    }
    if let Ok((roamer, before)) = roamers.get(owner)
        && let Ok(&place) = places.get(ready.entity)
    {
        // It may come anew while a scene opens, and then its legs have moved it.
        let place = before.filter(|legs| legs.model() == ready.entity).map_or(place, Legs::place);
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
                    eating: nodes[5],
                    dying: has_death.then_some(nodes[6]),
                    carrying: nodes[7],
                    climbing: nodes[8],
                    now: None,
                    seconds,
                    creep_seconds,
                    climb_seconds,
                    leaps: 0,
                    reacted: 0,
                    others: nodes[9..].iter().copied().zip(long.iter().copied()).collect(),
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
        if let Some(gone) = roamer.and_then(|roamer| roamer.dead) {
            let wanted = playing.dying.unwrap_or(playing.resting);
            if playing.now != Some(wanted) || gone < 0.1 {
                playing.now = Some(wanted);
                // Played once, or stopped in the middle of what it did.
                transitions
                    .play(&mut player, wanted, Duration::from_millis(400))
                    .set_speed(if playing.dying.is_some() { 1.0 } else { 0.0 });
            }
            continue;
        }
        if let Some(gone) = roamer.and_then(Roamer::striking).filter(|_| !resting) {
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
        if let Some((roamer, wings)) = roamer.and_then(|roamer| Some((roamer, roamer.wings.as_ref()?))) {
            flap(roamer, wings, entity, &mut player, &mut transitions, &mut playing);
            continue;
        }
        if let Some((i, once)) = roamer.and_then(Roamer::reaction).filter(|_| !resting) {
            let Some(&(node, _)) = playing.others.get(i) else { continue };
            // What happens is played once, and a state as long as it lasts.
            if once.map_or(playing.now != Some(node), |times| times != playing.reacted) {
                playing.reacted = once.unwrap_or(playing.reacted);
                playing.now = Some(node);
                let clip = transitions.play(&mut player, node, Duration::from_millis(200));
                clip.set_speed(1.0).seek_to(0.0);
                if once.is_none() {
                    clip.repeat();
                }
            }
            let goes_on = || player.animation(node).is_some_and(|clip| !clip.is_finished());
            if once.is_none() || playing.now == Some(node) && goes_on() {
                continue;
            }
        }
        let other = roamer.and_then(Roamer::other_clip).and_then(|i| playing.others.get(i).copied());
        let wanted = match roamer {
            _ if resting => playing.resting,
            Some(roamer) if roamer.doing == Doing::Paddling => playing.swimming,
            Some(_) if other.is_some() => other.map_or(playing.resting, |(node, _)| node),
            Some(roamer) if roamer.doing == Doing::Creeping => playing.creeping,
            Some(roamer) if roamer.errand.is_some_and(|errand| errand.there) => playing.eating,
            Some(roamer) if roamer.carries && roamer.moving() => playing.carrying,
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
            // What it does on purpose starts at the start.
            let start = if other.is_some() { 0.0 } else { entity.to_bits() as f32 * 0.618 % 3.0 };
            let clip = transitions.play(&mut player, wanted, Duration::from_millis(300));
            clip.set_speed(1.0).seek_to(start);
            // Lying down and getting up end how the next one starts.
            if !matches!(roamer.and_then(Roamer::bed_stage), Some(0 | 2)) {
                clip.repeat();
            }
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
            } else if wanted == playing.moving || wanted == playing.carrying {
                clip.set_speed(roamer.pace(playing.seconds));
            } else if let Some((_, long)) = other
                && matches!(roamer.mind.task, Task::Chasing { .. } | Task::Fleeing { .. })
            {
                clip.set_speed(roamer.pace(long));
            }
        }
    }
}

/// The animations of a flier that is held up by its own speed: flapping,
/// gliding, its habits, and walking, standing and leaping off.
fn flap(
    roamer: &Roamer,
    wings: &Wings,
    entity: Entity,
    player: &mut AnimationPlayer,
    transitions: &mut AnimationTransitions,
    playing: &mut Playing,
) {
    let habits = roamer.roam.habits.len();
    let other = |i: usize| playing.others.get(i).copied().unwrap_or((playing.moving, 1.0));
    let clip = wings.clip();
    // Those of the ground come after the ones for chasing and fleeing.
    let (wanted, long) = match clip {
        flight::Clip::Flap => (playing.moving, playing.seconds),
        flight::Clip::Glide => (playing.resting, 1.0),
        flight::Clip::Eat(habit) => other(habit),
        flight::Clip::Walk => other(habits + 3),
        flight::Clip::Stand => other(habits + 4),
        flight::Clip::Takeoff => other(habits + 5),
    };
    if playing.now != Some(wanted) {
        playing.now = Some(wanted);
        let loops = matches!(clip, flight::Clip::Flap | flight::Clip::Glide);
        let start = if loops { entity.to_bits() as f32 * 0.618 % 3.0 } else { 0.0 };
        let active = transitions.play(player, wanted, Duration::from_millis(300));
        active.set_speed(1.0).seek_to(start);
        if clip != flight::Clip::Takeoff {
            active.repeat();
        }
    }
    if let Some(active) = player.animation_mut(wanted) {
        active.set_speed(match clip {
            flight::Clip::Walk => {
                let stride = wings.stride().unwrap_or(0.3) * roamer.length;
                (roamer.speed * long / stride.max(0.001)).clamp(0.35, 2.5)
            }
            // The whole leap, however long it was drawn.
            flight::Clip::Takeoff => (long / flight::LEAP).max(1.0),
            _ => 1.0,
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        scene::{Hill, Terrain},
        water::Basin,
    };

    /// A hill beside a pool, with a stone on its side.
    pub(crate) fn world() -> (Physics, Soil, Pool) {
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
        let basin = Basin { middle: Vec3::ZERO, size, round: false, springs: &[], pump: None, gravity: 30.0 };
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

    /// One that lives at one end of the course, and stands there.
    fn at_home(around: &mut Around) -> Roamer {
        let roam = Roam { walk: true, ..area(Vec3::new(2.6, 0.0, -1.6), Vec3::new(3.7, 1.5, 1.6)) };
        let mut animal = Roamer::new(&roam, Vec3::new(0.15, 0.12, 0.3), around, 3);
        around.physics.step(1.0 / 60.0);
        animal.rest = 0.5;
        animal
    }

    #[test]
    fn one_that_was_led_away_walks_home() {
        let (mut physics, soil, mut pool) = course();
        let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
        let mut animal = at_home(&mut around);
        let away = Vec3::new(-3.3, soil.height(-3.3, 0.5) + animal.build.radius, 0.5);
        let home = animal.roam.within.map(|corner| corner.xz());
        let from_home = |at: Vec3| at.xz().distance(at.xz().clamp(home[0], home[1]));
        animal.mind.task = Task::Fleeing { to: away, from: Vec3::ZERO, left: 90.0 };
        let (mut farthest, mut last) = (0.0f32, around.physics.body(animal.body).translation());
        let mut is_back = false;
        // What it is pushed by others or falls is not much more than it walks.
        let most = animal.top_speed() / 60.0 * 1.5 + 0.005;
        for _ in 0..60 * 150 {
            animal.act(&mut around, 1.0 / 60.0);
            around.physics.step(1.0 / 60.0);
            let at = around.physics.body(animal.body).translation();
            assert!(at.distance(last) < most, "it jumped from {last} to {at}");
            (farthest, last) = (farthest.max(from_home(at)), at);
            if farthest > 4.0 && from_home(at) == 0.0 {
                is_back = true;
                break;
            }
        }
        assert!(farthest > 4.0, "it only got {farthest} away from home");
        assert!(is_back, "it didn't come back from {farthest} away, but is at {last}");
    }

    #[test]
    fn only_what_is_really_lost_is_put_back_and_not_far() {
        let (mut physics, soil, mut pool) = course();
        physics.inside =
            Some(crate::solids::Inside { low: Vec3::new(-4.0, 0.0, -2.0), high: Vec3::new(4.0, 3.0, 2.0) });
        let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
        let mut animal = at_home(&mut around);
        let on_ground = |x: f32, z: f32| Vec3::new(x, soil.height(x, z) + 0.1, z);
        assert_eq!(animal.freed(&around, on_ground(-3.3, 0.5)), None, "far from home isn't lost");
        let under = on_ground(-3.3, 0.5) - Vec3::Y * 0.3;
        let place = animal.freed(&around, under).expect("it is in the ground");
        assert!(place.xz() == under.xz() && place.y > soil.height(-3.3, 0.5) && place.distance(under) < 0.5);
        let place = animal.freed(&around, on_ground(4.3, 0.5)).expect("it is out of the tank");
        assert!(place.x < 4.0 && place.x > 3.5 && place.z == 0.5, "it was put at {place}");
        for lost in [Vec3::NAN, Vec3::Y * -20.0] {
            let place = animal.freed(&around, lost).expect("it is lost");
            assert!(place.x > 2.5 && place.y > 0.0, "it was put at {place}");
        }
    }

    /// One that is tired already, and what it does from then on.
    fn tired(around: &mut Around, bed: Option<[f32; 2]>) -> Roamer {
        let sleep = crate::scene::Sleep { every: 30.0, seconds: 10.0, ..default() };
        let roam = Roam {
            walk: true,
            sleep: Some(sleep),
            ..area(Vec3::new(-3.8, 0.0, -1.8), Vec3::new(-0.6, 1.5, 1.8))
        };
        let mut animal = Roamer::new(&roam, Vec3::new(0.15, 0.12, 0.3), around, 3);
        around.physics.step(1.0 / 60.0);
        animal.knows_its_bed(bed);
        (animal.tired, animal.rest) = (1.0, 0.1);
        animal
    }

    /// Lets it live until it is at this stage of sleeping, or up again.
    fn until(animal: &mut Roamer, around: &mut Around, stage: Option<usize>, most: f32) -> f32 {
        for i in 0..(most * 60.0) as u32 {
            if animal.bed_stage() == stage {
                return i as f32 / 60.0;
            }
            lives(animal, around, 1.0 / 60.0, &[]);
        }
        panic!("it isn't at {stage:?} after {most} s, but at {:?}", animal.mind.task);
    }

    #[test]
    fn a_tired_one_lies_down_sleeps_and_gets_up() {
        let (mut physics, soil, mut pool) = course();
        let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
        let mut animal = tired(&mut around, Some([2.0, 1.5]));
        until(&mut animal, &mut around, Some(0), 60.0);
        assert!(animal.speed < 0.01, "it still walks while it lies down");
        let place = around.physics.body(animal.body).translation();
        let lies = until(&mut animal, &mut around, Some(1), 3.0);
        assert!((lies - 2.0).abs() < 0.1, "it lay down in {lies} s");
        let sleeps = until(&mut animal, &mut around, Some(2), 20.0);
        assert!((7.0..14.0).contains(&sleeps), "it slept {sleeps} s");
        let rises = until(&mut animal, &mut around, None, 3.0);
        assert!((rises - 1.5).abs() < 0.1, "it got up in {rises} s");
        let moved = around.physics.body(animal.body).translation().distance(place);
        assert!(moved < 0.02, "it moved {moved} in its sleep");
        assert!(animal.tired < 0.2, "it is still tired");
        lives(&mut animal, &mut around, 20.0, &[]);
        assert!(animal.tired > 0.2, "walking doesn't make it tired");
    }

    #[test]
    fn fear_wakes_it_but_first_it_gets_up() {
        let (mut physics, soil, mut pool) = course();
        let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
        let mut animal = tired(&mut around, Some([1.0, 1.0]));
        until(&mut animal, &mut around, Some(1), 60.0);
        let from = around.physics.body(animal.body).translation() + Vec3::X * 0.5;
        let mut stages = Vec::new();
        for _ in 0..90 {
            if !matches!(animal.mind.task, Task::Fleeing { .. }) {
                animal.flee_from(&around, from);
            }
            stages.push(animal.bed_stage());
            lives(&mut animal, &mut around, 1.0 / 60.0, &[]);
        }
        assert!(stages[..5].contains(&Some(2)), "it goes on sleeping");
        assert!(matches!(animal.mind.task, Task::Fleeing { .. }), "it is {:?}", animal.mind.task);
        let up = stages.iter().filter(|stage| **stage == Some(2)).count();
        assert!((55..70).contains(&up), "it got up in {up} steps");
    }

    #[test]
    fn what_cannot_lie_down_rests_on_its_feet() {
        let (mut physics, soil, mut pool) = course();
        let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
        let mut animal = tired(&mut around, None);
        let mut longest = 0.0f32;
        for _ in 0..60 * 60 {
            lives(&mut animal, &mut around, 1.0 / 60.0, &[]);
            assert!(!animal.is_abed());
            longest = longest.max(animal.rest);
        }
        assert!(longest > 9.0, "it only rested for {longest} s");
    }

    /// Flat ground with a wall across it that has one gap, and nests of eggs on
    /// both sides.
    pub(crate) fn course() -> (Physics, Soil, Pool) {
        let terrain = Terrain {
            size: [8.0, 4.0],
            round: false,
            height: 0.3,
            hills: vec![],
            streams: vec![],
            shelves: vec![],
            rough: 0.02,
            seed: 1,
        };
        let soil = Soil::new("ground", &terrain, Vec3::ZERO);
        let mut physics = Physics::new(30.0);
        physics.follow(&soil);
        let round: Vec<_> = (0..60)
            .map(|i| {
                let (up, way) = (1.0 - i as f32 / 29.5, i as f32 * 2.4);
                let wide = (1.0 - up * up).max(0.0).sqrt();
                Vec3::new(way.cos() * wide * 0.08, up * 0.11, way.sin() * wide * 0.08)
            })
            .collect();
        for nest in [Vec2::new(-2.2, 0.0), Vec2::new(-1.6, 1.0), Vec2::new(2.0, -0.2), Vec2::new(1.5, 0.9)] {
            for egg in 0..9 {
                let at = nest + Vec2::from_angle(egg as f32 * 0.8) * (if egg == 8 { 0.0 } else { 0.26 });
                let at = Vec3::new(at.x, soil.height(at.x, at.y) + 0.1, at.y);
                physics.add_lump(&round.iter().map(|&point| point + at).collect::<Vec<_>>());
            }
        }
        for (z, half) in [(-1.35, 0.65), (0.85, 1.15)] {
            let wall = Transform::from_xyz(0.0, 0.5, z);
            physics.add_box(wall, Vec3::new(0.12, 0.4, half));
        }
        for side in [Vec3::X * 4.1, Vec3::NEG_X * 4.1, Vec3::Z * 2.1, Vec3::NEG_Z * 2.1] {
            let half = if side.x != 0.0 { Vec3::new(0.1, 3.0, 2.2) } else { Vec3::new(4.2, 3.0, 0.1) };
            physics.add_box(Transform::from_translation(side), half);
        }
        physics.step(1.0 / 60.0);
        (physics, soil, Pool::default())
    }

    /// Sends one from side to side of the course. Says how many of the trips it
    /// made, how long they took together, and how long it stood pushing.
    fn send_across(roam: &Roam, size: Vec3) -> (usize, f32, f32) {
        let (mut trips, mut took, mut pushed) = (0, 0.0, 0.0);
        for trip in 0..12_u32 {
            let (mut physics, soil, mut pool) = course();
            let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
            let mut animal = Roamer::new(roam, size, &mut around, trip);
            let across = trip as f32 * 0.28 - 1.5;
            let [from, to] = [Vec2::new(-3.3, across), Vec2::new(3.3, -across)]
                .map(|at| Vec3::new(at.x, soil.height(at.x, at.y) + animal.build.radius * 1.2, at.y));
            around.physics.body_mut(animal.body).set_translation(from, true);
            (animal.goal, animal.rest, animal.got_to) = (to, 0.0, (from, 0.0));
            let mut last = from;
            for frame in 1..=60 * 90 {
                animal.act(&mut around, 1.0 / 60.0);
                around.physics.step(1.0 / 60.0);
                let at = around.physics.body(animal.body).translation();
                // It never gives up on its goal here.
                if at.xz().distance(to.xz()) < 0.45 {
                    trips += 1;
                    took += frame as f32 / 60.0;
                    break;
                }
                if animal.goal != to {
                    (animal.goal, animal.rest) = (to, animal.rest.min(0.2));
                }
                if frame % 60 == 0 {
                    let still = at.distance(last) < 0.1 * roam.speed;
                    pushed += f32::from(u8::from(still && animal.rest <= 0.0));
                    last = at;
                }
            }
        }
        (trips, took, pushed)
    }

    #[test]
    fn walkers_find_a_way_around() {
        let ends = [Vec3::new(-3.8, 0.0, -1.8), Vec3::new(3.8, 1.5, 1.8)];
        let roam = Roam { walk: true, ..area(ends[0], ends[1]) };
        let (trips, took, pushed) = send_across(&roam, Vec3::new(0.18, 0.2, 0.45));
        eprintln!("walkers: {trips} of 12 trips, {took} s, {pushed} s pushing");
        assert!(trips == 12 && pushed < 6.0, "{trips} of 12 trips, {pushed} s pushing against something");
    }

    #[test]
    fn walkers_go_where_they_can_get() {
        let (mut held, mut trips, mut lost) = (0, 0, 0);
        for seed in 0..10 {
            let (mut physics, soil, mut pool) = world();
            let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
            let roam = Roam { walk: true, ..area(Vec3::new(-2.8, 0.31, -1.3), Vec3::new(2.8, 3.0, 1.3)) };
            let mut animal = Roamer::new(&roam, Vec3::new(0.15, 0.12, 0.3), &mut around, seed);
            let (mut goal, mut before) = (animal.goal, 0);
            for _ in 0..60 * 120 {
                animal.act(&mut around, 1.0 / 60.0);
                around.physics.step(1.0 / 60.0);
                held += usize::from(animal.route.held > before);
                before = animal.route.held;
                if animal.goal != goal {
                    goal = animal.goal;
                    trips += 1;
                    lost += usize::from(!animal.route.arrives);
                }
            }
        }
        eprintln!("{trips} trips, {lost} to where it can't get, held up {held} times");
        assert!(held < 12 && lost * 10 < trips, "{trips} trips, {lost} without a way, held up {held} times");
    }

    /// Lets it live for a while, and counts how often something happened to it.
    fn lives(animal: &mut Roamer, around: &mut Around, seconds: f32, events: &[Event]) -> Vec<u32> {
        let mut found = vec![0; events.len()];
        for _ in 0..(seconds * 60.0) as u32 {
            animal.senses.forget();
            animal.act(around, 1.0 / 60.0);
            around.physics.step(1.0 / 60.0);
            animal.feel(around.physics, around.pool, 1.0 / 60.0);
            for (found, &event) in found.iter_mut().zip(events) {
                *found += u32::from(animal.senses.has(event).is_some());
            }
        }
        found
    }

    /// One that stays where it is put, on the flat ground of the course.
    fn rests_at(around: &mut Around, high: f32) -> Roamer {
        let roam = Roam { walk: true, ..area(Vec3::new(-3.8, 0.0, -1.8), Vec3::new(3.8, 1.5, 1.8)) };
        let mut animal = Roamer::new(&roam, Vec3::new(0.15, 0.12, 0.3), around, 4);
        animal.stance = vec![[Vec3::ZERO; 2]; 4];
        let place =
            |high: f32| Vec3::new(-3.0, around.soil.map_or(0.0, |soil| soil.height(-3.0, 0.0)) + high, 0.0);
        let at = place(animal.build.radius * 1.02);
        around.physics.body_mut(animal.body).set_translation(at, true);
        animal.rest = 1e6;
        lives(&mut animal, around, 1.5, &[]);
        assert!(animal.senses.is(State::Standing) && animal.senses.is(State::AtRest));
        if high > 0.0 {
            around.physics.body_mut(animal.body).set_translation(at + Vec3::Y * high, true);
        }
        animal
    }

    #[test]
    fn a_short_drop_is_a_landing_and_a_long_one_a_fall() {
        for (high, falls) in [(0.12, false), (1.2, true)] {
            let (mut physics, soil, mut pool) = course();
            let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
            let mut animal = rests_at(&mut around, high);
            let found =
                lives(&mut animal, &mut around, 2.0, &[Event::Landed, Event::Hit, Event::KnockedOver]);
            assert_eq!(animal.is_limp(), falls, "from {high}: {found:?}");
            assert_eq!(found, [u32::from(!falls), 0, 0], "from {high}");
        }
    }

    #[test]
    fn a_stone_touches_or_knocks_it_down() {
        for (speed, falls) in [(1.0, false), (9.0, true)] {
            let (mut physics, soil, mut pool) = course();
            let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
            let mut animal = rests_at(&mut around, 0.0);
            let at = around.physics.body(animal.body).translation();
            let corners: Vec<_> = (0..8)
                .map(|i| Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2 & 1) as f32) * 0.1 - 0.05)
                .collect();
            // Slow, it doesn't come far over the ground.
            let beside = at + Vec3::X * (animal.build.radius + 0.058);
            let beside = Transform::from_translation(beside);
            let stone = around.physics.add_loose(&corners, beside, 2.5).unwrap();
            around.physics.body_mut(stone).set_linvel(Vec3::X * -speed, true);
            let found = lives(&mut animal, &mut around, 1.0, &[Event::Touched, Event::Hit]);
            assert_eq!(animal.is_limp(), falls, "at {speed}: {found:?}");
            assert_eq!(found[1], u32::from(falls), "at {speed}: {found:?}");
            assert!(falls || found[0] > 0, "at {speed}: {found:?}");
        }
    }

    #[test]
    fn it_feels_the_water_come_and_go() {
        let (mut physics, soil, mut pool) = world();
        let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
        let roam = Roam { walk: true, ..area(Vec3::new(-2.8, 0.31, -1.3), Vec3::new(2.8, 3.0, 1.3)) };
        let mut animal = Roamer::new(&roam, Vec3::new(0.15, 0.12, 0.3), &mut around, 4);
        let events = [Event::IntoWater, Event::FromWater];
        lives(&mut animal, &mut around, 0.5, &events);
        let level = around.pool.level(1.5, 0.0).expect("water");
        around.physics.body_mut(animal.body).set_translation(Vec3::new(1.5, level + 0.3, 0.0), true);
        let found = lives(&mut animal, &mut around, 1.0, &events);
        assert_eq!(found, [1, 0]);
        assert!(animal.senses.is(State::InWater) && !animal.is_limp());
        // Then the water is gone from one moment to the next.
        *around.pool = Pool::default();
        assert_eq!(lives(&mut animal, &mut around, 1.0, &events), [0, 1]);
        assert!(animal.senses.is(State::OutOfWater));
    }

    #[test]
    fn those_who_meet_pass_each_other() {
        let (mut physics, soil, mut pool) = course();
        let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
        let ends = [Vec3::new(-3.8, 0.0, -1.8), Vec3::new(3.8, 1.5, 1.8)];
        let roam = Roam { walk: true, ..area(ends[0], ends[1]) };
        let goals = [Vec3::new(3.4, 0.4, 0.45), Vec3::new(0.6, 0.4, 0.45)];
        let mut animals = [0, 1].map(|i| {
            let mut animal = Roamer::new(&roam, Vec3::new(0.18, 0.2, 0.45), &mut around, i);
            around.physics.body_mut(animal.body).set_translation(goals[1 - i as usize], true);
            (animal.goal, animal.rest) = (goals[i as usize], 0.0);
            around.physics.step(1.0 / 60.0);
            animal
        });
        let mut there = [None; 2];
        for frame in 0..60 * 30 {
            for (i, animal) in animals.iter_mut().enumerate() {
                animal.act(&mut around, 1.0 / 60.0);
                let at = around.physics.body(animal.body).translation();
                if at.xz().distance(goals[i].xz()) < 0.3 {
                    there[i].get_or_insert(frame as f32 / 60.0);
                }
            }
            around.physics.step(1.0 / 60.0);
        }
        // 2.8 at a speed of 0.4 takes 7 seconds.
        assert!(there.iter().all(|time| time.is_some_and(|time| time < 14.0)), "they took {there:?}");
    }

    #[test]
    #[ignore = "only measures"]
    fn how_long_finding_a_way_takes() {
        let (mut physics, soil, mut pool) = course();
        let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
        let ends = [Vec3::new(-3.8, 0.0, -1.8), Vec3::new(3.8, 1.5, 1.8)];
        let roam = Roam { walk: true, ..area(ends[0], ends[1]) };
        for size in [Vec3::new(0.03, 0.03, 0.06), Vec3::new(0.18, 0.2, 0.45), Vec3::new(0.5, 0.6, 1.6)] {
            let animal = Roamer::new(&roam, size, &mut around, 1);
            let ground = |x: f32, z: f32| Vec3::new(x, soil.height(x, z), z);
            for (what, to) in
                [("open", ground(-2.8, 1.5)), ("round", ground(3.3, 1.2)), ("shut", ground(0.0, 1.0))]
            {
                let from = ground(-3.3, -1.2);
                let walker = animal.walker(from + Vec3::Y * animal.build.radius, to);
                let start = std::time::Instant::now();
                let ways: Vec<_> = (0..50).map(|_| walker.find(around.physics, from, to, 0.05)).collect();
                let long = start.elapsed().as_secs_f32() * 1000.0 / 50.0;
                eprintln!("{size}, {what}: {long:.2} ms, {:?} {}", ways[0].points.len(), ways[0].arrives);
            }
        }
    }

    #[test]
    fn frogs_find_a_way_around() {
        let hop = Hop { length: 0.5, height: 0.3, seconds: 0.7 };
        let ends = [Vec3::new(-3.8, 0.0, -1.8), Vec3::new(3.8, 1.5, 1.8)];
        let roam = Roam { hop: Some(hop), rest: 0.3, ..area(ends[0], ends[1]) };
        let (trips, took, _) = send_across(&roam, Vec3::new(0.2, 0.18, 0.3));
        eprintln!("frogs: {trips} of 12 trips, {took} s");
        assert!(trips == 12, "{trips} of 12 trips");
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
    fn walkers_come_out_of_the_water() {
        let (mut physics, soil, mut pool) = world();
        let low = Vec3::new(-2.8, 0.66, -1.3);
        let roam = Roam { walk: true, ..area(low, Vec3::new(2.8, 3.0, 1.3)) };
        let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
        let mut walker = Roamer::new(&roam, Vec3::new(0.15, 0.12, 0.3), &mut around, 1);
        let deepest = (0..400)
            .map(|i| Vec3::new((i % 20) as f32 * 0.25 - 2.4, 0.0, (i / 20) as f32 * 0.12 - 1.2))
            .min_by(|a, b| soil.height(a.x, a.z).total_cmp(&soil.height(b.x, b.z)))
            .unwrap();
        let start = deepest.with_y(soil.height(deepest.x, deepest.z) + 0.1);
        around.physics.body_mut(walker.body).set_translation(start, true);
        for _ in 0..60 * 40 {
            walker.act(&mut around, 1.0 / 60.0);
            around.physics.step(1.0 / 60.0);
        }
        let at = around.physics.body(walker.body).translation();
        assert!(at.y > 0.6, "it went into the water at {start} and is still there at {at}");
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
