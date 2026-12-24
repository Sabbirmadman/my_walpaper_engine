// Water in the air, air in the water, and fog. All of it is made of specks.
//
// What runs over an edge leaves the pool and falls as many small drops that
// carry its volume. Gravity pulls them, they hold together and push each other
// away, and they hit ground, stones, wood, glass and animals. Where one lands,
// its volume goes back into the pool, and it drags bubbles down that rise,
// float and burst. Fog is heavier than air: it sinks, runs downhill, lies on
// the water and thins out.

import terrarium_engine::specks::{Speck, DROPS, BUBBLES, PUFFS, FIRST_BUBBLE, FIRST_PUFF, SPECKS};

struct Orders {
    // Columns along x and z, as in tide.wesl.
    wide: vec2<u32>,
    cell: f32,
    gravity: f32,
    // Middle of the first column.
    low: vec2<f32>,
    // Seconds in one step, and in the whole picture.
    seconds: f32,
    picture: f32,
    // Where the walls stand: the middle, and half of the width.
    middle: vec2<f32>,
    half: vec2<f32>,
    round: u32,
    // Counts the pictures.
    number: u32,
    clock: f32,
    animals: u32,
    // Place of the first distance, and how far they are apart.
    solid_low: vec4<f32>,
    solid_size: vec4<f32>,
    // How often the edges are looked at in this picture.
    looks: f32,
    eye: vec3<f32>,
    puffs: u32,
    // Both ends of each animal, the first with its radius.
    animal: array<vec4<f32>, 128>,
    // Fog that comes out of the misters.
    puff: array<Speck, 16>,
}

// Matches tide.wesl.
struct Kept {
    share: f32,
    air: f32,
    next_air: f32,
    lip: f32,
    steady: vec2<f32>,
    foam: f32,
    next_foam: f32,
}

struct Drawn {
    height: f32,
    ground: f32,
    air: f32,
    real: f32,
    flow: vec2<f32>,
    lean: vec2<f32>,
}

// What the air and a column of the pool owe each other.
struct Column {
    // One more than the edge whose water this is.
    edge: atomic<u32>,
    water: atomic<i32>,
    air: atomic<u32>,
    // Water at this edge that is not enough for a drop yet.
    due: f32,
}

struct Counts {
    // Of drops, bubbles and puffs.
    free: array<atomic<u32>, 3>,
    born: array<atomic<u32>, 3>,
    aloft: atomic<u32>,
    seen: array<atomic<u32>, 4>,
    // How often the edges have been looked at in this picture.
    looked: atomic<u32>,
}

@group(0) @binding(0) var<uniform> orders: Orders;
@group(0) @binding(1) var<storage, read> ground: array<vec2<f32>>;
@group(0) @binding(2) var<storage, read_write> depth: array<f32>;
@group(0) @binding(3) var<storage, read_write> kept: array<Kept>;
@group(0) @binding(4) var<storage, read> drawn: array<Drawn>;
@group(0) @binding(5) var<storage, read_write> told: array<f32>;
@group(0) @binding(6) var<storage, read_write> columns: array<Column>;
@group(0) @binding(7) var<storage, read_write> specks: array<Speck>;
@group(0) @binding(8) var<storage, read_write> born: array<Speck>;
// Free places in the list. The same room then holds the puffs from far to near.
@group(0) @binding(9) var<storage, read_write> places: array<u32>;
// How many drops are in each cell, and which.
@group(0) @binding(10) var<storage, read_write> cells: array<atomic<u32>>;
@group(0) @binding(11) var<storage, read_write> members: array<u32>;
@group(0) @binding(12) var<storage, read_write> counts: Counts;
// Distance to the nearest solid thing, below zero inside of it.
@group(0) @binding(13) var solids: texture_3d<f32>;
@group(0) @binding(14) var solids_sampler: sampler;

const TAU: f32 = 6.2831853;
// Shallower than this counts as damp ground, and as dry for what falls.
const FILM: f32 = 0.002;
const DRY: f32 = 0.006;
// Lower drops than this only run down.
const LOW: f32 = 0.22;
// How much water a drop starts with: a ball about 2 mm across.
const FULL: f32 = 5e-6;
// Everything that a landing does was measured with drops of this size.
const HEAVY: f32 = 1.5e-5;
// How far drops feel each other.
const NEAR: f32 = 0.033;
const CELLS: u32 = 32768u;
const ROOM: u32 = 10u;
// At most so many of each kind can come in one step.
const BORN: array<u32, 3> = array<u32, 3>(6144u, 4096u, 64u);
const BORN_FIRST: array<u32, 3> = array<u32, 3>(0u, 6144u, 10240u);
const BORN_ALL: u32 = 10304u;
const FIRST: array<u32, 3> = array<u32, 3>(0u, FIRST_BUBBLE, FIRST_PUFF);
// Whole numbers can be added up by many at once. These are parts of a depth.
const FINE: f32 = 16777216.0;
const COARSE: f32 = 1048576.0;

fn mix_bits(value: u32) -> u32 {
    var h = value * 747796405u + 2891336453u;
    h = ((h >> ((h >> 28u) + 4u)) ^ h) * 277803737u;
    return (h >> 22u) ^ h;
}

var<private> chance: u32;

fn shuffle(slot: u32, at: vec3<f32>) {
    chance = mix_bits(slot ^ mix_bits(orders.number ^ mix_bits(bitcast<u32>(at.y) ^ bitcast<u32>(at.x))));
}

// From 0 to 1.
fn unit() -> f32 {
    chance = mix_bits(chance);
    return f32(chance >> 8u) / FINE;
}

fn between(low: f32, high: f32) -> f32 {
    return mix(low, high, unit());
}

fn spread() -> vec3<f32> {
    return vec3<f32>(between(-1.0, 1.0), between(-1.0, 1.0), between(-1.0, 1.0));
}

// How far inside of the walls a place is.
fn room(at: vec2<f32>) -> f32 {
    let off = at - orders.middle;
    if orders.round == 1u {
        return (1.0 - length(off / orders.half)) * min(orders.half.x, orders.half.y);
    }
    let left = orders.half - abs(off);
    return min(left.x, left.y);
}

// The column at this place, or -1.
fn column(at: vec2<f32>) -> i32 {
    let cell = vec2<i32>(round((at - orders.low) / orders.cell));
    if room(at) < 0.0 || any(cell < vec2<i32>(0)) || any(cell >= vec2<i32>(orders.wide)) {
        return -1;
    }
    return cell.y * i32(orders.wide.x) + cell.x;
}

fn top(at: vec2<f32>) -> f32 {
    let most = vec2<f32>(orders.wide - 1u);
    let cell = vec2<u32>(clamp(round((at - orders.low) / orders.cell), vec2<f32>(0.0), most));
    let i = cell.y * orders.wide.x + cell.x;
    return ground[i].x + depth[i];
}

fn volume_to_depth() -> f32 {
    return 1.0 / (orders.cell * orders.cell);
}

fn owe(i: i32, amount: f32) {
    atomicAdd(&columns[i].water, i32(round(amount * FINE)));
}

// Falling water comes back. What is lost comes back through the springs.
fn land(at: vec3<f32>, volume: f32) {
    let i = column(at.xz);
    if i >= 0 && ground[i].y < 0.5 {
        owe(i, volume * volume_to_depth());
    }
}

// Remembers something new, unless there are too many already.
fn bear(kind: u32, new_one: Speck) -> bool {
    let i = atomicAdd(&counts.born[kind], 1u);
    if i >= BORN[kind] {
        return false;
    }
    born[BORN_FIRST[kind] + i] = new_one;
    return true;
}

fn nearest(at: vec3<f32>) -> f32 {
    let uvw = ((at - orders.solid_low.xyz) / orders.solid_low.w + 0.5) / orders.solid_size.xyz;
    var far = textureSampleLevel(solids, solids_sampler, uvw, 0.0).r;
    if orders.solid_size.w > 0.5 {
        far = min(far, room(at.xz));
    }
    return far;
}

// Distance to the nearest thing that water can't pass.
fn solid(at: vec3<f32>) -> f32 {
    var far = nearest(at);
    for (var i = 0u; i < orders.animals; i++) {
        let one = orders.animal[i * 2u];
        let two = orders.animal[i * 2u + 1u].xyz;
        let along = two - one.xyz;
        let part = clamp(dot(at - one.xyz, along) / max(dot(along, along), 1e-9), 0.0, 1.0);
        far = min(far, distance(at, one.xyz + along * part) - one.w);
    }
    return far;
}

// The way out of what is near.
fn facing(at: vec3<f32>) -> vec3<f32> {
    let e = orders.solid_low.w * 0.5;
    let out = vec3<f32>(
        solid(at + vec3<f32>(e, 0.0, 0.0)) - solid(at - vec3<f32>(e, 0.0, 0.0)),
        solid(at + vec3<f32>(0.0, e, 0.0)) - solid(at - vec3<f32>(0.0, e, 0.0)),
        solid(at + vec3<f32>(0.0, 0.0, e)) - solid(at - vec3<f32>(0.0, 0.0, e)),
    );
    return select(normalize(out), vec3<f32>(0.0, 1.0, 0.0), dot(out, out) < 1e-12);
}

// ---- Once for a picture, before anything moves

@compute @workgroup_size(1)
fn begin() {
    for (var kind = 0u; kind < 3u; kind++) {
        atomicStore(&counts.born[kind], 0u);
    }
    for (var i = 0u; i < 4u; i++) {
        atomicStore(&counts.seen[i], 0u);
    }
    atomicStore(&counts.aloft, 0u);
    atomicStore(&counts.looked, 0u);
    for (var i = 0u; i < min(orders.puffs, 16u); i++) {
        bear(2u, orders.puff[i]);
    }
}

// The column so many cells in front of an edge that its water falls into.
fn below(i: u32, way: vec2<f32>, cells: f32) -> i32 {
    let place = orders.low + vec2<f32>(vec2<u32>(i % orders.wide.x, i / orders.wide.x)) * orders.cell;
    return column(place + way * cells * orders.cell);
}

fn way_of(i: u32) -> vec2<f32> {
    return kept[i].steady / max(length(kept[i].steady), 1e-6);
}

// Every edge says which columns in front of it hold water that has run over it.
@compute @workgroup_size(8, 8)
fn claim(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= orders.wide) {
        return;
    }
    let i = id.y * orders.wide.x + id.x;
    if kept[i].lip <= 0.3 {
        return;
    }
    let way = way_of(i);
    for (var cells = 1; cells <= 4; cells++) {
        let next = below(i, way, f32(cells));
        if next < 0 {
            break;
        }
        if u32(next) == i || ground[next].x > ground[i].x - 0.4 * orders.cell {
            continue;
        }
        // Never what already stands in the water below.
        if ground[next].x + depth[next] < ground[i].x - LOW * 0.8 && cells > 1 {
            break;
        }
        atomicMax(&columns[next].edge, i + 1u);
    }
}

// Takes that water away, because it falls now: each drop at its own moment, or
// it would come in bursts. This happens a few times while the water moves on,
// before it can run past these columns.
@compute @workgroup_size(8, 8)
fn spill(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= orders.wide) {
        return;
    }
    let i = id.y * orders.wide.x + id.x;
    let way = way_of(i);
    if kept[i].lip > 0.3 {
        for (var cells = 1; cells <= 4; cells++) {
            let next = below(i, way, f32(cells));
            if next >= 0 && atomicLoad(&columns[next].edge) == i + 1u {
                columns[i].due += depth[next] / volume_to_depth();
                depth[next] = 0.0;
                // Two steps can end in the same column.
                atomicStore(&columns[next].edge, 0u);
            }
        }
    }
    let due = columns[i].due;
    var count = u32(due / FULL);
    if count == 0u {
        return;
    }
    let each = select(FULL, due / 64.0, count > 64u);
    count = min(count, 64u);
    let looked = atomicLoad(&counts.looked);
    if looked == 0u {
        atomicAdd(&counts.seen[3], 1u);
    }
    shuffle(i, vec3<f32>(due));
    let speed = max(min(length(kept[i].steady), 2.4), 0.5);
    let ahead = vec3<f32>(way.x, 0.0, way.y) * speed;
    let beside = vec3<f32>(-way.y, 0.0, way.x);
    let place = orders.low + vec2<f32>(id.xy) * orders.cell + way * orders.cell * 0.6;
    let edge = vec3<f32>(place.x, ground[i].x + 0.012, place.y);
    for (var n = 0u; n < count; n++) {
        let off = spread();
        let own = ahead * (1.0 + off.y * 0.1) + off * 0.04;
        var drop: Speck;
        // Anywhere along the edge, and through the whole sheet.
        drop.at = edge + beside * off.x * orders.cell * 0.55;
        drop.at.y += min(depth[i], 0.12) * (off.y * 0.5 + 0.5);
        drop.speed = own;
        drop.size = each;
        drop.waits = orders.picture * (f32(looked) + unit()) / orders.looks;
        drop.seed = unit();
        if bear(0u, drop) {
            columns[i].due -= each;
        } else {
            break;
        }
    }
}

@compute @workgroup_size(1)
fn look() {
    atomicAdd(&counts.looked, 1u);
}

// ---- Every step

fn cell_of(at: vec3<f32>) -> vec3<i32> {
    return vec3<i32>(floor(at / NEAR));
}

// Which cell something is in is a number that may repeat far away.
fn number_of(cell: vec3<i32>) -> u32 {
    let c = bitcast<vec3<u32>>(cell);
    return ((c.x * 73856093u) ^ (c.y * 19349663u) ^ (c.z * 83492791u)) % CELLS;
}

@compute @workgroup_size(64)
fn clear(@builtin(global_invocation_id) id: vec3<u32>) {
    atomicStore(&cells[id.x], 0u);
    if id.x < 3u {
        atomicStore(&counts.free[id.x], 0u);
    }
}

// Finds free places, and which drops are near each other.
@compute @workgroup_size(64)
fn fill(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= SPECKS {
        return;
    }
    if specks[i].size <= 0.0 {
        let kind = select(select(0u, 1u, i >= FIRST_BUBBLE), 2u, i >= FIRST_PUFF);
        places[FIRST[kind] + atomicAdd(&counts.free[kind], 1u)] = i;
    } else if i < DROPS && specks[i].waits <= 0.0 {
        let number = number_of(cell_of(specks[i].at));
        let own = atomicAdd(&cells[number], 1u);
        if own < ROOM {
            members[number * ROOM + own] = i;
        }
    }
}

// Drops that are close push each other away, those a little further off hold
// on, and all take on some of their neighbours' speed.
@compute @workgroup_size(64)
fn cohere(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= DROPS || specks[i].size <= 0.0 || specks[i].waits > 0.0 {
        return;
    }
    let at = specks[i].at;
    let speed = specks[i].speed;
    let middle = cell_of(at);
    var push = vec3<f32>(0.0);
    var along = vec3<f32>(0.0);
    var weight = 0.0;
    for (var n = 0; n < 27; n++) {
        let number = number_of(middle + vec3<i32>(n % 3, n / 3 % 3, n / 9) - 1);
        let count = min(atomicLoad(&cells[number]), ROOM);
        for (var k = 0u; k < count; k++) {
            let other = members[number * ROOM + k];
            let away = at - specks[other].at;
            let far = length(away);
            if other == i || far >= NEAR || far < 1e-5 {
                continue;
            }
            let part = far / NEAR;
            // Pushes below half the distance, pulls above.
            push += away / far * select(-0.05 * (1.0 - part), 1.0 - part / 0.6, part < 0.6);
            along += (specks[other].speed - speed) * (1.0 - part);
            weight += 1.0 - part;
        }
    }
    push *= 9.0 * orders.seconds;
    push *= min(1.0, 0.12 / max(length(push), 1e-6));
    let alike = along / max(weight, 1.0) * min(4.0 * orders.seconds, 0.3);
    specks[i].extra = vec4<f32>(push + alike, 0.0);
}

// Pushes the surface down in the middle and up around it.
fn splash(at: vec2<f32>, radius: f32, strength: f32) {
    let middle = vec2<i32>(round((at - orders.low) / orders.cell));
    let reach = i32(ceil(radius * 2.0 / orders.cell));
    var moved = 0.0;
    var ring = 0.0;
    for (var part = 0; part < 2; part++) {
        for (var dz = -reach; dz <= reach; dz++) {
            for (var dx = -reach; dx <= reach; dx++) {
                let cell = middle + vec2<i32>(dx, dz);
                if any(cell < vec2<i32>(0)) || any(cell >= vec2<i32>(orders.wide)) {
                    continue;
                }
                let i = cell.y * i32(orders.wide.x) + cell.x;
                if ground[i].y > 0.5 || depth[i] < FILM {
                    continue;
                }
                let away = length(vec2<f32>(f32(dx), f32(dz))) * orders.cell / radius;
                if part == 0 && away < 1.0 {
                    let push = min(strength * (1.0 - away * away), depth[i] * 0.5);
                    owe(i, -push);
                    moved += push;
                } else if away >= 1.0 && away < 2.0 {
                    if part == 0 {
                        ring += 1.0;
                    } else {
                        owe(i, moved / ring);
                    }
                }
            }
        }
        if part == 0 && ring == 0.0 {
            let i = column(at);
            if i >= 0 {
                owe(i, moved);
            }
            return;
        }
    }
}

@compute @workgroup_size(64)
fn fly(@builtin(global_invocation_id) id: vec3<u32>) {
    let slot = id.x;
    if slot >= DROPS || specks[slot].size <= 0.0 {
        return;
    }
    var own = specks[slot];
    // It may still have to wait for its moment at the edge.
    let seconds = orders.seconds - own.waits;
    own.waits = max(-seconds, 0.0);
    if seconds <= 0.0 {
        specks[slot] = own;
        return;
    }
    shuffle(slot, own.at);
    own.age += seconds;
    if own.state > 0.0 {
        own.state += seconds;
    }
    own.speed += own.extra.xyz;
    own.speed.y -= orders.gravity * seconds;
    // Air holds small drops back more than large ones.
    let drag = 0.02 * pow(HEAVY / max(own.size, HEAVY * 0.02), 1.0 / 3.0);
    own.speed /= 1.0 + drag * length(own.speed) * seconds;

    // What it meets on its way. It can go as far as nothing is near.
    let fast = max(length(own.speed), 1e-5);
    let way = own.speed / fast;
    let long = fast * seconds;
    var gone = 0.0;
    var hit = false;
    var normal = vec3<f32>(0.0, 1.0, 0.0);
    for (var i = 0; i < 10; i++) {
        let far = solid(own.at + way * gone) - 0.006;
        if far < 0.002 {
            normal = facing(own.at + way * gone);
            // From inside of something, the way out is free.
            hit = dot(normal, way) < 0.0;
            if !hit {
                gone = long;
            } else if far < -0.004 {
                // Never drawn inside of anything.
                own.at -= normal * max(far, -0.05);
            }
            break;
        }
        gone += max(far, 0.002);
        if gone >= long {
            gone = long;
            break;
        }
    }
    own.at += way * gone;
    if hit {
        let into = -dot(own.speed, normal);
        let slid = own.speed + normal * into;
        own.speed = slid * 0.86 + normal * into * 0.1;
        // Where it has only just left the edge, it runs down the stone.
        if own.state == 0.0 && own.age > 0.05 {
            own.state = seconds;
        }
        if into > 1.6 && own.size > FULL * 0.3 && unit() < 0.5 {
            for (var n = 0; n < 2; n++) {
                let off = spread();
                var part: Speck;
                part.at = own.at;
                part.speed = slid * 0.5 + (normal * between(0.1, 0.4) + off * 0.22) * into;
                part.size = own.size * between(0.05, 0.25);
                part.age = own.age;
                part.state = seconds;
                part.seed = unit();
                if bear(0u, part) {
                    own.size -= part.size;
                }
            }
        }
        if (normal.y > 0.55 && length(own.speed) < 1.4) || own.state > 1.2 {
            land(own.at, own.size);
            specks[slot].size = 0.0;
            return;
        }
    }

    let i = column(own.at.xz);
    let is_wet = i >= 0 && depth[max(i, 0)] > DRY;
    let level = ground[max(i, 0)].x + depth[max(i, 0)];
    if !is_wet || own.at.y > level {
        if own.age > 4.0 || own.at.y < orders.solid_low.y - 0.5 {
            land(own.at, own.size);
            own.size = 0.0;
        }
        specks[slot] = own;
        return;
    }

    // Into the water.
    land(own.at, own.size);
    specks[slot].size = 0.0;
    let full = own.size / HEAVY;
    let hard = length(own.speed);
    let surface = vec3<f32>(own.at.x, level, own.at.z);
    if unit() < 0.2 * full {
        splash(surface.xz, 0.08, min(hard * 0.0007, 0.005));
    }
    for (var count = full * min(hard / 3.5, 1.6) * 0.9; count > 0.0; count -= 1.0) {
        if unit() < count {
            let small = unit();
            var bubble: Speck;
            bubble.at = surface - vec3<f32>(0.0, 0.02, 0.0);
            bubble.speed = own.speed * between(0.2, 0.75) + spread() * hard * 0.16;
            bubble.size = 0.004 + 0.016 * small * small * small;
            bubble.lasts = 0.15 + 1.9 * unit() * unit();
            bubble.seed = unit();
            bear(1u, bubble);
        }
    }
    // A few drops jump out again, if there is enough water for them.
    if hard > 1.8 && unit() < 0.3 * full {
        let off = spread();
        var jump: Speck;
        jump.at = surface + vec3<f32>(0.0, 0.01, 0.0);
        jump.speed = vec3<f32>(off.x * 0.35, 0.2 + 0.22 * abs(off.y), off.z * 0.35) * hard;
        jump.size = HEAVY * between(0.02, 0.1);
        jump.state = seconds;
        jump.seed = unit();
        let deep = jump.size * volume_to_depth();
        if depth[i] > deep * 2.0 + FILM && bear(0u, jump) {
            owe(i, -deep);
        }
    }
    // The finest drops hang in the air where water lands.
    if unit() < 0.0035 * full * hard {
        let off = spread();
        var mist: Speck;
        mist.at = surface + vec3<f32>(0.0, 0.06, 0.0) + off * 0.08;
        mist.speed = vec3<f32>(own.speed.x, 0.5, own.speed.z) * 0.4 + off * 0.25;
        mist.size = 0.13;
        mist.lasts = between(1.2, 3.0);
        mist.state = 0.075;
        mist.seed = off.x * 20.0;
        mist.extra = vec4<f32>(1.0);
        bear(2u, mist);
    }
}

// Gives everything new a place in the list.
@compute @workgroup_size(64)
fn place(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= BORN_ALL {
        return;
    }
    let kind = select(select(0u, 1u, i >= BORN_FIRST[1]), 2u, i >= BORN_FIRST[2]);
    let own = i - BORN_FIRST[kind];
    if own >= min(atomicLoad(&counts.born[kind]), BORN[kind]) {
        return;
    }
    if own < atomicLoad(&counts.free[kind]) {
        specks[places[FIRST[kind] + own]] = born[i];
    } else if kind == 0u {
        land(born[i].at, born[i].size);
    }
}

@compute @workgroup_size(1)
fn ready() {
    for (var kind = 0u; kind < 3u; kind++) {
        atomicStore(&counts.born[kind], 0u);
    }
}

// ---- Once for a picture, after the drops

@compute @workgroup_size(64)
fn rise(@builtin(global_invocation_id) id: vec3<u32>) {
    let slot = FIRST_BUBBLE + id.x;
    if id.x >= BUBBLES || specks[slot].size <= 0.0 {
        return;
    }
    var own = specks[slot];
    let i = column(own.at.xz);
    if i < 0 || depth[max(i, 0)] <= DRY {
        specks[slot].size = 0.0;
        return;
    }
    let seconds = orders.picture;
    let level = ground[i].x + depth[i];
    let flow = vec3<f32>(drawn[i].flow.x, 0.0, drawn[i].flow.y);
    if own.state > 0.5 {
        own.lasts -= seconds;
        own.at += flow * seconds;
        own.at.y = level + own.size * 0.2;
        if own.lasts <= 0.0 {
            own.size = 0.0;
        }
        specks[slot] = own;
        return;
    }
    // Large ones rise faster, and all of them waver.
    let lift = 0.55 + 1.5 * sqrt(own.size / 0.02);
    let phase = own.lasts * 40.0 + orders.clock * 9.0;
    let waver = vec3<f32>(sin(phase), 0.0, cos(phase * 1.3)) * 0.12;
    let wanted = flow + waver + vec3<f32>(0.0, lift, 0.0);
    own.speed += (wanted - own.speed) * (1.0 - exp(-5.5 * seconds));
    own.at += own.speed * seconds;
    // Not into the ground, a stone or a fish.
    let far = solid(own.at) - own.size;
    if far < 0.0 {
        let normal = facing(own.at);
        own.at -= normal * max(far, -0.08);
        own.speed -= normal * min(dot(own.speed, normal), 0.0);
    }
    if own.at.y > level - own.size {
        own.state = 1.0;
        // The finest ones are only seen as white water.
        atomicAdd(&columns[i].air, u32(0.05 * FINE));
    }
    specks[slot] = own;
}

fn crowd_cell(at: vec3<f32>, x: i32, z: i32) -> u32 {
    let cell = vec2<i32>(floor(at.xz / 0.5)) + vec2<i32>(x, z);
    return number_of(vec3<i32>(cell.x, 0, cell.y));
}

// How thick the fog lies in every place.
@compute @workgroup_size(64)
fn crowd(@builtin(global_invocation_id) id: vec3<u32>) {
    let own = specks[FIRST_PUFF + id.x];
    if own.size > 0.0 {
        atomicAdd(&cells[crowd_cell(own.at, 0, 0)], u32(own.state * COARSE));
    }
}

fn much(at: vec3<f32>, x: i32, z: i32) -> f32 {
    return f32(atomicLoad(&cells[crowd_cell(at, x, z)])) / COARSE;
}

@compute @workgroup_size(64)
fn drift(@builtin(global_invocation_id) id: vec3<u32>) {
    let slot = FIRST_PUFF + id.x;
    if specks[slot].size <= 0.0 {
        return;
    }
    var own = specks[slot];
    let seconds = orders.picture;
    let clock = orders.clock;
    own.age += seconds;
    // Which way the ground or the water leads down.
    let step = 0.09;
    var slope = vec2<f32>(
        top(own.at.xz - vec2<f32>(step, 0.0)) - top(own.at.xz + vec2<f32>(step, 0.0)),
        top(own.at.xz - vec2<f32>(0.0, step)) - top(own.at.xz + vec2<f32>(0.0, step)),
    ) / (2.0 * step);
    slope *= min(1.0, 1.5 / max(length(slope), 1e-5));
    // The air slows a puff down, and slow turning currents carry it on.
    let at = own.at;
    let swirl = vec3<f32>(
        sin(at.z * 1.7 + clock * 0.31 + own.seed) + cos(at.y * 2.3 - clock * 0.4),
        sin(at.x * 1.9 + clock * 0.27 + own.seed) * 0.35,
        cos(at.x * 1.5 - clock * 0.23) + sin(at.y * 2.1 + own.seed),
    ) * 0.09;
    let rest = top(at.xz) + own.size * 0.28;
    let near = clamp(1.0 - max(at.y - rest, 0.0) / 0.4, 0.0, 1.0);
    // Where fog lies thick, it spreads.
    var apart = vec3<f32>(much(at, -1, 0) - much(at, 1, 0), 0.0, much(at, 0, -1) - much(at, 0, 1)) * 0.5;
    apart *= min(1.0, 0.6 / max(length(apart), 1e-5));
    let wanted = swirl + (vec3<f32>(slope.x, 0.0, slope.y) * 0.5 + apart) * near - vec3<f32>(0.0, 0.28 * (1.0 - near), 0.0);
    own.speed += (wanted - own.speed) * (1.0 - exp(-1.7 * seconds));
    own.at += own.speed * seconds;
    if own.at.y < rest {
        own.at.y += (rest - own.at.y) * min(6.0 * seconds, 1.0);
        own.speed.y = max(own.speed.y, 0.0);
    }
    // It flows around stones, wood and animals, and stays inside the glass.
    let far = solid(own.at) - 0.12;
    if far < 0.0 {
        let normal = facing(own.at);
        own.at -= normal * far * min(8.0 * seconds, 1.0);
        own.speed -= normal * min(dot(own.speed, normal), 0.0);
    }
    own.size += seconds * (0.05 + 0.16 * exp(-own.age));
    if own.age >= own.lasts {
        own.size = 0.0;
    }
    specks[slot] = own;
}

fn farness(i: u32) -> f32 {
    let own = specks[FIRST_PUFF + i];
    return select(-1.0, distance(own.at, orders.eye), own.size > 0.0);
}

// Puts the puffs in order, from far to near.
@compute @workgroup_size(64)
fn sort(@builtin(global_invocation_id) id: vec3<u32>) {
    let own = farness(id.x);
    var before = 0u;
    for (var i = 0u; i < PUFFS; i++) {
        let other = farness(i);
        if other > own || (other == own && i < id.x) {
            before++;
        }
    }
    places[FIRST_PUFF + before] = FIRST_PUFF + id.x;
}

// The pool gets back what it is owed.
@compute @workgroup_size(8, 8)
fn soak(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= orders.wide) {
        return;
    }
    let i = id.y * orders.wide.x + id.x;
    let water = f32(atomicExchange(&columns[i].water, 0)) / FINE;
    let air = f32(atomicExchange(&columns[i].air, 0u)) / FINE;
    atomicStore(&columns[i].edge, 0u);
    depth[i] = max(depth[i] + water, 0.0);
    kept[i].next_air = min(kept[i].next_air + air, 1.0);
    atomicAdd(&counts.aloft, u32(round(columns[i].due * volume_to_depth() * COARSE)));
}

@compute @workgroup_size(64)
fn weigh(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= SPECKS || specks[i].size <= 0.0 {
        return;
    }
    if i < DROPS {
        atomicAdd(&counts.aloft, u32(round(specks[i].size * volume_to_depth() * COARSE)));
        atomicAdd(&counts.seen[0], 1u);
    } else {
        atomicAdd(&counts.seen[select(1u, 2u, i >= FIRST_PUFF)], 1u);
    }
}

// The processor hears how much is in the air, after the picture's number.
@compute @workgroup_size(1)
fn tell() {
    told[1] = f32(atomicLoad(&counts.aloft)) / COARSE;
    for (var i = 0u; i < 4u; i++) {
        told[2u + i] = f32(atomicLoad(&counts.seen[i]));
    }
}
