# Modeling With the WESL/WGSL Library


How to build shapes and patterns with `wesl/`: the scene contract, which distances can be trusted for what,
blending, repetition, deformation, noise, and the WGSL pitfalls that break shaders in Bevy.

## Contents

- [Workflow](#workflow)
- [Coordinates and local spaces](#coordinates-and-local-spaces)
- [Exact, bound, approx](#exact-bound-approx)
- [Booleans and smooth blends](#booleans-and-smooth-blends)
- [Repetition](#repetition)
- [Deformation, displacement and warps](#deformation-displacement-and-warps)
- [From 2D to 3D](#from-2d-to-3d)
- [Noise and hashing](#noise-and-hashing)
- [Shaping functions](#shaping-functions)
- [WGSL and Bevy pitfalls](#wgsl-and-bevy-pitfalls)
- [Debugging fields](#debugging-fields)

## Workflow

1. Find building blocks: `python3 scripts/wgsl_tools.py search capsule smooth` or read `references/library-index.md`.
2. Import library helpers via WESL (`import super::bevy_shader_coding::sdf3d::sd_capsule;`) or reference them without pasting copies.
3. Bundle (optional): `python3 scripts/wgsl_tools.py bundle path/to/shader.wesl -o out.wgsl` inlines imported library modules into a single standalone plain WGSL file.
4. Check: `python3 scripts/wgsl_tools.py check path/to/shader.wesl --require-naga` lints for GLSL/naga_oil leftovers, sine hashes, and alignment issues, and validates with `naga` when installed.

Scene contract for raymarching: define `fn scene_map(p: vec3<f32>) -> vec2<f32>` returning `vec2(distance, material_id)`. `raymarch`,
`calc_normal`, `soft_shadow`, `calc_ao` and `sdf_thickness` all call it. Combine objects with plain comparisons:

The example uses the `sd_round_cone` helper defined below (`wesl/sdf3d.wesl` also has `sd_capped_cone` for frustums and capped cones):

```wgsl
fn sd_round_cone(p: vec3<f32>, r1: f32, r2: f32, h: f32) -> f32 {
    let b = (r1 - r2) / h;
    let a = sqrt(1.0 - b * b);
    let q = vec2<f32>(length(p.xz), p.y);
    let k = dot(q, vec2<f32>(-b, a));
    if (k < 0.0) { return length(q) - r1; }
    if (k > a * h) { return length(q - vec2<f32>(0.0, h)) - r2; }
    return dot(q, vec2<f32>(a, b)) - r1;
}
```

```wgsl
fn scene_map(p: vec3<f32>) -> vec2<f32> {
    var res: vec2<f32> = vec2<f32>(p.y, 1.0);                                  // ground, material 1
    var body: f32 = sd_round_cone(p - vec3<f32>(0.0, 0.3, 0.0), 0.35, 0.18, 0.6);
    if (body < res.x) { res = vec2<f32>(body, 2.0); }                     // material 2
    return res;
}
```

## Coordinates and local spaces

- Screen: Bevy UVs (`in.uv` in a material or fullscreen fragment shader) run 0..1 with (0, 0) at the top-left and +Y down.
  For centred, aspect-correct, +Y-up coordinates use the library helper `uv_bevy_y_up(in.uv, settings.resolution)`
  from `wesl/camera.wesl` (or `frag_coord_to_uv(in.position.xy, resolution)` when the fragment takes `@builtin(position)`).
  One pixel is `2.0 / settings.resolution.y` in these units.
- Move or rotate the point, never the shape: `sd_box(p - center, size)`, `q = vec3<f32>(rq.x, q.y, rq.y)` where `rq = rot2(angle) * q.xz`.
  `rot2(a) * v` rotates v counter-clockwise by a. A hand-written `mat2x2<f32>(c, s, -s, c)` rotates the other way.
- Uniform scale keeps distances exact if you scale the result back: `sd_shape(p / s) * s`.
  Non-uniform scale is only a bound: multiply by the smallest scale factor.
- Mirror for symmetry, then break it: `p.x = abs(p.x)` makes two eyes from one; add asymmetry after.

## Exact, bound, approx

Every SDF in the library is tagged and tested on the GPU (`tests/properties.py`):

| Tag | Meaning | Safe for |
|---|---|---|
| `@exact` | true Euclidean distance | marching, soft shadows, AO, offsets (`op_round`, `op_onion`), smooth blends with predictable width |
| `@bound` | never overestimates (Lipschitz <= 1) | marching (may take more steps), shadows; offsets come out uneven |
| `@approx` | exact surface, may overestimate | march with `step_scale` 0.7-0.8; avoid for offsets and onion shells |

Lipschitz constant L: how fast the field can change per unit of movement. Sphere tracing is safe only if L <= 1;
otherwise steps overshoot and punch holes or show striping. When L > 1 (displacement, warps, twist), either divide
the distance by L or pass `step_scale = 1/L` to `raymarch`.

## Booleans and smooth blends

- `op_union` (min) is exact outside but too deep inside. `op_intersect` and `op_subtract` (max) are exact inside but
  underestimate outside. All are safe to march.
- When interior distances matter (inner-penumbra shadows, thickness, `op_onion` of a union), prefer an exact concave
  primitive: `sd_death_star` (sphere minus sphere), `sd_cut_hollow_sphere`, or 2D `sd_moon` / `sd_arc` extruded or revolved.
- `op_smooth_union(a, b, k)`: k is the blend width in distance units; shapes start blending when `|a - b| < k`, and the
  maximum bulge is `k/4`. For close-up glossy surfaces, a C2 smooth union avoids a visible seam in highlights.
- Keep the blend weight `h` from the smooth-union formula to blend material colors across the join (skin into cloth, glaze into
  glaze). See `templates/fullscreen_raymarch/`.
- Smooth unions are not associative. Blend in a fixed order (torso, then limbs, then details), and keep k smaller
  than the smallest feature being blended.
- `op_chamfer_union`, `op_stairs_union`, `op_engrave` assume the surfaces meet at about 90 degrees. Keep r much smaller
  than the objects.

WGSL helpers for exact concave primitives and chamfer-style blends (not in `wesl/`):

```wgsl
// SDF and operator helpers referenced in this guide (WGSL ports; not in wesl/).
// Sphere of radius ra minus a sphere of radius rb whose centre is d away along +X.
fn sd_death_star(p: vec3<f32>, ra: f32, rb: f32, d: f32) -> f32 {
    let a = (ra * ra - rb * rb + d * d) / (2.0 * d);
    let b = sqrt(max(ra * ra - a * a, 0.0));
    let q = vec2<f32>(p.x, length(p.yz));
    if (q.x * b - q.y * a > d * max(b - q.y, 0.0)) {
        return length(q - vec2<f32>(a, b));
    }
    return max(length(q) - ra, -(length(q - vec2<f32>(d, 0.0)) - rb));
}

// Hollow sphere of radius r and thickness t, cut at height h.
fn sd_cut_hollow_sphere(p: vec3<f32>, r: f32, h: f32, t: f32) -> f32 {
    let w = sqrt(r * r - h * h);
    let q = vec2<f32>(length(p.xz), p.y);
    let dq = select(abs(length(q) - r), length(q - vec2<f32>(w, h)), h * q.x < w * q.y);
    return dq - t;
}

fn op_chamfer_union(a: f32, b: f32, r: f32) -> f32 {
    return min(min(a, b), (a + b - r) * 0.70710678);
}

fn op_stairs_union(a: f32, b: f32, r: f32, n: f32) -> f32 {
    let st = r / n;
    let u = b - r;
    return min(min(a, b), 0.5 * (u + a + abs(mod_f32(u - a + st, 2.0 * st) - st)));
}

fn op_engrave(a: f32, b: f32, r: f32) -> f32 {
    return max(a, (a + r - abs(b)) * 0.70710678);
}
```

## Repetition

`op_rep(p, s)` evaluates a single cell. That is exact only when every instance is identical and stays inside its
own cell. If instances vary (random height, radius, rotation, jitter), the nearest surface may belong to a neighbor
cell. Then you must check the neighbors on the side the point leans toward:

WGSL helper for centered cell IDs (not in `wesl/domain.wesl`, whose `op_rep` returns the repeated local coordinate):

```wgsl
fn dom_repeat_id(p: vec2<f32>, s: vec2<f32>) -> vec2<f32> {
    return floor(p / s + 0.5);
}
```

```wgsl
fn sd_pillar_field(p: vec3<f32>, spacing: f32) -> f32 {
    var id: vec2<f32> = dom_repeat_id(p.xz, vec2<f32>(spacing));
    var side: vec2<f32> = sign(p.xz - spacing * id);
    var d: f32 = 1e10;
    for (var j = 0; j < 2; j = j + 1) {
    for (var i = 0; i < 2; i = i + 1) {
        var cell: vec2<f32> = id + vec2<f32>(f32(i), f32(j)) * side;
        var h: f32 = mix(0.5, 2.0, hash12(cell));
        var q: vec3<f32> = vec3<f32>(p.x - spacing * cell.x, p.y - h, p.z - spacing * cell.y);
        d = min(d, sd_round_box(q, vec3<f32>(0.2, h, 0.2), 0.03));
    }
    }
    return d;
}
```

Polar repetition has the same rule. `op_rep_polar` is exact for shapes symmetric about their sector's center line. For
asymmetric or varying petals, evaluate the sector and the neighbor p leans toward. `dom_polar_pair` returns both ids
and `dom_polar_sector` rotates into either one:

WGSL helpers used by the petal ring (not in the `wesl/` library):

```wgsl
fn dom_polar_pair(p: vec2<f32>, n: f32) -> vec2<f32> {
    if (dot(p, p) < 1e-20) { return vec2<f32>(0.0, 1.0); }
    let sector = TAU / n;
    let a = atan2(p.y, p.x) / sector;
    let id = floor(a + 0.5);
    return mod_v2(vec2<f32>(id, id + select(-1.0, 1.0, a >= id)), vec2<f32>(n));
}

fn dom_polar_sector(p: vec2<f32>, id: f32, n: f32) -> vec2<f32> {
    return rot2(-id * TAU / n) * p;
}

fn sd_uneven_capsule(p_in: vec2<f32>, r1: f32, r2: f32, h: f32) -> f32 {
    var p = p_in;
    p.x = abs(p.x);
    let b = (r1 - r2) / h;
    let a = sqrt(1.0 - b * b);
    let k = dot(p, vec2<f32>(-b, a));
    if (k < 0.0) { return length(p) - r1; }
    if (k > a * h) { return length(p - vec2<f32>(0.0, h)) - r2; }
    return dot(p, vec2<f32>(a, b)) - r1;
}
```

```wgsl
fn sd_petal_ring(p: vec2<f32>, n: f32) -> f32 {
    var ids: vec2<f32> = dom_polar_pair(p, n);
    var d: f32 = 1e10;
    for (var i = 0; i < 2; i = i + 1) {
        var k: f32 = select(ids.y, ids.x, (i == 0));
        var q: vec2<f32> = dom_polar_sector(p, k, n);                  // this sector's center line on +X
        var len: f32 = 0.5 + 0.2 * hash11(k);                 // per-petal length
        d = min(d, sd_uneven_capsule(vec2<f32>(q.y, q.x - 0.15), 0.08, 0.02, len));
    }
    return d;
}
```

Other repetition tools: `op_rep_lim` (finite grids of windows, keys, posts), `op_mirror_x` (neighbors
flipped so border-touching shapes join seamlessly), coordinate folding with `abs` (kaleidoscopes, KIFS fractals).

## Deformation, displacement and warps

| Operation | Lipschitz after the change | Fix |
|---|---|---|
| `op_twist_y(p, k)`, max radius R | `L = a/2 + sqrt(1 + a*a/4)`, a = k_r | divide by L |
| `op_cheap_bend(p, k)` | about `1 + k_r` | divide by L |
| displacement `d + A * n(p)` | `1 + A * Lip(n)`; for `sin(f x)` terms Lip = f | step_scale = 1/L |
| domain warp `d(p + A * w(p))` | `1 + A * Lip(w)` | step_scale = 1/L; large warps fold space |

Get as close as possible with exact operations first, then add the smallest displacement that reads.

## From 2D to 3D

- `op_extrude(p, d2(p.xy), h)` turns any exact 2D shape into an exact slab: logos, coins, cookie cutters, petals with
  thickness.
- `op_revolve(p, o)` returns a 2D point for a profile: vases, bottles, chess pieces, mushrooms, wheels.
- `op_elongate(p, h)` stretches a shape and keeps interior distances exact: `sd_sphere(e.xyz, r) + e.w` is a capsule.

## Noise and hashing

- Hashes take integer-valued inputs (cell ids, pixel coordinates, frame numbers) and drop fractions, which avoids
  undefined negative float-to-uint conversion and the -0.0 vs 0.0 mismatch. Scale continuous values first.
- Never use `fract(sin(dot(p, k)) * 43758.5453)`: `sin` precision is undefined across GPUs, so the pattern changes
  between machines and degrades at large coordinates.
- Use noise in tiers: low frequency for silhouette and mass, mid for material breakup, high for grain. Do not use
  the same noise for shape, color and roughness. Offset or rotate the inputs so the controls stay independent.
- Picking a noise: `gradient_noise2d` / `fbm2d` (or `fbm3d`) for general use, `simplex_noise2d_deriv` (recipe in `noise-use-cases.md`) for isotropic noise with a gradient (animate
  its rotation for flow noise that churns in place), `value_noise2d_deriv` / `gradient_noise2d_deriv` when you need
  analytic normals, `eroded_fbm` (recipe in `terrain-production.md`) for mountains, `ridged_fbm2d` for crests and veins, `summed absolute noise (turbulence) for creased fire and
  marble veins, `billow_fbm2d` for puffy lobes, `domain_warp2d` for marble and smoke, `voronoi2d` for cells and stones,
  `voronoi_border2d` (recipe 2 in `noise-use-cases.md`) for constant-width cracks and leading, `curl_noise2d` for divergence-free swirling flow.
- Keep coordinates bounded: float precision is about 0.001 at 1e4 and 0.008 at 1e5. Wrap long animations with `mod_f32`.

## Shaping functions

`wesl/common.wesl` has the classic art-control curves: `linearstep`, `cubic_pulse` (bands and rings), `exp_impulse`
(impacts, heartbeats), `gain` (contrast around 0.5), `parabola` (petal and leaf width along length),
`almost_identity` (soft floors). Name masks by their visual role (`snow_mask`, `rim_mask`) and show each as grayscale
before it drives color.

## WGSL and Bevy pitfalls

- No ternary `?:` operator: use `select(false_value, true_value, condition)`, which does not take structs. Pack results into `vec2<f32>`/`vec4<f32>`, or use `if`.
- No implicit conversions: `i32` and `f32` never mix. Write `2.0`, `0.0`, `1.0`, and use `f32(i)` / `i32(x)` explicitly.
- No swizzle assignment (`q.xz = ...`): rebuild the vector, e.g. `q = vec3<f32>(r.x, q.y, r.y)`.
- Function parameters are immutable: copy a parameter into a `var` before modifying it.
- WGSL `%` truncates toward zero; use `mod_f32` / `mod_v2` / `mod_v3` for floor-based modulo (always >= 0 for y > 0). `i32(x)` truncates toward zero, so floor before converting.
- `round()` at .5 is implementation-defined. Use `floor(x + 0.5)`.
- `atan2(y, x)` at (0, 0), `pow(negative, y)`, `sqrt(negative)`, `acos(|x| > 1)`, `log2(0)` and
  `normalize(vec3<f32>(0.0))` produce NaN. Clamp or guard; one NaN poisons an AA average.
- `smoothstep(e0, e1, x)` with `e0 >= e1` is undefined in WGSL. Use `1.0 - smoothstep(e1, e0, x)`.
- `dpdx`/`dpdy`/`fwidth` are undefined inside non-uniform branches and loops. Compute them before branching, or use
  an explicit pixel size.
- Keep `scene_map` small: it is called many times per pixel (marching, normals, shadows, AO), so its cost multiplies.
- Pass debug modes and art controls as fields of the material uniform (`debug_mode: u32`), not as preprocessor defines.
- Bevy 0.20 loads `.wesl` (and plain `.wgsl`); there is no preprocessor, so use WESL `@if` for conditional code.

## Debugging fields

Use the `debug_mode: u32` material uniform convention (see `wesl/debug.wesl` and `composition-and-debugging.md`):
`0` final, `1` distance field, `2` normals, `3` material ids, `4` step count, `5` masks, `6` lighting terms.

- `debug_distance(d)` on a 2D slice through the scene reveals wrong signs, bad scale and kinked blends.
- `debug_steps(steps, max_steps)` (or `heatmap`) finds expensive regions and overshooting fields (bright speckle near edges).
- If a field is noisy in grayscale, it will be noisy after coloring. Fix the field, not the palette.
