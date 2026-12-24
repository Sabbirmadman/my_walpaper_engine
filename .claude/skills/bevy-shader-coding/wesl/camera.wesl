
//! camera: Bevy-friendly UV conversion, look-at camera basis, and primary ray generation.
//! Note: Bevy mesh/fullscreen UVs have (0, 0) at top-left and +Y downward, while 3D world space is right-handed +Y up.

struct CameraBasis {
    right: vec3<f32>,
    up: vec3<f32>,
    forward: vec3<f32>,
}

/// Convert Bevy top-left UV in [0, 1]^2 (Y-down) to aspect-corrected centered UV with +Y up.
/// One vertical half-height = 1.0.
/// @use fullscreen raymarching, 2D SDF shaders in Bevy
fn uv_bevy_y_up(uv: vec2<f32>, resolution: vec2<f32>) -> vec2<f32> {
    let aspect = resolution.x / max(resolution.y, 1.0);
    return vec2<f32>((uv.x * 2.0 - 1.0) * aspect, 1.0 - uv.y * 2.0);
}

/// Convert pixel coordinates (e.g. fragment position.xy, Y-down in wgpu) to centered +Y-up UV.
/// @use fullscreen fragment shaders using @builtin(position)
fn frag_coord_to_uv(frag_xy: vec2<f32>, resolution: vec2<f32>) -> vec2<f32> {
    let x = (2.0 * frag_xy.x - resolution.x) / max(resolution.y, 1.0);
    let y = (resolution.y - 2.0 * frag_xy.y) / max(resolution.y, 1.0);
    return vec2<f32>(x, y);
}

/// Build an orthonormal right-handed look-at basis (right, up, forward) with optional roll in radians.
/// @use procedural cameras, raymarching rigs
fn make_camera(eye: vec3<f32>, look_at: vec3<f32>, roll: f32) -> CameraBasis {
    let forward = normalize(look_at - eye);
    let world_up = vec3<f32>(sin(roll), cos(roll), 0.0);
    let right = normalize(cross(forward, world_up));
    let up = cross(right, forward);
    return CameraBasis(right, up, forward);
}

/// Primary pinhole ray direction for centered +Y-up UV and focal length (e.g. 1.8 for ~58 deg vFOV).
/// @use fullscreen raymarching, procedural skies
fn camera_ray(cam: CameraBasis, uv: vec2<f32>, focal: f32) -> vec3<f32> {
    return normalize(cam.right * uv.x + cam.up * uv.y + cam.forward * focal);
}

/// Convert vertical field of view in radians to pinhole focal length for UV in [-1, 1].
/// @use matching Bevy PerspectiveProjection fov in procedural raymarchers
fn fov_to_focal(vfov_radians: f32) -> f32 {
    return 1.0 / max(tan(0.5 * vfov_radians), 1e-4);
}
