# Formula-Code Couples: Heightfields, Density Fields, and Atmosphere


Use this file when the task needs equation-to-code translation for heightfield synthesis, stratified material fields, instanced density fields, accumulation masks, atmosphere, coverage fields, and heightfield rendering.

Each couple has:

- Equation: the compact mathematical idea.
- WGSL: a Bevy 0.20 WESL/WGSL implementation.
- Visual result: what should appear when the formula is correct.
- Debug view: the simplest way to inspect it.

## Contents

- [1. Smooth Cell Interpolation](#1-smooth-cell-interpolation)
- [2. Quintic Interpolation for Better Normals](#2-quintic-interpolation-for-better-normals)
- [3. Polynomial Patch Terrain](#3-polynomial-patch-terrain)
- [4. Rotated Octave Matrix](#4-rotated-octave-matrix)
- [5. Base Shape Plus Detail](#5-base-shape-plus-detail)
- [6. Heightfield Normal](#6-heightfield-normal)
- [7. Heightfield Ray March](#7-heightfield-ray-march)
- [8. Diffuse Terrain Lighting](#8-diffuse-terrain-lighting)
- [9. Heightfield Self Shadow](#9-heightfield-self-shadow)
- [10. Slope Mask](#10-slope-mask)
- [11. Altitude Mask](#11-altitude-mask)
- [12. Stratified Three-Channel Material Mix](#12-stratified-three-channel-material-mix)
- [13. Atmospheric Fog](#13-atmospheric-fog)
- [14. Height Fog](#14-height-fog)
- [15. Sky Gradient](#15-sky-gradient)
- [16. Atmospheric Coverage Field](#16-atmospheric-coverage-field)
- [17. Coverage Horizon Fade](#17-coverage-horizon-fade)
- [18. Directional Coverage Lighting](#18-directional-coverage-lighting)
- [19. Instance Placement Grid](#19-instance-placement-grid)
- [20. Instance Suitability Field](#20-instance-suitability-field)
- [21. Volumetric Clump Density](#21-volumetric-clump-density)
- [22. Upward-Facing Accumulation Mask](#22-upward-facing-accumulation-mask)
- [23. Layered Sinusoidal Ridge](#23-layered-sinusoidal-ridge)
- [24. Curvilinear Basin/Path Mask](#24-curvilinear-basinpath-mask)
- [25. Distance-Based Detail Reduction](#25-distance-based-detail-reduction)
- [26. Complete Terrain Shade Skeleton](#26-complete-terrain-shade-skeleton)

Names here describe geometry, not subjects, so the formulas stay reusable. `subject-routing.md` maps them to subjects (for example, "bilobed carrier" is a head or torso). Helpers such as `sd_ellipsoid`, `op_smooth_union`, `hash12` and `fbm2d` come from `wesl/` and are verified there.

## 1. Smooth Cell Interpolation

Equation:

```text
i = floor(p)
f = fract(p)
s(f) = f^2(3 - 2f) or f^3(6f^2 - 15f + 10)
h = bilerp(h00, h10, h01, h11, s)
```

WGSL:

`hash12` is the integer PCG hash from `wesl/hash.wesl` (bit-exact on every GPU; no sine).

```wgsl
fn smooth_cell(p: vec2<f32>) -> f32 {
    var i: vec2<f32> = floor(p);
    var f: vec2<f32> = fract(p);
    var s: vec2<f32> = f*f*(3.0 - 2.0*f);
    var h00: f32 = hash12(i + vec2<f32>(0.0, 0.0));
    var h10: f32 = hash12(i + vec2<f32>(1.0, 0.0));
    var h01: f32 = hash12(i + vec2<f32>(0.0, 1.0));
    var h11: f32 = hash12(i + vec2<f32>(1.0, 1.0));
    return mix(mix(h00, h10, s.x), mix(h01, h11, s.x), s.y);
}
```

Visual result:

A smooth quilt of hills. No hard cell borders, but the cell structure may still be visible at low frequency.

Debug view:

```wgsl
fn debug_smooth_cell(p: vec2<f32>) -> vec3<f32> {
    return vec3<f32>(smooth_cell(p));
}
```

## 2. Quintic Interpolation for Better Normals

Equation:

```text
s(f) = f^3( f(6f - 15) + 10 )
```

WGSL:

```wgsl
fn quintic(f: vec2<f32>) -> vec2<f32> {
    return f*f*f*(f*(f*6.0 - 15.0) + 10.0);
}

fn smooth_cell_quintic(p: vec2<f32>) -> f32 {
    var i: vec2<f32> = floor(p);
    var f: vec2<f32> = fract(p);
    var s: vec2<f32> = quintic(f);
    var h00: f32 = hash12(i + vec2<f32>(0.0, 0.0));
    var h10: f32 = hash12(i + vec2<f32>(1.0, 0.0));
    var h01: f32 = hash12(i + vec2<f32>(0.0, 1.0));
    var h11: f32 = hash12(i + vec2<f32>(1.0, 1.0));
    return mix(mix(h00, h10, s.x), mix(h01, h11, s.x), s.y);
}
```

Visual result:

Smoother heightfield lighting near cell borders. Normals should not show obvious seams.

Debug view:

Show normals from finite differences; seams mean interpolation or sampling is wrong.

## 3. Polynomial Patch Terrain

Equation:

```text
f_ij(x,z) = a + bx + cz + d xz + e x^2 + f z^2 + ...
```

WGSL:

```wgsl
fn patch_poly(f: vec2<f32>, coeff_a: vec4<f32>, coeff_b: vec4<f32>) -> f32 {
    var x: f32 = f.x;
    var z: f32 = f.y;
    return coeff_a.x
         + coeff_a.y*x
         + coeff_a.z*z
         + coeff_a.w*x*z
         + coeff_b.x*x*x
         + coeff_b.y*z*z
         + coeff_b.z*x*x*z
         + coeff_b.w*x*z*z;
}
```

Visual result:

A cell-local scalar surface that can make ridges, basins, and slopes with more control than simple value noise.

Debug view:

Show one patch in isolation as a height color before layering many cells.

## 4. Rotated Octave Matrix

Equation:

```text
F(p) = sum_n a_n N(M^n p)
a_n = 2^-n
```

WGSL:

```wgsl
fn fbm_terrain(p_in: vec2<f32>) -> f32 {
    var p: vec2<f32> = p_in;
    var m: mat2x2<f32> = mat2x2<f32>(vec2<f32>(0.8, -0.6), vec2<f32>(0.6, 0.8)) * 2.03;
    var h: f32 = 0.0;
    var a: f32 = 0.55;
    for (var i = 0; i < 7; i = i + 1) {
        h += a * smooth_cell_quintic(p);
        p = m * p + 17.3;
        a *= 0.5;
    }
    return h;
}
```

Visual result:

Fractal mountain detail with fewer grid-aligned artifacts. Large forms remain if a separate base shape is added.

Debug view:

```wgsl
fn debug_octaves(p: vec2<f32>) -> vec3<f32> {
    return vec3<f32>(fbm_terrain(p));
}
```

## 5. Base Shape Plus Detail

Equation:

```text
h(p) = H_base(p) + A_detail F(p)
```

WGSL:

```wgsl
fn terrain_height(p: vec2<f32>) -> f32 {
    var ridge: f32 = 0.9*exp(-0.18*abs(p.x + 0.35*p.y));
    var basin: f32 = -0.55*exp(-0.08*dot(p - vec2<f32>(1.5, -2.0), p - vec2<f32>(1.5, -2.0)));
    var detail: f32 = fbm_terrain(p*0.45);
    return ridge + basin + 0.38*detail;
}
```

Visual result:

Readable low-frequency height composition with fractal detail. The field should not become an even noisy blanket.

Debug view:

Show `ridge + basin` alone, then `detail` alone, then the combined height.

## 6. Heightfield Normal

Equation:

```text
n = normalize( (-dh/dx, eps, -dh/dz) )
```

WGSL:

```wgsl
fn terrain_normal(p: vec2<f32>) -> vec3<f32> {
    var e: f32 = 0.02;
    var h: f32 = terrain_height(p);
    var hx: f32 = terrain_height(p + vec2<f32>(e, 0.0)) - h;
    var hz: f32 = terrain_height(p + vec2<f32>(0.0, e)) - h;
    return normalize(vec3<f32>(-hx, e, -hz));
}
```

Visual result:

The heightfield responds to light as a continuous surface. Steep ridges and basins should be visible under diffuse light.

Debug view:

```wgsl
fn debug_terrain_normal(p: vec2<f32>) -> vec3<f32> {
    return 0.5 + 0.5*terrain_normal(p);
}
```

## 7. Heightfield Ray March

Equation:

```text
find t where ro_y + t rd_y = h(ro_xz + t rd_xz)
```

WGSL:

```wgsl
fn march_terrain(ro: vec3<f32>, rd: vec3<f32>) -> f32 {
    var t: f32 = 0.0;
    var last_diff: f32 = 0.0;
    for (var i = 0; i < 180; i = i + 1) {
        var p: vec3<f32> = ro + rd*t;
        var diff: f32 = p.y - terrain_height(p.xz);
        if (diff < 0.0) {
            var lo: f32 = t - max(0.02, 0.5*last_diff);
            var hi: f32 = t;
            for (var j = 0; j < 5; j = j + 1) {
                var mid: f32 = 0.5*(lo + hi);
                var mp: vec3<f32> = ro + rd*mid;
                if (mp.y > terrain_height(mp.xz)) { lo = mid; } else { hi = mid; }
            }
            return hi;
        }
        last_diff = diff;
        t += max(0.03, 0.35*diff);
        if (t > 220.0) { break; }
    }
    return -1.0;
}
```

Visual result:

A heightfield surface rendered from a camera without polygon geometry.

Debug view:

Show hit distance as fog-like grayscale; missing/black holes mean step size is too large or the heightfield slope is too steep.

## 8. Diffuse Terrain Lighting

Equation:

```text
L_diff = max(dot(n, l), 0)
```

WGSL:

```wgsl
fn terrain_diffuse(p: vec3<f32>, n: vec3<f32>, light_dir: vec3<f32>) -> vec3<f32> {
    var ndl: f32 = max(dot(n, light_dir), 0.0);
    var base: vec3<f32> = mix(vec3<f32>(0.22, 0.18, 0.14), vec3<f32>(0.52, 0.48, 0.38), smoothstep(0.0, 1.2, p.y));
    return base * (0.18 + 1.35*ndl);
}
```

Visual result:

Surfaces facing the dominant light are bright; back-facing slopes fall into cool shadow.

Debug view:

Show `vec3<f32>(ndl)` before mixing material colors.

## 9. Heightfield Self Shadow

Equation:

```text
shadow = min_t smoothstep(0, k t, ray_height(t) - terrain_height(xz + t l_xz))
```

WGSL:

```wgsl
fn terrain_shadow(xz: vec2<f32>, h: f32, light_dir: vec3<f32>) -> f32 {
    var sh: f32 = 1.0;
    var t: f32 = 0.08;
    for (var i = 0; i < 48; i = i + 1) {
        var q: vec2<f32> = xz + light_dir.xz*t;
        var ray_h: f32 = h + light_dir.y*t;
        var clearance: f32 = ray_h - terrain_height(q);
        sh = min(sh, smoothstep(0.0, 0.18*t, clearance));
        t += 0.15 + 0.08*t;
    }
    return clamp(sh, 0.0, 1.0);
}
```

Visual result:

Elevated heightfield regions cast broad readable shadows over lower regions. The effect should create scale and depth.

Debug view:

Show `vec3<f32>(shadow)` only. Harsh flicker means too few steps or thresholds too tight.

## 10. Slope Mask

Equation:

```text
slope = 1 - n_y
mask = smoothstep(a, b, slope)
```

WGSL:

```wgsl
fn slope_mask(n: vec3<f32>) -> f32 {
    var slope: f32 = 1.0 - n.y;
    return smoothstep(0.18, 0.65, slope);
}
```

Visual result:

Steep slopes can select channel B; flatter surfaces can select channel A or channel C.

Debug view:

Show `slope_mask(n)` as grayscale before material mixing.

## 11. Altitude Mask

Equation:

```text
mask = smoothstep(low, high, h)
```

WGSL:

```wgsl
fn altitude_mask(h: f32) -> f32 {
    return smoothstep(0.65, 1.6, h);
}
```

Visual result:

A height-gated material, haze, or accumulation channel appears only above a chosen scalar threshold.

Debug view:

Show the mask alone and move the thresholds until it reads compositionally.

## 12. Stratified Three-Channel Material Mix

Equation:

```text
channel_b = slope
channel_c = altitude * upward
channel_a = (1-channel_b)(1-channel_c)
color = channel_a Ca + channel_b Cb + channel_c Cc
```

WGSL:

```wgsl
fn terrain_material(p: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    var slope: f32 = slope_mask(n);
    var high: f32 = altitude_mask(p.y);
    var channel_c: f32 = high * smoothstep(0.45, 0.9, n.y);
    var channel_a: f32 = (1.0 - slope) * (1.0 - channel_c);
    var channel_a_col: vec3<f32> = vec3<f32>(0.18, 0.34, 0.12);
    var channel_b_col: vec3<f32> = vec3<f32>(0.38, 0.34, 0.30);
    var channel_c_col: vec3<f32> = vec3<f32>(0.86, 0.90, 0.94);
    var col: vec3<f32> = channel_a_col*channel_a + channel_b_col*slope*(1.0 - channel_c) + channel_c_col*channel_c;
    return col / max(0.001, channel_a + slope*(1.0 - channel_c) + channel_c);
}
```

Visual result:

Natural material zoning: one channel on gentle slopes, one on steep slopes, and one on high/upward-facing regions.

Debug view:

Show the three material masks as RGB channels.

## 13. Atmospheric Fog

Equation:

```text
f = 1 - exp(-density * distance)
color = mix(surface, fog_color, f)
```

WGSL:

```wgsl
fn apply_fog(col: vec3<f32>, fog_col: vec3<f32>, dist: f32) -> vec3<f32> {
    var f: f32 = 1.0 - exp(-0.022*dist);
    return mix(col, fog_col, clamp(f, 0.0, 1.0));
}
```

Visual result:

Distant surfaces fade into atmospheric color, giving depth and scale.

Debug view:

Show `vec3<f32>(f)` to verify the fog curve before coloring.

## 14. Height Fog

Equation:

```text
fog *= exp(-falloff * y)
```

WGSL (a cheap per-point version; the exact integral along the ray is `height_fog` in `wesl/atmosphere.wesl`):

```wgsl
fn altitude_haze(dist: f32, y: f32) -> f32 {
    var base: f32 = 1.0 - exp(-0.018*dist);
    var low: f32 = exp(-0.65*max(y, 0.0));
    return clamp(base * low, 0.0, 1.0);
}
```

Visual result:

Low-altitude regions hold more haze than exposed high regions.

Debug view:

Render haze as white over black; low-altitude basins should glow softly.

## 15. Sky Gradient

Equation:

```text
t = smoothstep(y0, y1, rd_y)
sky = mix(horizon, zenith, t)
```

WGSL:

```wgsl
fn sky_color(rd: vec3<f32>, sun_dir: vec3<f32>) -> vec3<f32> {
    var t: f32 = smoothstep(-0.15, 0.65, rd.y);
    var horizon: vec3<f32> = vec3<f32>(0.78, 0.86, 0.94);
    var zenith: vec3<f32> = vec3<f32>(0.20, 0.45, 0.78);
    var sun: f32 = pow(max(dot(rd, sun_dir), 0.0), 450.0);
    return mix(horizon, zenith, t) + sun*vec3<f32>(1.0, 0.75, 0.42);
}
```

Visual result:

A readable background radiance field with a warm directional accent and cooler zenith.

Debug view:

Render sky alone before terrain.

## 16. Atmospheric Coverage Field

Equation:

```text
coverage = smoothstep(c, c+w, fbm2d(p + warp(p)))
```

WGSL:

```wgsl
fn coverage_mask(p: vec2<f32>, coverage: f32) -> f32 {
    var warp: vec2<f32> = vec2<f32>(fbm_terrain(p*0.18 + 4.1), fbm_terrain(p*0.18 - 2.8));
    var d: f32 = fbm_terrain(p + 0.55*warp);
    return smoothstep(coverage, coverage + 0.18, d);
}
```

Visual result:

Soft coverage-field masses with natural breakup. Big masses should exist before high-frequency details.

Debug view:

Show the coverage mask as grayscale over the background field.

## 17. Coverage Horizon Fade

Equation:

```text
coverage *= smoothstep(horizon_low, horizon_high, y)
```

WGSL:

```wgsl
fn coverage_horizon_fade(uv: vec2<f32>) -> f32 {
    return smoothstep(-0.08, 0.22, uv.y);
}
```

Visual result:

Coverage-field contrast fades near the horizon so the background supports depth.

Debug view:

Show the fade gradient alone.

## 18. Directional Coverage Lighting

Equation:

```text
lit = coverage * (ambient + sun_tint * phase)
```

WGSL:

```wgsl
fn shade_cloud(mask: f32, p: vec2<f32>, sun_dir: vec2<f32>) -> vec3<f32> {
    var edge: f32 = coverage_mask(p + 0.05*sun_dir, 0.52) - mask;
    var rim: f32 = smoothstep(0.0, 0.18, edge);
    return mask * mix(vec3<f32>(0.78, 0.82, 0.88), vec3<f32>(1.0, 0.86, 0.62), rim);
}
```

Visual result:

Coverage fields have warm highlights on the light-facing side and cooler shaded interiors.

Debug view:

Show `rim` as grayscale to ensure it is directional.

## 19. Instance Placement Grid

Equation:

```text
cell = floor(xz / spacing)
local = fract(xz / spacing) - 1/2
rand = hash(cell)
```

WGSL:

```wgsl
fn instance_cell(xz: vec2<f32>, spacing: f32, id: ptr<function, vec2<f32>>) -> vec2<f32> {
    var g: vec2<f32> = xz / spacing;
    *id = floor(g);
    return fract(g) - 0.5;
}
```

Visual result:

Stable instance positions in world space. Instances do not swim as the camera moves.

Debug view:

Render cell IDs as color.

## 20. Instance Suitability Field

Equation:

```text
density = altitude * flatness * moisture * distance_fade
```

WGSL:

```wgsl
fn instance_suitability(height: f32, slope: f32, moisture: f32, dist: f32) -> f32 {
    var altitude: f32 = smoothstep(0.05, 0.35, height) * (1.0 - smoothstep(0.65, 1.0, height));
    var flatness: f32 = (1.0 - smoothstep(0.35, 0.85, slope));
    var distance_fade: f32 = (1.0 - smoothstep(20.0, 160.0, dist));
    return altitude * flatness * moisture * distance_fade;
}
```

Visual result:

Instances appear in controlled zones rather than covering every surface.

Debug view:

Show suitability as a heightfield overlay.

## 21. Volumetric Clump Density

Equation:

```text
density = crown(xz) * vertical(y) * breakup(xz)
```

WGSL:

```wgsl
fn clump_density(p: vec3<f32>, cell_id: vec2<f32>) -> f32 {
    var crown: f32 = 1.0 - smoothstep(0.35, 0.95, length(p.xz));
    var vertical: f32 = smoothstep(-0.3, 0.15, p.y) * (1.0 - smoothstep(0.45, 1.1, p.y));
    var breakup: f32 = 0.65 + 0.35*fbm_terrain(p.xz*3.5 + cell_id);
    return crown * vertical * breakup;
}
```

Visual result:

Instanced details read as soft volumes or clumps rather than isolated dots.

Debug view:

Show density as white alpha over the heightfield.

## 22. Upward-Facing Accumulation Mask

Equation:

```text
accumulation = upward_normal * altitude + noise
```

WGSL:

```wgsl
fn upward_accumulation(n: vec3<f32>, height: f32, noise_value: f32) -> f32 {
    var upward: f32 = smoothstep(0.35, 0.9, n.y);
    var altitude: f32 = smoothstep(-0.2, 0.6, height);
    return clamp(upward * altitude + 0.18*noise_value, 0.0, 1.0);
}
```

Visual result:

The accumulation material collects on upward-facing and elevated surfaces, not uniformly on every face.

Debug view:

Show the accumulation mask as grayscale before mixing the bright material.

## 23. Layered Sinusoidal Ridge

Equation:

```text
d = |x - sum_i A_i sin(w_i y + phi_i)| - radius(y)
```

WGSL:

```wgsl
fn layered_ridge(p: vec2<f32>) -> f32 {
    var wave: f32 = 0.10*sin(11.0*p.y) + 0.05*sin(23.0*p.y + 1.7);
    var radius: f32 = max(0.015, 0.08 - 0.03*p.y);
    return abs(p.x - wave) - radius;
}
```

Visual result:

Stylized ridge field with organic waviness.

Debug view:

Render `(1.0 - smoothstep(-0.01, 0.02, layered_ridge(p)))`.

## 24. Curvilinear Basin/Path Mask

Equation:

```text
line_mask = exp(-k * distance_to_curve^2)
```

WGSL:

```wgsl
fn curvilinear_path_mask(p: vec2<f32>) -> f32 {
    var center: f32 = 0.35*sin(0.35*p.y) + 0.18*sin(0.9*p.y + 1.2);
    var d: f32 = abs(p.x - center);
    return exp(-8.0*d*d);
}
```

Visual result:

A winding basin/path/shadow corridor that gives the heightfield compositional direction.

Debug view:

Show the curve mask as white over height.

## 25. Distance-Based Detail Reduction

Equation:

```text
detail_amount = smoothstep(far, near, distance)
```

WGSL:

```wgsl
fn detail_fade(dist: f32) -> f32 {
    return (1.0 - smoothstep(35.0, 180.0, dist));
}
```

Visual result:

Near regions have crisp detail, distant regions become broad value shapes. This avoids noisy far fields.

Debug view:

Show `detail_fade` as grayscale over hit distance.

## 26. Complete Terrain Shade Skeleton

Equation:

```text
color = fog( material(p,n) * light(n,l) * shadow(p,l), distance )
```

WGSL:

```wgsl
fn shade_terrain(ro: vec3<f32>, rd: vec3<f32>, sun_dir: vec3<f32>) -> vec3<f32> {
    var t: f32 = march_terrain(ro, rd);
    var sky: vec3<f32> = sky_color(rd, sun_dir);
    if (t < 0.0) { return sky; }

    var p: vec3<f32> = ro + rd*t;
    var n: vec3<f32> = terrain_normal(p.xz);
    var ndl: f32 = max(dot(n, sun_dir), 0.0);
    var sh: f32 = terrain_shadow(p.xz, p.y, sun_dir);
    var mat: vec3<f32> = terrain_material(p, n);
    var col: vec3<f32> = mat * (0.18 + 1.35*ndl*sh);
    var fog: f32 = altitude_haze(t, p.y);
    return mix(col, sky, fog);
}
```

Visual result:

A coherent heightfield rendering pipeline: scalar shape, material zones, light, shadow, and atmosphere.

Debug view:

Replace the final return with individual terms: `mat`, `vec3<f32>(ndl)`, `vec3<f32>(sh)`, `vec3<f32>(fog)`.
