//! One moment of the whole tank: water runs, animals decide, things fall, and
//! what changed is drawn again.

use bevy::{
    camera::visibility::NoFrustumCulling, light::NotShadowCaster, platform::collections::HashMap, prelude::*,
};

use crate::{
    materials::{SurfaceMaterial, WaterMaterial},
    physics::{Loose, Physics},
    player::Player,
    relief::Relief,
    roam::{Around, Roamer},
    soil::Soil,
    times,
    water::Pool,
    world::{
        PartOfScene,
        shelf::{self, Shelf},
    },
};

/// The drawn pieces of the ground and the water in it.
#[derive(Resource, Default)]
pub struct Drawn {
    pub soil: Handle<SurfaceMaterial>,
    pub water: Handle<WaterMaterial>,
    pub surface: Option<Handle<Mesh>>,
    chunks: HashMap<UVec3, Entity>,
    burrow: Option<Entity>,
}

/// What a hand or a tool does to the tank.
#[derive(Clone, Copy, Debug)]
pub enum Deed {
    Dig { at: Vec3, radius: f32 },
    Pile { at: Vec3, radius: f32 },
    Pour { at: Vec3, amount: f32 },
}

#[derive(Resource, Default)]
pub struct Deeds(pub Vec<Deed>);

pub struct NaturePlugin;

impl Plugin for NaturePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Pool>()
            .init_resource::<Drawn>()
            .init_resource::<Deeds>()
            .add_systems(Update, (carry_out, live, (draw, ride)).chain());
    }
}

/// Lies on the water, held by a stem.
#[derive(Component)]
pub struct Afloat {
    home: Transform,
    reach: f32,
    /// How far it can drift before it touches something.
    room: f32,
    /// How far it has drifted from above its root, and how fast it goes.
    off: Vec2,
    speed: Vec2,
    up: Vec3,
}

impl Afloat {
    pub fn new(home: Transform, reach: f32, room: f32) -> Self {
        Self { home, reach, room, off: Vec2::ZERO, speed: Vec2::ZERO, up: Vec3::Y }
    }
}

/// Leaves and flowers go up and down with the water, lean with its waves, and
/// drift until the stem holds them.
fn ride(time: Res<Time>, pool: Res<Pool>, mut all: Query<(&mut Transform, &mut Afloat)>) {
    let seconds = time.delta_secs().min(0.1);
    if seconds <= 0.0 {
        return;
    }
    for (mut place, mut own) in &mut all {
        let home = own.home.translation.xz();
        let at = home + own.off;
        let reach = own.reach * 0.6;
        let [east, west, south, north] = [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y].map(|way| {
            let there = at + way * reach;
            pool.level(there.x, there.y)
        });
        let Some(middle) = pool.level(at.x, at.y) else {
            // Left behind by the water, it lies on the bottom.
            if let Some(floor) = pool.floor_at(at.x, at.y) {
                place.translation.y += (floor + 0.01 - place.translation.y) * (seconds * 4.0).min(1.0);
            }
            continue;
        };
        let level = |side: Option<f32>| side.unwrap_or(middle);
        let slope = Vec3::new(level(west) - level(east), 2.0 * reach.max(0.01), level(north) - level(south));
        let part = 1.0 - (-6.0 * seconds).exp();
        own.up = own.up.lerp(slope.normalize(), part).normalize();
        let pull = (pool.flow(at.x, at.y) - own.speed) * 2.0 - own.off * 5.0;
        own.speed += pull * seconds;
        own.off = (own.off + own.speed * seconds).clamp_length_max(own.room);
        // As high as the water under all of it, not only under its middle.
        let height = (middle * 2.0 + level(east) + level(west) + level(south) + level(north)) / 6.0;
        place.translation.x = home.x + own.off.x;
        place.translation.z = home.y + own.off.y;
        place.translation.y += (height + 0.006 - place.translation.y) * (1.0 - (-18.0 * seconds).exp());
        place.rotation = Quat::from_rotation_arc(Vec3::Y, own.up) * own.home.rotation;
    }
}

fn carry_out(
    mut deeds: ResMut<Deeds>,
    mut pool: ResMut<Pool>,
    soil: Option<ResMut<Soil>>,
    physics: Option<ResMut<Physics>>,
    mut relief: Option<ResMut<Relief>>,
) {
    if deeds.0.is_empty() {
        return;
    }
    let mut soil = soil;
    for deed in deeds.0.drain(..) {
        if let (Deed::Dig { at, radius } | Deed::Pile { at, radius }, Some(relief)) = (deed, &mut relief) {
            relief.stale.push((at, radius));
        }
        match deed {
            Deed::Dig { at, radius } => {
                if let Some(soil) = &mut soil {
                    soil.dig(at, radius, false);
                }
            }
            Deed::Pile { at, radius } => {
                if let Some(soil) = &mut soil {
                    soil.pile(at, radius);
                }
            }
            Deed::Pour { at, amount } => pool.pour(at.x, at.z, amount),
        }
    }
    if let (Some(soil), Some(mut physics)) = (soil, physics) {
        physics.follow(&soil);
    }
}

/// How much of it a body has below the water, from 0 to 1.
fn sunk(pool: &Pool, at: Vec3, half: f32) -> f32 {
    pool.level(at.x, at.z).map_or(0.0, |level| ((level - at.y + half) / (2.0 * half)).clamp(0.0, 1.0))
}

pub fn live(
    time: Res<Time>,
    physics: Option<ResMut<Physics>>,
    soil: Option<Res<Soil>>,
    mut pool: ResMut<Pool>,
    mut roamers: Query<(&mut Transform, &mut Roamer)>,
    mut loose: Query<(&mut Transform, &Loose), Without<Roamer>>,
    player: Option<ResMut<Player>>,
    mut checked: Local<f32>,
) {
    let seconds = time.delta_secs().min(0.1);
    if seconds <= 0.0 {
        return;
    }
    let soil = soil.as_deref();
    times::part("water", || pool.step(seconds, soil));
    let Some(mut physics) = physics else { return };
    let physics = &mut *physics;
    let mut player = player;
    let steps = (seconds * 60.0).round().clamp(1.0, 6.0);
    let part = seconds / steps;
    for (_, mut roamer) in &mut roamers {
        roamer.senses.forget();
    }
    for _ in 0..steps as u32 {
        let mut around = Around { physics, soil, pool: &mut pool };
        times::part("animals", || {
            for (_, mut roamer) in &mut roamers {
                roamer.act(&mut around, part);
            }
        });
        for (_, stone) in &loose {
            float(around.physics, around.pool, stone);
        }
        if let Some(player) = &mut player {
            player.act(physics, &mut pool, part);
        }
        times::part("physics", || physics.step(part));
        if let Some(player) = &mut player {
            player.stay_above(physics, soil);
        }
        for (_, mut roamer) in roamers.iter_mut().filter(|(_, roamer)| !roamer.is_away()) {
            // Only this changes on it, which nothing else watches.
            roamer.bypass_change_detection().feel(physics, &pool, part);
            physics.keep_in(roamer.body, roamer.half());
            if let Some(soil) = soil {
                roamer.stay_put(physics, soil);
            }
        }
    }
    *checked += seconds;
    if crate::times::wanted() && *checked > 1.5 {
        *checked = 0.0;
        eprintln!("@time {}", physics.audit());
    }
    times::part("standing", || {
        for (mut place, roamer) in &mut roamers {
            // Written only when it moves, as all of its joints move with it.
            place.set_if_neq(roamer.shown(physics, *place, seconds));
        }
    });
    for (mut place, stone) in &mut loose {
        let body = physics.body(stone.body);
        // Those that came to rest before anything was drawn have moved as well.
        if !body.is_sleeping() || place.translation != body.translation() {
            place.translation = body.translation();
            place.rotation = *body.rotation();
        }
    }
}

/// How well stones hold on to what they lie on.
const HOLD: f32 = 0.9;

/// Whether the water lifts a stone, or pushes it harder than it can hold on.
fn is_carried(pool: &Pool, stone: &Loose, at: Vec3, weight: f32, gravity: f32) -> bool {
    let part = sunk(pool, at, stone.volume.cbrt() * 0.5);
    if part == 0.0 {
        return false;
    }
    let left = weight - gravity * stone.volume * part;
    current(pool, at).length() * DRAG * stone.volume * part > left * HOLD
}

/// How hard water pushes for each of its speed.
const DRAG: f32 = 6.0;

/// Ripples don't move stones, a current does.
fn current(pool: &Pool, at: Vec3) -> Vec2 {
    let flow = pool.flow(at.x, at.z);
    if flow.length() < 0.25 { Vec2::ZERO } else { flow }
}

/// Water carries what lies in it, and slows it down.
fn float(physics: &mut Physics, pool: &mut Pool, stone: &Loose) {
    let gravity = physics.gravity();
    let body = physics.body(stone.body);
    if body.is_sleeping() && !is_carried(pool, stone, body.translation(), body.mass() * gravity, gravity) {
        return;
    }
    let body = physics.body_mut(stone.body);
    body.wake_up(false);
    let half = stone.volume.cbrt() * 0.5;
    let (at, speed) = (body.translation(), body.linvel());
    let part = sunk(pool, at, half);
    body.reset_forces(false);
    body.reset_torques(false);
    if part == 0.0 {
        return;
    }
    let flow = current(pool, at);
    let drag = (Vec3::new(flow.x, 0.0, flow.y) - speed) * DRAG;
    body.add_force((Vec3::Y * gravity + drag) * stone.volume * part, false);
    // It also slows down turning, or a pebble would spin on its tip for ever.
    body.add_torque(-body.angvel() * DRAG * stone.volume * half * half * part, false);
    if part < 1.0 && speed.y < -0.6 {
        pool.splash(at.x, at.z, half.max(0.03) * 1.5, (speed.length() * 0.006).min(0.03));
    }
}

/// Draws the ground and the water again where they changed.
fn draw(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut drawn: ResMut<Drawn>,
    soil: Option<ResMut<Soil>>,
    mut pool: ResMut<Pool>,
    shelf: Option<ResMut<Shelf>>,
    mut wait: Local<u32>,
) {
    let (Some(mut soil), Some(mut shelf)) = (soil, shelf) else { return };
    if soil.has_changes() {
        for (chunk, mesh) in soil.changes() {
            let old = drawn.chunks.remove(&chunk);
            match mesh {
                Some(mesh) => {
                    let entity = if let Some(old) = old {
                        // Kept, so that it doesn't blink while the new one is prepared.
                        commands.entity(old).insert(Mesh3d(meshes.add(mesh))).id()
                    } else {
                        let print = shelf::print_of(&mesh);
                        let mesh = Mesh3d(shelf.mesh(&mut meshes, print, mesh));
                        let look = MeshMaterial3d(drawn.soil.clone());
                        commands.spawn((PartOfScene, mesh, look, Transform::default())).id()
                    };
                    drawn.chunks.insert(chunk, entity);
                }
                None => {
                    if let Some(old) = old {
                        commands.entity(old).despawn();
                    }
                }
            }
        }
    }
    *wait += 1;
    if (*wait).is_multiple_of(3)
        && let Some(mesh) = pool.burrow.changed_mesh(&soil)
    {
        let old = drawn.burrow.take();
        match (mesh, old) {
            (Some(mesh), Some(old)) => {
                commands.entity(old).insert(Mesh3d(meshes.add(mesh)));
                drawn.burrow = Some(old);
            }
            (Some(mesh), None) => {
                let look = MeshMaterial3d(drawn.water.clone());
                let parts = (PartOfScene, Mesh3d(meshes.add(mesh)), look, NotShadowCaster, NoFrustumCulling);
                drawn.burrow = Some(commands.spawn(parts).id());
            }
            (None, Some(old)) => commands.entity(old).despawn(),
            (None, None) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use rapier3d::prelude::RigidBodyHandle;

    use super::*;
    use crate::{
        relief::{AT_ONCE, Relief},
        scene::Terrain,
        water::Basin,
    };

    /// A heavy stone on a slope of pebbles, all under water.
    fn bed() -> (Physics, Soil, Pool, Vec<Loose>) {
        let terrain = Terrain {
            size: [4.0, 2.0],
            round: false,
            height: 0.3,
            hills: vec![],
            streams: vec![],
            shelves: vec![],
            rough: 0.05,
            seed: 1,
        };
        let soil = Soil::new("ground", &terrain, Vec3::ZERO);
        let mut physics = Physics::new(30.0);
        physics.follow(&soil);
        let basin = Basin {
            middle: Vec3::ZERO,
            size: Vec3::new(3.98, 1.5, 1.98),
            round: false,
            springs: &[],
            pump: None,
            gravity: 30.0,
        };
        let pool = Pool::new(&basin, Some(&soil), |_| None);
        let mut stones = Vec::new();
        for i in 0..61_u32 {
            let half = if i == 60 { 0.3 } else { 0.04 };
            let corners: Vec<_> = (0..24)
                .map(|k| {
                    let k = (k + i * 7) as f32;
                    Vec3::new((k * 2.4).sin(), (k * 1.7).cos() * 0.7, (k * 0.9).sin()).normalize() * half
                })
                .collect();
            let at = if i == 60 {
                Vec3::new(0.0, 0.8, 0.0)
            } else {
                Vec3::new(
                    (i % 10) as f32 * 0.09 - 0.4,
                    0.4 + (i / 30) as f32 * 0.09,
                    (i / 10 % 3) as f32 * 0.09 - 0.1,
                )
            };
            stones
                .push(crate::world::loose(&mut physics, &corners, Transform::from_translation(at)).unwrap());
        }
        (physics, soil, pool, stones)
    }

    fn run(physics: &mut Physics, pool: &mut Pool, stones: &[Loose], seconds: f32) {
        for _ in 0..(seconds * 60.0) as u32 {
            for stone in stones {
                float(physics, pool, stone);
            }
            physics.step(1.0 / 60.0);
        }
    }

    #[test]
    fn stones_under_water_come_to_rest_and_a_push_wakes_them() {
        let (mut physics, soil, mut pool, stones) = bed();
        assert!(pool.level(0.0, 0.0).is_some_and(|level| level > 1.0), "there is no water over them");
        let (mut map, _) = Relief::new(&pool, &physics, Some(&soil));
        let mut most = 0;
        for _ in 0..100 {
            run(&mut physics, &mut pool, &stones, 0.1);
            let patches = map.changes(&physics, Some(&soil));
            most = most.max(patches.iter().map(|patch| patch.size.element_product()).sum::<u32>());
        }
        assert!((1..=AT_ONCE).contains(&most), "{most} distances for one picture");
        assert!(physics.at_rest(), "they still move after ten seconds");
        for stone in &stones {
            let at = physics.body(stone.body).translation();
            assert!(at.y > soil.height(at.x, at.z) - 0.02, "one sank into the ground at {at}");
        }

        let heavy = stones.last().unwrap().body;
        let before = physics.body(heavy).translation();
        physics.body_mut(heavy).set_linvel(Vec3::new(3.0, 1.0, 0.0), true);
        run(&mut physics, &mut pool, &stones, 0.5);
        let pushed = physics.body(heavy).translation().distance(before);
        assert!(pushed > 0.2, "it was stopped after {pushed}");
        run(&mut physics, &mut pool, &stones, 10.0);
        assert!(physics.at_rest(), "they still move ten seconds after the push");
    }

    #[test]
    fn water_carries_only_what_it_can_move() {
        let (_, _, pool, _) = bed();
        let at = Vec3::new(0.0, 0.6, 0.0);
        let stone = Loose { body: RigidBodyHandle::invalid(), volume: 0.01 };
        assert!(!is_carried(&pool, &stone, at, 0.01 * 2.5 * 30.0, 30.0), "a stone floats");
        assert!(is_carried(&pool, &stone, at, 0.01 * 0.6 * 30.0, 30.0), "wood doesn't");
        assert!(
            !is_carried(&pool, &stone, at.with_y(3.0), 0.01 * 0.6 * 30.0, 30.0),
            "there is no water there"
        );
    }

    #[test]
    fn a_stone_falls_as_fast_however_many_pictures_there_are() {
        let after = |pictures: u32, seconds: f32| {
            let mut physics = Physics::new(9.81);
            // As thin as the ground of a small tank, and it falls from high up.
            physics.add_box(Transform::from_xyz(0.0, -0.02, 0.0), Vec3::new(2.0, 0.02, 2.0));
            let corners: Vec<_> = (0..8)
                .map(|i| Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2 & 1) as f32) * 0.06 - 0.03)
                .collect();
            let body = physics.add_loose(&corners, Transform::from_xyz(0.0, 3.0, 0.0), 2.5).unwrap();
            let mut app = App::new();
            app.insert_resource(physics).init_resource::<Pool>().init_resource::<Time>();
            app.add_systems(Update, live);
            let stone =
                app.world_mut().spawn((Transform::default(), Loose { body, volume: 0.06_f32.powi(3) })).id();
            for _ in 0..(seconds * pictures as f32).round() as u32 {
                let step = Duration::from_secs_f64(1.0 / f64::from(pictures));
                app.world_mut().resource_mut::<Time>().advance_by(step);
                app.update();
            }
            app.world().get::<Transform>(stone).unwrap().translation.y
        };
        for pictures in [15, 24, 30, 60, 120] {
            let falling = after(pictures, 2.0 / 3.0);
            assert!((falling - after(60, 2.0 / 3.0)).abs() < 0.06, "at {falling} with {pictures}");
            let lies = after(pictures, 3.0);
            assert!((lies - 0.03).abs() < 0.01, "ends at {lies} with {pictures}");
        }
    }
}
