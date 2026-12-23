// The tank artwork brought to life, and the animals drawn on top of it.
// Distances are in pixels of the artwork unless they are called uv.

struct Globals {
    scene: vec2f,
    // Size of the artwork relative to the window, at least 1 on each axis.
    cover: vec2f,
    time: f32,
    light: f32,
    padding: vec2f,
}

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(0) @binding(2) var scene: texture_2d<f32>;
// Red: falling water. Green: leaves. Blue: in front of the fish. Alpha: pond.
@group(0) @binding(3) var masks: texture_2d<f32>;
@group(0) @binding(4) var sprites: texture_2d<f32>;

const WATERLINE = 620.0;
const GRAVEL = 822.0;

fn to_screen(p: vec2f) -> vec4f {
    return vec4f((p / globals.scene * 2.0 - 1.0) * globals.cover * vec2f(1.0, -1.0), 0.0, 1.0);
}

fn hash(p: vec2f) -> f32 {
    let q = fract(p * vec2f(0.1031, 0.1030));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x);
}

fn noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(i), hash(i + vec2f(1.0, 0.0)), u.x),
        mix(hash(i + vec2f(0.0, 1.0)), hash(i + vec2f(1.0, 1.0)), u.x),
        u.y,
    );
}

// Soft bright lines where rippled water focuses the light.
fn caustics(p: vec2f, t: f32) -> f32 {
    let bend = vec2f(noise(p * 0.7 + t * 0.21), noise(p * 0.7 + vec2f(9.2, 4.7) - t * 0.17)) * 2.2;
    let a = 1.0 - abs(noise(p + bend + vec2f(t * 0.26, 0.0)) * 2.0 - 1.0);
    let b = 1.0 - abs(noise(p * 1.6 - bend + vec2f(3.1, t * 0.22)) * 2.0 - 1.0);
    return pow(a, 5.0) + pow(b, 6.0) * 0.7;
}

// The room with the lamp off: dim, blue, and no glow from the lamp itself.
fn lit(colour: vec3f, p: vec2f) -> vec3f {
    var night = colour * vec3f(0.085, 0.14, 0.23);
    let bar = smoothstep(66.0, 74.0, p.y) * (1.0 - smoothstep(100.0, 110.0, p.y));
    let warm = smoothstep(0.1, 0.4, colour.r - colour.b);
    night *= 1.0 - 0.9 * bar * warm * smoothstep(0.25, 0.6, colour.r);
    // The table only shines because of the lamp.
    night *= 1.0 - 0.6 * smoothstep(835.0, 850.0, p.y);
    return mix(night, colour, globals.light);
}

struct SceneCorner {
    @builtin(position) position: vec4f,
    @location(0) p: vec2f,
}

@vertex
fn scene_vertex(@builtin(vertex_index) i: u32) -> SceneCorner {
    let p = vec2f(f32(i & 1u), f32(i >> 1u)) * globals.scene;
    return SceneCorner(to_screen(p), p);
}

fn artwork(p: vec2f) -> vec3f {
    return textureSampleLevel(scene, smooth_sampler, p / globals.scene, 0.0).rgb;
}

@fragment
fn scene_fragment(in: SceneCorner) -> @location(0) vec4f {
    let p = in.p;
    let t = globals.time;
    let mask = textureSampleLevel(masks, smooth_sampler, p / globals.scene, 0.0);
    let inside = smoothstep(26.0, 40.0, p.x) * (1.0 - smoothstep(1630.0, 1645.0, p.x));
    let under = smoothstep(WATERLINE, WATERLINE + 6.0, p.y)
        * (1.0 - smoothstep(GRAVEL - 8.0, GRAVEL, p.y)) * inside;

    // Leaves: a slow breeze above the water, a slower current below it.
    let gust = 0.65 + 0.35 * sin(t * 0.31 + p.x * 0.002);
    let pace = mix(1.0, 0.6, under);
    let breeze = vec2f(
        sin(t * 1.15 * pace + p.x * 0.012 + p.y * 0.017) + 0.45 * sin(t * 2.3 * pace + p.x * 0.031),
        0.45 * sin(t * 1.4 * pace + p.x * 0.021 - p.y * 0.008),
    );
    var shift = breeze * gust * mask.g * mix(2.4, 3.0, under);

    // Pond: rings spreading from the waterfall over a gentle all-round ripple.
    let from_fall = length((p - vec2f(1155.0, 577.0)) * vec2f(1.0, 4.5));
    let rings = sin(from_fall * 0.17 - t * 5.5) * exp(-from_fall * 0.006);
    let closer = clamp((p.y - 565.0) / 50.0, 0.0, 1.0);
    let ripple = vec2f(
        sin(p.y * 0.55 + p.x * 0.013 + t * 1.6) + 0.6 * sin(p.y * 0.9 - p.x * 0.021 - t * 2.1),
        0.55 * sin(p.x * 0.045 + p.y * 0.3 - t * 1.8),
    );
    shift += (ripple * mix(0.7, 1.7, closer) + vec2f(rings * 1.5, rings * 1.3)) * mask.a;
    // Looking through moving water.
    shift += vec2f(sin(p.y * 0.05 + t * 1.2), 0.5 * sin(p.x * 0.03 - t)) * 0.7 * under;

    var colour = artwork(p + shift);

    // Waterfall: slide the artwork downwards in two overlapping loops, each
    // fading out before it jumps back, so the flow never visibly restarts.
    if mask.r > 0.004 {
        let lip = select(511.0, 387.0, p.y < 501.0);
        let reach = min(38.0, max(p.y - lip, 0.0) * 0.9) * mask.r;
        let loops = fract(vec2f(t * 1.25, t * 1.25 + 0.5) + noise(vec2f(p.x * 0.07, 0.0)));
        let first = artwork(p - vec2f(0.0, loops.x * reach));
        let second = artwork(p - vec2f(0.0, loops.y * reach));
        let sliding = mix(first, second, abs(loops.x * 2.0 - 1.0));
        let streaks = noise(vec2f(p.x * 0.42, p.y * 0.03 - t * 5.0)) * 0.65
            + noise(vec2f(p.x * 0.95, p.y * 0.06 - t * 8.0)) * 0.35;
        let falling = sliding * (0.62 + streaks * 0.8) + vec3f(0.5, 0.56, 0.6) * pow(streaks, 5.0) * 1.5;
        colour = mix(colour, falling, mask.r);
    }

    // Foam churning where each fall lands.
    let lower = length((p - vec2f(1152.0, 577.0)) / vec2f(125.0, 11.0));
    let upper = length((p - vec2f(1288.0, 494.0)) / vec2f(82.0, 8.0));
    let landing = max(1.0 - lower, 0.0) + max(1.0 - upper, 0.0);
    if landing > 0.0 {
        let churn = noise(vec2f(p.x * 0.32, p.y * 0.5 + t * 4.0)) * noise(vec2f(p.x * 0.17 - t * 1.7, p.y * 0.4));
        colour += vec3f(0.75, 0.82, 0.85) * smoothstep(0.32, 0.62, churn) * landing * 0.9;
    }

    // Moving glints on the pond.
    let glint = noise(vec2f(p.x * 0.035 + t * 0.5, p.y * 0.42 - t * 0.9)) * noise(vec2f(p.x * 0.06 - t * 0.7, p.y * 0.3));
    colour += vec3f(0.55, 0.6, 0.5) * smoothstep(0.45, 0.8, glint) * mask.a * 0.5;

    if under > 0.0 {
        let down = (p.y - WATERLINE) / (GRAVEL - WATERLINE);
        let dapple = caustics(p * vec2f(0.017, 0.032), t);
        colour *= 1.0 + (dapple * 0.95 - 0.22) * smoothstep(0.25, 0.95, down) * under;
        let shaft = noise(vec2f((p.x + p.y * 0.35) * 0.016 + t * 0.06, t * 0.13));
        colour += vec3f(0.012, 0.055, 0.055) * smoothstep(0.45, 0.95, shaft) * (1.0 - down * 0.7) * under;
    }

    // Sunlight drifting through the forest, behind the plants.
    let forest = smoothstep(480.0, 620.0, p.x) * (1.0 - smoothstep(1080.0, 1250.0, p.x))
        * smoothstep(110.0, 180.0, p.y) * (1.0 - smoothstep(330.0, 440.0, p.y)) * (1.0 - mask.g);
    let ray = noise(vec2f((p.x + p.y * 0.55) * 0.011 - t * 0.035, t * 0.07));
    colour += vec3f(0.05, 0.065, 0.03) * smoothstep(0.4, 0.95, ray) * forest;

    return vec4f(lit(colour, p), 1.0);
}

const FISH = 0u;
const BUTTERFLY = 1u;
const FOOD = 2u;
const BUBBLE = 3u;

struct Sprite {
    @location(0) centre: vec2f,
    @location(1) half_size: vec2f,
    // Which picture, for fish and butterflies.
    @location(2) cell: f32,
    @location(3) beat: f32,
    @location(4) facing: f32,
    @location(5) angle: f32,
    @location(6) depth: f32,
    @location(7) kind: u32,
}

struct SpriteCorner {
    @builtin(position) position: vec4f,
    @location(0) p: vec2f,
    @location(1) uv: vec2f,
    @location(2) local: vec2f,
    @location(3) shade: f32,
    @location(4) @interpolate(flat) kind: u32,
    @location(5) @interpolate(flat) depth: f32,
}

const STRIPS = 16u;

@vertex
fn sprite_vertex(@builtin(vertex_index) i: u32, sprite: Sprite) -> SpriteCorner {
    // A strip of narrow slices, so bodies and wings can bend.
    let along = f32(i >> 1u) / f32(STRIPS);
    let local = vec2f(along, f32(i & 1u)) * 2.0 - 1.0;
    var shape = local;
    var shade = 1.0;

    if sprite.kind == FISH {
        // The pictures face left, with the tail at 1. The tail swings towards
        // and away from us, which from the side makes it look shorter.
        let tail = along * along;
        let swing = sin(sprite.beat - along * 2.6);
        shape.x -= tail * (0.15 * swing * swing + 0.05 * swing);
        shape.y += 0.03 * sin(sprite.beat - along * 3.0) * (0.3 + tail);
        shade = 1.0 + 0.16 * tail * cos(sprite.beat - along * 2.6);
        let turn = select(-1.0, 1.0, sprite.facing >= 0.0) * max(abs(sprite.facing), 0.14);
        shape.x *= -turn;
    } else if sprite.kind == BUTTERFLY {
        // Fold each wing about the body, seen from above and slightly behind.
        let fold = sprite.beat;
        shape.x = local.x * cos(fold);
        shape.y = local.y * 0.78 - abs(local.x) * sin(fold) * 0.62;
        shade = 1.0 - 0.3 * abs(sin(fold)) * abs(local.x);
    }

    let c = cos(sprite.angle);
    let s = sin(sprite.angle);
    let scaled = shape * sprite.half_size;
    let p = sprite.centre + vec2f(scaled.x * c - scaled.y * s, scaled.x * s + scaled.y * c);
    var out: SpriteCorner;
    out.position = to_screen(p);
    out.p = p;
    out.uv = vec2f((sprite.cell + along) / 5.0, f32(i & 1u));
    out.local = local;
    out.shade = shade;
    out.kind = sprite.kind;
    out.depth = sprite.depth;
    return out;
}

@fragment
fn sprite_fragment(in: SpriteCorner) -> @location(0) vec4f {
    let picture = textureSample(sprites, smooth_sampler, in.uv);
    let front = textureSampleLevel(masks, smooth_sampler, in.p / globals.scene, 0.0).b;
    let from_middle = length(in.local);
    let edge = fwidth(from_middle);
    var colour = picture.rgb * in.shade;
    var alpha = picture.a;

    if in.kind == FOOD {
        colour = mix(vec3f(0.42, 0.13, 0.035), vec3f(0.8, 0.36, 0.1), 0.5 - 0.5 * in.local.y);
        alpha = 1.0 - smoothstep(1.0 - edge * 1.5, 1.0, from_middle);
    } else if in.kind == BUBBLE {
        let shine = 1.0 - smoothstep(0.1, 0.45, length(in.local - vec2f(-0.35, -0.4)));
        colour = vec3f(0.55, 0.85, 0.85);
        alpha = (smoothstep(0.45, 0.95, from_middle) * 0.45 + shine * 0.8)
            * (1.0 - smoothstep(1.0 - edge * 1.5, 1.0, from_middle));
    }

    if in.kind == FISH {
        // Lit from above, with the ripples playing over their backs, and
        // fading into the green of the water the further back they are.
        let dapple = caustics(in.p * vec2f(0.02, 0.035), globals.time);
        colour *= mix(0.98, 0.5, in.uv.y) * (0.85 + 0.4 * dapple);
        colour = mix(colour, vec3f(0.006, 0.07, 0.075), 0.12 + 0.45 * in.depth);
    }
    if in.kind != BUTTERFLY && in.p.y > WATERLINE {
        alpha *= 1.0 - front;
    }
    return vec4f(lit(colour, in.p) * alpha, alpha);
}
