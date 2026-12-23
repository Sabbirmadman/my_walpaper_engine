//! Water in the air, air in the water, and fog.
//!
//! The graphics card does all of it, with the rules in fall.wesl, and draws it
//! from where it lies. The processor only says where animals are, when fog
//! comes out of the misters, and which solid things have moved.

use bevy::{
    asset::{RenderAssetUsages, embedded_asset, load_embedded_asset},
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::Indices,
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries,
            Buffer, CachedComputePipelineId, ComputePass, ComputePipeline, ComputePipelineDescriptor,
            Extent3d, Origin3d, PipelineCache, PrimitiveTopology, SamplerBindingType, ShaderStages,
            ShaderType, TexelCopyBufferLayout, TextureSampleType, UniformBuffer,
            binding_types::{
                sampler, storage_buffer_read_only_sized, storage_buffer_sized, texture_3d, uniform_buffer,
            },
        },
        renderer::{RenderDevice, RenderQueue},
        storage::ShaderBuffer,
        texture::GpuImage,
    },
    shader::{ShaderRef, load_shader_library},
};

use crate::{
    air::{Air, AirMaterial, Shining},
    physics::Physics,
    relief::{Patch, Relief},
    water::Pool,
};

// These match specks.wesl and fall.wesl.
const DROPS: u32 = 32768;
const BUBBLES: u32 = 8192;
const PUFFS: u32 = 512;
const SPECKS: u32 = DROPS + BUBBLES + PUFFS;
const CELLS: u32 = 32768;
const ROOM: u32 = 10;
const BORN: u32 = 10304;
const ANIMALS: usize = 64;
/// Puffs that can come out of the misters in one picture.
pub const BLOWN: usize = 16;

pub struct FallPlugin;

impl Plugin for FallPlugin {
    fn build(&self, app: &mut App) {
        load_shader_library!(app, "specks.wesl");
        embedded_asset!(app, "fall.wesl");
        embedded_asset!(app, "bubble.wesl");
        app.add_plugins(MaterialPlugin::<BubbleMaterial>::default());
    }
}

/// Bubbles are solid specks to the engine, so that they show through the water.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct BubbleMaterial {
    #[uniform(0)]
    pub shining: Shining,
    #[storage(1, read_only)]
    pub specks: Handle<ShaderBuffer>,
}

impl Material for BubbleMaterial {
    fn vertex_shader() -> ShaderRef {
        "embedded://terrarium_engine/bubble.wesl".into()
    }
    fn fragment_shader() -> ShaderRef {
        "embedded://terrarium_engine/bubble.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Mask(0.5)
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

/// Matches `Speck` in specks.wesl.
#[derive(Clone, Copy, Default, ShaderType)]
pub struct Speck {
    pub at: Vec3,
    pub size: f32,
    pub speed: Vec3,
    pub age: f32,
    pub lasts: f32,
    pub state: f32,
    pub seed: f32,
    pub waits: f32,
    pub extra: Vec4,
}

/// Matches `Orders` in fall.wesl.
#[derive(Clone, ShaderType)]
pub struct Orders {
    wide: UVec2,
    cell: f32,
    gravity: f32,
    low: Vec2,
    seconds: f32,
    picture: f32,
    middle: Vec2,
    half: Vec2,
    round: u32,
    number: u32,
    clock: f32,
    animals: u32,
    solid_low: Vec4,
    solid_size: Vec4,
    looks: f32,
    eye: Vec3,
    puffs: u32,
    animal: [Vec4; ANIMALS * 2],
    puff: [Speck; BLOWN],
}

/// One picture's worth of work.
#[derive(Clone)]
pub struct Task {
    orders: Orders,
    steps: u32,
    pub patches: Vec<Patch>,
}

/// Says what the card should do with everything in the air in this picture.
pub fn task(
    pool: &Pool,
    relief: &mut Relief,
    physics: &Physics,
    soil: Option<&crate::soil::Soil>,
    air: &mut Air,
    time: &Time,
    eye: Vec3,
) -> Task {
    // Not longer than the water runs, or there would be gaps in what falls.
    let picture = time.delta_secs().min(pool.longest());
    let steps = (picture * 90.0).ceil() as u32;
    let (wide, low) = pool.grid();
    let (middle, half, round) = pool.walls();
    let animals = physics.animals();
    let mut animal = [Vec4::ZERO; ANIMALS * 2];
    for (place, (one, two, radius)) in animal.as_chunks_mut::<2>().0.iter_mut().zip(&animals) {
        *place = [one.extend(*radius), two.extend(*radius)];
    }
    let mut puff = [Speck::default(); BLOWN];
    let blown = air.blow(picture);
    for (place, blown) in puff.iter_mut().zip(&blown) {
        *place = *blown;
    }
    let orders = Orders {
        wide,
        cell: pool.cell(),
        gravity: physics.gravity(),
        low,
        seconds: picture / steps.max(1) as f32,
        picture,
        middle,
        half,
        round: round.into(),
        number: 0,
        clock: time.elapsed_secs_wrapped(),
        animals: animals.len().min(ANIMALS) as u32,
        solid_low: relief.low.extend(relief.cell),
        solid_size: relief.size.as_vec3().extend(if relief.closed { 1.0 } else { 0.0 }),
        looks: 1.0,
        eye,
        puffs: blown.len().min(BLOWN) as u32,
        animal,
        puff,
    };
    Task { orders, steps, patches: relief.changes(physics, soil) }
}

/// Room on the card, in the order in which the shader has it.
pub fn room(columns: usize) -> [usize; 7] {
    let specks = SPECKS as usize;
    // In numbers of four bytes.
    [columns * 4, specks * 16, BORN as usize * 16, specks, CELLS as usize, (CELLS * ROOM) as usize, 12]
}

/// Shows it all. Every piece is a square, which the shader puts in its place.
pub fn show(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    airs: &mut Assets<AirMaterial>,
    bubbles: &mut Assets<BubbleMaterial>,
    [specks, places]: [Handle<ShaderBuffer>; 2],
    part: impl Bundle + Copy,
) {
    let mut squares = |first: u32, count: u32| {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
        let triangles = (0..count).flat_map(|i| [0, 1, 2, 0, 2, 3].map(|corner| i * 4 + corner));
        mesh.insert_indices(Indices::U32(triangles.collect()));
        let corners = [
            Vec3::new(-1.0, -1.0, 0.0),
            Vec3::new(1.0, -1.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(-1.0, 1.0, 0.0),
        ];
        let points: Vec<_> = (0..count).flat_map(|_| corners).collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, points);
        let which: Vec<_> = (0..count).flat_map(|i| [Vec2::new((first + i) as f32, 0.0); 4]).collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, which);
        Mesh3d(meshes.add(mesh))
    };
    let shining = Shining::default();
    let air =
        MeshMaterial3d(airs.add(AirMaterial { shining: shining.clone(), specks: specks.clone(), places }));
    let bubble = MeshMaterial3d(bubbles.add(BubbleMaterial { shining, specks }));
    let always = (NoFrustumCulling, NotShadowCaster);
    commands.spawn((part, squares(0, DROPS), air.clone(), always.clone()));
    commands.spawn((part, squares(DROPS + BUBBLES, PUFFS), air, always.clone()));
    commands.spawn((part, squares(DROPS, BUBBLES), bubble, always));
}

/// The rules, prepared for the card.
#[derive(Resource)]
pub struct Rules {
    layout: BindGroupLayoutDescriptor,
    all: [CachedComputePipelineId; NAMES.len()],
}

const NAMES: [&str; 17] = [
    "begin", "claim", "spill", "clear", "fill", "cohere", "fly", "place", "ready", "rise", "crowd", "drift",
    "sort", "soak", "weigh", "tell", "look",
];

pub fn prepare(mut commands: Commands, cache: Res<PipelineCache>, server: Res<AssetServer>) {
    let given = || storage_buffer_read_only_sized(false, None);
    let own = || storage_buffer_sized(false, None);
    let layout = BindGroupLayoutDescriptor::new(
        "fall",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                uniform_buffer::<Orders>(false),
                given(),
                own(),
                own(),
                given(),
                own(),
                own(),
                own(),
                own(),
                own(),
                own(),
                own(),
                own(),
                texture_3d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
            ),
        ),
    );
    let shader: Handle<Shader> = load_embedded_asset!(server.as_ref(), "fall.wesl");
    let all = NAMES.map(|name| {
        cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some(name.into()),
            layout: vec![layout.clone()],
            shader: shader.clone(),
            entry_point: Some(name.into()),
            ..default()
        })
    });
    commands.insert_resource(Rules { layout, all });
}

impl Rules {
    pub fn ready<'a>(&self, cache: &'a PipelineCache) -> Option<Vec<&'a ComputePipeline>> {
        self.all.iter().map(|rule| cache.get_compute_pipeline(*rule)).collect()
    }
}

/// What the card needs again for every picture.
#[derive(Default)]
pub struct Kept {
    orders: UniformBuffer<Orders>,
    group: Option<BindGroup>,
}

impl Default for Orders {
    fn default() -> Self {
        Self {
            wide: UVec2::ONE,
            cell: 1.0,
            gravity: 0.0,
            low: Vec2::ZERO,
            seconds: 0.0,
            picture: 0.0,
            middle: Vec2::ZERO,
            half: Vec2::ONE,
            round: 0,
            number: 0,
            clock: 0.0,
            animals: 0,
            solid_low: Vec4::ONE,
            solid_size: Vec4::ONE,
            looks: 1.0,
            eye: Vec3::ZERO,
            puffs: 0,
            animal: [Vec4::ZERO; ANIMALS * 2],
            puff: [Speck::default(); BLOWN],
        }
    }
}

impl Kept {
    /// Hands over what has changed. `shared` are the pool's buffers: the
    /// ground, the depth, what is kept of it, what is drawn, and what is told.
    #[expect(clippy::too_many_arguments, reason = "each comes from another part of Bevy")]
    pub fn hand_over(
        &mut self,
        task: &Task,
        number: u32,
        looks: usize,
        rules: &Rules,
        shared: [&Buffer; 5],
        own: [&Buffer; 7],
        solids: &GpuImage,
        cache: &PipelineCache,
        device: &RenderDevice,
        queue: &RenderQueue,
    ) {
        for patch in &task.patches {
            let mut place = solids.texture.as_image_copy();
            place.origin = Origin3d { x: patch.first.x, y: patch.first.y, z: patch.first.z };
            let layout = TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(patch.size.x * 2),
                rows_per_image: Some(patch.size.y),
            };
            let size =
                Extent3d { width: patch.size.x, height: patch.size.y, depth_or_array_layers: patch.size.z };
            let values: Vec<_> = patch.values.iter().map(|value| value.to_bits()).collect();
            queue.write_texture(place, bytemuck::cast_slice(&values), layout, size);
        }
        self.orders.set(Orders { number, looks: looks as f32, ..task.orders.clone() });
        self.orders.write_buffer(device, queue);
        if self.group.is_some() {
            return;
        }
        let Some(orders) = self.orders.binding() else { return };
        let [ground, depth, kept, drawn, told] = shared.map(|buffer| buffer.as_entire_binding());
        let [columns, specks, born, places, cells, members, counts] =
            own.map(|buffer| buffer.as_entire_binding());
        self.group = Some(device.create_bind_group(
            "fall",
            &cache.get_bind_group_layout(&rules.layout),
            &BindGroupEntries::sequential((
                orders,
                ground,
                depth,
                kept,
                drawn,
                told,
                columns,
                specks,
                born,
                places,
                cells,
                members,
                counts,
                &solids.texture_view,
                &solids.sampler,
            )),
        ));
    }

    /// Before the water moves.
    pub fn begin(&self, pass: &mut ComputePass, rules: &[&ComputePipeline], task: &Task) {
        let (Some(group), true) = (&self.group, task.steps > 0) else { return };
        pass.set_bind_group(0, group, &[]);
        pass.set_pipeline(rules[0]);
        pass.dispatch_workgroups(1, 1, 1);
    }

    /// Lets water fall that has run over an edge.
    pub fn spill(&self, pass: &mut ComputePass, rules: &[&ComputePipeline], task: &Task) {
        let (Some(group), true) = (&self.group, task.steps > 0) else { return };
        let columns = task.orders.wide.map(|columns| columns.div_ceil(8));
        pass.set_bind_group(0, group, &[]);
        for (rule, x, y) in [(1, columns.x, columns.y), (2, columns.x, columns.y), (NAMES.len() - 1, 1, 1)] {
            pass.set_pipeline(rules[rule]);
            pass.dispatch_workgroups(x, y, 1);
        }
    }

    /// One picture's worth of falling, rising and drifting.
    pub fn run(&self, pass: &mut ComputePass, rules: &[&ComputePipeline], task: &Task) {
        let (Some(group), true) = (&self.group, task.steps > 0) else { return };
        let [_, _, _, clear, fill, cohere, fly, place, ready, rise, crowd, drift, sort, soak, weigh, tell, _] =
            *rules
        else {
            return;
        };
        pass.set_bind_group(0, group, &[]);
        let mut each = |rule, x: u32, y: u32| {
            pass.set_pipeline(rule);
            pass.dispatch_workgroups(x, y, 1);
        };
        let columns = task.orders.wide.map(|columns| columns.div_ceil(8));
        let some = |count: u32| count.div_ceil(64);
        for _ in 0..task.steps {
            each(clear, some(CELLS), 1);
            each(fill, some(SPECKS), 1);
            each(cohere, some(DROPS), 1);
            each(fly, some(DROPS), 1);
            each(place, some(BORN), 1);
            each(ready, 1, 1);
        }
        each(rise, some(BUBBLES), 1);
        each(clear, some(CELLS), 1);
        each(crowd, some(PUFFS), 1);
        each(drift, some(PUFFS), 1);
        each(sort, some(PUFFS), 1);
        each(soak, columns.x, columns.y);
        each(weigh, some(SPECKS), 1);
        each(tell, 1, 1);
    }
}
