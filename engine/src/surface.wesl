// Natural solid surfaces: uneven colour and texture, moss or snow on the upper
// sides, and wet, rippling light below the water.

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::globals,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct Surface {
    // The colour it varies towards, and how much.
    vary: vec4<f32>,
    // Pattern frequency along each axis, and bump strength.
    pattern: vec4<f32>,
    // Colour and amount of the cover.
    cover: vec4<f32>,
    // Water: middle and top of it, then half its width and depth.
    // The last number is 1 if there is any.
    water_top: vec4<f32>,
    water_half: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> surface: Surface;

fn hash(cell: vec3<i32>) -> f32 {
    let p = vec3<u32>(cell) * vec3<u32>(1597334677u, 3812015801u, 2798796415u);
    var n = (p.x ^ p.y ^ p.z) * 747796405u + 2891336453u;
    n = ((n >> ((n >> 28u) + 4u)) ^ n) * 277803737u;
    return f32((n >> 22u) ^ n) / 4294967295.0;
}

// Smooth noise from -1 to 1, with its slope in yzw.
fn noise(at: vec3<f32>) -> vec4<f32> {
    let cell = vec3<i32>(floor(at));
    let w = fract(at);
    let u = w * w * w * (w * (w * 6.0 - 15.0) + 10.0);
    let slope = 30.0 * w * w * (w * (w - 2.0) + 1.0);
    let a = hash(cell);
    let b = hash(cell + vec3<i32>(1, 0, 0));
    let c = hash(cell + vec3<i32>(0, 1, 0));
    let d = hash(cell + vec3<i32>(1, 1, 0));
    let e = hash(cell + vec3<i32>(0, 0, 1));
    let f = hash(cell + vec3<i32>(1, 0, 1));
    let g = hash(cell + vec3<i32>(0, 1, 1));
    let h = hash(cell + vec3<i32>(1, 1, 1));
    let k1 = b - a;
    let k2 = c - a;
    let k3 = e - a;
    let k4 = a - b - c + d;
    let k5 = a - c - e + g;
    let k6 = a - b - e + f;
    let k7 = b + c - d + e - f - g + h - a;
    let value = a + k1 * u.x + k2 * u.y + k3 * u.z + k4 * u.x * u.y + k5 * u.y * u.z + k6 * u.z * u.x
        + k7 * u.x * u.y * u.z;
    let gradient = slope * vec3<f32>(
        k1 + k4 * u.y + k6 * u.z + k7 * u.y * u.z,
        k2 + k5 * u.z + k4 * u.x + k7 * u.z * u.x,
        k3 + k6 * u.x + k5 * u.y + k7 * u.x * u.y,
    );
    return vec4<f32>(value * 2.0 - 1.0, gradient * 2.0);
}

fn layered(at: vec3<f32>, octaves: i32) -> vec4<f32> {
    var total = vec4<f32>(0.0);
    var strength = 0.5;
    var scale = 1.0;
    for (var i = 0; i < octaves; i++) {
        let one = noise(at * scale + f32(i) * 17.3);
        total += vec4<f32>(one.x * strength, one.yzw * strength * scale);
        strength *= 0.5;
        scale *= 2.03;
    }
    return total;
}

// The moving net of light that waves focus onto the bottom.
fn rippling_light(at: vec2<f32>, time: f32) -> f32 {
    var bright = 1.0;
    for (var i = 0; i < 2; i++) {
        let drift = vec3<f32>(at * (1.5 + f32(i) * 0.7) + f32(i) * 5.0, time * 0.45 + f32(i) * 9.0);
        bright = min(bright, abs(noise(drift).x));
    }
    return pow(1.0 - bright, 7.0);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var input = pbr_input_from_standard_material(in, is_front);
    let at = in.world_position.xyz;
    var color = input.material.base_color.rgb;

    let pattern = layered(at * surface.pattern.xyz, 5);
    let varied = smoothstep(-0.45, 0.45, pattern.x) * surface.vary.a;
    color = mix(color, surface.vary.rgb, varied);
    // Crevices collect less light.
    color *= 1.0 + pattern.x * min(surface.pattern.w, 1.0) * 0.7;
    let slope = pattern.yzw * surface.pattern.xyz;
    let across = slope - dot(slope, input.N) * input.N;
    let steep = across / max(length(surface.pattern.xyz), 0.001);
    input.N = normalize(input.N - steep * surface.pattern.w);

    let offset = abs(at.xz - surface.water_top.xz) - surface.water_half.xz;
    let inside = surface.water_top.w * step(max(offset.x, offset.y), 0.05);
    let below = surface.water_top.y - at.y;

    if surface.cover.a > 0.0 {
        let uneven = noise(at * 3.1).x * 0.5 + noise(at * 11.0).x * 0.3;
        let settled = in.world_normal.y + uneven * 0.6;
        let least = 1.3 - surface.cover.a * 1.5;
        // Nothing settles or grows under water.
        let covered = smoothstep(least, least + 0.25, settled) * (1.0 - inside * smoothstep(-0.05, 0.12, below));
        let fuzz = 0.75 + 0.45 * noise(at * 42.0).x;
        color = mix(color, surface.cover.rgb * fuzz, covered);
        input.material.perceptual_roughness = mix(input.material.perceptual_roughness, 1.0, covered);
        let soft = noise(at * 30.0).yzw * 0.28;
        input.N = normalize(input.N - (soft - dot(soft, input.N) * input.N) * covered);
    }

    // Wet up to a little above the water line, where it soaks in.
    let wet = inside * smoothstep(-0.12, 0.0, below + noise(at * 5.0).x * 0.04);
    color *= mix(1.0, 0.62, wet);
    input.material.perceptual_roughness = mix(input.material.perceptual_roughness, 0.35, wet * step(below, 0.02));

    input.material.base_color = vec4<f32>(max(color, vec3<f32>(0.0)), 1.0);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(input);
    if inside * below > 0.0 {
        let focus = smoothstep(0.0, 0.35, below) * max(input.N.y, 0.0);
        let light = rippling_light(at.xz + at.y * 0.3, globals.time);
        out.color = vec4<f32>(out.color.rgb * (1.0 + focus * (light * 2.6 - 0.35)), out.color.a);
    }
    out.color = main_pass_post_lighting_processing(input, out.color);
    return out;
}
