
//! hash: bit-exact integer hashes (PCG) and float wrappers for lattice IDs.
//! Naming: hashNM returns N floats in [0, 1) from M float inputs (expected integer-valued).
//! Never use fract(sin(dot(p, k)) * 43758.5453): sin() varies across GPUs and degrades at large coords.
//! Integer mixers follow Jarzynski & Olano, "Hash Functions for GPU Rendering" (JCGT 2020).

const INV_UINT_MAX: f32 = 1.0 / 4294967296.0;

/// PCG-style 1D integer hash.
/// @use seeding, per-instance randomness, building higher-dimensional hashes
fn pcg_hash(v: u32) -> u32 {
    let state = v * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

/// PCG 3D integer hash.
/// @use 3D lattice noise, 3D Voronoi, volumetric jitter
fn pcg3d(v_in: vec3<u32>) -> vec3<u32> {
    var v = v_in * 1664525u + vec3<u32>(1013904223u);
    v.x = v.x + v.y * v.z;
    v.y = v.y + v.z * v.x;
    v.z = v.z + v.x * v.y;
    v = v ^ (v >> vec3<u32>(16u));
    v.x = v.x + v.y * v.z;
    v.y = v.y + v.z * v.x;
    v.z = v.z + v.x * v.y;
    return v;
}

/// PCG 4D integer hash.
/// @use 4D noise, animated 3D jitter, per-frame pixel noise
fn pcg4d(v_in: vec4<u32>) -> vec4<u32> {
    var v = v_in * 1664525u + vec4<u32>(1013904223u);
    v.x = v.x + v.y * v.w;
    v.y = v.y + v.z * v.x;
    v.z = v.z + v.x * v.y;
    v.w = v.w + v.y * v.z;
    v = v ^ (v >> vec4<u32>(16u));
    v.x = v.x + v.y * v.w;
    v.y = v.y + v.z * v.x;
    v.z = v.z + v.x * v.y;
    v.w = v.w + v.y * v.z;
    return v;
}

/// Convert a signed integer-valued float to u32 bit pattern safely (avoids negative float -> u32 UB).
fn f2u(x: f32) -> u32 {
    return bitcast<u32>(i32(floor(x)));
}

/// 1D -> 1D float hash in [0, 1). Pass integer-valued input (e.g. cell ID).
/// @use 1D randomness, per-ID variation
fn hash11(p: f32) -> f32 {
    return f32(pcg_hash(f2u(p))) * INV_UINT_MAX;
}

/// 2D -> 1D float hash in [0, 1). Pass integer-valued cell/pixel coordinates.
/// @use 2D value noise, per-tile random values, dithering
fn hash12(p: vec2<f32>) -> f32 {
    let q = pcg3d(vec3<u32>(f2u(p.x), f2u(p.y), 1u));
    return f32(q.x) * INV_UINT_MAX;
}

/// 3D -> 1D float hash in [0, 1). Pass integer-valued coordinates.
/// @use 3D value noise, per-frame screen jitter
fn hash13(p: vec3<f32>) -> f32 {
    let q = pcg3d(vec3<u32>(f2u(p.x), f2u(p.y), f2u(p.z)));
    return f32(q.x) * INV_UINT_MAX;
}

/// 2D -> 2D float hash in [0, 1)^2. Pass integer-valued coordinates.
/// @use 2D Voronoi feature points, 2D jitter, TPDF dither
fn hash22(p: vec2<f32>) -> vec2<f32> {
    let q = pcg3d(vec3<u32>(f2u(p.x), f2u(p.y), 2u));
    return vec2<f32>(f32(q.x), f32(q.y)) * INV_UINT_MAX;
}

/// 3D -> 2D float hash in [0, 1)^2.
/// @use animated 2D jitter, temporal sampling
fn hash23(p: vec3<f32>) -> vec2<f32> {
    let q = pcg3d(vec3<u32>(f2u(p.x), f2u(p.y), f2u(p.z)));
    return vec2<f32>(f32(q.x), f32(q.y)) * INV_UINT_MAX;
}

/// 2D -> 3D float hash in [0, 1)^3.
/// @use per-tile random color, 3D offset per 2D cell
fn hash32(p: vec2<f32>) -> vec3<f32> {
    let q = pcg3d(vec3<u32>(f2u(p.x), f2u(p.y), 3u));
    return vec3<f32>(f32(q.x), f32(q.y), f32(q.z)) * INV_UINT_MAX;
}

/// 3D -> 3D float hash in [0, 1)^3.
/// @use 3D Voronoi feature points, 3D gradient noise
fn hash33(p: vec3<f32>) -> vec3<f32> {
    let q = pcg3d(vec3<u32>(f2u(p.x), f2u(p.y), f2u(p.z)));
    return vec3<f32>(f32(q.x), f32(q.y), f32(q.z)) * INV_UINT_MAX;
}

/// 4D -> 4D float hash in [0, 1)^4.
/// @use 4D procedural variation, stochastic sampling
fn hash44(p: vec4<f32>) -> vec4<f32> {
    let q = pcg4d(vec4<u32>(f2u(p.x), f2u(p.y), f2u(p.z), f2u(p.w)));
    return vec4<f32>(f32(q.x), f32(q.y), f32(q.z), f32(q.w)) * INV_UINT_MAX;
}
