
//! water: Gerstner wave displacement & normals, Beer-Lambert depth absorption, water Fresnel, and foam masks.

/// Single Gerstner wave contribution. Returns vec4(dx, dy, dz, steepness_crest_factor).
/// dir must be normalized 2D wave direction; steepness in [0, 1] (keep sum of steepnesses <= 1).
/// @use ocean mesh vertex displacement, coastal wave synthesis
fn gerstner_wave(xz: vec2<f32>, dir: vec2<f32>, wavelength: f32, steepness: f32, time: f32) -> vec4<f32> {
    let k = 6.2831853 / max(wavelength, 0.01);
    let c = sqrt(9.81 / k);
    let f = k * (dot(dir, xz) - c * time);
    let a = steepness / k;
    return vec4<f32>(
        dir.x * (a * cos(f)),
        a * sin(f),
        dir.y * (a * cos(f)),
        steepness * sin(f),
    );
}

/// Beer-Lambert optical absorption through water of depth d (meters).
/// Typical clear coastal absorption_coeff: vec3(0.42, 0.14, 0.06) (red absorbs fastest, blue deepest).
/// @use realistic shallow-to-deep water color transitions, underwater visibility
fn beer_lambert(depth: f32, absorption_coeff: vec3<f32>) -> vec3<f32> {
    return exp(-max(depth, 0.0) * absorption_coeff);
}

/// Dielectric water Fresnel reflectance (F0 = 0.02 for IOR 1.333).
/// @use blending refracted seabed color with reflected sky color
fn water_fresnel(n: vec3<f32>, v: vec3<f32>) -> f32 {
    let m = clamp(1.0 - max(dot(n, v), 0.0), 0.0, 1.0);
    let m2 = m * m;
    return 0.02 + 0.98 * (m2 * m2 * m);
}

/// Shoreline & wave-crest foam mask in [0, 1].
/// @use coastal foam lines, whitecaps, wake trails
fn water_foam_mask(water_depth: f32, crest: f32, noise_val: f32, shore_width: f32) -> f32 {
    let shore = 1.0 - smoothstep(0.0, max(shore_width, 0.01), water_depth);
    let shore_foam = smoothstep(0.35, 0.75, shore + 0.35 * noise_val);
    let crest_foam = smoothstep(0.55, 0.9, crest + 0.25 * noise_val);
    return clamp(max(shore_foam, crest_foam), 0.0, 1.0);
}
