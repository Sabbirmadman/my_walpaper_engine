//! The camera. It turns around the scene, following the mouse or the live view.

use bevy::{
    anti_alias::taa::TemporalAntiAliasing,
    camera::{Exposure, Hdr, ShadowLodOrigin},
    core_pipeline::tonemapping::Tonemapping,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    pbr::{ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel, ScreenSpaceTransmission},
    post_process::bloom::Bloom,
    prelude::*,
    render::view::{ColorGrading, ColorGradingGlobal},
};

use crate::scene;

/// Where the camera should be. It glides there rather than jumping.
#[derive(Resource)]
pub struct Orbit {
    target: Vec3,
    turn: f32,
    tilt: f32,
    distance: f32,
    fov: f32,
    exposure: f32,
    from_file: Option<scene::Camera>,
    jump: bool,
}

impl Default for Orbit {
    fn default() -> Self {
        Self {
            target: Vec3::ZERO,
            turn: 0.0,
            tilt: 0.2,
            distance: 8.0,
            fov: 35.0,
            exposure: 0.0,
            from_file: None,
            jump: true,
        }
    }
}

impl Orbit {
    /// Takes the file's camera if it is new or has been edited. Otherwise the
    /// view stays where the person watching has turned it.
    pub fn follow(&mut self, camera: &scene::Camera, new: bool) {
        let same = self.from_file.as_ref().is_some_and(|old| {
            old.position == camera.position
                && old.target == camera.target
                && old.fov == camera.fov
                && old.exposure == camera.exposure
        });
        if same && !new {
            return;
        }
        self.from_file = Some(camera.clone());
        self.jump |= new;
        self.reset();
    }

    pub fn reset(&mut self) {
        let Some(camera) = &self.from_file else { return };
        let from = camera.position - camera.target;
        self.target = camera.target;
        self.distance = from.length();
        self.turn = from.x.atan2(from.z);
        self.tilt = (from.y / self.distance).asin();
        self.fov = camera.fov.clamp(5.0, 120.0);
        self.exposure = camera.exposure;
    }

    /// Turns by a part of the picture's height.
    pub fn drag(&mut self, x: f32, y: f32) {
        self.turn -= x * 3.0;
        self.tilt = (self.tilt + y * 2.2).clamp(-0.1, 1.5);
    }

    /// Moves nearer (positive) or further away.
    pub fn zoom(&mut self, steps: f32) {
        self.distance = (self.distance * 0.9_f32.powf(steps)).clamp(0.5, 60.0);
    }
}

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Orbit>()
            .add_systems(Startup, spawn)
            .add_systems(Update, (steer.run_if(resource_exists::<ButtonInput<MouseButton>>), glide).chain());
    }
}

fn spawn(mut commands: Commands) {
    commands.spawn((
        Camera3d::default(),
        Hdr,
        ShadowLodOrigin,
        Msaa::Off,
        TemporalAntiAliasing::default(),
        // Lets water show what is behind it.
        ScreenSpaceTransmission::default(),
        Tonemapping::AgX,
        ColorGrading { global: ColorGradingGlobal { post_saturation: 1.15, ..default() }, ..default() },
        Bloom { intensity: 0.08, ..Bloom::NATURAL },
        ScreenSpaceAmbientOcclusion {
            quality_level: ScreenSpaceAmbientOcclusionQualityLevel::Medium,
            ..default()
        },
    ));
}

fn steer(
    mut orbit: ResMut<Orbit>,
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    windows: Query<&Window>,
) {
    let Ok(window) = windows.single() else { return };
    if buttons.pressed(MouseButton::Left) && motion.delta != Vec2::ZERO {
        let moved = motion.delta / window.height().max(1.0);
        orbit.drag(moved.x, moved.y);
    }
    if scroll.delta.y != 0.0 {
        orbit.zoom(match scroll.unit {
            MouseScrollUnit::Line => scroll.delta.y,
            MouseScrollUnit::Pixel => scroll.delta.y / 100.0,
        });
    }
    if keys.just_pressed(KeyCode::KeyR) {
        orbit.reset();
    }
}

#[derive(Default)]
struct Now {
    target: Vec3,
    turn: f32,
    tilt: f32,
    distance: f32,
}

fn glide(
    mut orbit: ResMut<Orbit>,
    camera: Single<(&mut Transform, &mut Projection, &mut Exposure), With<Camera3d>>,
    time: Res<Time>,
    mut now: Local<Now>,
) {
    let (mut place, mut lens, mut exposure) = camera.into_inner();
    let part = if orbit.jump { 1.0 } else { 1.0 - (-9.0 * time.delta_secs()).exp() };
    if orbit.jump {
        orbit.jump = false;
    }
    now.target = now.target.lerp(orbit.target, part);
    now.turn = now.turn.lerp(orbit.turn, part);
    now.tilt = now.tilt.lerp(orbit.tilt, part);
    now.distance = now.distance.lerp(orbit.distance, part);

    let around = Quat::from_euler(EulerRot::YXZ, now.turn, -now.tilt, 0.0);
    *place = Transform::from_translation(now.target + around * Vec3::Z * now.distance)
        .looking_at(now.target, Vec3::Y);
    if orbit.is_changed() {
        *lens = Projection::Perspective(PerspectiveProjection {
            fov: orbit.fov.to_radians(),
            near: 0.05,
            ..default()
        });
        exposure.ev100 = Exposure::EV100_BLENDER - orbit.exposure;
    }
}
