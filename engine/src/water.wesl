// Clear water: moving waves on top, and a tint that deepens with the distance
// light really travels through it.

import bevy_pbr::{
    prepass::utils::prepass_depth,
    render::{
        forward_io::{VertexOutput, FragmentOutput},
        mesh_view_bindings::{globals, view},
        pbr_fragment::pbr_input_from_standard_material,
        pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
        view_transformations::{depth_ndc_to_view_z, ndc_to_frag_coord, position_world_to_clip, position_world_to_view},
    },
};

struct Water {
    // Wave strength, and the longest way through the water.
    settings: vec4<f32>,
    // Colour of light after travelling the distance in the last number.
    tint: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> water: Water;

// Slope of several small waves crossing at different angles.
fn waves(at: vec2<f32>, time: f32) -> vec2<f32> {
    var slope = vec2<f32>(0.0);
    var angle = 0.6;
    var frequency = 2.3;
    var strength = 0.05;
    var bend = vec2<f32>(0.0);
    for (var i = 0; i < 7; i++) {
        let direction = vec2<f32>(cos(angle), sin(angle));
        let phase = dot(at + bend, direction) * frequency + time * sqrt(frequency) * 0.95;
        let wave = direction * cos(phase) * strength;
        slope += wave;
        // Each wave pushes the next around, which hides the repetition.
        bend += wave * 1.6;
        angle += 2.1;
        frequency *= 1.45;
        strength *= 0.86;
    }
    return slope;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var input = pbr_input_from_standard_material(in, is_front);
    input.N = normalize(input.world_normal);
    if in.world_normal.y > 0.5 {
        let slope = waves(in.world_position.xz, globals.time) * water.settings.x;
        input.N = normalize(vec3<f32>(-slope.x, 1.0, -slope.y));
    }

    // How far light travels through the water to whatever is behind it.
    var through = water.settings.y;
    var bent = through;
@if(DEPTH_PREPASS) {
    let behind = prepass_depth(in.position, 0u);
    if behind > 0.0 {
        let here = position_world_to_view(in.world_position.xyz);
        // From distance straight ahead to distance along the line of sight.
        let along = length(here) / max(-here.z, 0.001);
        through = clamp((here.z - depth_ndc_to_view_z(behind)) * along, 0.0, water.settings.y);
    }
    // Bent light reaches the same depth by a steeper, shorter way.
    let into = refract(-input.V, input.N, 1.0 / input.material.ior);
    let straight = abs(dot(input.V, input.world_normal));
    bent = through * straight / max(abs(dot(into, input.world_normal)), 0.1);
    // Bend less towards the edges, as there is no picture beyond them.
    let far = position_world_to_clip(in.world_position.xyz + into * bent);
    let aim = ndc_to_frag_coord(far.xy / far.w) - in.position.xy;
    let room = select(in.position.xy, view.viewport.zw - in.position.xy, aim > vec2<f32>(0.0));
    let fits = room / (room + abs(aim) + 0.001);
    bent *= clamp(fits.x * fits.y, 0.0, 1.0);
    // The picture has nothing to show where something nearer is in the way,
    // so bend less until it does.
    for (var i = 0; i < 4; i++) {
        let clip = position_world_to_clip(in.world_position.xyz + into * bent);
        let pixel = ndc_to_frag_coord(clip.xy / clip.w);
        if prepass_depth(vec4<f32>(pixel, 0.0, 0.0), 0u) <= in.position.z {
            break;
        }
        bent *= select(0.45, 0.0, i == 2);
    }
}
    input.material.thickness = bent;
    // Tinted here because the engine would measure along the bent way.
    let tint = pow(water.tint.rgb, vec3<f32>(through / water.tint.a));
    input.material.base_color = vec4<f32>(tint, 1.0);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(input);
    out.color = main_pass_post_lighting_processing(input, out.color);
    return out;
}
