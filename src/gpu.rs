//! Draws the tank with the graphics card, to a window or to a plain image.

use std::sync::Arc;

use image::{RgbaImage, imageops};
use terrarium::tank::{SCENE, Species, Tank, Vec2, vec2};
use winit::{dpi::PhysicalSize, window::Window};

type Error = Box<dyn std::error::Error>;

const MAX_SPRITES: usize = 256;
/// Width of a sprite cell compared with the animal inside it.
const CELL_PADDING: f32 = 256.0 / 244.0;
const STRIP_CORNERS: u32 = 34;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    scene: [f32; 2],
    cover: [f32; 2],
    time: f32,
    light: f32,
    padding: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Sprite {
    centre: [f32; 2],
    half_size: [f32; 2],
    cell: f32,
    beat: f32,
    facing: f32,
    angle: f32,
    depth: f32,
    kind: u32,
}

const FISH: u32 = 0;
const BUTTERFLY: u32 = 1;
const FOOD: u32 = 2;
const BUBBLE: u32 = 3;

enum Output {
    Window { window: Arc<Window>, surface: wgpu::Surface<'static>, config: wgpu::SurfaceConfiguration },
    Image { texture: wgpu::Texture, buffer: wgpu::Buffer, row_bytes: u32 },
}

pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    output: Output,
    scene_pipeline: wgpu::RenderPipeline,
    sprite_pipeline: wgpu::RenderPipeline,
    bindings: wgpu::BindGroup,
    globals: wgpu::Buffer,
    sprites: wgpu::Buffer,
}

/// Size of the artwork relative to the window when it covers it completely.
fn cover(width: f32, height: f32) -> [f32; 2] {
    let zoom = (width / SCENE.x).max(height / SCENE.y);
    [SCENE.x * zoom / width, SCENE.y * zoom / height]
}

/// Turn a position in the window, 0..1 on each axis, into one in the artwork.
pub fn window_to_scene(x: f32, y: f32, width: f32, height: f32) -> Vec2 {
    let [cover_x, cover_y] = cover(width, height);
    vec2(((x - 0.5) / cover_x + 0.5) * SCENE.x, ((y - 0.5) / cover_y + 0.5) * SCENE.y)
}

impl Gpu {
    pub async fn for_window(window: Arc<Window>) -> Result<Self, Error> {
        let instance = instance();
        let surface = instance.create_surface(window.clone())?;
        let (adapter, device, queue) = connect(&instance, Some(&surface)).await?;
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("this graphics card cannot draw to the window")?;
        config.present_mode = wgpu::PresentMode::AutoVsync;
        config.desired_maximum_frame_latency = 1;
        let format = config.format.add_srgb_suffix();
        config.view_formats = vec![format];
        surface.configure(&device, &config);
        Self::new(device, queue, format, Output::Window { window, surface, config })
    }

    pub async fn for_image(width: u32, height: u32) -> Result<Self, Error> {
        let (_, device, queue) = connect(&instance(), None).await?;
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("finished image"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let row_bytes = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("finished image"),
            size: (row_bytes * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self::new(device, queue, format, Output::Image { texture, buffer, row_bytes })
    }

    fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        output: Output,
    ) -> Result<Self, Error> {
        let load = |bytes: &[u8]| image::load_from_memory(bytes).map(|picture| picture.to_rgba8());
        let srgb = wgpu::TextureFormat::Rgba8UnormSrgb;
        let scene = upload(&device, &queue, load(include_bytes!("../assets/scene.jpg"))?, srgb, 1);
        let masks = load(include_bytes!("../assets/masks.png"))?;
        let masks = upload(&device, &queue, masks, wgpu::TextureFormat::Rgba8Unorm, 1);
        // Smaller copies keep distant fish smooth instead of shimmering.
        let atlas = upload(&device, &queue, load(include_bytes!("../assets/sprites.png"))?, srgb, 4);

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let globals = buffer("globals", size_of::<Globals>(), wgpu::BufferUsages::UNIFORM);
        let sprites = buffer("sprites", size_of::<Sprite>() * MAX_SPRITES, wgpu::BufferUsages::VERTEX);

        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty,
            count: None,
        };
        let picture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tank"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entry(2, picture),
                entry(3, picture),
                entry(4, picture),
            ],
        });
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tank"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&scene) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&masks) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&atlas) },
            ],
        });

        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tank"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |vertex, fragment, buffers: &[_], blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(vertex),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let scene_pipeline = pipeline("scene_vertex", "scene_fragment", &[], None);
        let sprite_pipeline = pipeline(
            "sprite_vertex",
            "sprite_fragment",
            &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Sprite>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x2, 1 => Float32x2, 2 => Float32, 3 => Float32,
                    4 => Float32, 5 => Float32, 6 => Float32, 7 => Uint32
                ],
            })],
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        );
        Ok(Self { device, queue, output, scene_pipeline, sprite_pipeline, bindings, globals, sprites })
    }

    pub fn resize(&mut self, size: PhysicalSize<u32>) {
        if let Output::Window { surface, config, .. } = &mut self.output
            && size.width > 0
            && size.height > 0
        {
            config.width = size.width;
            config.height = size.height;
            surface.configure(&self.device, config);
        }
    }

    /// Draw the tank in the window.
    pub fn show(&self, tank: &Tank, time: f32) {
        use wgpu::CurrentSurfaceTexture as Frame;
        let Output::Window { window, surface, config } = &self.output else { return };
        let frame = match surface.get_current_texture() {
            Frame::Success(frame) | Frame::Suboptimal(frame) => frame,
            Frame::Outdated | Frame::Lost => {
                surface.configure(&self.device, config);
                window.request_redraw();
                return;
            }
            Frame::Timeout | Frame::Occluded | Frame::Validation => return,
        };
        let target = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(config.view_formats[0]),
            ..Default::default()
        });
        let encoder = self.draw(tank, time, &target, config.width, config.height);
        self.queue.submit([encoder.finish()]);
        self.queue.present(frame);
    }

    /// Draw the tank and return the picture as RGB bytes.
    pub fn picture(&self, tank: &Tank, time: f32) -> Result<Vec<u8>, Error> {
        let Output::Image { texture, buffer, row_bytes } = &self.output else {
            return Err("this is drawing to a window".into());
        };
        let (width, height) = (texture.width(), texture.height());
        let mut encoder = self.draw(tank, time, &texture.create_view(&Default::default()), width, height);
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(*row_bytes),
                    rows_per_image: None,
                },
            },
            texture.size(),
        );
        self.queue.submit([encoder.finish()]);
        let (done, ready) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |result| {
            let _ = done.send(result);
        });
        self.device.poll(wgpu::PollType::wait_indefinitely())?;
        ready.recv()??;
        let mut rgb = Vec::with_capacity((width * height * 3) as usize);
        {
            let mapped = buffer.get_mapped_range(..)?;
            for row in mapped.chunks_exact(*row_bytes as usize) {
                for pixel in row[..width as usize * 4].as_chunks::<4>().0 {
                    rgb.extend_from_slice(&pixel[..3]);
                }
            }
        }
        buffer.unmap();
        Ok(rgb)
    }

    fn draw(
        &self,
        tank: &Tank,
        time: f32,
        target: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) -> wgpu::CommandEncoder {
        let globals = Globals {
            scene: [SCENE.x, SCENE.y],
            cover: cover(width as f32, height as f32),
            time,
            light: tank.light,
            padding: [0.0; 2],
        };
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
        let mut sprites = sprites(tank);
        sprites.truncate(MAX_SPRITES);
        self.queue.write_buffer(&self.sprites, 0, bytemuck::cast_slice(&sprites));

        let mut encoder = self.device.create_command_encoder(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("tank"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_bind_group(0, &self.bindings, &[]);
        pass.set_pipeline(&self.scene_pipeline);
        pass.draw(0..4, 0..1);
        pass.set_pipeline(&self.sprite_pipeline);
        pass.set_vertex_buffer(0, self.sprites.slice(..));
        pass.draw(0..STRIP_CORNERS, 0..sprites.len() as u32);
        drop(pass);
        encoder
    }
}

/// Everything that moves, furthest away first.
fn sprites(tank: &Tank) -> Vec<Sprite> {
    let blank = Sprite {
        centre: [0.0; 2],
        half_size: [0.0; 2],
        cell: 0.0,
        beat: 0.0,
        facing: 0.0,
        angle: 0.0,
        depth: 0.0,
        kind: FISH,
    };
    let mut all: Vec<Sprite> = tank
        .fish
        .iter()
        .map(|fish| {
            let half = fish.length / 2.0 * CELL_PADDING * (1.0 - 0.2 * fish.depth);
            let climb = fish.velocity.y / (fish.velocity.x.abs() + 25.0);
            Sprite {
                centre: [fish.position.x, fish.position.y],
                half_size: [half; 2],
                cell: match fish.species {
                    Species::Tetra => 0.0,
                    Species::Platy => 1.0,
                    Species::Angelfish => 2.0,
                },
                beat: fish.beat,
                facing: fish.facing,
                angle: climb.clamp(-0.45, 0.45) * fish.facing,
                depth: fish.depth,
                ..blank
            }
        })
        .collect();
    all.sort_by(|a, b| b.depth.total_cmp(&a.depth));
    all.extend(tank.bubbles.iter().map(|bubble| Sprite {
        centre: [bubble.position.x, bubble.position.y],
        half_size: [bubble.radius; 2],
        kind: BUBBLE,
        ..blank
    }));
    all.extend(tank.food.iter().map(|food| Sprite {
        centre: [food.position.x, food.position.y],
        half_size: [3.4, 2.8],
        kind: FOOD,
        ..blank
    }));
    all.extend(tank.butterflies.iter().map(|butterfly| Sprite {
        centre: [butterfly.position.x, butterfly.position.y],
        half_size: [54.0; 2],
        cell: if butterfly.morpho { 4.0 } else { 3.0 },
        // How far the wings are folded up, in radians.
        beat: if butterfly.resting {
            0.75 + 0.45 * butterfly.beat.sin()
        } else {
            0.55 - 0.75 * butterfly.beat.cos()
        },
        angle: butterfly.tilt,
        kind: BUTTERFLY,
        ..blank
    }));
    all
}

fn instance() -> wgpu::Instance {
    // One backend per system: loading several costs memory for nothing.
    let backends = if cfg!(windows) {
        wgpu::Backends::DX12
    } else if cfg!(target_os = "macos") {
        wgpu::Backends::METAL
    } else {
        wgpu::Backends::VULKAN
    };
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    })
}

async fn connect(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'static>>,
) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue), Error> {
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: surface,
            ..Default::default()
        })
        .await?;
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        })
        .await?;
    Ok((adapter, device, queue))
}

fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    mut picture: RgbaImage,
    format: wgpu::TextureFormat,
    sizes: u32,
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("artwork"),
        size: wgpu::Extent3d { width: picture.width(), height: picture.height(), depth_or_array_layers: 1 },
        mip_level_count: sizes,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    for level in 0..sizes {
        let (width, height) = picture.dimensions();
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { mip_level: level, ..texture.as_image_copy() },
            &picture,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: None },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        if level + 1 < sizes {
            let half = imageops::FilterType::Triangle;
            picture = imageops::resize(&picture, width / 2, height / 2, half);
        }
    }
    texture.create_view(&Default::default())
}
