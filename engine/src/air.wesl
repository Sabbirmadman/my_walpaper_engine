// Puffs of fog and flying drops, softened where they touch something.

import bevy_pbr::{
    prepass::utils::prepass_depth,
    render::{
        mesh_view_bindings::{globals, view},
        view_transformations::{depth_ndc_to_view_z, position_world_to_clip},
    },
};
import terrarium_engine::specks::{Speck, Shining, FIRST_PUFF, shine};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> shining: Shining;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<storage, read> specks: array<Speck>;
// The puffs from far to near, from the first puff's place on.
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<storage, read> places: array<u32>;

struct Corner {
    @location(0) place: vec3<f32>,
    // Which speck it belongs to.
    @location(2) which: vec2<f32>,
}

struct Piece {
    @builtin(position) position: vec4<f32>,
    @location(0) at: vec3<f32>,
    @location(1) corner: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) @interpolate(flat) seed: f32,
    @location(4) @interpolate(flat) falls: u32,
}

// Flat pieces that face the eye.
@vertex
fn vertex(in: Corner) -> Piece {
    var out: Piece;
    out.corner = in.place.xy;
    var i = u32(in.which.x + 0.5);
    out.falls = select(0u, 1u, i < FIRST_PUFF);
    if out.falls == 0u {
        i = places[i];
    }
    let own = specks[i];
    if own.size <= 0.0 {
        // Nowhere to be seen.
        out.position = vec4<f32>(0.0, 0.0, -2.0, 1.0);
        return out;
    }
    let right = view.world_from_view[0].xyz;
    let up = view.world_from_view[1].xyz;
    let ahead = -view.world_from_view[2].xyz;
    let light = shine(shining, own.at);
    if out.falls == 1u {
        let radius = pow(own.size * 0.2387, 1.0 / 3.0);
        // As long as the way it goes while the eye is open.
        let across = own.speed - ahead * dot(own.speed, ahead);
        let fast = length(across);
        let along = select(up, across / max(fast, 1e-5), fast > 1e-5);
        let beside = normalize(cross(along, ahead));
        let whole = own.state == 0.0;
        let wide = radius * select(0.85, 1.25, whole);
        let shade = 0.55 + 0.75 * fract(own.seed * 97.0);
        let alpha = select(0.42, 0.16, whole) * min(own.age * 40.0 + 0.35, 1.0);
        out.at = own.at + beside * wide * in.place.x + along * (fast * 0.013 + radius) * in.place.y;
        out.color = vec4<f32>(light * shade, alpha);
    } else {
        let part = own.age / own.lasts;
        let there = min(own.age * 0.9, 1.0) * pow(max(1.0 - part, 0.0), 1.3);
        // It thins out as it spreads.
        let alpha = own.state * there * min(0.5 / (0.3 + own.size), 1.0);
        out.at = own.at + (right * in.place.x + up * in.place.y * 0.62) * own.size;
        out.color = vec4<f32>(light * own.extra.rgb * 0.55, alpha);
    }
    out.seed = own.seed;
    out.position = position_world_to_clip(out.at);
    return out;
}

// The same number for the same cell, exactly, from whichever side it is asked.
fn speck(cell: vec2<f32>) -> f32 {
    let c = bitcast<vec2<u32>>(vec2<i32>(cell));
    var h = (c.x * 0x9E3779B1u) ^ (c.y * 0x85EBCA77u);
    h = (h ^ (h >> 15u)) * 0x2C1B3C6Du;
    h = (h ^ (h >> 12u)) * 0x297A2D39u;
    return f32((h ^ (h >> 15u)) >> 8u) / 16777216.0;
}

fn cloud(at: vec2<f32>) -> f32 {
    var total = 0.0;
    var strength = 0.5;
    var p = at;
    for (var i = 0; i < 4; i++) {
        let cell = floor(p);
        let f = fract(p);
        let u = f * f * (3.0 - 2.0 * f);
        let one = mix(speck(cell), speck(cell + vec2<f32>(1.0, 0.0)), u.x);
        let two = mix(speck(cell + vec2<f32>(0.0, 1.0)), speck(cell + vec2<f32>(1.0, 1.0)), u.x);
        total += mix(one, two, u.y) * strength;
        strength *= 0.5;
        p = p * 2.03 + 4.1;
    }
    return total;
}

@fragment
fn fragment(in: Piece) -> @location(0) vec4<f32> {
    let corner = in.corner;
    var alpha = in.color.a;
    if in.falls == 1u {
        let across = 1.0 - corner.x * corner.x;
        alpha *= max(across, 0.0) * smoothstep(1.0, 0.1, abs(corner.y));
    } else {
        let edge = max(1.0 - dot(corner, corner), 0.0);
        let seed = in.seed;
        let drift = vec2<f32>(seed + globals.time * 0.05, seed * 1.7 - globals.time * 0.03);
        alpha *= edge * edge * smoothstep(0.22, 0.75, cloud(corner * 1.4 + drift) + edge * 0.18) * 1.5;
        // It ends at the glass, not in a line but softly.
        let room = min(in.at - shining.low.xyz, shining.high.xyz - in.at);
        alpha *= smoothstep(0.0, 0.14, min(room.x, min(room.y, room.z)));
@if(DEPTH_PREPASS) {
        let behind = depth_ndc_to_view_z(prepass_depth(in.position, 0u));
        let here = depth_ndc_to_view_z(in.position.z);
        alpha *= smoothstep(0.0, 0.3, here - behind);
}
        alpha *= smoothstep(0.2, 1.2, -depth_ndc_to_view_z(in.position.z));
    }
    if alpha < 0.002 {
        discard;
    }
    return vec4<f32>(in.color.rgb * view.exposure * alpha, alpha);
}
