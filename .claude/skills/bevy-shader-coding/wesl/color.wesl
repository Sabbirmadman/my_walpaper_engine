
//! color: linear/sRGB conversions, procedural palettes, HSV, AgX/ACES tonemapping, and TPDF dither.
//! Note: Bevy's StandardMaterial and Camera HDR pipeline already operate in linear space and apply
//! AgX/ACES/TonyMcMapface tonemapping + sRGB encoding. Do NOT double-tonemap inside a Bevy Material
//! unless you are writing a standalone un-tonemapped output pass.

import super::common::{TAU};
import super::hash::{hash22};
/// Approximate sRGB to linear conversion for hand-picked hex/CSS colors.
/// @use decoding palette constants before lighting math
fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.2));
}

/// Approximate linear to sRGB conversion (only needed for standalone passes outside Bevy's sRGB surface).
/// @use final output encoding in standalone passes
fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));
}

/// Rec.709 relative luminance of a linear RGB color.
/// @use exposure, bloom thresholds, desaturation, contrast masks
fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

/// Inigo Quilez cosine color palette: a + b * cos(TAU * (c * t + d)).
/// @use procedural gradients, iridescent sheen, stylized terrain/sky ramps
fn iq_palette(t: f32, a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, d: vec3<f32>) -> vec3<f32> {
    return a + b * cos(TAU * (c * t + d));
}

/// Convert HSV (h in [0, 1], s in [0, 1], v in [0, 1]) to RGB.
/// @use debug ID coloring, procedural color variation
fn hsv_to_rgb(hsv: vec3<f32>) -> vec3<f32> {
    let k = vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0);
    let p = abs(fract(vec3<f32>(hsv.x) + k) * 6.0 - vec3<f32>(3.0));
    return hsv.z * mix(vec3<f32>(1.0), clamp(p - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0)), hsv.y);
}

/// Approximate ACES filmic tonemapper (Narkowicz 2015 fit). Input: linear HDR; Output: linear [0, 1].
/// @use standalone tonemapping when Bevy camera tonemapping is disabled
fn tonemap_aces(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

/// Minimal AgX-style sigmoid tonemapper with natural highlight desaturation.
/// @use standalone HDR passes requiring smooth bright highlights without hue skew
fn tonemap_agx(col_in: vec3<f32>) -> vec3<f32> {
    let m = mat3x3<f32>(
        vec3<f32>(0.84247906, 0.04232824, 0.04237565),
        vec3<f32>(0.07843360, 0.87846864, 0.07843360),
        vec3<f32>(0.07922375, 0.07916613, 0.87914297),
    );
    let inv_m = mat3x3<f32>(
        vec3<f32>( 1.19687900, -0.05289685, -0.05297163),
        vec3<f32>(-0.09802088,  1.15190313, -0.09804345),
        vec3<f32>(-0.09902974, -0.09896118,  1.15107367),
    );
    var v = max(m * max(col_in, vec3<f32>(0.0)), vec3<f32>(1e-10));
    v = clamp((log2(v) + 12.47393) / 16.5, vec3<f32>(0.0), vec3<f32>(1.0));
    let v2 = v * v;
    let v4 = v2 * v2;
    let curved = 15.5 * v4 * v2 - 40.14 * v4 * v + 31.96 * v4 - 6.868 * v2 * v + 0.4298 * v2 + 0.1191 * v - 0.00232;
    return clamp(inv_m * curved, vec3<f32>(0.0), vec3<f32>(1.0));
}

/// Triangular-PDF dither (+-1 LSB for 8-bit targets) to eliminate banding in skies and dark fog.
/// @use final output debanding
fn dither_tpdf(frag_xy: vec2<f32>, frame: u32) -> vec3<f32> {
    let r = hash22(floor(frag_xy) + vec2<f32>(7919.0 * f32(frame % 1024u)));
    return vec3<f32>((r.x + r.y - 1.0) / 255.0);
}
