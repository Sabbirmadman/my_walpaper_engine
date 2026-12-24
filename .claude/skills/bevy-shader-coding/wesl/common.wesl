
//! common: mathematical constants, Euclidean modulo, 2D rotation, remapping, and shaping functions.
//! Target: WESL/WGSL (Bevy 0.20+ / wgpu / naga).

const PI: f32  = 3.1415926535897932;
const TAU: f32 = 6.2831853071795865;
const HALF_PI: f32 = 1.5707963267948966;

/// Squared length of a 2D vector.
/// @use cheap distance comparisons, SDF internals
fn dot2_v2(v: vec2<f32>) -> f32 {
    return dot(v, v);
}

/// Squared length of a 3D vector.
/// @use cheap distance comparisons, SDF internals
fn dot2_v3(v: vec3<f32>) -> f32 {
    return dot(v, v);
}

/// Euclidean modulo for f32 (floor-based modulo, unlike WGSL % which is a truncated remainder).
/// @use repeating patterns, tiling, periodic animation
fn mod_f32(x: f32, y: f32) -> f32 {
    return x - y * floor(x / y);
}

/// Euclidean modulo for vec2<f32> (floor-based modulo).
/// @use 2D domain repetition, tiling
fn mod_v2(x: vec2<f32>, y: vec2<f32>) -> vec2<f32> {
    return x - y * floor(x / y);
}

/// Euclidean modulo for vec3<f32> (floor-based modulo).
/// @use 3D domain repetition, tiling
fn mod_v3(x: vec3<f32>, y: vec3<f32>) -> vec3<f32> {
    return x - y * floor(x / y);
}

/// 2D counter-clockwise rotation matrix. Multiply as rot2(a) * v.
/// Renormalizes (cos, sin) so rotations preserve distances across GPU trig implementations.
/// @use spinning parts, posing limbs, rotating fBm octaves, camera roll
fn rot2(a: f32) -> mat2x2<f32> {
    let cs = normalize(vec2<f32>(cos(a), sin(a)));
    return mat2x2<f32>(
        vec2<f32>(cs.x, cs.y),
        vec2<f32>(-cs.y, cs.x),
    );
}

/// Linear remap of x from [a, b] to [c, d] (unclamped).
/// @use converting ranges, rescaling noise
fn remap(x: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    return c + (d - c) * (x - a) / (b - a);
}

/// Linear ramp from 0 at a to 1 at b, clamped to [0, 1].
/// @use masks whose falloff should not ease in or out
fn linearstep(a: f32, b: f32, x: f32) -> f32 {
    return clamp((x - a) / (b - a), 0.0, 1.0);
}

/// Smooth cubic bump: 1 at x == c, falling to 0 at |x - c| >= w.
/// @use stripes, rings, highlights at one height, pulses in time
fn cubic_pulse(c: f32, w: f32, x_in: f32) -> f32 {
    var x = abs(x_in - c);
    if (x > w) {
        return 0.0;
    }
    x = x / w;
    return 1.0 - x * x * (3.0 - 2.0 * x);
}

/// Fast attack, exponential decay. Peaks at 1 when x == 1 / k.
/// @use heartbeat motion, impacts, flashes, plucked-string envelopes
fn exp_impulse(x: f32, k: f32) -> f32 {
    let h = k * x;
    return h * exp(1.0 - h);
}

/// Contrast curve on [0, 1] keeping 0, 0.5, and 1 fixed. k > 1 adds contrast, k < 1 flattens.
/// @use tightening masks, adjusting animation easing
fn gain(x: f32, k: f32) -> f32 {
    let s = select(1.0 - x, x, x < 0.5);
    let a = 0.5 * pow(max(2.0 * s, 0.0), k);
    return select(1.0 - a, a, x < 0.5);
}

/// Parabolic arch: 0 at x = 0 and x = 1, peak 1 at x = 0.5; k sharpens.
/// @use petal width along length, leaf profiles, arches
fn parabola(x: f32, k: f32) -> f32 {
    return pow(max(4.0 * x * (1.0 - x), 0.0), k);
}

/// Returns x when x > m; smoothly bottoms out at n when x -> 0. Requires 2n < m.
/// @use avoiding hard zero in falloffs, soft floor on thickness
fn almost_identity(x: f32, m: f32, n: f32) -> f32 {
    if (x > m) {
        return x;
    }
    let a = 2.0 * n - m;
    let b = 2.0 * m - 3.0 * n;
    let t = x / m;
    return (a * t + b) * t * t + n;
}
