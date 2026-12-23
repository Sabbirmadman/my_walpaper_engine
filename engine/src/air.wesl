// Puffs of fog and flying drops, softened where they touch something.

import bevy_pbr::{
    prepass::utils::prepass_depth,
    render::{
        forward_io::VertexOutput,
        mesh_view_bindings::{globals, view},
        view_transformations::depth_ndc_to_view_z,
    },
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> low: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> high: vec4<f32>;

fn speck(cell: vec2<f32>) -> f32 {
    return fract(sin(dot(cell, vec2<f32>(127.1, 311.7))) * 43758.547);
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
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let corner = in.uv;
    var alpha = in.color.a;
    if in.uv_b.y > 1.5 {
        // Falling water. The pattern leaves the edge and falls with it, so it
        // draws out into threads by itself.
        let fell = corner.y;
        let when = fell - globals.time;
        let beside = in.uv_b.x;
        let broad = cloud(vec2<f32>(beside * 9.0, when * 5.0));
        let fine = cloud(vec2<f32>(beside * 34.0 + 7.0, when * 9.0));
        // Closed at the edge, more and more torn on the way down.
        let torn = smoothstep(0.02, 0.3, fell);
        let threads = smoothstep(0.3 + 0.1 * torn, 0.62 + 0.1 * torn, broad * 0.55 + fine * 0.5);
        let side = 1.0 - corner.x * corner.x;
        alpha *= side * side * mix(0.2, 0.62, threads) * mix(0.55, 1.0, threads);
    } else if in.uv_b.y > 0.5 {
        let across = 1.0 - corner.x * corner.x;
        alpha *= max(across, 0.0) * smoothstep(1.0, 0.4, abs(corner.y));
    } else {
        let edge = max(1.0 - dot(corner, corner), 0.0);
        let seed = in.uv_b.x;
        let drift = vec2<f32>(seed + globals.time * 0.05, seed * 1.7 - globals.time * 0.03);
        alpha *= edge * edge * smoothstep(0.22, 0.75, cloud(corner * 1.4 + drift) + edge * 0.18) * 1.5;
        // It ends at the glass, not in a line but softly.
        let room = min(in.world_position.xyz - low.xyz, high.xyz - in.world_position.xyz);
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
