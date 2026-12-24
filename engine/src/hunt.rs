//! Who eats whom. A hungry animal watches for prey that has settled near it,
//! creeps up until its tongue would reach, and strikes. Prey sees it coming and
//! takes off, sometimes too late.

use bevy::{app::AnimationSystems, platform::collections::HashMap, prelude::*, transform::TransformSystems};

use crate::{
    legs::{self, whole},
    life::Rare,
    physics::{FIXED, Physics},
    roam::{Prey, Roamer},
};

pub struct HuntPlugin;

impl Plugin for HuntPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Meals>().add_systems(Update, watch.before(crate::nature::live)).add_systems(
            PostUpdate,
            carry.after(AnimationSystems).after(legs::stand).before(TransformSystems::Propagate),
        );
    }
}

/// How the hunts have gone so far.
#[derive(Resource, Default)]
pub struct Meals {
    pub caught: u32,
    pub missed: u32,
}

/// On a hunter, for the joint that prey sticks to.
#[derive(Component)]
pub struct Tongue(pub Entity);

/// What a hunter is after, and how far that has got.
#[derive(Default, Debug)]
pub struct Hunting {
    pub target: Option<Entity>,
    /// Prey that turned out to sit where it can't be reached.
    pub refused: Option<Entity>,
    pub holds: Option<Entity>,
    flushed: bool,
    struck: bool,
}

/// Prey takes off this long before the tongue arrives.
const NOTICED: f32 = 0.13;
/// Prey this much higher or lower is out of reach.
const LEVEL: f32 = 0.4;
/// It waits this near to where prey sits, for some to settle within reach.
const LURKS: f32 = 0.6;
/// How much farther than it strikes from it goes for that. What sits on the
/// other shore is none of its business.
const FARTHER: f32 = 1.5;
/// How near the tongue has to come.
const STICKS: f32 = 0.09;

struct Seen {
    entity: Entity,
    name: String,
    at: Vec3,
}

enum Fate {
    Flees { to: Vec3, within: f32 },
    Caught,
    Eaten,
}

pub fn watch(
    time: Res<Time>,
    physics: Option<ResMut<Physics>>,
    mut meals: ResMut<Meals>,
    rare: Option<Res<Rare>>,
    mut animals: Query<(Entity, &Transform, &mut Roamer, &mut Visibility)>,
) {
    let Some(mut physics) = physics else { return };
    let seconds = time.delta_secs().min(0.1);
    let mut settled = Vec::new();
    let mut everyone = Vec::new();
    let mut taken = Vec::new();
    let mut alive: HashMap<String, usize> = HashMap::new();
    for (entity, _, roamer, mut visibility) in &mut animals {
        let wanted = if roamer.is_away() { Visibility::Hidden } else { Visibility::Inherited };
        visibility.set_if_neq(wanted);
        let at = physics.body(roamer.body).translation();
        if !roamer.is_away() {
            everyone.push((entity, at));
        }
        if !roamer.is_away() && !roamer.is_dead() {
            *alive.entry_ref(roamer.name.as_str()).or_default() += 1;
        }
        if roamer.has_settled() {
            settled.push(Seen { entity, name: roamer.name.clone(), at });
        }
        taken.extend(roamer.hunting.target);
    }

    // The last ones are left alone, so that there can be others.
    settled.retain(|seen| alive.get(seen.name.as_str()).is_some_and(|&count| count > 2));
    settled.retain(|seen| rare.as_ref().is_none_or(|rare| !rare.0.contains(&seen.name)));

    let mut fates = Vec::new();
    for (own, place, mut roamer, _) in &mut animals {
        let Some(hunt) = roamer.hunt().cloned() else { continue };
        let length = roamer.length();
        let spot = place.translation + place.rotation * Vec3::new(0.0, hunt.height, hunt.reach) * length;
        if let Some(gone) = roamer.striking() {
            let hunting = &mut roamer.hunting;
            let Some(target) = hunting.target else { continue };
            if gone < seconds && crate::times::wanted() {
                eprintln!("@time lunge at {spot:.2}, {} caught, {} missed", meals.caught, meals.missed);
            }
            let left = hunt.strike - gone;
            if left <= NOTICED + seconds && !hunting.flushed {
                hunting.flushed = true;
                fates.push((target, Fate::Flees { to: spot, within: left.max(0.02) }));
            } else if left <= 0.0 && !hunting.struck {
                hunting.struck = true;
                let near = |&(entity, at): &(Entity, Vec3)| entity == target && at.distance(spot) < STICKS;
                if !everyone.iter().any(near) {
                    meals.missed += 1;
                } else {
                    hunting.holds = Some(target);
                    fates.push((target, Fate::Caught));
                }
            } else if gone >= hunt.swallow
                && let Some(prey) = hunting.holds.take()
            {
                fates.push((prey, Fate::Eaten));
            }
            continue;
        }
        if let Some(prey) = roamer.hunting.holds.take() {
            // Disturbed while it ate.
            fates.push((prey, Fate::Eaten));
        }
        if !roamer.wants_to_hunt() {
            roamer.prey = None;
            roamer.hunting.target = None;
            if roamer.is_full() {
                roamer.mind.leader = None;
            }
            continue;
        }
        let from = place.translation;
        let kept = roamer.hunting.target;
        let refused = roamer.hunting.refused;
        let nearest = settled
            .iter()
            .filter(|seen| {
                let free = Some(seen.entity) == kept || !taken.contains(&seen.entity);
                let wanted = hunt.prey.contains(&seen.name) && Some(seen.entity) != refused;
                let near = seen.at.xz().distance(from.xz()) < hunt.sight;
                seen.entity != own && free && wanted && near && (seen.at.y - from.y).abs() < LEVEL
            })
            .min_by(|a, b| {
                let far = |seen: &Seen| {
                    // It stays with the one it has chosen.
                    let chosen = if Some(seen.entity) == kept { 0.0 } else { 1.0 };
                    chosen * 10.0 + seen.at.distance(from)
                };
                far(a).total_cmp(&far(b))
            });
        let Some(seen) = nearest else {
            roamer.prey = None;
            roamer.hunting.target = None;
            // Nothing within reach, so its next trips go to where some sits that
            // it could get near to. What is up on a leaf is left alone.
            let [low, high] = roamer.roam.within;
            let stays = roamer.mind.leader.is_some_and(|(place, _)| {
                settled.iter().any(|seen| hunt.prey.contains(&seen.name) && seen.at.distance(place) < LURKS)
            });
            if !stays {
                let far = |seen: &&Seen| seen.at.xz().distance(from.xz());
                let there = settled
                    .iter()
                    .filter(|seen| hunt.prey.contains(&seen.name) && Some(seen.entity) != refused)
                    .filter(|seen| far(seen) < hunt.sight * FARTHER)
                    .filter(|seen| seen.at.cmpge(low).all() && seen.at.cmple(high).all())
                    .filter(|seen| physics.below(seen.at, LEVEL, FIXED).is_some())
                    .min_by(|a, b| far(a).total_cmp(&far(b)));
                roamer.mind.leader = there.map(|seen| (seen.at, LURKS));
                if there.is_some() {
                    roamer.hurry_along();
                }
            }
            continue;
        };
        roamer.mind.leader = None;
        let to = (seen.at - from).with_y(0.0);
        let off = to.length() - (spot - from).with_y(0.0).length();
        let above = spot.y - seen.at.y;
        if off < 0.05 && !(-0.05..0.16).contains(&above) {
            roamer.hunting = Hunting { refused: Some(seen.entity), ..default() };
            roamer.give_up(2.0);
            continue;
        }
        taken.push(seen.entity);
        roamer.hunting = Hunting { target: Some(seen.entity), refused, ..default() };
        roamer.prey = Some(Prey { to, off });
    }

    for (prey, fate) in fates {
        let Ok((_, _, mut prey, _)) = animals.get_mut(prey) else { continue };
        match fate {
            Fate::Flees { to, within } => {
                let at = physics.body(prey.body).translation();
                // Straight up and away from the lunge, which is where the tongue is.
                if at.distance(to) < 0.25 {
                    prey.dash((to - at) / within, within);
                }
            }
            Fate::Caught => {
                meals.caught += 1;
                prey.hold(&mut physics);
            }
            Fate::Eaten => prey.leave(&mut physics),
        }
    }
}

/// What sticks to a tongue goes where the tongue goes.
fn carry(
    hunters: Query<(Entity, &Roamer, &Tongue)>,
    parents: Query<&ChildOf>,
    mut places: Query<&mut Transform>,
) {
    for (owner, roamer, tongue) in &hunters {
        let Some(prey) = roamer.hunting.holds else { continue };
        let Some(joint) = whole(tongue.0, owner, &parents, &places) else { continue };
        if let Ok(mut place) = places.get_mut(prey) {
            place.translation = joint.translation();
            place.rotation = joint.rotation();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        nature,
        roam::Around,
        scene::{Hill, Hop, Hunt, Roam, Terrain},
        soil::Soil,
        water::Pool,
    };
    use std::time::Duration;

    fn tree_frog() -> Hunt {
        Hunt {
            prey: vec!["flies".into()],
            animation: "hunt".into(),
            seconds: 3.4,
            reach: 1.14,
            height: 0.21,
            strike: 1.125,
            swallow: 1.21,
            tongue: "Tongue5".into(),
            creep: "walk".into(),
            stride: 1.21,
            sight: 2.0,
            hungry: 5.0,
        }
    }

    #[test]
    fn frogs_catch_flies_and_others_come() {
        let hills = vec![Hill { at: [-1.0, 0.0], radius: 1.5, height: 0.4 }];
        let terrain = Terrain {
            size: [5.0, 4.0],
            round: false,
            height: 0.4,
            hills,
            streams: vec![],
            shelves: vec![],
            rough: 0.05,
            seed: 3,
        };
        let soil = Soil::new("ground", &terrain, Vec3::ZERO);
        let mut physics = Physics::new(30.0);
        physics.follow(&soil);
        physics.step(1.0 / 60.0);
        let mut pool = Pool::default();
        let within = |low: f32, high: f32| [Vec3::new(-2.2, low, -1.7), Vec3::new(2.2, high, 1.7)];
        let hop = Hop { length: 0.9, height: 0.24, seconds: 1.0 };
        let frog = Roam {
            within: within(0.2, 2.0),
            speed: 0.5,
            turn: 240.0,
            rest: 4.0,
            hop: Some(hop),
            hunt: Some(tree_frog()),
            ..default()
        };
        let fly =
            Roam { within: within(0.3, 1.6), speed: 1.2, turn: 400.0, rest: 9.0, lands: true, ..default() };

        let mut world = World::new();
        for i in 0..8 {
            let (roam, size, name) = if i < 2 {
                (&frog, Vec3::new(0.3, 0.16, 0.36), "frogs")
            } else {
                (&fly, Vec3::new(0.04, 0.026, 0.06), "flies")
            };
            let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
            let roamer = Roamer::new(roam, size, &mut around, i).named(name);
            world.spawn((Transform::default(), Visibility::default(), roamer));
            physics.step(1.0 / 60.0);
        }
        world.insert_resource(physics);
        world.insert_resource(soil);
        world.insert_resource(pool);
        world.init_resource::<Meals>();
        world.init_resource::<Time>();
        let mut day = Schedule::default();
        day.add_systems((watch, nature::live).chain());
        let (mut gone, mut settled, mut back) = (0, 0, 0);
        let mut before = 0;
        for _ in 0..30 * 180 {
            world.resource_mut::<Time>().advance_by(Duration::from_secs_f32(1.0 / 30.0));
            day.run(&mut world);
            let mut all = world.query::<&Roamer>();
            let away = all.iter(&world).filter(|animal| animal.is_away()).count();
            back += usize::from(away < before);
            before = away;
            gone = gone.max(away);
            settled = settled.max(all.iter(&world).filter(|animal| animal.has_settled()).count());
        }
        let meals = world.resource::<Meals>();
        println!("caught {}, missed {}, settled {settled}, came back {back}", meals.caught, meals.missed);
        assert!(settled > 0, "no fly ever settled");
        assert!(meals.caught >= 3, "caught {} and missed {}", meals.caught, meals.missed);
        assert!(gone > 0 && back > 0, "flies were not replaced");
    }
}
