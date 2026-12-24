// Fullscreen procedural raymarching canvas using Bevy 0.20's FullscreenMaterial.
// FullscreenMaterial binds, at @group(0): 0 = previous pass texture, 1 = sampler,
// 2 = the FullscreenMaterial component uniform (dynamic offset). It does not bind
// Bevy's view globals, so time and viewport size are passed in the uniform.
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import super::bevy_shader_coding::common::{rot2};
import super::bevy_shader_coding::camera::{uv_bevy_y_up, make_camera, camera_ray};
import super::bevy_shader_coding::sdf3d::{sd_sphere, sd_torus, sd_plane};
import super::bevy_shader_coding::operators::{op_smooth_union, op_min_mat};
import super::bevy_shader_coding::raymarch::{raymarch, calc_normal, soft_shadow, calc_ao};
import super::bevy_shader_coding::lighting::{shade_pbr, hemisphere_light};
import super::bevy_shader_coding::atmosphere::{sky_gradient, exp_fog};
import super::bevy_shader_coding::debug::{debug_normal, debug_id, debug_steps};
struct RaymarchSettings {
    resolution: vec2<f32>,
    time: f32,
    focal: f32,
    debug_mode: u32,
    // Keeps the uniform struct size a multiple of 16 bytes.
    _padding: vec3<f32>,
}

@group(0) @binding(2)
var<uniform> settings: RaymarchSettings;

/// Scene SDF contract required by bevy_shader_coding::raymarch.
/// Returns vec2(signed_distance, material_id).
fn scene_map(p: vec3<f32>) -> vec2<f32> {
    let t = settings.time;
    let d_ground = sd_plane(p, vec3<f32>(0.0, 1.0, 0.0), 0.0);

    var q = p - vec3<f32>(0.0, 1.0, 0.0);
    let qxz = rot2(t * 0.5) * q.xz;
    q = vec3<f32>(qxz.x, q.y, qxz.y);
    let d_torus = sd_torus(q, vec2<f32>(0.75, 0.22));
    let d_orb = sd_sphere(p - vec3<f32>(0.0, 1.0 + 0.25 * sin(t * 1.5), 0.0), 0.35);
    let d_hero = op_smooth_union(d_torus, d_orb, 0.2);

    return op_min_mat(vec2<f32>(d_ground, 1.0), vec2<f32>(d_hero, 2.0));
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let uv = uv_bevy_y_up(in.uv, settings.resolution);
    let t = settings.time;

    let eye = vec3<f32>(sin(t * 0.25) * 4.0, 1.8, cos(t * 0.25) * 4.0);
    let cam = make_camera(eye, vec3<f32>(0.0, 0.8, 0.0), 0.0);
    let rd = camera_ray(cam, uv, settings.focal);

    let sun_dir = normalize(vec3<f32>(0.6, 0.55, 0.45));
    let zenith = vec3<f32>(0.09, 0.22, 0.52);
    let horizon = vec3<f32>(0.55, 0.68, 0.82);
    let sun_col = vec3<f32>(3.2, 2.7, 2.1);

    let hit = raymarch(eye, rd, 0.01, 60.0, 96, 1.0);
    if (settings.debug_mode == 4u) {
        return vec4<f32>(debug_steps(hit.steps, 96), 1.0);
    }

    var col = sky_gradient(rd, sun_dir, zenith, horizon, sun_col);
    if (hit.hit) {
        let p = eye + rd * hit.t;
        let n = calc_normal(p, 0.001 * hit.t);

        if (settings.debug_mode == 2u) {
            return vec4<f32>(debug_normal(n), 1.0);
        }
        if (settings.debug_mode == 3u) {
            return vec4<f32>(debug_id(hit.mat_id), 1.0);
        }

        let is_hero = hit.mat_id > 1.5;
        let albedo = select(vec3<f32>(0.22, 0.24, 0.26), vec3<f32>(0.82, 0.35, 0.14), is_hero);
        let rough = select(0.75, 0.25, is_hero);
        let metal = select(0.0, 0.35, is_hero);

        let sh = soft_shadow(p + n * 0.005, sun_dir, 0.02, 16.0, 16.0);
        let ao = calc_ao(p, n);
        let direct = shade_pbr(n, -rd, sun_dir, albedo, rough, metal, sun_col) * sh;
        let ambient = hemisphere_light(n, zenith * 0.8, vec3<f32>(0.08, 0.07, 0.06)) * albedo * ao;

        col = direct + ambient;
        col = exp_fog(col, hit.t, 0.03, rd, sun_dir, horizon, sun_col);
    }

    // Output linear HDR; Bevy's camera pipeline handles tonemapping and sRGB encoding.
    return vec4<f32>(col, 1.0);
}
