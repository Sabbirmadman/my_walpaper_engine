//! Takes animals out of the open scene and puts new ones in, while everything
//! else stays. They come last when a scene is built, and nothing depends on them.

use bevy::{
    ecs::{entity_disabling::Disabled, system::SystemState},
    platform::collections::HashMap,
    prelude::*,
};

use super::{Builder, Looks, Store, filling, shelf::Models};
use crate::{
    check::Tag,
    life::Pod,
    physics::Physics,
    roam::Roamer,
    scene::{Object, Scene},
    soil::Soil,
    solids,
    water::Pool,
};

/// The others hardly move on while new ones look for a place.
pub const MOMENT: f32 = 1e-4;

/// Whether nothing but animals, how much water there is, light, words and the
/// camera has changed.
pub fn only(before: &Scene, after: &Scene) -> bool {
    let rest = |scene: &Scene| {
        let water = filling::running(scene).map(|(i, ..)| i);
        let is_still = |(i, object): &(usize, &Object)| object.roam.is_none() && Some(*i) != water;
        let still: Vec<_> =
            scene.objects.iter().enumerate().filter(is_still).map(|(_, object)| object).collect();
        format!("{:?} {} {} {still:?}", scene.materials, scene.gravity, scene.day)
    };
    filling::fits(before, after) && rest(before) == rest(after)
}

/// How many copies of an object there are, with those that are not born yet.
fn count(object: &Object) -> usize {
    object.room()
}

/// Whether two objects are the same kind of animal, however many there are.
fn is_same(one: &Object, other: &Object) -> bool {
    let about = |object: &Object| {
        // Where animals start is up to them.
        let scatter = object.scatter.as_ref().map_or(([1.0; 2], 0), |scatter| (scatter.sizes, scatter.seed));
        format!("{scatter:?} {:?}", Object { scatter: None, ..object.clone() })
    };
    about(one) == about(other)
}

/// Objects by their name, and which one of that name it is.
fn named(scene: &Scene) -> HashMap<(&str, usize), usize> {
    let mut counts: HashMap<&str, usize> = HashMap::default();
    let mut named = HashMap::default();
    for (i, object) in scene.objects.iter().enumerate() {
        let count = counts.entry(&object.name).or_default();
        named.insert((&*object.name, *count), i);
        *count += 1;
    }
    named
}

/// What becomes of each object of the scene before: its number in the new one,
/// and how many copies stay.
fn stays(before: &Scene, after: &Scene) -> Vec<Option<(usize, usize)>> {
    let mut stays = vec![None; before.objects.len()];
    let now = named(after);
    for (name, i) in named(before) {
        let Some(&new) = now.get(&name) else { continue };
        let (old, new_one) = (&before.objects[i], &after.objects[new]);
        stays[i] = match (&old.roam, &new_one.roam) {
            (None, None) => Some((new, usize::MAX)),
            (Some(_), Some(_)) if is_same(old, new_one) => Some((new, count(old).min(count(new_one)))),
            _ => None,
        };
    }
    stays
}

/// Changes the animals of the open scene. The one after is as it is shown, cut
/// to the tank.
pub fn change(world: &mut World, before: &Scene, scene: &Scene) {
    let since = std::time::Instant::now();
    let Some(mut physics) = world.remove_resource::<Physics>() else { return };
    let stays = stays(before, scene);
    take_out(world, &mut physics, &stays);

    world.insert_resource(physics);

    let animals = scene.objects.iter().enumerate().filter(|(_, object)| object.roam.is_some());
    let new: Vec<_> = animals
        .map(|(i, object)| {
            let there = stays.iter().flatten().find(|(new, _)| *new == i).map_or(0, |(_, there)| *there);
            (object, there)
        })
        .filter(|(object, there)| *there < count(object))
        .collect();
    if !new.is_empty() {
        put_in(world, scene, new);
    }
    if crate::times::wanted() {
        eprintln!("@time {:.0} ms to open: only animals", since.elapsed().as_secs_f32() * 1000.0);
    }
}

/// Puts animals into the open scene. Of each kind, some may be there already.
pub fn put_in(world: &mut World, scene: &Scene, new: Vec<(&Object, usize)>) {
    let Some(physics) = world.remove_resource::<Physics>() else { return };
    let mut builder = Builder::new(scene, physics);
    builder.pool = world.remove_resource::<Pool>().unwrap_or_default();
    builder.soil = world.remove_resource::<Soil>();
    builder.models = world.remove_resource::<Models>().unwrap_or_default();
    builder.read_models(new.iter().map(|(object, _)| *object));
    let mut looks = Looks::new(scene, world);
    let mut state = SystemState::<(Commands, Store)>::new(world);
    if let Ok((mut commands, mut store)) = state.get_mut(world) {
        for (object, there) in new {
            let places = builder.places(object, &mut solids::Solids::default());
            builder.set_free(&mut commands, object, places, there);
        }
        for step in builder.steps {
            step(&mut commands, &mut store, &mut looks);
        }
    }
    state.apply(world);
    world.insert_resource(looks.look);
    world.insert_resource(looks.shelf);
    if let Some(soil) = builder.soil {
        world.insert_resource(soil);
    }
    world.insert_resource(builder.pool);
    world.insert_resource(builder.physics);
    world.insert_resource(builder.models);
}

/// Removes the animals that don't stay, and tells the others their new numbers.
fn take_out(world: &mut World, physics: &mut Physics, stays: &[Option<(usize, usize)>]) {
    let mut gone = Vec::new();
    for (mut tag, carrier) in
        world.query_filtered::<(&mut Tag, Option<&ChildOf>), Allow<Disabled>>().iter_mut(world)
    {
        match stays.get(tag.object).copied().flatten() {
            Some((object, there)) if tag.nth < there => {
                if tag.object != object {
                    tag.object = object;
                }
            }
            _ => gone.extend(carrier.map(ChildOf::parent)),
        }
    }
    for animal in gone {
        let Some(roamer) = world.get::<Roamer>(animal) else { continue };
        let (body, caught) = (roamer.body, roamer.hunting.holds);
        // What it was eating is gone all the same, and another comes later.
        if let Some(mut prey) = caught.and_then(|prey| world.get_mut::<Roamer>(prey)) {
            prey.leave(physics);
        }
        world.despawn(animal);
        physics.remove(body);
        let eggs: Vec<_> = world
            .query::<(Entity, &Pod)>()
            .iter(world)
            .filter(|(_, pod)| pod.of == animal)
            .map(|(egg, _)| egg)
            .collect();
        for egg in eggs {
            world.despawn(egg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::Kind;

    const STONE: &str = r#"{"name": "stone", "shape": {"type": "sphere", "radius": 1}}"#;

    fn scene(objects: &[&str]) -> Scene {
        let objects = objects.join(",");
        Scene::parse(&format!(
            r#"{{"name": "Test", "camera": {{"position": [0, 1, 5], "target": [0, 0, 0]}}, "objects": [{objects}]}}"#
        ))
        .unwrap()
    }

    fn flies(count: usize, speed: f32) -> String {
        format!(
            r#"{{"name": "flies", "shape": {{"type": "sphere", "radius": 0.02}},
                "scatter": {{"count": {count}, "area": [1, 1], "seed": 4}},
                "roam": {{"within": [[-1, 1, -1], [1, 2, 1]], "speed": {speed}}}}}"#
        )
    }

    #[test]
    fn a_change_of_animals_leaves_the_rest_alone() {
        let before = scene(&[STONE, &flies(3, 1.0)]);
        assert!(only(&before, &scene(&[STONE])));
        assert!(only(&before, &scene(&[&flies(9, 2.0), STONE])));
        let larger = STONE.replace(": 1}", ": 2}");
        assert!(!only(&before, &scene(&[&larger, &flies(3, 1.0)])));
        assert!(!only(&before, &scene(&[&flies(3, 1.0)])));
        let mut longer = scene(&[STONE, &flies(3, 1.0)]);
        longer.day *= 2.0;
        assert!(!only(&before, &longer), "the clock is set when a scene is built");
    }

    #[test]
    fn those_that_stay_are_told_from_those_that_go() {
        let before = scene(&[&flies(3, 1.0), STONE]);
        assert_eq!(stays(&before, &scene(&[STONE])), [None, Some((0, usize::MAX))]);
        assert_eq!(stays(&before, &scene(&[STONE, &flies(2, 1.0)])), [Some((1, 2)), Some((0, usize::MAX))]);
        assert_eq!(stays(&before, &scene(&[&flies(7, 1.0), STONE]))[0], Some((0, 3)));
        // One that flies faster is another animal.
        assert_eq!(stays(&before, &scene(&[&flies(3, 2.0), STONE]))[0], None);
        // One on its own is the first of many.
        let one = flies(1, 1.0).replace(r#""scatter": {"count": 1, "area": [1, 1], "seed": 4},"#, "");
        let more = flies(5, 1.0).replace(r#", "seed": 4"#, "");
        assert_eq!(stays(&scene(&[&one]), &scene(&[&more])), [Some((0, 1))]);
    }

    #[test]
    fn a_hunter_that_is_taken_out_lets_go_of_its_prey() {
        let scene = scene(&[&flies(2, 1.0)]);
        let roam = scene.objects[0].roam.as_ref().unwrap();
        let mut physics = Physics::new(10.0);
        let mut world = World::new();
        let mut add = |object: usize| {
            let mut around =
                crate::roam::Around { physics: &mut physics, soil: None, pool: &mut Pool::default() };
            let roamer = Roamer::new(roam, Vec3::splat(0.1), &mut around, object as u32);
            let carrier = world.spawn(roamer).id();
            let tag = Tag { object, nth: 0, name: "one".into(), copy: 1, kind: Kind::Walker, part_of: None };
            world.spawn((tag, ChildOf(carrier)));
            carrier
        };
        let (hunter, prey) = (add(0), add(1));
        world.get_mut::<Roamer>(prey).unwrap().hold(&mut physics);
        world.get_mut::<Roamer>(hunter).unwrap().hunting.holds = Some(prey);
        take_out(&mut world, &mut physics, &[None, Some((0, 1))]);
        assert!(world.get_entity(hunter).is_err());
        assert!(world.get::<Roamer>(prey).unwrap().is_away(), "it would hang in the air for ever");
        assert_eq!(world.query::<&Tag>().iter(&world).map(|tag| tag.object).collect::<Vec<_>>(), [0]);
        assert_eq!(physics.world.bodies.len(), 1);
    }
}
