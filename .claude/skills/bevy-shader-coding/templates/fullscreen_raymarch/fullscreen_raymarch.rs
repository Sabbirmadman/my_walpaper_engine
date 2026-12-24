//! Starter Bevy 0.20 fullscreen procedural raymarching canvas (a single fullscreen procedural canvas).
//! Uses Bevy 0.20's FullscreenMaterial, which renders a fullscreen triangle in the Core3d
//! post-process set before tonemapping, so the shader writes linear HDR and Bevy tonemaps it.
//!
//! Asset layout (relative to the project's assets/ folder):
//!   assets/shaders/fullscreen_raymarch.wesl          <- fullscreen_raymarch.wesl from this folder
//!   assets/shaders/bevy_shader_coding/*.wesl         <- the skill's wesl/ library modules

use bevy::{
    core_pipeline::fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin},
    prelude::*,
    render::{extract_component::ExtractComponent, render_resource::ShaderType, RenderApp},
    shader::ShaderRef,
};

pub const SHADER_ASSET_PATH: &str = "shaders/fullscreen_raymarch.wesl";

/// Camera component holding the raymarch settings uniform.
/// Layout must match RaymarchSettings in fullscreen_raymarch.wesl (32 bytes).
#[derive(Component, ExtractComponent, Clone, Copy, Debug, Default, ShaderType)]
#[extract_app(RenderApp)]
pub struct RaymarchSettings {
    pub resolution: Vec2, //  8 bytes (offset 0)
    pub time: f32,        //  4 bytes (offset 8)
    pub focal: f32,       //  4 bytes (offset 12)
    pub debug_mode: u32,  //  4 bytes (offset 16)
    pub _padding: Vec3,   // 12 bytes (offset 20) -> total 32 bytes (multiple of 16)
}

impl FullscreenMaterial for RaymarchSettings {
    fn fragment_shader() -> ShaderRef {
        SHADER_ASSET_PATH.into()
    }
}

pub fn plugin(app: &mut App) {
    app.add_plugins(FullscreenMaterialPlugin::<RaymarchSettings>::default())
        .add_systems(Startup, setup)
        .add_systems(Update, update_settings);
}

fn setup(mut commands: Commands) {
    commands.spawn((
        Camera3d::default(),
        RaymarchSettings {
            resolution: Vec2::new(1280.0, 720.0),
            time: 0.0,
            focal: 1.8,
            debug_mode: 0,
            ..default()
        },
    ));
}

fn update_settings(
    window: Single<&Window>,
    time: Res<Time>,
    mut settings: Query<&mut RaymarchSettings>,
) {
    let resolution = Vec2::new(window.width(), window.height());
    for mut s in &mut settings {
        s.resolution = resolution;
        s.time = time.elapsed_secs();
    }
}
