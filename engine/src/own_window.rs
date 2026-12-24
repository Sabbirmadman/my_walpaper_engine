//! The engine's own window, for walking around in the tank. The page gets each
//! picture packed, unpacks it and shows it a while later, which the hand feels.
//! Here each picture goes straight to the screen, and keys and mouse are read here.
//!
//! It is the same running tank, so everything in it goes on where it was. The
//! window fills the screen that the page is on. Escape closes it, and then the
//! page has the picture again.
//!
//! The camera draws into an image, which is then copied to the window. Drawing
//! into the window itself was much slower: on Windows, asking for its next image
//! waits until the card is done with the last picture, and Bevy asks before it
//! prepares the next one. So the card and the processor took turns, with the
//! hand already read. Here the window is asked after the picture is on its way.

use bevy::{
    camera::{ImageRenderTarget, RenderTarget},
    input::{InputSystems, mouse::AccumulatedMouseMotion},
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_asset::RenderAssets,
        render_resource::{CommandEncoderDescriptor, TextureFormat},
        renderer::{RenderDevice, RenderQueue},
        sync_world::MainEntity,
        texture::GpuImage,
        view::{ExtractedWindow, prepare_windows},
    },
    window::{
        CursorGrabMode, CursorOptions, Monitor, MonitorSelection, PresentMode, RawHandleWrapper, WindowMode,
    },
};

use wgpu::util::TextureBlitter;

use crate::{
    camera::{Eye, glide},
    edit::Editor,
    graphics::Graphics,
    player::{Player, Wish},
    preview::{Elsewhere, Picture},
    upscale::Upscale,
};

/// So far the head turns for each step of the mouse, in radians. The page does
/// the same.
const TURN: f32 = 0.0022;
/// The window is only shown with a picture in it, which takes so many.
const READY: u32 = 4;
/// The keys are explained for so many seconds.
const HINT: f32 = 9.0;

/// The window, while there is one.
#[derive(Resource, Default)]
struct Stage {
    window: Option<Entity>,
    size: UVec2,
    /// Pictures since it draws into the window.
    drawn: u32,
    since: f32,
}

/// The window that is drawn for, and the image that the camera draws into.
#[derive(Resource, Clone, Default, ExtractResource)]
#[extract_app(RenderApp)]
struct Shown(Option<(Entity, Handle<Image>)>);

pub struct OwnWindowPlugin;

impl Plugin for OwnWindowPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(ExtractResourcePlugin::<Shown>::default())
            .init_resource::<Shown>()
            .init_resource::<Stage>()
            .add_systems(PreUpdate, read.after(InputSystems))
            .add_systems(Update, change.after(glide));
        app.sub_app_mut(RenderApp).add_systems(
            Render,
            (ask, show).chain().after(RenderSystems::Render).before(RenderSystems::Cleanup),
        );
    }
}

/// Has Bevy ask the window for its next image, which it otherwise leaves out,
/// because no camera draws into the window.
fn ask(world: &mut World, windows: &mut QueryState<(MainEntity, &mut ExtractedWindow)>) {
    let shown = world.get_resource::<Shown>().and_then(|shown| shown.0.clone());
    let Some((wanted, _)) = shown else { return };
    for (entity, mut window) in windows.iter_mut(world) {
        window.needs_initial_present |= entity == wanted;
    }
    if let Err(problem) = world.run_system_cached(prepare_windows) {
        error!("The window gave no image: {problem}");
    }
}

/// Copies the picture into the window.
fn show(
    shown: Option<Res<Shown>>,
    images: Res<RenderAssets<GpuImage>>,
    mut windows: Query<(MainEntity, &mut ExtractedWindow)>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut copier: Local<Option<(TextureFormat, TextureBlitter)>>,
) {
    let Some((wanted, picture)) = shown.as_ref().and_then(|shown| shown.0.as_ref()) else { return };
    for (entity, mut window) in &mut windows {
        if entity != *wanted {
            continue;
        }
        window.needs_initial_present = false;
        let Some(image) = images.get(picture) else { continue };
        let Some((format, view)) =
            window.swap_chain_texture_view_format.zip(window.swap_chain_texture_view.as_ref())
        else {
            continue;
        };
        if window.swap_chain_texture.is_none() {
            continue;
        }
        if copier.as_ref().is_none_or(|(known, _)| *known != format) {
            *copier = Some((format, TextureBlitter::new(device.wgpu_device(), format)));
        }
        let Some((_, copier)) = copier.as_ref() else { continue };
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
        copier.copy(device.wgpu_device(), &mut encoder, &image.texture_view, view);
        queue.submit([encoder.finish()]);
        window.present(&queue);
    }
}

/// Opens and closes it.
#[expect(clippy::too_many_arguments, reason = "each is something Bevy hands in")]
fn change(
    mut commands: Commands,
    mut stage: ResMut<Stage>,
    mut player: ResMut<Player>,
    mut editor: ResMut<Editor>,
    camera: Single<(Entity, &mut Upscale), With<Eye>>,
    monitors: Query<(Entity, &Monitor)>,
    mut windows: Query<(&mut Window, Has<RawHandleWrapper>)>,
    (elsewhere, picture, graphics): (Res<Elsewhere>, Res<Picture>, Res<Graphics>),
    mut shown: ResMut<Shown>,
    mut images: ResMut<Assets<Image>>,
    time: Res<Time<Real>>,
) {
    let (camera, mut upscale) = camera.into_inner();
    let Some(entity) = stage.window else {
        let Some(point) = player.wants_window().filter(|_| player.is_inside()) else { return };
        let screen = monitors.iter().find(|(_, monitor)| {
            let size = UVec2::new(monitor.physical_width, monitor.physical_height).as_ivec2();
            let on = point - monitor.physical_position;
            on.cmpge(IVec2::ZERO).all() && on.cmplt(size).all()
        });
        let screen = screen.map_or(MonitorSelection::Primary, |(entity, _)| MonitorSelection::Entity(entity));
        let window = Window {
            title: "Terrarium".into(),
            mode: WindowMode::BorderlessFullscreen(screen),
            // The newest picture counts, and older ones that wait are left out.
            present_mode: PresentMode::AutoNoVsync,
            desired_maximum_frame_latency: std::num::NonZero::new(1),
            focused: false,
            visible: false,
            ..default()
        };
        *stage = Stage { window: Some(commands.spawn(window).id()), ..default() };
        return;
    };
    let window = windows.get_mut(entity).ok();
    if window.is_none() || !player.is_inside() {
        // Closed by its own system, such as with Alt and F4, or left.
        player.leave();
        commands.entity(camera).insert(picture.target());
        elsewhere.set(false);
        shown.0 = None;
        (editor.keys, upscale.most) = (None, None);
        if window.is_some() {
            commands.entity(entity).despawn();
        }
        *stage = Stage::default();
        return;
    }
    let Some((mut window, there)) = window else { return };
    if !there {
        return;
    }
    let size = window.physical_size();
    if size.min_element() == 0 {
        return;
    }
    // Made anew when the screen gets another size.
    if shown.0.as_ref().is_none_or(|_| stage.size != size) {
        let image = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
        let image = images.add(image);
        let scale_factor = window.scale_factor();
        commands
            .entity(camera)
            .insert(RenderTarget::Image(ImageRenderTarget { handle: image.clone(), scale_factor }));
        shown.0 = Some((entity, image));
        elsewhere.set(true);
        stage.size = size;
        return;
    }
    // As many rows as for the page, also on a large screen. Quick matters more
    // here than fine, and the rest is made from the pictures before.
    let rows = Some((graphics.points().y as f32 / upscale.ratio) as u32);
    if upscale.most != rows {
        upscale.most = rows;
    }
    stage.drawn += 1;
    if stage.drawn == READY {
        window.visible = true;
    }
    // Only a window that is shown can come to the front.
    if stage.drawn == READY + 1 || player.calls_window() {
        window.focused = true;
    }
    stage.since += time.delta_secs();
    let left = (HINT - stage.since).min(1.0);
    editor.keys = (left > 0.0).then_some(left);
}

/// Keys and mouse, right before everything else of a picture.
fn read(
    stage: Res<Stage>,
    mut player: ResMut<Player>,
    mut windows: Query<(&Window, &mut CursorOptions)>,
    keys: Res<ButtonInput<KeyCode>>,
    motion: Res<AccumulatedMouseMotion>,
) {
    let Some((window, mut cursor)) = stage.window.and_then(|entity| windows.get_mut(entity).ok()) else {
        return;
    };
    // In front of another program the mouse belongs to that one.
    let mine = window.focused && window.visible;
    let grab = if mine { CursorGrabMode::Locked } else { CursorGrabMode::None };
    if cursor.grab_mode != grab {
        (cursor.grab_mode, cursor.visible) = (grab, !mine);
    }
    if !mine {
        player.wish = Wish::default();
        return;
    }
    // On release, or the page behind it would get the rest of the key.
    if keys.just_released(KeyCode::Escape) {
        player.leave();
        return;
    }
    // One that was only tapped may be up again already.
    let held = |all: [KeyCode; 2]| keys.any_pressed(all) || keys.any_just_pressed(all);
    let part = |all| held(all) as u8 as f32;
    use KeyCode::*;
    player.wish = Wish {
        way: Vec2::new(
            part([KeyD, ArrowRight]) - part([KeyA, ArrowLeft]),
            part([KeyW, ArrowUp]) - part([KeyS, ArrowDown]),
        ),
        fast: held([ShiftLeft, ShiftRight]),
        jump: held([Space, Space]),
        low: held([KeyC, KeyC]),
    };
    if motion.delta != Vec2::ZERO {
        player.look(motion.delta.x * TURN, motion.delta.y * TURN);
    }
}
