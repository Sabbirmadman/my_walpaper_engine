# Rendering Pipeline


The order of operations for a finished frame, and the library functions for each stage. Most "it looks off"
problems are pipeline problems: lighting in sRGB, tonemapping after gamma, averaging HDR samples, double encoding,
or fog that ignores the sky.

## Contents

- [Frame anatomy](#frame-anatomy)
- [Raymarching](#raymarching)
- [Lighting](#lighting)
- [Shadows, occlusion, thickness](#shadows-occlusion-thickness)
- [Color and materials](#color-and-materials)
- [Sky, fog and aerial perspective](#sky-fog-and-aerial-perspective)
- [Volumes](#volumes)
- [Exposure and tonemapping](#exposure-and-tonemapping)
- [Antialiasing and filtering](#antialiasing-and-filtering)
- [Performance checklist](#performance-checklist)

## Frame anatomy

```text
for each AA sample:
    camera ray -> march -> normal -> material -> lights (key, fill, bounce, specular) -> fog/atmosphere   [linear HDR]
    exposure, vignette, grain                                                                            [linear HDR]
    tonemap                                                                                               [linear 0..1]
average samples -> linear_to_srgb (exactly once) -> dither_tpdf -> @location(0) output
```

```wgsl
fn finish_pixel(hdr_sum: vec3<f32>, samples: f32, exposure: f32, frag_xy: vec2<f32>, frame: u32) -> vec3<f32> {
    // hdr_sum must already be tonemapped per sample; this averages, encodes once, then dithers.
    var c: vec3<f32> = hdr_sum / samples;
    return linear_to_srgb(c) + dither_tpdf(frag_xy, frame);
}
```

Tonemap each sample before averaging: averaging raw HDR lets one sample that hits the sun dominate, so bright edges
stay aliased.

## Raymarching

- `raymarch(ro, rd, t_min, t_max, max_steps, step_scale)` returns a `RayHit` (`t`, `mat_id`, `steps`, `hit`), with `hit = false` on a miss.
- Clip `[t_min, t_max]` analytically before marching: `ray_box` / `ray_sphere` around the scene, `ray_plane` for the floor.
  Steps spent in empty space are the most common cost.
- The hit threshold grows with t (pixel footprint), so far geometry does not burn steps or shimmer.
- `step_scale` < 1 only when the field has Lipschitz > 1 (see `sdf-library-guide.md`).
- `calc_normal(p, eps)` with `eps = 0.0005 * t` filters normals in the distance and avoids sparkle.
- Over-relaxation (step `1.2 * d` and fall back when consecutive spheres don't overlap) saves 15-20% on exact fields
  but voids the safety guarantee for bounds; use it only after the scene is final.

## Lighting

Artist units: a light of color C lights a white Lambert surface facing it to C. `shade_pbr` and `specular_ggx`
already include `NoL`, and π is folded in, so lights multiply directly.

Outdoor rig (the default for landscapes and objects in daylight):

WGSL helpers used below (not in the `wesl/` library; `sky_gradient` in `wesl/atmosphere.wesl` is the library sky):

```wgsl
fn simple_sky(rd: vec3<f32>, sun_dir: vec3<f32>) -> vec3<f32> {
    let y = max(rd.y, 0.0);
    let zenith = vec3<f32>(0.12, 0.28, 0.62);
    let horizon = vec3<f32>(0.62, 0.74, 0.88);
    var col = mix(horizon, zenith, pow(y, 0.5));
    col = mix(col, vec3<f32>(0.28, 0.26, 0.24), 1.0 - smoothstep(-0.08, 0.0, rd.y));
    let mu = max(dot(rd, sun_dir), 0.0);
    col += vec3<f32>(1.0, 0.75, 0.45) * (0.25 * pow(mu, 8.0) + 0.6 * pow(mu, 64.0) + 2.0 * pow(mu, 512.0));
    return col;
}

fn env_brdf_approx(f0: vec3<f32>, n_dot_v: f32, roughness: f32) -> vec3<f32> {
    let r = roughness * vec4<f32>(-1.0, -0.0275, -0.572, 0.022) + vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let a = min(r.x * r.x, exp2(-9.28 * n_dot_v)) * r.x + r.y;
    let ab = vec2<f32>(-1.04, 1.04) * a + r.zw;
    return f0 * ab.x + ab.y;
}

// Color helpers (WGSL ports; not in wesl/color.wesl).
fn linear_srgb_to_oklab(c: vec3<f32>) -> vec3<f32> {
    var lms = c * mat3x3<f32>(0.4122214708, 0.5363325363, 0.0514459929,
                             0.2119034982, 0.6806995451, 0.1073969566,
                             0.0883024619, 0.2817188376, 0.6299787005);
    lms = sign(lms) * pow(abs(lms), vec3<f32>(1.0 / 3.0));
    return lms * mat3x3<f32>(0.2104542553, 0.7936177850, -0.0040720468,
                             1.9779984951, -2.4285922050, 0.4505937099,
                             0.0259040371, 0.7827717662, -0.8086757660);
}

fn oklab_to_linear_srgb(lab: vec3<f32>) -> vec3<f32> {
    var lms = lab * mat3x3<f32>(1.0, 0.3963377774, 0.2158037573,
                               1.0, -0.1055613458, -0.0638541728,
                               1.0, -0.0894841775, -1.2914855480);
    lms = lms * lms * lms;
    return lms * mat3x3<f32>(4.0767416621, -3.3077115913, 0.2309699292,
                             -1.2684380046, 2.6097574011, -0.3413193965,
                             -0.0041960863, -0.7034186147, 1.7076147010);
}

fn mix_oklab(a: vec3<f32>, b: vec3<f32>, t: f32) -> vec3<f32> {
    return oklab_to_linear_srgb(mix(linear_srgb_to_oklab(a), linear_srgb_to_oklab(b), t));
}

// lch = vec3(L, C, hue in radians)
fn oklch_to_linear_srgb(lch: vec3<f32>) -> vec3<f32> {
    return oklab_to_linear_srgb(vec3<f32>(lch.x, lch.y * cos(lch.z), lch.y * sin(lch.z)));
}

// Normalized blackbody color (linear sRGB) for 1000-15000 K.
fn blackbody(kelvin: f32) -> vec3<f32> {
    let temp = clamp(kelvin, 1000.0, 15000.0);
    let u = (0.860117757 + 1.54118254e-4 * temp + 1.28641212e-7 * temp * temp) / (1.0 + 8.42420235e-4 * temp + 7.08145163e-7 * temp * temp);
    let v = (0.317398726 + 4.22806245e-5 * temp + 4.20481691e-8 * temp * temp) / (1.0 - 2.89741816e-5 * temp + 1.61456053e-7 * temp * temp);
    let x = 3.0 * u / (2.0 * u - 8.0 * v + 4.0);
    let y = 2.0 * v / (2.0 * u - 8.0 * v + 4.0);
    let xyz = vec3<f32>(x / y, 1.0, (1.0 - x - y) / y);
    var rgb = xyz * mat3x3<f32>(3.2406, -1.5372, -0.4986,
                               -0.9689, 1.8758, 0.0415,
                               0.0557, -0.2040, 1.0570);
    rgb = max(rgb, vec3<f32>(0.0));
    return rgb / max(max(rgb.r, rgb.g), max(rgb.b, 1e-6));
}

// GGX specular BRDF * PI * NoL (artist units, matches shade_pbr).
fn specular_ggx(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, roughness: f32, f0: vec3<f32>) -> vec3<f32> {
    let hv = normalize(v + l);
    let n_dot_l = clamp(dot(n, l), 0.0, 1.0);
    let n_dot_v = max(dot(n, v), 1e-4);
    let n_dot_h = clamp(dot(n, hv), 0.0, 1.0);
    let v_dot_h = clamp(dot(v, hv), 0.0, 1.0);
    var alpha = max(roughness, 0.045);
    alpha *= alpha;
    return PI * distribution_ggx(n_dot_h, alpha) * visibility_smith_ggx(n_dot_v, n_dot_l, alpha) * fresnel_schlick(v_dot_h, f0) * n_dot_l;
}

// "Inverse AO" sampled inside the surface along -n; drive translucency with it. 0 = thick, 1 = thin.
fn sdf_thickness(p: vec3<f32>, n: vec3<f32>, max_depth: f32) -> f32 {
    var acc = 0.0;
    for (var i = 0; i < 4; i++) {
        let hstep = max_depth * (f32(i) + 1.0) / 4.0;
        acc += clamp(-scene_map(p - n * hstep).x / hstep, 0.0, 1.0);
    }
    return acc / 4.0;
}

// Antialiased, limb-darkened sun disk.
fn sun_disk(rd: vec3<f32>, sun_dir: vec3<f32>, angular_radius: f32, pixel_angle: f32) -> vec3<f32> {
    let ang = acos(clamp(dot(rd, sun_dir), -1.0, 1.0));
    let edge = 1.0 - smoothstep(angular_radius - pixel_angle, angular_radius + pixel_angle, ang);
    let r = clamp(ang / angular_radius, 0.0, 1.0);
    let mu_limb = sqrt(max(1.0 - r * r, 0.0));
    let limb = pow(vec3<f32>(mu_limb), vec3<f32>(0.397, 0.503, 0.652));
    return edge * limb;
}

const ATMOSPHERE_GROUND_KM: f32 = 6360.0;
const ATMOSPHERE_TOP_KM: f32 = 6460.0;

fn atmosphere_density(h: f32) -> vec3<f32> {
    return vec3<f32>(exp(-h / 8.0), exp(-h / 1.2), max(0.0, 1.0 - abs(h - 25.0) / 15.0));
}

fn atmosphere_extinction(density: vec3<f32>) -> vec3<f32> {
    let rayleigh = vec3<f32>(5.802, 13.558, 33.1) * 1e-3;
    let mie = (3.996 + 4.40) * 1e-3;
    let ozone = vec3<f32>(0.650, 1.881, 0.085) * 1e-3;
    return rayleigh * density.x + mie * density.y + ozone * density.z;
}

fn phase_cornette_shanks(mu: f32, g: f32) -> f32 {
    let g2 = g * g;
    return 3.0 / (8.0 * PI) * (1.0 - g2) * (1.0 + mu * mu) / ((2.0 + g2) * pow(max(1.0 + g2 - 2.0 * g * mu, 1e-6), 1.5));
}

// Physically based sky (Rayleigh + Mie + ozone), single scattering. Distances in km.
fn atmosphere_sky(rd: vec3<f32>, sun_dir: vec3<f32>, view_height_km: f32, sun_intensity: f32) -> vec3<f32> {
    let rayleigh_scatter = vec3<f32>(5.802, 13.558, 33.1) * 1e-3;
    let mie_scatter = 3.996e-3;
    let ro = vec3<f32>(0.0, ATMOSPHERE_GROUND_KM + max(view_height_km, 0.001), 0.0);
    let top = ray_sphere(ro, rd, vec3<f32>(0.0), ATMOSPHERE_TOP_KM);
    if (top.y <= 0.0) {
        return vec3<f32>(0.0);
    }
    let ground = ray_sphere(ro, rd, vec3<f32>(0.0), ATMOSPHERE_GROUND_KM);
    let t_start = max(top.x, 0.0);
    let t_end = select(top.y, ground.x, ground.x > 0.0);
    let mu = dot(rd, sun_dir);
    let p_r = rayleigh_phase(mu);
    let p_m = phase_cornette_shanks(mu, 0.8);
    let view_steps = 16;
    let light_steps = 8;
    let dt = (t_end - t_start) / f32(view_steps);
    var radiance = vec3<f32>(0.0);
    var transmittance = vec3<f32>(1.0);
    for (var i = 0; i < view_steps; i++) {
        let p = ro + rd * (t_start + (f32(i) + 0.5) * dt);
        let dens = atmosphere_density(length(p) - ATMOSPHERE_GROUND_KM);
        var sun_t = vec3<f32>(0.0);
        if (ray_sphere(p, sun_dir, vec3<f32>(0.0), ATMOSPHERE_GROUND_KM).x < 0.0) {
            let tl = ray_sphere(p, sun_dir, vec3<f32>(0.0), ATMOSPHERE_TOP_KM).y;
            let dl = tl / f32(light_steps);
            var depth = vec3<f32>(0.0);
            for (var j = 0; j < light_steps; j++) {
                let q = p + sun_dir * ((f32(j) + 0.5) * dl);
                depth += atmosphere_extinction(atmosphere_density(length(q) - ATMOSPHERE_GROUND_KM)) * dl;
            }
            sun_t = exp(-depth);
        }
        let scatter = sun_t * (rayleigh_scatter * dens.x * p_r + mie_scatter * dens.y * p_m) * sun_intensity;
        volume_step(&radiance, &transmittance, atmosphere_extinction(dens), scatter, dt);
    }
    return radiance;
}
```

```wgsl
fn outdoor_light(p: vec3<f32>, n: vec3<f32>, v: vec3<f32>, albedo: vec3<f32>, rough: f32, metal: f32, sun_dir: vec3<f32>, sun_col: vec3<f32>, shadow: f32, ao: f32) -> vec3<f32> {
    var key: vec3<f32> = shade_pbr(n, v, sun_dir, albedo, rough, metal, sun_col) * shadow;
    var sky: vec3<f32> = albedo * (1.0 - metal) * hemisphere_light(n, vec3<f32>(0.30, 0.40, 0.55), vec3<f32>(0.15, 0.12, 0.10)) * ao;
    var bounce_dir: vec3<f32> = normalize(vec3<f32>(-sun_dir.x, 0.0, -sun_dir.z));
    var bounce: vec3<f32> = albedo * (1.0 - metal) * sun_col * 0.08 * clamp(dot(n, bounce_dir), 0.0, 1.0) * ao;
    var f0: vec3<f32> = mix(vec3<f32>(0.04), albedo, metal);
    var refl: vec3<f32> = reflect(-v, n);
    var spec: vec3<f32> = env_brdf_approx(f0, max(dot(n, v), 0.0), rough) * simple_sky(refl, sun_dir) * ao
              * smoothstep(-0.1, 0.3, refl.y);
    return key + sky + bounce + spec;
}
```

Rules that keep it believable:

- AO darkens fill lights only, never the sun. The sun is handled by its shadow.
- Keep albedo around 0.05-0.7 (linear) and brighten the lights, not the albedo. Snow is about 0.85, charcoal 0.04.
- Warm key, cool fill: the sky term is blue, the bounce is the ground color.
- Organic materials: `wrap_diffuse` for soft terminators, `translucency` with `sdf_thickness` for backlit leaves, ears
  and wax, `rim_light` for separation from the background.

## Shadows, occlusion, thickness

- `soft_shadow(p + n * 0.002, sun_dir, 0.01, tmax, k)`: k is about 1 / (light angular size). 8 is soft, 32 is crisp.
  Offset the origin along the normal to avoid self-shadow acne.
- `calc_ao(p, n, scale)`: scale is the sampling reach in scene units (about 0.1-0.2 of the object size).
- `sdf_thickness(p, n, depth)`: an "inverse AO" sampled inside the surface; drive translucency with it.

## Color and materials

- Light in linear. Colors you pick (hex codes, `iq_palette` presets) are sRGB-encoded: decode with
  `srgb_to_linear` before using them as albedo or light color.
- Mix colors in Oklab (`mix_oklab`) for gradients without muddy mid-tones; generate hue families with
  `oklch_to_linear_srgb(vec3<f32>(L, C, h))`, keeping L and C fixed so the swatches have equal weight.
- `blackbody(kelvin)` gives physically plausible light colors: 1800 K candle, 3200 K tungsten, 5500 K sun, 6500 K
  overcast, 10000 K blue sky.
- Metals have no diffuse: `metal = 1` with `albedo` as the specular color (gold `vec3<f32>(1.0, 0.78, 0.34)`).

## Sky, fog and aerial perspective

- `simple_sky(rd, sun_dir)` is a cheap gradient with sun glow. `atmosphere_sky(rd, sun_dir, height_km, intensity)` is
  physically based (Rayleigh + Mie + ozone); work in kilometers.
- Fog must use the sky color, or distant objects turn grey against a blue sky:
  `col = mix(col, sky, exp_fog(t, density))`, or the analytic `height_fog` for valley mist.
- Aerial perspective with a physical sky: attenuate by `exp(-t * atmosphere_extinction(...))` and fill with the sky
  color in a horizon-clamped direction: `normalize(vec3<f32>(rd.x, max(rd.y, 0.02), rd.z))`. Below the planet's horizon
  the sky integral jumps (the ray starts hitting the ground), which prints a hard horizontal seam across terrain.
- Sun: `sun_disk(rd, sun_dir, angular_radius, pixel_angle)` times a bright color (10-50). It is antialiased and
  limb-darkened.

## Volumes

WGSL volume and antialiasing helpers referenced below (not shipped in `wesl/`; copy what you need):

```wgsl
// Volume helpers (ported to WGSL; the wesl/ library has mie_phase, rayleigh_phase, exp_fog, height_fog and beer_lambert).
fn phase_dual_hg(mu: f32, g_forward: f32, g_backward: f32, w: f32) -> f32 {
    return mix(mie_phase(mu, g_backward), mie_phase(mu, g_forward), w);
}

// Beer-Powder lighting term: 2 e^-d (1 - e^-2d). Not energy-conserving; use on the direct term only.
fn beer_powder(d: f32) -> f32 {
    return 2.0 * exp(-d) * (1.0 - exp(-2.0 * d));
}

// One energy-conserving volume integration step. in_scatter is the source per unit length.
fn volume_step(radiance: ptr<function, vec3<f32>>, transmittance: ptr<function, vec3<f32>>, sigma_t: vec3<f32>, in_scatter: vec3<f32>, ds: f32) {
    let tau = sigma_t * ds;
    let step_t = exp(-tau);
    let x = min(tau, vec3<f32>(0.05));
    let thin = 1.0 + x * (x * (1.0 / 6.0 - x / 24.0) - 0.5);
    let weight = select(thin, (1.0 - step_t) / max(tau, vec3<f32>(0.05)), tau >= vec3<f32>(0.05));
    *radiance += *transmittance * in_scatter * (ds * weight);
    *transmittance *= step_t;
}

fn slab_transmittance(sigma_t: f32, distance: f32) -> f32 {
    return exp(-max(sigma_t, 0.0) * max(distance, 0.0));
}

// Clip ray to AABB [box_min, box_max] and [0, t_max]. Returns vec2(t_enter, t_exit), or vec2(-1.0) if empty.
fn volume_box_bounds(ro: vec3<f32>, rd: vec3<f32>, box_min: vec3<f32>, box_max: vec3<f32>, t_max: f32) -> vec2<f32> {
    let center = 0.5 * (box_min + box_max);
    let half_extents = max(0.5 * (box_max - box_min), vec3<f32>(1e-6));
    let hit = ray_box(ro - center, rd, half_extents);
    if (hit.y < 0.0 || hit.x > hit.y) {
        return vec2<f32>(-1.0);
    }
    let t_enter = max(hit.x, 0.0);
    let t_exit = min(hit.y, t_max);
    if (t_exit <= t_enter) {
        return vec2<f32>(-1.0);
    }
    return vec2<f32>(t_enter, t_exit);
}

fn quadrature_step(optical_depth: ptr<function, f32>, sigma_t: f32, ds: f32) -> f32 {
    *optical_depth += max(sigma_t, 0.0) * max(ds, 0.0);
    return exp(-*optical_depth);
}

fn delta_track_free_flight(majorant: f32, u: f32) -> f32 {
    let xi = clamp(u, 0.0, 0.999999);
    return -log(max(1.0 - xi, 1e-6)) / max(majorant, 1e-6);
}

fn ratio_track_null_weight(sigma_t: f32, majorant: f32, bound_violations: ptr<function, i32>) -> f32 {
    let maj = max(majorant, 1e-6);
    if (sigma_t > maj + 1e-5) {
        *bound_violations += 1;
    }
    return clamp(1.0 - max(sigma_t, 0.0) / maj, 0.0, 1.0);
}

fn ratio_track_step(transmittance: ptr<function, f32>, sigma_t: f32, majorant: f32, random_events: ptr<function, i32>, bound_violations: ptr<function, i32>) {
    *random_events += 1;
    *transmittance *= ratio_track_null_weight(sigma_t, majorant, bound_violations);
}

fn delta_track_accept(sigma_t: f32, majorant: f32, u_accept: f32, random_events: ptr<function, i32>, bound_violations: ptr<function, i32>) -> bool {
    *random_events += 1;
    let maj = max(majorant, 1e-6);
    if (sigma_t > maj + 1e-5) {
        *bound_violations += 1;
    }
    return clamp(u_accept, 0.0, 0.999999) * maj < max(sigma_t, 0.0);
}

// Map a 3D lattice index to a texel in a 2D atlas with slices_per_row z-slices per row.
fn atlas_coord3d(idx: vec3<i32>, dims: vec3<i32>, slices_per_row: i32) -> vec2<i32> {
    let c = clamp(idx, vec3<i32>(0), dims - 1);
    let sx = c.z % slices_per_row;
    let sy = c.z / slices_per_row;
    return vec2<i32>(sx * dims.x + c.x, sy * dims.y + c.y);
}

fn trilinear_corner_max(c000: f32, c100: f32, c010: f32, c110: f32, c001: f32, c101: f32, c011: f32, c111: f32) -> f32 {
    return max(max(max(c000, c100), max(c010, c110)), max(max(c001, c101), max(c011, c111)));
}

// Trilinear density from a 2D atlas storing (cell_dims + 1) lattice nodes in .r, clamped to cells [min_cell, max_cell].
fn sample_trilinear_atlas(atlas: texture_2d<f32>, p: vec3<f32>, box_min: vec3<f32>, box_max: vec3<f32>, cell_dims: vec3<i32>, slices_per_row: i32, min_cell: vec3<i32>, max_cell: vec3<i32>) -> f32 {
    let u = clamp((p - box_min) / max(box_max - box_min, vec3<f32>(1e-6)), vec3<f32>(0.0), vec3<f32>(1.0)) * vec3<f32>(cell_dims);
    let c = clamp(vec3<i32>(floor(u)), min_cell, max_cell);
    let f = clamp(u - vec3<f32>(c), vec3<f32>(0.0), vec3<f32>(1.0));
    let sample_dims = cell_dims + 1;
    let c000 = textureLoad(atlas, atlas_coord3d(c + vec3<i32>(0, 0, 0), sample_dims, slices_per_row), 0).r;
    let c100 = textureLoad(atlas, atlas_coord3d(c + vec3<i32>(1, 0, 0), sample_dims, slices_per_row), 0).r;
    let c010 = textureLoad(atlas, atlas_coord3d(c + vec3<i32>(0, 1, 0), sample_dims, slices_per_row), 0).r;
    let c110 = textureLoad(atlas, atlas_coord3d(c + vec3<i32>(1, 1, 0), sample_dims, slices_per_row), 0).r;
    let c001 = textureLoad(atlas, atlas_coord3d(c + vec3<i32>(0, 0, 1), sample_dims, slices_per_row), 0).r;
    let c101 = textureLoad(atlas, atlas_coord3d(c + vec3<i32>(1, 0, 1), sample_dims, slices_per_row), 0).r;
    let c011 = textureLoad(atlas, atlas_coord3d(c + vec3<i32>(0, 1, 1), sample_dims, slices_per_row), 0).r;
    let c111 = textureLoad(atlas, atlas_coord3d(c + vec3<i32>(1, 1, 1), sample_dims, slices_per_row), 0).r;
    let x00 = mix(c000, c100, f.x);
    let x10 = mix(c010, c110, f.x);
    let x01 = mix(c001, c101, f.x);
    let x11 = mix(c011, c111, f.x);
    return mix(mix(x00, x10, f.y), mix(x01, x11, f.y), f.z);
}

fn brick_majorant_fetch(atlas: texture_2d<f32>, brick: vec3<i32>, brick_dims: vec3<i32>, slices_per_row: i32, y_offset: i32) -> f32 {
    return textureLoad(atlas, vec2<i32>(0, y_offset) + atlas_coord3d(brick, brick_dims, slices_per_row), 0).r;
}

struct BrickDda {
    brick: vec3<i32>,
    step_dir: vec3<i32>,
    t_next: vec3<f32>,
    t_delta: vec3<f32>,
}

// Amanatides-Woo 3D DDA brick traversal state at ray parameter t_enter.
fn brick_dda_init(ro: vec3<f32>, rd: vec3<f32>, t_enter: f32, box_min: vec3<f32>, box_max: vec3<f32>, brick_dims: vec3<i32>) -> BrickDda {
    var state: BrickDda;
    let extent = max(box_max - box_min, vec3<f32>(1e-6));
    let brick_size = extent / vec3<f32>(brick_dims);
    let p_start = ro + rd * (t_enter + 1e-5);
    let g = clamp((p_start - box_min) / brick_size, vec3<f32>(0.0), vec3<f32>(brick_dims) - 1e-4);
    state.brick = clamp(vec3<i32>(floor(g)), vec3<i32>(0), brick_dims - 1);
    for (var a = 0; a < 3; a++) {
        let d = rd[a];
        if (abs(d) < 1e-8) {
            state.step_dir[a] = 1;
            state.t_delta[a] = 1e20;
            state.t_next[a] = 1e20;
        } else if (d > 0.0) {
            state.step_dir[a] = 1;
            let next_plane = box_min[a] + f32(state.brick[a] + 1) * brick_size[a];
            state.t_delta[a] = brick_size[a] / d;
            state.t_next[a] = max(t_enter, (next_plane - ro[a]) / d);
        } else {
            state.step_dir[a] = -1;
            let next_plane = box_min[a] + f32(state.brick[a]) * brick_size[a];
            state.t_delta[a] = -brick_size[a] / d;
            state.t_next[a] = max(t_enter, (next_plane - ro[a]) / d);
        }
    }
    return state;
}

fn brick_dda_next_t(t_next: vec3<f32>) -> f32 {
    return min(t_next.x, min(t_next.y, t_next.z));
}

fn brick_dda_step(state: ptr<function, BrickDda>) {
    if ((*state).t_next.x <= (*state).t_next.y && (*state).t_next.x <= (*state).t_next.z) {
        (*state).brick.x += (*state).step_dir.x;
        (*state).t_next.x += (*state).t_delta.x;
    } else if ((*state).t_next.y <= (*state).t_next.z) {
        (*state).brick.y += (*state).step_dir.y;
        (*state).t_next.y += (*state).t_delta.y;
    } else {
        (*state).brick.z += (*state).step_dir.z;
        (*state).t_next.z += (*state).t_delta.z;
    }
}

fn brick_in_bounds(brick: vec3<i32>, brick_dims: vec3<i32>) -> bool {
    return all(brick >= vec3<i32>(0)) && all(brick < brick_dims);
}

// 2D fill / stroke coverage with an explicit pixel size (works inside branches).
fn fill_aa(d: f32, px: f32) -> f32 {
    return smoothstep(px, -px, d);
}

fn stroke_aa(d: f32, half_width: f32, px: f32) -> f32 {
    return smoothstep(half_width + px, half_width - px, abs(d));
}

// R2 low-discrepancy offset in [-0.5, 0.5]^2 for the i-th supersample.
fn aa_offset(i: i32) -> vec2<f32> {
    let g = vec2<f32>(0.7548776662, 0.5698402910);
    return fract(0.5 + f32(i) * g) - 0.5;
}
```

- Use `volume_step(radiance, transmittance, sigma_t, in_scatter, ds)` with nonnegative extinction and segment length.
  Supply the source per unit length, including scattering density exactly once. For constant coefficients the
  weight is `ds * (1 - exp(-tau)) / tau`, where `tau = sigma_t * ds`. The thin limit is `ds`, even if one color
  channel has zero extinction. Check that splitting a homogeneous step leaves radiance and transmission unchanged.
  Accurate integration within a step still requires enough samples to resolve the field.
- Phase in artist units: multiply `mie_phase` / `phase_dual_hg` by 4π so isotropic scattering is 1 and the sun term is
  on the same scale as an ambient color. Without that, the ambient term dominates and clouds look flat.
- In a `FullscreenMaterial` cloud pass (start from `templates/fullscreen_raymarch/`), compare 30/2, 52/3 and 96/6 view/light step budgets. Mode 4 shows
  early termination, mode 5 maps opacity to red and midpoint density to green, and mode 6 separates direct
  and ambient light. With zero coverage or extinction, mode 5 should go black and the final view should show clear sky.
- A fixed per-pixel jitter avoids shimmer when no history is available. With temporal accumulation, vary
  the jitter across frames and reject invalid history. For tinted media, terminate only when all three
  transmission channels are sufficiently small.
- Sparse heterogeneous volumes: separate homogeneous analytic transmission (`slab_transmittance`) from bounded
  stochastic tracking (`delta_track_free_flight`, `ratio_track_step`, `delta_track_accept`) and deterministic reference
  quadrature (`quadrature_step`). Pack discrete 3D grids into 2D atlases (`atlas_coord3d`, `sample_trilinear_atlas`)
  with a `+1`-padded `(brick_size + 1)^3` brick majorant table (`brick_majorant_fetch`) and skip empty bricks via 3D
  DDA (`brick_dda_init`, `brick_dda_step`) with finite loop caps and bound-violation counters. See
  The WGSL helpers for these are below; run multi-pass transport (e.g. a 3D grid baked into a 2D atlas, then
  marched) through off-screen render-target images and custom render passes in Bevy.

## Exposure and tonemapping

| Tonemapper | Use |
|---|---|
| `tonemap_agx` (default) | 3D scenes, glows, fire, skies, volumes: highlights roll off to white with no hue skew |
| `tonemap_agx_punchy` | stylized 3D with more contrast and saturation |
| `tonemap_neutral` | 2D art, product shots, palette-faithful work: [0, 0.76] passes through untouched |
| `tonemap_aces` | the saturated filmic look; darker, so raise exposure about 1.6x |
| `tonemap_reinhard` | quick previews |

Expose first (`col * exposure`), then tonemap, then encode. A purely LDR 2D piece can skip tonemapping. Never
tonemap or encode twice: a washed-out, low-contrast image usually means double encoding.

WGSL tonemapper variants named in the table (not in `wesl/color.wesl`):

```wgsl
// Tonemapper variants (WGSL ports; not in wesl/color.wesl). All take linear HDR and return linear [0, 1];
// encode with linear_to_srgb afterwards, exactly once.
fn tonemap_agx_punchy(col_in: vec3<f32>) -> vec3<f32> {
    let m = mat3x3<f32>(
        vec3<f32>(0.84247906, 0.04232824, 0.04237565),
        vec3<f32>(0.07843360, 0.87846864, 0.07843360),
        vec3<f32>(0.07922375, 0.07916613, 0.87914297),
    );
    let inv_m = mat3x3<f32>(
        vec3<f32>( 1.19687900, -0.05289685, -0.05297163),
        vec3<f32>(-0.09802088,  1.15190313, -0.09804345),
        vec3<f32>(-0.09902974, -0.09896118,  1.15107367),
    );
    var v = max(m * max(col_in, vec3<f32>(0.0)), vec3<f32>(1e-10));
    v = clamp((log2(v) + 12.47393) / 16.5, vec3<f32>(0.0), vec3<f32>(1.0));
    let v2 = v * v;
    let v4 = v2 * v2;
    var c = 15.5 * v4 * v2 - 40.14 * v4 * v + 31.96 * v4 - 6.868 * v2 * v + 0.4298 * v2 + 0.1191 * v - 0.00232;
    c = pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.35));
    let luma = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    c = luma + 1.4 * (c - luma);
    return clamp(inv_m * c, vec3<f32>(0.0), vec3<f32>(1.0));
}

// Khronos PBR Neutral.
fn tonemap_neutral(col_in: vec3<f32>) -> vec3<f32> {
    let start_compression = 0.76;
    let desaturation = 0.15;
    var c = max(col_in, vec3<f32>(0.0));
    let x = min(c.r, min(c.g, c.b));
    let offset = select(0.04, x - 6.25 * x * x, x < 0.08);
    c -= offset;
    let peak = max(c.r, max(c.g, c.b));
    if (peak < start_compression) {
        return c;
    }
    let d = 1.0 - start_compression;
    let new_peak = 1.0 - d * d / (peak + d - start_compression);
    c *= new_peak / peak;
    let g = 1.0 - 1.0 / (desaturation * (peak - new_peak) + 1.0);
    return mix(c, vec3<f32>(new_peak), g);
}

// Extended Reinhard on luminance, with white point.
fn tonemap_reinhard(col_in: vec3<f32>, white: f32) -> vec3<f32> {
    let c = max(col_in, vec3<f32>(0.0));
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    let lt = l * (1.0 + l / (white * white)) / (1.0 + l);
    return clamp(c * (lt / max(l, 1e-6)), vec3<f32>(0.0), vec3<f32>(1.0));
}
```

WGSL helper for capped tori (shells, horns, arcs of revolution; not in `wesl/sdf3d.wesl`):

```wgsl
// Capped torus in the XZ plane: sc = vec2(sin, cos) of the half aperture, ra = major radius, rb = tube radius.
fn sd_capped_torus(p_in: vec3<f32>, sc: vec2<f32>, ra: f32, rb: f32) -> f32 {
    var p = p_in;
    p.x = abs(p.x);
    let k = select(length(p.xy), dot(p.xy, sc), sc.y * p.x > sc.x * p.y);
    return sqrt(max(dot(p, p) + ra * ra - 2.0 * ra * k, 0.0)) - rb;
}
```

## Antialiasing and filtering

- Supersampling: loop `i < AA` with `aa_offset(i)` (R2 sequence), tonemap per sample, average, then encode.
- 2D shapes: `fill_aa(d, px)` and `stroke_aa(d, half_width, px)` with `px` the size of one pixel in the coordinate units of `d` (for centred coordinates, `2.0 / settings.resolution.y`) work everywhere.
  `sdf_fill(d)` (couples-materials 3) uses `fwidth` and is only valid outside branches and loops.
- Patterns on surfaces: filter instead of supersampling. `filtered_checker`, `filtered_grid` and `filtered_stripes`
  integrate over the pixel footprint. In a raymarcher the footprint is `t * 2.0 / (settings.resolution.y * focal)`, which
  needs no derivatives.
- Noise: fade octaves whose period approaches 2 pixels instead of letting them alias.

## Performance checklist

- Bound the march (analytic clip) and keep `max_steps` reasonable; check `debug_mode` 4 (step count).
- Put expensive sub-scenes behind a cheap bounding test: `let b = sd_box(p - c, size); if (b > res.x) { return res; }`.
- Evaluate detail noise only where the base field says it matters (clouds: skip when coverage is 0).
- Use fewer octaves for shadow, AO and light-march samples than for the primary hit.
- Prefer analytic derivatives (`gradient_noise2d_deriv`) over 4-6 extra noise evaluations for normals.
