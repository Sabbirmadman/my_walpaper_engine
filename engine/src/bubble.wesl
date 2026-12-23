// A ball of air: clear in the middle, bright at the rim, where it throws back
// all light, with the lamp above mirrored in it.

import bevy_pbr::render::{
    mesh_view_bindings::{globals, view},
    view_transformations::position_world_to_clip,
};
import terrarium_engine::specks::{Speck, Shining, shine};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> shining: Shining;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<storage, read> specks: array<Speck>;

struct Corner {
    @location(0) place: vec3<f32>,
    // Which speck it belongs to.
    @location(2) which: vec2<f32>,
}

struct Piece {
    @builtin(position) position: vec4<f32>,
    @location(0) corner: vec2<f32>,
    @location(1) @interpolate(flat) light: vec3<f32>,
    @location(2) @interpolate(flat) seed: f32,
}

@vertex
fn vertex(in: Corner) -> Piece {
    var out: Piece;
    let own = specks[u32(in.which.x + 0.5)];
    // One that is not there has no size, and so it isn't seen either.
    let at = own.at + (view.world_from_view[0].xyz * in.place.x + view.world_from_view[1].xyz * in.place.y) * own.size;
    out.position = position_world_to_clip(at);
    out.corner = in.place.xy;
    out.light = shine(shining, own.at);
    out.seed = own.seed;
    return out;
}

@fragment
fn fragment(in: Piece) -> @location(0) vec4<f32> {
    let across = dot(in.corner, in.corner);
    if across > 1.0 {
        discard;
    }
    let out = sqrt(1.0 - across);
    let rim = pow(1.0 - out, 1.7);
    let lamp = smoothstep(0.9, 0.97, dot(vec3<f32>(in.corner, out), normalize(vec3<f32>(-0.15, 0.72, 0.62))));
    let below = smoothstep(0.75, 1.0, dot(vec3<f32>(in.corner, out), normalize(vec3<f32>(0.2, -0.75, 0.5)))) * 0.35;
    let there = clamp(0.16 + rim * 1.1 + lamp + below, 0.0, 1.0);
    // Thinned out by leaving points away, which the next pictures even out.
    let grain = fract(52.9829189 * fract(dot(in.position.xy + f32(globals.frame_count % 8u) * 5.588 + in.seed * 3.1, vec2<f32>(0.06711056, 0.00583715))));
    if there < grain {
        discard;
    }
    let bright = 0.55 + 0.7 * rim + 3.0 * lamp + below;
    return vec4<f32>(in.light * bright * view.exposure, 1.0);
}
