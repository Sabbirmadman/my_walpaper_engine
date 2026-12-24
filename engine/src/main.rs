//! Opens a scene file in a window, or with `--preview` sends the picture to
//! the live view.
//!
//!     terrarium-engine scenes/forest-pool.json
//!
//! With `--check` it only says whether the file is right. With `--inspect` it
//! builds the scene without drawing it, and says what clips, floats or sticks
//! out of the tank, as text and then as one line of JSON. Set `TERRARIUM_TIMES`
//! to see how long each part of drawing takes. `--measure 2560x1440` draws as
//! fast as it can, for tools/speed.mjs. `--wallpaper FILE` puts it behind the
//! icons of the desktop, on Windows. See wallpaper.rs.

mod air;
mod ambient;
mod away;
mod camera;
mod check;
mod edit;
mod fall;
mod feet_check;
mod fit;
mod flight;
mod follow;
mod graphics;
mod habits;
mod hud;
mod hunt;
mod leaves;
mod legs;
mod library;
mod lie;
mod life;
mod materials;
mod mips;
mod nature;
mod own_window;
mod pace;
mod pack;
mod physics;
mod player;
mod preview;
mod relief;
mod roam;
mod scene;
mod shade;
mod shapes;
mod shell;
mod simpler;
mod skeleton;
mod soil;
mod solids;
mod sources;
#[cfg(any(target_os = "macos", windows))]
mod spare;
mod stages;
mod sway;
mod tide;
mod times;
mod touch;
#[cfg(windows)]
mod tray;
mod upscale;
mod usage;
#[cfg_attr(not(windows), allow(dead_code))]
mod wallpaper;
mod water;
mod ways;
mod world;

use std::{path::PathBuf, time::Duration};

use bevy::{
    app::{ScheduleRunnerPlugin, TaskPoolOptions, TaskPoolPlugin, TaskPoolThreadAssignmentPolicy},
    prelude::*,
    render::{
        RenderPlugin,
        settings::{InstanceFlags, MemoryHints, WgpuSettings},
    },
    window::ExitCondition,
    winit::WinitPlugin,
};

fn main() -> AppExit {
    let mut path = PathBuf::from("scenes/forest-pool.json");
    let mut preview = false;
    let mut check = false;
    let mut inspect = false;
    let mut live = None;
    let mut measure = None;
    let mut wallpaper = None;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        if argument == "--preview" {
            preview = true;
        } else if argument == "--check" {
            check = true;
        } else if argument == "--inspect" {
            inspect = true;
        } else if argument == "--live" {
            live = arguments.next().and_then(|days| days.parse::<f32>().ok()).filter(|&days| days > 0.0);
            if live.is_none() {
                eprintln!("--live needs a number of days, such as 20");
                return AppExit::error();
            }
        } else if argument == "--screens" {
            #[cfg(windows)]
            wallpaper::screens();
            #[cfg(not(windows))]
            println!("[]");
            return AppExit::Success;
        } else if argument == "--wallpaper" {
            wallpaper = arguments.next().map(PathBuf::from);
            if wallpaper.is_none() {
                eprintln!("--wallpaper needs the file with its orders, such as target/live/wallpaper.txt");
                return AppExit::error();
            }
        } else if argument == "--measure" {
            let size = arguments.next().unwrap_or_default();
            let mut sides = size.split('x').filter_map(|side| side.parse().ok());
            let (Some(wide @ 64..=8192), Some(high @ 64..=8192)) = (sides.next(), sides.next()) else {
                eprintln!("--measure needs the size of the picture, such as 2560x1440");
                return AppExit::error();
            };
            measure = Some(UVec2::new(wide, high));
        } else {
            path = argument.into();
        }
    }

    // Those that say something and end would wait for ever for a faulty scene.
    if check || inspect || live.is_some() {
        match scene::Scene::load(&path) {
            Ok(_) if check => return AppExit::Success,
            Ok(_) => {}
            Err(error) => {
                eprintln!("{error}");
                return AppExit::error();
            }
        }
    }

    let wallpaper = match wallpaper {
        None => None,
        Some(_) if !cfg!(windows) => {
            eprintln!("The wallpaper only works on Windows so far.");
            return AppExit::error();
        }
        Some(file) => match wallpaper::Orders::read(&file) {
            Ok(Some(orders)) => {
                let file = std::path::absolute(&file).unwrap_or(file);
                if let Some(home) = &orders.home
                    && let Err(error) = std::env::set_current_dir(home)
                {
                    eprintln!("{} can't be opened: {error}", home.display());
                    return AppExit::error();
                }
                path = orders.scene.clone();
                Some((file, orders))
            }
            _ => {
                eprintln!("{} can't be read, so there is no wallpaper.", file.display());
                return AppExit::error();
            }
        },
    };
    #[cfg(windows)]
    if wallpaper.is_some() && !wallpaper::only_one() {
        eprintln!("There is a wallpaper already.");
        return AppExit::error();
    }

    // Models and textures are found beside the folder it is started from.
    let assets = std::env::current_dir().unwrap_or_default().join("assets");
    // Files are unpacked while there is nothing else to do yet, so all of the
    // processor may help. Later these threads only sleep.
    let loading = TaskPoolThreadAssignmentPolicy {
        min_threads: 2,
        max_threads: 12,
        percent: 0.75,
        on_thread_spawn: None,
        on_thread_destroy: None,
    };
    let compute = TaskPoolThreadAssignmentPolicy { min_threads: 6, percent: 1.0, ..loading.clone() };
    let pools = TaskPoolOptions { io: loading, compute, ..default() };
    let plugins = DefaultPlugins
        .set(AssetPlugin { file_path: assets.to_string_lossy().into(), ..default() })
        .set(TaskPoolPlugin { task_pool_options: pools })
        .set(RenderPlugin {
            // Checking every command to the graphics card takes most of the time
            // of a picture. `WGPU_VALIDATION=1` and `WGPU_DEBUG=1` bring it back.
            render_creation: WgpuSettings {
                instance_flags: InstanceFlags::empty().with_env(),
                // It asks the card for smaller blocks, and leaves less of them empty.
                memory_hints: MemoryHints::MemoryUsage,
                ..default()
            }
            .into(),
            ..default()
        });
    let mut app = App::new();
    sources::register(&mut app, &assets);
    let preview = preview || measure.is_some();
    let no_window =
        WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() };
    if inspect || live.is_some() {
        // Nothing is drawn, so it needs no graphics card.
        let blind = WgpuSettings { backends: None, ..default() };
        let render = RenderPlugin { render_creation: blind.into(), ..default() };
        app.add_plugins(plugins.set(no_window).set(render).disable::<WinitPlugin>());
        app.add_plugins(ScheduleRunnerPlugin::run_loop(if live.is_some() {
            Duration::ZERO
        } else {
            Duration::from_millis(16)
        }));
    } else if preview {
        let plugins = plugins.set(no_window);
        app.add_plugins(if preview::can_have_window(measure.is_some()) {
            plugins
        } else {
            plugins.disable::<WinitPlugin>()
        });
    } else if let Some((_file, _orders)) = wallpaper {
        #[cfg(windows)]
        {
            let window = WindowPlugin {
                primary_window: Some(wallpaper::window(&_orders)),
                exit_condition: ExitCondition::DontExit,
                close_when_requested: false,
                ..default()
            };
            app.add_plugins(plugins.set(window));
            app.add_plugins(wallpaper::WallpaperPlugin { file: _file, orders: _orders });
        }
    } else {
        let window = Window { title: "Terrarium".into(), ..default() };
        app.add_plugins(plugins.set(WindowPlugin { primary_window: Some(window), ..default() }));
    }
    app.init_resource::<edit::Editor>().add_plugins((
        air::AirPlugin,
        ambient::AmbientPlugin,
        camera::CameraPlugin,
        check::CheckPlugin { alone: inspect },
        fall::FallPlugin,
        hunt::HuntPlugin,
        legs::LegsPlugin,
        (library::LibraryPlugin, simpler::SimplerPlugin),
        materials::MaterialsPlugin,
        nature::NaturePlugin,
        pace::PacePlugin,
        roam::RoamPlugin,
        (shade::ShadePlugin, sway::SwayPlugin),
        tide::TidePlugin,
        world::WorldPlugin(path),
    ));
    if !inspect && live.is_none() {
        app.add_plugins((mips::MipsPlugin, edit::EditPlugin));
    }
    app.add_plugins((
        away::AwayPlugin,
        follow::FollowPlugin,
        graphics::GraphicsPlugin,
        habits::HabitPlugin,
        life::LifePlugin,
        player::PlayerPlugin,
        touch::TouchPlugin,
        upscale::UpscalePlugin,
    ));
    if let Some(days) = live {
        app.add_plugins(life::TrialPlugin { days });
    }
    if preview {
        app.add_plugins(preview::PreviewPlugin { measure });
    }
    if feet_check::wanted() {
        app.add_plugins(feet_check::CheckPlugin);
    }
    if times::wanted() {
        app.add_plugins(times::TimesPlugin);
    }
    app.run()
}
