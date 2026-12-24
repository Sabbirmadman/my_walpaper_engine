//! Opens a scene file in a window, or with `--preview` sends the picture to
//! the live view.
//!
//!     terrarium-engine scenes/forest-pool.json
//!
//! With `--check` it only says whether the file is right. Set `TERRARIUM_TIMES`
//! to see how long each part of drawing takes.

mod air;
mod aside;
mod beside;
mod camera;
mod fall;
mod feet_check;
mod hunt;
mod leaves;
mod legs;
mod library;
mod limp;
mod materials;
mod mips;
mod nature;
mod pack;
mod physics;
mod preview;
mod roam;
mod room;
mod sandbox;
mod scene;
mod shapes;
mod skeleton;
mod soil;
mod solids;
mod sway;
mod times;
mod turns;
mod usage;
mod water;
mod world;

use std::path::PathBuf;

use bevy::{
    asset::io::{AssetSource, AssetSourceBuilder, AssetSourceId},
    prelude::*,
    render::{
        RenderPlugin,
        settings::{InstanceFlags, MemoryHints, RenderCreation, WgpuSettings},
    },
    window::ExitCondition,
    winit::WinitPlugin,
};

#[global_allocator]
static COUNTING: room::Counting = room::Counting;

/// How the graphics card is used.
fn drawing() -> RenderPlugin {
    let settings = WgpuSettings {
        // A build for development would also load the graphics driver's own
        // checks. Those remember everything that was ever drawn, so that memory
        // fills up for as long as it runs, and they slow down each drawing step.
        // `WGPU_VALIDATION=1` brings them back.
        instance_flags: InstanceFlags::VALIDATION_INDIRECT_CALL.with_env(),
        // Loading passes much through memory. In small blocks it is given back.
        memory_hints: MemoryHints::MemoryUsage,
        ..default()
    };
    RenderPlugin { render_creation: RenderCreation::Automatic(Box::new(settings)), ..default() }
}

fn main() -> AppExit {
    let mut path = PathBuf::from("scenes/forest-pool.json");
    let mut preview = false;
    let mut check = false;
    for argument in std::env::args().skip(1) {
        if argument == "--preview" {
            preview = true;
        } else if argument == "--check" {
            check = true;
        } else {
            path = argument.into();
        }
    }

    if check {
        return match scene::Scene::load(&path) {
            Ok(_) => AppExit::Success,
            Err(error) => {
                eprintln!("{error}");
                AppExit::error()
            }
        };
    }

    // Models and textures are found beside the folder it is started from.
    let assets = std::env::current_dir().unwrap_or_default().join("assets");
    let plugins = DefaultPlugins
        .set(AssetPlugin { file_path: assets.to_string_lossy().into(), ..default() })
        .set(drawing());
    let mut app = App::new();
    let folder = assets.to_string_lossy().into_owned();
    let mut reader = AssetSource::get_default_reader(folder);
    let source = AssetSourceBuilder::new(move || Box::new(turns::InTurn(reader())));
    app.register_asset_source(AssetSourceId::Default, source);
    if preview {
        let no_window =
            WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() };
        app.add_plugins(plugins.set(no_window).disable::<WinitPlugin>());
    } else {
        let window = Window { title: "Terrarium".into(), ..default() };
        app.add_plugins(plugins.set(WindowPlugin { primary_window: Some(window), ..default() }));
    }
    app.add_plugins((
        air::AirPlugin,
        aside::AsidePlugin,
        camera::CameraPlugin,
        fall::FallPlugin,
        hunt::HuntPlugin,
        legs::LegsPlugin,
        library::LibraryPlugin,
        limp::LimpPlugin,
        materials::MaterialsPlugin,
        mips::MipsPlugin,
        nature::NaturePlugin,
        roam::RoamPlugin,
        sandbox::SandboxPlugin,
        sway::SwayPlugin,
        world::WorldPlugin(path),
    ));
    if preview {
        app.add_plugins(preview::PreviewPlugin);
    }
    if feet_check::wanted() {
        app.add_plugins(feet_check::CheckPlugin);
    }
    if times::wanted() {
        app.add_plugins(times::TimesPlugin);
    }
    app.run()
}
