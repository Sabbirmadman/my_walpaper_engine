//! What takes up memory. The live view's `memory` command writes it down, as
//! the engine may never need more than 2 GB.

use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicUsize, Ordering},
};

use bevy::{
    platform::collections::HashMap,
    prelude::*,
    render::{renderer::RenderDevice, storage::ShaderBuffer},
};

use crate::{materials::SurfaceMaterial, physics::Physics};

/// Counts what the engine itself has asked for. What the task manager shows on
/// top of that belongs to the graphics driver, or was given back and is kept
/// for later.
pub struct Counting;

static USED: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicUsize = AtomicUsize::new(0);

fn more(size: usize) {
    let now = USED.fetch_add(size, Ordering::Relaxed) + size;
    MOST.fetch_max(now, Ordering::Relaxed);
}

// SAFETY: everything is handed on to the system unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        more(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        more(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        USED.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(at, layout) }
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        USED.fetch_sub(layout.size(), Ordering::Relaxed);
        more(size);
        unsafe { System.realloc(at, layout, size) }
    }
}

fn mega(bytes: usize) -> usize {
    bytes / 1048576
}

/// Megabytes in use now, and the most there ever were at once.
pub fn used() -> [usize; 2] {
    [mega(USED.load(Ordering::Relaxed)), mega(MOST.load(Ordering::Relaxed))]
}

/// One line about everything large.
pub fn list(world: &mut World) -> String {
    let [now, most] = used();
    let mut text = format!("@memory asked for {now} MB, at most {most}");
    if let Some(images) = world.get_resource::<Assets<Image>>() {
        let held: usize = images.iter().filter_map(|(_, image)| image.data.as_ref()).map(Vec::len).sum();
        text += &format!("; {} pictures hold {} MB", images.len(), mega(held));
    }
    if let Some(meshes) = world.get_resource::<Assets<Mesh>>() {
        let held: usize = meshes
            .iter()
            .filter(|(_, mesh)| mesh.asset_usage.contains(bevy::asset::RenderAssetUsages::MAIN_WORLD))
            .map(|(_, mesh)| {
                mesh.get_vertex_buffer_size() + mesh.get_index_buffer_bytes().map_or(0, <[u8]>::len)
            })
            .sum();
        text += &format!("; {} shapes hold {} MB", meshes.len(), mega(held));
    }
    if let Some(physics) = world.get_resource::<Physics>() {
        let mut kinds: HashMap<String, [usize; 2]> = HashMap::default();
        for (_, collider) in physics.world.colliders.iter() {
            let kind = kinds.entry(format!("{:?}", collider.shape().shape_type())).or_default();
            kind[0] += 1;
            kind[1] += collider.shape().as_trimesh().map_or(0, |shape| shape.indices().len());
        }
        let kinds: Vec<_> =
            kinds.iter().map(|(kind, [count, faces])| format!("{count} {kind} {faces}")).collect();
        text += &format!("; solid: {}", kinds.join(", "));
    }
    let count = |world: &World| {
        [
            world.get_resource::<Assets<SurfaceMaterial>>().map_or(0, Assets::len),
            world.get_resource::<Assets<ShaderBuffer>>().map_or(0, Assets::len),
            world.get_resource::<Assets<AnimationGraph>>().map_or(0, Assets::len),
            world.entities().count_spawned() as usize,
        ]
    };
    let [surfaces, buffers, graphs, entities] = count(world);
    text += &format!("; {surfaces} surfaces, {buffers} buffers, {graphs} graphs, {entities} entities");
    if let Some(device) = world.get_resource::<RenderDevice>() {
        text += &on_the_card(device);
    }
    text
}

/// What was asked of the graphics driver: its blocks, how full they are, and
/// what takes most of them. A block that is nearly empty can't be given back.
fn on_the_card(device: &RenderDevice) -> String {
    let Some(report) = device.wgpu_device().generate_allocator_report() else { return String::new() };
    let mega = |bytes: u64| bytes as f32 / 1048576.0;
    let mut text = format!(
        "\n@memory drawing uses {:.0} of {:.0} MB",
        mega(report.total_allocated_bytes),
        mega(report.total_reserved_bytes)
    );
    let mut names: HashMap<&str, (usize, u64)> = HashMap::default();
    for one in &report.allocations {
        let sum = names.entry(one.name.as_str()).or_default();
        *sum = (sum.0 + 1, sum.1 + one.size);
    }
    let mut names: Vec<_> = names.into_iter().collect();
    names.sort_by_key(|(_, (_, size))| std::cmp::Reverse(*size));
    for (name, (count, size)) in names.iter().take(25) {
        text += &format!("\n@memory   {:.1} MB in {count} of {name}", mega(*size));
    }
    let mut blocks: Vec<_> = report.blocks.iter().collect();
    blocks.sort_by_key(|block| std::cmp::Reverse(block.size));
    for block in blocks.iter().take(40) {
        let mut inside: Vec<_> = report.allocations[block.allocations.clone()].iter().collect();
        inside.sort_by_key(|one| std::cmp::Reverse(one.size));
        let full: u64 = inside.iter().map(|one| one.size).sum();
        let most: Vec<_> =
            inside.iter().take(3).map(|one| format!("{} {:.1}", one.name, mega(one.size))).collect();
        let (size, full) = (mega(block.size), mega(full));
        text += &format!(
            "\n@memory   block of {size:.0}, {full:.1} used by {}: {}",
            inside.len(),
            most.join(", ")
        );
    }
    text
}
