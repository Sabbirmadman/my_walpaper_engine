// Flat lines, panels and letters over the picture. Their corners already say
// where in the picture they are.

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var letters: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var smooth_sampler: sampler;

struct Corner {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
}

struct Point {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
}

@vertex
fn vertex(corner: Corner) -> Point {
    return Point(vec4<f32>(corner.position.xy, 0.5, 1.0), corner.uv, corner.color);
}

@fragment
fn fragment(in: Point) -> @location(0) vec4<f32> {
    return vec4<f32>(in.color.rgb, in.color.a * textureSample(letters, smooth_sampler, in.uv).r);
}
