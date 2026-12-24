
//! debug: visual diagnostic modes for SDFs, normals, material IDs, raymarch step budgets, and heatmaps.

import super::color::{hsv_to_rgb};
/// Visualize a signed distance value: warm outside, cool inside, with crisp iso-contours and white zero line.
/// @use inspecting SDF Lipschitz violations, over-stepping, and exactness
fn debug_distance(d: f32) -> vec3<f32> {
    let sign_col = select(vec3<f32>(0.20, 0.45, 0.85), vec3<f32>(0.90, 0.55, 0.20), d > 0.0);
    var col = sign_col * (1.0 - exp(-6.0 * abs(d)));
    col = col * (0.8 + 0.2 * cos(120.0 * d));
    col = mix(col, vec3<f32>(1.0), 1.0 - smoothstep(0.0, 0.015, abs(d)));
    return col;
}

/// Map unit world normal in [-1, 1]^3 to [0, 1]^3 RGB.
/// @use verifying surface normals, handedness, and tangent-space transforms
fn debug_normal(n: vec3<f32>) -> vec3<f32> {
    return n * 0.5 + vec3<f32>(0.5);
}

/// Distinct color per integer material/cell ID using golden-ratio hue stepping.
/// @use verifying material IDs, parcel IDs, Voronoi cells, LOD bands
fn debug_id(id: f32) -> vec3<f32> {
    let hue = fract(id * 0.61803398875);
    return hsv_to_rgb(vec3<f32>(hue, 0.72, 0.88));
}

/// Smooth blue -> cyan -> green -> yellow -> red heatmap for t in [0, 1].
/// @use visualizing raymarch step counts, overdraw, frame cost, AO
fn heatmap(t_in: f32) -> vec3<f32> {
    let t = clamp(t_in, 0.0, 1.0);
    let r = clamp(1.5 - abs(4.0 * t - 3.0), 0.0, 1.0);
    let g = clamp(1.5 - abs(4.0 * t - 2.0), 0.0, 1.0);
    let b = clamp(1.5 - abs(4.0 * t - 1.0), 0.0, 1.0);
    return vec3<f32>(r, g, b);
}

/// Visualize raymarch step utilization (steps / max_steps) as a heatmap.
/// @use diagnosing expensive silhouette grazing rays and Lipschitz blowups
fn debug_steps(steps: i32, max_steps: i32) -> vec3<f32> {
    return heatmap(f32(steps) / max(f32(max_steps), 1.0));
}
