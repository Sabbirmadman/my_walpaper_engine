// What the rules in fall.wesl and the shaders that draw it have in common.

// Something small of its own: a drop, a bubble or a puff of fog.
struct Speck {
    at: vec3<f32>,
    // A drop's volume, or how large a bubble or a puff is. Nothing if it is free.
    size: f32,
    speed: vec3<f32>,
    age: f32,
    // Seconds that a bubble floats, or that a puff stays.
    lasts: f32,
    // For a drop the seconds since it first hit something, for a bubble whether
    // it floats, and for a puff how thick it is.
    state: f32,
    seed: f32,
    // Seconds until a drop leaves the edge.
    waits: f32,
    // For a drop how its neighbours change its speed, for a puff its color.
    extra: vec4<f32>,
}

// The list holds first the drops, then the bubbles, then the puffs.
const DROPS: u32 = 32768u;
const BUBBLES: u32 = 8192u;
const PUFFS: u32 = 512u;
const FIRST_BUBBLE: u32 = DROPS;
const FIRST_PUFF: u32 = DROPS + BUBBLES;
const SPECKS: u32 = DROPS + BUBBLES + PUFFS;

struct Lamp {
    at: vec3<f32>,
    // Cosine at the edge of its cone, and where it is full.
    outer: f32,
    way: vec3<f32>,
    inner: f32,
    light: vec4<f32>,
}

// Matches `Shining` in air.rs.
struct Shining {
    // The walls that keep the air in: lowest corner, then highest.
    low: vec4<f32>,
    high: vec4<f32>,
    // Light that comes from everywhere.
    around: f32,
    count: u32,
    lamps: array<Lamp, 24>,
}

// How bright something white is here.
fn shine(shining: Shining, at: vec3<f32>) -> vec3<f32> {
    var sum = vec3<f32>(shining.around * 0.25);
    for (var i = 0u; i < shining.count; i++) {
        let lamp = shining.lamps[i];
        let to = at - lamp.at;
        let far = max(dot(to, to), 0.05);
        let part = clamp((dot(lamp.way, to / sqrt(far)) - lamp.outer) / max(lamp.inner - lamp.outer, 1e-4), 0.0, 1.0);
        sum += lamp.light.rgb * (part * part / far);
    }
    return sum;
}
