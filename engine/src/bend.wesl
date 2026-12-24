// Leaves that are bent aside by whoever sits in them or passes through. Only
// leaves are drawn with this. It does what Bevy's own does for things without
// joints, and moves each point between the two.

import bevy_pbr::{
    render::{
        mesh_functions,
        view_transformations::position_world_to_clip,
    },
};
@if(PREPASS_PIPELINE) import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@else import bevy_pbr::render::forward_io::{Vertex, VertexOutput, decompress_vertex};
@if(PREPASS_PIPELINE) import bevy_render::globals::Globals;
@else import bevy_pbr::render::mesh_view_bindings::globals;

@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;

// An animal: its middle and half its width, the way it faces and half its
// length, and its upper side and half its height.
struct Passer {
    middle: vec4<f32>,
    ahead: vec4<f32>,
    up: vec4<f32>,
}

// Leaves that something pushed: where, how far around, how far they are off, and
// how far they were in the last picture.
struct Push {
    at: vec4<f32>,
    off: vec4<f32>,
    was: vec4<f32>,
}

struct Life {
    // How strong the breeze is.
    air: vec4<f32>,
    passers: array<Passer, 24>,
    pushes: array<Push, 48>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(110) var<storage, read> life: Life;

// How far around a body leaves still give way, in sizes of it.
const AROUND: f32 = 1.7;

// `root` is where the plant stands, which stays as it is.
fn bent(at: vec3<f32>, root: vec3<f32>) -> vec3<f32> {
    var to = at;
    let gives = smoothstep(0.0, 0.06, at.y - root.y);
    for (var i = 0u; i < 24u; i++) {
        let one = life.passers[i];
        if one.middle.w <= 0.0 {
            break;
        }
        let off = to - one.middle.xyz;
        let far = max(one.ahead.w, max(one.middle.w, one.up.w)) * AROUND;
        if dot(off, off) > far * far {
            continue;
        }
        let side = cross(one.up.xyz, one.ahead.xyz);
        let size = vec3<f32>(one.middle.w, one.up.w, one.ahead.w);
        let part = vec3<f32>(dot(off, side), dot(off, one.up.xyz), dot(off, one.ahead.xyz)) / size;
        let away = length(part);
        if away >= AROUND {
            continue;
        }
        // What was in it comes to lie just around it, still in the same order.
        let wanted = 1.0 + away * (AROUND - 1.0) / AROUND;
        let more = part / max(away, 0.05) * (wanted - away) * size;
        to += (side * more.x + one.up.xyz * more.y + one.ahead.xyz * more.z) * gives;
    }
    return to;
}

// How far a point of a leaf is off because of the breeze and of what pushed it.
// `long` is how far it is from the stem that holds it. `kind` says how long all
// of it is, in tenths, and after the point it has a number of its own. `ago` is
// 0 for now and 1 for the last picture.
fn swung(at: vec3<f32>, long: f32, kind: f32, larger: f32, ago: f32) -> vec3<f32> {
    let time = globals.time - globals.delta_time * ago;
    let own = fract(kind);
    // What is long sways slowly, as everything that hangs or stands does.
    let pace = clamp(0.8 / sqrt(floor(kind) * 0.1 * larger + 0.1), 0.45, 1.7) * (0.85 + 0.3 * own);
    // Gusts go through all of them, one after the other.
    let gust = 0.6 + 0.4 * sin(time * 0.45 - dot(at, vec3<f32>(0.5, 0.1, 0.3)));
    let phase = own * 6.283 + dot(at, vec3<f32>(1.1, 0.6, 1.7));
    let sway = vec3<f32>(
        sin(time * pace * 1.25 + phase) + 0.35 * sin(time * pace * 2.9 + phase * 2.3),
        0.7 * sin(time * pace * 1.6 + phase * 1.7),
        cos(time * pace * 1.05 + phase * 1.3),
    );
    // A short leaf turns by a few degrees, and a long one by less.
    var off = sway * gust * life.air.x * 0.035 * long / (0.25 + long);
    for (var i = 0u; i < 48u; i++) {
        let push = life.pushes[i];
        if push.at.w <= 0.0 {
            break;
        }
        let far = distance(at, push.at.xyz) / push.at.w;
        off += mix(push.off.xyz, push.was.xyz, ago) * (1.0 - smoothstep(0.35, 1.0, far)) * min(long * 4.0, 1.0);
    }
    // It turns about its stem and doesn't get longer.
    let most = 0.6 * long;
    return off * min(1.0, most / max(length(off), 1e-5));
}

@vertex
fn vertex(given: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let vertex = decompress_vertex(given, given.instance_index);
    let place = mesh_functions::get_world_from_local(given.instance_index);
    let still = mesh_functions::mesh_position_local_to_world(place, vec4<f32>(vertex.position, 1.0));
    let larger = length(place[0].xyz);
@if(VERTEX_UVS_B)
    let hinge = vec2<f32>(vertex.uv_b.x * larger, vertex.uv_b.y);
@if(!VERTEX_UVS_B)
    let hinge = vec2<f32>(distance(still.xyz, place[3].xyz), 3.0 + fract(dot(place[3].xyz, vec3<f32>(3.1, 1.7, 2.3))) * 0.99);
    let off = swung(still.xyz, hinge.x, hinge.y, larger, 0.0);
    out.world_position = vec4<f32>(bent(still.xyz + off, place[3].xyz), 1.0);
    out.position = position_world_to_clip(out.world_position.xyz);
@if(PREPASS_PIPELINE && UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(VERTEX_UVS_A)
    out.uv = vertex.uv;
@if(VERTEX_UVS_B)
    out.uv_b = vertex.uv_b;
@if(VERTEX_NORMALS && (!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS))
    out.world_normal = mesh_functions::mesh_normal_local_to_world(vertex.normal, given.instance_index);
@if(VERTEX_TANGENTS && (!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS))
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(place, vertex.tangent, given.instance_index);
@if(VERTEX_COLORS)
    out.color = vertex.color;
@if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS) {
    // The upscaler has to know where it was, or a moving leaf would smear.
    let placed = mesh_functions::get_previous_world_from_local(given.instance_index);
    let before = mesh_functions::mesh_position_local_to_world(placed, vec4<f32>(vertex.position, 1.0));
    let was = swung(before.xyz, hinge.x, hinge.y, larger, 1.0);
    out.previous_world_position = vec4<f32>(bent(before.xyz + was, placed[3].xyz), 1.0);
}
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = given.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(given.instance_index, place[3]);
    return out;
}
