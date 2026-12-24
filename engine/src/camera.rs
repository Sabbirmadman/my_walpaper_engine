//! The camera. It turns around the scene, following the mouse or the live view.

use bevy::{
    camera::{Exposure, Hdr, ShadowLodOrigin},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    light::{DirectionalLightShadowMap, PointLightShadowMap, ShadowFilteringMethod},
    pbr::{
        ContactShadows, DistanceFog, FogFalloff, ScreenSpaceAmbientOcclusion,
        ScreenSpaceAmbientOcclusionQualityLevel, ScreenSpaceTransmission,
    },
    post_process::bloom::Bloom,
    prelude::*,
    render::{
        camera::MipBias,
        view::{ColorGrading, ColorGradingGlobal},
    },
};

use crate::{
    materials::WaterMaterial, nature::Drawn, pace::Pace, scene, times::without, upscale::Upscale, water::Pool,
};

/// Where the camera should be. It glides there rather than jumping.
#[derive(Resource)]
pub struct Orbit {
    target: Vec3,
    turn: f32,
    tilt: f32,
    distance: f32,
    fov: f32,
    exposure: f32,
    vivid: f32,
    from_file: Option<scene::Camera>,
    jump: bool,
    along: Option<Along>,
    eyes: Option<Eyes>,
}

/// The eyes of someone in the tank.
#[derive(Clone, Copy, Debug)]
pub struct Eyes {
    pub at: Vec3,
    pub turn: Quat,
    /// What is nearer than this is not drawn.
    pub near: f32,
}

/// How much those see from top to bottom, in degrees.
const WIDE: f32 = 60.0;
/// The nearest that the camera shows from outside.
const NEAR: f32 = 0.05;

/// While it goes along with an animal.
struct Along {
    /// Target, turn, tilt and distance from before.
    back: (Vec3, f32, f32, f32),
    /// How far to the side and how much higher up it has to look from, and
    /// which part of the distance is free.
    off: Vec2,
    room: f32,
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
            vivid: 1.0,
            from_file: None,
            jump: true,
            along: None,
            eyes: None,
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
                && old.vivid == camera.vivid
        });
        if same && !new {
            return;
        }
        self.from_file = Some(camera.clone());
        self.jump |= new;
        self.reset();
    }

    pub fn reset(&mut self) {
        self.along = None;
        let Some(camera) = &self.from_file else { return };
        let from = camera.position - camera.target;
        self.target = camera.target;
        self.distance = from.length();
        self.turn = from.x.atan2(from.z);
        self.tilt = (from.y / self.distance).asin();
        self.fov = camera.fov.clamp(5.0, 120.0);
        self.exposure = camera.exposure;
        self.vivid = camera.vivid.clamp(0.0, 2.0);
    }

    /// How much it sees from top to bottom, in degrees.
    pub fn fov(&self) -> f32 {
        self.fov
    }

    /// Turns by a part of the picture's height.
    pub fn drag(&mut self, x: f32, y: f32) {
        self.turn -= x * 3.0;
        self.tilt = (self.tilt + y * 2.2).clamp(-0.1, 1.5);
    }

    /// Slides the view sideways, up and down by a part of the picture's height,
    /// so that what is under the mouse stays under it.
    pub fn pan(&mut self, x: f32, y: f32) {
        // From here on it stays where it is.
        (self.turn, self.tilt, self.distance) = self.seen();
        self.along = None;
        let high = 2.0 * self.distance * (self.fov.to_radians() / 2.0).tan();
        let around = Quat::from_euler(EulerRot::YXZ, self.turn, -self.tilt, 0.0);
        self.target = (self.target + around * Vec3::new(-x, y, 0.0) * high).clamp_length_max(40.0);
    }

    /// Starts to go along with an animal, this far away from it.
    pub fn approach(&mut self, distance: f32) {
        let back = (self.target, self.turn, self.tilt, self.distance);
        let back = self.along.take().map_or(back, |along| along.back);
        self.along = Some(Along { back, off: Vec2::ZERO, room: 1.0 });
        self.distance = distance;
    }

    /// Goes to where the animal is now, `part` of the way to a freer view.
    pub fn go_along(&mut self, at: Vec3, off: Vec2, room: f32, part: f32) {
        let Some(along) = &mut self.along else { return };
        self.target = at;
        along.off += (off - along.off) * part;
        // Out of a stone at once, and back again slowly.
        along.room = if room < along.room { room } else { along.room + (room - along.room) * part };
    }

    /// Returns to the view from before.
    pub fn go_back(&mut self) {
        if let Some(along) = self.along.take() {
            (self.target, self.turn, self.tilt, self.distance) = along.back;
        }
    }

    /// Sees through these eyes, or again from outside.
    pub fn look_through(&mut self, eyes: Option<Eyes>) {
        self.eyes = eyes;
    }

    pub fn eyes(&self) -> Option<Eyes> {
        self.eyes
    }

    /// Where it looks from outside, and at what.
    pub fn stands(&self) -> (Vec3, Vec3) {
        let (turn, tilt, distance) = self.seen();
        let around = Quat::from_euler(EulerRot::YXZ, turn, -tilt, 0.0);
        (self.target + around * Vec3::Z * distance, self.target)
    }

    pub fn is_along(&self) -> bool {
        self.along.is_some()
    }

    pub fn distance(&self) -> f32 {
        self.distance
    }

    /// How far beside and above its own view it looks from now.
    pub fn off(&self) -> Vec2 {
        self.along.as_ref().map_or(Vec2::ZERO, |along| along.off)
    }

    /// The way from what it looks at to the camera, if that is so far beside
    /// and above its own view.
    pub fn way(&self, off: Vec2) -> Vec3 {
        Quat::from_euler(EulerRot::YXZ, self.turn + off.x, -(self.tilt + off.y).min(1.5), 0.0) * Vec3::Z
    }

    /// The turn, the tilt and the distance that leave the view free.
    fn seen(&self) -> (f32, f32, f32) {
        self.along.as_ref().map_or((self.turn, self.tilt, self.distance), |along| {
            let distance = (self.distance * along.room).max(self.distance.min(0.35));
            (self.turn + along.off.x, (self.tilt + along.off.y).min(1.5), distance)
        })
    }

    /// Moves nearer (positive) or further away.
    pub fn zoom(&mut self, steps: f32) {
        self.distance = (self.distance * 0.9_f32.powf(steps)).clamp(0.5, 60.0);
    }
}

/// The camera that sees the scene. The editor adds others over it.
#[derive(Component)]
pub struct Eye;

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Orbit>()
            // Spot lights use the first one too. Bevy rounds it up to a power of two,
            // and twice as much takes four times the room.
            .insert_resource(DirectionalLightShadowMap { size: 2048 })
            .insert_resource(PointLightShadowMap { size: 1024 })
            .add_systems(Startup, spawn)
            .add_systems(
                Update,
                (steer.run_if(resource_exists::<ButtonInput<MouseButton>>), glide, dive).chain(),
            );
    }
}

/// How many times smaller each side is drawn. This is what FSR takes for quality.
const SMALLER: f32 = 1.5;
/// The same for whoever wants a lighter picture.
const LIGHT: f32 = 2.0;
/// From 0 to 1. More than this shows the steps in the edges of moving things.
const SHARPNESS: f32 = 0.3;

/// What makes the full picture from a smaller one, in light quality or the
/// normal one. The camera can get the other one at any time.
pub fn quality(light: bool) -> (MipBias, Upscale) {
    let smaller = if light { LIGHT } else { SMALLER };
    let upscale = Upscale::new(if without("upscaling") { 1.0 } else { smaller }, SHARPNESS);
    (upscale.finer(), upscale)
}

pub fn is_light(upscale: &Upscale) -> bool {
    upscale.ratio == LIGHT
}

fn spawn(mut commands: Commands) {
    let mut camera = commands.spawn((
        (Eye, Camera3d::default()),
        Hdr,
        ShadowLodOrigin,
        Msaa::Off,
        // Lets water show what is behind it.
        ScreenSpaceTransmission::default(),
        Tonemapping::AcesFitted,
        DebandDither::Disabled,
        Bloom { intensity: 0.06, ..Bloom::NATURAL },
        ScreenSpaceAmbientOcclusion {
            quality_level: ScreenSpaceAmbientOcclusionQualityLevel::High,
            ..default()
        },
        // The small dark shadows right where things touch.
        ContactShadows { linear_steps: 16, thickness: 0.08, length: 0.12 },
        ShadowFilteringMethod::Temporal,
        // Only does something inside the water. Adding it there would stop the
        // picture while everything is prepared again.
        in_water(Vec3::ONE, 1.0),
    ));
    camera.insert(quality(std::env::var("TERRARIUM_QUALITY").is_ok_and(|name| name == "light")));
    if without("ssao") {
        camera.remove::<ScreenSpaceAmbientOcclusion>();
    }
    if without("contact") {
        camera.remove::<ContactShadows>();
    }
    if without("bloom") {
        camera.remove::<Bloom>();
    }
}

/// What water does to light on its way: `tint` is what is left of each colour
/// after the distance `clear`.
fn in_water(tint: Vec3, clear: f32) -> DistanceFog {
    let taken = -tint.max(Vec3::splat(0.001)).ln() / clear;
    let glow = tint * 0.05;
    DistanceFog {
        color: Color::linear_rgb(glow.x, glow.y, glow.z),
        falloff: FogFalloff::Atmospheric { extinction: taken, inscattering: taken },
        ..default()
    }
}

/// Fills the view with water when the camera is in it.
fn dive(
    camera: Single<(&Transform, &mut DistanceFog), With<Eye>>,
    pool: Res<Pool>,
    drawn: Res<Drawn>,
    waters: Res<Assets<WaterMaterial>>,
    mut under: Local<bool>,
) {
    let (place, mut fog) = camera.into_inner();
    let at = place.translation;
    let now = pool.level(at.x, at.z).is_some_and(|level| at.y < level);
    if now == *under {
        return;
    }
    let Some(water) = waters.get(&drawn.water) else { return };
    let tint = water.extension.settings.tint;
    *under = now;
    *fog = if now { in_water(tint.truncate(), tint.w) } else { in_water(Vec3::ONE, 1.0) };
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
    if buttons.any_pressed([MouseButton::Middle, MouseButton::Right]) && motion.delta != Vec2::ZERO {
        let moved = motion.delta / window.height().max(1.0);
        orbit.pan(moved.x, moved.y);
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
pub struct Now {
    target: Vec3,
    turn: f32,
    tilt: f32,
    distance: f32,
    /// How far it is on its way into the eyes of someone, from 0 to 1, and where
    /// those were last.
    inside: f32,
    eyes: Option<Eyes>,
}

/// Seconds until it is there.
const INTO: f32 = 0.9;

pub fn glide(
    mut orbit: ResMut<Orbit>,
    mut pace: ResMut<Pace>,
    camera: Single<(&mut Transform, &mut Projection, &mut Exposure, &mut ColorGrading), With<Eye>>,
    // Also while everything in the tank stands still.
    time: Res<Time<Real>>,
    mut now: Local<Now>,
) {
    let (mut place, mut lens, mut exposure, mut grading) = camera.into_inner();
    let part = if orbit.jump { 1.0 } else { 1.0 - (-9.0 * time.delta_secs()).exp() };
    if orbit.jump {
        orbit.jump = false;
    }
    let (turn, tilt, distance) = orbit.seen();
    let left = (orbit.target - now.target).length()
        + (turn - now.turn).abs()
        + (tilt - now.tilt).abs()
        + (distance - now.distance).abs();
    // Too little to be seen, so it has arrived.
    let part = if left < 0.0005 { 1.0 } else { part };
    if left > 0.0005 {
        pace.wake();
    }
    now.target = now.target.lerp(orbit.target, part);
    now.turn = now.turn.lerp(turn, part);
    now.tilt = now.tilt.lerp(tilt, part);
    now.distance = now.distance.lerp(distance, part);

    let around = Quat::from_euler(EulerRot::YXZ, now.turn, -now.tilt, 0.0);
    // Written only if it is new, because a view that stands still needs no pictures.
    let mut there = Transform::from_translation(now.target + around * Vec3::Z * now.distance)
        .looking_at(now.target, Vec3::Y);
    let (mut fov, mut near) = (orbit.fov, NEAR);
    let before = now.inside;
    let step = time.delta_secs() / INTO;
    now.inside = (before + if orbit.eyes.is_some() { step } else { -step }).clamp(0.0, 1.0);
    now.eyes = orbit.eyes.or(now.eyes);
    if let Some(eyes) = now.eyes.filter(|_| now.inside > 0.0) {
        let part = now.inside * now.inside * (3.0 - 2.0 * now.inside);
        there.translation = there.translation.lerp(eyes.at, part);
        there.rotation = there.rotation.slerp(eyes.turn, part);
        fov += (WIDE - fov) * part;
        near += (eyes.near - near) * part;
        pace.wake();
    }
    place.set_if_neq(there);
    if orbit.is_changed() || before != now.inside {
        *lens = Projection::Perspective(PerspectiveProjection { fov: fov.to_radians(), near, ..default() });
        exposure.ev100 = Exposure::EV100_BLENDER - orbit.exposure;
        *grading = ColorGrading {
            global: ColorGradingGlobal { post_saturation: orbit.vivid, ..default() },
            // Only what is the same for dark and light parts. Treating them
            // apart leaves a line in the picture where one ends.
            ..default()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn view_returns_after_following() {
        let mut orbit = Orbit::default();
        let before = (orbit.target, orbit.turn, orbit.tilt, orbit.distance);
        orbit.approach(1.0);
        orbit.go_along(Vec3::new(3.0, 1.0, 0.0), Vec2::new(0.3, 0.4), 0.5, 1.0);
        assert_eq!((orbit.target, orbit.seen().2), (Vec3::new(3.0, 1.0, 0.0), 0.5));
        orbit.drag(0.2, 0.1);
        // Another animal: the view from before both is kept.
        orbit.approach(2.0);
        orbit.go_back();
        assert_eq!((orbit.target, orbit.turn, orbit.tilt, orbit.distance), before);
        orbit.approach(1.0);
        orbit.pan(0.1, 0.0);
        assert!(!orbit.is_along(), "sliding the view lets go");
    }
}
