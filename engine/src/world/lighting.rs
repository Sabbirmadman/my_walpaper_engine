//! Changes the lamps, the sun and the sky of the open scene, while everything
//! that they shine on stays.

use std::mem::{Discriminant, discriminant};

use bevy::{
    light::{CascadeShadowConfigBuilder, EnvironmentMapLight, GeneratedEnvironmentMapLight, Skybox},
    prelude::*,
};

use super::PartOfScene;
use crate::{
    air::Air,
    camera::Eye,
    scene::{Light, Scene, Sky},
};

/// The light that a brightness of 1 stands for.
const SUN: f32 = 9_000.0;
const LAMP: f32 = 1_200_000.0;
pub const SKY: f32 = 1_000.0;

/// Which light of the scene it is, and whether a sun, a lamp or a spot.
#[derive(Component, Clone, Copy, PartialEq)]
pub struct Lit(usize, Discriminant<Light>);

/// Makes the lights those of this scene. Those that are there already only
/// change, so that they keep their shadows.
pub fn put_lights(world: &mut World, scene: &Scene) {
    let mut there: Vec<_> = world.query::<(Entity, &Lit)>().iter(world).map(|(at, lit)| (at, *lit)).collect();
    for (nth, light) in scene.lights.iter().enumerate() {
        let lit = Lit(nth, discriminant(light));
        let entity = match there.iter().position(|(_, other)| *other == lit) {
            Some(i) => there.swap_remove(i).0,
            None => world.spawn((PartOfScene, lit)).id(),
        };
        shine(&mut world.entity_mut(entity), light);
    }
    for (entity, _) in there {
        world.despawn(entity);
    }
}

fn shine(entity: &mut EntityWorldMut, light: &Light) {
    match *light {
        Light::Sun { direction, color, brightness, shadows } => entity.insert((
            DirectionalLight {
                color: color.0.into(),
                illuminance: brightness * SUN,
                shadow_maps_enabled: shadows,
                contact_shadows_enabled: shadows,
                ..default()
            },
            CascadeShadowConfigBuilder { num_cascades: 2, maximum_distance: 30.0, ..default() }.build(),
            Transform::default().looking_to(direction.normalize_or(Vec3::NEG_Y), up_beside(direction)),
        )),
        Light::Lamp { position, color, brightness, shadows } => entity.insert((
            PointLight {
                color: color.0.into(),
                intensity: brightness * LAMP,
                range: 60.0,
                shadow_maps_enabled: shadows,
                contact_shadows_enabled: shadows,
                ..default()
            },
            Transform::from_translation(position),
        )),
        Light::Spot { position, target, angle, color, brightness, shadows } => {
            let half = (angle / 2.0).clamp(1.0, 85.0).to_radians();
            entity.insert((
                SpotLight {
                    color: color.0.into(),
                    intensity: brightness * LAMP,
                    range: 60.0,
                    outer_angle: half,
                    inner_angle: half * 0.55,
                    shadow_maps_enabled: shadows,
                    contact_shadows_enabled: shadows,
                    ..default()
                },
                Transform::from_translation(position).looking_at(target, up_beside(target - position)),
            ))
        }
    };
}

/// Any upward direction that isn't the way it already points.
pub fn up_beside(direction: Vec3) -> Vec3 {
    if direction.normalize_or_zero().y.abs() > 0.99 { Vec3::Z } else { Vec3::Y }
}

/// Everything about a sky that has to be painted. How bright it is only
/// changes how it is shown.
pub fn painted(sky: &Sky) -> Sky {
    Sky { brightness: 1.0, ..sky.clone() }
}

/// Puts up another sky: the backdrop, and what lights the scene.
pub fn hang(world: &mut World, [backdrop, light]: [Image; 2], sky: &Sky) {
    let mut images = world.resource_mut::<Assets<Image>>();
    let (backdrop, light) = (images.add(backdrop), images.add(light));
    let brightness = sky.brightness * SKY;
    for camera in cameras(world) {
        world.entity_mut(camera).insert((
            Skybox { image: Some(backdrop.clone()), brightness, ..default() },
            GeneratedEnvironmentMapLight {
                environment_map: light.clone(),
                intensity: brightness,
                ..default()
            },
        ));
    }
    set_brightness(world, sky);
}

pub fn set_brightness(world: &mut World, sky: &Sky) {
    let brightness = sky.brightness * SKY;
    for camera in cameras(world) {
        let mut camera = world.entity_mut(camera);
        if let Some(mut backdrop) = camera.get_mut::<Skybox>() {
            backdrop.brightness = brightness;
        }
        if let Some(mut light) = camera.get_mut::<EnvironmentMapLight>() {
            light.intensity = brightness;
        }
        // It is only there until its light is worked out.
        if let Some(mut light) = camera.get_mut::<GeneratedEnvironmentMapLight>() {
            light.intensity = brightness;
        }
    }
    if let Some(mut air) = world.get_resource_mut::<Air>() {
        air.around = brightness;
    }
}

fn cameras(world: &mut World) -> Vec<Entity> {
    world.query_filtered::<Entity, With<Eye>>().iter(world).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(lights: &str) -> Scene {
        Scene::parse(&format!(
            r#"{{"name": "Test", "camera": {{"position": [0, 1, 5], "target": [0, 0, 0]}}, "lights": [{lights}], "objects": []}}"#
        ))
        .unwrap()
    }

    #[test]
    fn a_light_that_changes_stays_the_same_one() {
        const SUN: &str = r#"{"type": "sun", "direction": [0, -1, 0]}"#;
        const LAMP: &str = r#"{"type": "lamp", "position": [1, 2, 3], "brightness": 0.5}"#;
        const SPOT: &str = r#"{"type": "spot", "position": [0, 2, 0], "target": [0, 0, 0]}"#;
        let mut world = World::new();
        let mut put = |lights: &[&str]| {
            put_lights(&mut world, &scene(&lights.join(",")));
            let mut all: Vec<_> = world
                .query::<(Entity, &Lit, &Transform, Has<PointLight>, Has<SpotLight>, Has<DirectionalLight>)>()
                .iter(&world)
                .map(|(entity, lit, at, lamp, spot, sun)| (lit.0, entity, at.translation, [sun, lamp, spot]))
                .collect();
            all.sort_by_key(|one| one.0);
            all
        };
        let first = put(&[SUN, LAMP]);
        assert_eq!(
            first.iter().map(|one| one.3).collect::<Vec<_>>(),
            [[true, false, false], [false, true, false]]
        );
        let moved = put(&[SUN, &LAMP.replace("[1, 2, 3]", "[4, 2, 3]")]);
        assert_eq!((moved[0].1, moved[1].1), (first[0].1, first[1].1));
        assert_eq!(moved[1].2, Vec3::new(4.0, 2.0, 3.0));
        // Another kind takes its place, and nothing of the old one is left.
        let other = put(&[SUN, SPOT]);
        assert_eq!(other[1].3, [false, false, true]);
        assert_eq!(put(&[SPOT]).len(), 1);
        assert_eq!(put(&[]).len(), 0);
    }
}
