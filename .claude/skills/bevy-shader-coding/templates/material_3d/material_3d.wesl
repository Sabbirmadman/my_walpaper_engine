import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_view_bindings::{globals, view};

import super::bevy_shader_coding::noise::{fbm3d};
import super::bevy_shader_coding::lighting::{shade_pbr, hemisphere_light, rim_light};
import super::bevy_shader_coding::debug::{debug_normal};

struct Procedural3dParams {
    base_color: vec4<f32>,
    rim_color: vec4<f32>,
    noise_scale: f32,
    roughness: f32,
    metallic: f32,
    debug_mode: u32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> params: Procedural3dParams;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let n = normalize(in.world_normal);
    if (params.debug_mode == 2u) {
        return vec4<f32>(debug_normal(n), 1.0);
    }

    let v = normalize(view.world_position - in.world_position.xyz);
    let sun_dir = normalize(vec3<f32>(0.6, 0.8, 0.4));

    // World-space animated procedural variation
    let sample_pos = in.world_position.xyz * params.noise_scale + vec3<f32>(0.0, globals.time * 0.15, 0.0);
    let n_val = fbm3d(sample_pos, 4, 2.0, 0.5) * 0.5 + 0.5;
    let albedo = mix(params.base_color.rgb * 0.5, params.base_color.rgb * 1.3, n_val);
    let rough = clamp(params.roughness + (0.5 - n_val) * 0.25, 0.05, 0.98);

    // Direct PBR + hemisphere ambient + rim accent (linear HDR; Bevy tonemaps later)
    let direct = shade_pbr(n, v, sun_dir, albedo, rough, params.metallic, vec3<f32>(2.8, 2.6, 2.3));
    let ambient = hemisphere_light(n, vec3<f32>(0.18, 0.26, 0.40), vec3<f32>(0.08, 0.07, 0.06)) * albedo;
    let rim = params.rim_color.rgb * rim_light(n, v, 3.0) * 0.6;

    return vec4<f32>(direct + ambient + rim, 1.0);
}
