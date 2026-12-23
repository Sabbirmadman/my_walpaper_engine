//! Sends the picture to tools/live.mjs instead of opening a window.
//!
//! Each frame goes to standard output as a length (4 bytes, little endian) and
//! a JPEG. Input comes back on standard input, one command per line:
//! `drag X Y`, `zoom STEPS`, `reset` or `open FILE`. Notes about the scene file
//! go to standard error as `@scene NAME` or `@problem WHAT`.

use std::{
    io::{self, BufRead, Write},
    path::PathBuf,
    sync::{Mutex, mpsc},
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

use crate::{camera::Orbit, world::SceneFile};

// A row of this width needs no padding when it is copied from the graphics card.
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const FRAMES_PER_SECOND: f64 = 30.0;

pub struct PreviewPlugin;

#[derive(Resource)]
struct Input(Mutex<mpsc::Receiver<String>>);

#[derive(Resource, Clone)]
struct Picture(Handle<Image>);

#[derive(Resource)]
struct Output {
    buffer: Option<Buffer>,
    copied: bool,
    /// Frames drawn before the first complete one.
    waited: Option<u32>,
    frames: mpsc::SyncSender<Vec<u8>>,
}

impl Plugin for PreviewPlugin {
    fn build(&self, app: &mut App) {
        let mut image = Image::new_target_texture(WIDTH, HEIGHT, TextureFormat::Rgba8UnormSrgb, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let picture = Picture(app.world_mut().resource_mut::<Assets<Image>>().add(image));

        app.add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(1.0 / FRAMES_PER_SECOND)))
            .insert_resource(Input(Mutex::new(read_input())))
            .insert_resource(picture.clone())
            .add_systems(PostStartup, aim)
            .add_systems(First, obey);
        app.sub_app_mut(RenderApp)
            .insert_resource(picture)
            .insert_resource(Output { buffer: None, copied: false, waited: Some(0), frames: write_output() })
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
/// queue stays full, which pauses the drawing too.
fn write_output() -> mpsc::SyncSender<Vec<u8>> {
    let (sender, frames) = mpsc::sync_channel::<Vec<u8>>(1);
    std::thread::spawn(move || {
        let mut output = io::stdout().lock();
        let mut jpeg = Vec::new();
        for frame in frames {
            jpeg.clear();
            let packed =
                Encoder::new(&mut jpeg, 88).encode(&frame, WIDTH as u16, HEIGHT as u16, ColorType::Rgba);
            let written = packed.map_err(io::Error::other).and_then(|()| {
                output.write_all(&(jpeg.len() as u32).to_le_bytes())?;
                output.write_all(&jpeg)?;
                output.flush()
            });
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

fn obey(input: Res<Input>, mut orbit: ResMut<Orbit>, mut file: ResMut<SceneFile>) {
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
            "zoom" => orbit.zoom(numbers.next().unwrap_or(0.0)),
            "reset" => orbit.reset(),
            "open" => file.open(PathBuf::from(rest)),
            _ => {}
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
    let buffer = output.buffer.get_or_insert_with(|| {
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
            buffer,
            layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(WIDTH * 4), rows_per_image: None },
        },
        image.texture_descriptor.size,
    );
    queue.submit([encoder.finish()]);
    output.copied = true;
}

fn send(mut output: ResMut<Output>, device: Res<RenderDevice>) {
    if !std::mem::take(&mut output.copied) {
        return;
    }
    let Some(buffer) = &output.buffer else { return };
    let slice = buffer.slice(..);
    slice.map_async(MapMode::Read, |_| {});
    if device.poll(PollType::wait_indefinitely()).is_err() {
        return;
    }
    let frame = slice.get_mapped_range().map(|pixels| pixels.to_vec());
    buffer.unmap();
    if let Ok(frame) = frame {
        let _ = output.frames.send(frame);
    }
}
