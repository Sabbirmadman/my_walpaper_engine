//! Checks how well animals fit into their surroundings, with
//! `TERRARIUM_FEET=FILE`: how far each foot is from what is really under it, how
//! deep the body is in the ground, in stones or in leaves, and how long it hung
//! in the air. It uses every animal's real skin in its real pose, and the real
//! surfaces, so what it finds is what can be seen.

use std::sync::{
    LazyLock,
    atomic::{AtomicU64, Ordering},
};

use bevy::{
    mesh::{
        VertexAttributeValues,
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    },
    prelude::*,
    transform::TransformSystems,
};

use crate::{
    aside::{self, Foliage},
    legs::Legs,
    physics::Physics,
    roam::Roamer,
    soil::Soil,
    sway,
};

pub fn wanted() -> bool {
    static WANTED: LazyLock<bool> = LazyLock::new(|| std::env::var_os("TERRARIUM_FEET").is_some());
    *WANTED
}

pub struct CheckPlugin;

impl Plugin for CheckPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostUpdate, (find, measure).chain().after(TransformSystems::Propagate));
        // More of its life in the same time.
        if let Some(speed) = std::env::var("TERRARIUM_SPEED").ok().and_then(|text| text.parse::<f32>().ok()) {
            app.add_systems(Startup, move |mut time: ResMut<Time<Virtual>>| {
                time.set_relative_speed(speed.clamp(0.1, 3.0));
            });
        }
    }
}

/// What a point of the skin belongs to.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Of {
    Body,
    /// The parts of a leg above its foot.
    Limb,
    /// Which foot, and which of its last joints, such as the tip of a toe.
    Foot(u8, u8),
}

struct Point {
    at: Vec3,
    joints: [u16; 4],
    weights: [f32; 4],
    of: Of,
}

/// Some points of an animal's skin, and what was found out about it.
#[derive(Component)]
struct Skin {
    parts: Vec<(Entity, Vec<Point>)>,
    /// Last joints of each foot.
    toes: Vec<u8>,
    found: Found,
}

#[derive(Default)]
struct Found {
    seconds: f32,
    /// Sitting or standing still.
    still: f32,
    /// For how long it does so now.
    now: f32,
    looks: u32,
    /// Over all looks while it sat: of the worst foot, of the worst toe.
    foot: Range,
    toe: Range,
    /// Looks with a foot or a toe more than 1 mm off.
    feet_off: u32,
    toes_off: u32,
    /// Deepest inside of ground or stones, at any time, and time spent deeper
    /// than 2 mm.
    body: f32,
    body_in: f32,
    limb: f32,
    limb_in: f32,
    /// Seconds with nothing under it while it wasn't leaping.
    floats: f32,
    /// Seconds with a knee up in the air although it stands, and seconds limp.
    knees: f32,
    limp: f32,
    /// Seconds in which it walked and got nowhere, and since when, from where
    /// and how far it means to have gone.
    nowhere: f32,
    walk: (f32, Vec3, f32),
    /// Seconds on something steep, and how high up it got.
    climbs: f32,
    top: f32,
    /// Share of its body that is in leaves, while it sits.
    leaves: f32,
}

/// The furthest away and the deepest, and the sum of how far off they were.
#[derive(Default)]
struct Range {
    high: f32,
    low: f32,
    sum: f32,
}

impl Range {
    fn add(&mut self, off: f32) {
        self.high = self.high.max(off);
        self.low = self.low.min(off);
        self.sum += off.abs();
    }
}

fn find(
    mut commands: Commands,
    animals: Query<(Entity, &Legs), Without<Skin>>,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    skins: Query<(&SkinnedMesh, &Mesh3d)>,
    meshes: Res<Assets<Mesh>>,
) {
    for (owner, legs) in &animals {
        if !legs.ready() {
            continue;
        }
        let mut parts = Vec::new();
        let mut toes = Vec::new();
        for limb in legs.limbs() {
            let ends = children.iter_descendants(limb[2]).filter(|&joint| children.get(joint).is_err());
            let ends: Vec<_> = ends.collect();
            toes.push(ends);
        }
        for entity in children.iter_descendants(owner) {
            let Ok((skin, mesh)) = skins.get(entity) else { continue };
            let Some(mesh) = meshes.get(&mesh.0) else { return };
            // Some feet are only a point at the end of the last part of the leg.
            let bare = |foot: Entity| {
                let Some(VertexAttributeValues::Uint16x4(joints)) =
                    mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
                else {
                    return true;
                };
                !skin.joints.iter().enumerate().any(|(i, &joint)| {
                    (joint == foot || children.iter_descendants(foot).any(|one| one == joint))
                        && joints.iter().any(|some| some[0] == i as u16)
                })
            };
            let feet: Vec<_> = legs
                .limbs()
                .map(|limb| match parents.get(limb[2]) {
                    Ok(above) if bare(limb[2]) => above.parent(),
                    _ => limb[2],
                })
                .collect();
            // What each joint belongs to.
            let kinds: Vec<_> = skin
                .joints
                .iter()
                .map(|&joint| {
                    for (i, limb) in legs.limbs().enumerate() {
                        let under = |top: Entity| {
                            top == joint || children.iter_descendants(top).any(|one| one == joint)
                        };
                        if under(feet[i]) {
                            let toe = toes[i].iter().position(|&end| end == joint);
                            return Of::Foot(i as u8, toe.map_or(u8::MAX, |toe| toe as u8));
                        }
                        if under(limb[0]) {
                            return Of::Limb;
                        }
                    }
                    Of::Body
                })
                .collect();
            let Some(points) = mesh.attribute(Mesh::ATTRIBUTE_POSITION).and_then(|points| points.as_float3())
            else {
                continue;
            };
            let joints: Vec<[u16; 4]> = match mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX) {
                Some(VertexAttributeValues::Uint16x4(joints)) => joints.clone(),
                _ => continue,
            };
            let Some(VertexAttributeValues::Float32x4(weights)) =
                mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
            else {
                continue;
            };
            let all = points.iter().zip(&joints).zip(weights).enumerate();
            let some = all.filter_map(|(i, ((at, joints), weights))| {
                let most = (0..4).max_by(|&a, &b| weights[a].total_cmp(&weights[b])).unwrap_or(0);
                let of = *kinds.get(joints[most] as usize)?;
                let step = if matches!(of, Of::Foot(..)) { 3 } else { 11 };
                i.is_multiple_of(step).then_some(Point {
                    at: Vec3::from(*at),
                    joints: *joints,
                    weights: *weights,
                    of,
                })
            });
            parts.push((entity, some.collect()));
        }
        if !parts.is_empty() {
            let toes = toes.iter().map(|ends| ends.len() as u8).collect();
            commands.entity(owner).insert(Skin { parts, toes, found: Found::default() });
        }
    }
}

fn measure(
    mut animals: Query<(&Roamer, &Legs, &mut Skin)>,
    skins: Query<&SkinnedMesh>,
    joints: Query<&GlobalTransform>,
    plants: Query<(&GlobalTransform, &Foliage, &Mesh3d)>,
    meshes: Res<Assets<Mesh>>,
    poses: Res<Assets<SkinnedMeshInverseBindposes>>,
    physics: Option<Res<Physics>>,
    soil: Option<Res<Soil>>,
    time: Res<Time>,
    mut turn: Local<usize>,
    mut told: Local<f32>,
    mut bad: Local<String>,
    mut plants_told: Local<String>,
) {
    let Some(physics) = physics else { return };
    let begun = std::time::Instant::now();
    let seconds = time.delta_secs();
    *turn += 1;
    for (i, (roamer, legs, mut skin)) in animals.iter_mut().enumerate() {
        let skin = &mut *skin;
        let found = &mut skin.found;
        found.seconds += seconds;
        if roamer.is_climbing() {
            found.climbs += seconds;
            found.top = found.top.max(physics.body(roamer.body).translation().y);
        }
        if roamer.hangs() {
            found.floats += seconds;
        }
        found.limp += if roamer.is_limp() { seconds } else { 0.0 };
        let up = joints.get(legs.model()).map_or(Vec3::Y, |place| place.up().into());
        let is_up = |[hip, knee, _]: [Entity; 3]| {
            let place = |joint| joints.get(joint).map(GlobalTransform::translation).unwrap_or_default();
            (place(knee) - place(hip)).normalize_or_zero().dot(up) > 0.7
        };
        found.knees += if roamer.stands() && legs.limbs().any(is_up) { seconds } else { 0.0 };
        if roamer.still() {
            found.still += seconds;
            found.now += seconds;
        } else {
            found.now = 0.0;
        }
        let at = physics.body(roamer.body).translation();
        let (since, from, far) = found.walk;
        let far = far + roamer.means_to_go() * seconds;
        found.walk = (since + seconds, from, far);
        if since > 0.7 {
            if far > 0.12 && at.distance(from) < far * 0.25 {
                found.nowhere += since;
                bad.push_str(&format!("nowhere {i} at {:.1} s, {at:.2}: {}\n", found.seconds, roamer.does()));
            }
            found.walk = (0.0, at, 0.0);
        }
        // Every animal every few frames is enough.
        if !(*turn + i).is_multiple_of(EVERY) {
            continue;
        }
        let mut feet = vec![f32::MAX; skin.toes.len()];
        let mut toes: Vec<_> = skin.toes.iter().map(|&count| vec![f32::MAX; count as usize]).collect();
        let (mut body, mut limb) = (0.0_f32, 0.0_f32);
        let (mut covered, mut all) = (0, 0);
        let mut deepest = Vec3::ZERO;
        for (entity, points) in &skin.parts {
            let Ok(mesh) = skins.get(*entity) else { continue };
            let Some(bind) = poses.get(&mesh.inverse_bindposes) else { continue };
            let now: Vec<_> = mesh
                .joints
                .iter()
                .zip(bind.iter())
                .map(|(&joint, bind)| {
                    joints.get(joint).map_or(Mat4::IDENTITY, |place| place.to_matrix() * *bind)
                })
                .collect();
            for point in points {
                let at: Vec3 = (0..4)
                    .filter(|&i| point.weights[i] > 0.0)
                    .map(|i| now[point.joints[i] as usize].transform_point3(point.at) * point.weights[i])
                    .sum();
                let away = physics.away(at, soil.as_deref(), 0.3);
                match point.of {
                    Of::Body => {
                        if -away > body {
                            body = -away;
                            deepest = at;
                        }
                        all += 1;
                        covered += usize::from(physics.leaves.is_dense(at));
                    }
                    Of::Limb => limb = limb.max(-away),
                    Of::Foot(foot, toe) => {
                        let foot = foot as usize;
                        feet[foot] = feet[foot].min(away);
                        if let Some(toe) = toes[foot].get_mut(toe as usize) {
                            *toe = toe.min(away);
                        }
                    }
                }
            }
        }
        let span = seconds * EVERY as f32;
        found.body = found.body.max(body);
        found.limb = found.limb.max(limb);
        found.body_in += if body > 0.02 { span } else { 0.0 };
        found.limb_in += if limb > 0.02 { span } else { 0.0 };
        if body > 0.05 && *turn % 7 == 0 {
            let at = physics.body(roamer.body).translation();
            let line = format!(
                "in {i} at {:.1} s, {at:.2}: {} body {:.1} at {deepest:.2}\n",
                found.seconds,
                roamer.does(),
                body * 100.0
            );
            bad.push_str(&line);
        }
        // It may take a moment to settle.
        if found.now > 0.4 {
            found.looks += 1;
            for (foot, _) in legs.carrying().enumerate().filter(|(_, carries)| !carries) {
                feet[foot] = f32::MAX;
                toes[foot].clear();
            }
            let worst = |all: &mut dyn Iterator<Item = f32>| {
                all.filter(|off| *off < f32::MAX).max_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or(0.0)
            };
            let foot = worst(&mut feet.iter().copied());
            let toe = worst(&mut toes.iter().flatten().copied());
            if foot.abs() > 0.02 && found.looks % 5 == 0 {
                let feet: Vec<_> = feet.iter().map(|off| (off * 1000.0).round() / 10.0).collect();
                let line = format!(
                    "{i}{} at {:.1} s, {:.2}: {feet:?} body {:.1} limb {:.1} {}\n",
                    if roamer.is_climbing() { " climbing" } else { "" },
                    found.seconds,
                    physics.body(roamer.body).translation(),
                    body * 100.0,
                    limb * 100.0,
                    legs.tell()
                );
                bad.push_str(&line);
            }
            found.foot.add(foot);
            found.toe.add(toe);
            found.feet_off += u32::from(foot.abs() > 0.01);
            found.toes_off += u32::from(toe.abs() > 0.01);
            found.leaves += covered as f32 / all.max(1) as f32;
        }
    }
    OWN.fetch_add(begun.elapsed().as_micros() as u64, Ordering::Relaxed);
    *told += seconds;
    if *told > 10.0 {
        *told = 0.0;
        let mut text = String::new();
        for (i, (roamer, _, skin)) in animals.iter().enumerate() {
            let found = &skin.found;
            let looks = found.looks.max(1) as f32;
            let range = |range: &Range, off: u32| {
                format!(
                    "mean {:.1}, {:+.1} to {:+.1} mm, {:.0}% off",
                    range.sum / looks * 100.0,
                    range.low * 100.0,
                    range.high * 100.0,
                    off as f32 / looks * 100.0
                )
            };
            text += &format!(
                "{i} {} {:.0} s, still {:.0} s | worst foot {} | toe {} | deepest body {:.1} mm, {:.1} s, limb \
                 {:.1} mm, {:.1} s | hangs {:.1} s | knees up {:.1} s | limp {:.1} s | gets nowhere {:.1} s | climbs {:.0} s, up to {:.1} | in leaves {:.0}%\n",
                roamer.moves(),
                found.seconds,
                found.still,
                range(&found.foot, found.feet_off),
                range(&found.toe, found.toes_off),
                found.body * 100.0,
                found.body_in,
                found.limb * 100.0,
                found.limb_in,
                found.floats,
                found.knees,
                found.limp,
                found.nowhere,
                found.climbs,
                found.top,
                found.leaves / looks * 100.0,
            );
        }
        // Once, as there are very many of them.
        let is_time = plants_told.is_empty() && animals.iter().any(|(.., skin)| skin.found.seconds > 8.0);
        if is_time {
            let mut sums = [(0, 0, 0.0_f32); 2];
            let mut worst = Vec::new();
            let (mut count, mut laid) = (0, 0);
            for (place, plant, now) in &plants {
                count += 1;
                laid += usize::from(plant.is_laid());
                let mut own = [(0, 0, 0.0); 2];
                for ((own, sum), shape) in own.iter_mut().zip(&mut sums).zip([&plant.free, &now.0]) {
                    let Some(mesh) = meshes.get(shape) else { continue };
                    let away = |at| physics.away(at, soil.as_deref(), 0.05);
                    let place = place.affine().into();
                    *own = aside::inside(&sway::points_of(mesh), &plant.grown, place, away);
                    *sum = (sum.0 + own.0, sum.1 + own.1, sum.2.max(own.2));
                }
                worst.push((own[1].1, own, plant, place.translation()));
            }
            for ((all, bad, deep), name) in sums.into_iter().zip(["as made", "as laid"]) {
                *plants_told += &format!(
                    "leaves {name}: {bad} of {all} points inside of something, the deepest {:.1} mm\n",
                    deep * 100.0
                );
            }
            *plants_told += &format!(
                "{laid} of {count} plants laid, in {} ms, {} places looked at\n",
                aside::TOOK.load(Ordering::Relaxed) / 1000,
                aside::ASKED.load(Ordering::Relaxed)
            );
            worst.sort_by_key(|one| std::cmp::Reverse(one.0));
            for (_, own, plant, at) in worst.iter().take(14) {
                *plants_told += &format!(
                    "  {} at {at:.2}, laid {}: {} of {} inside, was {}, deepest {:.1} mm\n",
                    plant.name,
                    plant.is_laid(),
                    own[1].1,
                    own[1].0,
                    own[0].1,
                    own[1].2 * 100.0
                );
            }
        }
        text += &plants_told;
        // Goes into a file, or into the messages if none is named.
        let file = std::env::var("TERRARIUM_FEET").unwrap_or_default();
        let _ = std::fs::write(format!("{file}.bad"), &*bad);
        if file.len() < 3 || std::fs::write(&file, &text).is_err() {
            eprint!("{text}");
        }
    }
}

const EVERY: usize = 10;

/// Microseconds that measuring itself took.
static OWN: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
mod tests {
    use std::{path::PathBuf, time::Duration};

    use bevy::{
        render::{
            RenderPlugin,
            settings::{RenderCreation, WgpuSettings},
        },
        time::TimeUpdateStrategy,
        window::ExitCondition,
        winit::WinitPlugin,
    };

    use super::*;

    /// A whole scene that lives without being drawn, always in the same way.
    fn living(scene: &str) -> App {
        let assets = std::env::current_dir().unwrap().join("assets");
        let plugins = DefaultPlugins
            .set(AssetPlugin { file_path: assets.to_string_lossy().into(), ..default() })
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin {
                render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                    backends: None,
                    ..default()
                })),
                ..default()
            })
            .disable::<bevy::log::LogPlugin>()
            .disable::<WinitPlugin>();
        let mut app = App::new();
        app.add_plugins(plugins).add_plugins((
            crate::air::AirPlugin,
            crate::aside::AsidePlugin,
            crate::camera::CameraPlugin,
            crate::fall::FallPlugin,
            crate::hunt::HuntPlugin,
            crate::legs::LegsPlugin,
            crate::library::LibraryPlugin,
            crate::limp::LimpPlugin,
            crate::materials::MaterialsPlugin,
            crate::nature::NaturePlugin,
            crate::roam::RoamPlugin,
            crate::sandbox::SandboxPlugin,
            crate::sway::SwayPlugin,
            crate::world::WorldPlugin(PathBuf::from(scene)),
            CheckPlugin,
        ));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 30.0)));
        app.finish();
        app.cleanup();
        app
    }

    /// `SCENE=scenes/x.json SECONDS_LIVE=120 cargo test animals_fit -- --ignored`
    #[test]
    #[ignore = "takes a minute, and only tells how well they do"]
    fn animals_fit() {
        let scene = std::env::var("SCENE").unwrap_or_else(|_| "scenes/feet.json".into());
        let seconds =
            std::env::var("SECONDS_LIVE").ok().and_then(|text| text.parse().ok()).unwrap_or(60.0_f32);
        let mut app = living(&scene);
        let started = std::time::Instant::now();
        let ready = |app: &mut App| {
            let world = app.world_mut();
            let all = world.query::<&Roamer>().iter(world).filter(|roamer| roamer.on_foot()).count();
            all > 0 && world.query::<&Skin>().iter(world).count() >= all
        };
        while !ready(&mut app) {
            app.update();
            std::thread::sleep(Duration::from_millis(5));
            assert!(started.elapsed() < Duration::from_secs(90), "the models don't load");
        }
        let started = std::time::Instant::now();
        let frames = (seconds * 30.0) as u32;
        let mut held = Vec::new();
        for frame in 0..frames {
            app.update();
            if frame % 300 == 299 {
                held.push(crate::room::used()[0]);
            }
        }
        let own = OWN.load(Ordering::Relaxed) as f32 / 1000.0;
        let all = started.elapsed().as_secs_f32() * 1000.0 - own;
        let text = format!(
            "{:.2} ms a picture\nmemory every 10 s: {held:?} MB\n{}\n",
            all / frames as f32,
            crate::room::list(app.world_mut())
        );
        if let Ok(file) = std::env::var("TERRARIUM_FEET") {
            let before = std::fs::read_to_string(&file).unwrap_or_default();
            let _ = std::fs::write(&file, before + &text);
        }
    }
}
