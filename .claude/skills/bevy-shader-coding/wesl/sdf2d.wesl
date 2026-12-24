
//! sdf2d: 2D signed distance primitives centered at the origin (negative inside).
//! Suitable for Material2d UI/HUD effects, procedural decals, and 3D extrusion/revolution profiles.
//! Formulas follow Inigo Quilez's 2D distance catalog.

import super::common::{dot2_v2};
/// Circle of radius r.
/// @exact
/// @use dots, suns, bubbles, UI badges, rings
fn sd_circle(p: vec2<f32>, r: f32) -> f32 {
    return length(p) - r;
}

/// Axis-aligned rectangle with half-extents b.
/// @exact
/// @use panels, bars, windows, buttons
fn sd_box2d(p: vec2<f32>, b: vec2<f32>) -> f32 {
    let d = abs(p) - b;
    return length(max(d, vec2<f32>(0.0))) + min(max(d.x, d.y), 0.0);
}

/// Rounded rectangle with half-extents b and per-corner radii r = (TR, BR, TL, BL).
/// @exact
/// @use UI cards, buttons, tags, rounded panels
fn sd_rounded_box2d(p: vec2<f32>, b: vec2<f32>, r_in: vec4<f32>) -> f32 {
    let rx = select(r_in.zw, r_in.xy, p.x > 0.0);
    let r = select(rx.y, rx.x, p.y > 0.0);
    let q = abs(p) - b + vec2<f32>(r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - r;
}

/// Unsigned distance to line segment a-b. Subtract half-width to form a capsule stroke.
/// @exact
/// @use lines, strokes, stems, clock hands, laser beams
fn sd_segment2d(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-8), 0.0, 1.0);
    return length(pa - ba * h);
}

/// Circular arc symmetric about +Y. sc = vec2(sin(a), cos(a)) of half-aperture, ra = radius, rb = thickness.
/// @exact
/// @use gauges, radial progress bars, reticles, arcs
fn sd_arc(p_in: vec2<f32>, sc: vec2<f32>, ra: f32, rb: f32) -> f32 {
    let p = vec2<f32>(abs(p_in.x), p_in.y);
    if (sc.y * p.x > sc.x * p.y) {
        return length(p - sc * ra) - rb;
    }
    return abs(length(p) - ra) - rb;
}

/// Equilateral triangle of radius r pointing up (+Y).
/// @exact
/// @use play icons, warning signs, arrows, mountain silhouettes
fn sd_equilateral_triangle(p_in: vec2<f32>, r: f32) -> f32 {
    let k = 1.7320508;
    var p = vec2<f32>(abs(p_in.x) - r, p_in.y + r / k);
    if (p.x + k * p.y > 0.0) {
        p = vec2<f32>(p.x - k * p.y, -k * p.x - p.y) * 0.5;
    }
    p.x = p.x - clamp(p.x, -2.0 * r, 0.0);
    return -length(p) * sign(p.y);
}

/// Regular 2D hexagon with apothem (center-to-edge distance) r.
/// @exact
/// @use hex icons, bolts, honeycomb cells, shields
fn sd_hexagon(p_in: vec2<f32>, r: f32) -> f32 {
    let k = vec3<f32>(-0.866025404, 0.5, 0.577350269);
    var p = abs(p_in);
    p = p - 2.0 * min(dot(k.xy, p), 0.0) * k.xy;
    p = p - vec2<f32>(clamp(p.x, -k.z * r, k.z * r), r);
    return length(p) * sign(p.y);
}

/// Regular 5-pointed star. r = outer radius, rf = inner-to-outer ratio (e.g. 0.45).
/// @exact
/// @use ratings, badges, sparkles, emblems
fn sd_star5(p_in: vec2<f32>, r: f32, rf: f32) -> f32 {
    let k1 = vec2<f32>(0.809016994375, -0.587785252292);
    let k2 = vec2<f32>(-k1.x, k1.y);
    var p = vec2<f32>(abs(p_in.x), p_in.y);
    p = p - 2.0 * max(dot(k1, p), 0.0) * k1;
    p = p - 2.0 * max(dot(k2, p), 0.0) * k2;
    p.x = abs(p.x);
    p.y = p.y - r;
    let ba = rf * vec2<f32>(-k1.y, k1.x) - vec2<f32>(0.0, 1.0);
    let h = clamp(dot(p, ba) / dot(ba, ba), 0.0, r);
    return length(p - ba * h) * sign(p.y * ba.x - p.x * ba.y);
}

/// Crescent moon: circle ra minus circle rb shifted by +d along X.
/// @exact
/// @use moons, sickles, stylized arcs
fn sd_moon(p_in: vec2<f32>, d: f32, ra: f32, rb: f32) -> f32 {
    let p = vec2<f32>(p_in.x, abs(p_in.y));
    let a = (ra * ra - rb * rb + d * d) / (2.0 * d);
    let b = sqrt(max(ra * ra - a * a, 0.0));
    if (d * (p.x * b - p.y * a) > d * d * max(b - p.y, 0.0)) {
        return length(p - vec2<f32>(a, b));
    }
    return max(length(p) - ra, -(length(p - vec2<f32>(d, 0.0)) - rb));
}

/// Vesica (lens / almond / leaf cross-section) of radius r and half-offset d.
/// @exact
/// @use leaves, eyes, petals, gothic arches
fn sd_vesica(p_in: vec2<f32>, r: f32, d: f32) -> f32 {
    let p = abs(p_in);
    let b = sqrt(max(r * r - d * d, 0.0));
    if ((p.y - b) * d > p.x * b) {
        return length(p - vec2<f32>(0.0, b));
    }
    return length(p - vec2<f32>(-d, 0.0)) - r;
}

/// Heart shape pointing down at origin, roughly [-1, 1].
/// @exact
/// @use health pickups, icons, emblems
fn sd_heart(p_in: vec2<f32>) -> f32 {
    let p = vec2<f32>(abs(p_in.x), p_in.y);
    if (p.y + p.x > 1.0) {
        return sqrt(dot2_v2(p - vec2<f32>(0.25, 0.75))) - 0.35355339;
    }
    let a = dot2_v2(p - vec2<f32>(0.0, 1.0));
    let b = dot2_v2(p - 0.5 * max(p.x + p.y, 0.0));
    return sqrt(min(a, b)) * sign(p.x - p.y);
}
