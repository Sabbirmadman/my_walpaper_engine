// See-through skin, such as fins and wings. It is drawn as solid points with
// gaps between them, others in every picture, which upscale.wesl makes even.
// Only what is solid can be seen through water, and only that moves along when
// the pictures are put together.

import bevy_pbr::render::{mesh_view_bindings::view, pbr_bindings};

@if(PREPASS_PIPELINE)
import bevy_render::globals::Globals;
@if(PREPASS_PIPELINE)
import bevy_pbr::{
    prepass::io::{VertexOutput, FragmentOutput},
    render::pbr_prepass_functions::calculate_motion_vector,
};
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::globals,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;

// Whether there is a gap here.
fn is_gap(position: vec2<f32>, alpha: f32, more: f32) -> bool {
    let at = position + f32(globals.frame_count % 64u) * 5.588238;
    let grain = fract(52.9829189 * fract(dot(at, vec2<f32>(0.06711056, 0.00583715))));
    // Thin skin still catches the light, and has to be seen from afar.
    return 1.0 - pow(1.0 - clamp(alpha, 0.0, 1.0), 2.6) + more <= grain;
}

@if(PREPASS_PIPELINE)
fn is_gap_in_front(in: VertexOutput) -> bool {
    var alpha = pbr_bindings::material.base_color.a;
@if(VERTEX_UVS_A)
    alpha *= textureSampleBias(pbr_bindings::base_color_texture, pbr_bindings::base_color_sampler, in.uv, view.mip_bias).a;
    return is_gap(in.position.xy, alpha, 0.0);
}

@if(PREPASS_PIPELINE && PREPASS_FRAGMENT)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    if is_gap_in_front(in) {
        discard;
    }
    var out: FragmentOutput;
@if(NORMAL_PREPASS)
    out.normal = vec4<f32>(normalize(in.world_normal) * select(-0.5, 0.5, is_front) + 0.5, 1.0);
@if(MOTION_VECTOR_PREPASS)
    out.motion_vector = calculate_motion_vector(in.world_position, in.previous_world_position);
    return out;
}

@if(PREPASS_PIPELINE && !PREPASS_FRAGMENT)
@fragment
fn fragment(in: VertexOutput) {
    if is_gap_in_front(in) {
        discard;
    }
}

@if(!PREPASS_PIPELINE)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var input = pbr_input_from_standard_material(in, is_front);
    // A little more than the depth has, or there would be holes.
    if is_gap(in.position.xy, input.material.base_color.a, 0.01) {
        discard;
    }
    input.material.base_color.a = 1.0;
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(input, apply_pbr_lighting(input));
    return out;
}
