# High-quality water: surface, optics and integration


Start from [`templates/fullscreen_raymarch/`](../templates/fullscreen_raymarch/) for raymarched shallow water with a visible seabed and shoreline,
or [`templates/material_3d/`](../templates/material_3d/) for a water mesh surface. For open-water swell, filtered microdetail,
curvature foam and atmospheric sun glitter, extend the same starting point with the wave recipes below. Reusable
wave/optics functions are in `wesl/water.wesl`. Quality depends on the target scene, resolution and rendering budget;
there is no single shader that is highest quality in every setting.

## Contents

- [Choose a water target](#choose-a-water-target)
- [What the coastal example implements](#what-the-coastal-example-implements)
- [Wave geometry and normals](#wave-geometry-and-normals)
- [Optical paths](#optical-paths)
- [Filtering, foam and caustics](#filtering-foam-and-caustics)
- [Quality presets and debug views](#quality-presets-and-debug-views)
- [Production upgrades](#production-upgrades)
- [Validation and sources](#validation-and-sources)

## Choose a water target

| Target | Start from | Features that matter most |
|---|---|---|
| Clear coast / lagoon | `templates/fullscreen_raymarch/` | Correct seabed intersections, refraction, depth absorption, shore contact |
| Open ocean | `templates/material_3d/` (mesh waves) or `templates/fullscreen_raymarch/` | Wave spectrum, distance filtering, wide glints, whitecaps, atmosphere |
| Calm reflective lake | Coastal optics + low wave amplitudes | Reflected surroundings, low-frequency ripples, depth tint |
| River | Terrain corridor + flow-oriented waves | Surface slope, varying velocity, bank interaction, foam advection |
| Underwater view | Separate inside-medium camera path | Correct IOR direction, TIR, fog/scattering, shafts and surface underside |
| Film/export still | Quality 3 plus engine/path-tracer extensions | More samples, scene reflection/transmission, GI and coherent detail |

The coastal camera is above water. Changing its height to a negative value does not create a correct underwater
renderer: the medium, normal orientation, refraction ratio and absorption segments must be changed deliberately.

## What the coastal example implements

- An animated sum of sine waves with analytic height, horizontal derivatives and Laplacian.
- Gravity-wave dispersion at a fixed 3 m reference depth. This avoids an incorrect spatially varying phase term;
  it is not bathymetric wave refraction/shoaling or a breaking-wave solver.
- Primary intersection against the higher of water and terrain, so exposed land occludes the water.
- A refracted ray to the same procedural seabed used by the primary scene, with optical path-length attenuation.
- A reflected ray to exposed land in quality 2/3; sky reflection in every preset.
- Exact unpolarized air-water Fresnel, GGX sun glints and separate reflected/transmitted contributions.
- RGB Beer-Lambert attenuation and an artistic approximation to in-scattered water-body light.
- Filtered fine waves, increased unresolved-wave roughness, shoreline/curvature foam, and an artistic seabed
  caustic pattern. These last terms are not simulated spray, transported foam, or photon-traced caustics.
- A bounded ray budget with a distant mean-water-plane fallback; waves far below pixel size become a smooth
  rough reflection instead of a broken sky/water checker pattern.

The primary/secondary tracer takes a distance-dependent minimum step and refines detected crossings by ten
bisection steps. This avoids grazing-angle stalls; it is a sampled heightfield method, not a proof that an
arbitrarily narrow changed feature cannot be skipped. Keep displacement and trace resolution consistent.

Land in this small scene is an analytic island heightfield. It is included to exercise reflected/refracted
geometry and shore contact, not to claim a photoreal island asset or a coupled coastal simulation.

## Wave geometry and normals

`water_dispersion(k, depth, g)` evaluates `sqrt(g*k*tanh(k*depth))`. `water_wave_d` returns
`vec4<f32>(height, dh/dx, dh/dz, Laplacian)` for one wave. Wavelength/amplitude/depth are meters, time is seconds,
gravity is m/s², and input direction is normalized internally. A zero direction uses +X.

WGSL helpers for the dispersive sine wave with analytic slope and curvature (not in `wesl/water.wesl`, whose `gerstner_wave` returns horizontal displacement instead):

```wgsl
fn water_dispersion(k_in: f32, depth: f32, gravity: f32) -> f32 {
    let k = max(k_in, 0.0);
    let e = exp(-2.0 * k * max(depth, 0.0));
    return sqrt(max(gravity, 0.0) * k * (1.0 - e) / (1.0 + e));
}

fn water_wave_d(xz: vec2<f32>, time: f32, direction: vec2<f32>, wavelength: f32, amplitude: f32, depth: f32, footprint: f32) -> vec4<f32> {
    let dl = length(direction);
    let dir = select(vec2<f32>(1.0, 0.0), direction / dl, dl > 0.000001);
    let length_m = max(wavelength, 0.0001);
    let k = TAU / length_m;
    let keep = smoothstep(2.0, 6.0, length_m / max(footprint, 0.000001));
    let phase = k * dot(dir, xz) - water_dispersion(k, depth, 9.81) * time;
    let h = amplitude * keep * sin(phase);
    return vec4<f32>(h, amplitude * keep * k * cos(phase) * dir, -k * k * h);
}
```

```wgsl
fn coastal_wave_sample(world_xz: vec2<f32>, time: f32, pixel_footprint_meters: f32) -> vec4<f32> {
    var swell: vec4<f32> = water_wave_d(world_xz, time, vec2<f32>(0.8,0.6), 4.5, 0.075, 3.0, pixel_footprint_meters);
    var chop: vec4<f32> = water_wave_d(world_xz, time, vec2<f32>(-0.3,0.9), 1.2, 0.018, 3.0, pixel_footprint_meters);
    return swell + chop;
}
```

Convert the summed slope to `normalize(vec3<f32>(-dh_dx, 1.0, -dh_dz))`. The analytic derivatives treat footprint as
constant locally. If amplitude, depth or direction varies with position, include the derivatives of that envelope
or phase, or use finite differences on the complete field. Applying spatial shoaling to height while ignoring it
in normals produces inconsistent glints.

Finite-depth dispersion alone does not solve shoaling, wave refraction around bathymetry, horizontal Gerstner
displacement or breaking. An open-ocean shader often uses a sharpened exp-sine profile rather than this sine
helper; those profiles should not be conflated.

## Optical paths

Use the refracted path to the bottom, not vertical water depth, for absorption. `EXTINCTION` is RGB extinction
per meter. Red attenuating faster than green/blue can give clear water its depth-dependent hue. The values in the
demo are artistic coefficients, not measured ocean-water data.

WGSL helpers used below (not in the `wesl/` library; `water_fresnel` there is the Schlick approximation and `beer_lambert` takes absorption coefficients):

```wgsl
fn fresnel_dielectric(cos_incident: f32, eta_incident: f32, eta_transmitted: f32) -> f32 {
    let ci = clamp(abs(cos_incident), 0.0, 1.0);
    let ei = max(eta_incident, 0.000001);
    let et = max(eta_transmitted, 0.000001);
    if (abs(ei - et) < 0.0000001) { return 0.0; }
    let sin_t2 = (ei * ei) / (et * et) * max(0.0, 1.0 - ci * ci);
    if (sin_t2 >= 1.0) { return 1.0; }
    let ct = sqrt(max(0.0, 1.0 - sin_t2));
    let rs = (ei * ci - et * ct) / max(ei * ci + et * ct, 0.000001);
    let rp = (et * ci - ei * ct) / max(et * ci + ei * ct, 0.000001);
    return 0.5 * (rs * rs + rp * rp);
}

fn beer_transmittance(extinction: vec3<f32>, path_length: f32) -> vec3<f32> {
    return exp(-max(extinction, vec3<f32>(0.0)) * max(path_length, 0.0));
}
```

```wgsl
fn coastal_optical_mix(reflected_light: vec3<f32>, bottom_light: vec3<f32>, scatter_color: vec3<f32>, extinction_per_meter: vec3<f32>, refracted_path: f32, cos_incident: f32) -> vec3<f32> {
    var f: f32 = fresnel_dielectric(cos_incident, 1.0, 1.333);
    var t: vec3<f32> = beer_transmittance(extinction_per_meter, refracted_path);
    var transmitted_light: vec3<f32> = bottom_light * t + scatter_color * (1.0 - t);
    return reflected_light * f + transmitted_light * (1.0 - f);
}
```

This is a compact radiance composition with approximate scattering, not a full participating-medium integrator.
The bottom's sunlight is also attenuated along its light path in the template. Environment reflection, direct sun
specular and foam remain separate so they can be inspected for double-counting and tuned deliberately.

For total internal reflection use `fresnel_dielectric(cos_incident, 1.333, 1.0)` when the incident medium is water.
The helper returns 1 above the critical angle. Do not blindly use the above-air eta ratio for underwater rays.

## Filtering, foam and caustics

Remove geometric/normal waves as their wavelengths approach 2–6 pixel footprints. Add unresolved slope energy to
roughness rather than leaving subpixel normals active. The coastal example uses a compact roughness ramp; the
open-ocean example has more detailed directional footprint and lost-slope-variance tracking.

Shore foam compares moving surface height against the seabed and uses a patterned shallow band. Crest foam uses
negative Laplacian as an artistic coverage cue. Both are instantaneous fields. A production foam system should
advect, accumulate and decay foam, with separate spray if required.

The bright seabed pattern is filtered and attenuated by depth/light direction, but it is not generated from the
surface-to-bottom refraction Jacobian. For physically meaningful caustics, use photon mapping, refracted light
tracing or a controlled projected-caustic method that accounts for energy/area changes.

## Quality presets and debug views

| `QUALITY` | Samples / waves / primary iteration cap | Reflection |
|---|---|---|
| 1 | 1 / 8 / 180 | Sky only; still traces refraction to seabed |
| 2 (default) | 1 / 8 / 180 | Sky plus exposed-land ray |
| 3 | 4 / 12 / 240 | Sky plus exposed-land ray; more surface detail and AA |

These are budgets, not promised FPS. Measure all three presets on the target GPU and in CI.
Secondary rays use the same bounded iteration cap. Four samples are useful for a still but do not equal a
converged path-traced image. More waves change detail, not the underlying fluid model.

`debug_mode`: 1 optical path, 2 water normals, 3 foam, 4 primary cost, 5 Fresnel, 6 RGB transmittance. The quality
presets and every debug view are compile-checked with naga and rendered in the same Bevy pass. Diagnostic masks
can be legitimately mostly black; NaN checks still matter.

## Production upgrades

| Goal | Add outside this standalone single-pass example |
|---|---|
| Large wind-driven ocean | Measured/specified spectral model, FFT cascades, stable patch blending and floating origin |
| Hero breaking surf | Coupled shallow-water/fluid simulation, displacement/velocity fields, foam transport and spray |
| Reliable scene reflections | Ray tracing or planar reflection plus SSR/probe fallbacks, rough-reflection filtering |
| Temporal stability | Jittered sampling, motion vectors, history rejection, TAA/accumulation and exposure control |
| Underwater realism | Medium-aware ray segments, multiple scattering approximations, shafts and surface underside |
| Interactive shores | Scene-depth intersections, object displacement, wetness/foam history and bathymetry coupling |
| Export-quality film | More samples and light bounces, spectral/volume treatment when needed, denoising and measured validation |

Pick improvements from the target and budget rather than turning every setting up. “Highest quality” needs a
reference image, target resolution/frame time and host renderer to be a measurable requirement. The skill should
state which of these features are actually implemented whenever proposing a production water solution.

## Validation and sources

GPU properties check wave derivatives against finite differences, Laplacian identity, dispersion limits, Fresnel
normal incidence/reciprocity/TIR, and attenuation bounds/zero path/composition over segments. Images are also
inspected for shore leaks, missing horizon samples, aliasing and reflected-land placement.

- [Mark Finch, GPU Gems chapter 1](https://developer.nvidia.com/gpugems/gpugems/part-i-natural-effects/chapter-1-effective-water-simulation-physical-models):
  wave sums, analytic normals, surface detail and Gerstner alternatives.
- [MIT Marine Hydrodynamics, lecture 20](https://ocw.mit.edu/courses/2-20-marine-hydrodynamics-13-021-spring-2005/5d48a5937971d973fd8ca90c051a83f8_lecture20.pdf):
  finite-depth gravity-wave dispersion and deep/shallow limits.
- [PBRT, specular reflection and transmission](https://www.pbr-book.org/4ed/Reflection_Models/Specular_Reflection_and_Transmission)
  and [transmittance](https://www.pbr-book.org/4ed/Volume_Scattering/Transmittance): dielectric Fresnel and Beer attenuation.
- [GPU Gems 2 chapter 19](https://developer.nvidia.com/gpugems/gpugems2/part-ii-shading-lighting-and-shadows/chapter-19-generic-refraction-simulation):
  scene-buffer refraction as an engine-side alternative; not the actual ray-to-heightfield method used here.

