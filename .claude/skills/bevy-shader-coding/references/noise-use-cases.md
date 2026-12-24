# Noise learning progression and use cases


A code-backed companion to the ten entries in the **Noise Learning Progression** reference image. The image is a
learning aid, not a specification: base noise, octave accumulation, coordinate transformations and material recipes
are different layers. Start with a scalar field, inspect it, then compose it for a particular subject.

## Contents

- [Find the code](#find-the-code)
- [What the labels mean](#what-the-labels-mean)
- [Ten small recipes](#ten-small-recipes)
- [Putting it together](#putting-it-together)
- [Complete shaders and previews](#complete-shaders-and-previews)
- [Tuning and production use](#tuning-and-production-use)
- [Primary sources and external code](#primary-sources-and-external-code)

## Find the code

All local implementations are in [`../wesl/noise.wesl`](../wesl/noise.wesl). Hashes come from
[`../wesl/hash.wesl`](../wesl/hash.wesl). The snippets below call the tested library; bundle them before use.

| Image entry | Library / recipe function (WGSL) | Dimensions shipped | Practical use cases |
|---|---|---|---|
| Perlin noise | `gradient_noise2d`, `gradient_noise2d_deriv` | 2D, 3D | Broad hills, wind/weather masks, roughness breakup; analytic derivatives for normals |
| Voronoi noise | `voronoi2d`, `voronoi_border2d` (recipe helper below) | 2D | Rock plates, cracks, cell walls, stained glass, regions |
| Simplex noise | `simplex_noise2d_deriv` (recipe helper below) | 2D | Ripples, flowing lava, animated surface detail; rotating gradients for churning flow |
| Fractal noise / fBm | `fbm2d`, `fbm3d`, `eroded_fbm` (recipe helper below) | 2D, 3D fBm; 2D eroded | Multiscale terrain, cloud/dirt masks, rocky detail; slope-damped landscape detail |
| Domain warping | `domain_warp2d`, `domain_warp2d_qr` (recipe helper below) | 2D | Marble, agate, distorted cloud bands, alien terrain; use returned `q`/`r` for color |
| Value noise | `value_noise2d`, `value_noise2d_deriv` | 2D, 3D values; 2D derivatives | Cheap smooth masks, soft blotches; quantized coordinates for retro blocks |
| Cellular / Worley | `voronoi2d` F1, F2−F1 and cell ID | 2D | Foam/cells, biome regions, scales, per-stone variation |
| Ridged noise | `ridged_fbm2d` | 2D | Mountain crests, canyons, veins, rocky heightfields |
| Billow noise | `billow_fbm2d`, `billow_fbm3d` (recipe helper below) | 2D, 3D | Puffy smoke, cumulus-like lobes, foam clumps, rounded terrain |
| Hybrid noise | `hybrid_terrain_height` (recipe helper below) | 2D | Bounded game heightmaps mixing broad hills, warped ridges and cellular detail |

Need a missing dimension, tiling, or different cellular metrics? See the external code table below. A 2D-only
function should not be advertised as a volumetric 3D implementation.

## What the labels mean

- **Perlin-style is gradient noise.** This library uses PCG-hashed gradients and a quintic interpolation curve;
  it does not reproduce the exact samples from Perlin's fixed-permutation reference implementation.
- **Voronoi and Worley overlap.** They describe the same nearest-feature-point family here, not two independent
  algorithms to add together. F1, F2, region IDs, F2−F1 and exact border distance produce different appearances.
- **fBm is an octave recipe**, not a separate base noise. More octaves add frequency bands; they do not add
  erosion, drainage, or a physically simulated cloud.
- **Domain warping transforms coordinates:** evaluate `f(p + strength * warp(p))`. It can distort any base field.
  A river-shaped mask or cave threshold still needs a separate shaping/carving step.
- **Simplex is not universally faster or smoother.** Lattice geometry and evaluation cost differ; benchmark the
  specific implementation, dimension and target GPU. Neither base algorithm automatically produces a layered cloud.
- **Value noise can be smooth.** The library interpolates random corner values with a quintic fade. Blocky values
  come from omitting interpolation or deliberately quantizing the coordinates.
- **Billow and ridges reshape signed noise per octave.** Taking `abs` after the entire fBm sum gives a different
  field. This library's billow also rounds lobes and weights later octaves.
- **Hybrid is a composition strategy.** `hybrid_terrain_height` is this repository's artistic bounded mixture. It is
  not an implementation of Musgrave's specific hybrid-multifractal recurrence.

## Ten small recipes

Each function is a separate usable recipe. Inputs are world/texture coordinates, not pixel coordinates. The normal
shader bundler resolves all library dependencies. Samples intended as masks are clamped into [0,1]; height, density
and material values can then use their own units. These examples are compile-checked with the references.

### 1. Perlin-style: broad hills

Start with one octave so scale is easy to understand. A low frequency controls large landforms. Multiply the
returned value by the desired world-space height. Use `gradient_noise2d_deriv` when analytical slope is needed.

```wgsl
fn study_broad_hills(world: vec2<f32>) -> f32 {
    return clamp(0.5 + 0.7 * gradient_noise2d(world * 0.35), 0.0, 1.0);
}
```

### 2. Voronoi: constant-width cracks

Use distance to the cell border, not just F2−F1, when a crack must keep a consistent width. `pixel_width` and
`crack_width` below are in cell-coordinate units. For a sample at `world * 3.0`, scale its footprint by 3 too.

WGSL helper for exact distance to the nearest Voronoi cell border (returns `vec3<f32>(border_distance, mr.x, mr.y)`; not in `wesl/noise.wesl`, whose `voronoi2d` returns F1, F2−F1 and a cell hash):

```wgsl
fn voronoi_border2d(p: vec2<f32>, jitter: f32) -> vec3<f32> {
    let ip = floor(p);
    let fp = fract(p);
    var mg = vec2<f32>(0.0);
    var mr = vec2<f32>(0.0);
    var md = 8.0;
    for (var j = -1; j <= 1; j = j + 1) {
        for (var i = -1; i <= 1; i = i + 1) {
            let g = vec2<f32>(f32(i), f32(j));
            let r = g + jitter * hash22(ip + g) - fp;
            let d = dot(r, r);
            if (d < md) { md = d; mr = r; mg = g; }
        }
    }
    md = 8.0;
    for (var j = -2; j <= 2; j = j + 1) {
        for (var i = -2; i <= 2; i = i + 1) {
            let g = mg + vec2<f32>(f32(i), f32(j));
            let r = g + jitter * hash22(ip + g) - fp;
            if (dot(mr - r, mr - r) > 1e-5) {
                md = min(md, dot(0.5 * (mr + r), normalize(r - mr)));
            }
        }
    }
    return vec3<f32>(md, mr);
}
```

```wgsl
fn study_cracks(world: vec2<f32>, crack_width: f32, pixel_width: f32) -> f32 {
    var border: f32 = voronoi_border2d(world * 3.0, 0.85).x;
    var aa: f32 = max(pixel_width * 3.0, 0.0001);
    return 1.0 - smoothstep(crack_width - aa, crack_width + aa, border);
}
```

Mix a dark crack material with a per-cell rock color. Extruding or displacing this mask creates actual geometry;
the noise alone is only a scalar texture.

### 3. Simplex: churning water or lava

Rotate the lattice gradients to change the pattern in place. The `.yz` derivatives can perturb a normal. This is
flow-like animation; it does not solve fluid dynamics or conserve transported material.

WGSL simplex noise with analytic derivatives and rotatable gradients (not in `wesl/noise.wesl`). Returns `vec3<f32>(value, d/dx, d/dy)`:

```wgsl
fn simplex_noise2d_deriv_rot(p: vec2<f32>, rotation: f32) -> vec3<f32> {
    let skew = 0.36602540378;
    let unskew = 0.21132486541;
    let cell = floor(p + (p.x + p.y) * skew);
    let d0 = p - cell + (cell.x + cell.y) * unskew;
    let o = select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), d0.x > d0.y);
    let corners = array<vec2<f32>, 3>(cell, cell + o, cell + 1.0);
    let offsets = array<vec2<f32>, 3>(d0, d0 - o + unskew, d0 - 1.0 + 2.0 * unskew);
    let spin = rot2(rotation);
    var sum = vec3<f32>(0.0);
    for (var k = 0; k < 3; k = k + 1) {
        let d = offsets[k];
        let t = max(0.5 - dot(d, d), 0.0);
        let g = spin * lattice_gradient2d(corners[k]);
        let gd = dot(g, d);
        let t3 = t * t * t;
        sum += vec3<f32>(t3 * t * gd, t3 * t * g - 8.0 * t3 * gd * d);
    }
    return 99.2 * sum;
}

fn simplex_noise2d_deriv(p: vec2<f32>) -> vec3<f32> {
    return simplex_noise2d_deriv_rot(p, 0.0);
}
```

```wgsl
fn study_churning_surface(world: vec2<f32>, time: f32) -> vec3<f32> {
    return simplex_noise2d_deriv_rot(world * 2.0, time * 0.3);
}
```

The returned gradient is with respect to the scaled input. Multiply `.yz` by 2.0 for derivatives with respect to
`world`. Add more octaves explicitly if the surface needs multiple detail scales.

### 4. fBm: cloud coverage

Combine several frequency bands, then threshold the result into a coverage mask. For a volume, sample
`fbm3d` and multiply it by a height profile before integrating density and light.

```wgsl
fn study_cloud_coverage(world: vec2<f32>, time: f32) -> f32 {
    var n: f32 = 0.5 + 0.5 * fbm2d(world * 0.8 + vec2<f32>(time * 0.03, 0.0), 5, 2.0, 0.5);
    return smoothstep(0.43, 0.65, n);
}
```

Use `eroded_fbm` for a terrain-specific slope-damped look. Its result suggests erosion visually; it is not a
simulation of rainfall, sediment transport or drainage.

### 5. Domain warp: marble veins

Warp the field, then feed it into a band pattern. This gives controllable veins rather than assuming the warped
scalar itself looks like marble. Stronger warp and extra octaves cost more and can alias.

WGSL two-stage domain warp that also writes the intermediate warp vectors `q` and `r` (the library `domain_warp2d` returns only the warped value):

```wgsl
fn domain_warp2d_qr(p: vec2<f32>, strength: f32, octaves: i32, q: ptr<function, vec2<f32>>, r: ptr<function, vec2<f32>>) -> f32 {
    *q = vec2<f32>(
        fbm2d(p, octaves, 2.0, 0.5),
        fbm2d(p + vec2<f32>(3.1, 7.4), octaves, 2.0, 0.5),
    );
    *r = vec2<f32>(
        fbm2d(p + strength * (*q) + vec2<f32>(9.7, 2.6), octaves, 2.0, 0.5),
        fbm2d(p + strength * (*q) + vec2<f32>(6.3, 1.9), octaves, 2.0, 0.5),
    );
    return fbm2d(p + strength * (*r), octaves, 2.0, 0.5);
}
```

```wgsl
fn study_marble_veins(world: vec2<f32>) -> f32 {
    var q: vec2<f32>;
    var r: vec2<f32>;
    var field: f32 = domain_warp2d_qr(world * 1.2, 3.0, 5, &q, &r);
    var bands: f32 = 0.5 + 0.5 * sin(world.x * 4.0 + 8.0 * field);
    return smoothstep(0.25, 0.8, bands);
}
```

Blend cream/charcoal materials with this mask. Use `q` and `r` separately for mineral color variation. The complete
[`templates/material_2d/`](../templates/material_2d/) is a good starting point for a colored warped material.

### 6. Value: smooth masks and retro blocks

Compare the interpolated field against deliberately blocky cells. `hash12` takes integer cell IDs. The blocky
version is intentionally discontinuous and unsuitable for smooth geometric displacement.

```wgsl
fn study_value_variants(world: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(value_noise2d(world * 4.0), hash12(floor(world * 4.0)));
}
```

Use the first channel for cheap roughness or weather masks; use the second for per-tile random colors, pixel art
or quick region prototypes. A hash and interpolated value noise have different spatial continuity.

### 7. Cellular / Worley: regions and foam

The same point distribution can drive several effects. `voronoi2d(...).z` is a cell hash for stable region choices;
`.x` is F1, `.y` is F2−F1. F2−F1 is useful for stylized boundaries but is not exact border distance.

```wgsl
fn study_cellular_channels(world: vec2<f32>) -> vec3<f32> {
    var cell: vec3<f32> = voronoi2d(world * 3.0, 0.85);
    var region: f32 = cell.z;
    var foam: f32 = 1.0 - smoothstep(0.03, 0.16, cell.y);
    return vec3<f32>(clamp(cell.x, 0.0, 1.0), foam, region);
}
```

The fast 3×3 search is a neighborhood approximation; F2 can miss a candidate at high jitter, as documented for
`voronoi2d`. Use `voronoi_border2d` (recipe 2) when you need exact border distance. For Manhattan/Chebyshev metrics or
3D cellular fields, inspect FastNoise Lite's implementation instead of silently reinterpreting Euclidean F1/F2.

### 8. Ridged: mountain crests

Use `ridged_fbm2d` as a terrain detail layer or as a thresholded vein mask. The inverted absolute-value construction
creates crests; octave weighting gathers fine detail along them.

```wgsl
fn study_mountain_crests(world: vec2<f32>) -> f32 {
    return ridged_fbm2d(world * 1.6, 6, 2.0, 0.5);
}
```

Mix this with a lower-frequency base so every region is not equally mountainous. Displacement still needs normals,
bounded march steps and distance-dependent detail filtering.

### 9. Billow: puffy density

Use the 3D overload for a solid density field. Combine it with a vertical envelope and a threshold. The envelope
below is zero outside a chosen cloud layer; the result still needs volume integration to look like a cloud.

WGSL 3D billow fBm (not in `wesl/noise.wesl`, which ships `billow_fbm2d`):

```wgsl
fn billow_fbm3d(p_in: vec3<f32>, octaves: i32) -> f32 {
    let octave_rotation = mat3x3<f32>(
        vec3<f32>(0.00, 0.80, 0.60),
        vec3<f32>(-0.80, 0.36, -0.48),
        vec3<f32>(-0.60, -0.48, 0.64),
    );
    var p = p_in;
    var sum = 0.0;
    var amp = 0.5;
    var weight = 1.0;
    var norm = 0.0;
    for (var i = 0; i < octaves; i = i + 1) {
        var n = min(abs(gradient_noise3d(p)) * 1.4, 1.0);
        n = n * (2.0 - n);
        sum += amp * n * weight;
        norm += amp;
        weight = clamp(n * 1.5, 0.0, 1.0);
        amp *= 0.5;
        p = 2.01 * (octave_rotation * p) + vec3<f32>(17.13, -3.71, 5.29);
    }
    return sum / max(norm, 1e-8);
}
```

```wgsl
fn study_puffy_density(world: vec3<f32>) -> f32 {
    var layer: f32 = smoothstep(0.0, 0.4, world.y) * (1.0 - smoothstep(1.4, 2.0, world.y));
    return layer * smoothstep(0.08, 0.4, billow_fbm3d(world * 0.9, 5));
}
```

See [rendering pipeline](rendering-pipeline.md) "Volumes" for a complete lighting/integration pipeline; this recipe supplies an alternative
density shape, not a replacement for that pipeline.

### 10. Hybrid: a reusable terrain height

The new library helper warps coordinates, combines broad fBm, ridged detail and cellular breakup, then clamps
the artistic height into [0,1]. It clamps octave count to [1,12] so zero octaves cannot divide by zero.

WGSL hybrid terrain height (not in `wesl/noise.wesl`):

```wgsl
fn hybrid_terrain_height(p: vec2<f32>, octaves: i32) -> f32 {
    let count = clamp(octaves, 1, 12);
    let warp = vec2<f32>(
        fbm2d(p * 0.35, count, 2.0, 0.5),
        fbm2d(p * 0.35 + vec2<f32>(19.1, -7.3), count, 2.0, 0.5),
    );
    let q = p + 0.8 * warp;
    let broad = 0.5 + 0.5 * fbm2d(q * 0.45, count, 2.0, 0.5);
    let ridges = ridged_fbm2d(q * 1.7, count, 2.0, 0.5);
    let cells = 1.0 - clamp(voronoi2d(q * 2.5, 0.75).x, 0.0, 1.0);
    return clamp(0.45 * broad + 0.45 * ridges + 0.10 * cells, 0.0, 1.0);
}
```

```wgsl
fn study_hybrid_height(world: vec2<f32>) -> f32 {
    return hybrid_terrain_height(world * 0.8, 5);
}
```

This is a practical recipe with editable weights, not a universal definition of hybrid noise. Bake it into a game
heightmap or multiply it by a vertical scale for geometry. Biome/material masks should use slope as well as height.

## Putting it together

Build fields with separate jobs: broad hills for silhouette, ridges for mountains, cells for material breakup,
warping for less regular placement, and a shaped contour for a river. Adding every field with equal weight tends
to make a busy surface with no visual hierarchy.

```wgsl
fn study_terrain_and_river(world: vec2<f32>) -> vec2<f32> {
    var height: f32 = hybrid_terrain_height(world, 5);
    var bend: f32 = 0.9 * fbm2d(vec2<f32>(world.y * 0.36, 2.7), 4, 2.0, 0.5);
    var river_distance: f32 = abs(world.x - bend);
    var water: f32 = 1.0 - smoothstep(0.10, 0.175, river_distance);
    height = mix(height, 0.19, water);
    return vec2<f32>(height, water);
}
```

The river is a designed warped channel; it does not find downhill drainage. Noise cannot promise a traversable
game level, connected cave system or physically valid river network without additional constraints.

## Building and validating noise shaders in Bevy

Use the `noise` and `hash` WESL modules (`wesl/noise.wesl`, `wesl/hash.wesl`) with the starter templates in
`templates/material_2d/`, `templates/material_3d/`, or `templates/fullscreen_raymarch/`.

From the skill directory, validate or bundle a shader into standalone plain WGSL:

```sh
python3 scripts/wgsl_tools.py check path/to/shader.wesl --require-naga
python3 scripts/wgsl_tools.py bundle path/to/shader.wesl -o out.wgsl
```

## Tuning and production use

| Control | Effect | Starting point / caution |
|---|---|---|
| Input frequency | Feature size | Multiply coordinates; larger numbers make smaller features |
| Octaves | Number of detail bands | 4–6 to start; reduce distant or tiny detail; zero octaves return zero for fBm, turbulence, billow and ridges |
| Lacunarity | Frequency multiplier per octave | About 2; noninteger values and rotations reduce aligned repetition |
| Persistence | Amplitude multiplier per octave | About 0.5; larger values add roughness; do not feed negative/nonfinite values |
| Warp strength | Amount of coordinate displacement | 0 for comparison; about 1–3 for exploration; steep warps need filtering |
| Jitter | Cell irregularity | [0,1]; smaller is more regular; changing it moves feature points |
| Threshold / smoothstep | Occupancy and transition | Separate scalar fields from their masks; never use equal smoothstep edges |
| World-space scale | Geometric height or density | Keep normalized noise distinct from meters or extinction coefficients |

For grain on a receding surface, fade fBm octaves by the pixel width in **noise lattice cells** (drop octaves whose
period approaches two pixels). In uniform fragment
control flow, use the larger of `length(dpdx(q))` and `length(dpdy(q))` for noise coordinates `q`. Inside a
ray-hit branch, estimate surface width from pixel angle × hit distance divided by the absolute view-normal
cosine, then multiply by the material frequency. Apply this separately to snow and grain.
With eight requested octaves and a footprint of 0.125 cells, only two noise evaluations survive. At 0.5 cells
the result is the mean. Use this for material detail. Changing the field used for intersections can move a silhouette.

For a volume, use a footprint-filtered 3D fBm (skip octaves whose period approaches the footprint) with all distances in the lattice space of `q`.
For isotropic scale `s`, start with `s * max(t * pixel_angle, ds)` for distance `t` and ray step `ds`.
A footprint of 0.5 removes all bands. At zero footprint the result matches `fbm2d(q, octaves, 2.02, 0.5)` (or `fbm3d` for volumes).
The cloud study deliberately filters less along grazing rays to retain distant form. Verify that choice in
motion and against the Still preset. The light march has its own step length and footprint.

For normals, account for the input frequency in the chain rule. For raymarching, noise-displaced or warped fields
are generally not exact SDFs: bound derivatives or use conservative steps. For materials, evaluate colors in linear
space, tonemap HDR once, then encode to sRGB once. Grayscale previews here intentionally display normalized values
directly, so the scalar distributions remain easy to compare.

For games, evaluate in stable world/chunk coordinates to avoid seams, bake expensive static combinations when
appropriate, and use LOD for distant octaves. Do not assume this library's noise tiles at arbitrary periods.

## Primary sources and external code

The local library stays original MIT code. These are primary sources and independently usable implementations,
not vendored dependencies. Preserve each project's notices if reusing its actual code; an article being readable
does not grant permission to copy its shader. Links checked 2026-10-18.

| Technique | Author-maintained source / actual code | Terms and role |
|---|---|---|
| Classic Perlin | [Ken Perlin's improved-noise reference](https://cs.nyu.edu/~perlin/noise/) and [Gustavson's classic 2D Perlin noise (webgl-noise)](https://github.com/stegu/webgl-noise) | Perlin page is the algorithm reference; webgl-noise code is MIT, with different sample values from this repo |
| Simplex | [webgl-noise 2D simplex](https://github.com/stegu/webgl-noise), [psrdnoise](https://github.com/stegu/psrdnoise) | MIT implementations; rotating/periodic and higher-dimensional variants differ from this library's API |
| Voronoi / Worley | [Gustavson's 2D cellular noise (webgl-noise)](https://github.com/stegu/webgl-noise), [FastNoise Lite](https://github.com/Auburn/FastNoiseLite) | MIT; cellular return modes and distance metrics vary |
| Value | [FastNoise Lite](https://github.com/Auburn/FastNoiseLite) | MIT; value and value-cubic implementations |
| fBm, ridges, warping | [The Book of Shaders, chapter 13](https://thebookofshaders.com/13/) and [FastNoise Lite](https://github.com/Auburn/FastNoiseLite) | Author-written explanation; MIT code alternative in FastNoise Lite; no book code copied here |
| Cellular construction | [The Book of Shaders, chapter 12](https://thebookofshaders.com/12/) | Author-written explanation of feature points, nearest distances and borders; no code copied |
| Billow | [libnoise Billow documentation](https://libnoise.sourceforge.net/docs/classnoise_1_1module_1_1Billow.html) | Explains absolute-value-per-octave billow; its signed/scaled output differs from this library's [0,1] weighted variant |
| Domain warp theory | [Quilez: domain warping](https://iquilezles.org/articles/warp/) | Existing library technique credit; article URL retained, direct retrieval unavailable during this update; chapter 13 above provides an accessible explanation |
| Hybrid composition | `hybrid_terrain_height` (helper below) and a top-down terrain map in [`templates/material_2d/`](../templates/material_2d/) | Original MIT example composing the cited primitives; no single canonical algorithm matches the image's generic label |

For external code covering multiple host languages, [FastNoise Lite](https://github.com/Auburn/FastNoiseLite) ships
Perlin, value, cellular, fractal modes and domain warping. Its OpenSimplex2 variants should not be described as the
same implementation as classic simplex. [webgl-noise](https://github.com/stegu/webgl-noise) also ships classic and
simplex 3D/4D variants. Their performance claims refer to their own code and tests, not this repository.
