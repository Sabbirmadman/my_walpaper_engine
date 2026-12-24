//! What lives in the tank feeds itself. Plants and wood have food that comes
//! back with the light, and grow. Animals go there when they are hungry, get
//! old and die. Bodies are carried away or rot, which feeds what grows around
//! them, and young come out where there is enough for them to grow up on.

use std::time::Duration;

use bevy::{platform::collections::HashMap, prelude::*, time::TimeUpdateStrategy};
use serde_json::json;

use crate::{
    physics::{FIXED, Physics},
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
    pub born: u32,
    pub died: u32,
    /// By a hunter.
    pub eaten: u32,
    pub meals: u32,
    /// Pieces of bodies that were carried away or eaten.
    pub pieces: u32,
    pub rotted: u32,
}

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
    /// Days until a young one can take its place, once it is gone.
    expecting: Option<f32>,
    nest: Option<Vec3>,
    /// Seconds that one of the land has been under water.
    wet: f32,
    /// What it found no way to, and leaves alone until it has eaten.
    shuns: Vec<Entity>,
    random: Random,
}

impl Living {
    pub fn new(life: &Life, nest: Option<Vec3>, seed: u32) -> Self {
        let mut random = Random::new(seed ^ 0x51fe);
        let until = life.days.map_or(f32::INFINITY, |[least, most]| random.between(least, most));
        let age = if until.is_finite() { until * random.between(0.05, 0.85) } else { 1.0 };
        let trip = life.meal;
        let appetite = life.hungry * random.unit();
        Self {
            age,
            until,
            appetite,
            hungry: 0.0,
            trip,
            left: 1.0,
            expecting: None,
            nest,
            wet: 0.0,
            shuns: Vec::new(),
            random,
        }
    }

    /// How fast it gets hungry when life goes this fast. No faster than its
    /// legs can keep up with, or it would starve on the way to its food. So its
    /// meals are fewer then, and each does for more.
    fn appetite_for(&self, every: f32, speed: f32) -> f32 {
        let most = every / (self.trip.max(1.0) * TRIPS);
        speed.min(most.max(1.0))
    }

    /// How large it is at its age. It is full-grown after a sixth of its life.
    pub fn size(&self, life: &Life) -> f32 {
        if self.until.is_infinite() {
            return 1.0;
        }
        life.young + (1.0 - life.young) * (self.age / (self.until / 6.0)).clamp(0.0, 1.0)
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
            .add_systems(Update, (go_on, tell).chain().before(crate::hunt::watch));
    }
}

/// Lets a tank live for some days without drawing it, as fast as that goes, and
/// says how everyone is ten times on the way.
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

fn run_trial(
    mut trial: ResMut<Trial>,
    census: Res<Census>,
    mut clock: ResMut<Clock>,
    mut exit: MessageWriter<AppExit>,
) {
    if trial.said > 10 {
        exit.write(AppExit::Success);
    } else if census.days >= trial.days * trial.said as f32 / 10.0 {
        trial.said += 1;
        clock.say = true;
    }
}

/// Seconds between two looks at everyone.
const LOOKS: f32 = 0.25;
/// The time between two meals is at least so many times what one trip takes.
const TRIPS: f32 = 3.0;
/// Hours until a body that nobody finds has rotted.
const ROTS: f32 = 24.0;
/// Seconds under water after which one that lives on land is dead.
const DROWNS: f32 = 90.0;
/// How far away a body is noticed.
const SMELL: f32 = 2.6;
/// How many go to the same place at once, and to the same body.
const GUESTS: usize = 2;
const HELPERS: usize = 5;

struct Body {
    entity: Entity,
    at: Vec3,
    wide: f32,
}

/// One look at everything that lives.
#[expect(clippy::too_many_arguments, reason = "each is something Bevy hands in")]
pub fn go_on(
    time: Res<Time>,
    clock: Res<Clock>,
    mut census: ResMut<Census>,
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

    // Who is where, and who is going where.
    let mut guests: HashMap<Entity, usize> = HashMap::new();
    let mut bodies = Vec::new();
    for (entity, roamer, living) in &animals {
        if let Some(errand) = &roamer.errand {
            *guests.entry(errand.to).or_default() += 1;
        }
        if roamer.is_dead() && !roamer.is_away() && living.left > 0.05 {
            let at = physics.body(roamer.body).translation();
            bodies.push(Body { entity, at, wide: roamer.length() * 0.5 });
        }
    }

    let mut bitten: Vec<Entity> = Vec::new();
    let mut rotted: Vec<Vec3> = Vec::new();
    for (own, mut roamer, mut living) in &mut animals {
        let Some(life) = roamer.life().cloned() else { continue };
        let living = &mut *living;
        if roamer.is_away() {
            be_born(&mut roamer, living, &life, days, physics, (soil, &pool), &mut tables, &mut census);
            continue;
        }
        living.expecting = None;
        if roamer.is_dead() {
            living.left -= days * 24.0 / ROTS;
            if living.left <= 0.0 {
                rotted.push(physics.body(roamer.body).translation());
                roamer.leave(physics);
                continue;
            }
            let size = living.size(&life) * (0.4 + 0.6 * living.left);
            roamer.grow(physics, size);
            continue;
        }
        living.age += seconds * days_a_second(&life);
        let at = physics.body(roamer.body).translation();
        let is_under =
            roamer.is_of_the_land(&pool, at) && pool.level(at.x, at.z).is_some_and(|level| at.y < level);
        living.wet = if is_under { living.wet + LOOKS } else { 0.0 };
        if (living.age > living.until || living.wet > DROWNS) && roamer.can_die() {
            census.died += 1;
            living.left = 1.0;
            roamer.die(physics);
            continue;
        }
        roamer.grow(physics, living.size(&life));
        if let Some(every) = roamer.hunt().map(|hunt| hunt.hungry) {
            // It gets hungry by itself as well, as fast as it moves.
            roamer.get_hungry(moment * (living.appetite_for(every, clock.speed) - 1.0));
        }
        let faster = living.appetite_for(life.hungry, clock.speed);

        if let Some(place) = roamer.done.take() {
            if place == own {
                // Home, where all of them eat it.
                roamer.carries = false;
                living.appetite = 1.0;
            } else {
                census.meals += 1;
                living.shuns.clear();
                living.appetite = life.hungry * living.random.between(0.7, 1.3);
                living.trip += (std::mem::take(&mut living.hungry) - living.trip) * 0.3;
                if let Ok((_, mut table, _)) = tables.get_mut(place) {
                    table.eat(clock.speed / faster);
                } else {
                    bitten.push(place);
                    if let Some(nest) = living.nest {
                        roamer.carries = true;
                        let near = roamer.length();
                        roamer.go_to(physics, own, nest, near, 0.6);
                        continue;
                    }
                }
            }
        }
        if roamer.carries && roamer.errand.is_none() {
            // It could not get home, so it eats that here.
            roamer.carries = false;
        }
        if let Some(place) = roamer.refused.take() {
            living.shuns.push(place);
            living.appetite = living.appetite.max(living.random.between(1.0, 4.0));
        }
        living.appetite -= moment * faster;
        if living.appetite > 0.0 {
            living.hungry = 0.0;
            continue;
        }
        living.hungry += moment;
        if !roamer.is_free() {
            continue;
        }
        let stay = life.meal * living.random.between(0.7, 1.3);
        let body = bodies
            .iter()
            .filter(|_| life.eats.iter().any(|kind| kind == "bodies"))
            .filter(|body| !living.shuns.contains(&body.entity))
            .filter(|body| guests.get(&body.entity).copied().unwrap_or(0) < HELPERS)
            .filter(|body| body.at.distance(at) < SMELL && roamer.can_eat_at(soil, &pool, body.at))
            .min_by(|a, b| a.at.distance(at).total_cmp(&b.at.distance(at)));
        if let Some(body) = body {
            *guests.entry(body.entity).or_default() += 1;
            let near = roamer.length() * 0.5 + body.wide * 0.8;
            roamer.go_to(physics, body.entity, body.at, near, stay);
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
            living.appetite = 5.0;
            living.shuns.clear();
            continue;
        };
        let spot = spot + Vec3::Y * roamer.sits();
        if roamer.flies() && !roamer.can_land(physics, spot) {
            living.appetite = 0.5;
            continue;
        }
        *guests.entry(entity).or_default() += 1;
        let near = roamer.length() * 0.5 + if roamer.walks() { wide.min(0.3) } else { 0.0 };
        roamer.go_to(physics, entity, spot, near, stay);
    }

    for body in bitten {
        if let Ok((_, _, mut living)) = animals.get_mut(body) {
            living.left -= 0.13;
            census.pieces += 1;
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

/// Another one grows up where there is enough for it, and comes out.
#[expect(clippy::too_many_arguments, reason = "all of it decides where")]
fn be_born(
    roamer: &mut Roamer,
    living: &mut Living,
    life: &Life,
    days: f32,
    physics: &mut Physics,
    (soil, pool): (Option<&Soil>, &Pool),
    tables: &mut Query<(Entity, &mut Table, &mut Transform), Without<Roamer>>,
    census: &mut Census,
) {
    let size = living.size(life);
    let random = &mut living.random;
    let Some(left) = &mut living.expecting else {
        if !roamer.is_dead() {
            census.eaten += 1;
        }
        living.expecting = Some(random.between(0.05, 0.2));
        // The next one, as old as those that come by themselves are.
        living.until = life.days.map_or(f32::INFINITY, |[least, most]| random.between(least, most));
        living.age = if life.born.is_some() { 0.0 } else { living.until.min(1e6) / 6.0 };
        (living.left, living.wet) = (1.0, 0.0);
        return;
    };
    *left -= days;
    if *left > 0.0 {
        return;
    }
    let Some(food) = &life.born else { return };
    let enough = |table: &Table| table.kind == *food && table.left > 0.5;
    let count = tables.iter().filter(|(_, table, _)| enough(table)).count();
    let which = (random.unit() * count as f32) as usize;
    let Some((_, mut table, place)) = tables.iter_mut().filter(|(_, table, _)| enough(table)).nth(which)
    else {
        return;
    };
    let spot = (random.unit() * table.spots.len() as f32) as usize;
    let mut at = table.spots.get(spot).map_or(place.translation, |&spot| place.transform_point(spot));
    if roamer.walks() {
        let way = Quat::from_rotation_y(random.between(0.0, std::f32::consts::TAU)) * Vec3::Z;
        at = place.translation + way * (table.wide + 0.1);
    }
    if !roamer.swims() {
        let Some(ground) = physics.below(at + Vec3::Y * 0.6, 3.0, FIXED) else { return };
        // Not by the size it has now: the one before it shrank while it rotted.
        roamer.grow(physics, size);
        at.y = ground.height + roamer.sits() * 1.2;
    }
    if !roamer.can_eat_at(soil, pool, at) || !roamer.come(physics, at, size) {
        return;
    }
    table.left -= 0.4;
    living.expecting = None;
    living.appetite = life.hungry * random.between(0.3, 1.0);
    census.born += 1;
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
            *now.entry(&roamer.name).or_default() += u32::from(!roamer.is_away() && !roamer.is_dead());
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
    let mut kinds: std::collections::BTreeMap<&str, [u32; 4]> = default();
    let mut bodies = Vec::new();
    for (roamer, living, place) in &animals {
        if roamer.is_dead() && !roamer.is_away() {
            let at = place.translation.to_array().map(short);
            bodies.push(json!({ "name": roamer.name, "at": at, "left": short(living.left) }));
        }
        let count = kinds.entry(&roamer.name).or_default();
        let young = roamer.life().is_some_and(|life| living.size(life) < 0.95);
        count[if roamer.is_away() {
            3
        } else if roamer.is_dead() {
            2
        } else if young {
            1
        } else {
            0
        }] += 1;
    }
    let mut food: std::collections::BTreeMap<&str, Vec<f32>> = default();
    for table in &tables {
        food.entry(&table.kind).or_default().push(table.left);
    }
    let animals: serde_json::Map<_, _> = kinds
        .into_iter()
        .map(|(name, [grown, young, dead, unborn])| {
            (
                name.to_string(),
                json!({ "grown": grown, "young": young, "dead": dead, "unborn": unborn,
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
        "seconds": census.seconds.round(), "days": short(census.days), "born": census.born, "died": census.died,
        "eaten": census.eaten, "meals": census.meals, "pieces": census.pieces, "rotted": census.rotted,
        "animals": animals, "bodies": bodies, "food": food,
    });
    eprintln!("@life {about}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        nature,
        roam::Around,
        scene::{Hill, Roam, Terrain},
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
            eats: words(&["nectar", "wood"]),
            eating: None,
            meal: 3.0,
            hungry: 12.0,
            days: Some([4.0, 8.0]),
            minutes: Some(6.0),
            dying: None,
            rolls: 170.0,
            born: Some("wood".into()),
            young: 0.7,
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
        for i in 0..12 {
            let (roam, size, name) = if i < 5 {
                (&ant, Vec3::new(0.05, 0.03, 0.08), "ants")
            } else {
                (&fly, Vec3::new(0.04, 0.026, 0.06), "flies")
            };
            let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
            let life = roam.life.as_ref().unwrap();
            let nest = life.nest.as_ref().map(|_| on(0.0, 0.0));
            let mut roamer = Roamer::new(roam, size, &mut around, i).named(name);
            let living = Living::new(life, nest, i);
            roamer.grow(around.physics, living.size(life));
            world.spawn((Transform::default(), Visibility::default(), roamer, living));
            physics.step(1.0 / 60.0);
        }
        world.insert_resource(physics);
        world.insert_resource(soil);
        world.insert_resource(pool);
        world.insert_resource(Clock { day, ..default() });
        world.init_resource::<Census>();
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
