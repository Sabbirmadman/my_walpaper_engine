//! Checks how well animals fit into their surroundings, with
//! `TERRARIUM_FEET=FILE`: how far each foot is from what is really under it, how
//! deep the body is in the ground or in stones, and how long it hung
//! in the air. It uses every animal's real skin in its real pose, and the real
//! surfaces, so what it finds is what can be seen.

use std::{
    collections::HashMap,
    sync::{
        LazyLock,
        atomic::{AtomicU64, Ordering},
    },
};

use bevy::{
    mesh::{
        VertexAttributeValues,
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    },
    prelude::*,
    transform::TransformSystems,
};

use crate::{legs::Legs, physics::Physics, roam::Roamer, soil::Soil, triggers::Event};

pub fn wanted() -> bool {
    static WANTED: LazyLock<bool> = LazyLock::new(|| std::env::var_os("TERRARIUM_FEET").is_some());
    *WANTED
}

pub struct CheckPlugin;

impl Plugin for CheckPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Jumps>();
        app.add_systems(
            PostUpdate,
            (forget, find, jumps, measure).chain().after(TransformSystems::Propagate),
        );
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
    /// Sitting against another one.
    company: f32,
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
    /// Seconds with a knee up in the air although it stands.
    knees: f32,
    /// Seconds in which it walked and got nowhere, and since when, from where
    /// and how far it means to have gone.
    nowhere: f32,
    walk: (f32, Vec3, f32),
    /// Seconds on something steep, and how high up it got.
    climbs: f32,
    top: f32,
    /// Where it is and since when it hasn't got further than its own length
    /// from there, and the longest that this has taken, and where.
    here: (Vec3, f32),
    stays: (f32, Vec3),
    /// Seconds in which it swims without a break, the longest of them, where
    /// that was, and all of them.
    swims: f32,
    swum: (f32, Vec3),
    wet: f32,
    /// Seconds in which it walks and in which it leaps, and how many leaps.
    walks: f32,
    leaps: f32,
    leapt: u32,
    /// Where each foot stood and the body was a moment ago, how far feet slid
    /// that carried it while it went that far, and how far while it stood.
    trod: Vec<Option<[Vec3; 2]>>,
    was: Vec3,
    slid: f32,
    went: f32,
    slips: f32,
    /// How often a foot was pulled along.
    pulled: u32,
    /// Seconds in which it lay limp, and how often it went limp.
    limp: f32,
    falls: u32,
    lies: bool,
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

/// A model that came anew, as it may while a scene opens, is looked at again.
fn forget(mut commands: Commands, animals: Query<(Entity, &Skin)>, skins: Query<&SkinnedMesh>) {
    for (owner, skin) in &animals {
        if skin.parts.iter().any(|(entity, _)| !skins.contains(*entity)) {
            commands.entity(owner).remove::<Skin>();
        }
    }
}

/// Animals that were suddenly somewhere else. Nothing moves like that by itself,
/// so there should be none.
#[derive(Resource, Default)]
struct Jumps {
    /// Where each was and how fast, and how often it had been put there anew.
    seen: HashMap<Entity, (Vec3, f32, u32)>,
    found: Vec<String>,
    seconds: f32,
}

/// Whether something can't have got that far by itself, going at most so fast.
fn is_jump(far: f32, fastest: f32, seconds: f32, length: f32) -> bool {
    far > fastest * seconds * 1.5 + length * 0.05 + 0.01
}

fn jumps(
    animals: Query<(Entity, &Roamer)>,
    physics: Option<Res<Physics>>,
    time: Res<Time>,
    mut jumps: ResMut<Jumps>,
) {
    let Some(physics) = physics else { return };
    let (seconds, jumps) = (time.delta_secs(), &mut *jumps);
    jumps.seconds += seconds;
    for (entity, roamer) in &animals {
        if roamer.is_away() || roamer.is_held() {
            jumps.seen.remove(&entity);
            continue;
        }
        let body = physics.body(roamer.body);
        let now = (body.translation(), body.linvel().length(), roamer.comes());
        // Being born, or put in when the scene opens, is no jump.
        if let Some((at, speed, _)) = jumps.seen.insert(entity, now).filter(|last| last.2 == now.2)
            // A leap or a fall is faster than it walks.
            && is_jump(at.distance(now.0), roamer.top_speed().max(speed).max(now.1), seconds, roamer.length())
        {
            let (when, to, far) = (jumps.seconds, now.0, at.distance(now.0));
            jumps.found.push(format!("{} at {when:.1} s from {at:.2} to {to:.2}, {far:.2} far", roamer.name));
        }
    }
}

fn measure(
    mut animals: Query<(&Roamer, &Legs, &mut Skin)>,
    skins: Query<&SkinnedMesh>,
    joints: Query<&GlobalTransform>,
    poses: Res<Assets<SkinnedMeshInverseBindposes>>,
    physics: Option<Res<Physics>>,
    soil: Option<Res<Soil>>,
    (time, jumps): (Res<Time>, Res<Jumps>),
    mut turn: Local<usize>,
    mut every: Local<Option<usize>>,
    mut told: Local<f32>,
    mut bad: Local<String>,
) {
    let Some(physics) = physics else { return };
    let begun = std::time::Instant::now();
    let seconds = time.delta_secs();
    let every = *every.get_or_insert_with(|| {
        std::env::var("FEET_EVERY").ok().and_then(|text| text.parse().ok()).unwrap_or(EVERY)
    });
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
        let up = joints.get(legs.model()).map_or(Vec3::Y, |place| place.up().into());
        let is_up = |[hip, knee, _]: [Entity; 3]| {
            let place = |joint| joints.get(joint).map(GlobalTransform::translation).unwrap_or_default();
            (place(knee) - place(hip)).normalize_or_zero().dot(up) > 0.7
        };
        found.knees += if roamer.stands() && legs.limbs().any(is_up) { seconds } else { 0.0 };
        if roamer.still() {
            found.still += seconds;
            let at = physics.body(roamer.body).translation();
            found.company += if roamer.has_company(&physics, at) { seconds } else { 0.0 };
            found.now += seconds;
        } else {
            found.now = 0.0;
        }
        let at = physics.body(roamer.body).translation();
        if at.distance(found.here.0) > roamer.length() {
            found.here = (at, 0.0);
        }
        // Sitting there because it likes to isn't being stuck.
        found.here.1 += if roamer.still() { 0.0 } else { seconds };
        if found.here.1 > found.stays.0 {
            found.stays = (found.here.1, at);
        }
        if turn.is_multiple_of(30)
            && std::env::var("FEET_TRACE").is_ok_and(|one| one == i.to_string() || one == roamer.name)
        {
            bad.push_str(&format!("trace {i} {:.0} s {at:.2} {}\n", found.seconds, roamer.plans()));
        }
        if std::env::var("FEET_STEPS")
            .is_ok_and(|one| one == "all" || one == i.to_string() || one == roamer.name)
            && roamer.gets_on() > 0.05
        {
            let feet: Vec<_> = legs
                .planted()
                .map(|(foot, pulled)| {
                    foot.map_or("up".into(), |[foot, _]| format!("{:.3} {:.3} {pulled}", foot.x, foot.z))
                })
                .collect();
            bad.push_str(&format!(
                "step {i} {:.2} s {at:.3} {} {feet:?} {}\n",
                found.seconds,
                roamer.plans(),
                legs.tell()
            ));
        }
        let limp = roamer.is_limp();
        found.falls += u32::from(limp && !found.lies);
        found.limp += if limp { seconds } else { 0.0 };
        // Touching each other is all too common to be told.
        for (event, hard) in roamer.senses.events().filter(|(event, _)| *event != Event::Touched) {
            bad.push_str(&format!(
                "event {i} {} {:.2} s {at:.2} {event:?} {hard:.2}\n",
                roamer.name, found.seconds
            ));
        }
        if limp != found.lies {
            found.lies = limp;
            let what = if limp { "goes limp" } else { "gets up" };
            bad.push_str(&format!("limp {i} {} {:.2} s {at:.2} {what}\n", roamer.name, found.seconds));
        }
        if roamer.paddles() {
            (found.swims, found.wet) = (found.swims + seconds, found.wet + seconds);
            if found.swims > found.swum.0 {
                found.swum = (found.swims, at);
            }
        } else {
            found.swims = 0.0;
        }
        let (walks, leaps, leapt) = roamer.goes();
        let went = (at - found.was).xz().length();
        found.was = at;
        let planted: Vec<_> = legs.planted().collect();
        for (now, before) in planted.iter().zip(&found.trod) {
            let (Some(now), Some(before)) = (now.0, before) else { continue };
            let slid = (now[0] - before[0]).reject_from_normalized(now[1]).length();
            if walks && roamer.gets_on() > 0.02 {
                (found.slid, found.went) = (found.slid + slid, found.went + went);
            } else {
                found.slips += slid;
            }
        }
        found.pulled = planted.iter().map(|(_, pulled)| pulled).sum();
        found.trod = planted.into_iter().map(|(at, _)| at).collect();
        found.walks += if walks { seconds } else { 0.0 };
        found.leaps += if leaps { seconds } else { 0.0 };
        found.leapt = leapt;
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
        if !(*turn + i).is_multiple_of(every) {
            continue;
        }
        let mut feet = vec![f32::MAX; skin.toes.len()];
        let mut toes: Vec<_> = skin.toes.iter().map(|&count| vec![f32::MAX; count as usize]).collect();
        let (mut body, mut limb) = (0.0_f32, 0.0_f32);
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
        let span = seconds * every as f32;
        found.body = found.body.max(body);
        found.limb = found.limb.max(limb);
        if limb > 0.08 {
            let at = physics.body(roamer.body).translation();
            bad.push_str(&format!(
                "limb {i} at {:.1} s, {at:.2}: {} limb {:.1}\n",
                found.seconds,
                roamer.does(),
                limb * 100.0
            ));
        }
        found.body_in += if body > 0.02 { span } else { 0.0 };
        found.limb_in += if limb > 0.02 { span } else { 0.0 };
        if body > 0.03 {
            let at = physics.body(roamer.body).translation();
            let line = format!(
                "in {i} at {:.1} s, {at:.2}: {} body {:.1} at {deepest:.2}, {} \n",
                found.seconds,
                roamer.does(),
                body * 100.0,
                if soil.as_deref().is_some_and(|soil| soil.height(deepest.x, deepest.z) > deepest.y) {
                    "under the ground"
                } else {
                    "in a stone or wood"
                }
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
        }
    }
    OWN.fetch_add(begun.elapsed().as_micros() as u64, Ordering::Relaxed);
    *told += seconds;
    if *told > 10.0 {
        *told = 0.0;
        let mut text = String::new();
        for (i, (roamer, legs, skin)) in animals.iter().enumerate() {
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
                "{i} {} {:.0} s, still {:.0} s, against others {:.0} s | worst foot {} | toe {} | deepest body {:.1} mm, {:.1} s, limb \
                 {:.1} mm, {:.1} s | hangs {:.1} s | knees up {:.1} s | gets nowhere {:.1} s | climbs {:.0} s, up to {:.1} | {} points, {} feet carry | \
                 stays {:.0} s at {:.1} | swims {:.0} s, at most {:.0} s at {:.1} | walks {:.0} s, leaps {:.0} s, {} times | slides {:.1} % of {:.1}, {:.2} standing, pulled {} times | limp {} times, {:.1} s | {}\n",
                roamer.moves(),
                found.seconds,
                found.still,
                found.company,
                range(&found.foot, found.feet_off),
                range(&found.toe, found.toes_off),
                found.body * 100.0,
                found.body_in,
                found.limb * 100.0,
                found.limb_in,
                found.floats,
                found.knees,
                found.nowhere,
                found.climbs,
                found.top,
                skin.parts.iter().map(|(_, points)| points.len()).sum::<usize>(),
                legs.carrying().filter(|carries| *carries).count(),
                found.stays.0,
                found.stays.1,
                found.wet,
                found.swum.0,
                found.swum.1,
                found.walks,
                found.leaps,
                found.leapt,
                found.slid / found.went.max(1e-3) * 100.0,
                found.went,
                found.slips,
                found.pulled,
                found.falls,
                found.limp,
                roamer.name,
            );
        }
        text += &format!("jumps {} in {:.0} s, of all that move\n", jumps.found.len(), jumps.seconds);
        for jump in jumps.found.iter().take(20) {
            text += &format!("  jump: {jump}\n");
        }
        // Goes into a file, or into the messages if none is named.
        let file = std::env::var("TERRARIUM_FEET").unwrap_or_default();
        let _ = std::fs::write(format!("{file}.bad"), &*bad);
        if file.len() < 3 || std::fs::write(&file, &text).is_err() {
            eprint!("{text}");
        }
    }
}

/// `FEET_EVERY` says otherwise, for long runs.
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

    #[test]
    fn a_jump_is_farther_than_it_can_go() {
        let picture = 1.0 / 24.0;
        // Even running, and pushed a little, it is no jump.
        assert!(!is_jump(0.6 * picture + 0.02, 0.6, picture, 0.5));
        assert!(is_jump(0.2, 0.6, picture, 0.5) && is_jump(6.0, 1.2, picture, 4.0));
    }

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
        crate::sources::register(&mut app, &assets);
        app.add_plugins(plugins).init_resource::<crate::edit::Editor>().add_plugins((
            crate::air::AirPlugin,
            crate::ambient::AmbientPlugin,
            crate::camera::CameraPlugin,
            crate::check::CheckPlugin { alone: false },
            crate::fall::FallPlugin,
            crate::habits::HabitPlugin,
            crate::hunt::HuntPlugin,
            crate::legs::LegsPlugin,
            crate::library::LibraryPlugin,
            crate::materials::MaterialsPlugin,
            crate::nature::NaturePlugin,
            crate::pace::PacePlugin,
            crate::roam::RoamPlugin,
            crate::shade::ShadePlugin,
            crate::tide::TidePlugin,
        ));
        app.add_plugins((crate::touch::TouchPlugin, crate::upscale::UpscalePlugin));
        app.add_plugins((crate::world::WorldPlugin(PathBuf::from(scene)), CheckPlugin));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 30.0)));
        app.finish();
        app.cleanup();
        app
    }

    /// `SCENE=scenes/x.json SECONDS_LIVE=120 cargo test animals_fit -- --ignored`
    #[test]
    #[ignore = "takes a minute, and only tells how well they do"]
    fn animals_fit() {
        let scene = std::env::var("SCENE").unwrap_or_else(|_| "scenes/tests/feet.json".into());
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
        for _ in 0..frames {
            app.update();
        }
        let own = OWN.load(Ordering::Relaxed) as f32 / 1000.0;
        let all = started.elapsed().as_secs_f32() * 1000.0 - own;
        let text = format!("{:.2} ms a picture\n", all / frames as f32);
        if let Ok(file) = std::env::var("TERRARIUM_FEET") {
            let before = std::fs::read_to_string(&file).unwrap_or_default();
            let _ = std::fs::write(&file, before + &text);
        }
    }
}
