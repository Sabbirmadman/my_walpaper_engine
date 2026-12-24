
//! noise: value, gradient (Perlin-style), simplex, Voronoi, fBm, ridged, billow, domain warp, and curl flow.
//! Built on bit-exact PCG integer hashes from bevy_shader_coding::hash.

import super::common::{TAU};
import super::hash::{hash12, hash13, hash22, hash33};
/// C2-continuous quintic fade 6t^5 - 15t^4 + 10t^3 for 2D.
fn quintic_fade2(f: vec2<f32>) -> vec2<f32> {
    return f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
}

/// C2-continuous quintic fade for 3D.
fn quintic_fade3(f: vec3<f32>) -> vec3<f32> {
    return f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
}

/// Derivative of quintic_fade2: 30 t^2 (t - 1)^2.
fn quintic_fade_deriv2(f: vec2<f32>) -> vec2<f32> {
    return 30.0 * f * f * (f * (f - 2.0) + 1.0);
}

/// 2D value noise with analytic derivatives. Returns vec3(value in [0,1], d/dx, d/dy).
/// @use terrain base layers, cheap clouds, analytic normals without finite differences
fn value_noise2d_deriv(p: vec2<f32>) -> vec3<f32> {
    let i = floor(p);
    let f = fract(p);
    let u = quintic_fade2(f);
    let du = quintic_fade_deriv2(f);

    let a = hash12(i + vec2<f32>(0.0, 0.0));
    let b = hash12(i + vec2<f32>(1.0, 0.0));
    let c = hash12(i + vec2<f32>(0.0, 1.0));
    let d = hash12(i + vec2<f32>(1.0, 1.0));

    let k0 = a;
    let k1 = b - a;
    let k2 = c - a;
    let k3 = a - b - c + d;

    let val = k0 + k1 * u.x + k2 * u.y + k3 * u.x * u.y;
    let deriv = du * vec2<f32>(k1 + k3 * u.y, k2 + k3 * u.x);
    return vec3<f32>(val, deriv.x, deriv.y);
}

/// 2D value noise in [0, 1].
/// @use soft blotches, low-frequency color variation
fn value_noise2d(p: vec2<f32>) -> f32 {
    return value_noise2d_deriv(p).x;
}

/// 3D value noise in [0, 1].
/// @use volumetric density, animated 2D noise (use z = time)
fn value_noise3d(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = quintic_fade3(f);

    let n000 = hash13(i + vec3<f32>(0.0, 0.0, 0.0));
    let n100 = hash13(i + vec3<f32>(1.0, 0.0, 0.0));
    let n010 = hash13(i + vec3<f32>(0.0, 1.0, 0.0));
    let n110 = hash13(i + vec3<f32>(1.0, 1.0, 0.0));
    let n001 = hash13(i + vec3<f32>(0.0, 0.0, 1.0));
    let n101 = hash13(i + vec3<f32>(1.0, 0.0, 1.0));
    let n011 = hash13(i + vec3<f32>(0.0, 1.0, 1.0));
    let n111 = hash13(i + vec3<f32>(1.0, 1.0, 1.0));

    let nx00 = mix(n000, n100, u.x);
    let nx10 = mix(n010, n110, u.x);
    let nx01 = mix(n001, n101, u.x);
    let nx11 = mix(n011, n111, u.x);
    return mix(mix(nx00, nx10, u.y), mix(nx01, nx11, u.y), u.z);
}

fn lattice_gradient2d(cell: vec2<f32>) -> vec2<f32> {
    let angle = hash12(cell) * TAU;
    return vec2<f32>(cos(angle), sin(angle));
}

fn lattice_gradient3d(cell: vec3<f32>) -> vec3<f32> {
    let h = hash33(cell) * 2.0 - vec3<f32>(1.0);
    return normalize(h + vec3<f32>(1e-5));
}

/// 2D gradient (Perlin-style) noise with analytic derivatives. Returns vec3(val in ~[-0.7,0.7], dx, dy).
/// Less grid-aligned blockiness than value noise; prefer for fBm and terrain.
/// @use fBm, terrain with analytic normals, curl flow, marble and wood distortions
fn gradient_noise2d_deriv(p: vec2<f32>) -> vec3<f32> {
    let i = floor(p);
    let f = fract(p);
    let u = quintic_fade2(f);
    let du = quintic_fade_deriv2(f);

    let ga = lattice_gradient2d(i + vec2<f32>(0.0, 0.0));
    let gb = lattice_gradient2d(i + vec2<f32>(1.0, 0.0));
    let gc = lattice_gradient2d(i + vec2<f32>(0.0, 1.0));
    let gd = lattice_gradient2d(i + vec2<f32>(1.0, 1.0));

    let va = dot(ga, f - vec2<f32>(0.0, 0.0));
    let vb = dot(gb, f - vec2<f32>(1.0, 0.0));
    let vc = dot(gc, f - vec2<f32>(0.0, 1.0));
    let vd = dot(gd, f - vec2<f32>(1.0, 1.0));

    let val = va + u.x * (vb - va) + u.y * (vc - va) + u.x * u.y * (va - vb - vc + vd);
    let deriv = ga + u.x * (gb - ga) + u.y * (gc - ga) + u.x * u.y * (ga - gb - gc + gd)
              + du * vec2<f32>(vb - va + u.y * (va - vb - vc + vd),
                               vc - va + u.x * (va - vb - vc + vd));
    return vec3<f32>(val, deriv.x, deriv.y);
}

/// 2D gradient noise in ~[-0.7, 0.7].
/// @use fBm, procedural textures, organic masks
fn gradient_noise2d(p: vec2<f32>) -> f32 {
    return gradient_noise2d_deriv(p).x;
}

/// 3D gradient noise in ~[-0.7, 0.7].
/// @use 3D fBm, clouds, rock displacement, solid wood/marble
fn gradient_noise3d(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = quintic_fade3(f);

    let v000 = dot(lattice_gradient3d(i + vec3<f32>(0.0, 0.0, 0.0)), f - vec3<f32>(0.0, 0.0, 0.0));
    let v100 = dot(lattice_gradient3d(i + vec3<f32>(1.0, 0.0, 0.0)), f - vec3<f32>(1.0, 0.0, 0.0));
    let v010 = dot(lattice_gradient3d(i + vec3<f32>(0.0, 1.0, 0.0)), f - vec3<f32>(0.0, 1.0, 0.0));
    let v110 = dot(lattice_gradient3d(i + vec3<f32>(1.0, 1.0, 0.0)), f - vec3<f32>(1.0, 1.0, 0.0));
    let v001 = dot(lattice_gradient3d(i + vec3<f32>(0.0, 0.0, 1.0)), f - vec3<f32>(0.0, 0.0, 1.0));
    let v101 = dot(lattice_gradient3d(i + vec3<f32>(1.0, 0.0, 1.0)), f - vec3<f32>(1.0, 0.0, 1.0));
    let v011 = dot(lattice_gradient3d(i + vec3<f32>(0.0, 1.0, 1.0)), f - vec3<f32>(0.0, 1.0, 1.0));
    let v111 = dot(lattice_gradient3d(i + vec3<f32>(1.0, 1.0, 1.0)), f - vec3<f32>(1.0, 1.0, 1.0));

    let nx00 = mix(v000, v100, u.x);
    let nx10 = mix(v010, v110, u.x);
    let nx01 = mix(v001, v101, u.x);
    let nx11 = mix(v011, v111, u.x);
    return mix(mix(nx00, nx10, u.y), mix(nx01, nx11, u.y), u.z);
}

/// 2D fBm (fractional Brownian motion) over rotated gradient noise octaves.
/// @use terrain heightfields, clouds, surface roughness, weathering
fn fbm2d(p_in: vec2<f32>, octaves: i32, lacunarity: f32, gain_factor: f32) -> f32 {
    let rot = mat2x2<f32>(vec2<f32>(0.8, 0.6), vec2<f32>(-0.6, 0.8));
    var p = p_in;
    var sum = 0.0;
    var amp = 0.5;
    var norm = 0.0;
    for (var i: i32 = 0; i < octaves; i = i + 1) {
        sum = sum + amp * gradient_noise2d(p);
        norm = norm + amp;
        p = rot * p * lacunarity + vec2<f32>(17.3, 31.7);
        amp = amp * gain_factor;
    }
    return sum / max(norm, 1e-6);
}

/// 3D fBm over gradient noise octaves.
/// @use 3D volumetric clouds, rock erosion, marble veins
fn fbm3d(p_in: vec3<f32>, octaves: i32, lacunarity: f32, gain_factor: f32) -> f32 {
    var p = p_in;
    var sum = 0.0;
    var amp = 0.5;
    var norm = 0.0;
    for (var i: i32 = 0; i < octaves; i = i + 1) {
        sum = sum + amp * gradient_noise3d(p);
        norm = norm + amp;
        p = p * lacunarity + vec3<f32>(19.1, 33.4, 47.2);
        amp = amp * gain_factor;
    }
    return sum / max(norm, 1e-6);
}

/// Ridged multifractal 2D noise in [0, 1] for sharp mountain crests, lightning, and cracks.
/// @use alpine ridges, lightning bolts, dry mud cracks, veined rock
fn ridged_fbm2d(p_in: vec2<f32>, octaves: i32, lacunarity: f32, gain_factor: f32) -> f32 {
    let rot = mat2x2<f32>(vec2<f32>(0.8, 0.6), vec2<f32>(-0.6, 0.8));
    var p = p_in;
    var sum = 0.0;
    var amp = 0.5;
    var weight = 1.0;
    var norm = 0.0;
    for (var i: i32 = 0; i < octaves; i = i + 1) {
        var n = 1.0 - abs(gradient_noise2d(p) * 1.4);
        n = clamp(n, 0.0, 1.0);
        n = n * n * weight;
        weight = clamp(n * 2.0, 0.0, 1.0);
        sum = sum + n * amp;
        norm = norm + amp;
        p = rot * p * lacunarity + vec2<f32>(11.7, 23.1);
        amp = amp * gain_factor;
    }
    return sum / max(norm, 1e-6);
}

/// Billow 2D noise in [0, 1] for puffy clouds, moss, and soft pillows.
/// @use cumulus clouds, moss clumps, soft foliage mounds
fn billow_fbm2d(p_in: vec2<f32>, octaves: i32, lacunarity: f32, gain_factor: f32) -> f32 {
    let rot = mat2x2<f32>(vec2<f32>(0.8, 0.6), vec2<f32>(-0.6, 0.8));
    var p = p_in;
    var sum = 0.0;
    var amp = 0.5;
    var norm = 0.0;
    for (var i: i32 = 0; i < octaves; i = i + 1) {
        let n = abs(gradient_noise2d(p) * 1.4);
        sum = sum + amp * n;
        norm = norm + amp;
        p = rot * p * lacunarity + vec2<f32>(7.3, 13.9);
        amp = amp * gain_factor;
    }
    return sum / max(norm, 1e-6);
}

/// Domain-warped 2D fBm (Inigo Quilez two-stage warp).
/// @use marble, smoke swirls, painterly clouds, flowing lava, organic erosion
fn domain_warp2d(p: vec2<f32>, strength: f32) -> f32 {
    let q = vec2<f32>(
        fbm2d(p + vec2<f32>(0.0, 0.0), 4, 2.0, 0.5),
        fbm2d(p + vec2<f32>(5.2, 1.3), 4, 2.0, 0.5),
    );
    let r = vec2<f32>(
        fbm2d(p + strength * q + vec2<f32>(1.7, 9.2), 4, 2.0, 0.5),
        fbm2d(p + strength * q + vec2<f32>(8.3, 2.8), 4, 2.0, 0.5),
    );
    return fbm2d(p + strength * r, 4, 2.0, 0.5);
}

/// Divergence-free 2D curl velocity field from analytic gradient noise derivatives.
/// @use fluid-like advection, smoke wisps, magical particles, flowing water streaks
fn curl_noise2d(p: vec2<f32>) -> vec2<f32> {
    let d = gradient_noise2d_deriv(p);
    return vec2<f32>(d.z, -d.y);
}

/// 2D Voronoi / Worley cellular noise. Returns vec3(f1_dist, f2_minus_f1_edge_dist, cell_hash).
/// @use caustics, cobblestones, cracked mud, scales, cellular rock, foam
fn voronoi2d(p: vec2<f32>, jitter: f32) -> vec3<f32> {
    let n = floor(p);
    let f = fract(p);

    var md1 = 8.0;
    var md2 = 8.0;
    var id = 0.0;

    for (var j: i32 = -1; j <= 1; j = j + 1) {
        for (var i: i32 = -1; i <= 1; i = i + 1) {
            let g = vec2<f32>(f32(i), f32(j));
            let cell = n + g;
            let o = hash22(cell) * jitter + vec2<f32>(0.5 * (1.0 - jitter));
            let r = g + o - f;
            let d = dot(r, r);
            if (d < md1) {
                md2 = md1;
                md1 = d;
                id = hash12(cell);
            } else if (d < md2) {
                md2 = d;
            }
        }
    }
    let f1 = sqrt(md1);
    let f2 = sqrt(md2);
    return vec3<f32>(f1, f2 - f1, id);
}
