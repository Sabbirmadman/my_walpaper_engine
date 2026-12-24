
//! sdf3d: 3D signed distance primitives centered at the origin (negative inside).
//! Tags: @exact true Euclidean distance, @bound never overestimates, @approx exact zero-set.
//! Formulas follow Inigo Quilez's 3D distance catalog.

import super::common::{dot2_v3};
/// Sphere of radius r.
/// @exact
/// @use planets, bubbles, balls, joints, bounding volumes
fn sd_sphere(p: vec3<f32>, r: f32) -> f32 {
    return length(p) - r;
}

/// Axis-aligned box with half-extents b.
/// @exact
/// @use buildings, walls, crates, blocks, rooms
fn sd_box(p: vec3<f32>, b: vec3<f32>) -> f32 {
    let q = abs(p) - b;
    return length(max(q, vec3<f32>(0.0))) + min(max(q.x, max(q.y, q.z)), 0.0);
}

/// Rounded box with half-extents b and corner radius r.
/// @exact
/// @use furniture, beveled stone, mechanical casings, dice
fn sd_round_box(p: vec3<f32>, b: vec3<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec3<f32>(r);
    return length(max(q, vec3<f32>(0.0))) + min(max(q.x, max(q.y, q.z)), 0.0) - r;
}

/// Hollow box wireframe with outer half-extents b and strut thickness e.
/// @exact
/// @use scaffolding, cages, window frames, architectural trim
fn sd_box_frame(p_in: vec3<f32>, b: vec3<f32>, e: f32) -> f32 {
    let p = abs(p_in) - b;
    let q = abs(p + vec3<f32>(e)) - vec3<f32>(e);
    let d1 = length(max(vec3<f32>(p.x, q.y, q.z), vec3<f32>(0.0))) + min(max(p.x, max(q.y, q.z)), 0.0);
    let d2 = length(max(vec3<f32>(q.x, p.y, q.z), vec3<f32>(0.0))) + min(max(q.x, max(p.y, q.z)), 0.0);
    let d3 = length(max(vec3<f32>(q.x, q.y, p.z), vec3<f32>(0.0))) + min(max(q.x, max(q.y, p.z)), 0.0);
    return min(min(d1, d2), d3);
}

/// Torus lying in the XZ plane. t = vec2(major_radius, minor_radius).
/// @exact
/// @use rings, wheels, halos, donuts, arches
fn sd_torus(p: vec3<f32>, t: vec2<f32>) -> f32 {
    let q = vec2<f32>(length(p.xz) - t.x, p.y);
    return length(q) - t.y;
}

/// Capsule between endpoints a and b with radius r.
/// @exact
/// @use limbs, branches, pipes, cables, laser beams
fn sd_capsule(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, r: f32) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-8), 0.0, 1.0);
    return length(pa - ba * h) - r;
}

/// Vertical capsule from (0, 0, 0) to (0, h, 0) with radius r.
/// @exact
/// @use characters, pillars, tree trunks, posts
fn sd_vertical_capsule(p_in: vec3<f32>, h: f32, r: f32) -> f32 {
    let p = vec3<f32>(p_in.x, p_in.y - clamp(p_in.y, 0.0, h), p_in.z);
    return length(p) - r;
}

/// Vertical capped cylinder of half-height h and radius r.
/// @exact
/// @use columns, barrels, wheels, cans, towers
fn sd_cylinder(p: vec3<f32>, h: f32, r: f32) -> f32 {
    let d = abs(vec2<f32>(length(p.xz), p.y)) - vec2<f32>(r, h);
    return min(max(d.x, d.y), 0.0) + length(max(d, vec2<f32>(0.0)));
}

/// Rounded vertical cylinder of radius ra, bevel radius rb, and half-height h.
/// @exact
/// @use coins, buttons, smooth columns, caps
fn sd_rounded_cylinder(p: vec3<f32>, ra: f32, rb: f32, h: f32) -> f32 {
    let d = vec2<f32>(length(p.xz) - 2.0 * ra + rb, abs(p.y) - h);
    return min(max(d.x, d.y), 0.0) + length(max(d, vec2<f32>(0.0))) - rb;
}

/// Infinite plane with unit normal n and offset h (dot(p, n) + h).
/// @exact
/// @use ground planes, water surfaces, clipping planes
fn sd_plane(p: vec3<f32>, n: vec3<f32>, h: f32) -> f32 {
    return dot(p, n) + h;
}

/// Capped cone centered vertically: half-height h, bottom radius r1, top radius r2.
/// @exact
/// @use roofs, tree canopies, chimneys, cups, nozzles
fn sd_capped_cone(p: vec3<f32>, h: f32, r1: f32, r2: f32) -> f32 {
    let q = vec2<f32>(length(p.xz), p.y);
    let k1 = vec2<f32>(r2, h);
    let k2 = vec2<f32>(r2 - r1, 2.0 * h);
    let ca = vec2<f32>(q.x - min(q.x, select(r2, r1, q.y < 0.0)), abs(q.y) - h);
    let cb = q - k1 + k2 * clamp(dot(k1 - q, k2) / max(dot(k2, k2), 1e-8), 0.0, 1.0);
    let s = select(1.0, -1.0, cb.x < 0.0 && ca.y < 0.0);
    return s * sqrt(min(dot(ca, ca), dot(cb, cb)));
}

/// Hexagonal prism along Z. h = vec2(apothem, half_length).
/// @exact
/// @use basalt columns, bolts, crystals, sci-fi corridors
fn sd_hex_prism(p_in: vec3<f32>, h: vec2<f32>) -> f32 {
    let k = vec3<f32>(-0.8660254, 0.5, 0.57735027);
    var p = abs(p_in);
    let xy = p.xy - 2.0 * min(dot(k.xy, p.xy), 0.0) * k.xy;
    p = vec3<f32>(xy.x, xy.y, p.z);
    let d = vec2<f32>(
        length(p.xy - vec2<f32>(clamp(p.x, -k.z * h.x, k.z * h.x), h.x)) * sign(p.y - h.x),
        p.z - h.y,
    );
    return min(max(d.x, d.y), 0.0) + length(max(d, vec2<f32>(0.0)));
}

/// Regular octahedron of size s.
/// @exact
/// @use crystals, gems, low-poly rocks, diamonds
fn sd_octahedron(p_in: vec3<f32>, s: f32) -> f32 {
    let p = abs(p_in);
    let m = p.x + p.y + p.z - s;
    var q: vec3<f32>;
    if (3.0 * p.x < m) {
        q = p.xyz;
    } else if (3.0 * p.y < m) {
        q = p.yzx;
    } else if (3.0 * p.z < m) {
        q = p.zxy;
    } else {
        return m * 0.57735027;
    }
    let k = clamp(0.5 * (q.z - q.y + s), 0.0, s);
    return length(vec3<f32>(q.x, q.y - s + k, q.z - k));
}

/// Ellipsoid with semi-axes r.
/// @bound
/// @use pebbles, heads, eggs, organic bodies, foliage blobs
fn sd_ellipsoid(p: vec3<f32>, r: vec3<f32>) -> f32 {
    let k0 = length(p / r);
    let k1 = length(p / (r * r));
    return k0 * (k0 - 1.0) / max(k1, 1e-6);
}

/// Chain link along Y: le = half straight length, r1 = loop radius, r2 = wire radius.
/// @exact
/// @use chains, handles, loops, architectural rings
fn sd_link(p: vec3<f32>, le: f32, r1: f32, r2: f32) -> f32 {
    let q = vec3<f32>(p.x, max(abs(p.y) - le, 0.0), p.z);
    return length(vec2<f32>(length(q.xy) - r1, q.z)) - r2;
}
