//! Sends the picture to tools/live.mjs instead of opening a window.
//!
//! Each frame goes to standard output as a length (4 bytes, little endian) and
//! a JPEG. Input comes back on standard input, one command per line:
//! `drag X Y`, `pan X Y`, `zoom STEPS`, `reset` or `open FILE`. `fps 30`
//! makes so many pictures a second at most, from 5 to 120. `graphics preset light`
//! or `graphics size full glow off` changes how it is drawn, see graphics.rs. With
//! `TERRARIUM_FPS=30` and `TERRARIUM_GRAPHICS="preset light"` it starts that way,
//! also in a window.
//!
//! For making scenes: `check` looks for things that clip or float and says so in
//! lines that start with `@check` (as one line of JSON with `check json`).
//! `grid on` and `grid off` show the floor grid and what is wrong. `pick X Y`
//! chooses what is at that spot of the picture (from 0 to 1), and nothing without
//! a spot. `outline all` and
//! `outline off` draw a line around everything. With `build on` whatever is new
//! in a scene file is shown while it gets its place, with a line `@build {...}`
//! for each object, and `build again` shows the whole scene that way.
//!
//! `enter` puts someone small into the tank and shows what they see, and `leave`
//! takes them out. With a point of a screen, as in `enter 960 540`, that screen
//! shows it in the engine's own window (own_window.rs) and no pictures come here,
//! if the engine can have one. `keys w a s d shift space c` names all keys that are held at
//! the moment (none lets go of all), and `turn RIGHT DOWN` turns the head, in
//! radians. `@inside true` (or `@inside window`) and `@inside false`
//! say when they are in or out, and
//! `@inside nowhere` that no place is dry and open enough.
//!
//! Notes about the scene file go to standard error as `@scene NAME` or
//! `@problem WHAT`, and what the app uses as `@usage {...}`. A line
//! `@graphics {...}` lists what can be chosen, once it runs.
//!
//! With `--measure 2560x1440` it draws as fast as it can and sends nothing, so
//! that only the drawing counts. See tools/speed.mjs.

use std::{
    collections::VecDeque,
    io::{self, BufRead, Write},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use bevy::{
    app::ScheduleRunnerPlugin,
    camera::RenderTarget,
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderSystems,
        render_asset::RenderAssets,
        render_resource::{
            Buffer, BufferDescriptor, BufferUsages, CommandEncoderDescriptor, MapMode, PipelineCache,
            PollType, TexelCopyBufferInfo, TexelCopyBufferLayout, TextureFormat, TextureUsages,
        },
        renderer::{RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue},
        texture::GpuImage,
    },
    time::TimeSystems,
};
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
use wgpu::SubmissionIndex;

use crate::{
    camera::{Eye, Orbit},
    check::{Checks, Say},
    edit::{Around, Editor},
    follow::Follow,
    graphics::{self, Graphics},
    life::Clock,
    own_window::OwnWindowPlugin,
    pace::Pace,
    player::{Player, Wish},
    times, usage,
    world::SceneFile,
};

/// Whether the pictures go to the engine's own window now, and not here.
#[derive(Resource, Clone, Default)]
pub struct Elsewhere(Arc<AtomicBool>);

impl Elsewhere {
    pub fn set(&self, elsewhere: bool) {
        self.0.store(elsewhere, Ordering::Relaxed);
    }
}

pub struct PreviewPlugin {
    /// How large the pictures are if it is only here to be measured.
    pub measure: Option<UVec2>,
}

#[derive(Resource)]
struct Input(Mutex<mpsc::Receiver<String>>, VecDeque<String>);

/// What the page gets.
#[derive(Resource, Clone)]
pub struct Picture {
    image: Handle<Image>,
    size: UVec2,
}

impl Picture {
    fn new(size: UVec2, images: &mut Assets<Image>) -> Self {
        let mut image = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        Self { image: images.add(image), size }
    }

    /// For the camera to draw into.
    pub fn target(&self) -> RenderTarget {
        RenderTarget::Image(self.image.clone().into())
    }
}

/// A picture as it came from the card, and its size.
type Points = (Vec<u8>, UVec2);

#[derive(Resource)]
struct Output {
    free: Vec<Buffer>,
    /// Pictures on their way here from the graphics card, oldest first.
    coming: VecDeque<Coming>,
    /// Frames drawn before the first complete one.
    waited: Option<u32>,
    opened: Opened,
    /// Nobody gets them while it is measured.
    frames: Option<mpsc::SyncSender<Points>>,
}

struct Coming {
    buffer: Buffer,
    size: UVec2,
    order: SubmissionIndex,
    here: Arc<AtomicBool>,
}

/// Says that another scene was opened. Its first few pictures would lack the
/// ground, so the last one of the old scene stays until all of it is there.
#[derive(Resource, Clone, Default)]
pub struct Opened(pub Arc<AtomicBool>);

/// So many pictures can be on their way while the next one is drawn, which
/// saves waiting for each.
const ON_THE_WAY: usize = 3;
/// After so many pictures and two more, the first one is complete.
const SETTLED: u32 = 8;
/// How many are packed at the same time.
const PACKERS: usize = 3;

impl Plugin for PreviewPlugin {
    fn build(&self, app: &mut App) {
        let mut size = self.measure.unwrap_or(Graphics::default().points());
        // Then its rows need no padding when they are copied from the card.
        size.x = size.x.next_multiple_of(64);
        usage::report();
        let picture = Picture::new(size, &mut app.world_mut().resource_mut::<Assets<Image>>());
        if can_have_window(self.measure.is_some()) {
            app.add_plugins(OwnWindowPlugin);
        } else {
            app.add_plugins(ScheduleRunnerPlugin::run_loop(Duration::ZERO));
        }
        app.insert_resource(Input(Mutex::new(read_input()), VecDeque::new()))
            .insert_resource(picture.clone())
            .add_systems(PostStartup, (|| eprintln!("@graphics {}", graphics::offers()), aim).chain())
            .add_systems(First, obey.before(TimeSystems));
        if self.measure.is_none() {
            app.add_systems(First, rest.before(obey))
                .add_systems(Update, resize.run_if(resource_changed::<Graphics>));
        }
        let (opened, elsewhere) = (Opened::default(), Elsewhere::default());
        app.insert_resource(opened.clone()).insert_resource(elsewhere.clone());
        app.sub_app_mut(RenderApp)
            .insert_resource(picture)
            .insert_resource(elsewhere)
            .insert_resource(Output {
                free: Vec::new(),
                coming: VecDeque::new(),
                waited: Some(0),
                opened,
                frames: self.measure.is_none().then(write_output),
            })
            .add_systems(ExtractSchedule, pass_on)
            .add_systems(RenderGraph, copy.after(RenderGraphSystems::Submit))
            .add_systems(Render, send.after(RenderSystems::Render));
    }
}

/// Whether the live view can open a window for walking around in the tank. On a
/// Mac the engine would be a second app then, and Linux may have no screen, so
/// there the page shows it.
pub fn can_have_window(measure: bool) -> bool {
    cfg!(windows) && !measure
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
fn write_output() -> mpsc::SyncSender<Points> {
    let (sender, frames) = mpsc::sync_channel::<Points>(1);
    let mut packers = Vec::new();
    let mut packed = Vec::new();
    for _ in 0..PACKERS {
        let (to, work) = mpsc::sync_channel::<Points>(1);
        let (done, from) = mpsc::sync_channel::<Vec<u8>>(1);
        packers.push(to);
        packed.push(from);
        std::thread::spawn(move || {
            for (frame, size) in work {
                let mut jpeg = Vec::with_capacity(1 << 20);
                let mut encoder = Encoder::new(&mut jpeg, 94);
                // Colour at half the fineness, as in films. Nobody sees it, and
                // it takes a third less time.
                encoder.set_sampling_factor(SamplingFactor::F_2_2);
                let result = encoder.encode(&frame, size.x as u16, size.y as u16, ColorType::Rgba);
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

fn aim(mut commands: Commands, picture: Res<Picture>, camera: Single<Entity, With<Eye>>) {
    commands.entity(*camera).insert(picture.target());
}

/// Draws into a picture of another size when that was chosen.
fn resize(
    graphics: Res<Graphics>,
    mut picture: ResMut<Picture>,
    mut images: ResMut<Assets<Image>>,
    camera: Single<Entity, With<Eye>>,
    elsewhere: Res<Elsewhere>,
    mut commands: Commands,
) {
    if graphics.points() == picture.size {
        return;
    }
    *picture = Picture::new(graphics.points(), &mut images);
    // The window hands the camera back by itself.
    if !elsewhere.0.load(Ordering::Relaxed) {
        commands.entity(*camera).insert(picture.target());
    }
}

fn pass_on(new: Extract<Res<Picture>>, mut picture: ResMut<Picture>, mut output: ResMut<Output>) {
    if new.size == picture.size {
        return;
    }
    *picture = new.clone();
    output.free.clear();
    // The last one stays until the first of these are there.
    output.waited.get_or_insert(SETTLED);
}

/// Waits until it is time for the next picture, or somebody does something.
fn rest(
    mut input: ResMut<Input>,
    pace: Res<Pace>,
    windows: Query<(), With<Window>>,
    mut last: Local<Option<Instant>>,
) {
    // A window has its own way to wait, in which it hears of keys and the mouse.
    if !windows.is_empty() {
        *last = None;
        return;
    }
    let now = Instant::now();
    let before = last.unwrap_or(now);
    let due = before + pace.wait();
    // Someone who turns the view sends more than there are pictures.
    let soon = before + pace.wait().min(pace.least());
    let Input(commands, waiting) = &mut *input;
    let Ok(commands) = commands.get_mut() else { return };
    loop {
        let left = due.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        // Computers wake up late, and the later the longer they were to sleep.
        std::thread::sleep(left.min(Duration::from_millis(if left.as_millis() > 100 { 20 } else { 4 })));
        waiting.extend(commands.try_iter());
        if !waiting.is_empty() && Instant::now() >= soon {
            break;
        }
    }
    // Counted from when it was due, so that being late once does not add up.
    let now = Instant::now();
    *last =
        Some(if now.saturating_duration_since(due) < Duration::from_millis(20) { due.min(now) } else { now });
}

fn obey(
    mut input: ResMut<Input>,
    mut pace: ResMut<Pace>,
    mut orbit: ResMut<Orbit>,
    mut file: ResMut<SceneFile>,
    mut checks: ResMut<Checks>,
    (mut editor, mut follow): (ResMut<Editor>, ResMut<Follow>),
    (mut clock, mut time): (ResMut<Clock>, ResMut<Time<Virtual>>),
    (mut graphics, mut player): (ResMut<Graphics>, ResMut<Player>),
) {
    let Input(commands, waiting) = &mut *input;
    let Ok(commands) = commands.get_mut() else { return };
    waiting.extend(commands.try_iter());
    if !waiting.is_empty() {
        pace.wake();
    }
    for line in waiting.drain(..) {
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
            "reset" => orbit.reset(),
            // The scene file has changed. A tank in which nothing moves would
            // only see that a second later, but any command wakes it.
            "look" => {}
            "graphics" => {
                if let Err(problem) = graphics.choose(rest) {
                    eprintln!("{problem}");
                }
            }
            "fps" => {
                if let Err(problem) = pace.choose(rest) {
                    eprintln!("{problem}");
                }
            }
            "open" => file.open(PathBuf::from(rest)),
            "check" => {
                checks.say = Some(if rest == "json" { Say::Json } else { Say::Text });
                checks.again = true;
            }
            "grid" => checks.grid = rest != "off",
            "outline" => editor.around = if rest == "all" { Around::All } else { Around::Needed },
            "pick" => match (numbers.next(), numbers.next()) {
                (Some(x), Some(y)) => editor.pick = Some(Vec2::new(x, y)),
                _ => {
                    editor.let_go();
                    follow.let_go();
                }
            },
            "follow" => match (numbers.next(), numbers.next()) {
                (Some(x), Some(y)) => follow.spot = Some(Vec2::new(x, y)),
                // Only the marks go away.
                _ => editor.let_go(),
            },
            // Someone small goes into the tank, and out of it again.
            "enter" => {
                let point = numbers.next().zip(numbers.next()).map(|(x, y)| Vec2::new(x, y).as_ivec2());
                player.enter(point.filter(|_| can_have_window(false)));
            }
            "leave" => player.leave(),
            // Every key that is held now, such as `keys w shift`.
            "keys" => player.wish = Wish::of(rest),
            "turn" => {
                if let (Some(right), Some(down)) = (numbers.next(), numbers.next()) {
                    player.look(right, down);
                }
            }
            // Everything stands still at 0. Otherwise only life goes faster:
            // whatever moves does so as fast as ever.
            "time" => match numbers.next() {
                Some(speed) if speed > 0.0 => {
                    clock.speed = speed.min(1000.0);
                    time.unpause();
                }
                Some(_) => time.pause(),
                None => clock.say = true,
            },
            "life" => clock.say = true,
            "build" if rest == "again" => editor.again(),
            "build" => editor.building = rest != "off",
            _ => {}
        }
    }
}

fn copy(
    mut output: ResMut<Output>,
    elsewhere: Res<Elsewhere>,
    picture: Res<Picture>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    shaders: Res<PipelineCache>,
) {
    if elsewhere.0.load(Ordering::Relaxed) {
        return;
    }
    if output.opened.0.swap(false, Ordering::Relaxed) {
        output.waited = Some(0);
    }
    // The first few frames lack whatever is still being prepared.
    if let Some(waited) = output.waited {
        let ready = waited > SETTLED + 2 && shaders.waiting_pipelines().next().is_none();
        output.waited = (!ready && waited < 600).then_some(waited + 1);
        return;
    }
    let Some(image) = images.get(&picture.image) else { return };
    let buffer = output.free.pop().unwrap_or_else(|| {
        device.create_buffer(&BufferDescriptor {
            label: Some("preview"),
            size: (picture.size.element_product() * 4).into(),
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    });
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        image.texture.as_image_copy(),
        TexelCopyBufferInfo {
            buffer: &buffer,
            layout: TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(picture.size.x * 4),
                rows_per_image: None,
            },
        },
        image.texture_descriptor.size,
    );
    let order = queue.submit([encoder.finish()]);
    let here = Arc::new(AtomicBool::new(false));
    let arrived = here.clone();
    buffer.slice(..).map_async(MapMode::Read, move |_| arrived.store(true, Ordering::Release));
    output.coming.push_back(Coming { buffer, size: picture.size, order, here });
}

fn send(mut output: ResMut<Output>, picture: Res<Picture>, device: Res<RenderDevice>) {
    let _ = device.poll(PollType::Poll);
    while let Some(first) = output.coming.front() {
        if !first.here.load(Ordering::Acquire) {
            if output.coming.len() < ON_THE_WAY {
                return;
            }
            let wait = PollType::Wait { submission_index: Some(first.order.clone()), timeout: None };
            if times::part("waiting for the card", || device.poll(wait)).is_err() {
                return;
            }
        }
        let Some(Coming { buffer, size, .. }) = output.coming.pop_front() else { return };
        let frame = output
            .frames
            .is_some()
            .then(|| buffer.slice(..).get_mapped_range().map(|pixels| pixels.to_vec()));
        buffer.unmap();
        if size == picture.size {
            output.free.push(buffer);
        }
        if let (Some(Ok(frame)), Some(frames)) = (frame, &output.frames) {
            let _ = times::part("waiting for the packers", || frames.send((frame, size)));
        }
    }
}
