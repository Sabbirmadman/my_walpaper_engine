//! Sends the picture to tools/live.mjs instead of opening a window.
//!
//! Each frame goes to standard output as a length (4 bytes, little endian) and
//! a JPEG. Input comes back on standard input, one command per line:
//! `drag X Y`, `pan X Y`, `zoom STEPS`, `watch ANIMAL [DISTANCE] [TURN] [TILT]`,
//! `reset` or `open FILE`. Notes about the scene file
//! go to standard error as `@scene NAME` or `@problem WHAT`, and what the app
//! uses as `@usage {...}`.

use std::{
    collections::VecDeque,
    io::{self, BufRead, Write},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use bevy::{
    app::ScheduleRunnerPlugin,
    camera::RenderTarget,
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        render_asset::RenderAssets,
        render_resource::{
            Buffer, BufferDescriptor, BufferUsages, CommandEncoderDescriptor, MapMode, PipelineCache,
            PollType, TexelCopyBufferInfo, TexelCopyBufferLayout, TextureFormat, TextureUsages,
        },
        renderer::{RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue},
        texture::GpuImage,
    },
};
use jpeg_encoder::{ColorType, Encoder};
use wgpu::SubmissionIndex;

use crate::{
    camera::Orbit,
    roam::Roamer,
    room,
    sandbox::{Sandbox, Want},
    usage,
    world::SceneFile,
};

// A row of this width needs no padding when it is copied from the graphics card.
const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
const FRAMES_PER_SECOND: f64 = 30.0;

pub struct PreviewPlugin;

#[derive(Resource)]
struct Input(Mutex<mpsc::Receiver<String>>);

#[derive(Resource, Clone)]
struct Picture(Handle<Image>);

#[derive(Resource)]
struct Output {
    free: Vec<Buffer>,
    /// Pictures on their way here from the graphics card, oldest first.
    coming: VecDeque<Coming>,
    /// Frames drawn before the first complete one.
    waited: Option<u32>,
    frames: mpsc::SyncSender<Vec<u8>>,
}

struct Coming {
    buffer: Buffer,
    order: SubmissionIndex,
    here: Arc<AtomicBool>,
}

/// So many pictures can be on their way while the next one is drawn, which
/// saves waiting for each.
const ON_THE_WAY: usize = 3;
/// How many are packed at the same time.
const PACKERS: usize = 3;

impl Plugin for PreviewPlugin {
    fn build(&self, app: &mut App) {
        let mut image = Image::new_target_texture(WIDTH, HEIGHT, TextureFormat::Rgba8UnormSrgb, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        usage::report();
        let picture = Picture(app.world_mut().resource_mut::<Assets<Image>>().add(image));

        app.add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(1.0 / FRAMES_PER_SECOND)))
            .insert_resource(Input(Mutex::new(read_input())))
            .insert_resource(picture.clone())
            .add_systems(PostStartup, aim)
            .init_resource::<Watched>()
            .add_systems(First, obey)
            .add_systems(Update, watch.after(crate::nature::live));
        app.sub_app_mut(RenderApp)
            .insert_resource(picture)
            .insert_resource(Output {
                free: Vec::new(),
                coming: VecDeque::new(),
                waited: Some(0),
                frames: write_output(),
            })
            .add_systems(RenderGraph, copy.after(RenderGraphSystems::Submit))
            .add_systems(Render, send.after(RenderSystems::Render));
    }
}

fn read_input() -> mpsc::Receiver<String> {
    let (sender, commands) = mpsc::channel();
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                break;
            }
        }
        // The live view has closed.
        std::process::exit(0);
    });
    commands
}

/// Packs and writes frames beside the drawing. While nobody reads them the
/// queues stay full, which pauses the drawing too.
fn write_output() -> mpsc::SyncSender<Vec<u8>> {
    let (sender, frames) = mpsc::sync_channel::<Vec<u8>>(1);
    let mut packers = Vec::new();
    let mut packed = Vec::new();
    for _ in 0..PACKERS {
        let (to, work) = mpsc::sync_channel::<Vec<u8>>(1);
        let (done, from) = mpsc::sync_channel::<Vec<u8>>(1);
        packers.push(to);
        packed.push(from);
        std::thread::spawn(move || {
            for frame in work {
                let mut jpeg = Vec::with_capacity(1 << 20);
                let result =
                    Encoder::new(&mut jpeg, 94).encode(&frame, WIDTH as u16, HEIGHT as u16, ColorType::Rgba);
                if result.is_err() || done.send(jpeg).is_err() {
                    std::process::exit(0);
                }
            }
        });
    }
    // Handed out in turn and collected in the same turn, so they stay in order.
    std::thread::spawn(move || {
        for (packer, frame) in packers.iter().cycle().zip(frames) {
            if packer.send(frame).is_err() {
                return;
            }
        }
    });
    std::thread::spawn(move || {
        let mut output = io::stdout().lock();
        for from in packed.iter().cycle() {
            let Ok(jpeg) = from.recv() else { return };
            let written = output
                .write_all(&(jpeg.len() as u32).to_le_bytes())
                .and_then(|()| output.write_all(&jpeg))
                .and_then(|()| output.flush());
            if written.is_err() {
                std::process::exit(0);
            }
        }
    });
    sender
}

fn aim(mut commands: Commands, picture: Res<Picture>, camera: Single<Entity, With<Camera3d>>) {
    commands.entity(*camera).insert(RenderTarget::Image(picture.0.clone().into()));
}

/// The animal that the camera follows: which one, from how far, and the angles
/// beside the way it faces and above it.
#[derive(Resource, Default)]
struct Watched(Option<[f32; 4]>);

fn watch(
    watched: Res<Watched>,
    mut sandbox: ResMut<Sandbox>,
    animals: Query<(&Transform, &Roamer)>,
    mut orbit: ResMut<Orbit>,
) {
    // Someone chose one with the mouse. The view can still be turned freely.
    if let Some((place, roamer)) = sandbox.follow.and_then(|animal| animals.get(animal).ok()) {
        orbit.go_along(place.translation + Vec3::Y * 0.05, sandbox.nears.then(|| roamer.length() * 9.0));
        sandbox.nears = false;
        return;
    }
    sandbox.follow = None;
    let Some([which, distance, turn, tilt]) = watched.0 else { return };
    if let Some((place, roamer)) = animals.iter().nth(which as usize) {
        let ahead = roamer.facing * Vec3::Z;
        orbit.watch(
            place.translation + Vec3::Y * 0.05,
            distance,
            ahead.x.atan2(ahead.z).to_degrees() + turn,
            tilt,
        );
    }
}

fn obey(
    mut commands: Commands,
    input: Res<Input>,
    mut orbit: ResMut<Orbit>,
    mut file: ResMut<SceneFile>,
    mut watched: ResMut<Watched>,
    mut sandbox: ResMut<Sandbox>,
) {
    let Ok(input) = input.0.lock() else { return };
    for line in input.try_iter() {
        let (command, rest) = line.split_once(' ').unwrap_or((&line, ""));
        let mut numbers =
            rest.split(' ').filter_map(|word| word.parse::<f32>().ok()).filter(|n| n.is_finite());
        match command {
            "drag" => {
                if let (Some(x), Some(y)) = (numbers.next(), numbers.next()) {
                    orbit.drag(x, y);
                }
            }
            "pan" => {
                if let (Some(x), Some(y)) = (numbers.next(), numbers.next()) {
                    orbit.pan(x, y);
                }
            }
            "zoom" => orbit.zoom(numbers.next().unwrap_or(0.0)),
            "watch" => {
                let mut next = |or: f32| numbers.next().unwrap_or(or);
                watched.0 = Some([next(0.0), next(1.6), next(90.0), next(10.0)]);
            }
            "reset" => {
                watched.0 = None;
                sandbox.follow = None;
                orbit.reset();
            }
            "open" => file.open(PathBuf::from(rest)),
            "memory" => commands.queue(|world: &mut World| eprintln!("{}", room::list(world))),
            _ => sandbox.wants.extend(Want::read(&line)),
        }
    }
}

fn copy(
    mut output: ResMut<Output>,
    picture: Res<Picture>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    shaders: Res<PipelineCache>,
) {
    // The first few frames lack whatever is still being prepared.
    if let Some(waited) = output.waited {
        let ready = waited > 10 && shaders.waiting_pipelines().next().is_none();
        output.waited = (!ready && waited < 600).then_some(waited + 1);
        return;
    }
    let Some(image) = images.get(&picture.0) else { return };
    let buffer = output.free.pop().unwrap_or_else(|| {
        device.create_buffer(&BufferDescriptor {
            label: Some("preview"),
            size: (WIDTH * HEIGHT * 4).into(),
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    });
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        image.texture.as_image_copy(),
        TexelCopyBufferInfo {
            buffer: &buffer,
            layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(WIDTH * 4), rows_per_image: None },
        },
        image.texture_descriptor.size,
    );
    let order = queue.submit([encoder.finish()]);
    let here = Arc::new(AtomicBool::new(false));
    let arrived = here.clone();
    buffer.slice(..).map_async(MapMode::Read, move |_| arrived.store(true, Ordering::Release));
    output.coming.push_back(Coming { buffer, order, here });
}

fn send(mut output: ResMut<Output>, device: Res<RenderDevice>) {
    let _ = device.poll(PollType::Poll);
    while let Some(first) = output.coming.front() {
        if !first.here.load(Ordering::Acquire) {
            if output.coming.len() < ON_THE_WAY {
                return;
            }
            let wait = PollType::Wait { submission_index: Some(first.order.clone()), timeout: None };
            if device.poll(wait).is_err() {
                return;
            }
        }
        let Some(Coming { buffer, .. }) = output.coming.pop_front() else { return };
        let frame = buffer.slice(..).get_mapped_range().map(|pixels| pixels.to_vec());
        buffer.unmap();
        output.free.push(buffer);
        if let Ok(frame) = frame {
            let _ = output.frames.send(frame);
        }
    }
}
