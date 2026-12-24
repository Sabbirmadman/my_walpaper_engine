//! One moment of the whole tank: water runs, animals decide, things fall, and
//! what changed is drawn again.

use bevy::{
    camera::visibility::NoFrustumCulling, light::NotShadowCaster, platform::collections::HashMap, prelude::*,
};

use crate::{
    materials::{SurfaceMaterial, WaterMaterial},
    physics::{Loose, Physics},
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
    let seconds = time.delta_secs().min(0.05);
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
    let steps = (seconds * 60.0).round().clamp(1.0, 6.0);
    let part = seconds / steps;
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
        times::part("physics", || physics.step(part));
        for (_, roamer) in &roamers {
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
            *place = roamer.shown(physics, *place, seconds);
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

/// Water carries what lies in it, and slows it down.
fn float(physics: &mut Physics, pool: &mut Pool, stone: &Loose) {
    let gravity = physics.gravity();
    let body = physics.body_mut(stone.body);
    if body.is_sleeping() {
        return;
    }
    let half = stone.volume.cbrt() * 0.5;
    let (at, speed) = (body.translation(), body.linvel());
    let part = sunk(pool, at, half);
    body.reset_forces(false);
    if part == 0.0 {
        return;
    }
    let flow = pool.flow(at.x, at.z);
    // Ripples don't move stones, a current does.
    let flow = if flow.length() < 0.25 { Vec2::ZERO } else { flow };
    let drag = (Vec3::new(flow.x, 0.0, flow.y) - speed) * 6.0;
    body.add_force((Vec3::Y * gravity + drag) * stone.volume * part, false);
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
