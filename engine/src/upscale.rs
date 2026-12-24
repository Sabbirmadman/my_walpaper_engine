//! Draws a smaller picture and makes the full one from it, which saves more
//! than half of the drawing. Every picture is shifted by another part of a
//! point, and upscale.wesl puts what they show together. That also smooths
//! edges, so nothing else has to.
//!
//! Only the drawing knows about the smaller size. Everything else, such as the
//! window and where the mouse is, goes by the full one.

use std::mem::swap;

use bevy::{
    asset::{embedded_asset, load_embedded_asset},
    camera::{CameraOutputMode, NormalizedRenderTarget},
    core_pipeline::{
        Core3d, Core3dSystems, FullscreenShader,
        prepass::{DepthPrepass, MotionVectorPrepass, ViewPrepassTextures},
        upscaling::upscaling,
    },
    diagnostic::FrameCount,
    image::ToExtents,
    platform::collections::HashMap,
    prelude::*,
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        camera::{ExtractedCamera, MipBias, TemporalJitter},
        diagnostic::RecordDiagnostics,
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        render_resource::{binding_types::*, *},
        renderer::{RenderContext, RenderDevice, ViewQuery},
        texture::{CachedTexture, TextureCache},
        view::{ExtractedView, ViewTarget, prepare_view_targets},
    },
};
use bytemuck::{Pod, Zeroable};

/// On a camera, draws it smaller and scales it up. It takes the place of
/// smoothing over time, sharpening and dithering, and of the way to the window,
/// so the camera writes nothing itself.
#[derive(Component, Clone, ExtractComponent)]
#[extract_app(RenderApp)]
#[require(TemporalJitter, MipBias, DepthPrepass, MotionVectorPrepass)]
pub struct Upscale {
    /// How many times smaller, along each side. With 1 it only smooths.
    pub ratio: f32,
    /// Draws no more rows than this, however large the full picture is.
    pub most: Option<u32>,
    /// From 0 to 1.
    pub sharpness: f32,
    /// Whether it puts several pictures together. It has to unless the ratio is 1.
    pub over_time: bool,
    small: UVec2,
    full: UVec2,
    aside: Option<NormalizedRenderTarget>,
}

impl Upscale {
    pub fn new(ratio: f32, sharpness: f32) -> Self {
        Self {
            ratio: ratio.clamp(1.0, 3.0),
            most: None,
            sharpness,
            over_time: true,
            small: UVec2::ONE,
            full: UVec2::ONE,
            aside: None,
        }
    }

    /// How much finer scans are drawn than usual, because the full picture
    /// shows more of them than each small one.
    pub fn finer(&self) -> MipBias {
        MipBias(-1.0 - self.ratio.log2())
    }

    fn small(&self, full: UVec2) -> UVec2 {
        let least = self.most.map_or(1.0, |most| full.y as f32 / most as f32);
        (full.as_vec2() / self.ratio.max(least)).round().as_uvec2().max(UVec2::ONE)
    }
}

/// Matches `Sizes` in upscale.wesl.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Sizes {
    small: Vec2,
    full: Vec2,
    jitter: Vec2,
    sharpness: f32,
    /// 1 if only this picture counts.
    alone: f32,
}

/// The full picture until now, and the one that is being made.
#[derive(Component)]
struct Kept {
    before: CachedTexture,
    next: CachedTexture,
}

const KEPT: TextureFormat = TextureFormat::Rgba16Float;

#[derive(Resource)]
struct Pipelines {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    shader: Handle<Shader>,
    vertex: VertexState,
    grow: CachedRenderPipelineId,
    /// One for each kind of window.
    sharpen: HashMap<TextureFormat, CachedRenderPipelineId>,
}

pub struct UpscalePlugin;

impl Plugin for UpscalePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "upscale.wesl");
        app.add_plugins(ExtractComponentPlugin::<Upscale>::default());
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render
            .add_systems(RenderStartup, set_up)
            .add_systems(
                Render,
                (
                    // Before anything asks how large the picture is.
                    shrink.after(RenderSystems::ExtractCommands).before(RenderSystems::CreateViews),
                    stand_apart.after(prepare_view_targets).before(RenderSystems::PrepareResources),
                    prepare.in_set(RenderSystems::PrepareResources),
                    stand_apart.after(RenderSystems::PrepareResources).before(RenderSystems::Render),
                ),
            )
            .add_systems(Core3d, scale_up.after(Core3dSystems::PostProcess).before(upscaling));
    }
}

/// Spreads numbers evenly from 0 to 1, whatever their count.
fn halton(mut index: u32, base: u32) -> f32 {
    let (mut part, mut sum) = (1.0, 0.0);
    while index > 0 {
        part /= base as f32;
        sum += part * (index % base) as f32;
        index /= base;
    }
    sum
}

/// The shift of this picture, from -0.5 to 0.5 of its points.
fn shift(picture: u32, ratio: f32) -> Vec2 {
    // Then each point of the full picture is met as often as without scaling.
    let round = (8.0 * ratio * ratio).ceil() as u32;
    let index = picture % round + 1;
    Vec2::new(halton(index, 2), halton(index, 3)) - 0.5
}

fn shrink(
    mut views: Query<(&mut Upscale, &mut ExtractedCamera, &mut ExtractedView, &mut TemporalJitter)>,
    pictures: Res<FrameCount>,
) {
    for (mut upscale, mut camera, mut view, mut jitter) in &mut views {
        let Some(full) = camera.physical_target_size else { continue };
        let small = upscale.small(full);
        (upscale.full, upscale.small) = (full, small);
        camera.physical_target_size = Some(small);
        camera.physical_viewport_size = Some(small);
        view.viewport = UVec4::new(0, 0, small.x, small.y);
        let ratio = full.y as f32 / small.y as f32;
        jitter.offset = if upscale.over_time { shift(pictures.0, ratio) } else { Vec2::ZERO };
    }
}

/// Cameras that draw to the same place share the pictures they work with, also
/// those of depth, as if all were equally large. So while these are made, this
/// one seems to draw elsewhere. The second run puts everything back.
fn stand_apart(mut views: Query<(&mut Upscale, &mut ExtractedCamera)>) {
    for (mut upscale, mut camera) in &mut views {
        swap(&mut upscale.aside, &mut camera.target);
    }
}

fn set_up(
    mut commands: Commands,
    device: Res<RenderDevice>,
    server: Res<AssetServer>,
    fullscreen: Res<FullscreenShader>,
    cache: Res<PipelineCache>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "upscale",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                uniform_buffer_sized(false, BufferSize::new(size_of::<Sizes>() as u64)),
                sampler(SamplerBindingType::Filtering),
                texture_2d(TextureSampleType::Float { filterable: true }),
                texture_2d(TextureSampleType::Float { filterable: true }),
                texture_2d(TextureSampleType::Float { filterable: true }),
                texture_depth_2d(),
            ),
        ),
    );
    let shader = load_embedded_asset!(server.as_ref(), "upscale.wesl");
    let vertex = fullscreen.to_vertex_state();
    let grow = cache.queue_render_pipeline(pipeline("grow", &layout, &shader, &vertex, KEPT));
    let sampler = device.create_sampler(&SamplerDescriptor {
        label: Some("upscale"),
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        ..default()
    });
    commands.insert_resource(Pipelines {
        layout,
        sampler,
        shader,
        vertex,
        grow,
        sharpen: HashMap::default(),
    });
}

fn pipeline(
    name: &'static str,
    layout: &BindGroupLayoutDescriptor,
    shader: &Handle<Shader>,
    vertex: &VertexState,
    format: TextureFormat,
) -> RenderPipelineDescriptor {
    RenderPipelineDescriptor {
        label: Some(name.into()),
        layout: vec![layout.clone()],
        vertex: vertex.clone(),
        fragment: Some(FragmentState {
            shader: shader.clone(),
            entry_point: Some(name.into()),
            targets: vec![Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL })],
            ..default()
        }),
        ..default()
    }
}

fn prepare(
    mut commands: Commands,
    pipelines: Option<ResMut<Pipelines>>,
    cache: Res<PipelineCache>,
    mut textures: ResMut<TextureCache>,
    device: Res<RenderDevice>,
    pictures: Res<FrameCount>,
    mut views: Query<(Entity, &Upscale, &ViewTarget, &mut ExtractedCamera)>,
) {
    let Some(mut pipelines) = pipelines else { return };
    for (entity, upscale, target, mut camera) in &mut views {
        // Only now, because without an output it would get nothing to draw to.
        camera.output_mode = CameraOutputMode::Skip;
        if let Some(format) = target.out_texture_view_format() {
            let Pipelines { layout, shader, vertex, sharpen, .. } = &mut *pipelines;
            sharpen.entry(format).or_insert_with(|| {
                cache.queue_render_pipeline(pipeline("sharpen", layout, shader, vertex, format))
            });
        }
        let mut one = |label| {
            let descriptor = TextureDescriptor {
                label: Some(label),
                size: upscale.full.to_extents(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: KEPT,
                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            };
            textures.get(&device, descriptor)
        };
        let (even, odd) = (one("full picture, even"), one("full picture, odd"));
        let (before, next) = if pictures.0.is_multiple_of(2) { (even, odd) } else { (odd, even) };
        commands.entity(entity).insert(Kept { before, next });
    }
}

fn scale_up(
    view: ViewQuery<(&Upscale, &ViewTarget, &ViewPrepassTextures, &TemporalJitter, &Kept)>,
    pipelines: Option<Res<Pipelines>>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (upscale, target, before_drawing, jitter, kept) = view.into_inner();
    let Some(pipelines) = pipelines else { return };
    let sharpen = target.out_texture_view_format().and_then(|format| pipelines.sharpen.get(&format));
    let (Some(grow), Some(sharpen), Some(motion), Some(depth), Some(out)) = (
        cache.get_render_pipeline(pipelines.grow),
        sharpen.and_then(|id| cache.get_render_pipeline(*id)),
        &before_drawing.motion_vectors,
        &before_drawing.depth,
        target.out_texture_color_attachment(Some(LinearRgba::BLACK)),
    ) else {
        return;
    };
    let sizes = Sizes {
        small: upscale.small.as_vec2(),
        full: upscale.full.as_vec2(),
        jitter: jitter.offset,
        sharpness: upscale.sharpness,
        alone: if upscale.over_time { 0.0 } else { 1.0 },
    };
    let sizes = ctx.render_device().create_buffer_with_data(&BufferInitDescriptor {
        label: Some("upscale"),
        contents: bytemuck::bytes_of(&sizes),
        usage: BufferUsages::UNIFORM,
    });
    let layout = cache.get_bind_group_layout(&pipelines.layout);
    let [grown, sharpened] = [&kept.before, &kept.next].map(|full| {
        ctx.render_device().create_bind_group(
            "upscale",
            &layout,
            &BindGroupEntries::sequential((
                sizes.as_entire_binding(),
                &pipelines.sampler,
                target.main_texture_view(),
                &full.default_view,
                &motion.texture.default_view,
                &depth.texture.default_view,
            )),
        )
    });
    let next = RenderPassColorAttachment {
        view: &kept.next.default_view,
        depth_slice: None,
        resolve_target: None,
        ops: Operations::default(),
    };

    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let span = diagnostics.time_span(ctx.command_encoder(), "upscale");
    for (name, pipeline, group, attachment) in
        [("grow", grow, &grown, next), ("sharpen", sharpen, &sharpened, out)]
    {
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some(name),
            color_attachments: &[Some(attachment)],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_render_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
    }
    span.end(ctx.command_encoder());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_thirds_of_each_side_are_drawn() {
        let upscale = Upscale::new(1.5, 0.5);
        assert_eq!(upscale.small(UVec2::new(1920, 1080)), UVec2::new(1280, 720));
        assert_eq!(upscale.small(UVec2::ZERO), UVec2::ONE);
        assert_eq!(Upscale::new(1.0, 0.5).small(UVec2::new(1921, 1081)), UVec2::new(1921, 1081));
    }

    #[test]
    fn the_shifts_cover_a_point_evenly() {
        let round: Vec<_> = (0..18).map(|picture| shift(picture, 1.5)).collect();
        assert!(round.iter().all(|at| at.abs().max_element() <= 0.5));
        let middle = round.iter().sum::<Vec2>() / 18.0;
        assert!(middle.length() < 0.05, "{middle}");
        assert_eq!(shift(18, 1.5), shift(0, 1.5));
        // Every quarter of the point gets its share.
        for corner in [Vec2::new(1.0, 1.0), Vec2::new(-1.0, 1.0), Vec2::new(1.0, -1.0), Vec2::new(-1.0, -1.0)]
        {
            assert!(round.iter().filter(|at| (**at * corner).min_element() > 0.0).count() >= 3);
        }
    }
}
