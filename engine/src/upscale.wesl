// Makes the full picture from several smaller ones, each of them shifted by
// part of a point, so that together they know more than any one does. FSR 2
// and later work the same way. Colours are kept as their square roots, which
// is close to how bright they look.

struct Sizes {
    small: vec2<f32>,
    full: vec2<f32>,
    // How far this picture is shifted, in its own points.
    jitter: vec2<f32>,
    sharpness: f32,
    alone: f32,
}

@group(0) @binding(0) var<uniform> sizes: Sizes;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(0) @binding(2) var picture: texture_2d<f32>;
// The full picture so far, and from how many each point was made.
@group(0) @binding(3) var before: texture_2d<f32>;
@group(0) @binding(4) var motion: texture_2d<f32>;
@group(0) @binding(5) var depth: texture_depth_2d;

// So many pictures are remembered where nothing moves, and where it does. More
// is finer, fewer follows changes faster.
const STILL: f32 = 40.0;
const MOVING: f32 = 10.0;

fn to_shades(rgb: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        dot(rgb, vec3<f32>(0.25, 0.5, 0.25)),
        dot(rgb, vec3<f32>(0.5, 0.0, -0.5)),
        dot(rgb, vec3<f32>(-0.25, 0.5, -0.25)),
    );
}

fn to_rgb(shades: vec3<f32>) -> vec3<f32> {
    let rest = shades.x - shades.z;
    return vec3<f32>(rest + shades.y, shades.x + shades.z, rest - shades.y);
}

// Catmull-Rom without its corners, which keeps the picture sharp when it moves.
fn remembered(uv: vec2<f32>) -> vec4<f32> {
    let at = uv * sizes.full;
    let middle = floor(at - 0.5) + 0.5;
    let f = at - middle;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let p0 = (middle - 1.0) / sizes.full;
    let p12 = (middle + w2 / w12) / sizes.full;
    let p3 = (middle + 2.0) / sizes.full;
    let all = textureSampleLevel(before, smooth_sampler, vec2<f32>(p12.x, p0.y), 0.0) * w12.x * w0.y
        + textureSampleLevel(before, smooth_sampler, vec2<f32>(p0.x, p12.y), 0.0) * w0.x * w12.y
        + textureSampleLevel(before, smooth_sampler, p12, 0.0) * w12.x * w12.y
        + textureSampleLevel(before, smooth_sampler, vec2<f32>(p3.x, p12.y), 0.0) * w3.x * w12.y
        + textureSampleLevel(before, smooth_sampler, vec2<f32>(p12.x, p3.y), 0.0) * w12.x * w3.y;
    let weight = w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y;
    return max(all / weight, vec4<f32>(0.0));
}

@fragment
fn grow(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    // Where this place is in the small, shifted picture.
    let at = uv * sizes.small - sizes.jitter;
    let last = vec2<i32>(sizes.small) - 1;
    let here = clamp(vec2<i32>(floor(at)), vec2<i32>(0), last);
    let ratio = sizes.full.y / sizes.small.y;
    if sizes.alone > 0.0 {
        let only = clamp(textureLoad(picture, here, 0).rgb, vec3<f32>(0.0), vec3<f32>(1.0));
        return vec4<f32>(sqrt(only), 7.0);
    }

    var shades: array<vec3<f32>, 9>;
    var away: array<f32, 9>;
    var nearest = 0.0;
    var nearest_at = here;
    var mean = vec3<f32>(0.0);
    var square = vec3<f32>(0.0);
    var all_weights = 0.0;
    for (var i = 0; i < 9; i++) {
        let point = clamp(here + vec2<i32>(i % 3 - 1, i / 3 - 1), vec2<i32>(0), last);
        let one = to_shades(sqrt(clamp(textureLoad(picture, point, 0).rgb, vec3<f32>(0.0), vec3<f32>(1.0))));
        let off = vec2<f32>(point) + 0.5 - at;
        shades[i] = one;
        away[i] = dot(off, off);
        // Weighed by how near they are, so that it changes smoothly from one full
        // point to the next, or the small ones would show as steps.
        let weight = exp(-away[i]);
        mean += one * weight;
        square += one * one * weight;
        all_weights += weight;
        // An edge moves with whatever is in front.
        let near = textureLoad(depth, point, 0);
        if near > nearest {
            nearest = near;
            nearest_at = point;
        }
    }

    mean /= all_weights;
    square /= all_weights;

    let moved = textureLoad(motion, nearest_at, 0).xy;
    let speed = length(moved * sizes.full);
    let source = uv - moved;
    var old = vec4<f32>(0.0);
    if all(source == saturate(source)) {
        old = remembered(source);
    }
    var known = min(old.a, mix(STILL, MOVING, saturate(speed)));

    // What is remembered has to fit what is there now, or things leave trails.
    let spread = sqrt(max(square - mean * mean, vec3<f32>(0.0))) * mix(1.6, 1.35, saturate(speed)) + 0.002;
    let past = to_shades(old.rgb);
    let over = abs(past - mean) / spread;
    let most = max(over.x, max(over.y, over.z));
    let fitting = select(past, mean + (past - mean) / most, most > 1.0);
    // Where it did not fit at all, something new has come into view.
    let new_here = max(saturate(length(past - fitting) * 5.0 - 0.02), 1.0 - saturate(old.a));
    known *= 1.0 - 0.8 * new_here;

    // The more is known already, the more only what lies right here counts.
    let narrow = mix(0.7, ratio * ratio, saturate(known / 6.0));
    var color = vec3<f32>(0.0);
    var sum = 0.0;
    var closest = 9.0;
    for (var i = 0; i < 9; i++) {
        let weight = exp(-2.29 * away[i] * narrow);
        color += shades[i] * weight;
        sum += weight;
        closest = min(closest, away[i]);
    }
    color /= max(sum, 1e-6);
    // Something new is better a little soft than in the steps of the old.
    let worth = max(exp(-2.29 * closest * ratio * ratio), mix(0.05, 1.0, new_here));

    let shown = mix(fitting, color, worth / (known + worth));
    return vec4<f32>(clamp(to_rgb(shown), vec3<f32>(0.0), vec3<f32>(1.0)), known + worth);
}

fn full(at: vec2<i32>) -> vec3<f32> {
    return textureLoad(before, clamp(at, vec2<i32>(0), vec2<i32>(sizes.full) - 1), 0).rgb;
}

// Brings fine detail out as much as it can without new edges, as AMD's RCAS.
// What only few pictures know, such as beating wings, still has steps in its
// edges and is smoothed instead.
@fragment
fn sharpen(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let at = vec2<i32>(position.xy);
    let b = full(at + vec2<i32>(0, -1));
    let d = full(at + vec2<i32>(-1, 0));
    let here = textureLoad(before, at, 0);
    let e = here.rgb;
    let f = full(at + vec2<i32>(1, 0));
    let h = full(at + vec2<i32>(0, 1));
    let low = min(min(b, d), min(f, h));
    let high = max(max(b, d), max(f, h));
    let to_black = low / max(4.0 * high, vec3<f32>(1e-4));
    let to_white = (1.0 - high) / min(4.0 * low - 4.0, vec3<f32>(-1e-4));
    let room = max(-to_black, to_white);
    let part = clamp(max(room.r, max(room.g, room.b)), -0.1875, 0.0) * sizes.sharpness;
    var shown = clamp(((b + d + f + h) * part + e) / (4.0 * part + 1.0), vec3<f32>(0.0), vec3<f32>(1.0));
    let new_here = 1.0 - saturate((here.a - 1.0) / 6.0);
    if new_here > 0.0 {
        let corners = full(at + vec2<i32>(-1, -1)) + full(at + vec2<i32>(1, -1))
            + full(at + vec2<i32>(-1, 1)) + full(at + vec2<i32>(1, 1));
        let smooth_here = 0.25 * e + 0.125 * (b + d + f + h) + 0.0625 * corners;
        shown = mix(shown, smooth_here, new_here);
    }
    // A little unevenness hides the steps in soft gradients.
    let grain = fract(52.9829189 * fract(dot(position.xy, vec2<f32>(0.06711056, 0.00583715)))) - 0.5;
    let even = max(shown + grain / 255.0, vec3<f32>(0.0));
    return vec4<f32>(even * even, 1.0);
}
