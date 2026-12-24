// Moves the water of the pool: a height in every column of the ground, pushed
// towards wherever it stands lower. The same rules as in water.rs, where they
// are tested, but for all columns at the same time.

struct Orders {
    // Columns along x and z.
    wide: vec2<u32>,
    // Counts the pictures.
    number: u32,
    springs: u32,
    // How wide a column is, and how hard everything is pulled down.
    cell: f32,
    gravity: f32,
    // Seconds in one step of the flow, and in the whole picture.
    step: f32,
    seconds: f32,
    // The part of deep water that the springs take in a step.
    pumped: f32,
    // What every wet column gets back of what has dried up.
    missing: f32,
    // What sinks into the ground in a step while the pool is emptied.
    seep: f32,
    // Column of each spring, what each column near it gets in a step, and how
    // many columns away that is.
    spring: array<vec4<f32>, 8>,
    // Column of the hole that the water leaves through, how many columns it
    // reaches, and how hard it draws. Nothing where it is closed.
    hole: vec4<f32>,
}

struct Kept {
    // The part of what wants to leave that can.
    share: f32,
    // Fine bubbles, from 0 to 1, and how many there will be next.
    air: f32,
    next_air: f32,
    // How much it is an edge that water falls over, from 0 to 1.
    lip: f32,
    // The current without its quick changes.
    steady: vec2<f32>,
    // Bubbles that lie on top, from 0 to 1, and how many there will be next.
    foam: f32,
    next_foam: f32,
}

// Matches `Drawn` in water.wesl.
struct Drawn {
    height: f32,
    ground: f32,
    air: f32,
    // Below 0 where the surface only closes the shape, and 1 where it is really
    // there. The foam on it is added.
    real: f32,
    flow: vec2<f32>,
    // The normal, along x and z.
    lean: vec2<f32>,
}

@group(0) @binding(0) var<uniform> orders: Orders;
// Height of the ground, and whether it is outside of the tank.
@group(0) @binding(1) var<storage, read> ground: array<vec2<f32>>;
// Water that came or went since the last picture.
@group(0) @binding(2) var<storage, read> change: array<f32>;
@group(0) @binding(3) var<storage, read_write> depth: array<f32>;
@group(0) @binding(4) var<storage, read_write> next: array<f32>;
// Speed between a column and the one before it, along x and z.
@group(0) @binding(5) var<storage, read_write> speeds: array<vec2<f32>>;
@group(0) @binding(6) var<storage, read_write> kept: array<Kept>;
@group(0) @binding(7) var<storage, read_write> drawn: array<Drawn>;
// What the processor hears back: the picture's number, what fall.wesl counts,
// and then three for each column.
@group(0) @binding(8) var<storage, read_write> told: array<f32>;

// Shallower than this counts as damp ground.
const FILM: f32 = 0.002;
// Lower drops than this only run down.
const DROP: f32 = 0.22;

fn index(at: vec2<u32>) -> u32 {
    return at.y * orders.wide.x + at.x;
}

fn is_column(at: vec2<i32>) -> bool {
    return all(at >= vec2<i32>(0)) && all(at < vec2<i32>(orders.wide));
}

fn walled(i: u32) -> bool {
    return ground[i].y > 0.5;
}

fn wet(i: u32) -> bool {
    return depth[i] > FILM && !walled(i);
}

fn level(i: u32) -> f32 {
    return ground[i].x + depth[i];
}

// The current in the middle of a column.
fn speed(at: vec2<u32>) -> vec2<f32> {
    let own = speeds[index(at)];
    var after = vec2<f32>(0.0);
    if at.x + 1u < orders.wide.x {
        after.x = speeds[index(at + vec2<u32>(1u, 0u))].x;
    }
    if at.y + 1u < orders.wide.y {
        after.y = speeds[index(at + vec2<u32>(0u, 1u))].y;
    }
    return (own + after) / 2.0;
}

// What came from outside of these rules.
@compute @workgroup_size(8, 8)
fn receive(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= orders.wide) {
        return;
    }
    let i = index(id.xy);
    depth[i] = select(max(depth[i] + change[i], 0.0), 0.0, walled(i));
}

fn pushed(own: f32, i: u32, last: u32) -> f32 {
    let here = depth[i];
    let there = depth[last];
    if walled(i) || walled(last) || (here <= 0.0 && there <= 0.0) {
        return 0.0;
    }
    let floor = ground[i].x;
    let floor_last = ground[last].x;
    let high = floor + here;
    let high_last = floor_last + there;
    // Dry ground that stands higher is a shore.
    if (here < FILM && floor > high_last) || (there < FILM && floor_last > high) {
        return 0.0;
    }
    let faster = (own + (high_last - high) * orders.gravity * orders.step / orders.cell) * exp(-0.12 * orders.step);
    // Thin water drags along the ground.
    let drag = 1.0 + orders.step * (0.02 * abs(faster) + 0.004) / max(max(here, there), 0.004);
    let limit = orders.cell / orders.step * 0.45;
    return clamp(faster / drag, -limit, limit);
}

// Gravity speeds water up towards where it stands lower.
@compute @workgroup_size(8, 8)
fn push(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= orders.wide) {
        return;
    }
    let i = index(id.xy);
    var own = vec2<f32>(0.0);
    if id.x > 0u {
        own.x = pushed(speeds[i].x, i, i - 1u);
    }
    if id.y > 0u {
        own.y = pushed(speeds[i].y, i, i - orders.wide.x);
    }
    speeds[i] = own;
}

// What wants to pass from the last column to this one, or back if below zero.
fn passing(speed: f32, i: u32, last: u32) -> f32 {
    let sill = max(ground[i].x, ground[last].x);
    let giver = select(i, last, speed > 0.0);
    return speed * clamp(level(giver) - sill, 0.0, depth[giver]) * orders.step / orders.cell;
}

// Through all four sides: from before along x and z, and to after.
fn sides(at: vec2<u32>) -> vec4<f32> {
    let i = index(at);
    var flows = vec4<f32>(0.0);
    if at.x > 0u {
        flows.x = passing(speeds[i].x, i, i - 1u);
    }
    if at.y > 0u {
        flows.y = passing(speeds[i].y, i, i - orders.wide.x);
    }
    if at.x + 1u < orders.wide.x {
        flows.z = passing(speeds[i + 1u].x, i + 1u, i);
    }
    if at.y + 1u < orders.wide.y {
        flows.w = passing(speeds[i + orders.wide.x].y, i + orders.wide.x, i);
    }
    return flows;
}

// No column can give more than it has.
@compute @workgroup_size(8, 8)
fn portion(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= orders.wide) {
        return;
    }
    let i = index(id.xy);
    let flows = sides(id.xy);
    let leaving = max(-flows.x, 0.0) + max(-flows.y, 0.0) + max(flows.z, 0.0) + max(flows.w, 0.0);
    kept[i].share = select(1.0, depth[i] / leaving, leaving > depth[i]);
}

// Moves the water at those speeds, without losing a drop.
@compute @workgroup_size(8, 8)
fn run(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= orders.wide) {
        return;
    }
    let i = index(id.xy);
    if walled(i) {
        next[i] = 0.0;
        return;
    }
    let flows = sides(id.xy);
    let own = kept[i].share;
    var height = depth[i];
    // Each flow is cut by the share of the column that it comes from.
    if flows.x > 0.0 { height += flows.x * kept[i - 1u].share; } else { height += flows.x * own; }
    if flows.y > 0.0 { height += flows.y * kept[i - orders.wide.x].share; } else { height += flows.y * own; }
    if flows.z < 0.0 { height -= flows.z * kept[i + 1u].share; } else { height -= flows.z * own; }
    if flows.w < 0.0 { height -= flows.w * kept[i + orders.wide.x].share; } else { height -= flows.w * own; }
    // Pumped round from where it is deep to where it comes out.
    height -= max(depth[i] - 0.08, 0.0) * orders.pumped;
    for (var s = 0u; s < orders.springs; s++) {
        if distance(vec2<f32>(id.xy), orders.spring[s].xy) <= orders.spring[s].w {
            height += orders.spring[s].z;
        }
    }
    // Out through the hole, as fast as the water above it presses.
    if distance(vec2<f32>(id.xy), orders.hole.xy) <= orders.hole.z {
        height -= orders.hole.w * sqrt(max(height, 0.0));
    }
    next[i] = max(height - orders.seep, 0.0);
}

fn top_at(at: vec2<f32>, otherwise: f32) -> f32 {
    let column = vec2<i32>(round(at));
    if !is_column(column) {
        return otherwise;
    }
    let i = index(vec2<u32>(column));
    return select(level(i), otherwise, walled(i));
}

// Once for a picture: bubbles drift and vanish, and edges are found that water
// leaves into the air.
@compute @workgroup_size(8, 8)
fn settle(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= orders.wide) {
        return;
    }
    let i = index(id.xy);
    let wide = orders.wide.x;
    var flow = speed(id.xy);
    let is_wet = wet(i);
    var air = 0.0;
    var foam = 0.0;
    if is_wet && all(id.xy > vec2<u32>(0u)) && all(id.xy + 1u < orders.wide) {
        let origin = clamp(vec2<f32>(id.xy) - flow * orders.seconds / orders.cell, vec2<f32>(0.0), vec2<f32>(orders.wide - 2u));
        let c = index(vec2<u32>(floor(origin)));
        let part = fract(origin);
        let came = mix(mix(kept[c].air, kept[c + 1u].air, part.x), mix(kept[c + wide].air, kept[c + wide + 1u].air, part.x), part.y);
        let around = (kept[i - 1u].air + kept[i + 1u].air + kept[i - wide].air + kept[i + wide].air) / 4.0;
        air = min(mix(came, around, min(orders.seconds * 4.0, 0.5)) * exp(-1.1 * orders.seconds), 1.0);

        // What comes up stays for a while, drifts and thins out.
        // The top runs ahead of the rest, and where much foam lies it pushes itself
        // apart.
        let push = vec2<f32>(kept[i - 1u].foam - kept[i + 1u].foam, kept[i - wide].foam - kept[i + wide].foam);
        let drift = kept[i].steady * 1.5 + push * 0.8;
        let start = clamp(vec2<f32>(id.xy) - drift * orders.seconds / orders.cell, vec2<f32>(0.0), vec2<f32>(orders.wide - 2u));
        let s = index(vec2<u32>(floor(start)));
        let rest = fract(start);
        let brought = mix(mix(kept[s].foam, kept[s + 1u].foam, rest.x), mix(kept[s + wide].foam, kept[s + wide + 1u].foam, rest.x), rest.y);
        let beside = (kept[i - 1u].foam + kept[i + 1u].foam + kept[i - wide].foam + kept[i + wide].foam) / 4.0;
        foam = mix(brought, beside, min(orders.seconds * 1.5, 0.5)) * exp(-0.12 * orders.seconds);
        foam = min(foam + air * orders.seconds * 0.22, 1.0);
    }
    kept[i].next_air = air;
    kept[i].next_foam = foam;

    let part = 1.0 - exp(-3.0 * orders.seconds);
    if !is_wet {
        flow = vec2<f32>(0.0);
    }
    let steady = mix(kept[i].steady, flow, part);
    kept[i].steady = steady;
    var lip = 0.0;
    if is_wet && dot(steady, steady) > 0.004 {
        let way = normalize(steady);
        let here = level(i);
        let at = vec2<f32>(id.xy);
        let steep = 0.7 * orders.cell;
        if here - top_at(at + way, here) > steep && top_at(at - way, here) - here < steep && here - top_at(at + way * 7.0, here) > DROP {
            lip = 1.0;
        }
    }
    kept[i].lip += (lip - kept[i].lip) * part;
}

// What is drawn, and what the processor hears.
@compute @workgroup_size(8, 8)
fn show(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= orders.wide) {
        return;
    }
    let i = index(id.xy);
    let wide = orders.wide.x;
    let inner = all(id.xy > vec2<u32>(0u)) && all(id.xy + 1u < orders.wide);
    kept[i].air = kept[i].next_air;
    kept[i].foam = kept[i].next_foam;
    var out: Drawn;
    out.ground = ground[i].x;
    out.air = kept[i].air;
    out.flow = speed(id.xy);
    out.real = 1.0;
    if wet(i) {
        out.height = level(i);
        if inner {
            let slope = vec2<f32>(level(i + 1u) - level(i - 1u), level(i + wide) - level(i - wide));
            // On a steep face there is only what falls past it.
            out.real = select(0.0, 1.0, length(slope) < 2.6 * orders.cell);
            let both = vec2<bool>(wet(i + 1u) && wet(i - 1u), wet(i + wide) && wet(i - wide));
            let lean = select(vec2<f32>(0.0), -slope / (2.0 * orders.cell), both);
            out.lean = normalize(vec3<f32>(lean.x, 1.0, lean.y)).xz;
        }
    } else {
        // Drawn on under the shore, so that it ends where the two really meet.
        var sum = 0.0;
        var count = 0.0;
        var low = 1e9;
        var high = -1e9;
        for (var dz = -1; dz <= 1; dz++) {
            for (var dx = -1; dx <= 1; dx++) {
                let near = vec2<i32>(id.xy) + vec2<i32>(dx, dz);
                if !is_column(near) {
                    continue;
                }
                let n = index(vec2<u32>(near));
                if wet(n) {
                    sum += level(n);
                    count += 1.0;
                    low = min(low, level(n));
                    high = max(high, level(n));
                }
            }
        }
        if count == 0.0 {
            out.height = ground[i].x - 4.0 * orders.cell;
            out.real = 0.0;
        } else {
            let middle = sum / count;
            out.height = select(min(middle, ground[i].x - FILM), middle, walled(i));
            // Beyond an edge there is no shore to run on under. Nor between a
            // pool and what stands above it.
            if high - low > 2.6 * orders.cell || (!walled(i) && ground[i].x < middle - 2.0 * orders.cell) {
                out.real = 0.0;
            }
        }
    }
    // Far below, so that nothing next to it counts as there.
    out.real = select(-100.0, 1.0 + kept[i].foam, out.real > 0.5);
    drawn[i] = out;

    let to = 8u + i * 3u;
    told[to] = depth[i];
    told[to + 1u] = speeds[i].x;
    told[to + 2u] = speeds[i].y;
    if i == 0u {
        told[0] = f32(orders.number);
    }
}

// Pays back what has dried up or soaked away.
@compute @workgroup_size(8, 8)
fn refill(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= orders.wide) {
        return;
    }
    let i = index(id.xy);
    if depth[i] > 0.05 {
        depth[i] = max(depth[i] + orders.missing, 0.0);
    }
}
