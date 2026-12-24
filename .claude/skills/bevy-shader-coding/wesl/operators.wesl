
//! operators: boolean CSG, smooth blends, material-preserving min, rounding, shelling, extrusion, and revolution.

/// Hard union of two SDFs.
/// @exact (outside)
/// @use combining shapes
fn op_union(d1: f32, d2: f32) -> f32 {
    return min(d1, d2);
}

/// Hard subtraction: removes d1 from d2.
/// @bound
/// @use carving windows, hollows, cutouts
fn op_subtract(d1: f32, d2: f32) -> f32 {
    return max(-d1, d2);
}

/// Hard intersection of two SDFs.
/// @bound
/// @use beveling, clipping shapes to bounds
fn op_intersect(d1: f32, d2: f32) -> f32 {
    return max(d1, d2);
}

/// Quadratic polynomial smooth union (blend radius k > 0).
/// @bound
/// @use organic joints, metaballs, terrain blending, melted shapes
fn op_smooth_union(d1: f32, d2: f32, k: f32) -> f32 {
    let h = clamp(0.5 + 0.5 * (d2 - d1) / max(k, 1e-6), 0.0, 1.0);
    return mix(d2, d1, h) - k * h * (1.0 - h);
}

/// Quadratic polynomial smooth subtraction (removes d1 from d2 with blend k).
/// @bound
/// @use smooth craters, recessed sockets, soft carvings
fn op_smooth_subtract(d1: f32, d2: f32, k: f32) -> f32 {
    let h = clamp(0.5 - 0.5 * (d2 + d1) / max(k, 1e-6), 0.0, 1.0);
    return mix(d2, -d1, h) + k * h * (1.0 - h);
}

/// Quadratic polynomial smooth intersection.
/// @bound
/// @use softly chamfered intersections
fn op_smooth_intersect(d1: f32, d2: f32, k: f32) -> f32 {
    let h = clamp(0.5 - 0.5 * (d2 - d1) / max(k, 1e-6), 0.0, 1.0);
    return mix(d2, d1, h) + k * h * (1.0 - h);
}

/// Material-preserving hard union for vec2(distance, material_id).
/// @use scene map() combining objects with different materials
fn op_min_mat(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    return select(b, a, a.x < b.x);
}

/// Material-preserving smooth union returning vec3(distance, dominant_mat_id, blend_factor).
/// @use blending materials across organic joins
fn op_smooth_union_mat(a: vec2<f32>, b: vec2<f32>, k: f32) -> vec3<f32> {
    let h = clamp(0.5 + 0.5 * (b.x - a.x) / max(k, 1e-6), 0.0, 1.0);
    let d = mix(b.x, a.x, h) - k * h * (1.0 - h);
    let id = select(b.y, a.y, a.x < b.x);
    return vec3<f32>(d, id, h);
}

/// Round any SDF outward by radius r.
/// @exact
/// @use beveling sharp corners, thickening silhouettes
fn op_round(d: f32, r: f32) -> f32 {
    return d - r;
}

/// Hollow shell (onion) of half-thickness t around an SDF's surface.
/// @exact
/// @use bowls, pipes, hollow shells, rings
fn op_onion(d: f32, t: f32) -> f32 {
    return abs(d) - t;
}

/// Elongate space around the origin by half-extents h before evaluating an SDF.
/// @exact
/// @use stretching rounded shapes without distorting corner radii
fn op_elongate(p: vec3<f32>, h: vec3<f32>) -> vec3<f32> {
    return p - clamp(p, -h, h);
}

/// Extrude a 2D SDF d2d along the Z axis by half-depth h.
/// @exact
/// @use 3D logos, architectural moldings, extruded silhouettes
fn op_extrude(d2d: f32, z: f32, h: f32) -> f32 {
    let w = vec2<f32>(d2d, abs(z) - h);
    return min(max(w.x, w.y), 0.0) + length(max(w, vec2<f32>(0.0)));
}

/// Map 3D point p to 2D (radius - offset, y) for revolving a 2D SDF around the Y axis.
/// @exact
/// @use vases, chalices, pillars, pottery, bells
fn op_revolve(p: vec3<f32>, offset: f32) -> vec2<f32> {
    return vec2<f32>(length(p.xz) - offset, p.y);
}
