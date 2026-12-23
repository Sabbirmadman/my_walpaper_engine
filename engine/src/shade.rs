//! Draws the shadows of each lamp in every second picture only, the lamps in
//! turn. The lamps stand still and little moves, so what each has drawn before
//! will do for one more picture.

use bevy::{
    core_pipeline::schedule::RootNonCameraView,
    pbr::ShadowView,
    prelude::*,
    render::{Render, RenderApp, RenderSystems},
};

pub struct ShadePlugin;

impl Plugin for ShadePlugin {
    fn build(&self, app: &mut App) {
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render.add_systems(
            Render,
            take_turns.after(RenderSystems::PrepareResources).before(RenderSystems::Render),
        );
    }
}

fn take_turns(
    mut commands: Commands,
    views: Query<Entity, (With<ShadowView>, With<RootNonCameraView>)>,
    mut before: Local<Vec<Entity>>,
    mut turn: Local<usize>,
) {
    let mut all: Vec<_> = views.iter().collect();
    all.sort_unstable();
    *turn += 1;
    // Others get other maps, in which nothing has been drawn yet.
    if *before != all {
        *before = all;
        return;
    }
    for &view in all.iter().skip(*turn % 2).step_by(2) {
        // It gets this back for the next picture.
        commands.entity(view).remove::<RootNonCameraView>();
    }
}
