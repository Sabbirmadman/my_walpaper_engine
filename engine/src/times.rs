//! Says where the time goes: every four seconds, what each part of drawing took
//! on the graphics card and on the processor.

use std::{
    collections::{BTreeMap, HashSet},
    sync::{LazyLock, Mutex, PoisonError},
    time::{Duration, Instant},
};

use bevy::{
    camera::visibility::VisibilityRange,
    diagnostic::{Diagnostic, DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    prelude::*,
    render::{Render, RenderApp, RenderSystems, diagnostic::RenderDiagnosticsPlugin},
};

use crate::materials::SurfaceMaterial;

/// Whether someone asked for them.
pub fn wanted() -> bool {
    static WANTED: LazyLock<bool> = LazyLock::new(|| std::env::var_os("TERRARIUM_TIMES").is_some());
    *WANTED
}

/// Whether this effect should be left out, to see what it costs. Those are named
/// in `TERRARIUM_WITHOUT`, with commas between them.
pub fn without(effect: &str) -> bool {
    std::env::var("TERRARIUM_WITHOUT").is_ok_and(|names| names.split(',').any(|name| name == effect))
}

/// Milliseconds that parts of the app's own work have taken.
static PARTS: Mutex<BTreeMap<&str, f32>> = Mutex::new(BTreeMap::new());

/// Measures one part of the app's own work, if someone asked for times.
pub fn part<T>(name: &'static str, work: impl FnOnce() -> T) -> T {
    if !wanted() {
        return work();
    }
    let since = Instant::now();
    let made = work();
    *PARTS.lock().unwrap_or_else(PoisonError::into_inner).entry(name).or_default() +=
        since.elapsed().as_secs_f32() * 1000.0;
    made
}

/// Measures the rest of a system that has many ways out, if someone asked for
/// times: until what this gives is dropped.
pub fn rest_of(name: &'static str) -> Option<impl Drop> {
    struct Rest(&'static str, Instant);
    impl Drop for Rest {
        fn drop(&mut self) {
            *PARTS.lock().unwrap_or_else(PoisonError::into_inner).entry(self.0).or_default() +=
                self.1.elapsed().as_secs_f32() * 1000.0;
        }
    }
    wanted().then(|| Rest(name, Instant::now()))
}

/// Adds the time since the last stage ended to the one that ends here.
fn stage_ends(name: &'static str) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let now = Instant::now();
    let last = LAST.lock().unwrap_or_else(PoisonError::into_inner).replace(now);
    if let Some(last) = last {
        *PARTS.lock().unwrap_or_else(PoisonError::into_inner).entry(name).or_default() +=
            (now - last).as_secs_f32() * 1000.0;
    }
}

pub struct TimesPlugin;

impl Plugin for TimesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((RenderDiagnosticsPlugin, FrameTimeDiagnosticsPlugin::default()))
            .insert_resource(Started(Instant::now()))
            .add_systems(PreUpdate, start)
            .add_systems(Last, (stop, tell, count).chain());
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        // Where the processor's time for drawing goes, stage by stage.
        let stages = [
            (RenderSystems::ExtractCommands, "draw: rest"),
            (RenderSystems::PrepareAssets, "draw: take over"),
            (RenderSystems::Queue, "draw: assets, views"),
            (RenderSystems::PhaseSort, "draw: queue"),
            (RenderSystems::PrepareResources, "draw: sort"),
            (RenderSystems::PrepareResourcesBatchPhases, "draw: prepare, room"),
            (RenderSystems::PrepareResourcesFlush, "draw: prepare, batches"),
            (RenderSystems::PrepareBindGroups, "draw: prepare, send"),
            (RenderSystems::Render, "draw: prepare, bind"),
            (RenderSystems::Cleanup, "draw: render"),
        ];
        let mut last = None;
        for (stage, before) in stages {
            let system = (move || stage_ends(before)).before(stage.clone());
            render.add_systems(
                Render,
                match last.replace(stage) {
                    Some(last) => system.after(last),
                    None => system,
                },
            );
        }
    }
}

#[derive(Resource)]
struct Started(Instant);

fn start(mut started: ResMut<Started>) {
    started.0 = Instant::now();
}

/// The app's own part of a frame: moving, deciding and simulating.
fn stop(started: Res<Started>, mut sum: Local<(f32, u32)>, time: Res<Time<Real>>, mut last: Local<Duration>) {
    sum.0 += started.0.elapsed().as_secs_f32() * 1000.0;
    sum.1 += 1;
    if time.elapsed() - *last > Duration::from_secs(4) {
        *last = time.elapsed();
        let parts = std::mem::take(&mut *PARTS.lock().unwrap_or_else(PoisonError::into_inner));
        let parts: Vec<_> =
            parts.iter().map(|(name, all)| format!("{name} {:.2}", all / sum.1 as f32)).collect();
        eprintln!("@time own part {:.1} ms: {}", sum.0 / sum.1 as f32, parts.join(", "));
        *sum = (0.0, 0);
    }
}

fn tell(store: Res<DiagnosticsStore>, time: Res<Time<Real>>, mut last: Local<Duration>) {
    if time.elapsed() - *last < Duration::from_secs(4) {
        return;
    }
    *last = time.elapsed();
    let mut found: Vec<_> = store
        .iter()
        .filter_map(|one| Some((one.average()?, one.path().to_string())))
        .filter(|(value, path)| *value > 0.2 && (path.contains("elapsed") || path.contains("frame_time")))
        .collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    // The same for tools/speed.mjs, only from the last pictures: averages still
    // know how it was before.
    let lately = |one: &Diagnostic| {
        let recent = one.measurements().filter(|taken| taken.time.elapsed() < Duration::from_secs(3));
        let (sum, count) = recent.fold((0.0, 0), |(sum, count), taken| (sum + taken.value, count + 1));
        (count > 0).then(|| sum / f64::from(count))
    };
    let card: Vec<_> = store
        .iter()
        .filter_map(|one| {
            let name = one.path().as_str().strip_prefix("render/")?.strip_suffix("/elapsed_gpu")?;
            Some(format!("{name:?}:{:.3}", lately(one)?))
        })
        .collect();
    let rate =
        store.get(&FrameTimeDiagnosticsPlugin::FRAME_TIME).and_then(lately).map_or(0.0, |ms| 1000.0 / ms);
    eprintln!("@measured {{\"rate\":{rate:.1},\"card\":{{{}}}}}", card.join(","));
    for (value, path) in found.iter().take(28) {
        eprintln!("@time {value:6.2} ms {path}");
    }
}

/// How many triangles the camera sees, with every copy in its present version.
/// Leaves out what the graphics card alone holds, such as water and bubbles.
fn count(
    drawn: Query<(
        &Mesh3d,
        &GlobalTransform,
        &ViewVisibility,
        Option<&VisibilityRange>,
        Option<&MeshMaterial3d<SurfaceMaterial>>,
    )>,
    camera: Single<&GlobalTransform, With<crate::camera::Eye>>,
    meshes: Res<Assets<Mesh>>,
    time: Res<Time<Real>>,
    mut last: Local<Duration>,
) {
    if time.elapsed() - *last < Duration::from_secs(4) {
        return;
    }
    *last = time.elapsed();
    let from = camera.translation();
    let (mut all, mut things, mut held) = (0, 0, 0);
    // Things with the same shape and surface are drawn together.
    let (mut kinds, mut surfaces) = (HashSet::new(), HashSet::new());
    for (mesh, place, seen, range, surface) in &drawn {
        let far = place.translation().distance(from);
        let near = range.is_none_or(|range| range.is_visible_at_all(far));
        let (id, surface) = (mesh.0.id(), surface.map(|surface| surface.0.id()));
        let Some(mesh) = meshes.get(&mesh.0).filter(|_| near && seen.get()) else { continue };
        let Ok(Some(list)) = mesh.try_indices_option() else { continue };
        all += list.len() / 3;
        things += 1;
        kinds.insert((id, surface));
        surfaces.insert(surface);
    }
    for (_, mesh) in meshes.iter() {
        let Ok(Some(list)) = mesh.try_indices_option() else { continue };
        held += mesh.count_vertices() as u64 * mesh.get_vertex_size() + list.len() as u64 * 4;
    }
    let (kinds, surfaces) = (kinds.len(), surfaces.len());
    eprintln!(
        "@time {all} triangles in view, {things} things of {kinds} kinds with {surfaces} surfaces, {} MB of meshes",
        held / 1_000_000
    );
}
