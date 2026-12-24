# Formula-Code Couples: Implicit Geometry and SDF Operators


Use this file when the task needs equation-to-code translation for implicit primitives, smooth composition, local coordinate transforms, modular radial structures, bilateral feature fields, anisotropic strand fields, shell intersections, or mathematical sculpting.

Each couple has:

- Equation: the compact mathematical idea.
- WGSL: a Bevy 0.20 WESL/WGSL implementation.
- Visual result: what should appear when the formula is correct.
- Debug view: the simplest way to inspect it.

## Contents

- [1. Sphere SDF](#1-sphere-sdf)
- [2. Ellipsoid Approximation](#2-ellipsoid-approximation)
- [3. Box SDF](#3-box-sdf)
- [4. Rounded Box](#4-rounded-box)
- [5. Capsule](#5-capsule)
- [6. Torus and Tube](#6-torus-and-tube)
- [7. Hard Boolean Operations](#7-hard-boolean-operations)
- [8. Polynomial Smooth Minimum](#8-polynomial-smooth-minimum)
- [9. Smooth Subtraction](#9-smooth-subtraction)
- [10. Local Transform Before Evaluation](#10-local-transform-before-evaluation)
- [11. Mirror Symmetry With Later Breakage](#11-mirror-symmetry-with-later-breakage)
- [12. Contour Debug for Distance Fields](#12-contour-debug-for-distance-fields)
- [13. Cylindrical Sector Coordinates](#13-cylindrical-sector-coordinates)
- [14. Radial Row-Cell Local Space](#14-radial-row-cell-local-space)
- [15. Modular Rectangular Cell SDF](#15-modular-rectangular-cell-sdf)
- [16. Continuous Interstitial Radial Shell](#16-continuous-interstitial-radial-shell)
- [17. Bilobed Organic Carrier](#17-bilobed-organic-carrier)
- [18. Paired Concavity Carve](#18-paired-concavity-carve)
- [19. Parametric Arc Aperture Curve](#19-parametric-arc-aperture-curve)
- [20. Soft Parametric Groove](#20-soft-parametric-groove)
- [21. Anisotropic Strand Tube Perturbation](#21-anisotropic-strand-tube-perturbation)
- [22. Ellipsoidal Shell Clipped by Half-Space](#22-ellipsoidal-shell-clipped-by-half-space)
- [23. Fabric Micro-Displacement](#23-fabric-micro-displacement)
- [24. Cone SDF for Trees and Props](#24-cone-sdf-for-trees-and-props)
- [25. Repeated Conical Field (Neighbor-Checked)](#25-repeated-conical-field-neighbor-checked)
- [26. SDF Scene Return With Material ID](#26-sdf-scene-return-with-material-id)

Names here describe geometry, not subjects, so the formulas stay reusable. `subject-routing.md` maps them to subjects (for example, "bilobed carrier" is a head or torso). Helpers such as `sd_ellipsoid`, `op_smooth_union`, `hash12` and `fbm2d` come from `wesl/` and are verified there.

## 1. Sphere SDF

Equation:

```text
d(p) = ||p|| - r        (translate first: d(p - c) for a sphere centered at c)
```

WGSL:

```wgsl
fn sd_sphere(p: vec3<f32>, r: f32) -> f32 { return length(p) - r; }
```

Visual result:

A perfectly round volume. Normal debug should show a smooth radial rainbow with no seams.

Debug view:

```wgsl
fn debug_sphere(p: vec3<f32>) -> vec3<f32> {
    var d: f32 = sd_sphere(p, 1.0);
    return vec3<f32>(0.5 + 0.5*cos(80.0*d));
}
```

## 2. Ellipsoid Approximation

Equation:

```text
k0 = ||p / r||
k1 = ||p / r^2||
d(p) = k0(k0 - 1) / k1
```

WGSL:

```wgsl
fn sd_ellipsoid(p: vec3<f32>, r: vec3<f32>) -> f32 {
    var k0: f32 = length(p / r);
    var k1: f32 = length(p / (r * r));
    if (k1 < 1e-8) { return -min(r.x, min(r.y, r.z)); }
    return k0 * (k0 - 1.0) / k1;
}
```

Visual result:

A soft stretched sphere suitable for any anisotropic lobe, capsule-like mass, soft shell, ovoid inclusion, or rounded protrusion.

Debug view:

```wgsl
fn debug_ellipsoid(p: vec3<f32>) -> vec3<f32> {
    var d: f32 = sd_ellipsoid(p, vec3<f32>(0.7, 1.0, 0.55));
    return mix(vec3<f32>(fract(16.0*d)), vec3<f32>(1.0, 0.25, 0.1), (1.0 - smoothstep(0.0, 0.02, abs(d))));
}
```

## 3. Box SDF

Equation:

```text
q = abs(p) - b
d(p) = ||max(q, 0)|| + min(max(qx, qy, qz), 0)
```

WGSL:

```wgsl
fn sd_box(p: vec3<f32>, b: vec3<f32>) -> f32 {
    var q: vec3<f32> = abs(p) - b;
    return length(max(q, vec3<f32>(0.0))) + min(max(q.x, max(q.y, q.z)), 0.0);
}
```

Visual result:

A rectangular implicit solid with correct exterior edge distances and negative inside distance.

Debug view:

```wgsl
fn debug_box(p: vec3<f32>) -> vec3<f32> {
    var d: f32 = sd_box(p, vec3<f32>(0.8, 0.25, 0.35));
    return vec3<f32>((1.0 - smoothstep(-0.02, 0.08, d)));
}
```

## 4. Rounded Box

Equation:

```text
d_round(p) = d_box(p, b - r) - r
```

WGSL:

```wgsl
fn sd_round_box(p: vec3<f32>, b: vec3<f32>, r: f32) -> f32 {
    var q: vec3<f32> = abs(p) - b + r;
    return length(max(q, vec3<f32>(0.0))) + min(max(q.x, max(q.y, q.z)), 0.0) - r;
}
```

Visual result:

A rectangular implicit solid with bevel-like soft edges. Use when a hard-edged element needs a finite edge radius.

Debug view:

```wgsl
fn debug_round_box(p: vec3<f32>) -> vec3<f32> {
    var d: f32 = sd_round_box(p, vec3<f32>(0.8, 0.25, 0.35), 0.05);
    return vec3<f32>(0.5 + 0.5*cos(70.0*d));
}
```

## 5. Capsule

Equation:

```text
h = clamp(dot(p-a, b-a) / dot(b-a, b-a), 0, 1)
d(p) = ||p - a - h(b-a)|| - r
```

WGSL:

```wgsl
fn sd_capsule(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, r: f32) -> f32 {
    var pa: vec3<f32> = p - a;
    var ba = b - a;
    var h: f32 = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    return length(pa - ba * h) - r;
}
```

Visual result:

A swept segment with rounded endpoints. Use for any path-aligned tube, connector, appendage, rail, filament, or strap-like element.

Debug view:

```wgsl
fn debug_capsule(p: vec3<f32>) -> vec3<f32> {
    var d: f32 = sd_capsule(p, vec3<f32>(-0.6, 0.0, 0.0), vec3<f32>(0.6, 0.3, 0.0), 0.12);
    return mix(vec3<f32>(0.1), vec3<f32>(0.9), (1.0 - smoothstep(-0.03, 0.03, d)));
}
```

## 6. Torus and Tube

Equation:

```text
q = ( ||p_xz|| - R, p_y )
d(p) = ||q|| - r
```

WGSL:

```wgsl
fn sd_torus(p: vec3<f32>, t: vec2<f32>) -> f32 {
    var q: vec2<f32> = vec2<f32>(length(p.xz) - t.x, p.y);
    return length(q) - t.y;
}
```

Visual result:

A ring or continuous circular tube. Useful for any annular rim, orbital band, circular seam, or toroidal connector.

Debug view:

```wgsl
fn debug_torus(p: vec3<f32>) -> vec3<f32> {
    var d: f32 = sd_torus(p, vec2<f32>(0.8, 0.08));
    return vec3<f32>((1.0 - smoothstep(-0.02, 0.04, d)));
}
```

## 7. Hard Boolean Operations

Equation:

```text
union:        min(a, b)
intersection: max(a, b)
subtraction:  max(a, -b)
```

WGSL:

```wgsl
fn op_union(a: f32, b: f32) -> f32 { return min(a, b); }
fn op_intersect(a: f32, b: f32) -> f32 { return max(a, b); }
fn op_subtract(a: f32, b: f32) -> f32 { return max(a, -b); }
```

Visual result:

Hard manufactured seams, crisp cuts, sockets, holes, and intersections.

Debug view:

```wgsl
fn debug_boolean(a: f32, b: f32) -> vec3<f32> {
    var d: f32 = op_subtract(a, b);
    return vec3<f32>(0.5 + 0.5*cos(90.0*d));
}
```

## 8. Polynomial Smooth Minimum

Equation:

```text
h = clamp(1/2 + (b-a)/(2k), 0, 1)
op_smooth_union(a,b,k) = mix(b,a,h) - k h(1-h)
```

WGSL:

```wgsl
fn op_smooth_union(a: f32, b: f32, k: f32) -> f32 {
    var h: f32 = clamp(0.5 + 0.5*(b - a)/k, 0.0, 1.0);
    return mix(b, a, h) - k*h*(1.0 - h);
}
```

Visual result:

Two implicit primitives merge into one continuous differentiable-looking surface. Use for organic unions, soft accumulations, and clay-like blends.

Debug view:

```wgsl
fn debug_smin(p: vec3<f32>) -> vec3<f32> {
    var a: f32 = sd_sphere(p - vec3<f32>(-0.35, 0.0, 0.0), 0.55);
    var b: f32 = sd_sphere(p - vec3<f32>( 0.35, 0.0, 0.0), 0.55);
    var d: f32 = op_smooth_union(a, b, 0.35);
    return vec3<f32>(0.5 + 0.5*cos(70.0*d));
}
```

## 9. Smooth Subtraction

Equation:

```text
smax(a, b, k)           = -op_smooth_union(-a, -b, k)
op_smooth_subtract(a, b, k) = smax(a, -b, k)        (a with b carved out)
```

WGSL:

```wgsl
fn smax(a: f32, b: f32, k: f32) -> f32 { return -op_smooth_union(-a, -b, k); }
fn op_smooth_subtract(a: f32, b: f32, k: f32) -> f32 { return smax(a, -b, k); }
```

Visual result:

A soft subtractive depression, groove, socket, seam, indentation, or eroded cut.

Debug view:

```wgsl
fn debug_smooth_sub(p: vec3<f32>) -> vec3<f32> {
    var carrier: f32 = sd_ellipsoid(p, vec3<f32>(0.7, 0.95, 0.55));
    var socket: f32 = sd_sphere(p - vec3<f32>(0.25, 0.2, -0.45), 0.28);
    var d: f32 = op_smooth_subtract(carrier, socket, 0.12);
    return vec3<f32>(0.5 + 0.5*cos(85.0*d));
}
```

## 10. Local Transform Before Evaluation

Equation:

```text
q = R^-1 (p - c) / s
d_world(p) = s d_local(q)
```

WGSL:

```wgsl
fn rot2(a: f32) -> mat2x2<f32> {
    var cs: vec2<f32> = normalize(vec2<f32>(cos(a), sin(a)));
    return mat2x2<f32>(vec2<f32>(cs.x, cs.y), vec2<f32>(-cs.y, cs.x));
}

fn posed_ellipsoid(p: vec3<f32>, c: vec3<f32>, r: vec3<f32>, yaw: f32) -> f32 {
    var q: vec3<f32> = p - c;
    let rotated_xz = rot2(yaw) * q.xz;   // rot2(a) * v rotates v counter-clockwise by a
    q = vec3<f32>(rotated_xz.x, q.y, rotated_xz.y);   // WGSL cannot assign to swizzles
    return sd_ellipsoid(q, r);
}
```

Visual result:

The object moves, rotates, or poses without complicating the primitive formula. Use this for any local feature, modular cell, tilted lobe, leaning instance, or shell component.

Debug view:

```wgsl
fn debug_local_transform(p: vec3<f32>) -> vec3<f32> {
    var d: f32 = posed_ellipsoid(p, vec3<f32>(0.0), vec3<f32>(0.45, 0.8, 0.35), 0.45);
    return vec3<f32>((1.0 - smoothstep(-0.02, 0.05, d)));
}
```

## 11. Mirror Symmetry With Later Breakage

Equation:

```text
q_x = |p_x|
```

WGSL:

```wgsl
fn op_mirror_x(p_in: vec3<f32>) -> vec3<f32> {
    var p: vec3<f32> = p_in;
    p.x = abs(p.x);
    return p;
}
```

Visual result:

Symmetric paired features or bilateral ornamentation. Add small ID-based offsets afterward to avoid a dead mirrored look.

Debug view:

```wgsl
fn debug_mirror(p: vec3<f32>) -> vec3<f32> {
    var q: vec3<f32> = op_mirror_x(p);
    var d: f32 = sd_sphere(q - vec3<f32>(0.32, 0.15, 0.0), 0.15);
    return vec3<f32>((1.0 - smoothstep(-0.01, 0.03, d)));
}
```

## 12. Contour Debug for Distance Fields

Equation:

```text
bands(d) = 1/2 + 1/2 cos(w d)
surface(d) = smoothstep(e, 0, |d|)
```

WGSL:

```wgsl
fn contour_debug(d: f32) -> vec3<f32> {
    var bands: f32 = 0.5 + 0.5*cos(80.0*d);
    var surface: f32 = (1.0 - smoothstep(0.0, 0.02, abs(d)));
    return mix(vec3<f32>(bands), vec3<f32>(1.0, 0.35, 0.1), surface);
}
```

Visual result:

Evenly spaced lines around clean SDFs. Kinks, pinches, and uneven spacing reveal bad blending, wrong scale, or non-distance operations.

Debug view:

Use this directly as the material color while building geometry.

## 13. Cylindrical Sector Coordinates

Equation:

```text
a = atan2(z, x)
r = ||(x,z)||
u = a / 2pi * N
id = floor(u)
local = fract(u) - 1/2
```

WGSL:

```wgsl
fn cylindrical_sector(p: vec3<f32>, sectors: f32, sector_id: ptr<function, f32>) -> vec3<f32> {
    var a: f32 = atan2(p.z, p.x);
    var r: f32 = length(p.xz);
    var u: f32 = a / 6.2831853 * sectors;
    *sector_id = floor(u);
    var local_angle: f32 = fract(u) - 0.5;
    return vec3<f32>(local_angle, p.y, r);
}
```

Visual result:

The scene splits into repeated radial slices. Each slice has a stable ID for color or structural variation.

Debug view:

```wgsl
fn debug_sector(p: vec3<f32>) -> vec3<f32> {
    var id: f32;
    var q: vec3<f32> = cylindrical_sector(p, 12.0, &id);
    return vec3<f32>(fract(id*0.17), fract(id*0.37), fract(id*0.61)) * (1.0 - smoothstep(0.0, 0.48, abs(q.x)));
}
```

## 14. Radial Row-Cell Local Space

Equation:

```text
row = floor(y / H)
u = a / 2pi * N + 0.5 mod(row, 2)
sector = floor(u)
local = (fract(u)-1/2, fract(y/H)-1/2, r-R)
```

WGSL:

```wgsl
fn radial_row_cell_space(p: vec3<f32>, sectors: f32, row_height: f32, radius: f32, id: ptr<function, vec2<f32>>) -> vec3<f32> {
    var row: f32 = floor(p.y / row_height);
    var stagger: f32 = 0.5 * mod_f32(row, 2.0);
    var a: f32 = atan2(p.z, p.x);
    var u: f32 = a / 6.2831853 * sectors + stagger;
    var sector: f32 = floor(u);
    *id = vec2<f32>(sector, row);
    var lu: f32 = fract(u) - 0.5;
    var lv: f32 = fract(p.y / row_height) - 0.5;
    var lr: f32 = length(p.xz) - radius;
    return vec3<f32>(lu, lv, lr);
}
```

Visual result:

Staggered modular cells wrapping around a cylinder. If the equation is correct, alternate rows shift by half a cell while the underlying radial shell remains aligned.

Debug view:

```wgsl
fn debug_brick_ids(p: vec3<f32>) -> vec3<f32> {
    var id: vec2<f32>;
    var q: vec3<f32> = radial_row_cell_space(p, 16.0, 0.22, 1.0, &id);
    var mask: f32 = step(abs(q.x), 0.45) * step(abs(q.y), 0.42);
    return mask * vec3<f32>(fract(id.x*0.13), fract(id.y*0.19), fract(dot(id, vec2<f32>(0.07, 0.11))));
}
```

## 15. Modular Rectangular Cell SDF

Equation:

```text
d_cell = sd_box((lu, lv, lr), (W, H, D))
```

WGSL:

```wgsl
fn sd_radial_cell(p: vec3<f32>, id: ptr<function, vec2<f32>>) -> f32 {
    var q: vec3<f32> = radial_row_cell_space(p, 16.0, 0.22, 1.0, id);
    q.x *= 0.75; // angular width correction
    return sd_round_box(q, vec3<f32>(0.32, 0.085, 0.08), 0.018);
}
```

Visual result:

Individual rectangular modules on a cylindrical lattice. Without material variation, the structure should already read from silhouette and gaps.

Debug view:

```wgsl
fn debug_brick_sdf(p: vec3<f32>) -> vec3<f32> {
    var id: vec2<f32>;
    var d: f32 = sd_radial_cell(p, &id);
    return contour_debug(d);
}
```

## 16. Continuous Interstitial Radial Shell

Equation:

```text
d_shell = | ||p_xz|| - R | - thickness
d_interstitial = max(d_shell, vertical/radial trim)
```

WGSL:

```wgsl
fn sd_interstitial_shell(p: vec3<f32>, radius: f32, thickness: f32) -> f32 {
    var shell: f32 = abs(length(p.xz) - radius) - thickness;
    var height_trim: f32 = abs(p.y - 0.8) - 1.1;
    return max(shell, height_trim);
}
```

Visual result:

The interstitial shell reads as one continuous binding/support field behind and between modular cells, not as disconnected filler rectangles.

Debug view:

```wgsl
fn debug_mortar(p: vec3<f32>) -> vec3<f32> {
    var d: f32 = sd_interstitial_shell(p, 1.0, 0.025);
    return vec3<f32>(0.35, 0.34, 0.31) * (1.0 - smoothstep(-0.01, 0.03, d));
}
```

## 17. Bilobed Organic Carrier

Equation:

```text
d = op_smooth_union( ellipsoid_lobe_a, ellipsoid_lobe_b, k )
```

WGSL:

```wgsl
fn sd_bilobed_carrier(p: vec3<f32>) -> f32 {
    var upper_lobe: f32 = sd_ellipsoid(p - vec3<f32>(0.0, 0.18, 0.0), vec3<f32>(0.54, 0.68, 0.46));
    var lower_lobe: f32 = sd_ellipsoid(p - vec3<f32>(0.0, -0.28, 0.02), vec3<f32>(0.42, 0.36, 0.38));
    return op_smooth_union(upper_lobe, lower_lobe, 0.22);
}
```

Visual result:

A two-lobe organic carrier: one dominant lobe and one secondary lobe blended into a continuous surface.

Debug view:

```wgsl
fn debug_head_base(p: vec3<f32>) -> vec3<f32> {
    return contour_debug(sd_bilobed_carrier(p));
}
```

## 18. Paired Concavity Carve

Equation:

```text
d = op_smooth_subtract(carrier, ellipsoid_concavity, k)
```

WGSL:

```wgsl
fn carve_paired_concavity(carrier_d: f32, p: vec3<f32>, side: f32) -> f32 {
    var q: vec3<f32> = p - vec3<f32>(0.22*side, 0.12, -0.36);
    q.x *= 1.25;
    var concavity: f32 = sd_ellipsoid(q, vec3<f32>(0.18, 0.11, 0.12));
    return op_smooth_subtract(carrier_d, concavity, 0.08);
}
```

Visual result:

Soft paired concavities in a carrier surface. In lighting, each depression should read before any secondary inset element is added.

Debug view:

Render the carrier field as contour bands before and after applying the carve.

## 19. Parametric Arc Aperture Curve

Equation:

```text
r(x) = open (1 - x^2) (4x^3 - 9x^2 + 6x - 1)
```

WGSL:

```wgsl
fn aperture_curve(x: f32, open: f32) -> f32 {
    var base: f32 = max(0.0, 1.0 - x*x);
    var expression: f32 = 4.0*x*x*x - 9.0*x*x + 6.0*x - 1.0;
    return open * base * expression;
}

fn aperture_mask(uv: vec2<f32>, open: f32) -> f32 {
    var y: f32 = aperture_curve(uv.x, open);
    return (1.0 - smoothstep(0.0, 0.025, abs(uv.y - y)));
}
```

Visual result:

Curved aperture bands with controllable openness and asymmetry. This is better than a circular line when the feature needs expressive deformation.

Debug view:

```wgsl
fn debug_eyelid(uv: vec2<f32>) -> vec3<f32> {
    return vec3<f32>(aperture_mask(uv, 0.18));
}
```

## 20. Soft Parametric Groove

Equation:

```text
d_line = |y - f(x)| - width(x)
mask = smoothstep(e, 0, d_line)
```

WGSL:

```wgsl
fn soft_groove_curve(uv: vec2<f32>) -> f32 {
    var center: f32 = -0.04 + 0.06*uv.x*uv.x;
    var width: f32 = 0.018 * (1.0 - smoothstep(0.05, 0.55, abs(uv.x)));
    return abs(uv.y - center) - width;
}

fn soft_groove_mask(uv: vec2<f32>) -> f32 {
    var d: f32 = soft_groove_curve(uv);
    return (1.0 - smoothstep(-0.005, 0.02, d));
}
```

Visual result:

A soft curved groove that can be shaded darker inside and tinted around its border.

Debug view:

Show `soft_groove_mask` as grayscale on the local coordinate plane.

## 21. Anisotropic Strand Tube Perturbation

Equation:

```text
q' = q + A1 cos(w1 y + phi_id) + A2 sin(w2 y + psi_id)
```

WGSL:

```wgsl
fn strand_perturbation_space(q_in: vec3<f32>, id: f32) -> vec3<f32> {
    var q: vec3<f32> = q_in;
    var phase: f32 = 6.2831853 * hash12(vec2<f32>(id, 4.0));
    q.x += 0.025*cos(23.0*q.y + phase);
    q.z += 0.020*sin(23.0*q.y + phase);
    let wobble_xz = 0.008*vec2<f32>(cos(91.0*q.y), sin(87.0*q.y));
    q = vec3<f32>(q.x + wobble_xz.x, q.y, q.z + wobble_xz.y);
    return q;
}

fn sd_perturbed_strand_segment(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, r: f32, id: f32) -> f32 {
    var q: vec3<f32> = strand_perturbation_space(p, id);
    return sd_capsule(q, a, b, r);
}
```

Visual result:

A strand-like tube that feels woven or fibrous rather than perfectly cylindrical. Use multiple nearby tubes with alternating phase.

Debug view:

Display strand IDs as color before adding the final anisotropic material.

## 22. Ellipsoidal Shell Clipped by Half-Space

Equation:

```text
d = max(sd_ellipsoid(p, r), sd_plane(p, n, h))
```

WGSL:

```wgsl
fn sd_plane(p: vec3<f32>, n: vec3<f32>, h: f32) -> f32 { return dot(p, n) + h; }   // n must be unit length

fn sd_clipped_ellipsoid_shell(p: vec3<f32>) -> f32 {
    var shell: f32 = abs(sd_ellipsoid(p, vec3<f32>(0.72, 0.86, 0.55))) - 0.045;
    var half_space_cut: f32 = sd_plane(p, vec3<f32>(0.0, 0.0, -1.0), -0.42);
    return max(shell, -half_space_cut);
}
```

Visual result:

A shell-like surface with a half-space opening or clipped front.

Debug view:

Use material IDs: one color for the carrier, one for the shell, one for the cut/inside.

## 23. Fabric Micro-Displacement

Equation:

```text
d' = d + A sin(wx x) sin(wy y)
```

WGSL:

```wgsl
fn fabric_displace(d: f32, p: vec3<f32>) -> f32 {
    var weave: f32 = sin(91.0*p.x) * sin(87.0*p.y);
    var broad: f32 = 0.5 + 0.5*sin(7.0*p.y + 2.0*sin(3.0*p.x));
    return d + 0.0035*weave + 0.01*broad;
}
```

Visual result:

Fine fabric or knitted texture that perturbs highlights. Keep amplitude tiny or the cloth silhouette becomes noisy.
High-frequency displacement raises the field's Lipschitz constant (here about 1 + 0.0035 * 91, plus the broad term), so march
with `step_scale` around 0.7 when it is applied.

Debug view:

Show the displacement field as `0.5 + 20.0*(d_prime - d)`.

## 24. Cone SDF for Trees and Props

Equation:

```text
trapezoid in (radius, height):  base disk radius r at y = 0, apex at y = h
d = min(distance to the slanted side segment, distance to the base cap), negative only when inside both
```

WGSL: the `sd_cone` helper above builds on `sd_capped_cone` from `wesl/sdf3d.wesl`, which also covers frustums and capped cones. They are exact, including the
base cap. Older shortcuts that clamp y and measure horizontally report every point under the base as "inside" and the
whole interior as 0, which breaks shadows, AO and smooth blends.

```wgsl
fn sd_evergreen(p: vec3<f32>) -> f32 {
    var tiers: f32 = sd_cone(p - vec3<f32>(0.0, 0.35, 0.0), 0.9, 0.42);
    tiers = op_smooth_union(tiers, sd_cone(p - vec3<f32>(0.0, 0.75, 0.0), 0.75, 0.32), 0.05);
    var trunk: f32 = sd_cylinder(p - vec3<f32>(0.0, 0.2, 0.0), 0.2, 0.06);
    return min(tiers, trunk);
}
```

Visual result:

Evergreen silhouettes, roofs, spikes, stylized mountains and cone props with clean contact shadows.

Debug view:

Contour bands on a vertical slice: lines must wrap the base cap, not run straight down below it.

## 25. Repeated Conical Field (Neighbor-Checked)

Equation:

```text
cell = floor(xz / s + 1/2)
d = min over the 2x2 cells nearest p of cone_cell(p - s * cell)
```

When every cell holds a different instance (random height, radius or offset), the nearest surface may belong to a
neighbor cell, so evaluating only the current cell overestimates the distance and the march punches holes. Check
the current cell and the neighbors on the side p leans toward (4 evaluations in 2D).

WGSL:

WGSL cone helper used below (not in `wesl/sdf3d.wesl`, which provides `sd_capped_cone`):

```wgsl
fn sd_cone(p: vec3<f32>, h: f32, r: f32) -> f32 {
    return sd_capped_cone(p - vec3<f32>(0.0, 0.5 * h, 0.0), 0.5 * h, r, 0.0);
}
```

```wgsl
fn sd_cone_forest(p: vec3<f32>, spacing: f32) -> f32 {
    var id: vec2<f32> = floor(p.xz / spacing + 0.5);
    var side: vec2<f32> = sign(p.xz - spacing * id);
    var d: f32 = 1e10;
    for (var j = 0; j < 2; j = j + 1) {
    for (var i = 0; i < 2; i = i + 1) {
        var cell: vec2<f32> = id + vec2<f32>(f32(i), f32(j)) * side;
        var center: vec2<f32> = spacing * cell;
        var h: f32 = mix(0.8, 1.6, hash12(cell));
        var r: f32 = mix(0.22, 0.38, hash12(cell + vec2<f32>(17.0, 5.0)));
        d = min(d, sd_cone(vec3<f32>(p.x - center.x, p.y, p.z - center.y), h, r));
    }
    }
    return d;
}
```

Visual result:

A field of repeated conical primitives. Variation should be visible in height and radius, but the set should still
read as one coherent mass, with no missing slivers at cell borders.

Debug view:

Render `hash12(cell)` as color to verify variation is stable in world space, and the step-count heat map to verify
no ray stalls at cell borders.

## 26. SDF Scene Return With Material ID

Equation:

```text
scene(p) = (min_i d_i(p), id of the argmin)
```

WGSL: pack (distance, material id) into a `vec2`. This is the library's scene contract (`fn scene_map(p: vec3<f32>) -> vec2<f32>`), and it
avoids structs. WGSL has no ternary operator, and `select` does not take structs, so a struct-based `pick(a, b)` would need an `if` instead.

```wgsl
fn op_min_mat(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> { return  select(a, b, (b.x < a.x)); }   // ternary on vec2 is fine

fn scene_map(p: vec3<f32>) -> vec2<f32> {
    var res: vec2<f32> = vec2<f32>(p.y + 1.0, 0.0);                                       // ground
    res = op_min_mat(res, vec2<f32>(sd_bilobed_carrier(p), 1.0));
    res = op_min_mat(res, vec2<f32>(sd_clipped_ellipsoid_shell(p - vec3<f32>(0.0, 0.02, 0.0)), 2.0));
    res = op_min_mat(res, vec2<f32>(sd_cone_forest(p - vec3<f32>(0.0, -1.0, 4.0), 1.1), 3.0));
    return res;
}
```

Visual result:

The closest surface wins and carries a material ID. This is the backbone for readable raymarched scenes and plugs
directly into `raymarch`, `calc_normal`, `soft_shadow` and `calc_ao` from `wesl/raymarch.wesl`.

Debug view:

`debug_id` from `wesl/debug.wesl`.
