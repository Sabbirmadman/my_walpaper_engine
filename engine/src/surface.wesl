// Solid surfaces: scanned or computed colour and relief, moss or snow on the
// upper sides, and wet, rippling light below the water.

import bevy_pbr::render::{
    mesh_functions::get_tag,
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{globals, lights, view},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
};

@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

struct Surface {
    // The colour it varies towards, and how much.
    vary: vec4<f32>,
    // Pattern frequency along each axis, and bump strength.
    pattern: vec4<f32>,
    // Colour and amount of the cover.
    cover: vec4<f32>,
    // Water: middle and top of it, and 1 if there is any. Then half its size,
    // with the height of its ground instead of its depth, and up to where
    // nothing grows.
    water_top: vec4<f32>,
    water_half: vec4<f32>,
    // Scanned surface: 1 / its size, whether there is one, and whether it
    // follows the shape's own grain, as bark does.
    scan: vec4<f32>,
    cover_scan: vec4<f32>,
    // Colour and amount of what shows on steep ground, and its scan.
    steep: vec4<f32>,
    steep_scan: vec4<f32>,
    // Whether it is skin (the second), whose tag says how wet it is, and whether
    // it can be seen through (the third).
    state: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> surface: Surface;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var scan_color: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var scan_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var scan_normal: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var scan_rough: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var cover_color: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var cover_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var cover_normal: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var steep_color: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(109) var steep_normal: texture_2d<f32>;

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

// A picture laid on from the front, the side and above, blended by which way
// the surface faces. It needs no unwrapping and never stretches.
fn laid_on(picture: texture_2d<f32>, how: sampler, at: vec3<f32>, part: vec3<f32>, dx: vec3<f32>, dy: vec3<f32>) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    if part.x > 0.01 {
        sum += part.x * textureSampleGrad(picture, how, at.zy, dx.zy, dy.zy).rgb;
    }
    if part.y > 0.01 {
        sum += part.y * textureSampleGrad(picture, how, at.xz, dx.xz, dy.xz).rgb;
    }
    if part.z > 0.01 {
        sum += part.z * textureSampleGrad(picture, how, at.xy, dx.xy, dy.xy).rgb;
    }
    return sum;
}

// The same for a picture of slopes. Returns how far to lean the normal.
fn laid_on_slope(picture: texture_2d<f32>, how: sampler, at: vec3<f32>, part: vec3<f32>, dx: vec3<f32>, dy: vec3<f32>) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    if part.x > 0.01 {
        let slope = textureSampleGrad(picture, how, at.zy, dx.zy, dy.zy).xy * 2.0 - 1.0;
        sum += part.x * vec3<f32>(0.0, -slope.y, slope.x);
    }
    if part.y > 0.01 {
        let slope = textureSampleGrad(picture, how, at.xz, dx.xz, dy.xz).xy * 2.0 - 1.0;
        sum += part.y * vec3<f32>(slope.x, 0.0, -slope.y);
    }
    if part.z > 0.01 {
        let slope = textureSampleGrad(picture, how, at.xy, dx.xy, dy.xy).xy * 2.0 - 1.0;
        sum += part.z * vec3<f32>(slope.x, -slope.y, 0.0);
    }
    return sum;
}

// The moving net of light that waves focus onto the bottom.
fn focused_light(at: vec2<f32>, time: f32) -> f32 {
    let p = at * 2.6 - 40.0;
    var i = p;
    var sum = 1.0;
    for (var n = 1; n <= 4; n++) {
        let t = time * (1.0 - 3.2 / f32(n + 1));
        i = p + vec2<f32>(cos(t - i.x) + sin(t + i.y), sin(t - i.y) + cos(t + i.x));
        sum += 1.0 / length(vec2<f32>(p.x / (sin(i.x + t) * 200.0), p.y / (cos(i.y + t) * 200.0)));
    }
    return clamp(pow(abs(1.17 - pow(sum / 4.0, 1.4)), 8.0), 0.0, 3.0);
}

// Bumps still catch the sun where the surface itself is turning away from it,
// and there its shadow would cut them off in a sharp line. So they lean towards
// the sun only as far as the surface faces it, and its light ends softly.
fn soften_edge(leaning: vec3<f32>, facing: vec3<f32>) -> vec3<f32> {
    var normal = leaning;
    for (var i = 0u; i < lights.n_directional_lights; i++) {
        let sun = lights.directional_lights[i].direction_to_light;
        let faced = max(dot(facing, sun), 0.0);
        let most = faced * (1.0 + 3.0 * faced);
        normal = normalize(normal - sun * max(dot(normal, sun) - most, 0.0));
    }
    return normal;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    // While a simpler version takes over, each is drawn in part of the points.
@if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);

    var input = pbr_input_from_standard_material(in, is_front);
    // Around a cut-out leaf there is nothing.
    input.material.base_color = alpha_discard(
        input.material.flags,
        input.material.alpha_cutoff,
        input.material.base_color,
    );
    let at = in.world_position.xyz;
    let dx = dpdx(at);
    let dy = dpdy(at);
    // The full picture is put together from smaller ones, so it can show finer
    // scans than each of them.
    let finer = exp2(view.mip_bias + 1.0);
    let fine_x = dx * finer;
    let fine_y = dy * finer;
    let facing = input.N;
    if surface.state.z > 0.5 {
        // Bevy has the slope of whatever is behind see-through things.
        input.N = normalize(input.world_normal);
    }
    var color = input.material.base_color.rgb;
    var part = pow(abs(input.world_normal), vec3<f32>(5.0));
    part /= part.x + part.y + part.z;

    if surface.scan.y > 0.5 {
        let size = surface.scan.x;
        var shades: vec3<f32>;
        if surface.scan.z > 0.5 {
@if(VERTEX_UVS_A) {
            color *= textureSampleBias(scan_color, scan_sampler, in.uv, view.mip_bias + 1.0).rgb;
            shades = textureSampleBias(scan_rough, scan_sampler, in.uv, view.mip_bias + 1.0).rgb;
            let slope = textureSampleBias(scan_normal, scan_sampler, in.uv, view.mip_bias + 1.0).xy * 2.0 - 1.0;
            let ux = dpdx(in.uv);
            let uy = dpdy(in.uv);
            let across = cross(dy, facing) * ux.x + cross(facing, dx) * uy.x;
            let along = cross(dy, facing) * ux.y + cross(facing, dx) * uy.y;
            let even = inverseSqrt(max(max(dot(across, across), dot(along, along)), 1e-12));
            input.N = normalize(facing + 1.2 * (across * even * slope.x - along * even * slope.y));
}
        } else {
            let on = at * size;
            color *= laid_on(scan_color, scan_sampler, on, part, fine_x * size, fine_y * size);
            shades = laid_on(scan_rough, scan_sampler, on, part, fine_x * size, fine_y * size);
            input.N = normalize(facing + laid_on_slope(scan_normal, scan_sampler, on, part, fine_x * size, fine_y * size));
        }
        input.diffuse_occlusion *= shades.r;
        input.material.perceptual_roughness = clamp(shades.g, 0.08, 1.0);
        // Broad light and dark areas hide that the picture repeats.
        color *= 1.0 + 0.28 * noise(at * 0.9).x;
    }

    if surface.vary.a + surface.pattern.w > 0.0 {
        let pattern = layered(at * surface.pattern.xyz, 5);
        let varied = smoothstep(-0.45, 0.45, pattern.x) * surface.vary.a;
        color = mix(color, surface.vary.rgb, varied);
        // Crevices collect less light.
        color *= 1.0 + pattern.x * min(surface.pattern.w, 1.0) * 0.7;
        let slope = pattern.yzw * surface.pattern.xyz;
        let across = slope - dot(slope, input.N) * input.N;
        let steep = across / max(length(surface.pattern.xyz), 0.001);
        input.N = normalize(input.N - steep * surface.pattern.w);
    }

    let offset = abs(at.xz - surface.water_top.xz) - surface.water_half.xz;
    let below = surface.water_top.y - at.y;
    // What the tank stands on is below the water too, but not in it.
    let above_floor = step(surface.water_half.y - 0.05, at.y);
    let within = step(max(offset.x, offset.y), 0.05) * above_floor;
    let inside = surface.water_top.w * within;

    // Not where the ground is cut off by the glass, only on real slopes.
    if surface.steep.a > 0.0 && max(offset.x, offset.y) < -0.03 {
        let uneven = noise(at * 2.3).x * 0.22 + noise(at * 9.0).x * 0.12;
        var bare = smoothstep(surface.steep.a + 0.12, surface.steep.a - 0.06, input.world_normal.y + uneven);
@if(VERTEX_UVS_A) {
        // Running water has washed the soil away.
        bare = max(bare, surface.scan.w * in.uv.y);
}
        if bare > 0.0 {
            var stone = surface.steep.rgb;
            var leaning = noise(at * vec3<f32>(3.0, 9.0, 3.0)).yzw * vec3<f32>(0.25, 0.5, 0.25);
            if surface.steep_scan.y > 0.5 {
                let size = surface.steep_scan.x;
                stone *= laid_on(steep_color, scan_sampler, at * size, part, fine_x * size, fine_y * size);
                leaning += laid_on_slope(steep_normal, scan_sampler, at * size, part, fine_x * size, fine_y * size) * 1.4;
            }
            // Layers of rock, darker in the joints.
            stone *= 0.75 + 0.5 * smoothstep(-0.5, 0.4, noise(at * vec3<f32>(1.4, 6.0, 1.4)).x);
            color = mix(color, stone, bare);
            input.N = normalize(mix(input.N, normalize(facing + leaning), bare));
            input.material.perceptual_roughness = mix(input.material.perceptual_roughness, 0.6, bare);
        }
    }

    if surface.cover.a > 0.0 {
        let uneven = noise(at * 1.7).x * 0.35 + noise(at * 5.1).x * 0.3 + noise(at * 14.0).x * 0.2;
        let settled = in.world_normal.y + uneven * 0.6;
        let least = 1.3 - surface.cover.a * 1.5;
        // Nothing settles or grows under water.
        var covered = smoothstep(least, least + 0.16, settled) * (1.0 - within * smoothstep(-0.05, 0.12, surface.water_half.w - at.y));
@if(VERTEX_UVS_A) {
        // The ground knows how deep each point lies, and nothing grows in tunnels.
        covered *= 1.0 - surface.scan.w * max(smoothstep(0.015, 0.05, in.uv.x), in.uv.y);
}
        if covered > 0.0 {
            var growth = surface.cover.rgb;
            var leaning = vec3<f32>(0.0);
            if surface.cover_scan.y > 0.5 {
                let size = surface.cover_scan.x;
                growth *= laid_on(cover_color, cover_sampler, at * size, part, fine_x * size, fine_y * size);
                leaning = laid_on_slope(cover_normal, cover_sampler, at * size, part, fine_x * size, fine_y * size);
                growth *= 1.0 + 0.35 * noise(at * 1.3 + 7.0).x;
            } else {
                growth *= 0.75 + 0.45 * noise(at * 42.0).x;
                let soft = noise(at * 30.0).yzw * 0.28;
                leaning = dot(soft, facing) * facing - soft;
            }
            color = mix(color, growth, covered);
            input.material.perceptual_roughness = mix(input.material.perceptual_roughness, 0.95, covered);
            input.N = normalize(mix(input.N, normalize(facing + leaning), covered));
        }
    }

    // Wet up to a little above the water line, where it soaks in.
    var soaked = inside * smoothstep(-0.12, 0.0, below + noise(at * 5.0).x * 0.04) * (1.0 - surface.state.y);
@if(VERTEX_UVS_A) {
    soaked = max(soaked, surface.scan.w * in.uv.y);
}
    color *= mix(1.0, 0.55, soaked);
    input.material.perceptual_roughness = mix(input.material.perceptual_roughness, 0.25, soaked * step(below, 0.02));

    // Water on skin fills its fine relief, which makes it dark and glossy.
    let wet = bitcast<f32>(get_tag(in.instance_index)) * surface.state.y;
    color *= mix(1.0, 0.8, wet);
    input.material.perceptual_roughness = mix(input.material.perceptual_roughness, 0.14, wet);
    input.N = normalize(mix(input.N, normalize(input.world_normal), wet * 0.45));

    input.material.base_color = vec4<f32>(max(color, vec3<f32>(0.0)), input.material.base_color.a);
    input.N = soften_edge(input.N, normalize(input.world_normal));
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(input);
    if inside * below > 0.0 {
        let focus = smoothstep(0.02, 0.3, below) * max(input.world_normal.y, 0.0);
        let light = focused_light(at.xz + at.y * 0.3, globals.time * 0.7);
        out.color = vec4<f32>(out.color.rgb * (1.0 + focus * (light * 1.5 - 0.15)), out.color.a);
    }
    out.color = main_pass_post_lighting_processing(input, out.color);
    return out;
}
