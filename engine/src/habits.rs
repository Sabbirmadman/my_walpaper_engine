//! What a walking animal does besides wandering: habits such as grazing and
//! drinking, going after others and running from them, and keeping close to the
//! one it follows. This decides; `roam.rs` does the walking.

use bevy::prelude::*;

use crate::{
    nature,
    physics::{FIXED, Physics},
    roam::{Around, Roamer},
    scene::Habit,
    shapes::Random,
    soil::Soil,
    water::Pool,
};

pub struct HabitPlugin;

impl Plugin for HabitPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, watch.before(nature::live));
    }
}

/// What it is doing, if not just wandering.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Task {
    #[default]
    Free,
    /// On the way to where a habit is done, to stand facing `face`. `room` is
    /// half the width of the thing it goes to, so it stops at its edge.
    Going {
        habit: usize,
        to: Vec3,
        face: Vec3,
        room: f32,
    },
    /// Standing and playing one of its other animations.
    Busy {
        clip: usize,
        left: f32,
        face: Option<Vec3>,
    },
    Chasing {
        prey: Entity,
        to: Vec3,
        reach: f32,
        left: f32,
    },
    /// Running from something at `from`.
    Fleeing {
        to: Vec3,
        from: Vec3,
        left: f32,
    },
}

#[derive(Default)]
pub struct Mind {
    pub task: Task,
    /// Seconds until it goes after something again.
    pub hungry: f32,
    /// Where the one it follows is, and how near to it it keeps.
    pub leader: Option<(Vec3, f32)>,
    /// For each habit that is done at an object, where that is and half its
    /// width.
    pub spots: Vec<Option<(Vec3, f32)>>,
    /// What it last went after, which goes on running from it for a while.
    pub after: Option<(Entity, f32)>,
    /// Somebody just got hold of it, and how often a grown one dies of that.
    pub bitten: Option<f32>,
}

impl Mind {
    /// What it was up to is over, as when it dies.
    pub fn forget(&mut self) {
        (self.task, self.leader, self.after, self.bitten) = (Task::Free, None, None, None);
    }
}

/// One of its habits, or none, which is an ordinary rest. A rest weighs 1.
pub fn choose(habits: &[Habit], random: &mut Random) -> Option<usize> {
    let total: f32 = 1.0 + habits.iter().map(|habit| habit.often.max(0.0)).sum::<f32>();
    let mut part = random.unit() * total - 1.0;
    if part < 0.0 {
        return None;
    }
    habits.iter().position(|habit| {
        part -= habit.often.max(0.0);
        part < 0.0
    })
}

/// Somewhere dry to stand with water just ahead, and the place in the water.
pub fn shore(
    around: &Around,
    [low, high]: [Vec3; 2],
    reach: f32,
    random: &mut Random,
) -> Option<(Vec3, Vec3)> {
    let soil = around.soil?;
    let wet =
        |at: Vec3| around.pool.level(at.x, at.z).is_some_and(|level| level > soil.height(at.x, at.z) + 0.01);
    (0..300).find_map(|_| {
        let at = Vec3::new(random.between(low.x, high.x), 0.0, random.between(low.z, high.z));
        // What stands there, not only the soil: nothing drinks from inside a rock.
        let ground = around.physics.below(at.with_y(high.y + 0.4), high.y - low.y + 1.0, FIXED)?;
        let height = ground.height;
        if height < low.y || height > high.y || height - soil.height(at.x, at.z) > 0.2 || wet(at) {
            return None;
        }
        let first = random.between(0.0, std::f32::consts::TAU);
        (0..8).find_map(|i| {
            let way = Quat::from_rotation_y(first + i as f32 * std::f32::consts::FRAC_PI_4) * Vec3::Z;
            let ahead = at + way * reach;
            wet(ahead).then_some((at.with_y(height), ahead.with_y(height)))
        })
    })
}

struct Seen {
    entity: Entity,
    name: String,
    at: Vec3,
    length: f32,
    task: Task,
    /// On its feet, or sitting where it came down. In the air nobody gets it.
    is_down: bool,
    /// How high one with wings sits above the ground.
    above: f32,
}

impl Seen {
    /// Whether something of this length could get at it on foot.
    fn is_within_reach(&self, length: f32) -> bool {
        self.is_down && self.above < (length + self.length) * 0.5
    }
}

/// How far beyond its zone a hunter still goes for something.
const MARGIN: f32 = 0.4;

/// Lets animals notice each other: who goes after whom, who runs, and who keeps
/// up with whom.
pub fn watch(
    time: Res<Time>,
    physics: Option<ResMut<Physics>>,
    soil: Option<Res<Soil>>,
    mut pool: ResMut<Pool>,
    mut animals: Query<(Entity, &mut Roamer)>,
) {
    let Some(mut physics) = physics else { return };
    let seconds = time.delta_secs().min(0.1);
    let mut around = Around { physics: &mut physics, soil: soil.as_deref(), pool: &mut pool };
    let mut list: Vec<_> = animals.iter_mut().map(|(entity, roamer)| (entity, roamer)).collect();
    think(&mut around, &mut list, seconds);
}

/// One moment of it, apart from the engine so that it can be tested.
pub fn think<R: std::ops::DerefMut<Target = Roamer>>(
    around: &mut Around,
    animals: &mut [(Entity, R)],
    seconds: f32,
) {
    let everyone: Vec<Seen> = animals
        .iter()
        .filter(|(_, roamer)| !roamer.is_away() && !roamer.is_dead())
        .map(|(entity, roamer)| {
            let at = around.physics.body(roamer.body).translation();
            let above = around.soil.map_or(0.0, |soil| at.y - soil.height(at.x, at.z));
            Seen {
                entity: *entity,
                name: roamer.name.clone(),
                at,
                length: roamer.length(),
                task: roamer.mind.task,
                is_down: !roamer.flies() || roamer.has_settled(),
                above: if roamer.flies() { above } else { 0.0 },
            }
        })
        .collect();
    let find = |entity: Entity| everyone.iter().find(|seen| seen.entity == entity);
    let nearest = |from: Vec3, own: Entity, wanted: &dyn Fn(&str) -> bool| {
        everyone
            .iter()
            .filter(|seen| seen.entity != own && wanted(&seen.name))
            .min_by(|a, b| a.at.distance(from).total_cmp(&b.at.distance(from)))
    };

    // What somebody is after already.
    let mut chased: Vec<Entity> = everyone
        .iter()
        .filter_map(|seen| match seen.task {
            Task::Chasing { prey, .. } => Some(prey),
            _ => None,
        })
        .collect();
    let (mut scared, mut bitten) = (Vec::new(), Vec::new());
    for (entity, roamer) in animals.iter_mut() {
        let entity = *entity;
        let Some(seen) = find(entity) else { continue };
        if let Some(chase) = roamer.roam.chase.clone() {
            // It hunts where it may go: what keeps out of its zone is safe.
            let [low, high] = roamer.roam.within.map(|corner| corner.xz());
            let in_reach = |at: Vec3| at.xz().clamp(low, high).distance(at.xz()) < MARGIN;
            roamer.mind.hungry -= seconds;
            match roamer.mind.task {
                Task::Chasing { prey, reach, left, .. } => match find(prey) {
                    Some(prey) if left > seconds && in_reach(prey.at) && prey.is_down => {
                        roamer.mind.task =
                            Task::Chasing { prey: prey.entity, to: prey.at, reach, left: left - seconds };
                    }
                    _ => roamer.wander(),
                },
                Task::Free | Task::Busy { .. } if roamer.mind.hungry <= 0.0 => {
                    let prey = everyone
                        .iter()
                        .filter(|prey| prey.entity != entity && chase.prey.contains(&prey.name))
                        .filter(|prey| prey.at.distance(seen.at) < chase.sight && in_reach(prey.at))
                        .filter(|prey| prey.is_within_reach(seen.length))
                        // Several only go after something larger. A small one
                        // is not enough for two, who would run into each other.
                        .filter(|prey| prey.length > seen.length || !chased.contains(&prey.entity))
                        .min_by(|a, b| a.at.distance(seen.at).total_cmp(&b.at.distance(seen.at)));
                    match prey {
                        Some(prey) => {
                            let reach = (seen.length + prey.length) * 0.5;
                            roamer.go_after(prey.entity, prey.at, reach, chase.seconds);
                            chased.push(prey.entity);
                            roamer.mind.hungry = chase.every;
                        }
                        // Looks again in a moment.
                        None => roamer.mind.hungry = 1.0,
                    }
                }
                _ => {}
            }
        }
        if let (Some(chase), Some((prey, _)), Task::Busy { clip, .. }) =
            (&roamer.roam.chase, roamer.mind.after, roamer.mind.task)
            && clip == roamer.roam.habits.len() + 1
        {
            // It caught up, and bites.
            let near = |prey: &&Seen| prey.at.distance(seen.at) < (seen.length + prey.length) * 0.65;
            bitten.extend(
                find(prey).filter(near).filter(|prey| prey.is_down).map(|prey| (prey.entity, chase.catches)),
            );
            roamer.mind.after = None;
        }
        if let Some((prey, left)) = roamer.mind.after {
            roamer.mind.after = (left > seconds).then_some((prey, left - seconds));
            let sight = roamer.roam.chase.as_ref().map_or(0.0, |chase| chase.sight);
            if find(prey).is_some_and(|prey| prey.at.distance(seen.at) < sight) {
                scared.push((prey, seen.at));
            }
        }
        if let Some(leader) = roamer.roam.follows.clone() {
            let Some(leader) = nearest(seen.at, entity, &|name| name == leader) else {
                // Taken out of the tank: the young one is on its own.
                roamer.mind.leader = None;
                continue;
            };
            let near = leader.length * 0.6 + seen.length;
            roamer.mind.leader = Some((leader.at, near));
            if let Task::Fleeing { from, .. } = leader.task {
                scared.push((entity, from));
            }
            if roamer.mind.task == Task::Free && leader.at.distance(seen.at) > near * 1.8 {
                roamer.hurry_along();
            }
        }
    }
    // Those in the air watch for a quiet moment at their food.
    if animals.iter().any(|(_, roamer)| roamer.wings.is_some()) {
        let walkers: Vec<_> = animals
            .iter()
            .filter(|(_, roamer)| roamer.on_foot() && !roamer.is_away())
            .map(|(_, roamer)| around.physics.body(roamer.body).translation())
            .collect();
        for (_, roamer) in animals.iter_mut() {
            roamer.notice(&walkers);
        }
    }
    for (prey, from) in scared {
        if let Some((_, roamer)) = animals.iter_mut().find(|(entity, _)| *entity == prey) {
            if !matches!(roamer.mind.task, Task::Fleeing { .. }) {
                roamer.flee_from(around, from);
                // A young one hides behind the one it follows.
                if let (Some((leader, near)), Task::Fleeing { to, .. }) =
                    (roamer.mind.leader, &mut roamer.mind.task)
                {
                    *to = leader + (leader - from).with_y(0.0).normalize_or_zero() * near * 0.8;
                }
            }
        }
    }
    for (prey, catches) in bitten {
        if let Some((_, roamer)) = animals.iter_mut().find(|(entity, _)| *entity == prey) {
            roamer.mind.bitten = Some(catches);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        roam::tests::world,
        scene::{Chase, Roam},
    };

    fn walker(within: [Vec3; 2]) -> Roam {
        Roam { within, speed: 0.4, turn: 180.0, rest: 1.0, walk: true, ..default() }
    }

    const BANK: [Vec3; 2] = [Vec3::new(-2.8, 0.31, -1.3), Vec3::new(2.8, 3.0, 1.3)];

    fn run(
        animals: &mut [(Entity, Box<Roamer>)],
        around: &mut Around,
        seconds: f32,
        mut each: impl FnMut(&[(Entity, Box<Roamer>)], &Physics),
    ) {
        for _ in 0..(seconds * 60.0) as usize {
            think(around, animals, 1.0 / 60.0);
            for (_, animal) in animals.iter_mut() {
                animal.act(around, 1.0 / 60.0);
            }
            around.physics.step(1.0 / 60.0);
            each(animals, around.physics);
        }
    }

    #[test]
    fn it_goes_to_the_water_to_drink() {
        let (mut physics, soil, mut pool) = world();
        let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
        let habit = Habit { animation: "drink".into(), at: Some("water".into()), often: 20.0, seconds: 3.0 };
        let roam = Roam { habits: vec![habit], ..walker(BANK) };
        let animal = Roamer::new(&roam, Vec3::new(0.15, 0.12, 0.3), &mut around, 3);
        let mut animals = vec![(Entity::from_raw_u32(1).unwrap(), Box::new(animal))];
        let mut drank = 0;
        run(&mut animals, &mut around, 120.0, |animals, physics| {
            if let Task::Busy { face: Some(face), .. } = animals[0].1.mind.task {
                let at = physics.body(animals[0].1.body).translation();
                assert!(at.xz().distance(face.xz()) < 0.6, "it drinks from too far, at {at}");
                drank += 1;
            }
        });
        assert!(drank > 120, "it only drank for {drank} frames");
    }

    #[test]
    fn those_left_behind_go_their_own_way() {
        let (mut physics, soil, mut pool) = world();
        let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
        let size = Vec3::new(0.15, 0.12, 0.3);
        let young = Roam { follows: Some("mother".into()), ..walker(BANK) };
        let young = Roamer::new(&young, size, &mut around, 1);
        around.physics.step(1.0 / 60.0);
        let mother = Roamer::new(&walker(BANK), size, &mut around, 2).named("mother");
        let ids = [1, 2].map(|i| Entity::from_raw_u32(i).unwrap());
        let mut animals = vec![(ids[0], Box::new(young)), (ids[1], Box::new(mother))];
        run(&mut animals, &mut around, 1.0, |_, _| {});
        assert!(animals[0].1.mind.leader.is_some());
        // She is taken out while the tank runs.
        animals.pop();
        animals[0].1.mind.after = Some((ids[1], 5.0));
        run(&mut animals, &mut around, 1.0, |_, _| {});
        assert!(animals[0].1.mind.leader.is_none(), "it still waits where she was");
        assert_eq!(animals[0].1.mind.task, Task::Free);
    }

    #[test]
    fn what_keeps_out_of_the_hunters_zone_is_left_alone() {
        let (mut physics, soil, mut pool) = world();
        let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
        let half = |from: f32, to: f32| [BANK[0].with_x(from), BANK[1].with_x(to)];
        let chase = Chase {
            catches: 0.0,
            prey: vec!["meal".into()],
            every: 1.0,
            speed: 0.9,
            animation: "run".into(),
            stride: None,
            attack: None,
            sight: 9.0,
            seconds: 8.0,
        };
        let hunter = Roam { chase: Some(chase), ..walker(half(-2.8, -0.8)) };
        let size = Vec3::new(0.15, 0.12, 0.3);
        let hunter = Roamer::new(&hunter, size, &mut around, 1);
        around.physics.step(1.0 / 60.0);
        let meal = Roamer::new(&walker(half(0.8, 2.8)), size, &mut around, 2).named("meal");
        let ids = [1, 2].map(|i| Entity::from_raw_u32(i).unwrap());
        let mut animals = vec![(ids[0], Box::new(hunter)), (ids[1], Box::new(meal))];
        run(&mut animals, &mut around, 30.0, |animals, _| {
            assert!(
                !matches!(animals[0].1.mind.task, Task::Chasing { .. }),
                "it went after what was out of reach"
            );
        });
    }

    #[test]
    fn what_flies_is_only_caught_where_it_sits() {
        let (mut physics, soil, mut pool) = world();
        let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
        let chase = Chase {
            catches: 0.5,
            prey: vec!["fly".into()],
            every: 1.0,
            speed: 0.9,
            animation: "run".into(),
            stride: None,
            attack: None,
            sight: 9.0,
            seconds: 8.0,
        };
        // The hill, which is all that is dry there.
        let hill = [Vec3::new(-2.8, 0.7, -0.9), Vec3::new(-1.4, 3.0, 0.9)];
        let hunter = Roam { chase: Some(chase), ..walker(hill) };
        let size = Vec3::new(0.15, 0.12, 0.3);
        let other = Roamer::new(&hunter, size, &mut around, 3);
        around.physics.step(1.0 / 60.0);
        let hunter = Roamer::new(&hunter, size, &mut around, 1);
        around.physics.step(1.0 / 60.0);
        let fly = Roam { within: hill, speed: 1.2, turn: 400.0, rest: 9.0, lands: true, ..Roam::default() };
        let fly = Roamer::new(&fly, Vec3::new(0.04, 0.026, 0.06), &mut around, 2).named("fly");
        let ids = [1, 2, 3].map(|i| Entity::from_raw_u32(i).unwrap());
        let mut animals =
            vec![(ids[0], Box::new(hunter)), (ids[1], Box::new(fly)), (ids[2], Box::new(other))];
        let (mut caught, mut chased) = (0, 0);
        run(&mut animals, &mut around, 180.0, |animals, _| {
            let fly = &animals[1].1;
            let after = |i: usize| matches!(animals[i].1.mind.task, Task::Chasing { .. });
            assert!(!(after(0) && after(2)), "two go after one fly");
            chased += usize::from(after(0) || after(2));
            if fly.mind.bitten.is_some() && chased > 0 {
                caught += 1;
            }
        });
        assert!(chased > 30, "the hunter only chased for {chased} frames");
        assert!(caught > 0, "it never got hold of the fly");
    }

    #[test]
    fn prey_runs_from_a_hunter() {
        let (mut physics, soil, mut pool) = world();
        let mut around = Around { physics: &mut physics, soil: Some(&soil), pool: &mut pool };
        let chase = Chase {
            catches: 0.0,
            prey: vec!["meal".into()],
            every: 5.0,
            speed: 0.9,
            animation: "run".into(),
            stride: None,
            attack: None,
            sight: 9.0,
            seconds: 8.0,
        };
        let hunter = Roam { chase: Some(chase), ..walker(BANK) };
        let size = Vec3::new(0.15, 0.12, 0.3);
        let hunter = Roamer::new(&hunter, size, &mut around, 1);
        around.physics.step(1.0 / 60.0);
        let meal = Roamer::new(&walker(BANK), size, &mut around, 2).named("meal");
        let ids = [1, 2].map(|i| Entity::from_raw_u32(i).unwrap());
        let mut animals = vec![(ids[0], Box::new(hunter)), (ids[1], Box::new(meal))];
        let (mut fled, mut caught) = (0, 0);
        run(&mut animals, &mut around, 90.0, |animals, _| {
            fled += usize::from(matches!(animals[1].1.mind.task, Task::Fleeing { .. }));
            caught += usize::from(matches!(animals[0].1.mind.task, Task::Chasing { .. }));
        });
        assert!(caught > 30, "the hunter only chased for {caught} frames");
        assert!(fled > 30, "the prey only fled for {fled} frames");
    }
}
