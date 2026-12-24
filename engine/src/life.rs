//! What lives in the tank feeds itself. Plants and wood have food that comes
//! back with the light, and grow. Animals go there when they are hungry, get
//! old and die. Bodies are carried away or rot, which feeds what grows around
//! them. Two grown ones lay eggs, more often the fewer of them are left, and
//! what hatches grows up.

use std::time::Duration;

use bevy::{
    platform::collections::{HashMap, HashSet},
    prelude::*,
    time::TimeUpdateStrategy,
};
use serde_json::json;

use crate::{
    physics::{FIXED, LOOSE, Physics},
    roam::Roamer,
    scene::{Food, Life},
    shapes::Random,
    soil::Soil,
    water::Pool,
};

/// How fast life goes by. How fast anything moves has nothing to do with it.
#[derive(Resource)]
pub struct Clock {
    /// Seconds in a day of the tank, in which light brings food back.
    pub day: f32,
    /// More than 1 lets everything age, grow, rot and get hungry faster.
    pub speed: f32,
    /// Say how everyone is, once.
    pub say: bool,
}

impl Default for Clock {
    fn default() -> Self {
        Self { day: 3600.0, speed: 1.0, say: false }
    }
}

/// How long real animals live, in days, and for how many minutes they do here.
/// Between these it goes evenly, so whoever lives longer there does here.
const LIVES: [(f32, f32); 4] = [(1.0, 5.0), (15.0, 10.0), (1000.0, 20.0), (10000.0, 40.0)];

/// The minutes that a life of so many days takes here.
fn minutes(days: f32) -> f32 {
    let last = LIVES.len() - 2;
    let part = LIVES[1..].iter().position(|&(end, _)| days <= end).unwrap_or(last);
    let ((from, least), (to, most)) = (LIVES[part], LIVES[part + 1]);
    least * (most / least).powf((days / from).ln() / (to / from).ln())
}

/// How many days of its life go by in a second.
fn days_a_second(life: &Life) -> f32 {
    let Some([least, most]) = life.days else { return 0.0 };
    let days = (least + most) / 2.0;
    days / (life.minutes.unwrap_or_else(|| minutes(days)) * 60.0)
}

/// What has happened since the scene was opened.
#[derive(Resource, Default, Debug, Clone, Copy)]
pub struct Census {
    /// How long everything has lived, and how many days of the tank that is.
    pub seconds: f64,
    pub days: f32,
    pub laid: u32,
    pub born: u32,
    /// From outside, because nobody was left who could have young.
    pub came: u32,
    pub died: u32,
    /// Of those that died, how many found nothing to eat for too long.
    pub starved: u32,
    /// By a hunter, and eggs by anyone.
    pub eaten: u32,
    pub robbed: u32,
    pub meals: u32,
    /// Pieces of bodies that were carried away or eaten.
    pub pieces: u32,
    pub rotted: u32,
}

/// The kinds of which so few live that nobody hunts them, with their young.
#[derive(Resource, Default)]
pub struct Rare(pub HashSet<String>);

/// On something that has food.
#[derive(Component, Clone, Debug)]
pub struct Table {
    pub kind: String,
    /// Where it is eaten, as the thing itself has it.
    pub spots: Vec<Vec3>,
    /// Half as wide as it is, in the scene.
    pub wide: f32,
    /// From 0 to 1.
    pub left: f32,
    hours: f32,
    days: Option<f32>,
    grown: f32,
    full: Vec3,
}

/// How large a plant that just came up is, compared to a full-grown one.
const SPROUT: f32 = 0.55;

impl Table {
    pub fn new(food: &Food, spots: Vec<Vec3>, wide: f32, full: Vec3, seed: u32) -> Self {
        let mut random = Random::new(seed);
        Self {
            kind: food.kind.clone(),
            spots,
            wide,
            left: random.between(0.5, 1.0),
            hours: food.refill,
            days: food.grows,
            grown: if food.grows.is_some() { random.between(0.5, 1.0) } else { 1.0 },
            full,
        }
    }

    /// How large it is now.
    pub fn size(&self) -> Vec3 {
        if self.days.is_some() { self.full * (SPROUT + (1.0 - SPROUT) * self.grown) } else { self.full }
    }

    /// `worth` is for how many meals this one has to do.
    fn eat(&mut self, worth: f32) {
        self.left = (self.left - 0.34 * worth).max(0.0);
        if self.days.is_some() && self.kind != "nectar" {
            self.grown = (self.grown - 0.03 * worth).max(0.0);
        }
    }

    fn feed(&mut self, much: f32) {
        self.left = (self.left + much).min(1.0);
        if self.days.is_some() {
            self.grown = (self.grown + much * 0.2).min(1.0);
        }
    }
}

/// How far a life has got.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Egg,
    Young,
    Grown,
    Old,
}

/// An egg that lies somewhere, and the seconds until it hatches.
struct Egg {
    at: Vec3,
    left: f32,
    whole: f32,
}

/// Why it is on its way.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Reason {
    #[default]
    Food,
    /// To eat a body or an egg that lay there when it set off.
    Body,
    Egg,
    /// To lay its eggs, and to meet the one that does.
    Lay,
    Meet,
}

/// On an animal that has a life.
#[derive(Component)]
pub struct Living {
    /// In days.
    age: f32,
    until: f32,
    /// Seconds until it is hungry.
    appetite: f32,
    /// Seconds since it got hungry, and how long it usually takes from then
    /// until it has eaten. Its legs are no faster when life is.
    hungry: f32,
    trip: f32,
    /// Of its body, once it is dead.
    left: f32,
    /// What it still is in, before it has hatched.
    egg: Option<Egg>,
    /// Seconds until it can lay eggs again, and whether it has met another one.
    ripe: f32,
    mated: bool,
    /// How many places in a row it could not get to.
    missed: u8,
    /// The nest it is on its way to.
    into: Option<Vec3>,
    errand: Reason,
    /// Whether it was there from the start, and whether it has lived.
    first: bool,
    lived: bool,
    nest: Option<Vec3>,
    /// Where it can lay its eggs if that isn't at food, and how wide that is.
    homes: Vec<(Vec3, f32)>,
    /// Seconds that one of the land has been under water.
    wet: f32,
    /// What it found no way to, and leaves alone until it has eaten.
    shuns: Vec<Entity>,
    random: Random,
}

impl Living {
    pub fn new(life: &Life, nest: Option<Vec3>, homes: Vec<(Vec3, f32)>, seed: u32) -> Self {
        let mut random = Random::new(seed ^ 0x51fe);
        let until = life.days.map_or(f32::INFINITY, |[least, most]| random.between(least, most));
        let until = if life.dead { 0.0 } else { until };
        let age = if until.is_finite() && !life.dead { until * random.between(0.05, 0.6) } else { 1.0 };
        let appetite = life.hungry * random.unit();
        Self {
            age,
            until,
            appetite,
            hungry: 0.0,
            trip: life.meal,
            left: 1.0,
            egg: None,
            ripe: every(life) * random.unit(),
            // The first ones met others before they came here.
            mated: true,
            missed: 0,
            into: None,
            errand: Reason::Food,
            first: true,
            lived: true,
            nest,
            homes,
            wet: 0.0,
            shuns: Vec::new(),
            random,
        }
    }

    /// One that is not born yet, for whom there is room later.
    pub fn unborn(mut self) -> Self {
        (self.first, self.lived) = (false, false);
        self
    }

    /// How fast it gets hungry when life goes this fast. No faster than its
    /// legs can keep up with, or it would starve on the way to its food. So its
    /// meals are fewer then, and each does for more.
    fn appetite_for(&self, every: f32, speed: f32) -> f32 {
        let most = every / (self.trip.max(1.0) * TRIPS);
        speed.min(most.max(1.0))
    }

    /// How large it is at its age.
    pub fn size(&self, life: &Life) -> f32 {
        if self.until.is_infinite() {
            return 1.0;
        }
        life.young + (1.0 - life.young) * (self.age / (self.until * life.grown)).clamp(0.0, 1.0)
    }

    pub fn stage(&self, life: &Life) -> Stage {
        let part = if self.until.is_infinite() { 0.5 } else { self.age / self.until };
        if self.egg.is_some() {
            Stage::Egg
        } else if part < life.grown {
            Stage::Young
        } else if part < OLD {
            Stage::Grown
        } else {
            Stage::Old
        }
    }
}

/// The piece that an animal carries home.
#[derive(Component)]
pub struct Morsel;

pub struct LifePlugin;

impl Plugin for LifePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Clock>()
            .init_resource::<Census>()
            .init_resource::<Rare>()
            .add_systems(Update, (go_on, tell, show_eggs).chain().before(crate::hunt::watch));
    }
}

/// Lets a tank live for some days without drawing it, as fast as that goes, and
/// says how everyone is again and again on the way.
pub struct TrialPlugin {
    pub days: f32,
}

#[derive(Resource)]
struct Trial {
    days: f32,
    said: u32,
}

impl Plugin for TrialPlugin {
    fn build(&self, app: &mut App) {
        let step = Duration::from_secs_f32(1.0 / 30.0);
        app.insert_resource(Trial { days: self.days, said: 0 })
            .insert_resource(TimeUpdateStrategy::ManualDuration(step))
            .add_systems(Last, run_trial);
    }
}

/// How often a trial says how everyone is, on its way.
const SAYS: u32 = 40;

fn run_trial(
    mut trial: ResMut<Trial>,
    census: Res<Census>,
    mut clock: ResMut<Clock>,
    mut exit: MessageWriter<AppExit>,
) {
    if trial.said > SAYS {
        exit.write(AppExit::Success);
    } else if census.days >= trial.days * trial.said as f32 / SAYS as f32 {
        trial.said += 1;
        clock.say = true;
    }
}

/// Seconds between two looks at everyone.
const LOOKS: f32 = 0.25;
/// The time between two meals is at least so many times what one trip takes.
const TRIPS: f32 = 3.0;
/// So many seconds a hungry hunter looks for prey before it eats what is dead.
const PATIENCE: f32 = 20.0;
/// It starves after going without so many meals.
const STARVES: f32 = 8.0;
/// Hours until a body that nobody finds has rotted, if it is at least this
/// long. Of small ones nothing is left in half of that.
const ROTS: f32 = 24.0;
const LARGE: f32 = 0.6;
/// How much of a body one bite is, for an eater that is no larger.
const BITE: f32 = 0.13;
/// There are never more than so many times as many as at the start, with their
/// eggs, but without the old ones.
const CROWDED: f32 = 1.15;
/// How much sooner there are eggs if half of them or fewer are left.
const HASTE: f32 = 4.0;
/// Seconds until another one comes in from outside, less if life goes faster.
const COMES: [f32; 2] = [4.0, 12.0];
/// Seconds under water after which one that lives on land is dead.
const DROWNS: f32 = 90.0;
/// How far away a body is noticed: this, or for large ones so many times their
/// own length.
const SMELL: f32 = 2.6;
const LENGTHS: f32 = 5.0;
/// How much more often a young or an old one is caught.
const EASY: f32 = 3.0;
/// Who hunts and is so many times as long has a body to itself.
const LARGER: f32 = 1.3;
/// How many go to the same place at once, and to the same body.
const GUESTS: usize = 2;
const HELPERS: usize = 5;
/// The last part of a life, in which nobody has young any more.
const OLD: f32 = 0.8;

/// How far it is to a good place for eggs, about, if not three times its length.
const WAY: f32 = 1.0;
/// The part of its life after which it no longer needs to meet another one.
const ALONE: f32 = 0.55;

/// Something that lies there and can be eaten: a body or an egg.
struct Lying {
    entity: Entity,
    at: Vec3,
    wide: f32,
    /// Whose egg it is.
    egg: Option<String>,
}

struct Grown {
    entity: Entity,
    name: String,
    at: Vec3,
    mated: bool,
}

/// Eggs that were just laid.
struct Clutch {
    /// Who comes out of them.
    name: String,
    at: Vec3,
    long: f32,
    count: usize,
    seconds: f32,
}

/// Everyone at one moment, before anybody does anything.
#[derive(Default)]
struct Crowd {
    /// The grown kind that the young of another object belong to.
    kin: HashMap<String, String>,
    /// How many of a kind there are, with their young.
    many: HashMap<String, usize>,
    /// How many will still be there in a while: eggs, those on their way here,
    /// and everyone who isn't old.
    coming: HashMap<String, usize>,
    /// Of each object, those that live and their eggs.
    there: HashMap<String, usize>,
    /// Kinds of which nobody can have young unless another one comes.
    lonely: Vec<String>,
    /// How many there were when the scene was opened.
    wanted: HashMap<String, usize>,
    /// Animals that are not born yet.
    free: HashMap<String, Vec<Entity>>,
    grown: Vec<Grown>,
    lying: Vec<Lying>,
    guests: HashMap<Entity, usize>,
    /// Hunters on their way to something or at it, and how long they are.
    feared: Vec<(Entity, String, f32)>,
}

impl Crowd {
    fn of(animals: &Query<(Entity, &mut Roamer, &mut Living)>, physics: &Physics) -> Self {
        let mut crowd = Self::default();
        for (_, roamer, _) in animals {
            let Some(life) = roamer.life() else { continue };
            if let Some(young) = &life.eggs.hatches {
                crowd.kin.entry_ref(young.as_str()).or_insert_with(|| roamer.name.clone());
            }
            if let Some(grown) = &life.becomes {
                crowd.kin.entry_ref(roamer.name.as_str()).or_insert_with(|| grown.clone());
            }
        }
        for (entity, roamer, living) in animals {
            let family = crowd.family(&roamer.name).to_string();
            if let Some(errand) = &roamer.errand {
                *crowd.guests.entry(errand.to).or_default() += 1;
                if roamer.roam.chase.is_some() {
                    crowd.feared.push((errand.to, roamer.name.clone(), roamer.length()));
                }
            }
            *crowd.wanted.entry_ref(&*family).or_default() += usize::from(living.first);
            if roamer.is_coming() {
                *crowd.coming.entry_ref(&*family).or_default() += 1;
                *crowd.there.entry_ref(roamer.name.as_str()).or_default() += 1;
                *crowd.many.entry(family).or_default() += 1;
                continue;
            }
            if let Some(egg) = &living.egg {
                let egg = Lying { entity, at: egg.at, wide: 0.0, egg: Some(format!("{} eggs", roamer.name)) };
                crowd.lying.push(egg);
                *crowd.coming.entry_ref(&*family).or_default() += 1;
                *crowd.there.entry_ref(roamer.name.as_str()).or_default() += 1;
                continue;
            } else if roamer.is_away() {
                crowd.free.entry_ref(roamer.name.as_str()).or_default().push(entity);
                continue;
            }
            let at = physics.body(roamer.body).translation();
            if roamer.is_dead() && !roamer.is_away() {
                if living.left > 0.05 {
                    crowd.lying.push(Lying { entity, at, wide: roamer.length() * 0.5, egg: None });
                }
                continue;
            }
            let stage = roamer.life().map_or(Stage::Grown, |life| living.stage(life));
            *crowd.there.entry_ref(roamer.name.as_str()).or_default() += 1;
            *crowd.coming.entry_ref(&*family).or_default() += usize::from(stage != Stage::Old);
            *crowd.many.entry(family).or_default() += 1;
            if stage == Stage::Grown {
                let mated = living.mated;
                crowd.grown.push(Grown { entity, name: roamer.name.clone(), at, mated });
            }
        }
        let is_lonely = |name: &&String| match crowd.coming(name) {
            0 => true,
            1 if crowd.grown.iter().any(|one| one.name == **name && !one.mated) => true,
            // Only eggs are left, and those take a while.
            _ => !crowd.many.contains_key(*name),
        };
        crowd.lonely = crowd
            .wanted
            .iter()
            .filter(|(_, count)| **count > 0)
            .map(|(name, _)| name)
            .filter(is_lonely)
            .cloned()
            .collect();
        crowd
    }

    fn coming(&self, family: &str) -> usize {
        self.coming.get(family).copied().unwrap_or(0)
    }

    /// How many there were at the start. It takes two, also where a scene
    /// starts with one.
    fn wanted(&self, family: &str) -> usize {
        self.wanted.get(family).copied().unwrap_or(0).max(2)
    }

    /// Whether so few of a kind live that hunters no longer find them.
    fn is_rare(&self, name: &str) -> bool {
        let family = self.family(name);
        self.many.get(family).copied().unwrap_or(0) * 2 <= self.wanted(family)
    }

    /// How many more eggs of a kind there may be now. Not all at once, or
    /// everyone would be of one age, unless there are hardly any left.
    fn space(&self, name: &str) -> usize {
        let family = self.family(name);
        let (coming, wanted) = (self.coming(family), self.wanted(family));
        let left = ((wanted as f32 * CROWDED).ceil() as usize).saturating_sub(coming);
        if coming * 2 <= wanted { left } else { left.div_ceil(2) }
    }

    fn family<'a>(&'a self, name: &'a str) -> &'a str {
        self.kin.get(name).map_or(name, String::as_str)
    }

    /// How much sooner than usual there are eggs again: more than twice if the
    /// kind is nearly gone, and hardly ever once there are far more than at the
    /// start. They get in each other's way long before the food runs out.
    fn room(&self, name: &str) -> f32 {
        let family = self.family(name);
        let (coming, wanted) = (self.coming(family), self.wanted(family));
        if coming * 2 <= wanted {
            return HASTE;
        }
        (2.5 - 1.5 * coming as f32 / wanted as f32).clamp(0.05, 2.5)
    }

    /// How well hunters find one of these, from 0 to 1. They go after what there
    /// is plenty of, and never catch a kind of which half or fewer are left.
    fn easy_to_find(&self, name: &str) -> f32 {
        let family = self.family(name);
        if self.is_rare(name) {
            return 0.0;
        }
        let many = self.many.get(family).copied().unwrap_or(0) as f32;
        ((many - 1.0) / self.wanted(family) as f32).clamp(0.0, 1.0)
    }

    fn mate(&self, own: Entity, name: &str, at: Vec3) -> Option<&Grown> {
        let others = self.grown.iter().filter(|other| other.entity != own && other.name == name);
        others.min_by(|a, b| a.at.distance(at).total_cmp(&b.at.distance(at)))
    }
}

/// A place in shallow water with nothing over it, not farther than this from
/// `near`.
fn shallows(physics: &Physics, pool: &Pool, near: Vec3, far: f32, random: &mut Random) -> Option<Vec3> {
    (0..40).find_map(|_| {
        let way = Quat::from_rotation_y(random.between(0.0, std::f32::consts::TAU)) * Vec3::Z;
        let at = near + way * far * random.unit().sqrt();
        let (level, floor) = (pool.level(at.x, at.z)?, pool.floor_at(at.x, at.z)?);
        let is_open = physics
            .below(at.with_y(level + 0.8), 2.0, FIXED | LOOSE)
            .is_none_or(|top| top.height < level - 0.03);
        ((0.04..1.0).contains(&(level - floor)) && is_open).then(|| at.with_y(floor + 0.02))
    })
}

/// One look at everything that lives.
#[expect(clippy::too_many_arguments, reason = "each is something Bevy hands in")]
pub fn go_on(
    time: Res<Time>,
    clock: Res<Clock>,
    (mut census, mut rare): (ResMut<Census>, ResMut<Rare>),
    physics: Option<ResMut<Physics>>,
    (soil, pool): (Option<Res<Soil>>, Res<Pool>),
    mut tables: Query<(Entity, &mut Table, &mut Transform), Without<Roamer>>,
    mut animals: Query<(Entity, &mut Roamer, &mut Living)>,
    mut waited: Local<f32>,
) {
    *waited += time.delta_secs().min(0.1);
    if *waited < LOOKS || animals.is_empty() && tables.is_empty() {
        return;
    }
    let Some(mut physics) = physics else { return };
    let _timed = crate::times::rest_of("life");
    let physics = &mut *physics;
    let soil = soil.as_deref();
    let moment = std::mem::take(&mut *waited);
    let seconds = moment * clock.speed;
    let days = seconds / clock.day.max(1.0);
    census.seconds += f64::from(seconds);
    census.days += days;

    for (_, mut table, mut place) in &mut tables {
        table.left = (table.left + days * 24.0 / table.hours).min(1.0);
        if let Some(whole) = table.days {
            table.grown = (table.grown + days / whole).min(1.0);
            let size = table.size();
            // Written only when that can be seen: a tank at rest needs no pictures.
            if (size.x - place.scale.x).abs() > 0.004 * size.x {
                place.scale = size;
            }
        }
    }

    let mut crowd = Crowd::of(&animals, physics);
    rare.0.clear();
    rare.0.extend(crowd.wanted.keys().chain(crowd.kin.keys()).filter(|name| crowd.is_rare(name)).cloned());
    // What was eaten of, by one of which length, and for how many meals.
    let mut bitten: Vec<(Entity, f32, f32)> = Vec::new();
    let mut rotted: Vec<Vec3> = Vec::new();
    let mut clutches: Vec<Clutch> = Vec::new();
    // Who is asked to come where.
    let mut asked: Vec<(Entity, Vec3)> = Vec::new();
    // Who turns into something else: into what, where, how long it is and how it faces.
    let mut changes: Vec<(Entity, String, Vec3, f32, Quat)> = Vec::new();
    for (own, mut roamer, mut living) in &mut animals {
        let Some(life) = roamer.life().cloned() else { continue };
        let living = &mut *living;
        if roamer.is_away() {
            if roamer.is_coming() {
                continue;
            }
            living.hatch(&mut roamer, &life, seconds, physics, (soil, &pool), &mut census);
            continue;
        }
        living.lived = true;
        if roamer.is_dead() {
            living.left -= days * 24.0 / rots(roamer.length());
            if living.left <= 0.01 {
                rotted.push(physics.body(roamer.body).translation());
                roamer.leave(physics);
                continue;
            }
            // Nothing of it is left to be seen in the end.
            let size = living.size(&life) * living.left.sqrt();
            roamer.grow(physics, size);
            continue;
        }
        living.age += seconds * days_a_second(&life);
        let at = physics.body(roamer.body).translation();
        let is_under =
            roamer.is_of_the_land(&pool, at) && pool.level(at.x, at.z).is_some_and(|level| at.y < level);
        living.wet = if is_under { living.wet + LOOKS } else { 0.0 };
        let faster = living.appetite_for(life.hungry, clock.speed);
        // What was caught gets away, or not.
        let bite = roamer.mind.bitten.take();
        let caught = bite.is_some_and(|catches| {
            let is_easy = matches!(living.stage(&life), Stage::Young | Stage::Old);
            let is_easy = if is_easy { EASY } else { 1.0 };
            living.random.unit() < catches * is_easy * crowd.easy_to_find(&roamer.name)
        });
        if caught && roamer.can_die() {
            census.eaten += 1;
            living.left = 1.0;
            living.errand = Reason::Food;
            roamer.die(physics);
            continue;
        }
        if bite.is_some() && roamer.flies() {
            // Up and away from what jumped at it.
            let side = Quat::from_rotation_y(living.random.between(0.0, std::f32::consts::TAU)) * Vec3::Z;
            let speed = roamer.roam.speed;
            roamer.dash((side * 0.5 + Vec3::Y) * speed, 0.35);
        }
        let starves = !life.eats.is_empty() && living.hungry * faster > STARVES * life.hungry.max(15.0);
        if (living.age > living.until || living.wet > DROWNS || starves) && roamer.can_die() {
            if let Some(other) = life.becomes.as_ref().filter(|_| !starves && living.wet <= DROWNS) {
                changes.push((own, other.clone(), at, roamer.length(), roamer.facing));
                continue;
            }
            census.died += 1;
            census.starved += u32::from(starves && living.age <= living.until);
            living.left = 1.0;
            living.errand = Reason::Food;
            roamer.die(physics);
            continue;
        }
        roamer.grow(physics, living.size(&life));
        if let Some(every) = roamer.hunt().map(|hunt| hunt.hungry) {
            // It gets hungry by itself as well, as fast as it moves.
            roamer.get_hungry(moment * (living.appetite_for(every, clock.speed) - 1.0));
        }

        let more = crowd.room(&roamer.name).max(1.0);
        if let Some(place) = roamer.done.take() {
            match std::mem::take(&mut living.errand) {
                Reason::Lay => {
                    living.missed = 0;
                    if living.mated {
                        // It stands beside its nest, and they go into it.
                        let foot = living.into.take().unwrap_or(at - Vec3::Y * roamer.sits());
                        clutches.push(living.lay(&roamer, &life, foot, more));
                    } else {
                        living.ripe = living.random.between(2.0, 6.0) * clock.speed;
                    }
                }
                Reason::Meet => {}
                Reason::Body | Reason::Food if place == own => {
                    // Home, where all of them eat it.
                    roamer.carries = false;
                    living.appetite = 1.0;
                }
                why @ (Reason::Body | Reason::Egg)
                    if !crowd
                        .lying
                        .iter()
                        .any(|one| one.entity == place && one.egg.is_some() == (why == Reason::Egg)) =>
                {
                    // Somebody else was faster.
                    living.appetite = 0.0;
                }
                Reason::Food | Reason::Body | Reason::Egg => {
                    census.meals += 1;
                    living.shuns.clear();
                    living.appetite = life.hungry * living.random.between(0.7, 1.3);
                    living.trip += (std::mem::take(&mut living.hungry) - living.trip) * 0.3;
                    if let Ok((_, mut table, _)) = tables.get_mut(place) {
                        table.eat(clock.speed / faster);
                    } else {
                        let worth = clock.speed / faster;
                        bitten.push((place, roamer.length(), worth));
                        if let Some(nest) = living.nest {
                            roamer.carries = true;
                            let near = roamer.length();
                            roamer.go_to(physics, own, nest, near, 0.6);
                            continue;
                        }
                    }
                }
            }
        }
        if roamer.errand.is_none() {
            if roamer.carries {
                // It could not get home, so it eats that here.
                roamer.carries = false;
            }
            if std::mem::take(&mut living.errand) == Reason::Lay {
                // It could not get there.
                living.ripe = living.random.between(3.0, 8.0) * clock.speed;
                living.missed += 1;
                let is_fit = roamer.can_eat_at(soil, &pool, at);
                if living.missed > 3 && living.mated && !roamer.flies() && is_fit {
                    // Then this place has to do.
                    living.missed = 0;
                    clutches.push(living.lay(&roamer, &life, at, more));
                }
            }
        }
        if let Some(place) = roamer.refused.take() {
            living.shuns.push(place);
            living.appetite = living.appetite.max(living.random.between(1.0, 4.0));
        }
        living.appetite -= moment * faster;
        // Hunters see to that themselves, and some don't eat at all.
        let is_full = living.appetite > 0.0 || life.eats.is_empty();
        living.hungry = if is_full { 0.0 } else { living.hungry + moment };
        let stage = living.stage(&life);
        // It hunts because it is hungry, and has found nothing that lies there.
        if !life.eats.is_empty() && (is_full || roamer.errand.is_some() || stage == Stage::Young) {
            roamer.mind.hungry = roamer.mind.hungry.max(2.0);
        }

        // Young ones, as long as it is well.
        // Old ones only have some if hardly anyone is left.
        if (stage == Stage::Grown || stage == Stage::Old && more > 1.2) && life.born.is_some() {
            // One that has been alone for so long has young all the same, as
            // snails do. Otherwise a kind would end with one missed meeting.
            living.mated |= living.age > living.until * ALONE;
            // Wherever two of them meet. Once is enough: what she got from him
            // lasts her whole life.
            let near = (roamer.length() * 4.0).max(0.8);
            living.mated |= !is_hopper(&roamer)
                && crowd.mate(own, &roamer.name, at).is_some_and(|mate| mate.at.distance(at) < near);
            // Not in the pond or up on a rock, where the young could not live.
            let is_fit = roamer.can_eat_at(soil, &pool, at);
            living.ripe -= seconds * crowd.room(&roamer.name);
            let young = life.eggs.hatches.as_ref().unwrap_or(&roamer.name);
            let is_well = living.hungry * faster < life.hungry * 2.0;
            let most = life.most.unwrap_or(usize::MAX);
            let has_room = crowd.free.get(young.as_str()).is_some_and(|free| !free.is_empty())
                && crowd.space(&roamer.name) > 0
                && crowd.there.get(young.as_str()).copied().unwrap_or(0) < most;
            if living.ripe <= 0.0 && is_well && has_room {
                let mate = crowd.mate(own, &roamer.name, at).map(|mate| (mate.entity, mate.at));
                // At high speed its life is over before it gets anywhere.
                let trip = 4.0 + WAY.max(roamer.length() * 3.0) / roamer.roam.speed.max(0.01);
                let is_late = trip * clock.speed > lasts(&life) * 0.15;
                living.mated |= is_late && mate.is_some();
                let is_late = is_late && living.mated && !is_hopper(&roamer);
                if is_late && !is_fit {
                    living.ripe = clock.speed;
                } else if is_late {
                    clutches.push(living.lay(&roamer, &life, at, more));
                } else if roamer.is_free() && (living.mated || mate.is_some()) {
                    let spot = living.place_for_eggs(&roamer, &life, at, physics, (soil, &pool), &tables);
                    if let Some((spot, wide)) = spot {
                        let near = roamer.length() * 0.5 + if roamer.walks() { wide.min(0.3) } else { 0.0 };
                        living.into = living.homes.iter().map(|home| home.0).find(|home| *home == spot);
                        let spot = spot + Vec3::Y * roamer.sits();
                        roamer.go_to(physics, own, spot, near, 5.0);
                        living.errand = Reason::Lay;
                        if let Some((mate, _)) = mate.filter(|_| !living.mated) {
                            asked.push((mate, spot));
                        }
                        continue;
                    }
                    living.ripe = 5.0 * clock.speed;
                    if living.mated && !roamer.flies() && is_fit {
                        clutches.push(living.lay(&roamer, &life, at, more));
                    }
                } else if is_hopper(&roamer) {
                    // Nobody can send it anywhere yet, so it waits until it
                    // sits by the water with another one not far away.
                    let far = roamer.length() * 3.0;
                    living.mated |= mate.is_some_and(|(_, mate)| mate.distance(at) < far * 3.0);
                    let spot = shallows(physics, &pool, at, far, &mut living.random).filter(|_| living.mated);
                    living.ripe = if let Some(spot) = spot {
                        clutches.push(living.lay(&roamer, &life, spot, more));
                        living.ripe
                    } else {
                        clock.speed
                    };
                }
            }
        }
        if living.appetite > 0.0 || !roamer.is_free() {
            continue;
        }

        // A hunter looks for something alive first, unless what it caught lies
        // right in front of it.
        let is_hunting = roamer.roam.chase.is_some() && living.hungry < PATIENCE;
        let nose = if is_hunting { roamer.length() * 2.0 } else { f32::INFINITY };

        let stay = life.meal * living.random.between(0.7, 1.3);
        let guests = &mut crowd.guests;
        let lying = crowd
            .lying
            .iter()
            .filter(|one| life.eats.iter().any(|kind| kind == one.egg.as_deref().unwrap_or("bodies")))
            .filter(|one| !living.shuns.contains(&one.entity))
            .filter(|one| {
                let most = if one.egg.is_some() { 1 } else { HELPERS };
                guests.get(&one.entity).copied().unwrap_or(0) < most
            })
            .filter(|one| {
                // The small ones wait until the large one has had enough.
                let (own, name) = (roamer.length(), &roamer.name);
                let is_feared = |(body, who, long): &(Entity, String, f32)| {
                    *body == one.entity && who != name && *long > own * LARGER
                };
                !crowd.feared.iter().any(is_feared)
            })
            .filter(|one| {
                one.at.distance(at) < SMELL.max(roamer.length() * LENGTHS).min(nose)
                    && roamer.can_eat_at(soil, &pool, one.at)
            })
            .min_by(|a, b| a.at.distance(at).total_cmp(&b.at.distance(at)));
        if let Some(body) = lying {
            *guests.entry(body.entity).or_default() += 1;
            let near = roamer.length() * 0.5 + body.wide * 0.8;
            roamer.go_to(physics, body.entity, body.at, near, stay);
            living.errand = if body.egg.is_some() { Reason::Egg } else { Reason::Body };
            continue;
        }
        if is_hunting {
            continue;
        }
        let mut best: Option<(f32, Entity, Vec3, f32)> = None;
        for (entity, table, place) in &tables {
            if table.left < 0.3
                || living.shuns.contains(&entity)
                || !life.eats.contains(&table.kind)
                || guests.get(&entity).copied().unwrap_or(0) >= GUESTS
            {
                continue;
            }
            // Walkers eat what they reach from the ground.
            let spot = if roamer.walks() || table.spots.is_empty() {
                place.translation
            } else {
                let which = (living.random.unit() * table.spots.len() as f32) as usize;
                place.transform_point(table.spots[which.min(table.spots.len() - 1)])
            };
            let far = spot.distance(at) * living.random.between(0.6, 1.6);
            if best.is_none_or(|best| far < best.0) && roamer.can_eat_at(soil, &pool, spot) {
                best = Some((far, entity, spot, table.wide));
            }
        }
        let Some((_, entity, spot, wide)) = best else {
            living.appetite = living.appetite.max(-1.0);
            living.shuns.clear();
            continue;
        };
        let spot = spot + Vec3::Y * roamer.sits();
        if roamer.flies() && !roamer.can_land(physics, spot) {
            continue;
        }
        *guests.entry(entity).or_default() += 1;
        // Tiny ones are content with being at the plant.
        let near = (roamer.length() * 0.5).max(0.07) + if roamer.walks() { wide.min(0.3) } else { 0.0 };
        roamer.go_to(physics, entity, spot, near, stay);
    }

    for (mate, spot) in asked {
        let Ok((own, mut roamer, mut living)) = animals.get_mut(mate) else { continue };
        if roamer.is_free() {
            let side = Quat::from_rotation_y(living.random.between(0.0, std::f32::consts::TAU)) * Vec3::Z;
            let spot = spot + side * roamer.length() + Vec3::Y * roamer.sits();
            let near = roamer.length();
            roamer.go_to(physics, own, spot, near, 5.0);
            living.errand = Reason::Meet;
        }
    }
    for clutch in clutches {
        let space = crowd.space(&clutch.name);
        let Some(free) = crowd.free.get_mut(clutch.name.as_str()) else { continue };
        let under =
            |at: Vec3| physics.below(at + Vec3::Y * 0.15, 6.0, FIXED | LOOSE).map(|ground| ground.height);
        let Some(floor) = under(clutch.at) else { continue };
        let count = clutch.count.min(space).min(free.len());
        let family = crowd.kin.get(&clutch.name).unwrap_or(&clutch.name);
        *crowd.coming.entry_ref(family.as_str()).or_default() += count;
        for i in 0..count {
            let Some((_, _, mut living)) = free.pop().and_then(|one| animals.get_mut(one).ok()) else {
                break;
            };
            // Side by side in a spiral, on whatever is under them.
            let turn = Quat::from_rotation_y(i as f32 * 2.4) * Vec3::Z;
            let aside = turn * clutch.long * 1.1 * (i as f32).sqrt();
            // Closer together where they would roll off an edge, or lie on
            // something else.
            let lies = |part: f32| {
                let at = clutch.at + aside * part;
                under(at).filter(|height| (height - floor).abs() < 0.08).map(|height| at.with_y(height))
            };
            let at = [1.0, 0.7, 0.45].into_iter().find_map(lies).unwrap_or(clutch.at.with_y(floor));
            let whole = clutch.seconds * living.random.between(0.9, 1.1);
            living.egg = Some(Egg { at, left: whole, whole });
            census.laid += 1;
        }
    }
    // Nobody is left who could have young, so another one comes from outside.
    for name in std::mem::take(&mut crowd.lonely) {
        let Some(new) = crowd.free.get_mut(name.as_str()).and_then(Vec::pop) else { continue };
        let Ok((_, mut roamer, mut living)) = animals.get_mut(new) else { continue };
        let Some(life) = roamer.life().filter(|life| life.born.is_some()).cloned() else { continue };
        living.start(&life);
        living.age = living.until * life.grown.clamp(0.0, OLD * 0.5);
        let seconds = (living.random.between(COMES[0], COMES[1]) / clock.speed.max(1.0)).max(0.5);
        roamer.come_later(physics, seconds, living.size(&life));
        census.came += 1;
    }
    for (own, name, at, long, facing) in changes {
        let Some(new) = crowd.free.get_mut(name.as_str()).and_then(Vec::pop) else { continue };
        let Ok([mut old, mut new]) = animals.get_many_mut([own, new]) else { continue };
        let Some(life) = new.1.life().cloned() else { continue };
        new.1.grow(physics, 1.0);
        let size = (long / new.1.length()).min(1.0);
        new.1.grow(physics, size);
        // Its feet stay where they were, though its body is another one.
        let stands = at + Vec3::Y * (new.1.sits() * 1.05 - old.1.sits());
        old.1.leave(physics);
        // Until physics has moved on, the old body still takes up the room.
        physics.step(crate::world::animals::MOMENT);
        new.1.facing = facing;
        if new.1.come(physics, stands, size) {
            new.2.start(&life);
            (new.2.lived, old.2.lived) = (true, false);
            new.2.age = new.2.age_of(size, &life);
        } else {
            // No room for the new one just now, so it stays as it is.
            old.1.come(physics, at, old.2.size(&life));
        }
    }
    for (body, eater, worth) in bitten {
        if let Ok((_, roamer, mut living)) = animals.get_mut(body) {
            if living.egg.take().is_some() {
                census.robbed += 1;
            } else {
                living.left -= bite(eater, roamer.length()) * worth;
                census.pieces += 1;
            }
        }
    }
    // What rots makes the plants around it grow.
    for at in rotted {
        census.rotted += 1;
        for (_, mut table, place) in &mut tables {
            let near = 1.0 - place.translation.distance(at) / 1.5;
            if near > 0.0 {
                table.feed(near * 0.5);
            }
        }
    }
}

impl Living {
    /// The first day of a new life.
    fn start(&mut self, life: &Life) {
        let random = &mut self.random;
        self.until = life.days.map_or(f32::INFINITY, |[least, most]| random.between(least, most));
        self.appetite = life.hungry * random.between(0.2, 0.8);
        self.ripe = every(life) * random.between(0.1, 0.6);
        (self.age, self.left, self.wet, self.hungry, self.mated) = (0.0, 1.0, 0.0, 0.0, false);
        (self.egg, self.errand, self.missed) = (None, Reason::Food, 0);
        self.shuns.clear();
    }

    /// The age at which one is this large.
    fn age_of(&self, size: f32, life: &Life) -> f32 {
        if self.until.is_infinite() || life.young >= 1.0 {
            return 0.0;
        }
        let part = ((size - life.young) / (1.0 - life.young)).clamp(0.0, 1.0);
        part * life.grown * self.until
    }

    /// Lets time go by for an egg, and lets the young one out of it.
    fn hatch(
        &mut self,
        roamer: &mut Roamer,
        life: &Life,
        seconds: f32,
        physics: &mut Physics,
        (soil, pool): (Option<&Soil>, &Pool),
        census: &mut Census,
    ) {
        let Some(egg) = &mut self.egg else {
            if self.lived {
                // It was alive a moment ago, and no body is left.
                self.lived = false;
                census.eaten += u32::from(!roamer.is_dead());
            }
            return;
        };
        egg.left -= seconds;
        if egg.left > 0.0 {
            return;
        }
        // Somebody may be sitting on it. Then it comes out beside it, later.
        // The nest may be in the way as well, so it looks farther and farther out.
        let beside = (-egg.left / seconds.max(0.01) * 0.01 - 0.01).clamp(0.0, roamer.length().max(1.5));
        let side = Quat::from_rotation_y(self.random.between(0.0, std::f32::consts::TAU)) * Vec3::Z;
        let mut at = egg.at + side * beside;
        if beside > 0.0 {
            let ground = physics.below(at + Vec3::Y * 0.3, 1.0, FIXED | LOOSE);
            at = ground.map_or(at, |ground| at.with_y(ground.height));
        }
        // Not by the size it has now: the one before it shrank while it rotted.
        roamer.grow(physics, life.young);
        at.y += roamer.sits() * 1.2 + if roamer.flies() { beside } else { 0.0 };
        // What flies has crept up to the surface by then.
        if let Some(level) = pool.level(at.x, at.z).filter(|level| roamer.flies() && at.y < *level) {
            at.y = level + roamer.sits() * 1.2 + beside;
        }
        let is_wet = roamer.swims() == pool.level(at.x, at.z).is_some_and(|level| at.y < level);
        if (roamer.swims() && !is_wet) || (roamer.walks() && !roamer.can_eat_at(soil, pool, at)) {
            return;
        }
        if roamer.come(physics, at, life.young) {
            self.start(life);
            self.lived = true;
            census.born += 1;
        }
    }

    /// Where it could lay its eggs now, and how wide what is there is.
    fn place_for_eggs(
        &mut self,
        roamer: &Roamer,
        life: &Life,
        at: Vec3,
        physics: &Physics,
        (soil, pool): (Option<&Soil>, &Pool),
        tables: &Query<(Entity, &mut Table, &mut Transform), Without<Roamer>>,
    ) -> Option<(Vec3, f32)> {
        let born = life.born.as_ref()?;
        if born == "water" {
            let spot = shallows(physics, pool, at, 2.5, &mut self.random)?;
            return roamer.can_eat_at(soil, pool, spot).then_some((spot, 0.0));
        }
        let random = &mut self.random;
        let foods = tables.iter().filter(|(_, table, _)| table.kind == *born).map(|(_, table, place)| {
            let spot = (random.unit() * table.spots.len() as f32) as usize;
            let spot = table.spots.get(spot).filter(|_| roamer.flies());
            (spot.map_or(place.translation, |&spot| place.transform_point(spot)), table.wide)
        });
        // Who comes from above sits down on top of it.
        let on_top = |(spot, wide): (Vec3, f32)| {
            let top = physics.below(spot + Vec3::Y, 1.5, FIXED).filter(|_| roamer.flies());
            (0.0, (top.map_or(spot, |top| spot.with_y(top.height.max(spot.y))), wide))
        };
        let mut places: Vec<_> = foods.chain(self.homes.iter().copied()).map(on_top).collect();
        // Not always the nearest, but seldom one at the other end of the tank.
        for (far, (spot, _)) in &mut places {
            *far = spot.distance(at) * self.random.between(0.4, 1.6);
        }
        places.sort_by(|a, b| a.0.total_cmp(&b.0));
        let sits = Vec3::Y * roamer.sits();
        let is_good = |spot: Vec3| {
            roamer.can_eat_at(soil, pool, spot) && (!roamer.flies() || roamer.can_land(physics, spot + sits))
        };
        places.into_iter().map(|(_, place)| place).find(|(spot, _)| is_good(*spot))
    }

    /// Its eggs, at the place it came to. `more` of them if few are left.
    fn lay(&mut self, roamer: &Roamer, life: &Life, at: Vec3, more: f32) -> Clutch {
        // Who was busy or went a long way has more of them at once.
        let every = every(life);
        let late = 1.0 + (-self.ripe / every).clamp(0.0, 3.0);
        self.ripe = every * self.random.between(0.8, 1.2);
        Clutch {
            name: life.eggs.hatches.clone().unwrap_or_else(|| roamer.name.clone()),
            at,
            long: egg_size(life) * roamer.length(),
            count: (life.eggs.count as f32 * late * more).round() as usize,
            seconds: hatching(life),
        }
    }
}

/// Hours until nothing is left of a body of this length, if nobody eats it.
fn rots(length: f32) -> f32 {
    ROTS * (length / LARGE).clamp(0.5, 1.0)
}

/// The part of a body that is gone with one bite. An ant takes a small fly away
/// in a few pieces.
fn bite(eater: f32, body: f32) -> f32 {
    BITE * (eater / body.max(0.001)).powi(2).clamp(1.0, 8.0)
}

fn is_hopper(roamer: &Roamer) -> bool {
    !roamer.walks() && !roamer.swims() && !roamer.flies()
}

/// How many seconds one of middling age lives.
fn lasts(life: &Life) -> f32 {
    let days = life.days.map_or(1000.0, |[least, most]| (least + most) / 2.0);
    life.minutes.unwrap_or_else(|| minutes(days)) * 60.0
}

/// The part of a life that so many days are.
fn part_of(days: f32, life: &Life) -> f32 {
    days / life.days.map_or(1000.0, |[least, most]| (least + most) / 2.0)
}

/// Seconds between two times that it lays eggs.
fn every(life: &Life) -> f32 {
    lasts(life) * life.eggs.every.map_or(0.2, |days| part_of(days, life).clamp(0.04, 1.0))
}

/// Seconds until an egg hatches. Short times are stretched, or the eggs of what
/// lives for years would be gone before anyone sees them.
fn hatching(life: &Life) -> f32 {
    lasts(life) * life.eggs.days.map_or(0.1, |days| (part_of(days, life).sqrt() * 0.7).clamp(0.03, 0.6))
}

/// How long an egg is, compared to a full-grown animal.
pub fn egg_size(life: &Life) -> f32 {
    life.eggs.size.unwrap_or(life.young * 0.6)
}

/// What is seen of an egg, on its own in the scene.
#[derive(Component)]
pub struct Pod {
    /// The animal that comes out of it.
    pub of: Entity,
    pub size: Vec3,
    /// From 0 to 1, while it is laid and while it is left.
    pub there: f32,
}

/// Seconds in which an egg is laid, or an empty one falls apart.
const LAYS: f32 = 1.5;

/// Shows the eggs that lie somewhere.
fn show_eggs(
    time: Res<Time>,
    animals: Query<&Living>,
    mut pods: Query<(&mut Pod, &mut Transform, &mut Visibility)>,
) {
    let step = time.delta_secs() / LAYS;
    for (mut pod, mut place, mut shown) in &mut pods {
        let egg = animals.get(pod.of).ok().and_then(|living| living.egg.as_ref());
        shown.set_if_neq(if egg.is_some() || pod.there > 0.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if egg.is_none() && pod.there == 0.0 {
            continue;
        }
        let there = (pod.there + if egg.is_some() { step } else { -step }).clamp(0.0, 1.0);
        let grows = there != pod.there;
        pod.bypass_change_detection().there = there;
        let mut wanted = *place;
        let scale = pod.size * there.max(1e-3);
        if let Some(egg) = egg {
            // It swells a little until it hatches.
            wanted.scale = scale * (0.8 + 0.2 * (1.0 - egg.left / egg.whole).clamp(0.0, 1.0));
            wanted.rotation = Quat::from_rotation_y((egg.at.x * 91.0 + egg.at.z * 57.0) % 6.3);
            wanted.translation = egg.at;
        } else {
            wanted.translation.y -= wanted.scale.y * 0.45;
            wanted.scale = scale;
        }
        wanted.translation.y += wanted.scale.y * 0.45;
        // Written only when that can be seen.
        if grows || (wanted.scale.x - place.scale.x).abs() > 0.004 * pod.size.x {
            *place = wanted;
        }
    }
}

fn short(number: f32) -> f64 {
    (f64::from(number) * 100.0).round() / 100.0
}

/// Shows what is carried, and says how everyone is when that was asked.
fn tell(
    mut clock: ResMut<Clock>,
    census: Res<Census>,
    animals: Query<(&Roamer, &Living, &Transform)>,
    tables: Query<&Table>,
    mut morsels: Query<(&ChildOf, &mut Visibility), With<Morsel>>,
    mut fewest: Local<(f32, HashMap<String, u32>)>,
) {
    if census.days < fewest.0 {
        fewest.1.clear();
    }
    if census.days != fewest.0 {
        fewest.0 = census.days;
        let mut now: HashMap<&str, u32> = HashMap::new();
        for (roamer, ..) in &animals {
            let Some(life) = roamer.life().filter(|life| !life.dead) else { continue };
            // Eggs don't count: a kind of which only eggs are left is gone if
            // they never hatch.
            let is_there = !roamer.is_away() && !roamer.is_dead();
            // The young belong to the kind that they become.
            let kind = life.becomes.as_ref().unwrap_or(&roamer.name);
            *now.entry(kind).or_default() += u32::from(is_there);
        }
        for (name, count) in now {
            let least = fewest.1.entry_ref(name).or_insert(count);
            *least = count.min(*least);
        }
    }
    for (above, mut shown) in &mut morsels {
        let carries = animals.get(above.parent()).is_ok_and(|(roamer, ..)| roamer.carries);
        shown.set_if_neq(if carries { Visibility::Inherited } else { Visibility::Hidden });
    }
    if !std::mem::take(&mut clock.bypass_change_detection().say) {
        return;
    }
    let mut kinds: std::collections::BTreeMap<&str, [u32; 6]> = default();
    let (mut bodies, mut eggs) = (Vec::new(), Vec::new());
    for (roamer, living, place) in &animals {
        if let Some(egg) = &living.egg {
            let at = egg.at.to_array().map(short);
            eggs.push(json!({ "name": roamer.name, "at": at, "seconds": egg.left.round() }));
        }
        let is_there = !roamer.is_away();
        if roamer.is_dead() && is_there {
            let at = place.translation.to_array().map(short);
            bodies.push(json!({ "name": roamer.name, "at": at, "left": short(living.left) }));
        }
        if roamer.life().is_some_and(|life| life.dead) {
            continue;
        }
        let count = kinds.entry(&roamer.name).or_default();
        let stage = roamer.life().map_or(Stage::Grown, |life| living.stage(life));
        count[match stage {
            Stage::Egg => 0,
            _ if !is_there => 5,
            _ if roamer.is_dead() => 4,
            Stage::Young => 1,
            Stage::Grown => 2,
            Stage::Old => 3,
        }] += 1;
    }
    let mut food: std::collections::BTreeMap<&str, Vec<f32>> = default();
    for table in &tables {
        food.entry(&table.kind).or_default().push(table.left);
    }
    let animals: serde_json::Map<_, _> = kinds
        .into_iter()
        .map(|(name, [egg, young, grown, old, dead, unborn])| {
            (
                name.to_string(),
                json!({ "egg": egg, "young": young, "grown": grown, "old": old, "dead": dead, "unborn": unborn,
                "fewest": fewest.1.get(name) }),
            )
        })
        .collect();
    let food: serde_json::Map<_, _> = food
        .into_iter()
        .map(|(kind, left)| {
            let mean = left.iter().sum::<f32>() / left.len() as f32;
            (kind.to_string(), json!({ "places": left.len(), "left": short(mean) }))
        })
        .collect();
    let about = json!({
        "seconds": census.seconds.round(), "days": short(census.days), "laid": census.laid, "born": census.born, "came": census.came, "died": census.died,
        "starved": census.starved, "robbed": census.robbed,
        "eaten": census.eaten, "meals": census.meals, "pieces": census.pieces, "rotted": census.rotted,
        "animals": animals, "bodies": bodies, "eggs": eggs, "food": food,
    });
    eprintln!("@life {about}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        nature,
        roam::Around,
        scene::{Eggs, Hill, Roam, Terrain},
    };
    use std::time::Duration;

    /// A piece of ground with flowers, wood and a nest.
    fn small_world(day: f32, seed: u32) -> (World, Schedule) {
        let hills = vec![Hill { at: [-1.0, 0.0], radius: 1.5, height: 0.3 }];
        let terrain = Terrain {
            size: [5.0, 4.0],
            round: false,
            height: 0.4,
            hills,
            streams: vec![],
            shelves: vec![],
            rough: 0.03,
            seed,
        };
        let soil = Soil::new("ground", &terrain, Vec3::ZERO);
        let mut physics = Physics::new(30.0);
        physics.follow(&soil);
        physics.step(1.0 / 60.0);
        let mut pool = Pool::default();
        let mut world = World::new();
        let on = |x: f32, z: f32| Vec3::new(x, soil.height(x, z), z);
        let places = [
            ("nectar", on(-1.0, 0.8), 0.5),
            ("nectar", on(1.2, -0.9), 0.4),
            ("wood", on(0.4, 0.9), 0.1),
            ("wood", on(-1.6, -1.0), 0.1),
        ];
        for (i, (kind, at, high)) in places.into_iter().enumerate() {
            let food = Food { kind: kind.into(), refill: 2.0, grows: (kind == "nectar").then_some(3.0) };
            let table = Table::new(&food, vec![Vec3::Y * high], 0.05, Vec3::ONE, i as u32);
            world.spawn((Transform::from_translation(at), table));
        }
        let within = |low: f32, high: f32| [Vec3::new(-2.2, low, -1.7), Vec3::new(2.2, high, 1.7)];
        let words = |all: &[&str]| all.iter().map(|&one| one.into()).collect::<Vec<String>>();
        let life = Life {
            dead: false,
            eats: words(&["nectar", "wood"]),
            eating: None,
            meal: 3.0,
            hungry: 12.0,
            days: Some([4.0, 8.0]),
            minutes: Some(6.0),
            dying: None,
            rolls: 170.0,
            born: Some("wood".into()),
            eggs: Eggs { count: 3, ..default() },
            young: 0.7,
            grown: 0.2,
            becomes: None,
            most: None,
            nest: None,
            carrying: None,
        };
        let fly = Roam {
            within: within(0.3, 1.6),
            speed: 1.2,
            turn: 400.0,
            rest: 5.0,
            lands: true,
            life: Some(life.clone()),
            ..default()
        };
        let ant = Roam {
            within: within(0.2, 1.2),
            speed: 0.25,
            turn: 260.0,
            rest: 3.0,
            walk: true,
            life: Some(Life {
                eats: words(&["bodies", "wood"]),
                days: None,
                born: None,
                nest: Some("stump".into()),
                ..life
            }),
            ..default()
        };
        for i in 0..22 {
            let (roam, size, name) = if i < 5 {
                (&ant, Vec3::new(0.05, 0.03, 0.08), "ants")
            } else {
                (&fly, Vec3::new(0.04, 0.026, 0.06), "flies")
            };
            let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
            let life = roam.life.as_ref().unwrap();
            let nest = life.nest.as_ref().map(|_| on(0.0, 0.0));
            let mut roamer = Roamer::new(roam, size, &mut around, i).named(name);
            let mut living = Living::new(life, nest, vec![], i);
            roamer.grow(around.physics, living.size(life));
            if i >= 12 {
                living = living.unborn();
                roamer.leave(around.physics);
            }
            world.spawn((Transform::default(), Visibility::default(), roamer, living));
            physics.step(1.0 / 60.0);
        }
        world.insert_resource(physics);
        world.insert_resource(soil);
        world.insert_resource(pool);
        world.insert_resource(Clock { day, ..default() });
        world.init_resource::<Census>();
        world.init_resource::<Rare>();
        world.init_resource::<crate::hunt::Meals>();
        world.init_resource::<Time>();
        let mut hours = Schedule::default();
        hours.add_systems((go_on, crate::hunt::watch, nature::live).chain());
        (world, hours)
    }

    #[test]
    fn they_eat_die_are_carried_away_and_others_are_born() {
        (1..4).for_each(live_two_weeks);
    }

    fn live_two_weeks(seed: u32) {
        let (mut world, mut hours) = small_world(60.0, seed);
        let (mut carried, mut dead, mut fewest, mut sunk) = (0, 0, usize::MAX, 0.0_f32);
        for step in 0..30 * 60 * 14 {
            world.resource_mut::<Time>().advance_by(Duration::from_secs_f32(1.0 / 30.0));
            hours.run(&mut world);
            if step % 15 != 0 {
                continue;
            }
            let mut all = world.query::<(&Roamer, &Transform)>();
            let physics = world.resource::<Physics>();
            let soil = world.resource::<Soil>();
            let alive =
                |(one, _): &(&Roamer, &Transform)| one.name == "flies" && !one.is_dead() && !one.is_away();
            fewest = fewest.min(all.iter(&world).filter(alive).count());
            carried += all.iter(&world).filter(|(one, _)| one.carries).count();
            for (one, _) in all.iter(&world).filter(|(one, _)| !one.is_away()) {
                dead += usize::from(one.is_dead());
                let at = physics.body(one.body).translation();
                let deep = soil.height(at.x, at.z) - at.y;
                sunk = sunk.max(deep);
            }
        }
        let census = *world.resource::<Census>();
        println!("{census:?}, fewest flies {fewest}, seen carrying {carried}, bodies {dead}, deepest {sunk}");
        assert!(census.meals > 100, "{census:?}");
        assert!(census.died >= 7 && census.born >= 7, "{census:?}");
        assert!(census.pieces > 20 && carried > 0, "ants found nothing: {census:?}");
        assert!(fewest >= 2, "the flies died out: {census:?}");
        assert!(census.died <= census.born + 3, "the dead were not replaced: {census:?}");
        assert!(sunk < 0.005, "bodies sank {sunk} into the ground");
    }

    #[test]
    fn the_last_of_a_kind_are_never_caught() {
        let mut crowd = Crowd::default();
        crowd.kin.insert("chick".into(), "hen".into());
        crowd.wanted.insert("hen".into(), 4);
        let mut easy = |many: usize, name: &str| {
            crowd.many.insert("hen".into(), many);
            crowd.easy_to_find(name)
        };
        assert_eq!(easy(1, "hen"), 0.0);
        assert_eq!(easy(3, "chick"), 0.5, "the young belong to their parents' kind");
        assert_eq!(easy(9, "hen"), 1.0);
        assert_eq!(easy(2, "chick"), 0.0, "only half of them are left");
    }

    #[test]
    fn a_kind_grows_back_and_stops_in_time() {
        let mut crowd = Crowd::default();
        crowd.wanted.insert("hen".into(), 6);
        crowd.wanted.insert("cock".into(), 1);
        let mut at = |name: &str, coming: usize| {
            crowd.coming.insert(name.into(), coming);
            (crowd.room(name), crowd.space(name))
        };
        assert_eq!(at("hen", 2), (HASTE, 5), "all of them at once if few are left");
        assert_eq!(at("hen", 6), (1.0, 1));
        assert_eq!(at("hen", 9).1, 0);
        assert_eq!(at("cock", 1), (HASTE, 2), "one alone is too few");
        assert_eq!(at("cock", 3).1, 0);
    }

    #[test]
    fn small_bodies_are_gone_sooner() {
        assert_eq!(rots(2.0), ROTS);
        assert!(rots(0.05) < ROTS);
        assert_eq!(bite(1.0, 2.0), BITE, "it is never less than one bite");
        assert!(bite(0.07, 0.04) > 0.3);
    }

    #[test]
    fn whoever_lives_longer_does_here_too() {
        let all = [1.0, 7.0, 15.0, 45.0, 600.0, 1000.0, 2000.0, 10000.0, 14600.0].map(minutes);
        println!("{all:.1?}");
        assert!(all.is_sorted_by(|a, b| a < b), "{all:?}");
        assert!((all[2] - 10.0).abs() < 0.01 && (all[5] - 20.0).abs() < 0.01 && (all[7] - 40.0).abs() < 0.01);
        assert!(all[0] >= 4.9 && all[8] < 50.0, "{all:?}");
    }

    #[test]
    fn nobody_gets_hungry_faster_than_it_can_walk() {
        let (mut world, _) = small_world(60.0, 1);
        let mut all = world.query::<&mut Living>();
        let mut one = all.iter_mut(&mut world).next().unwrap();
        one.trip = 10.0;
        assert_eq!(one.appetite_for(600.0, 1.0), 1.0);
        assert_eq!(one.appetite_for(600.0, 5.0), 5.0);
        assert_eq!(one.appetite_for(120.0, 20.0), 4.0);
        assert_eq!(one.appetite_for(12.0, 20.0), 1.0, "it is never less hungry than at normal speed");
    }

    #[test]
    fn plants_grow_and_are_eaten() {
        let food = Food { kind: "leaves".into(), refill: 8.0, grows: Some(4.0) };
        let mut table = Table::new(&food, vec![], 0.2, Vec3::splat(2.0), 5);
        let before = table.size();
        table.eat(1.0);
        assert!(table.size().x < before.x && table.left < 1.0);
        (0..50).for_each(|_| table.feed(0.5));
        assert_eq!(table.size(), Vec3::splat(2.0));
    }

    #[test]
    fn flowers_are_found_by_their_colour() {
        for name in ["orchid", "periwinkle", "water-lily", "bromeliad"] {
            let file = format!("library/{name}.glb");
            let found = crate::library::flowers(&file, &crate::library::sheets(&file));
            let with = found.values().filter(|spots| !spots.is_empty()).count();
            println!("{name}: {:?}", found.iter().map(|(name, all)| (name, all.len())).collect::<Vec<_>>());
            assert!(with * 2 >= found.len(), "{name} has flowers on {with} of {} pieces", found.len());
        }
        for name in ["fern", "moss"] {
            let file = format!("library/{name}.glb");
            let found = crate::library::flowers(&file, &crate::library::sheets(&file));
            assert!(found.values().all(Vec::is_empty), "{name} has no flowers: {found:?}");
        }
    }
}
