//! Water in the air, and air in the water.
//!
//! What runs over an edge leaves the pool and falls as many small parcels that
//! carry its volume. Gravity pulls them, they hold together and push each other
//! away, and they hit stones, wood and animals. Where one lands, its volume goes
//! back into the pool, and it drags bubbles down that rise, float and burst.

use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::Indices,
    platform::collections::HashMap,
    prelude::*,
    render::render_resource::{AsBindGroup, PrimitiveTopology},
    shader::ShaderRef,
};

use crate::{
    air::{Air, AirMaterial, Lamps, Sheets},
    nature,
    physics::{ANIMAL, FIXED, LOOSE, Physics},
    shapes::Random,
    sway::Sway,
    water::{Pool, Spill},
};

const MOST_PARCELS: usize = 10_000;
const MOST_BUBBLES: usize = 8000;
/// How much water one parcel starts with: a ball about 3 mm across.
const FULL: f32 = 1.5e-5;
/// How far parcels feel each other.
const NEAR: f32 = 0.045;

pub struct FallPlugin;

impl Plugin for FallPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "bubble.wesl");
        app.add_plugins(MaterialPlugin::<BubbleMaterial>::default())
            .init_resource::<Falling>()
            .add_systems(Startup, prepare)
            .add_systems(
                Update,
                (tumble.after(nature::live), draw).chain().run_if(resource_exists::<Physics>),
            );
    }
}

/// Bubbles are solid specks to the engine, so that they show through the water.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct BubbleMaterial {}

impl Material for BubbleMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://terrarium_engine/bubble.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Mask(0.5)
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

#[derive(Clone, Copy)]
struct Parcel {
    at: Vec3,
    speed: Vec3,
    volume: f32,
    age: f32,
    /// Seconds since it first hit something.
    broken: f32,
}

struct Bubble {
    at: Vec3,
    speed: Vec3,
    radius: f32,
    /// Seconds left once it floats.
    lasts: f32,
    floats: bool,
}

#[derive(Resource)]
pub struct Falling {
    parcels: Vec<Parcel>,
    bubbles: Vec<Bubble>,
    /// Water at each edge that is not enough for a parcel yet.
    due: HashMap<usize, f32>,
    random: Random,
}

impl Default for Falling {
    fn default() -> Self {
        Self { parcels: Vec::new(), bubbles: Vec::new(), due: HashMap::default(), random: Random::new(29) }
    }
}

impl Falling {
    fn spread(&mut self) -> Vec3 {
        Vec3::from_array(std::array::from_fn(|_| self.random.between(-1.0, 1.0)))
    }

    /// Water leaves its edges, each parcel at its own moment since the last
    /// picture, or it would come in bursts.
    fn leave(&mut self, spills: &[Spill], seconds: f32, gravity: f32) {
        for spill in spills {
            let due = self.due.entry(spill.edge).or_default();
            *due += spill.volume;
            let mut count = (*due / FULL) as usize;
            let each = if count > 40 { *due / 40.0 } else { FULL };
            count = count.min(40);
            *due -= each * count as f32;
            for _ in 0..count {
                let off = self.spread();
                let ahead = Vec3::new(spill.speed.x, 0.0, spill.speed.y);
                let beside = Vec3::new(-ahead.z, 0.0, ahead.x).normalize_or_zero();
                let speed = ahead * (1.0 + off.y * 0.1) + off * 0.04;
                let gone = seconds * self.random.unit();
                self.parcels.push(Parcel {
                    // Anywhere along the edge, and through the whole sheet.
                    at: spill.at
                        + beside * off.x * spill.wide * 0.5
                        + Vec3::Y * spill.deep * (off.y * 0.5 + 0.5)
                        + speed * gone
                        - Vec3::Y * gravity * gone * gone / 2.0,
                    speed: speed - Vec3::Y * gravity * gone,
                    volume: each,
                    age: gone,
                    broken: 0.0,
                });
            }
        }
    }

    /// Parcels that are close push each other away, those a little further off
    /// hold on, and all take on some of their neighbours' speed.
    fn hold_together(&mut self, seconds: f32) {
        let cell = |at: Vec3| (at / NEAR).floor().as_ivec3();
        let mut grid: HashMap<IVec3, Vec<u32>> = HashMap::default();
        for (i, parcel) in self.parcels.iter().enumerate() {
            grid.entry(cell(parcel.at)).or_default().push(i as u32);
        }
        let old = &self.parcels;
        let changes: Vec<Vec3> = old
            .iter()
            .enumerate()
            .map(|(i, own)| {
                let (mut push, mut along, mut weight) = (Vec3::ZERO, Vec3::ZERO, 0.0);
                let middle = cell(own.at);
                for x in -1..=1 {
                    for y in -1..=1 {
                        for z in -1..=1 {
                            let Some(near) = grid.get(&(middle + IVec3::new(x, y, z))) else { continue };
                            for &j in near.iter().take(16) {
                                let other = &old[j as usize];
                                let away = own.at - other.at;
                                let far = away.length();
                                if j as usize == i || far >= NEAR || far < 1e-5 {
                                    continue;
                                }
                                let part = far / NEAR;
                                // Pushes below half the distance, pulls above.
                                let force = if part < 0.6 { 1.0 - part / 0.6 } else { -0.05 * (1.0 - part) };
                                push += away / far * force;
                                along += (other.speed - own.speed) * (1.0 - part);
                                weight += 1.0 - part;
                            }
                        }
                    }
                }
                let alike = if weight > 0.0 { along / weight.max(1.0) } else { Vec3::ZERO };
                (push * 9.0 * seconds).clamp_length_max(0.12) + alike * (4.0 * seconds).min(0.3)
            })
            .collect();
        for (parcel, change) in self.parcels.iter_mut().zip(changes) {
            parcel.speed += change;
        }
    }

    /// Some drops from above onto a place.
    pub fn drip(&mut self, spot: Vec3, most: f32) {
        for i in 0..6 {
            let off = self.spread() * 0.09;
            self.parcels.push(Parcel {
                at: spot + Vec3::new(off.x, (0.9 + i as f32 * 0.35).min(most), off.z),
                speed: Vec3::ZERO,
                volume: FULL * self.random.between(0.5, 1.0),
                age: 0.0,
                broken: 0.0,
            });
        }
    }

    /// A drop that hits a leaf pushes it down, loses most of its speed, and
    /// runs off.
    fn meet_leaves(&mut self, parcel: &mut Parcel, seconds: f32, physics: &Physics, sway: &mut Sway) {
        let speed = parcel.speed.length();
        let thick = physics.leaves.thick(parcel.at);
        if thick <= 0.0 || speed < 0.8 || self.random.unit() > 1.0 - (-thick * speed * seconds).exp() {
            return;
        }
        let heavy = (parcel.volume / FULL).clamp(0.05, 1.0);
        sway.push(parcel.at, 0.16, parcel.speed * heavy * 0.3);
        let off = self.spread();
        parcel.speed = parcel.speed * 0.12 + off.with_y(0.0) * 0.35;
        if parcel.broken == 0.0 {
            parcel.broken = seconds;
        }
    }

    fn fly(&mut self, seconds: f32, pool: &mut Pool, physics: &Physics, air: &mut Air, sway: &mut Sway) {
        let gravity = physics.gravity();
        let mut more = Vec::new();
        let mut parcels = std::mem::take(&mut self.parcels);
        parcels.retain_mut(|parcel| {
            parcel.age += seconds;
            if parcel.broken > 0.0 {
                parcel.broken += seconds;
            }
            parcel.speed.y -= gravity * seconds;
            // Air holds small drops back more than large ones.
            let drag = 0.02 * (FULL / parcel.volume.max(FULL * 0.02)).cbrt();
            parcel.speed *= 1.0 / (1.0 + drag * parcel.speed.length() * seconds);
            self.meet_leaves(parcel, seconds, physics, sway);
            let mut way = parcel.speed * seconds;

            if let Some((part, normal)) = physics.first_hit(parcel.at, way, FIXED | LOOSE | ANIMAL) {
                let into = -parcel.speed.dot(normal);
                parcel.at += way * part + normal * 0.008;
                way = Vec3::ZERO;
                let slid = parcel.speed + normal * into;
                parcel.speed = slid * 0.86 + normal * into * 0.1;
                if parcel.broken == 0.0 {
                    parcel.broken = seconds;
                }
                if into > 1.6 && parcel.volume > FULL * 0.3 {
                    for _ in 0..2 {
                        let off = self.spread();
                        let volume = parcel.volume * self.random.between(0.03, 0.16);
                        parcel.volume -= volume;
                        more.push(Parcel {
                            at: parcel.at,
                            speed: slid * 0.5 + (normal * self.random.between(0.1, 0.4) + off * 0.22) * into,
                            volume,
                            age: parcel.age,
                            broken: seconds,
                        });
                    }
                }
                let rests = normal.y > 0.55 && parcel.speed.length() < 1.4 || parcel.broken > 1.2;
                if rests {
                    pool.land(parcel.at.x, parcel.at.z, parcel.volume);
                    return false;
                }
            }
            parcel.at += way;
            let Some(level) = pool.level(parcel.at.x, parcel.at.z) else {
                let lost = parcel.at.y < -0.5 || parcel.age > 4.0;
                if lost {
                    pool.land(parcel.at.x, parcel.at.z, parcel.volume);
                }
                return !lost;
            };
            if parcel.at.y > level {
                return parcel.age < 4.0 || {
                    pool.land(parcel.at.x, parcel.at.z, parcel.volume);
                    false
                };
            }
            // Into the water.
            pool.land(parcel.at.x, parcel.at.z, parcel.volume);
            let (full, hard) = (parcel.volume / FULL, parcel.speed.length());
            let surface = parcel.at.with_y(level);
            if self.random.unit() < 0.2 * full {
                pool.splash(surface.x, surface.z, 0.08, (hard * 0.0007).min(0.005));
            }
            let mut count = full * (hard / 3.5).min(1.6) * 0.9;
            while count > 0.0 && self.bubbles.len() < MOST_BUBBLES {
                if self.random.unit() < count {
                    let off = self.spread();
                    let small = self.random.unit();
                    self.bubbles.push(Bubble {
                        at: surface - Vec3::Y * 0.02,
                        speed: parcel.speed * self.random.between(0.2, 0.75) + off * hard * 0.16,
                        radius: 0.004 + 0.016 * small * small * small,
                        lasts: 0.15 + 1.9 * self.random.unit() * self.random.unit(),
                        floats: false,
                    });
                }
                count -= 1.0;
            }
            if hard > 1.8 && self.random.unit() < 0.3 * full {
                let off = self.spread();
                let volume = parcel.volume.min(FULL) * self.random.between(0.02, 0.1);
                if pool.take(surface.x, surface.z, volume) {
                    more.push(Parcel {
                        at: surface + Vec3::Y * 0.01,
                        speed: Vec3::new(off.x * 0.35, 0.2 + 0.22 * off.y.abs(), off.z * 0.35) * hard,
                        volume,
                        age: 0.0,
                        broken: seconds,
                    });
                }
            }
            if self.random.unit() < 0.0035 * full * hard {
                air.mist(surface + Vec3::Y * 0.06, parcel.speed.with_y(0.5) * 0.4);
            }
            false
        });
        for parcel in more {
            if parcels.len() < MOST_PARCELS {
                parcels.push(parcel);
            } else {
                pool.land(parcel.at.x, parcel.at.z, parcel.volume);
            }
        }
        self.parcels = parcels;
    }

    fn rise(&mut self, seconds: f32, pool: &mut Pool, clock: f32) {
        self.bubbles.retain_mut(|bubble| {
            let Some(level) = pool.level(bubble.at.x, bubble.at.z) else { return false };
            let flow = pool.flow(bubble.at.x, bubble.at.z);
            let flow = Vec3::new(flow.x, 0.0, flow.y);
            if bubble.floats {
                bubble.lasts -= seconds;
                bubble.at += flow * seconds;
                bubble.at.y = level + bubble.radius * 0.2;
                return bubble.lasts > 0.0;
            }
            // Large ones rise faster, and all of them waver.
            let lift = 0.55 + 1.5 * (bubble.radius / 0.02).sqrt();
            let phase = bubble.lasts * 40.0 + clock * 9.0;
            let waver = Vec3::new(phase.sin(), 0.0, (phase * 1.3).cos()) * 0.12;
            let wanted = flow + waver + Vec3::Y * lift;
            bubble.speed += (wanted - bubble.speed) * (1.0 - (-5.5 * seconds).exp());
            bubble.at += bubble.speed * seconds;
            if let Some(floor) = pool.floor_at(bubble.at.x, bubble.at.z)
                && bubble.at.y < floor + bubble.radius
            {
                bubble.at.y = floor + bubble.radius;
                bubble.speed.y = bubble.speed.y.max(0.0);
            }
            if bubble.at.y > level - bubble.radius {
                bubble.floats = true;
                // The finest ones are only seen as white water.
                pool.stir(bubble.at.x, bubble.at.z, 0.05);
            }
            true
        });
    }
}

fn tumble(
    mut falling: ResMut<Falling>,
    mut pool: ResMut<Pool>,
    mut air: ResMut<Air>,
    mut sway: ResMut<Sway>,
    physics: Res<Physics>,
    time: Res<Time>,
) {
    if pool.is_added() {
        // Another scene: nothing of the last one is left in the air.
        *falling = Falling::default();
    }
    let seconds = time.delta_secs().min(0.1);
    if seconds <= 0.0 {
        return;
    }
    let spills = pool.spill();
    let steps = (seconds * 90.0).ceil().max(1.0);
    for _ in 0..steps as u32 {
        falling.hold_together(seconds / steps);
        falling.fly(seconds / steps, &mut pool, &physics, &mut air, &mut sway);
    }
    if crate::times::wanted() && falling.random.unit() < 0.04 {
        let whole = falling.parcels.iter().filter(|parcel| parcel.broken == 0.0).count();
        eprintln!(
            "@time {} parcels fall, {whole} of them whole, {} bubbles, {} edges",
            falling.parcels.len(),
            falling.bubbles.len(),
            spills.len()
        );
    }
    falling.leave(&spills, seconds, physics.gravity());
    falling.rise(seconds, &mut pool, time.elapsed_secs_wrapped());
}

#[derive(Resource)]
struct Look {
    water: Handle<Mesh>,
    bubbles: Handle<Mesh>,
}

fn prepare(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut waters: ResMut<Assets<AirMaterial>>,
    mut airs: ResMut<Assets<BubbleMaterial>>,
) {
    let mut sheets = |count: usize| {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        let triangles = (0..count as u32).flat_map(|i| [0, 1, 2, 0, 2, 3].map(|corner| i * 4 + corner));
        mesh.insert_indices(Indices::U32(triangles.collect()));
        Sheets::default().fill(&mut mesh, count);
        meshes.add(mesh)
    };
    let look = Look { water: sheets(MOST_PARCELS), bubbles: sheets(MOST_BUBBLES) };
    let water = MeshMaterial3d(waters.add(AirMaterial::everywhere()));
    let bubble = MeshMaterial3d(airs.add(BubbleMaterial {}));
    commands.spawn((Mesh3d(look.water.clone()), water, NoFrustumCulling, NotShadowCaster));
    commands.spawn((Mesh3d(look.bubbles.clone()), bubble, NoFrustumCulling, NotShadowCaster));
    commands.insert_resource(look);
}

fn draw(
    falling: Res<Falling>,
    look: Res<Look>,
    mut meshes: ResMut<Assets<Mesh>>,
    camera: Single<&Transform, With<Camera3d>>,
    lamps: Lamps,
    mut had: Local<bool>,
) {
    let some = !(falling.parcels.is_empty() && falling.bubbles.is_empty());
    if !some && !*had {
        return;
    }
    *had = some;
    let camera = camera.into_inner();
    let (right, up, ahead) = (camera.right().as_vec3(), camera.up().as_vec3(), camera.forward().as_vec3());
    let lamps = lamps.all();
    let mut sheets = Sheets::default();
    for (i, parcel) in falling.parcels.iter().take(MOST_PARCELS).enumerate() {
        let radius = (parcel.volume * 0.2387).cbrt();
        // As long as the way it goes while the eye is open.
        let along = parcel.speed.reject_from_normalized(ahead);
        let trail = along.length() * 0.013;
        let along = along.normalize_or(up);
        let beside = along.cross(ahead).normalize_or(right);
        let whole = parcel.broken == 0.0;
        let wide = radius * if whole { 1.25 } else { 0.85 };
        let shade = 0.55 + 0.75 * ((i * 7919) % 97) as f32 / 97.0;
        let alpha = if whole { 0.24 } else { 0.5 } * (parcel.age * 40.0 + 0.35).min(1.0);
        let color = (lamps.at(parcel.at) * shade).extend(alpha);
        sheets.add(parcel.at, beside * wide, along * (trail + radius), Vec2::new(0.0, 1.0), color);
    }
    if let Some(mut mesh) = meshes.get_mut(&look.water) {
        sheets.fill(&mut mesh, MOST_PARCELS);
    }
    let mut sheets = Sheets::default();
    for (i, bubble) in falling.bubbles.iter().enumerate() {
        let light = lamps.at(bubble.at).extend(1.0);
        let kind = Vec2::new((i % 64) as f32, if bubble.floats { 1.0 } else { 0.0 });
        sheets.add(bubble.at, right * bubble.radius, up * bubble.radius, kind, light);
    }
    if let Some(mut mesh) = meshes.get_mut(&look.bubbles) {
        sheets.fill(&mut mesh, MOST_BUBBLES);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        scene::{Shelf, Spring, Terrain},
        soil::Soil,
        water::Basin,
    };

    #[test]
    fn water_falls_off_a_ledge_and_none_is_lost() {
        let terrain = Terrain {
            size: [4.0, 2.0],
            round: false,
            height: 0.3,
            hills: vec![],
            streams: vec![],
            shelves: vec![Shelf { at: [-1.2, 0.0], size: [1.6, 2.4], height: 1.4, turn: 0.0 }],
            rough: 0.0,
            seed: 1,
        };
        let soil = Soil::new("ground", &terrain, Vec3::ZERO);
        let spring = Spring { at: [-1.5, 0.0], flow: 0.08 };
        let basin = Basin {
            middle: Vec3::ZERO,
            size: Vec3::new(3.98, 0.7, 1.98),
            round: false,
            springs: &[spring],
            gravity: 30.0,
        };
        let mut pool = Pool::new(&basin, Some(&soil), |_| None);
        let mut physics = Physics::new(30.0);
        physics.follow(&soil);
        physics.step(1.0 / 60.0);
        let (mut falling, mut air) = (Falling::default(), Air::new(0.0));
        let before = pool.total();
        let (mut most, mut bubbles) = (0, 0);
        for _ in 0..400 {
            pool.step(1.0 / 30.0, Some(&soil));
            let spills = pool.spill();
            falling.leave(&spills, 1.0 / 30.0, 30.0);
            for _ in 0..3 {
                falling.hold_together(1.0 / 90.0);
                falling.fly(1.0 / 90.0, &mut pool, &physics, &mut air, &mut Sway::default());
            }
            falling.rise(1.0 / 30.0, &mut pool, 0.0);
            most = most.max(falling.parcels.len());
            bubbles = bubbles.max(falling.bubbles.len());
        }
        assert!(most > 100, "only {most} parcels fell");
        assert!(bubbles > 50, "only {bubbles} bubbles");
        let after = pool.total();
        assert!((after - before).abs() < before * 0.01, "{before} became {after}");
        // What the pool counts as being in the air really is there.
        let flying: f32 = falling.parcels.iter().map(|parcel| parcel.volume).sum::<f32>()
            + falling.due.values().sum::<f32>();
        let counted = pool.in_the_air();
        assert!((flying - counted).abs() < counted * 0.05 + 1e-4, "{flying} fly, {counted} are counted");
    }
}
