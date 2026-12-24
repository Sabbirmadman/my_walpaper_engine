// A ball of air: clear in the middle, bright at the rim, where it throws back
// all light, with the lamp above mirrored in it.

import bevy_pbr::render::{forward_io::VertexOutput, mesh_view_bindings::{globals, view}};

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let across = dot(in.uv, in.uv);
    if across > 1.0 {
        discard;
    }
    let out = sqrt(1.0 - across);
    let rim = pow(1.0 - out, 1.7);
    let lamp = smoothstep(0.9, 0.97, dot(vec3<f32>(in.uv, out), normalize(vec3<f32>(-0.15, 0.72, 0.62))));
    let below = smoothstep(0.75, 1.0, dot(vec3<f32>(in.uv, out), normalize(vec3<f32>(0.2, -0.75, 0.5)))) * 0.35;
    let there = clamp(0.16 + rim * 1.1 + lamp + below, 0.0, 1.0);
    // Thinned out by leaving points away, which the next pictures even out.
    let grain = fract(52.9829189 * fract(dot(in.position.xy + f32(globals.frame_count % 8u) * 5.588 + in.uv_b.x * 3.1, vec2<f32>(0.06711056, 0.00583715))));
    if there < grain {
        discard;
    }
    let bright = 0.55 + 0.7 * rim + 3.0 * lamp + below;
    return vec4<f32>(in.color.rgb * bright * view.exposure, 1.0);
}
