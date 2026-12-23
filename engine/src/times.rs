//! Says where the time goes: every four seconds, what each part of drawing took
//! on the graphics card and on the processor.

use std::{
    sync::LazyLock,
    time::{Duration, Instant},
};

use bevy::{
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    prelude::*,
    render::diagnostic::RenderDiagnosticsPlugin,
};

/// Whether someone asked for them.
pub fn wanted() -> bool {
    static WANTED: LazyLock<bool> = LazyLock::new(|| std::env::var_os("TERRARIUM_TIMES").is_some());
    *WANTED
}

pub struct TimesPlugin;

impl Plugin for TimesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((RenderDiagnosticsPlugin, FrameTimeDiagnosticsPlugin::default()))
            .insert_resource(Started(Instant::now()))
            .add_systems(First, start)
            .add_systems(Last, (stop, tell).chain());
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
        eprintln!("@time own part {:.1} ms", sum.0 / sum.1 as f32);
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
    for (value, path) in found.iter().take(28) {
        eprintln!("@time {value:6.2} ms {path}");
    }
}
