//! A place to try things out. Any object or animal from `assets/sandbox.json`
//! can be put into the open scene, carried around, turned and taken away, while
//! everything that is already there goes on living.
//!
//! What was put into a scene whose name starts with "sandbox" is still there
//! when it is opened again.

use std::{collections::HashSet, path::PathBuf};

use bevy::prelude::*;
use rapier3d::prelude::{ColliderHandle, Pose, Ray, RigidBodyHandle};
use serde::Deserialize;

use crate::{
    fall::Falling,
    library,
    physics::{ANIMAL, FIXED, LOOSE, Physics, filter},
    roam::Roamer,
    scene::{Object, Shape},
    soil::Soil,
    water::Pool,
    world::{self, Open, PartOfScene},
};

/// What someone wants. Places are parts of the picture, from 0 to 1.
#[derive(Clone, Debug, PartialEq)]
pub enum Want {
    Put {
        name: String,
        at: Vec2,
        /// Comes from above and can be pushed, if it isn't an animal.
        falls: bool,
    },
    /// Picks up what is there, and then takes it along.
    Grab(Vec2),
    Carry(Vec2),
    Drop,
    /// Turns what is there by some degrees.
    Turn(Vec2, f32),
    Take(Vec2),
    /// Lets a few drops of water fall there.
    Water(Vec2),
    Clear,
    /// How fast time goes: 0 stops it.
    Time(f32),
    /// Lets the camera go along with the animal there.
    Follow(Vec2),
}

impl Want {
    /// From a line like `put 0.5 0.6 Tree frog`.
    pub fn read(line: &str) -> Option<Self> {
        let (command, rest) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        let mut words = rest.splitn(3, ' ');
        let mut number = || words.next()?.parse::<f32>().ok().filter(|n| n.is_finite());
        Some(match command {
            "put" | "throw" => {
                let at = Vec2::new(number()?, number()?);
                Self::Put { name: words.next()?.trim().into(), at, falls: command == "throw" }
            }
            "grab" => Self::Grab(Vec2::new(number()?, number()?)),
            "carry" => Self::Carry(Vec2::new(number()?, number()?)),
            "drop" => Self::Drop,
            "turn" => Self::Turn(Vec2::new(number()?, number()?), number()?),
            "take" => Self::Take(Vec2::new(number()?, number()?)),
            "water" => Self::Water(Vec2::new(number()?, number()?)),
            "clear" => Self::Clear,
            "time" => Self::Time(number()?.clamp(0.0, 3.0)),
            "follow" => Self::Follow(Vec2::new(number()?, number()?)),
            _ => return None,
        })
    }
}

/// Where something lives, which says where it can be put.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Lives {
    Land,
    Water,
    Air,
    /// It doesn't live.
    Still,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
struct Entry {
    label: String,
    /// The heading it stands under. Only the live page needs it.
    #[expect(dead_code, reason = "keeps mistakes in the file from going unnoticed")]
    group: String,
    lives: Lives,
    thing: Object,
}

/// Something that was put into the scene.
struct Thing {
    label: String,
    falls: bool,
    /// Whether something has to be under it, and how fast it drops if there
    /// isn't.
    needs_ground: bool,
    drops: f32,
    /// How far its origin is above the spot it was put on.
    sunk: f32,
    /// The way it was made, and how it is moved and turned since.
    home: Transform,
    now: Transform,
    entities: Vec<(Entity, Transform)>,
    bodies: Vec<RigidBodyHandle>,
    /// Those that belong to no body.
    colliders: Vec<ColliderHandle>,
    /// Its leaves, by their numbers.
    leaves: std::ops::Range<usize>,
    animal: Option<Entity>,
    /// Middle and size of a plant, which has no body to point at.
    soft: Option<(Vec3, f32)>,
}

#[derive(Resource, Default)]
pub struct Sandbox {
    pub wants: Vec<Want>,
    things: Vec<Thing>,
    /// Which one is being carried.
    carried: Option<usize>,
    list: Vec<Entry>,
    /// The version of the scene that `things` are in.
    scene: u32,
    /// The animal that the camera should go along with, for whoever moves that.
    pub follow: Option<Entity>,
    /// Whether it still has to come near to it.
    pub nears: bool,
}

pub struct SandboxPlugin;

impl Plugin for SandboxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Sandbox>().add_systems(Update, obey.after(crate::nature::live));
    }
}

/// Everything there is to choose from.
fn list() -> Result<Vec<Entry>, String> {
    let text = std::fs::read_to_string("assets/sandbox.json").map_err(|error| error.to_string())?;
    serde_json::from_str(&text).map_err(|error| format!("assets/sandbox.json: {error}"))
}

fn obey(world: &mut World) {
    let Some(open) = world.get_resource::<Open>() else { return };
    let (version, file) = (open.version, kept_in(&open.file));
    let (wants, same) = {
        let sandbox = world.resource::<Sandbox>();
        (sandbox.wants.clone(), sandbox.scene == version)
    };
    if wants.is_empty() && same && world.resource::<Sandbox>().things.is_empty() {
        return;
    }
    let Some(mut sandbox) = world.remove_resource::<Sandbox>() else { return };
    sandbox.wants.clear();
    if !same {
        // All that was in the old scene is gone with it.
        sandbox.scene = version;
        sandbox.things.clear();
        sandbox.carried = None;
        sandbox.follow = None;
        if let Some(file) = &file {
            sandbox.bring_back(world, file);
        }
    }
    for want in wants {
        let changed = !matches!(want, Want::Carry(_) | Want::Grab(_) | Want::Time(_) | Want::Follow(_));
        if let Err(problem) = sandbox.fulfil(world, want) {
            eprintln!("@note {problem}");
        }
        if changed && let Some(file) = &file {
            sandbox.keep(world, file);
        }
    }
    let has_dropped = sandbox.drop_down(world);
    if has_dropped && let Some(file) = &file {
        sandbox.keep(world, file);
    }
    world.insert_resource(sandbox);
}

/// The file beside a sandbox that remembers what was put into it.
fn kept_in(scene: &std::path::Path) -> Option<PathBuf> {
    let is_sandbox = scene.file_name()?.to_str()?.starts_with("sandbox");
    is_sandbox.then(|| scene.with_extension("things"))
}

impl Sandbox {
    /// Nothing hangs in the air when what it stood on is gone. Says whether
    /// something has just come down.
    fn drop_down(&mut self, world: &mut World) -> bool {
        let seconds = world.resource::<Time<Virtual>>().delta_secs().min(0.05);
        let mut has_landed = false;
        for (i, thing) in self.things.iter_mut().enumerate() {
            if !thing.needs_ground || self.carried == Some(i) {
                continue;
            }
            let spot = thing.is_at(world);
            let Some(physics) = world.get_resource::<Physics>() else { return false };
            let from = spot + Vec3::Y * 0.05;
            let Some(ground) = physics.below_other(from, 20.0, &thing.colliders) else { continue };
            let left = spot.y - ground;
            if left < 0.004 {
                thing.drops = 0.0;
                continue;
            }
            thing.drops += physics.gravity() * seconds;
            let step = (thing.drops * seconds).min(left);
            has_landed |= step == left;
            thing.now.translation.y -= step;
            thing.follow(world);
        }
        has_landed
    }

    fn fulfil(&mut self, world: &mut World, want: Want) -> Result<(), String> {
        match want {
            Want::Put { name, at, falls } => {
                let (from, way) = sight(world, at).ok_or("The camera isn't ready yet.")?;
                let (spot, _) = surface(world, from, way).ok_or("Click on the ground, inside the tank.")?;
                let turn = world.resource::<Time<Real>>().elapsed_secs() * 97.0 % 360.0;
                self.put(world, &name, spot, turn, falls)
            }
            Want::Grab(at) => {
                let which = self.at(world, at).ok_or("There is nothing here that was put in.")?;
                self.carried = Some(which);
                self.things[which].enable(world, false);
                Ok(())
            }
            Want::Carry(at) => {
                let Some(which) = self.carried else { return Ok(()) };
                let Some((from, way)) = sight(world, at) else { return Ok(()) };
                if let Some((spot, _)) = surface(world, from, way) {
                    self.things[which].carry(world, spot);
                }
                Ok(())
            }
            Want::Drop => {
                if let Some(which) = self.carried.take() {
                    self.things[which].let_go(world);
                }
                Ok(())
            }
            Want::Turn(at, degrees) => {
                let which = self.at(world, at).ok_or("There is nothing here that was put in.")?;
                self.things[which].turn(world, degrees);
                Ok(())
            }
            Want::Take(at) => {
                let which = self.at(world, at).ok_or("There is nothing here that was put in.")?;
                self.carried = None;
                self.things.remove(which).remove(world);
                Ok(())
            }
            Want::Water(at) => {
                let (from, way) = sight(world, at).ok_or("The camera isn't ready yet.")?;
                let ground = surface(world, from, way).map(|(spot, _)| spot);
                // Onto the leaves that were clicked, not the ground behind them.
                let far = ground.map_or(12.0, |spot| spot.distance(from));
                let leaf = world.get_resource::<Physics>().and_then(|physics| {
                    let steps = (0..(far / 0.03) as u32).map(|i| from + way * (i as f32 * 0.03));
                    steps.into_iter().find(|&at| physics.leaves.thick(at) > 0.0)
                });
                let spot = leaf.or(ground).ok_or("Click on the ground or a plant, inside the tank.")?;
                let top = world.get_resource::<Physics>().and_then(|physics| physics.inside.as_ref());
                let most = top.map_or(2.0, |inside| inside.high.y - spot.y - 0.1);
                world.resource_mut::<Falling>().drip(spot, most);
                Ok(())
            }
            Want::Clear => {
                self.carried = None;
                for thing in self.things.drain(..) {
                    thing.remove(world);
                }
                Ok(())
            }
            Want::Time(speed) => {
                let mut time = world.resource_mut::<Time<Virtual>>();
                if speed > 0.0 {
                    time.unpause();
                    time.set_relative_speed(speed);
                } else {
                    time.pause();
                }
                Ok(())
            }
            Want::Follow(at) => {
                self.follow = self.at(world, at).and_then(|which| self.things[which].animal);
                self.nears = true;
                self.follow.map(|_| ()).ok_or_else(|| "Click on an animal to go along with it.".into())
            }
        }
    }

    fn put(
        &mut self,
        world: &mut World,
        name: &str,
        spot: Vec3,
        turn: f32,
        falls: bool,
    ) -> Result<(), String> {
        if self.list.is_empty() {
            self.list = list()?;
        }
        let entry = self.list.iter().find(|entry| entry.label.eq_ignore_ascii_case(name));
        let entry = entry.ok_or_else(|| format!("There is no \"{name}\" to put in."))?.clone();
        let mut object = entry.thing;
        let mut at = Transform { scale: object.scale.into(), ..default() };
        let mut size = 0.0;
        if let Some(roam) = &mut object.roam {
            // An animal can go wherever its kind can live.
            let range = range(world, entry.lives, spot).ok_or("It needs water. Put it into a pool.")?;
            roam.within = range;
        } else {
            let falls = falls && !object.floats;
            object.loose = falls;
            at.rotation = Quat::from_rotation_y(turn.to_radians());
            let (low, high) = extent(&object).ok_or("Its model can't be read.")?;
            size = ((high - low) * at.scale).max_element();
            at.translation = spot;
            at.translation.y = if falls {
                spot.y + 0.7 - low.y * at.scale.y
            } else if object.floats {
                spot.y
            } else {
                stands_at(world, spot, low * at.scale, high * at.scale)
            };
        }
        let before = Census::of(world);
        world::add(world, &object, at);
        let new = before.new(world);
        let animal =
            new.entities.iter().map(|&(entity, _)| entity).find(|&e| world.get::<Roamer>(e).is_some());
        let is_soft = new.bodies.is_empty() && new.colliders.is_empty();
        let thing = Thing {
            label: entry.label,
            falls,
            needs_ground: animal.is_none() && !falls && !object.floats,
            sunk: if falls { 0.0 } else { at.translation.y - spot.y },
            home: at,
            now: at,
            soft: is_soft.then_some((at.translation + Vec3::Y * size * 0.3, size)),
            animal,
            ..new
        };
        if let Some(animal) = animal {
            // It is let go a little above, and lands on its feet.
            let up = if entry.lives == Lives::Air { 0.5 } else { 0.0 };
            place(world, animal, spot + Vec3::Y * up);
        }
        self.things.push(thing);
        settle(world);
        Ok(())
    }

    /// The thing that is seen at a place in the picture.
    fn at(&self, world: &mut World, at: Vec2) -> Option<usize> {
        let (from, way) = sight(world, at)?;
        let physics = world.get_resource::<Physics>()?;
        let hit = first(physics, from, way, FIXED | LOOSE | ANIMAL);
        let ground = world.get_resource::<Soil>().and_then(|soil| soil.met(from, way, 60.0));
        let far = hit.map_or(f32::MAX, |(_, far)| far).min(ground.unwrap_or(f32::MAX));
        // What is behind the ground can't be seen.
        let hit = hit.filter(|&(_, found)| found <= far + 0.03);
        // Leaves are in front of the ground they grow on.
        let soft = |thing: &Thing| {
            let (middle, size) = thing.soft?;
            let along = (middle - from).dot(way);
            let beside = (from + way * along).distance(middle);
            (beside < size * 0.4 && along - size * 0.5 < far).then_some(beside / size)
        };
        let solid = hit.and_then(|(collider, _)| {
            let body = physics.world.colliders.get(collider).and_then(|collider| collider.parent());
            self.things.iter().position(|thing| {
                thing.colliders.contains(&collider) || body.is_some_and(|body| thing.bodies.contains(&body))
            })
        });
        // Small and quick ones are hard to hit.
        let animal = || {
            let near = self.things.iter().enumerate().filter_map(|(i, thing)| {
                let roamer = world.get::<Roamer>(thing.animal?)?;
                let away = physics.body(roamer.body).translation() - from;
                let along = away.dot(way);
                let beside = (away - way * along).length();
                (beside < roamer.length() * 0.7 + 0.08 && along < far + 0.15).then_some((i, beside))
            });
            near.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
        };
        solid.filter(|&i| self.things[i].animal.is_some()).or_else(animal).or(solid).or_else(|| {
            let near = self.things.iter().enumerate().filter_map(|(i, thing)| Some((i, soft(thing)?)));
            near.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
        })
    }

    /// Writes down what is where, so that it is there again next time.
    fn keep(&self, world: &World, file: &PathBuf) {
        let mut text = String::new();
        for thing in &self.things {
            let at = thing.is_at(world);
            let turn = (thing.now.rotation * Vec3::Z).xz();
            let turn = turn.x.atan2(turn.y).to_degrees();
            let kind = if thing.falls { "throw" } else { "put" };
            text += &format!("{kind}\t{:.4}\t{:.4}\t{:.4}\t{turn:.1}\t{}\n", at.x, at.y, at.z, thing.label);
        }
        if let Err(error) = std::fs::write(file, text) {
            eprintln!("@note The sandbox can't be kept: {error}");
        }
    }

    fn bring_back(&mut self, world: &mut World, file: &PathBuf) {
        let Ok(text) = std::fs::read_to_string(file) else { return };
        for (kind, at, turn, label) in text.lines().filter_map(kept) {
            if let Err(problem) = self.put(world, label, at, turn, kind == "throw") {
                eprintln!("@note {label}: {problem}");
            }
        }
    }
}

/// One line of the file that remembers.
fn kept(line: &str) -> Option<(&str, Vec3, f32, &str)> {
    let words: Vec<_> = line.split('\t').collect();
    let &[kind, x, y, z, turn, label] = words.as_slice() else { return None };
    let number = |word: &str| word.parse::<f32>().ok().filter(|n| n.is_finite());
    Some((kind, Vec3::new(number(x)?, number(y)?, number(z)?), number(turn)?, label))
}

impl Thing {
    /// Where it stands. An animal may have gone somewhere else.
    fn is_at(&self, world: &World) -> Vec3 {
        if let Some(body) =
            self.animal.and_then(|animal| world.get::<Roamer>(animal)).map(|animal| animal.body)
            && let Some(physics) = world.get_resource::<Physics>()
        {
            return physics.body(body).translation();
        }
        let place = self.animal.or_else(|| self.entities.first().map(|&(entity, _)| entity));
        match place.and_then(|entity| world.get::<Transform>(entity)) {
            Some(place) if self.animal.is_some() || self.falls => place.translation,
            _ => self.now.translation - Vec3::Y * self.sunk,
        }
    }

    /// While it is carried, nothing bumps into it.
    fn enable(&self, world: &mut World, on: bool) {
        if self.animal.is_some() {
            return;
        }
        let Some(mut physics) = world.get_resource_mut::<Physics>() else { return };
        for &body in &self.bodies {
            physics.body_mut(body).set_enabled(on);
        }
        for &collider in &self.colliders {
            if let Some(collider) = physics.world.colliders.get_mut(collider) {
                collider.set_enabled(on);
            }
        }
    }

    fn carry(&mut self, world: &mut World, spot: Vec3) {
        if let Some(animal) = self.animal {
            if let Some(mut roamer) = world.get_mut::<Roamer>(animal) {
                roamer.carry(Some(spot + Vec3::Y * 0.35));
            }
            return;
        }
        self.now.translation = spot + Vec3::Y * if self.falls { 0.4 } else { self.sunk };
        self.follow(world);
    }

    /// Moves its bodies and pictures to where it should be now.
    fn follow(&mut self, world: &mut World) {
        let by = self.now.compute_affine() * self.home.compute_affine().inverse();
        let (_, turn, along) = by.to_scale_rotation_translation();
        if let Some(mut physics) = world.get_resource_mut::<Physics>() {
            for &body in &self.bodies {
                let pose = Pose::from_parts(self.now.translation, self.now.rotation);
                physics.body_mut(body).set_position(pose, true);
            }
            for &collider in &self.colliders {
                if let Some(collider) = physics.world.colliders.get_mut(collider) {
                    collider.set_position(Pose::from_parts(along, turn));
                }
            }
            for plant in self.leaves.clone() {
                physics.leaves.put(plant, self.now);
            }
        }
        for &(entity, home) in &self.entities {
            if let Some(mut place) = world.get_mut::<Transform>(entity) {
                *place = Transform::from_matrix((by * home.compute_affine()).into());
            }
        }
        if let Some((middle, _)) = &mut self.soft {
            *middle = self.now.translation + Vec3::Y * (middle.y - self.now.translation.y).clamp(0.0, 0.5);
        }
        settle(world);
    }

    fn let_go(&mut self, world: &mut World) {
        self.enable(world, true);
        if let Some(animal) = self.animal
            && let Some(mut roamer) = world.get_mut::<Roamer>(animal)
        {
            roamer.carry(None);
        }
        if let Some(mut physics) = world.get_resource_mut::<Physics>() {
            for &body in &self.bodies {
                physics.body_mut(body).set_linvel(Vec3::ZERO, true);
            }
            // Whatever lay on it falls down.
            physics.world.wake_up_all(true);
        }
        settle(world);
    }

    fn turn(&mut self, world: &mut World, degrees: f32) {
        let turn = Quat::from_rotation_y(degrees.to_radians());
        if let Some(animal) = self.animal {
            if let Some(mut roamer) = world.get_mut::<Roamer>(animal) {
                roamer.facing = turn * roamer.facing;
            }
            return;
        }
        if self.falls {
            // It has rolled since, so it starts from how it lies.
            self.now.translation = self.is_at(world);
        }
        self.now.rotation = turn * self.now.rotation;
        self.follow(world);
    }

    fn remove(self, world: &mut World) {
        for (entity, _) in self.entities {
            if let Ok(entity) = world.get_entity_mut(entity) {
                entity.despawn();
            }
        }
        if let Some(mut physics) = world.get_resource_mut::<Physics>() {
            for body in self.bodies {
                physics.world.remove_body(body);
            }
            for collider in self.colliders {
                physics.world.remove_collider(collider);
            }
            for plant in self.leaves {
                physics.leaves.remove(plant);
            }
            physics.world.wake_up_all(true);
        }
        settle(world);
    }
}

/// What there was before something was put in, to find out what is new.
struct Census {
    entities: HashSet<Entity>,
    bodies: HashSet<RigidBodyHandle>,
    colliders: HashSet<ColliderHandle>,
    leaves: usize,
}

impl Census {
    fn of(world: &mut World) -> Self {
        let entities = world.query_filtered::<Entity, With<PartOfScene>>().iter(world).collect();
        let physics = world.get_resource::<Physics>();
        Self {
            entities,
            bodies: physics.into_iter().flat_map(|p| p.world.bodies.iter().map(|(body, _)| body)).collect(),
            colliders: physics
                .into_iter()
                .flat_map(|p| p.world.colliders.iter().map(|(one, _)| one))
                .collect(),
            leaves: physics.map_or(0, |physics| physics.leaves.plants()),
        }
    }

    fn new(&self, world: &mut World) -> Thing {
        let mut all = world.query_filtered::<(Entity, &Transform), With<PartOfScene>>();
        let entities =
            all.iter(world).filter(|(one, _)| !self.entities.contains(one)).map(|(e, at)| (e, *at)).collect();
        let (mut bodies, mut colliders) = (Vec::new(), Vec::new());
        let mut leaves = 0..0;
        if let Some(physics) = world.get_resource::<Physics>() {
            leaves = self.leaves..physics.leaves.plants();
            let world = &physics.world;
            bodies.extend(world.bodies.iter().map(|(body, _)| body).filter(|one| !self.bodies.contains(one)));
            let alone = world.colliders.iter().filter(|(_, collider)| collider.parent().is_none());
            colliders.extend(alone.map(|(one, _)| one).filter(|one| !self.colliders.contains(one)));
        }
        Thing {
            label: String::new(),
            falls: false,
            sunk: 0.0,
            home: Transform::IDENTITY,
            now: Transform::IDENTITY,
            entities,
            bodies,
            colliders,
            leaves,
            needs_ground: false,
            drops: 0.0,
            animal: None,
            soft: None,
        }
    }
}

/// Lets rays and animals meet things where they are now, even if time stands
/// still. Only looking for contacts would leave them out of Rapier's books, so
/// this is a real step, just far too short for anything to move.
fn settle(world: &mut World) {
    if let Some(mut physics) = world.get_resource_mut::<Physics>() {
        physics.step(1e-5);
    }
}

/// From where and which way one looks at a place in the picture.
fn sight(world: &mut World, at: Vec2) -> Option<(Vec3, Vec3)> {
    let mut cameras = world.query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>();
    let (camera, place) = cameras.iter(world).next()?;
    let size = camera.logical_viewport_size()?;
    let ray = camera.viewport_to_world(place, at * size).ok()?;
    Some((ray.origin, ray.direction.into()))
}

/// The first thing that a line of sight meets.
fn first(
    physics: &Physics,
    from: Vec3,
    way: Vec3,
    with: rapier3d::prelude::Group,
) -> Option<(ColliderHandle, f32)> {
    physics.world.query_pipeline_with_filter(filter(with)).cast_ray(&Ray::new(from, way), 100.0, true)
}

/// The ground, stone or wood that is seen there, inside of the tank.
fn surface(world: &World, from: Vec3, way: Vec3) -> Option<(Vec3, Vec3)> {
    let physics = world.get_resource::<Physics>()?;
    let mut from = from;
    for _ in 0..12 {
        let (far, up) = physics.touch(from, way, 100.0, FIXED | LOOSE).unwrap_or((100.0, Vec3::Y));
        // The physics engine misses the ground from some angles.
        let soil = world.get_resource::<Soil>().and_then(|soil| soil.met(from, way, 60.0));
        let far = soil.map_or(far, |soil| soil.min(far));
        if far >= 100.0 {
            return None;
        }
        let at = from + way * far;
        let is_inside = physics
            .inside
            .is_none_or(|inside| at.cmpge(inside.low - 0.02).all() && at.cmple(inside.high + 0.02).all());
        if is_inside {
            return Some((on_top(world, physics, at), up));
        }
        // A table or a lamp in front of the tank.
        from = at + way * 0.02;
    }
    None
}

/// Someone who points at the cut side of the ground means the ground above it.
fn on_top(world: &World, physics: &Physics, at: Vec3) -> Vec3 {
    let Some(soil) = world.get_resource::<Soil>() else { return at };
    if at.y > soil.height(at.x, at.z) - 0.03 {
        return at;
    }
    // With some room to the glass.
    let at = physics.inside.map_or(at, |inside| {
        at.clamp((inside.low + 0.25).with_y(f32::MIN), (inside.high - 0.25).with_y(f32::MAX))
    });
    at.with_y(soil.height(at.x, at.z))
}

/// Where an animal of this kind can go, if there is such a place here.
fn range(world: &World, lives: Lives, spot: Vec3) -> Option<[Vec3; 2]> {
    let physics = world.get_resource::<Physics>()?;
    let soil = world.get_resource::<Soil>();
    let pool = world.get_resource::<Pool>()?;
    let (low, high) = physics.inside.map_or((spot - 2.0, spot + 2.0), |inside| (inside.low, inside.high));
    let (low, high) = (low + Vec3::new(0.12, 0.0, 0.12), high - Vec3::new(0.12, 0.15, 0.12));
    let (mut wet_low, mut wet_high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for x in 0..24 {
        for z in 0..24 {
            let at = low.lerp(high, 0.0) + (high - low) * Vec3::new(x as f32, 0.0, z as f32) / 23.0;
            let ground = soil.map_or(low.y, |soil| soil.height(at.x, at.z));
            if let Some(level) = pool.level(at.x, at.z).filter(|level| level - ground > 0.15) {
                wet_low = wet_low.min(at.with_y(ground));
                wet_high = wet_high.max(at.with_y(level));
            }
        }
    }
    let level = wet_high.y;
    match lives {
        Lives::Water if level.is_finite() => Some([wet_low, wet_high]),
        Lives::Water => None,
        Lives::Air => Some([low.with_y(level.max(spot.y.min(high.y - 0.8)) + 0.25), high]),
        // Dry ground only.
        _ => Some([low.with_y(if level.is_finite() { level + 0.02 } else { low.y - 0.2 }), high]),
    }
}

/// The lowest and highest corner of a model's piece.
fn extent(object: &Object) -> Option<(Vec3, Vec3)> {
    let Shape::Model { file, parts, .. } = &object.shape else { return None };
    let pieces = library::pieces(file).ok()?;
    let piece = parts.first().map_or_else(|| pieces.values().next(), |part| pieces.get(part))?;
    Some((piece.low, piece.high))
}

/// How high something has to stand so that no side of it hangs in the air.
fn stands_at(world: &World, spot: Vec3, low: Vec3, high: Vec3) -> f32 {
    let Some(physics) = world.get_resource::<Physics>() else { return spot.y };
    let half = (high - low).xz().min_element() * 0.3;
    let lowest = [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y]
        .into_iter()
        .filter_map(|way| {
            let at = spot + Vec3::new(way.x, 0.0, way.y) * half + Vec3::Y * 0.3;
            Some(physics.below(at, 1.0, FIXED)?.height)
        })
        .fold(spot.y, f32::min);
    // Not so deep that little of it is left to see.
    lowest.max(spot.y - (high.y - low.y) * 0.35) - low.y.min(0.0)
}

/// Lets go of an animal at a place.
fn place(world: &mut World, animal: Entity, spot: Vec3) {
    let Some(mut physics) = world.remove_resource::<Physics>() else { return };
    let world_height = world.get_resource::<Soil>().map(|soil| soil.height(spot.x, spot.z));
    let level = world.get_resource::<Pool>().and_then(|pool| pool.level(spot.x, spot.z));
    if let Some(mut roamer) = world.get_mut::<Roamer>(animal) {
        // Never into the ground.
        let ground = world_height.unwrap_or(spot.y);
        let mut at = spot.with_y(spot.y.max(ground)) + Vec3::Y * roamer.build.radius * 1.5;
        if !roamer.on_foot()
            && let Some(level) = level.filter(|&level| level > spot.y && !flies(&roamer))
        {
            at.y = spot.y.midpoint(level);
        }
        roamer.put(&mut physics, at);
    }
    world.insert_resource(physics);
}

fn flies(roamer: &Roamer) -> bool {
    roamer.moves() == "flies"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Roam;

    #[test]
    fn commands_are_understood() {
        let put = |falls| Want::Put { name: "Tree frog".into(), at: Vec2::new(0.5, 0.25), falls };
        assert_eq!(Want::read("put 0.5 0.25 Tree frog"), Some(put(false)));
        assert_eq!(Want::read("throw 0.5 0.25 Tree frog"), Some(put(true)));
        assert_eq!(Want::read("turn 0.1 0.2 30"), Some(Want::Turn(Vec2::new(0.1, 0.2), 30.0)));
        assert_eq!(Want::read("time 0"), Some(Want::Time(0.0)));
        for wrong in ["put 0.5 Tree frog", "turn 0.1 0.2", "take", "grab x y", "dance"] {
            assert_eq!(Want::read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn everything_in_the_list_can_be_made() {
        let list = list().unwrap();
        assert!(list.len() > 60);
        let mut names = HashSet::new();
        for entry in &list {
            assert!(names.insert(&entry.label), "\"{}\" is there twice", entry.label);
            assert_eq!(entry.lives == Lives::Still, entry.thing.roam.is_none(), "{}", entry.label);
            if entry.lives == Lives::Still {
                assert!(extent(&entry.thing).is_some(), "{} has no such model", entry.label);
            } else {
                let Shape::Model { file, .. } = &entry.thing.shape else { panic!("{}", entry.label) };
                let about = library::animations(file);
                let Some(Roam { moving, resting, .. }) = &entry.thing.roam else { continue };
                for name in moving.iter().chain(resting) {
                    assert!(about.contains(name), "{} can't {name}", entry.label);
                }
            }
        }
    }

    #[test]
    fn what_is_kept_can_be_read_again() {
        let line = "throw\t0.5000\t-1.2500\t2.0000\t33.0\tMossy rock 2";
        assert_eq!(kept(line), Some(("throw", Vec3::new(0.5, -1.25, 2.0), 33.0, "Mossy rock 2")));
        assert_eq!(kept("put\t1\t2\tFern"), None);
    }
}
