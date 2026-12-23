//! Moves things around by themselves: swimming, walking, crawling or flying
//! between random places in an area, and playing the animations in their files.

use bevy::{gltf::Gltf, prelude::*, world_serialization::WorldInstanceReady};

use crate::{
    scene::{Roam, Terrain},
    shapes::{self, Random},
};

/// Moves an object around. The object's own size and shape don't matter here.
#[derive(Component)]
pub struct Roamer {
    roam: Roam,
    ground: Option<(Terrain, Vec3)>,
    random: Random,
    goal: Vec3,
    speed: f32,
    /// Seconds left to rest.
    rest: f32,
}

/// The names of the animations to play while moving and while resting.
#[derive(Component)]
pub struct Clips {
    file: Handle<Gltf>,
    moving: Option<String>,
    resting: Option<String>,
}

/// On the part of a model that plays, once it has loaded.
#[derive(Component)]
struct Playing {
    owner: Entity,
    moving: AnimationNodeIndex,
    resting: AnimationNodeIndex,
    now: Option<AnimationNodeIndex>,
}

pub struct RoamPlugin;

impl Plugin for RoamPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (travel, animate).chain());
    }
}

impl Roamer {
    pub fn new(roam: &Roam, ground: Option<(&Terrain, Vec3)>, seed: u32) -> Self {
        let mut roamer = Self {
            roam: roam.clone(),
            ground: ground.map(|(terrain, at)| (terrain.clone(), at)),
            random: Random::new(seed),
            goal: Vec3::ZERO,
            speed: 0.0,
            rest: 0.0,
        };
        roamer.rest = roamer.random.between(0.0, roam.rest);
        roamer.goal = roamer.somewhere();
        roamer
    }

    pub fn start(&mut self) -> Transform {
        let at = self.somewhere();
        let around = self.random.between(0.0, std::f32::consts::TAU);
        Transform::from_translation(at).with_rotation(Quat::from_rotation_y(around))
    }

    fn height(&self, x: f32, z: f32) -> Option<f32> {
        self.ground.as_ref().map(|(terrain, at)| at.y + shapes::ground_height(terrain, x - at.x, z - at.z))
    }

    /// A random place that is allowed: on the ground for walkers, and clear of
    /// it for everything else.
    fn somewhere(&mut self) -> Vec3 {
        let [low, high] = self.roam.within;
        let mut best = (low + high) / 2.0;
        for _ in 0..40 {
            let at = Vec3::new(
                self.random.between(low.x, high.x),
                self.random.between(low.y, high.y),
                self.random.between(low.z, high.z),
            );
            match self.height(at.x, at.z) {
                Some(ground) if self.roam.walk => {
                    best = at.with_y(ground);
                    if (low.y..=high.y).contains(&ground) {
                        break;
                    }
                }
                Some(ground) if at.y < ground + self.roam.clear => {}
                _ => return at,
            }
        }
        best
    }

    fn moving(&self) -> bool {
        self.rest <= 0.0
    }

    /// One step of `seconds`. Returns the new place.
    fn step(&mut self, mut place: Transform, seconds: f32) -> Transform {
        if self.rest > 0.0 {
            self.rest -= seconds;
            self.speed *= (-3.0 * seconds).exp();
            if self.rest <= 0.0 {
                self.goal = self.somewhere();
            }
        } else {
            self.speed += (self.roam.speed - self.speed) * (1.0 - (-2.0 * seconds).exp());
        }
        let mut to = self.goal - place.translation;
        if self.roam.walk {
            to.y = 0.0;
        }
        // Slow turners circle a goal they can't reach, so near is enough.
        if self.moving() && to.length() < (self.roam.speed * 0.6).max(0.08) {
            self.rest = self.random.between(0.0, self.roam.rest).max(0.001);
        }

        // Models face +Z. Turn towards the goal, keeping mostly level.
        let ahead = place.rotation * Vec3::Z;
        if self.moving() {
            let level = Vec3::new(to.x, 0.0, to.z);
            let climb = to.y.clamp(-level.length() * 0.6, level.length() * 0.6);
            if let Some(wanted) = (level + Vec3::Y * climb).try_normalize() {
                let facing = Transform::default().looking_to(-wanted, Vec3::Y).rotation;
                place.rotation = place.rotation.rotate_towards(facing, self.roam.turn.to_radians() * seconds);
            }
        }
        let mut forward = ahead * self.speed * seconds;
        // What is left of the climb once the body has pitched as far as it will.
        if self.moving() && !self.roam.walk {
            forward.y += (to.y - forward.y).clamp(-0.25, 0.25) * self.speed * seconds;
        }
        let [low, high] = self.roam.within;
        let next = (place.translation + forward).clamp(low, high);
        match self.height(next.x, next.z) {
            Some(ground) if self.roam.walk => {
                // Walkers stop at the edge of where they may go, such as a shore.
                if (low.y..=high.y).contains(&ground) || !(low.y..=high.y).contains(&place.translation.y) {
                    place.translation = next.with_y(ground);
                    place.rotation = self.lie_on_ground(place, seconds);
                } else {
                    self.goal = self.somewhere();
                }
            }
            Some(ground) => {
                // Over deep enough ground, or as near the top as allowed.
                place.translation = next.with_y(next.y.max(ground + self.roam.clear).min(high.y));
                if ground + self.roam.clear > high.y {
                    self.goal = self.somewhere();
                }
            }
            None => place.translation = next,
        }
        place
    }

    /// Leans with the slope underfoot.
    fn lie_on_ground(&self, place: Transform, seconds: f32) -> Quat {
        let at = place.translation;
        let height = |x: f32, z: f32| self.height(at.x + x, at.z + z).unwrap_or(at.y);
        let step = 0.12;
        let up = Vec3::new(
            height(-step, 0.0) - height(step, 0.0),
            2.0 * step,
            height(0.0, -step) - height(0.0, step),
        )
        .normalize();
        let ahead = (place.rotation * Vec3::Z).reject_from_normalized(up).normalize_or(Vec3::Z);
        let wanted = Quat::from_mat3(&Mat3::from_cols(up.cross(ahead), up, ahead));
        place.rotation.slerp(wanted, 1.0 - (-8.0 * seconds).exp())
    }
}

fn travel(mut roamers: Query<(&mut Transform, &mut Roamer)>, time: Res<Time>) {
    for (mut place, mut roamer) in &mut roamers {
        *place = roamer.step(*place, time.delta_secs().min(0.1));
    }
}

impl Clips {
    /// Plays `moving` and `resting`, or the first animation if neither is named.
    pub fn new(file: Handle<Gltf>, moving: Option<String>, resting: Option<String>) -> Self {
        Self { file, moving, resting }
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
    let Some(moving) = find(&clips.moving) else { return };
    let resting = if clips.resting.is_some() { find(&clips.resting) } else { None };
    let (graph, nodes) = AnimationGraph::from_clips([moving.clone(), resting.unwrap_or(moving)]);
    let graph = graphs.add(graph);
    let owner = parents.get(ready.entity).map_or(ready.entity, |parent| parent.parent());
    for child in children.iter_descendants(ready.entity) {
        if players.contains(child) {
            commands.entity(child).insert((
                AnimationGraphHandle(graph.clone()),
                AnimationTransitions::new(),
                Playing { owner, moving: nodes[0], resting: nodes[1], now: None },
            ));
        }
    }
}

fn animate(
    mut players: Query<(Entity, &mut AnimationPlayer, &mut AnimationTransitions, &mut Playing)>,
    roamers: Query<&Roamer>,
) {
    for (entity, mut player, mut transitions, mut playing) in &mut players {
        let moving = roamers.get(playing.owner).is_ok_and(|roamer| roamer.moving());
        let wanted = if moving { playing.moving } else { playing.resting };
        if playing.now != Some(wanted) {
            // Copies start at different moments, so they don't move in step.
            let start = entity.to_bits() as f32 * 0.618 % 3.0;
            transitions
                .play(&mut player, wanted, std::time::Duration::from_millis(300))
                .repeat()
                .seek_to(start);
            playing.now = Some(wanted);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Hill;

    fn ground() -> Terrain {
        let hills = vec![Hill { at: [-2.0, 0.0], radius: 2.0, height: 1.2 }];
        Terrain { size: [6.0, 3.0], round: false, height: 0.3, hills, rough: 0.1, seed: 1 }
    }

    /// Runs an hour and checks every step.
    fn follow(roam: Roam, check: impl Fn(Vec3, f32)) {
        let ground = ground();
        for seed in 0..4 {
            let mut roamer = Roamer::new(&roam, Some((&ground, Vec3::ZERO)), seed);
            let mut place = roamer.start();
            let (mut travelled, start) = (0.0, place.translation);
            for _ in 0..60 * 60 * 30 {
                let next = roamer.step(place, 1.0 / 30.0);
                assert!(next.translation.is_finite() && next.rotation.is_normalized());
                let moved = next.translation.distance(place.translation);
                assert!(moved < roam.speed / 30.0 * 4.0 + 0.02, "jumped {moved} from {}", place.translation);
                travelled += moved;
                place = next;
                check(
                    place.translation,
                    shapes::ground_height(&ground, place.translation.x, place.translation.z),
                );
            }
            assert!(travelled > 30.0 * roam.speed, "stuck near {start}");
        }
    }

    fn area(low: Vec3, high: Vec3, walk: bool) -> Roam {
        Roam {
            within: [low, high],
            speed: 0.4,
            turn: 120.0,
            rest: 4.0,
            walk,
            clear: 0.1,
            moving: None,
            resting: None,
        }
    }

    #[test]
    fn fish_stay_in_the_water_and_off_the_ground() {
        follow(area(Vec3::new(-2.8, 0.1, -1.3), Vec3::new(2.8, 0.8, 1.3), false), |at, ground| {
            assert!(at.y <= 0.8 && at.y >= (ground + 0.099).min(0.799), "at {at}, ground {ground}");
        });
    }

    #[test]
    fn walkers_stay_on_the_ground_and_out_of_the_water() {
        follow(area(Vec3::new(-2.8, 0.6, -1.3), Vec3::new(2.8, 3.0, 1.3), true), |at, ground| {
            assert!((at.y - ground).abs() < 0.001 && ground >= 0.6, "at {at}, ground {ground}");
        });
    }
}
