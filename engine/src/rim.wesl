// Turns flat shapes into outlines: one line around each of them, a little way
// off, so that the blades of a tuft of grass share one. A thin dark edge lets it
// be read on any background.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct Rim {
    // How far off the line is and how wide, in points, and how much the shape
    // itself is tinted.
    look: vec4<f32>,
}

@group(0) @binding(0) var shapes: texture_2d<f32>;
@group(0) @binding(1) var shapes_sampler: sampler;
@group(0) @binding(2) var<uniform> rim: Rim;

const REACH: i32 = 7;

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let last = vec2<i32>(textureDimensions(shapes)) - 1;
    let here = vec2<i32>(in.position.xy);
    let own = textureLoad(shapes, here, 0);
    var near = 100.0;
    var color = own.rgb;
    for (var y = -REACH; y <= REACH; y++) {
        for (var x = -REACH; x <= REACH; x++) {
            // Where two meet, one of them has the line.
            let other = textureLoad(shapes, clamp(here + vec2<i32>(x, y), vec2<i32>(0), last), 0);
            let far = length(vec2<f32>(f32(x), f32(y)));
            if other.a > own.a + 0.006 && far < near {
                near = far;
                color = other.rgb;
            }
        }
    }
    let off = rim.look.x;
    let end = off + rim.look.y;
    let line = clamp(near - off + 0.5, 0.0, 1.0) * clamp(end + 0.5 - near, 0.0, 1.0);
    let edge = clamp(near - off + 1.7, 0.0, 1.0) * clamp(end + 1.7 - near, 0.0, 1.0) * 0.5;
    let tint = select(0.0, rim.look.z, own.a > 0.0);
    if line + edge > 0.0 {
        let whole = line + edge * (1.0 - line);
        return vec4<f32>(color * line / whole, whole);
    }
    return vec4<f32>(own.rgb, tint);
}
