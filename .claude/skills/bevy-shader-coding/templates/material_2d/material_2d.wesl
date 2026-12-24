import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import bevy_sprite_render::mesh2d::view_bindings::globals;

import super::bevy_shader_coding::common::{rot2};
import super::bevy_shader_coding::sdf2d::{sd_hexagon, sd_circle};
import super::bevy_shader_coding::operators::{op_smooth_union};
import super::bevy_shader_coding::debug::{debug_distance};

struct Procedural2dParams {
    color_a: vec4<f32>,
    color_b: vec4<f32>,
    resolution: vec2<f32>,
    radius: f32,
    debug_mode: u32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> params: Procedural2dParams;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    // Convert Bevy Y-down UV [0, 1] to centered +Y-up coordinates in [-1, 1]
    let p = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
    let t = globals.time;

    let rp = rot2(t * 0.4) * p;
    let d_hex = sd_hexagon(rp, params.radius);
    let d_orb = sd_circle(p - vec2<f32>(cos(t) * 0.35, sin(t * 1.3) * 0.25), 0.16);
    let d = op_smooth_union(d_hex, d_orb, 0.18);

    if (params.debug_mode == 1u) {
        return vec4<f32>(debug_distance(d), 1.0);
    }

    // Uniform-control-flow anti-aliased edge using analytic screen-space width
    let px = max(fwidth(d), 0.002);
    let fill = clamp(0.5 - d / px, 0.0, 1.0);
    let glow = exp(-6.0 * max(d, 0.0));

    let col = mix(params.color_a.rgb * glow, params.color_b.rgb, fill);
    return vec4<f32>(col, 1.0);
}
