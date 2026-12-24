//! Lets the water of the open scene in or out, while everything else stays.
//! This only says how much there should be. How it comes and goes is up to the
//! water itself (`water.rs`).

use bevy::{ecs::system::SystemState, light::NotShadowCaster, prelude::*};

use super::{PartOfScene, Store, basin_of, first_water, stones, water_material};
use crate::{
    materials::{SceneLook, SurfaceMaterial, WaterMaterial},
    nature::Drawn,
    pace::Pace,
    physics::Physics,
    relief::Relief,
    scene::{self, Object, Scene, Shape},
    soil::Soil,
    tide::Tide,
    water::{Basin, Pool},
};

/// What belongs to the running water, and goes with it.
#[derive(Component, Clone, Copy)]
pub struct PartOfPool;

/// The water that runs: the first that stands on its own.
pub fn running(scene: &Scene) -> Option<(usize, &Object, &scene::Water)> {
    scene.objects.iter().enumerate().find_map(|(i, object)| match &object.shape {
        Shape::Water(water) if object.scatter.is_none() => Some((i, object, water)),
        _ => None,
    })
}

/// Whether the water of one scene can become that of the other by coming and
/// going. In another place it would be another pool.
pub fn fits(before: &Scene, after: &Scene) -> bool {
    let (Some((_, one, old)), Some((_, other, new))) = (running(before), running(after)) else { return true };
    one.position == other.position && old.size.xz() == new.size.xz() && old.round == new.round
}

/// Whether there is anything to do.
pub fn differs(before: &Scene, after: &Scene) -> bool {
    let about = |scene| running(scene).map(|(_, object, water)| format!("{} {water:?}", object.position));
    about(before) != about(after)
}

/// Tells the pool how much water there should be from now on.
pub fn change(world: &mut World, scene: &Scene) {
    let found = running(scene);
    let basin = found.map(|(_, object, water)| basin_of(object, water, scene.gravity));
    let has_surface = world.get_resource::<Drawn>().is_some_and(|drawn| drawn.surface.is_some());
    let Some(mut pool) = world.get_resource_mut::<Pool>() else { return };
    let Some((basin, (_, object, water))) = basin.zip(found) else {
        pool.want(None);
        return;
    };
    if has_surface && pool.is_for(&basin) {
        pool.want(Some(&basin));
        let mut state = SystemState::<(Res<Drawn>, ResMut<Assets<WaterMaterial>>)>::new(world);
        if let Ok((drawn, mut waters)) = state.get_mut(world)
            && let Some(mut there) = waters.get_mut(&drawn.water)
        {
            let new = water_material(water, object.position, Handle::default()).extension.settings;
            let columns = there.extension.settings.columns;
            there.extension.settings = new;
            there.extension.settings.columns = columns;
        }
    } else {
        add_pool(world, &basin, object, water);
    }
    if let Some(mut look) = world.get_resource_mut::<SceneLook>() {
        // Until now everything was dry.
        let line = look.water.map_or(object.position.y, |_| look.line());
        look.water = first_water(scene);
        look.line = Some(line);
    }
}

/// Makes a place for water where there was none, still dry.
fn add_pool(world: &mut World, basin: &Basin, object: &Object, water: &scene::Water) {
    let Some(physics) = world.get_resource::<Physics>() else { return };
    let soil = world.get_resource::<Soil>();
    let mut pool = Pool::new(basin, soil, stones(physics));
    pool.stand_at(f32::MIN);
    let (relief, solids) = Relief::new(&pool, physics, soil);
    let old: Vec<_> = world.query_filtered::<Entity, With<PartOfPool>>().iter(world).collect();
    for entity in old {
        world.despawn(entity);
    }
    let mut state = SystemState::<(Commands, Store, ResMut<Drawn>)>::new(world);
    if let Ok((mut commands, mut store, mut drawn)) = state.get_mut(world) {
        spawn_surface(&mut commands, &mut store, &mut drawn, water, object.position);
        show(&mut commands, &mut store, &drawn, &mut pool, relief, solids);
    }
    state.apply(world);
    world.insert_resource(pool);
}

/// The water that runs. It gets its shape when the pool is there.
pub fn spawn_surface(
    commands: &mut Commands,
    store: &mut Store,
    drawn: &mut Drawn,
    water: &scene::Water,
    at: Vec3,
) {
    let still = store.buffers.none();
    let mesh = store.meshes.add(Mesh::from(Rectangle::default()));
    drawn.surface = Some(mesh.clone());
    drawn.water = store.waters.add(water_material(water, at, still));
    let look = MeshMaterial3d(drawn.water.clone());
    let always = (NotShadowCaster, bevy::camera::visibility::NoFrustumCulling);
    commands.spawn((PartOfScene, PartOfPool, Mesh3d(mesh), look, always));
}

/// Hands the pool over to the graphics card, and makes it seen.
pub fn show(
    commands: &mut Commands,
    store: &mut Store,
    drawn: &Drawn,
    pool: &mut Pool,
    relief: Relief,
    solids: Image,
) {
    let solids = store.images.add(solids);
    commands.insert_resource(relief);
    let part = (PartOfScene, PartOfPool);
    let tide = Tide::new(pool, solids, &mut store.buffers, &mut store.meshes, commands, part);
    if let Some(surface) = &drawn.surface {
        let _ = store.meshes.insert(surface, pool.mesh());
        if let Some(mut water) = store.waters.get_mut(&drawn.water) {
            water.extension.drawn = tide.drawn();
            water.extension.settings.columns = pool.columns().extend(0.0);
        }
    }
    commands.insert_resource(tide);
}

/// Everything is wet up to where the water stands, so that line goes with it.
/// Without any water its surface isn't drawn, which costs even when it is empty.
pub fn follow(
    (pool, drawn): (Res<Pool>, Res<Drawn>),
    mut look: ResMut<SceneLook>,
    (mut surfaces, mut waters): (ResMut<Assets<SurfaceMaterial>>, ResMut<Assets<WaterMaterial>>),
    mut shown: Query<(&MeshMaterial3d<WaterMaterial>, &mut Visibility), With<PartOfPool>>,
    mut pace: ResMut<Pace>,
) {
    for (material, mut seen) in &mut shown {
        let now = if pool.is_dry() { Visibility::Hidden } else { Visibility::Inherited };
        if material.0 == drawn.water && *seen != now {
            *seen = now;
        }
    }
    if look.water.is_none() || drawn.surface.is_none() {
        return;
    }
    let changing = pool.is_changing();
    let level = if changing || pool.is_dry() { pool.stands().min(pool.top()) } else { pool.top() };
    if changing {
        pace.wake();
    }
    // As fine as it can be seen. Each time, all surfaces are sent anew.
    let least = if changing { 0.006 } else { 1e-4 };
    if (level - look.line()).abs() < least {
        return;
    }
    look.line = Some(level);
    let settings = look.settings();
    for (_, surface) in surfaces.iter_mut() {
        let own = &mut surface.extension.settings;
        (own.water_top, own.water_half) = (settings.water_top, settings.water_half);
    }
    if let Some(mut water) = waters.get_mut(&drawn.water) {
        water.extension.settings.settings.z = level;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(water: Option<[f32; 3]>) -> Scene {
        let water = water.map_or(String::new(), |size| {
            format!(r#"{{"name": "pool", "shape": {{"type": "water", "size": {size:?}}}}}"#)
        });
        Scene::parse(&format!(
            r#"{{"name": "Test", "camera": {{"position": [0, 1, 5], "target": [0, 0, 0]}}, "objects": [{water}]}}"#
        ))
        .unwrap()
    }

    #[test]
    fn water_can_come_and_go_but_not_move() {
        let (dry, low, high) = (scene(None), scene(Some([4.0, 0.5, 2.0])), scene(Some([4.0, 0.9, 2.0])));
        assert!(fits(&dry, &low) && fits(&low, &dry) && fits(&low, &high));
        assert!(differs(&dry, &low) && differs(&low, &high) && !differs(&low, &low));
        assert!(!fits(&low, &scene(Some([3.0, 0.5, 2.0]))), "that is another pool");
    }
}
