//! Starter Bevy 0.20 custom Material2d with 16-byte aligned uniforms (WebGPU/WGSL safe).
//!
//! Asset layout (relative to the project's assets/ folder):
//!   assets/shaders/material_2d.wesl                  <- material_2d.wesl from this folder
//!   assets/shaders/bevy_shader_coding/*.wesl         <- the skill's wesl/ library modules
//! The shader imports library modules with "import super::bevy_shader_coding::<module>::...;".
//! Alternatively bundle the shader into one standalone file with scripts/wgsl_tools.py bundle.

use bevy::{
    prelude::*,
    reflect::TypePath,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
    sprite_render::{Material2d, Material2dPlugin},
};

pub const SHADER_ASSET_PATH: &str = "shaders/material_2d.wesl";

#[derive(Clone, Copy, Debug, ShaderType)]
pub struct Procedural2dParams {
    pub color_a: LinearRgba, // 16 bytes (offset 0)
    pub color_b: LinearRgba, // 16 bytes (offset 16)
    pub resolution: Vec2,    //  8 bytes (offset 32)
    pub radius: f32,         //  4 bytes (offset 40)
    pub debug_mode: u32,     //  4 bytes (offset 44) -> total 48 bytes (multiple of 16)
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct Procedural2dMaterial {
    #[uniform(0)]
    pub params: Procedural2dParams,
}

impl Material2d for Procedural2dMaterial {
    fn fragment_shader() -> ShaderRef {
        SHADER_ASSET_PATH.into()
    }
}

pub fn plugin(app: &mut App) {
    app.add_plugins(Material2dPlugin::<Procedural2dMaterial>::default())
        .add_systems(Startup, setup)
        .add_systems(Update, sync_resolution);
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Procedural2dMaterial>>,
) {
    commands.spawn(Camera2d);
    commands.spawn((
        Mesh2d(meshes.add(Rectangle::new(512.0, 512.0))),
        MeshMaterial2d(materials.add(Procedural2dMaterial {
            params: Procedural2dParams {
                color_a: LinearRgba::new(0.08, 0.22, 0.55, 1.0),
                color_b: LinearRgba::new(0.95, 0.45, 0.15, 1.0),
                resolution: Vec2::splat(512.0),
                radius: 0.42,
                debug_mode: 0,
            },
        })),
    ));
}

fn sync_resolution(
    window: Single<&Window>,
    mut materials: ResMut<Assets<Procedural2dMaterial>>,
) {
    let resolution = Vec2::new(window.width(), window.height());
    for (_, mat) in materials.iter_mut() {
        mat.params.resolution = resolution;
    }
}
