// One flat colour for a whole thing, from which rim.wesl makes its outline.

import bevy_pbr::render::forward_io::VertexOutput;

struct Settings {
    // The colour of the outline, and a number for the thing itself.
    color: vec4<f32>,
    // Below this the picture on a leaf isn't drawn.
    cut: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> settings: Settings;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var picture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var picture_sampler: sampler;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    @if(VERTEX_UVS_A) {
        if settings.cut.x > 0.0 && textureSampleLevel(picture, picture_sampler, in.uv, 0.0).a < settings.cut.x {
            discard;
        }
    }
    return settings.color;
}
