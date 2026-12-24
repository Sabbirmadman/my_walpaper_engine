//! Opens a scene file in a window, or with `--preview` sends the picture to
//! the live view.
//!
//!     terrarium-engine scenes/forest-pool.json
//!
//! With `--check` it only says whether the file is right. Set `TERRARIUM_TIMES`
//! to see how long each part of drawing takes.

mod air;
mod camera;
mod fall;
mod legs;
mod library;
mod materials;
mod mips;
mod nature;
mod pack;
mod physics;
mod preview;
mod roam;
mod scene;
mod shapes;
mod soil;
mod solids;
mod times;
mod usage;
mod water;
mod world;

use std::path::PathBuf;

use bevy::{prelude::*, window::ExitCondition, winit::WinitPlugin};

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
    let plugins = DefaultPlugins.set(AssetPlugin { file_path: assets.to_string_lossy().into(), ..default() });
    let mut app = App::new();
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
        camera::CameraPlugin,
        fall::FallPlugin,
        legs::LegsPlugin,
        library::LibraryPlugin,
        materials::MaterialsPlugin,
        mips::MipsPlugin,
        nature::NaturePlugin,
        roam::RoamPlugin,
        world::WorldPlugin(path),
    ));
    if preview {
        app.add_plugins(preview::PreviewPlugin);
    }
    if times::wanted() {
        app.add_plugins(times::TimesPlugin);
    }
    app.run()
}
