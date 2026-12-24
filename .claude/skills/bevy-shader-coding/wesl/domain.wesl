
//! domain: coordinate folds, infinite & limited repetition, polar repetition, twist, and bend.
//! Note: twist and bend are non-isometric; divide the resulting distance or lower raymarch step_scale.

import super::common::{TAU, rot2};
/// Infinite 3D domain repetition with cell period s. Returns local coordinate in [-s/2, s/2].
/// @use endless grids, columns, procedural cities (check neighbors if cells differ!)
fn op_rep(p: vec3<f32>, s: vec3<f32>) -> vec3<f32> {
    return p - s * round(p / s);
}

/// Finite 3D domain repetition clamped to [-lim, lim] cell indices.
/// @use finite colonnades, window rows, railing pickets
fn op_rep_lim(p: vec3<f32>, s: f32, lim: vec3<f32>) -> vec3<f32> {
    return p - s * clamp(round(p / s), -lim, lim);
}

/// Polar (radial) repetition around the origin in 2D with n sectors.
/// Returns vec3(local_p.x, local_p.y, sector_id).
/// @use gears, petals, spokes, rosettes, column fluting
fn op_rep_polar(p: vec2<f32>, n: f32) -> vec3<f32> {
    let sector = TAU / n;
    let angle = atan2(p.y, p.x);
    let id = round(angle / sector);
    let a = angle - id * sector;
    let r = length(p);
    return vec3<f32>(cos(a) * r, sin(a) * r, id);
}

/// Mirror symmetry across the X = 0 plane.
/// @use bilaterally symmetric creatures, vehicles, architecture
fn op_mirror_x(p: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(abs(p.x), p.y, p.z);
}

/// Twist space around the Y axis by k radians per unit height.
/// @approx (non-isometric: reduce raymarch step_scale for large |k|)
/// @use ropes, drills, twisted columns, organic tendrils
fn op_twist_y(p: vec3<f32>, k: f32) -> vec3<f32> {
    let xz = rot2(k * p.y) * p.xz;
    return vec3<f32>(xz.x, p.y, xz.y);
}

/// Cheap bend in the XY plane with curvature k.
/// @approx (non-isometric: reduce raymarch step_scale for large |k|)
/// @use arches, curved blades, bent stems, bridges
fn op_cheap_bend(p: vec3<f32>, k: f32) -> vec3<f32> {
    let xy = rot2(k * p.x) * p.xy;
    return vec3<f32>(xy.x, xy.y, p.z);
}
