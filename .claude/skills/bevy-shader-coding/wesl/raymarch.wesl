
//! raymarch: analytic ray intersections (sphere, plane, AABB), sphere tracing, tetrahedral normals,
//! soft shadows, and ambient occlusion.
//! Note: functions calling scene_map(p: vec3<f32>) -> vec2<f32> expect the host shader to define
//! fn scene_map(p: vec3<f32>) -> vec2<f32> returning vec2(signed_distance, material_id).

struct RayHit {
    t: f32,
    mat_id: f32,
    steps: i32,
    hit: bool,
}

/// Analytic ray-sphere intersection. Returns vec2(t_near, t_far); t_far < 0.0 on miss.
/// @use bounding spheres, planetary atmospheres, cheap sky domes
fn ray_sphere(ro: vec3<f32>, rd: vec3<f32>, center: vec3<f32>, radius: f32) -> vec2<f32> {
    let oc = ro - center;
    let b = dot(oc, rd);
    let c = dot(oc, oc) - radius * radius;
    let h = b * b - c;
    if (h < 0.0) {
        return vec2<f32>(-1.0, -1.0);
    }
    let s = sqrt(h);
    return vec2<f32>(-b - s, -b + s);
}

/// Analytic ray-plane intersection against dot(p, n) + d = 0. Returns -1.0 on miss/parallel.
/// @use ground planes, water planes, shadow catchers
fn ray_plane(ro: vec3<f32>, rd: vec3<f32>, n: vec3<f32>, d: f32) -> f32 {
    let denom = dot(rd, n);
    if (abs(denom) < 1e-6) {
        return -1.0;
    }
    return -(dot(ro, n) + d) / denom;
}

/// Analytic ray-AABB intersection for box centered at origin with half-extents b.
/// Returns vec2(t_near, t_far); miss when t_near > t_far or t_far < 0.0.
/// @use bounding volumes for raymarched objects, voxel slabs, volumetric boxes
fn ray_box(ro: vec3<f32>, rd: vec3<f32>, b: vec3<f32>) -> vec2<f32> {
    let inv_rd = vec3<f32>(1.0) / select(rd, vec3<f32>(1e-6), abs(rd) < vec3<f32>(1e-6));
    let n = inv_rd * ro;
    let k = abs(inv_rd) * b;
    let t1 = -n - k;
    let t2 = -n + k;
    let t_near = max(max(t1.x, t1.y), t1.z);
    let t_far = min(min(t2.x, t2.y), t2.z);
    if (t_near > t_far || t_far < 0.0) {
        return vec2<f32>(-1.0, -1.0);
    }
    return vec2<f32>(t_near, t_far);
}

/// Distance-adaptive hit threshold: grows linearly with ray distance t to avoid wasted steps far away.
/// @use sphere tracing termination
fn march_epsilon(t: f32, base_eps: f32) -> f32 {
    return max(base_eps, base_eps * t);
}

/// Sphere-trace scene_map(p) from ro along unit rd within [t_min, t_max].
/// step_scale < 1.0 (e.g. 0.7) stabilizes non-isometric deformations (twist, bend, displacement).
/// @use primary rays, reflections, procedural 3D scenes
fn raymarch(ro: vec3<f32>, rd: vec3<f32>, t_min: f32, t_max: f32, max_steps: i32, step_scale: f32) -> RayHit {
    var t = t_min;
    var mat_id = -1.0;
    var hit = false;
    var steps: i32 = 0;

    for (var i: i32 = 0; i < max_steps; i = i + 1) {
        steps = i + 1;
        let p = ro + rd * t;
        let res = scene_map(p);
        let eps = march_epsilon(t, 0.0005);
        if (abs(res.x) < eps) {
            mat_id = res.y;
            hit = true;
            break;
        }
        t = t + res.x * step_scale;
        if (t > t_max) {
            break;
        }
    }
    return RayHit(t, mat_id, steps, hit);
}

/// 4-tap tetrahedral finite-difference normal of scene_map(p).
/// @use SDF shading normals (cheaper than 6-tap central differences)
fn calc_normal(p: vec3<f32>, eps: f32) -> vec3<f32> {
    let k1 = vec3<f32>( 1.0, -1.0, -1.0);
    let k2 = vec3<f32>(-1.0, -1.0,  1.0);
    let k3 = vec3<f32>(-1.0,  1.0, -1.0);
    let k4 = vec3<f32>( 1.0,  1.0,  1.0);
    let n = k1 * scene_map(p + k1 * eps).x
          + k2 * scene_map(p + k2 * eps).x
          + k3 * scene_map(p + k3 * eps).x
          + k4 * scene_map(p + k4 * eps).x;
    return normalize(n + vec3<f32>(1e-7));
}

/// Improved soft shadow along unit light direction ld (Inigo Quilez triangulation method).
/// k controls penumbra sharpness (higher = sharper, e.g. 8.0..32.0). Returns [0, 1].
/// @use sun shadows, key light shadows in SDF scenes
fn soft_shadow(ro: vec3<f32>, ld: vec3<f32>, t_min: f32, t_max: f32, k: f32) -> f32 {
    var res = 1.0;
    var t = t_min;
    var ph = 1e10;
    for (var i: i32 = 0; i < 48; i = i + 1) {
        let h = scene_map(ro + ld * t).x;
        if (h < 0.0005) {
            return 0.0;
        }
        let y = h * h / max(2.0 * ph, 1e-6);
        let d = sqrt(max(h * h - y * y, 0.0));
        res = min(res, k * d / max(0.0001, t - y));
        ph = h;
        t = t + clamp(h, 0.01, 0.5);
        if (t > t_max) {
            break;
        }
    }
    return clamp(res, 0.0, 1.0);
}

/// 5-tap SDF ambient occlusion along normal n. Returns [0, 1].
/// @use crevice darkening, contact grounding
fn calc_ao(p: vec3<f32>, n: vec3<f32>) -> f32 {
    var occ = 0.0;
    var sca = 1.0;
    for (var i: i32 = 0; i < 5; i = i + 1) {
        let h = 0.02 + 0.14 * f32(i) / 4.0;
        let d = scene_map(p + n * h).x;
        occ = occ + (h - d) * sca;
        sca = sca * 0.75;
    }
    return clamp(1.0 - 2.5 * occ, 0.0, 1.0);
}
