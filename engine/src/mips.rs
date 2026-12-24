//! Smaller copies of every texture, so that surfaces stay calm and smooth in
//! the distance instead of glittering. Bevy doesn't make them for image files.
//! They are packed at the same time, which saves most of the graphics memory.

use std::sync::Mutex;

use bevy::{
    asset::{AssetEventSystems, RenderAssetUsages},
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::{
        render_resource::{TextureDimension, TextureFormat, TextureUsages, WgpuFeatures},
        renderer::RenderDevice,
    },
};

use crate::{pack, turns};

pub struct MipsPlugin;

impl Plugin for MipsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostUpdate, add_mips.after(AssetEventSystems));
    }
}

/// A picture that gets its smaller copies, taken out of the store meanwhile.
struct Job {
    id: AssetId<Image>,
    data: Vec<u8>,
    width: usize,
    height: usize,
    color: bool,
    levels: u32,
    packed: bool,
}

fn add_mips(
    mut events: MessageReader<AssetEvent<Image>>,
    mut models: MessageReader<AssetEvent<Gltf>>,
    server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    device: Option<Res<RenderDevice>>,
) {
    // A file that is loaded again while something still uses it replaces its
    // pictures, which then are not new. Other pictures may change at any time.
    let new: Vec<_> = events
        .read()
        .filter_map(|event| match event {
            AssetEvent::Added { id } => Some(*id),
            AssetEvent::Modified { id } if server.get_path(*id).is_some() => Some(*id),
            _ => None,
        })
        .collect();
    let models = models.read().filter_map(|event| match event {
        AssetEvent::Added { id } | AssetEvent::Modified { id } => server.get_path(*id),
        _ => None,
    });
    let files = models.chain(new.iter().filter_map(|id| server.get_path(*id)));
    let files: Vec<_> = files.map(|path| path.path().to_path_buf()).collect();
    pack_all(new, &mut images, device.as_deref());
    turns::done(&files);
}

fn pack_all(new: Vec<AssetId<Image>>, images: &mut Assets<Image>, device: Option<&RenderDevice>) {
    let can_pack =
        device.is_some_and(|device| device.features().contains(WgpuFeatures::TEXTURE_COMPRESSION_BC));
    let mut jobs = Vec::new();
    for id in new {
        let Some(image) = images.get(id) else { continue };
        let about = &image.texture_descriptor;
        let color = match about.format {
            TextureFormat::Rgba8UnormSrgb => true,
            TextureFormat::Rgba8Unorm => false,
            _ => continue,
        };
        let (width, height) = (about.size.width as usize, about.size.height as usize);
        let plain = about.dimension == TextureDimension::D2 && about.size.depth_or_array_layers == 1;
        let full = image.data.as_ref().is_some_and(|data| data.len() == width * height * 4);
        // Pictures that are drawn into change all the time.
        let drawn = about.usage.contains(TextureUsages::RENDER_ATTACHMENT);
        if drawn || !plain || !full || about.mip_level_count != 1 || width.min(height) < 64 {
            continue;
        }
        let Some(data) = images.get_mut(id).and_then(|mut image| image.data.take()) else { continue };
        let packed = can_pack && width.is_multiple_of(4) && height.is_multiple_of(4);
        jobs.push(Job { id, data, width, height, color, levels: 1, packed });
    }
    if jobs.is_empty() {
        return;
    }
    let since = std::time::Instant::now();
    // Every processor takes the next one, the largest first.
    jobs.sort_by_key(|job| job.data.len());
    let count = jobs.len();
    let (waiting, done) = (Mutex::new(jobs), Mutex::new(Vec::new()));
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |all| all.get()).min(count) {
            scope.spawn(|| {
                loop {
                    let next = waiting.lock().ok().and_then(|mut jobs| jobs.pop());
                    let Some(mut job) = next else { break };
                    prepare(&mut job);
                    if let Ok(mut done) = done.lock() {
                        done.push(job);
                    }
                }
            });
        }
    });
    if crate::times::wanted() {
        eprintln!("@time {} ms to pack {count} textures", since.elapsed().as_millis());
    }
    for job in done.into_inner().unwrap_or_default() {
        let Some(mut image) = images.get_mut(job.id) else { continue };
        image.data = Some(job.data);
        // The graphics card has it now, so there is no need to keep another.
        image.asset_usage = RenderAssetUsages::RENDER_WORLD;
        image.texture_descriptor.mip_level_count = job.levels;
        if job.packed {
            image.texture_descriptor.format =
                if job.color { TextureFormat::Bc7RgbaUnormSrgb } else { TextureFormat::Bc7RgbaUnorm };
        }
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            mag_filter: ImageFilterMode::Linear,
            min_filter: ImageFilterMode::Linear,
            mipmap_filter: ImageFilterMode::Linear,
            anisotropy_clamp: 8,
            ..default()
        });
    }
}

fn prepare(job: &mut Job) {
    let (data, levels) = with_mips(std::mem::take(&mut job.data), job.width, job.height, job.color);
    job.levels = levels;
    if !job.packed {
        job.data = data;
        return;
    }
    let (mut start, mut width, mut height) = (0, job.width, job.height);
    let mut packed = Vec::with_capacity(data.len() / 4 + 256);
    for _ in 0..levels {
        let end = start + width * height * 4;
        pack::pack(&data[start..end], width, height, &mut packed);
        (start, width, height) = (end, (width / 2).max(1), (height / 2).max(1));
    }
    job.data = packed;
}

/// The picture followed by each half-size copy.
fn with_mips(mut data: Vec<u8>, mut width: usize, mut height: usize, color: bool) -> (Vec<u8>, u32) {
    // Averages light rather than the stored numbers, which would come out dark.
    let to_light: Vec<f32> =
        (0..256).map(|v| if color { (v as f32 / 255.0).powf(2.2) } else { v as f32 / 255.0 }).collect();
    let from_light = |v: f32| ((if color { v.powf(1.0 / 2.2) } else { v }) * 255.0 + 0.5) as u8;
    let mut table = [0u8; 4097];
    for (i, entry) in table.iter_mut().enumerate() {
        *entry = from_light(i as f32 / 4096.0);
    }
    let mut start = 0;
    let mut levels = 1;
    while width > 1 || height > 1 {
        let (next_width, next_height) = ((width / 2).max(1), (height / 2).max(1));
        let next_start = data.len();
        data.resize(next_start + next_width * next_height * 4, 0);
        let (before, after) = data.split_at_mut(next_start);
        let source = &before[start..];
        for y in 0..next_height {
            for x in 0..next_width {
                let mut sum = [0.0f32; 3];
                let (mut weight, mut alpha) = (0.0, 0.0);
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let from = ((y * 2 + dy).min(height - 1) * width + (x * 2 + dx).min(width - 1)) * 4;
                    let pixel = &source[from..from + 4];
                    // Clear parts of a leaf picture must not colour its edges.
                    let counts = pixel[3] as f32 / 255.0 + 0.004;
                    for (sum, &value) in sum.iter_mut().zip(pixel) {
                        *sum += to_light[value as usize] * counts;
                    }
                    weight += counts;
                    alpha += pixel[3] as f32;
                }
                let to = (y * next_width + x) * 4;
                for (i, sum) in sum.iter().enumerate() {
                    after[to + i] = table[((sum / weight * 4096.0) as usize).min(4096)];
                }
                // Keeps leaves from thinning out in the distance.
                after[to + 3] = (alpha / 4.0 * 1.12).min(255.0) as u8;
            }
        }
        (start, width, height) = (next_start, next_width, next_height);
        levels += 1;
    }
    (data, levels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_shrink_to_one_point_and_keep_their_color() {
        let (data, levels) = with_mips([200, 100, 50, 255].repeat(8 * 4), 8, 4, true);
        assert_eq!(levels, 4);
        assert_eq!(data.len(), (8 * 4 + 4 * 2 + 2 + 1) * 4);
        let last = &data[data.len() - 4..];
        for (value, wanted) in last.iter().zip([200u8, 100, 50, 255]) {
            assert!(value.abs_diff(wanted) <= 1, "{last:?}");
        }
    }
}
