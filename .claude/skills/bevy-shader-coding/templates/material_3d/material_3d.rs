//! Starter Bevy 0.20 custom 3D Material with procedural world-space shading.
//! Outputs linear HDR color so Bevy's camera tonemapping (AgX/ACES/TonyMcMapface) and bloom work naturally.
//!
//! Asset layout (relative to the project's assets/ folder):
//!   assets/shaders/material_3d.wesl                  <- material_3d.wesl from this folder
//!   assets/shaders/bevy_shader_coding/*.wesl         <- the skill's wesl/ library modules

use bevy::{
    prelude::*,
    reflect::TypePath,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};

pub const SHADER_ASSET_PATH: &str = "shaders/material_3d.wesl";

#[derive(Clone, Copy, Debug, ShaderType)]
pub struct Procedural3dParams {
    pub base_color: LinearRgba, // 16 bytes (offset 0)
    pub rim_color: LinearRgba,  // 16 bytes (offset 16)
    pub noise_scale: f32,       //  4 bytes (offset 32)
    pub roughness: f32,         //  4 bytes (offset 36)
    pub metallic: f32,          //  4 bytes (offset 40)
    pub debug_mode: u32,        //  4 bytes (offset 44) -> total 48 bytes (16-byte aligned)
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct Procedural3dMaterial {
    #[uniform(0)]
    pub params: Procedural3dParams,
}

impl Material for Procedural3dMaterial {
    fn fragment_shader() -> ShaderRef {
        SHADER_ASSET_PATH.into()
    }
}

pub fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Procedural3dMaterial>::default())
        .add_systems(Startup, setup);
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Procedural3dMaterial>>,
) {
    commands.spawn((
        Mesh3d(meshes.add(Sphere::new(1.0).mesh().ico(5).unwrap())),
        MeshMaterial3d(materials.add(Procedural3dMaterial {
            params: Procedural3dParams {
                base_color: LinearRgba::new(0.18, 0.36, 0.42, 1.0),
                rim_color: LinearRgba::new(0.95, 0.65, 0.35, 1.0),
                noise_scale: 3.5,
                roughness: 0.35,
                metallic: 0.15,
                debug_mode: 0,
            },
        })),
        Transform::from_xyz(0.0, 1.0, 0.0),
    ));

    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 2.0, 4.5).looking_at(Vec3::new(0.0, 1.0, 0.0), Vec3::Y),
    ));
}
