// Clear water: moving waves on top, a tint that deepens with the distance light
// really travels through it, and reflections of what stands around it.

import bevy_pbr::{
    prepass::utils::prepass_depth,
    render::{
        forward_io::{VertexOutput, FragmentOutput},
        mesh_view_bindings::{globals, view, view_transmission_sampler, view_transmission_texture},
        pbr_fragment::pbr_input_from_standard_material,
        pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
        view_transformations::{depth_ndc_to_view_z, ndc_to_frag_coord, position_world_to_clip, position_world_to_ndc, position_world_to_view},
    },
};

struct Water {
    // Wave strength, the longest way through the water, its usual height, and
    // the height of the bottom of the tank.
    settings: vec4<f32>,
    // Colour of light after travelling the distance in the last number.
    tint: vec4<f32>,
    // The walls around it: lowest x and z, then highest.
    bounds: vec4<f32>,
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

// The same waves carried along by the current. Two copies take turns, so that
// neither is stretched for long.
fn carried_waves(at: vec2<f32>, flow: vec2<f32>, time: f32) -> vec2<f32> {
    let speed = length(flow);
    if speed < 0.03 {
        return waves(at, time);
    }
    let first = fract(time * 0.8);
    let second = fract(time * 0.8 + 0.5);
    let one = waves(at - flow * first * 1.25, time);
    let two = waves(at - flow * second * 1.25 + 3.7, time);
    return mix(one, two, abs(1.0 - 2.0 * first)) * (1.0 + min(speed, 2.0) * 1.6);
}

// The same number for the same cell, exactly, from whichever side it is asked.
fn speck(cell: vec2<f32>) -> f32 {
    let c = bitcast<vec2<u32>>(vec2<i32>(cell));
    var h = (c.x * 0x9E3779B1u) ^ (c.y * 0x85EBCA77u);
    h = (h ^ (h >> 15u)) * 0x2C1B3C6Du;
    h = (h ^ (h >> 12u)) * 0x297A2D39u;
    return f32((h ^ (h >> 15u)) >> 8u) / 16777216.0;
}

// Bubbles where water runs fast.
fn foam_pattern(at: vec2<f32>) -> f32 {
    var total = 0.0;
    var strength = 0.55;
    var p = at * 14.0;
    for (var i = 0; i < 4; i++) {
        let cell = floor(p);
        let f = fract(p);
        let u = f * f * (3.0 - 2.0 * f);
        let low = mix(speck(cell), speck(cell + vec2<f32>(1.0, 0.0)), u.x);
        let high = mix(speck(cell + vec2<f32>(0.0, 1.0)), speck(cell + vec2<f32>(1.0, 1.0)), u.x);
        total += mix(low, high, u.y) * strength;
        strength *= 0.5;
        p = p * 2.1 + 5.3;
    }
    return total;
}

// Follows a reflected ray through the picture until it meets something. Returns
// that colour, and how sure it is.
fn mirrored(start: vec3<f32>, direction: vec3<f32>, grain: f32) -> vec4<f32> {
@if(DEPTH_PREPASS) {
    var reach = 0.03 + grain * 0.05;
    var before = 0.0;
    for (var i = 0; i < 26; i++) {
        let ndc = position_world_to_ndc(start + direction * reach);
        if max(abs(ndc.x), abs(ndc.y)) > 1.0 || ndc.z <= 0.0 {
            break;
        }
        let pixel = ndc_to_frag_coord(ndc.xy);
        let found = prepass_depth(vec4<f32>(pixel, 0.0, 0.0), 0u);
        let behind = depth_ndc_to_view_z(found) - depth_ndc_to_view_z(ndc.z);
        if found > 0.0 && behind > 0.0 && behind < 0.3 + (reach - before) {
            // Closes in on the exact place, or it would show in steps.
            var near = before;
            for (var j = 0; j < 5; j++) {
                let middle = (near + reach) / 2.0;
                let there = position_world_to_ndc(start + direction * middle);
                let depth = prepass_depth(vec4<f32>(ndc_to_frag_coord(there.xy), 0.0, 0.0), 0u);
                if depth > there.z {
                    reach = middle;
                } else {
                    near = middle;
                }
            }
            let last = position_world_to_ndc(start + direction * reach);
            let pixel = ndc_to_frag_coord(last.xy);
            // Passing behind an edge is not the same as meeting something.
            let there = depth_ndc_to_view_z(prepass_depth(vec4<f32>(pixel, 0.0, 0.0), 0u));
            if abs(there - depth_ndc_to_view_z(last.z)) > 0.03 + near * 0.05 {
                before = reach;
                reach = max(reach, before) * 1.2 + 0.03;
                continue;
            }
            let edge = 1.0 - smoothstep(0.75, 1.0, max(abs(ndc.x), abs(ndc.y)));
            let uv = pixel / view.viewport.zw;
            return vec4<f32>(textureSampleLevel(view_transmission_texture, view_transmission_sampler, uv, 0.0).rgb, edge);
        }
        before = reach;
        reach = reach * 1.2 + 0.03;
    }
}
    return vec4<f32>(0.0);
}

// How far a ray inside the water goes until it leaves the tank.
fn way_out(start: vec3<f32>, into: vec3<f32>) -> f32 {
    let low = vec3<f32>(water.bounds.x, water.settings.w, water.bounds.y);
    let high = vec3<f32>(water.bounds.z, 1e4, water.bounds.w);
    let safe = select(into, vec3<f32>(1e-5), abs(into) < vec3<f32>(1e-5));
    let walls = max((low - start) / safe, (high - start) / safe);
    return clamp(min(walls.x, min(walls.y, walls.z)), 0.0, water.settings.y);
}

// Follows bent light down to what it meets. Returns how far that is, and
// whether it met anything before leaving the tank.
fn met(start: vec3<f32>, into: vec3<f32>, longest: f32, surface: f32) -> vec2<f32> {
@if(DEPTH_PREPASS) {
    var before = 0.0;
    // Where it came nearest to something, in case the picture never shows the
    // place that it really meets.
    var closest = vec2<f32>(longest, 1e4);
    for (var i = 1; i <= 24; i++) {
        let part = f32(i) / 24.0;
        let step = longest * part * part;
        let ndc = position_world_to_ndc(start + into * step);
        let found = prepass_depth(vec4<f32>(ndc_to_frag_coord(ndc.xy), 0.0, 0.0), 0u);
        // Something in front of the water is not in it.
        if found > ndc.z && found <= surface {
            var near = before;
            var reach = step;
            for (var j = 0; j < 7; j++) {
                let middle = (near + reach) / 2.0;
                let there = position_world_to_ndc(start + into * middle);
                let depth = prepass_depth(vec4<f32>(ndc_to_frag_coord(there.xy), 0.0, 0.0), 0u);
                if depth > there.z && depth <= surface {
                    reach = middle;
                } else {
                    near = middle;
                }
            }
            // Passing behind a fish or a leaf is not the same as meeting it.
            // Taking it for that drew the edge of it over and over.
            let last = position_world_to_ndc(start + into * reach);
            let there = prepass_depth(vec4<f32>(ndc_to_frag_coord(last.xy), 0.0, 0.0), 0u);
            let gap = abs(depth_ndc_to_view_z(there) - depth_ndc_to_view_z(last.z));
            if gap < 0.02 + reach * 0.02 {
                return vec2<f32>(reach, 1.0);
            }
            if gap < closest.y {
                closest = vec2<f32>(reach, gap);
            }
        }
        before = step;
    }
    if closest.y < 1e4 {
        return vec2<f32>(closest.x, 1.0);
    }
}
    return vec2<f32>(longest, 0.0);
}

// What stands behind the water, at this place on the screen. Past the edge of
// the picture it turns back, because nothing is known about what is there.
fn behind_it(place: vec3<f32>) -> vec3<f32> {
    let pixel = ndc_to_frag_coord(position_world_to_ndc(place).xy);
    let uv = 1.0 - abs(1.0 - fract(pixel / view.viewport.zw / 2.0 + 1.0) * 2.0);
    return textureSampleLevel(view_transmission_texture, view_transmission_sampler, uv, 0.0).rgb;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var input = pbr_input_from_standard_material(in, is_front);
    input.N = normalize(input.world_normal);
    // The sides stand exactly upright. Everything else is surface, even a fall.
    let top = in.world_normal.y > 0.02;
@if(VERTEX_UVS_B) {
    // Dry columns only close the shape under the shore.
    if top && in.uv_b.y < 0.99 {
        discard;
    }
}
    var slope = vec2<f32>(0.0);
    var flow = vec2<f32>(0.0);
    var leaning = vec2<f32>(0.0);
    if top {
@if(VERTEX_UVS_A) {
        flow = in.uv;
}
        // What the water really does, and small ripples on top of it.
        leaning = -input.N.xz / max(input.N.y, 0.15);
        slope = carried_waves(in.world_position.xz, flow, globals.time) * water.settings.x;
        slope += leaning;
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
    if top {
        // It lies calmer over the shallows, and climbs a little where it
        // touches something.
        let calm = smoothstep(0.0, 0.25, through);
        let climb = 1.0 - smoothstep(0.0, 0.035, through);
        slope = (slope - leaning) * calm + leaning + vec2<f32>(dpdx(through), dpdy(through)) * climb * 6.0;
        input.N = normalize(vec3<f32>(-slope.x, 1.0, -slope.y));
    }
    let into = refract(-input.V, input.N, 1.0 / input.material.ior);
    let longest = way_out(in.world_position.xyz, into);
    let ends = met(in.world_position.xyz, into, longest, in.position.z);
    bent = ends.x;
    through = ends.x;
}
    let past = behind_it(in.world_position.xyz + refract(-input.V, input.N, 1.0 / input.material.ior) * bent);
    // Tinted here because the engine would measure along the bent way.
    let tint = pow(water.tint.rgb, vec3<f32>(through / water.tint.a));
    input.material.base_color = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    input.material.specular_transmission = 0.0;

    // Tumbling water is full of air. Where it falls, it tears into strands.
    var foam = 0.0;
    if top {
        let falling = smoothstep(0.8, 0.45, normalize(in.world_normal).y);
        var air = 0.0;
@if(VERTEX_UVS_B) {
        air = in.uv_b.x;
}
        if air > 0.02 || falling > 0.0 {
            let time = globals.time;
            let first = fract(time * 0.8);
            let at = in.world_position.xz;
            let one = foam_pattern(at - flow * first * 1.25);
            let two = foam_pattern(at - flow * fract(first + 0.5) * 1.25 + 3.7);
            let bubbles = mix(one, two, abs(1.0 - 2.0 * first));
            foam = smoothstep(0.78, 0.98, bubbles + air * 0.62) * 0.85;
            foam *= 1.0 - falling;
        }
        input.material.base_color = vec4<f32>(vec3<f32>(0.6, 0.66, 0.67) * foam, 1.0);
        input.material.perceptual_roughness = mix(input.material.perceptual_roughness, 0.75, foam);
    }

    var mirror = vec4<f32>(0.0);
    var glance = 0.03 + 0.97 * pow(1.0 - clamp(dot(input.N, input.V), 0.0, 1.0), 4.2);
    if !top {
        // Seen from the side, the surface is a mirror from below: light that
        // meets it at a low angle can't get out, and shows the bottom again.
        let into = refract(-input.V, input.N, 1.0 / input.material.ior);
        let up = water.settings.z - in.world_position.y;
        if into.y > 0.005 && up > 0.0 {
            let far = up / into.y;
            if far < max(through, 0.05) {
                let at = in.world_position.xyz + into * far;
                let ripple = waves(at.xz, globals.time) * water.settings.x * 0.7;
                let face = normalize(vec3<f32>(ripple.x, -1.0, ripple.y));
                let seen = mirrored(at, reflect(into, face), 0.5);
                let caught = select(0.02 + 0.98 * pow(1.0 - into.y, 5.0), 1.0, into.y < 0.66);
                let dim = pow(water.tint.rgb, vec3<f32>(far / water.tint.a));
                mirror = vec4<f32>(mix(water.tint.rgb * 0.06, seen.rgb, seen.a) * dim, 1.0);
                glance = caught;
            }
        }
    }
    if top && input.V.y > 0.0 {
        let grain = fract(52.9829189 * fract(dot(in.position.xy + f32(globals.frame_count % 8u) * 5.588, vec2<f32>(0.06711056, 0.00583715))));
        mirror = mirrored(in.world_position.xyz, reflect(-input.V, input.N), grain);
        // What stands beside the water hides the room behind it.
        input.specular_occlusion *= 1.0 - mirror.a;
    }
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(input);
    // Fine matter in the water catches some light on the way.
    let haze = water.tint.rgb * 0.035 * (1.0 - exp(-through / water.tint.a));
    let gets_out = 1.0 - clamp(glance, 0.0, 1.0);
    out.color = vec4<f32>(out.color.rgb + past * tint * gets_out * (1.0 - foam) + haze + mirror.rgb * mirror.a * glance * (1.0 - foam), out.color.a);
    out.color = main_pass_post_lighting_processing(input, out.color);
    return out;
}
