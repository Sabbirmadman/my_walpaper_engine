//! Works out the light of the surroundings once. Bevy blurs the sky for it
//! again in every picture, which costs as much as drawing a small tank, and
//! ours only changes with the scene.

use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

use bevy::{
    light::{EnvironmentMapLight, GeneratedEnvironmentMapLight},
    pbr::generate::RenderEnvironmentMap,
    prelude::*,
    render::{Render, RenderApp, RenderSystems, render_resource::PipelineCache},
};

/// So many pictures in which it was surely blurred. One would do.
const ENOUGH: u32 = 4;

/// In how many pictures the card has blurred the present sky.
#[derive(Resource, Clone, Default)]
struct Blurred(Arc<AtomicU32>);

pub struct AmbientPlugin;

impl Plugin for AmbientPlugin {
    fn build(&self, app: &mut App) {
        let blurred = Blurred::default();
        app.insert_resource(blurred.clone()).add_systems(PostUpdate, stop);
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render.insert_resource(blurred).add_systems(Render, count.after(RenderSystems::Render));
    }
}

fn count(blurred: Res<Blurred>, skies: Query<(), With<RenderEnvironmentMap>>, shaders: Res<PipelineCache>) {
    if !skies.is_empty() && shaders.waiting_pipelines().next().is_none() {
        blurred.0.fetch_add(1, Ordering::Relaxed);
    }
}

fn stop(
    mut commands: Commands,
    blurred: Res<Blurred>,
    mut skies: Query<(Entity, Ref<GeneratedEnvironmentMapLight>, Option<&mut EnvironmentMapLight>)>,
) {
    for (entity, sky, light) in &mut skies {
        if sky.is_changed() {
            // It takes the place of the last scene's, and is as large.
            if let Some(mut light) = light {
                light.intensity = sky.intensity;
            }
            blurred.0.store(0, Ordering::Relaxed);
        } else if light.is_some() && blurred.0.load(Ordering::Relaxed) >= ENOUGH {
            // What it has made stays.
            commands.entity(entity).remove::<GeneratedEnvironmentMapLight>();
        }
    }
}
