//! Lets the graphics card move the water of the pool, with the rules in
//! tide.wesl. The processor only says what came and went, and hears back how
//! high the water stands, a few pictures later.

use std::sync::Arc;

use bevy::{
    asset::{embedded_asset, load_embedded_asset},
    ecs::system::SystemParam,
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems,
        diagnostic::RecordDiagnostics,
        gpu_readback::{Readback, ReadbackComplete},
        render_asset::RenderAssets,
        render_resource::{
            BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries,
            CachedComputePipelineId, ComputePass, ComputePassDescriptor, ComputePipelineDescriptor,
            PipelineCache, ShaderStages, ShaderType, UniformBuffer,
            binding_types::{storage_buffer_read_only_sized, storage_buffer_sized, uniform_buffer},
        },
        renderer::{RenderContext, RenderDevice, RenderQueue},
        storage::{GpuShaderBuffer, ShaderBuffer},
        texture::GpuImage,
    },
};

use crate::{
    air::{Air, AirMaterial},
    fall::{self, BubbleMaterial},
    physics::Physics,
    relief::Relief,
    soil::Soil,
    times,
    water::Pool,
};

/// Numbers that the card tells before those of the columns: the picture's own,
/// the water in the air, and how many drops, bubbles, puffs and edges there are.
pub const HEADER: usize = 8;

/// Water steps after which the edges catch what has run over them. Even, because
/// the water is where they look for it after every other step.
const LOOK: usize = 4;

/// So many springs feed the pool at most.
pub const SPRINGS: usize = 8;

/// What the card needs to know for one picture. Matches `Orders` in tide.wesl.
#[derive(Clone, Default, ShaderType)]
pub struct Orders {
    pub wide: UVec2,
    pub number: u32,
    pub springs: u32,
    pub cell: f32,
    pub gravity: f32,
    pub step: f32,
    pub seconds: f32,
    pub pumped: f32,
    pub missing: f32,
    pub seep: f32,
    /// Column of each spring, what each column near it gets in a step, and how
    /// many columns away that is.
    pub spring: [Vec4; SPRINGS],
    /// Column of the hole, how many columns it reaches, and how hard it draws.
    pub hole: Vec4,
}

/// One picture's worth of work.
#[derive(Clone, Default)]
pub struct Task {
    /// What everything in the air does.
    pub falls: Option<fall::Task>,
    pub orders: Orders,
    /// How many steps the flow takes.
    pub steps: u32,
    /// Water that came or went, for each column.
    pub change: Arc<Vec<f32>>,
    /// Height of each column's ground and whether it is outside, if that is new.
    pub ground: Option<Arc<Vec<Vec2>>>,
}

/// Everything the card keeps: the pool, what is in the air, and how far solid
/// things are.
#[derive(Clone, PartialEq)]
struct Shared {
    pool: [Handle<ShaderBuffer>; 8],
    air: [Handle<ShaderBuffer>; 7],
    solids: Handle<Image>,
}

/// The pool on the graphics card.
#[derive(Resource, Clone)]
pub struct Tide {
    /// In the order in which the shader has them.
    buffers: Shared,
    listener: Entity,
    task: Option<Task>,
}

#[derive(SystemParam)]
pub struct Buffers<'w> {
    all: ResMut<'w, Assets<ShaderBuffer>>,
    airs: ResMut<'w, Assets<AirMaterial>>,
    bubbles: ResMut<'w, Assets<BubbleMaterial>>,
}

impl Buffers<'_> {
    /// For water that lies still.
    pub fn none(&mut self) -> Handle<ShaderBuffer> {
        self.all.add(ShaderBuffer::from(vec![Vec4::ZERO; 2]))
    }
}

impl Tide {
    /// Hands the pool over to the card. What is spawned goes with the scene.
    pub fn new(
        pool: &mut Pool,
        solids: Handle<Image>,
        buffers: &mut Buffers,
        meshes: &mut Assets<Mesh>,
        commands: &mut Commands,
        part: impl Bundle + Copy,
    ) -> Self {
        let depth = pool.hand_over();
        let count = depth.len();
        // Room for so many numbers in each column, all of them zero.
        let mut add = |values: Vec<f32>| buffers.all.add(ShaderBuffer::from(values));
        let [ground, change, next, speeds, kept, drawn] =
            [2, 1, 1, 2, 8, 8].map(|numbers| add(vec![0.0; count * numbers]));
        let depth = add(depth);
        let told = add(vec![0.0; count * 3 + HEADER]);
        let air = fall::room(count).map(|numbers| add(vec![0.0; numbers]));
        let listener = commands.spawn((part, Readback::buffer(told.clone()))).observe(hear).id();
        let shown = [air[1].clone(), air[3].clone()];
        fall::show(commands, meshes, &mut buffers.airs, &mut buffers.bubbles, shown, part);
        let pool = [ground, change, depth, next, speeds, kept, drawn, told];
        Self { buffers: Shared { pool, air, solids }, listener, task: None }
    }

    /// What the water's shader draws from.
    pub fn drawn(&self) -> Handle<ShaderBuffer> {
        self.buffers.pool[6].clone()
    }
}

fn hear(heard: On<ReadbackComplete>, tide: Option<Res<Tide>>, mut pool: ResMut<Pool>) {
    // The last scene's water may still be on its way.
    if tide.is_some_and(|tide| tide.listener == heard.entity) {
        pool.hear(&heard.data);
    }
}

/// Gathers what happened to the water in this picture.
#[expect(clippy::too_many_arguments, reason = "the air and the water meet everything")]
fn tell(
    mut pool: ResMut<Pool>,
    tide: Option<ResMut<Tide>>,
    relief: Option<ResMut<Relief>>,
    physics: Option<Res<Physics>>,
    soil: Option<Res<Soil>>,
    air: Option<ResMut<Air>>,
    time: Res<Time>,
    camera: Option<Single<&Transform, With<crate::camera::Eye>>>,
    mut said: Local<f32>,
) {
    let Some(mut tide) = tide else { return };
    let mut task = pool.task();
    if let (Some(task), Some(mut relief), Some(physics), Some(mut air)) = (&mut task, relief, physics, air) {
        let eye = camera.map_or(Vec3::ZERO, |camera| camera.translation);
        let falls = fall::task(&pool, &mut relief, &physics, soil.as_deref(), &mut air, &time, eye);
        task.falls = Some(falls);
    }
    tide.task = task;
    *said += time.delta_secs();
    if times::wanted() && *said > 4.0 {
        *said = 0.0;
        let [drops, bubbles, puffs, edges] = pool.falling;
        let drift = if pool.amounts().1 > 0.0 { pool.drift() * 100.0 } else { 0.0 };
        let (there, wanted) = pool.amounts();
        eprintln!(
            "@time {drops} drops fall from {edges} edges, {bubbles} bubbles, {puffs} puffs of fog, {drift:.2} % water too much, {there:.2} of {wanted:.2} there"
        );
    }
}

pub struct TidePlugin;

impl Plugin for TidePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "tide.wesl");
        app.add_systems(PostUpdate, tell);
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render
            .init_resource::<Due>()
            .add_systems(RenderStartup, (prepare, fall::prepare))
            .add_systems(ExtractSchedule, fetch)
            .add_systems(Render, flow.after(RenderSystems::PrepareBindGroups).before(RenderSystems::Render));
    }
}

#[derive(Resource)]
struct Rules {
    layout: BindGroupLayoutDescriptor,
    receive: CachedComputePipelineId,
    push: CachedComputePipelineId,
    portion: CachedComputePipelineId,
    run: CachedComputePipelineId,
    refill: CachedComputePipelineId,
    settle: CachedComputePipelineId,
    show: CachedComputePipelineId,
}

fn prepare(mut commands: Commands, cache: Res<PipelineCache>, server: Res<AssetServer>) {
    let given = || storage_buffer_read_only_sized(false, None);
    let own = || storage_buffer_sized(false, None);
    let layout = BindGroupLayoutDescriptor::new(
        "tide",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (uniform_buffer::<Orders>(false), given(), given(), own(), own(), own(), own(), own(), own()),
        ),
    );
    let shader: Handle<Shader> = load_embedded_asset!(server.as_ref(), "tide.wesl");
    let rule = |name: &'static str| {
        cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some(name.into()),
            layout: vec![layout.clone()],
            shader: shader.clone(),
            entry_point: Some(name.into()),
            ..default()
        })
    };
    commands.insert_resource(Rules {
        receive: rule("receive"),
        push: rule("push"),
        portion: rule("portion"),
        run: rule("run"),
        refill: rule("refill"),
        settle: rule("settle"),
        show: rule("show"),
        layout: layout.clone(),
    });
}

/// Work that the card has not done yet.
#[derive(Resource, Default)]
struct Due {
    buffers: Option<Shared>,
    task: Option<Task>,
    orders: UniformBuffer<Orders>,
    /// The two take turns: what one writes the other reads.
    groups: Option<[BindGroup; 2]>,
    falls: fall::Kept,
}

fn fetch(mut due: ResMut<Due>, tide: Extract<Option<Res<Tide>>>) {
    let Some(tide) = &*tide else {
        // The last scene's water makes room.
        if due.buffers.is_some() {
            *due = Due::default();
        }
        return;
    };
    if due.buffers.as_ref() != Some(&tide.buffers) {
        *due = Due { buffers: Some(tide.buffers.clone()), ..default() };
    }
    if !tide.is_changed() {
        return;
    }
    let Some(mut task) = tide.task.clone() else { return };
    // While the rules are still being prepared, everything adds up.
    if let Some(waiting) = due.task.take() {
        let sum = waiting.change.iter().zip(&*task.change).map(|(a, b)| a + b).collect();
        task.change = Arc::new(sum);
        task.ground = task.ground.or(waiting.ground);
        if let (Some(falls), Some(mut before)) = (&mut task.falls, waiting.falls) {
            before.patches.append(&mut falls.patches);
            falls.patches = before.patches;
        }
    }
    due.task = Some(task);
}

#[expect(clippy::too_many_arguments, reason = "each is something Bevy hands in")]
fn flow(
    mut due: ResMut<Due>,
    rules: Option<Res<Rules>>,
    falling: Option<Res<fall::Rules>>,
    images: Res<RenderAssets<GpuImage>>,
    cache: Res<PipelineCache>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut context: RenderContext,
) {
    let (Some(rules), Some(falling)) = (rules, falling) else { return };
    let due = &mut *due;
    let names = [rules.receive, rules.push, rules.portion, rules.run, rules.refill, rules.settle, rules.show];
    let ready = names.map(|name| cache.get_compute_pipeline(name));
    let [Some(receive), Some(push), Some(portion), Some(run), Some(refill), Some(settle), Some(show)] = ready
    else {
        return;
    };
    let Some(falls) = falling.ready(&cache) else { return };
    let Some(handles) = &due.buffers else { return };
    let Some(solids) = images.get(&handles.solids) else { return };
    let air = handles.air.each_ref().map(|handle| buffers.get(handle).map(|found| &found.buffer));
    let [Some(a), Some(b), Some(c), Some(d), Some(e), Some(f), Some(g)] = air else { return };
    let air = [a, b, c, d, e, f, g];
    let found = handles.pool.each_ref().map(|handle| buffers.get(handle).map(|found| &found.buffer));
    let [
        Some(ground),
        Some(change),
        Some(depth),
        Some(next),
        Some(speeds),
        Some(kept),
        Some(drawn),
        Some(told),
    ] = found
    else {
        return;
    };
    let Some(task) = due.task.take() else { return };
    if let Some(new) = &task.ground {
        queue.write_buffer(ground, 0, bytemuck::cast_slice(new));
    }
    queue.write_buffer(change, 0, bytemuck::cast_slice(&task.change));
    due.orders.set(task.orders.clone());
    due.orders.write_buffer(&device, &queue);
    if due.groups.is_none() {
        let Some(orders) = due.orders.binding() else { return };
        let layout = cache.get_bind_group_layout(&rules.layout);
        due.groups = Some([(depth, next), (next, depth)].map(|(from, to)| {
            device.create_bind_group(
                "tide",
                &layout,
                &BindGroupEntries::sequential((
                    orders.clone(),
                    ground.as_entire_binding(),
                    change.as_entire_binding(),
                    from.as_entire_binding(),
                    to.as_entire_binding(),
                    speeds.as_entire_binding(),
                    kept.as_entire_binding(),
                    drawn.as_entire_binding(),
                    told.as_entire_binding(),
                )),
            )
        }));
    }
    let Some(groups) = &due.groups else { return };
    if let Some(work) = &task.falls {
        let shared = [ground, depth, kept, drawn, told];
        let number = task.orders.number;
        let looks = (task.steps.next_multiple_of(2) as usize).div_ceil(LOOK).max(1);
        due.falls.hand_over(work, number, looks, &falling, shared, air, solids, &cache, &device, &queue);
    }
    let size = task.orders.wide.map(|columns| columns.div_ceil(8));

    let diagnostics = context.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = context
        .command_encoder()
        .begin_compute_pass(&ComputePassDescriptor { label: Some("tide"), timestamp_writes: None });
    let span = diagnostics.pass_span(&mut pass, "tide");
    let each = |pass: &mut ComputePass, rule, group: usize| {
        pass.set_pipeline(rule);
        pass.set_bind_group(0, &groups[group], &[]);
        pass.dispatch_workgroups(size.x, size.y, 1);
    };
    if let Some(work) = &task.falls {
        due.falls.begin(&mut pass, &falls, work);
    }
    each(&mut pass, receive, 0);
    // An even number, so that the water ends up where it began.
    let steps = task.steps.next_multiple_of(2) as usize;
    for step in 0..steps {
        for rule in [push, portion, run] {
            each(&mut pass, rule, step % 2);
        }
        if let Some(work) = &task.falls
            && (step % LOOK == LOOK - 1 || step + 1 == steps)
        {
            due.falls.spill(&mut pass, &falls, work);
        }
    }
    each(&mut pass, refill, 0);
    each(&mut pass, settle, 0);
    if let Some(work) = &task.falls {
        due.falls.run(&mut pass, &falls, work);
    }
    each(&mut pass, show, 0);
    span.end(&mut pass);
}
