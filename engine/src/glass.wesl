// Thin clear sheets. Bevy lights a surface with the direction it stored for the
// nearest solid thing in that pixel, which for glass is whatever is behind it.
// This uses the glass's own.

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    mesh_types::MESH_FLAGS_SHADOW_RECEIVER_BIT,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var input = pbr_input_from_standard_material(in, is_front);
    input.N = normalize(input.world_normal);
    // A clear pane throws no light back except as a mirror, so nothing casts a
    // shadow on it. Coloured or frosted edges do.
    let body = smoothstep(0.1, 0.4, input.material.base_color.a);
    input.material.base_color = vec4<f32>(input.material.base_color.rgb * body, input.material.base_color.a);
    // Looking for shadows on it anyway takes an eighth of the whole picture.
    if body <= 0.0 {
        input.flags &= ~MESH_FLAGS_SHADOW_RECEIVER_BIT;
    }
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(input);
    out.color = main_pass_post_lighting_processing(input, out.color);
    return out;
}
