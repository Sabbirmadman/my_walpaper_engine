
//! atmosphere: Rayleigh/Mie phase functions, procedural sky dome, sun disc, and exponential/height fog.

import super::common::{PI};
/// Rayleigh scattering phase function for cos_theta = dot(view_dir, sun_dir).
/// @use atmospheric sky scattering, blue haze
fn rayleigh_phase(cos_theta: f32) -> f32 {
    return (3.0 / (16.0 * PI)) * (1.0 + cos_theta * cos_theta);
}

/// Henyey-Greenstein Mie phase function. g in (-1, 1); ~0.76 for aerosol/sun halo.
/// @use sun halo, forward-scattered clouds, god rays, underwater scatter
fn mie_phase(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denom = max(1.0 + g2 - 2.0 * g * cos_theta, 1e-4);
    return (1.0 / (4.0 * PI)) * (1.0 - g2) / pow(denom, 1.5);
}

/// Simple physically inspired outdoor sky gradient with sun glow in linear HDR.
/// @use raymarcher backgrounds, custom skyboxes, environment reflections
fn sky_gradient(rd: vec3<f32>, sun_dir: vec3<f32>, zenith_col: vec3<f32>, horizon_col: vec3<f32>, sun_col: vec3<f32>) -> vec3<f32> {
    let t = pow(1.0 - clamp(rd.y, 0.0, 1.0), 3.0);
    var col = mix(zenith_col, horizon_col, t);
    let sun_dot = max(dot(rd, sun_dir), 0.0);
    col = col + sun_col * (0.25 * pow(sun_dot, 8.0) + 1.5 * pow(sun_dot, 128.0));
    return col;
}

/// Exponential distance fog with optional sun in-scattering tint.
/// @use outdoor depth cues, atmospheric perspective
fn exp_fog(
    col: vec3<f32>,
    dist: f32,
    density: f32,
    rd: vec3<f32>,
    sun_dir: vec3<f32>,
    fog_col: vec3<f32>,
    sun_col: vec3<f32>,
) -> vec3<f32> {
    let fog_amount = 1.0 - exp(-dist * density);
    let sun_amount = pow(max(dot(rd, sun_dir), 0.0), 8.0);
    let tinted_fog = mix(fog_col, sun_col, 0.35 * sun_amount);
    return mix(col, tinted_fog, clamp(fog_amount, 0.0, 1.0));
}

/// Analytic exponential height fog integrated along a ray from ro along rd over distance dist.
/// @use valley mist, alpine haze, low-lying swamp fog
fn height_fog(
    col: vec3<f32>,
    ro: vec3<f32>,
    rd: vec3<f32>,
    dist: f32,
    density: f32,
    falloff: f32,
    fog_col: vec3<f32>,
) -> vec3<f32> {
    let b = max(falloff, 1e-4);
    let ry = select(rd.y, 1e-4, abs(rd.y) < 1e-4);
    let amount = (density / b) * exp(-ro.y * b) * (1.0 - exp(-dist * ry * b)) / ry;
    return mix(col, fog_col, clamp(amount, 0.0, 1.0));
}
