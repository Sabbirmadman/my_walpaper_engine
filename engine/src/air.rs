//! Fog from misters, and the drops and spray that fly off falling water.
//!
//! Every puff and drop is a small thing of its own that gravity, the air and
//! the ground act on. Fog is heavier than air: it sinks, runs downhill, lies on
//! the water and thins out.

use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::{Indices, MeshVertexBufferLayoutRef},
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::render_resource::{
        AsBindGroup, PrimitiveTopology, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};

use crate::{
    nature,
    physics::Physics,
    scene::{self, Object, Scene, Shape},
    shapes::Random,
    soil::Soil,
    water::{Pool, Strand},
};

const MOST_PUFFS: usize = 420;
const MOST_DROPS: usize = 700;
/// Pieces of falling water.
const MOST_PIECES: usize = 1600;

pub struct AirPlugin;

impl Plugin for AirPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "air.wesl");
        app.add_plugins(MaterialPlugin::<AirMaterial>::default())
            .add_systems(Startup, prepare)
            .add_systems(Update, (drift.after(nature::live), draw).chain().run_if(resource_exists::<Air>));
    }
}

/// Matches `Air` in air.wesl.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct AirMaterial {
    /// The walls that keep it in: lowest corner, then highest.
    #[uniform(0)]
    low: Vec4,
    #[uniform(1)]
    high: Vec4,
}

impl Material for AirMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://terrarium_engine/air.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // Falling water is seen from both sides.
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

struct Puff {
    at: Vec3,
    speed: Vec3,
    age: f32,
    lasts: f32,
    size: f32,
    thick: f32,
    tint: Vec3,
    seed: f32,
}

struct Drop {
    at: Vec3,
    speed: Vec3,
    age: f32,
    size: f32,
}

struct Blower {
    at: Vec3,
    way: Vec3,
    mister: scene::Mister,
    /// Part of a puff that is waiting to come out.
    due: f32,
}

#[derive(Resource)]
pub struct Air {
    puffs: Vec<Puff>,
    drops: Vec<Drop>,
    blowers: Vec<Blower>,
    strands: Vec<Strand>,
    random: Random,
    /// Light that comes from everywhere.
    around: f32,
    clock: f32,
}

impl Air {
    pub fn new(around: f32) -> Self {
        Self {
            puffs: Vec::new(),
            drops: Vec::new(),
            blowers: Vec::new(),
            strands: Vec::new(),
            random: Random::new(71),
            around,
            clock: 0.0,
        }
    }

    pub fn add_misters(&mut self, scene: &Scene, place: impl Fn(&Object) -> Vec3) {
        for object in &scene.objects {
            let Shape::Mister(mister) = &object.shape else { continue };
            let turn = object.rotation * std::f32::consts::PI / 180.0;
            let way = Quat::from_euler(EulerRot::YXZ, turn.y, turn.x, turn.z) * Vec3::Y;
            let mouth = place(object) + way * 0.24 * Vec3::from(object.scale).y;
            self.blowers.push(Blower { at: mouth, way, mister: mister.clone(), due: 0.0 });
        }
    }

    fn spread(&mut self) -> Vec3 {
        Vec3::from_array(std::array::from_fn(|_| self.random.between(-1.0, 1.0)))
    }

    /// Fog comes out of the misters.
    fn blow(&mut self, seconds: f32) {
        self.clock += seconds;
        for i in 0..self.blowers.len() {
            let Blower { at, way, mister, .. } = &self.blowers[i];
            let (at, way, mister) = (*at, *way, mister.clone());
            if let Some([runs, rests]) = mister.runs
                && self.clock % (runs + rests).max(0.1) > runs
            {
                continue;
            }
            self.blowers[i].due += seconds * 11.0 * mister.amount.clamp(0.0, 4.0);
            while self.blowers[i].due > 1.0 {
                self.blowers[i].due -= 1.0;
                if self.puffs.len() >= MOST_PUFFS {
                    continue;
                }
                let speed = way * 2.6 * mister.speed + self.spread() * 0.7 * mister.speed;
                let lasts = mister.lasts.max(0.5) * self.random.between(0.7, 1.3);
                let puff = Puff {
                    at: at + self.spread() * 0.02,
                    speed,
                    age: 0.0,
                    lasts,
                    size: 0.1,
                    thick: self.random.between(0.05, 0.11),
                    tint: mister.color.0.to_vec3(),
                    seed: self.random.unit() * 40.0,
                };
                self.puffs.push(puff);
            }
        }
    }

    /// Drops tear off where water falls, and the finest hang in the air.
    fn tear(&mut self, pool: &Pool, seconds: f32) {
        for (at, speed, amount) in pool.falls() {
            let wanted = (amount * 2600.0).min(26.0) * seconds;
            let mut count = wanted as u32;
            count += u32::from(self.random.unit() < wanted.fract());
            for _ in 0..count {
                let off = self.spread();
                if self.drops.len() < MOST_DROPS {
                    let along = Vec3::new(speed.x, 0.0, speed.y) * self.random.between(0.7, 1.35);
                    self.drops.push(Drop {
                        at: at + off * 0.03,
                        speed: along + Vec3::new(off.x, off.y.abs() * 1.4, off.z) * 0.35,
                        age: 0.0,
                        size: self.random.between(0.004, 0.011),
                    });
                }
                if self.puffs.len() < MOST_PUFFS && self.random.unit() < 0.02 {
                    let lasts = self.random.between(1.5, 3.5);
                    let off = self.spread();
                    self.puffs.push(Puff {
                        at: at + off * 0.08,
                        speed: Vec3::new(speed.x * 0.3, 0.1, speed.y * 0.3) + off * 0.15,
                        age: 0.0,
                        lasts,
                        size: 0.16,
                        thick: 0.06,
                        tint: Vec3::ONE,
                        seed: off.x * 20.0,
                    });
                }
            }
        }
    }
}

impl Air {
    /// Where falling water lands, it churns, throws up drops and sends out mist.
    fn land(&mut self, pool: &mut Pool, seconds: f32) {
        let mut ends = Vec::new();
        for strand in &self.strands {
            if let [.., (before, then), (at, time)] = strand.path[..] {
                let way = (at - before) / (time - then).max(1e-3);
                ends.push((at, way, strand.amount));
            }
        }
        for (at, way, amount) in ends {
            for off in [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y] {
                pool.stir(at.x + off.x * 0.06, at.z + off.y * 0.06, amount * seconds * 5.0);
            }
            let hard = way.y.abs().min(9.0);
            if self.random.unit() < amount * hard * 2.0 * seconds {
                pool.splash(at.x, at.z, 0.09, 0.004);
            }
            if self.random.unit() < amount * hard * 3.2 * seconds && self.drops.len() < MOST_DROPS {
                let (off, up) = (self.spread(), hard * self.random.between(0.12, 0.42));
                self.drops.push(Drop {
                    at: at + Vec3::new(off.x * 0.05, 0.04, off.z * 0.05),
                    speed: Vec3::new(off.x * up * 0.6 + way.x * 0.3, up, off.z * up * 0.6 + way.z * 0.3),
                    age: 0.0,
                    size: self.random.between(0.004, 0.01),
                });
            }
            if self.random.unit() < amount * hard * 0.11 * seconds && self.puffs.len() < MOST_PUFFS {
                let off = self.spread();
                self.puffs.push(Puff {
                    at: at + Vec3::new(off.x * 0.1, 0.08, off.z * 0.1),
                    speed: Vec3::new(way.x * 0.5 + off.x * 0.4, 0.5, way.z * 0.5 + off.z * 0.4),
                    age: 0.0,
                    lasts: self.random.between(1.2, 2.8),
                    size: 0.13,
                    thick: 0.09,
                    tint: Vec3::ONE,
                    seed: off.x * 20.0,
                });
            }
        }
    }
}

/// How high the ground or the water stands, and which way it leads down.
fn floor(pool: &Pool, soil: Option<&Soil>, at: Vec3) -> (f32, Vec2) {
    let height = |x: f32, z: f32| {
        let ground = soil.map_or(0.0, |soil| soil.height(x, z));
        pool.top(x, z).map_or(ground, |top| top.max(ground))
    };
    let step = 0.09;
    let slope = Vec2::new(
        height(at.x - step, at.z) - height(at.x + step, at.z),
        height(at.x, at.z - step) - height(at.x, at.z + step),
    ) / (2.0 * step);
    (height(at.x, at.z), slope.clamp_length_max(1.5))
}

fn drift(
    mut air: ResMut<Air>,
    mut pool: ResMut<Pool>,
    soil: Option<Res<Soil>>,
    physics: Option<Res<Physics>>,
    time: Res<Time>,
) {
    let seconds = time.delta_secs().min(0.05);
    if seconds <= 0.0 {
        return;
    }
    let (soil, gravity) = (soil.as_deref(), physics.map_or(30.0, |physics| physics.gravity()));
    air.blow(seconds);
    air.tear(&pool, seconds);
    air.strands = pool.strands();
    air.land(&mut pool, seconds);
    let (walls, clock) = (pool.walls(), air.clock);
    let inside = |at: &mut Vec3, room: f32| {
        if let Some(walls) = walls {
            let (low, high) = (walls.xy() + room, walls.zw() - room);
            let kept = at.xz().clamp(low.min(high), high.max(low));
            let hit = kept != at.xz();
            (at.x, at.z) = (kept.x, kept.y);
            return hit;
        }
        false
    };

    // Where fog lies thick, it spreads.
    let mut thick = bevy::platform::collections::HashMap::<IVec2, f32>::default();
    let place = |at: Vec3| (at.xz() / 0.5).floor().as_ivec2();
    for puff in &air.puffs {
        *thick.entry(place(puff.at)).or_default() += puff.thick;
    }
    let crowd = |at: Vec3| {
        let much = |x, z| thick.get(&(place(at) + IVec2::new(x, z))).copied().unwrap_or(0.0);
        (Vec3::new(much(-1, 0) - much(1, 0), 0.0, much(0, -1) - much(0, 1)) * 0.5).clamp_length_max(0.6)
    };
    air.puffs.retain_mut(|puff| {
        puff.age += seconds;
        let (ground, slope) = floor(&pool, soil, puff.at);
        // The air slows a puff down, and slow turning currents carry it on.
        let swirl = Vec3::new(
            (puff.at.z * 1.7 + clock * 0.31 + puff.seed).sin() + (puff.at.y * 2.3 - clock * 0.4).cos(),
            (puff.at.x * 1.9 + clock * 0.27 + puff.seed).sin() * 0.35,
            (puff.at.x * 1.5 - clock * 0.23).cos() + (puff.at.y * 2.1 + puff.seed).sin(),
        ) * 0.09;
        let rest = ground + puff.size * 0.28;
        let near = (1.0 - (puff.at.y - rest).max(0.0) / 0.4).clamp(0.0, 1.0);
        let wanted = swirl + Vec3::new(slope.x, 0.0, slope.y) * 0.5 * near - Vec3::Y * 0.28 * (1.0 - near);
        let wanted = wanted + crowd(puff.at) * near;
        puff.speed += (wanted - puff.speed) * (1.0 - (-1.7 * seconds).exp());
        puff.at += puff.speed * seconds;
        if puff.at.y < rest {
            puff.at.y += (rest - puff.at.y) * (6.0 * seconds).min(1.0);
            puff.speed.y = puff.speed.y.max(0.0);
        }
        puff.size += seconds * (0.05 + 0.16 * (-puff.age).exp());
        inside(&mut puff.at, 0.12);
        puff.age < puff.lasts
    });

    let mut landed = Vec::new();
    air.drops.retain_mut(|drop| {
        drop.age += seconds;
        drop.speed.y -= gravity * seconds;
        drop.at += drop.speed * seconds;
        let hit = inside(&mut drop.at, 0.01);
        let ground = pool.top(drop.at.x, drop.at.z).unwrap_or(0.0);
        // It starts inside the falling water, so give it a moment.
        if drop.at.y < ground && drop.age > 0.05 {
            landed.push((drop.at, drop.speed.length()));
            return false;
        }
        !hit && drop.age < 3.0
    });
    for (at, speed) in landed {
        pool.splash(at.x, at.z, 0.07, (speed * 0.0011).min(0.006));
        pool.stir(at.x, at.z, 0.05);
        // Some of it jumps up again.
        if speed > 1.5 && air.random.unit() < 0.3 && air.drops.len() < MOST_DROPS {
            let off = air.spread();
            let up = speed * air.random.between(0.15, 0.4);
            air.drops.push(Drop {
                at: at + Vec3::Y * 0.03,
                speed: Vec3::new(off.x * up * 0.7, up, off.z * up * 0.7),
                age: 0.0,
                size: 0.005,
            });
        }
    }
}

#[derive(Resource)]
struct AirLook {
    mesh: Handle<Mesh>,
    material: Handle<AirMaterial>,
}

fn prepare(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<AirMaterial>>,
) {
    let count = MOST_PUFFS + MOST_DROPS + MOST_PIECES;
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    let triangles = (0..count as u32).flat_map(|i| [0, 1, 2, 0, 2, 3].map(|corner| i * 4 + corner));
    mesh.insert_indices(Indices::U32(triangles.collect()));
    fill(&mut mesh, Sheets::default());
    let mesh = meshes.add(mesh);
    let material = materials.add(AirMaterial { low: Vec4::MIN, high: Vec4::MAX });
    commands.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(material.clone()),
        NoFrustumCulling,
        NotShadowCaster,
    ));
    commands.insert_resource(AirLook { mesh, material });
}

#[derive(Default)]
struct Sheets {
    points: Vec<Vec3>,
    corners: Vec<Vec2>,
    kinds: Vec<Vec2>,
    colors: Vec<Vec4>,
}

impl Sheets {
    fn add(&mut self, middle: Vec3, across: Vec3, up: Vec3, kind: Vec2, color: Vec4) {
        for corner in [Vec2::new(-1.0, -1.0), Vec2::new(1.0, -1.0), Vec2::ONE, Vec2::new(-1.0, 1.0)] {
            self.points.push(middle + across * corner.x + up * corner.y);
            self.corners.push(corner);
            self.kinds.push(kind);
            self.colors.push(color);
        }
    }
}

fn fill(mesh: &mut Mesh, mut sheets: Sheets) {
    let count = (MOST_PUFFS + MOST_DROPS + MOST_PIECES) * 4;
    sheets.points.resize(count, Vec3::ZERO);
    sheets.corners.resize(count, Vec2::ZERO);
    sheets.kinds.resize(count, Vec2::ZERO);
    sheets.colors.resize(count, Vec4::ZERO);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![Vec3::Y; count]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, sheets.points);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, sheets.corners);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, sheets.kinds);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, sheets.colors);
}

#[expect(clippy::too_many_arguments, reason = "each is something Bevy hands in")]
fn draw(
    air: Res<Air>,
    look: Res<AirLook>,
    pool: Res<Pool>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<AirMaterial>>,
    camera: Single<&Transform, With<Camera3d>>,
    lamps: Query<(&PointLight, &GlobalTransform)>,
    spots: Query<(&SpotLight, &GlobalTransform)>,
    mut had: Local<bool>,
) {
    let some = !(air.puffs.is_empty() && air.drops.is_empty() && air.strands.is_empty());
    if !some && !*had {
        return;
    }
    *had = some;
    if let Some(walls) = pool.walls()
        && let Some(mut material) = materials.get_mut(&look.material)
    {
        let (low, high) = (Vec4::new(walls.x, -1e4, walls.y, 0.0), Vec4::new(walls.z, 1e4, walls.w, 0.0));
        if material.low != low || material.high != high {
            (material.low, material.high) = (low, high);
        }
    }

    // How bright white fog is here.
    let four_pi = 4.0 * std::f32::consts::PI;
    let light = |at: Vec3| {
        let mut sum = Vec3::splat(air.around * 0.25);
        for (lamp, place) in &lamps {
            let away = place.translation().distance_squared(at).max(0.05);
            sum += LinearRgba::from(lamp.color).to_vec3() * (lamp.intensity / four_pi / away / four_pi);
        }
        for (spot, place) in &spots {
            let to = at - place.translation();
            let part = place.forward().dot(to.normalize_or_zero());
            let (outer, inner) = (spot.outer_angle.cos(), spot.inner_angle.cos());
            let part = ((part - outer) / (inner - outer).max(1e-4)).clamp(0.0, 1.0);
            let away = to.length_squared().max(0.05);
            sum += LinearRgba::from(spot.color).to_vec3()
                * (part * part * spot.intensity / four_pi / away / four_pi);
        }
        sum
    };

    let camera = camera.into_inner();
    let (right, up) = (camera.right().as_vec3(), camera.up().as_vec3());
    let mut sheets = Sheets::default();
    for strand in air.strands.iter() {
        // Threads run on from each ribbon into the next, because they are
        // counted from the same place.
        let beside = strand.path[0].0.dot(strand.across);
        let ends = strand.path.last().map_or(1.0, |end| end.1);
        let rib = |&(at, time): &(Vec3, f32)| {
            let half = 0.125 * (1.0 - 0.2 * time / ends);
            let color = (light(at) * 0.95).extend(strand.amount * (time * 22.0 + 0.25).min(1.0));
            (at, half, time, color)
        };
        for pair in strand.path.windows(2) {
            if sheets.points.len() >= MOST_PIECES * 4 {
                break;
            }
            let [(top, wide, early, bright), (low, narrow, late, dim)] = [rib(&pair[0]), rib(&pair[1])];
            for (at, half, side, time, color) in [
                (low, narrow, -1.0, late, dim),
                (low, narrow, 1.0, late, dim),
                (top, wide, 1.0, early, bright),
                (top, wide, -1.0, early, bright),
            ] {
                sheets.points.push(at + strand.across * half * side);
                sheets.corners.push(Vec2::new(side, time));
                sheets.kinds.push(Vec2::new(beside + half * side, 2.0));
                sheets.colors.push(color);
            }
        }
    }
    let mut puffs: Vec<_> = air.puffs.iter().collect();
    let distance = |puff: &Puff| puff.at.distance_squared(camera.translation);
    puffs.sort_by(|a, b| distance(b).total_cmp(&distance(a)));
    for puff in puffs {
        let part = puff.age / puff.lasts;
        let there = (puff.age * 0.9).min(1.0) * (1.0 - part).powf(1.3);
        // It thins out as it spreads.
        let alpha = puff.thick * there * (0.5 / (0.3 + puff.size)).min(1.0);
        let color = (light(puff.at) * puff.tint * 0.55).extend(alpha);
        sheets.add(puff.at, right * puff.size, up * puff.size * 0.62, Vec2::new(puff.seed, 0.0), color);
    }
    let look_at = camera.forward().as_vec3();
    for drop in &air.drops {
        // As long as the way it goes while the eye is open.
        let along = drop.speed.reject_from_normalized(look_at);
        let trail = (along.length() * 0.006).max(drop.size);
        let along = along.normalize_or(up);
        let beside = along.cross(look_at).normalize_or(right);
        let color = (light(drop.at) * 1.6).extend(0.55 * (drop.age * 14.0).min(1.0));
        sheets.add(drop.at, beside * drop.size, along * (trail + drop.size), Vec2::new(0.0, 1.0), color);
    }
    if let Some(mut mesh) = meshes.get_mut(&look.mesh) {
        fill(&mut mesh, sheets);
    }
}
