
//! pattern: box-filtered anti-aliased patterns (checker, grid, stripes), hex grids, bricks, and Truchet tiles.
//! Compute derivative footprints (fwidth) in uniform control flow BEFORE branching.

import super::hash::{hash12};
/// Box-filtered anti-aliased checkerboard in [0, 1]. Pass w = fwidth(p) computed in uniform control flow.
/// @use floors, chessboards, debug UV visualization, test patterns
fn filtered_checker(p: vec2<f32>, w_in: vec2<f32>) -> f32 {
    let w = max(w_in, vec2<f32>(1e-5));
    let i = (abs(fract((p - 0.5 * w) * 0.5) - vec2<f32>(0.5))
           - abs(fract((p + 0.5 * w) * 0.5) - vec2<f32>(0.5))) / (w * 0.5);
    return 0.5 - 0.5 * i.x * i.y;
}

/// Box-filtered grid lines (unit cells, line width = 1 / n of a cell). Returns 1 on lines, 0 inside.
/// @use blueprints, graph paper, sci-fi floors, tile grout
fn filtered_grid(p: vec2<f32>, w_in: vec2<f32>, n: f32) -> f32 {
    let w = max(w_in, vec2<f32>(1e-5));
    let a = p + 0.5 * w;
    let b = p - 0.5 * w;
    let i = (floor(a) + min(fract(a) * n, vec2<f32>(1.0))
           - floor(b) - min(fract(b) * n, vec2<f32>(1.0))) / (n * w);
    return 1.0 - (1.0 - i.x) * (1.0 - i.y);
}

/// Box-filtered stripes along x with period 1 and duty cycle 0.5. Returns [0, 1].
/// @use awnings, zebra stripes, road markings, contour bands
fn filtered_stripes(x: f32, w_in: f32) -> f32 {
    let w = max(w_in, 1e-5);
    let a = x + 0.5 * w;
    let b = x - 0.5 * w;
    let i = (floor(a) + min(fract(a) * 2.0, 1.0)
           - floor(b) - min(fract(b) * 2.0, 1.0)) / (2.0 * w);
    return clamp(i, 0.0, 1.0);
}

/// Pointy-top hexagonal grid with unit spacing between centers.
/// Returns vec4(local_offset.x, local_offset.y, hex_id.x, hex_id.y).
/// @use honeycomb, scales, hex tiles, strategy game boards
fn hex_grid(p: vec2<f32>) -> vec4<f32> {
    let r = vec2<f32>(1.0, 1.7320508);
    let h = r * 0.5;
    let a = p - r * floor(p / r) - h;
    let b = (p - h) - r * floor((p - h) / r) - h;
    let gv = select(b, a, dot(a, a) < dot(b, b));
    let id = round((p - gv) / h);
    return vec4<f32>(gv.x, gv.y, id.x, id.y);
}

/// Distance from a hex_grid local coordinate to its hexagon's edge (0.5 at center, 0 on edge).
/// @use hex borders, bevels, edge wear on hex tiles
fn hex_edge_distance(local: vec2<f32>) -> f32 {
    let p = abs(local);
    let d = max(dot(p, normalize(vec2<f32>(1.0, 1.7320508))), p.x);
    return 0.5 - d;
}

/// Brick wall tiling. Returns vec3(local_uv.x, local_uv.y, mortar_mask in [0,1]).
/// @use brickwork, masonry, facades, tiled pavements
fn brick_pattern(p: vec2<f32>, aspect: f32, mortar: f32) -> vec3<f32> {
    let row = floor(p.y);
    let offset = 0.5 * (row - 2.0 * floor(row * 0.5));
    let uv = vec2<f32>(fract(p.x / aspect + offset), fract(p.y));
    let mx = step(mortar / aspect, uv.x) * step(uv.x, 1.0 - mortar / aspect);
    let my = step(mortar, uv.y) * step(uv.y, 1.0 - mortar);
    return vec3<f32>(uv.x, uv.y, mx * my);
}

/// Truchet quarter-circle arc tiling. Returns signed distance to arcs of half-width hw.
/// @use procedural mazes, pipes, Celtic weaves, sci-fi circuit traces
fn truchet_arcs(p: vec2<f32>, hw: f32) -> f32 {
    let cell = floor(p);
    var gv = fract(p) - vec2<f32>(0.5);
    if (hash12(cell) > 0.5) {
        gv.x = -gv.x;
    }
    let s = select(-1.0, 1.0, gv.x + gv.y > 0.0);
    let c = gv - vec2<f32>(0.5 * s);
    return abs(length(c) - 0.5) - hw;
}
