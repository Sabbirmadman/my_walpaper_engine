
//! lighting: physically based GGX BRDF, Schlick Fresnel, wrap diffuse, hemisphere ambient,
//! subsurface translucency, and rim lighting in linear HDR space.

import super::common::{PI};
/// Schlick Fresnel approximation. f0 = vec3(0.04) for dielectrics, albedo for metals.
/// @use PBR specular, water reflections, rim sheen
fn fresnel_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    let m = clamp(1.0 - cos_theta, 0.0, 1.0);
    let m2 = m * m;
    return f0 + (vec3<f32>(1.0) - f0) * (m2 * m2 * m);
}

/// GGX / Trowbridge-Reitz normal distribution function (NDF).
/// @use microfacet specular highlights
fn distribution_ggx(n_dot_h: f32, roughness: f32) -> f32 {
    let a = max(roughness * roughness, 0.002);
    let a2 = a * a;
    let d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / max(PI * d * d, 1e-6);
}

/// Height-correlated Smith-GGX visibility term V = G / (4 * n_dot_l * n_dot_v).
/// @use PBR specular masking-shadowing
fn visibility_smith_ggx(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32 {
    let a = max(roughness * roughness, 0.002);
    let a2 = a * a;
    let ggx_v = n_dot_l * sqrt(n_dot_v * n_dot_v * (1.0 - a2) + a2);
    let ggx_l = n_dot_v * sqrt(n_dot_l * n_dot_l * (1.0 - a2) + a2);
    return 0.5 / max(ggx_v + ggx_l, 1e-6);
}

/// Direct Cook-Torrance GGX PBR shading for one directional/point light in linear HDR.
/// @use custom Bevy materials, raymarched metallic/dielectric surfaces
fn shade_pbr(
    n: vec3<f32>,
    v: vec3<f32>,
    l: vec3<f32>,
    albedo: vec3<f32>,
    roughness: f32,
    metallic: f32,
    light_color: vec3<f32>,
) -> vec3<f32> {
    let h = normalize(v + l);
    let n_dot_l = max(dot(n, l), 0.0);
    let n_dot_v = max(dot(n, v), 1e-4);
    let n_dot_h = max(dot(n, h), 0.0);
    let v_dot_h = max(dot(v, h), 0.0);

    let f0 = mix(vec3<f32>(0.04), albedo, metallic);
    let f = fresnel_schlick(v_dot_h, f0);
    let d = distribution_ggx(n_dot_h, roughness);
    let vis = visibility_smith_ggx(n_dot_v, n_dot_l, roughness);

    let spec = d * vis * f;
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
    let diff = kd * albedo / PI;

    return (diff + spec) * light_color * n_dot_l;
}

/// Wrap diffuse for soft shading on foliage, skin, snow, and stylized characters (wrap in [0, 1]).
/// @use stylized shading, foliage, cloth, soft organic surfaces
fn wrap_diffuse(n: vec3<f32>, l: vec3<f32>, wrap: f32) -> f32 {
    return clamp((dot(n, l) + wrap) / (1.0 + wrap), 0.0, 1.0);
}

/// Two-tone hemisphere ambient light blending ground bounce and sky zenith by normal.y.
/// @use outdoor ambient fill in raymarchers and custom materials
fn hemisphere_light(n: vec3<f32>, sky_col: vec3<f32>, ground_col: vec3<f32>) -> vec3<f32> {
    return mix(ground_col, sky_col, 0.5 * n.y + 0.5);
}

/// View-dependent backlit translucency approximation for thin leaves, wax, jade, and clouds.
/// @use backlit foliage, petals, snow edges, subsurface glow
fn translucency(v: vec3<f32>, l: vec3<f32>, n: vec3<f32>, distortion: f32, power: f32) -> f32 {
    let h = normalize(l + n * distortion);
    let v_dot_h = pow(clamp(dot(v, -h), 0.0, 1.0), power);
    return v_dot_h;
}

/// Grazing-angle rim light mask in [0, 1].
/// @use silhouette separation, stylized highlights, atmospheric edge glow
fn rim_light(n: vec3<f32>, v: vec3<f32>, power: f32) -> f32 {
    return pow(clamp(1.0 - max(dot(n, v), 0.0), 0.0, 1.0), power);
}
