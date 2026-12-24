//! Smaller copies of every texture, so that surfaces stay calm and smooth in
//! the distance instead of glittering. Bevy doesn't make them for image files.
//! They are packed at the same time, which saves most of the graphics memory.
//! That is slow, so the outcome is kept in the folder `cache` for the next time.
//! It is found by what is in the picture's file, which then needs no unpacking.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::Instant,
};

use bevy::{
    asset::{AssetLoader, LoadContext, RenderAssetUsages, io::Reader},
    image::{
        CompressedImageFormats, ImageAddressMode, ImageFilterMode, ImageFormat, ImageLoaderSettings,
        ImageSampler, ImageSamplerDescriptor, ImageType,
    },
    prelude::*,
    render::{
        render_resource::{Extent3d, TextureFormat, WgpuFeatures},
        renderer::RenderDevice,
    },
};

use crate::{pack, sources, times};

pub struct MipsPlugin;

impl Plugin for MipsPlugin {
    fn build(&self, _: &mut App) {}

    // Only now is it known what the graphics card can do.
    fn finish(&self, app: &mut App) {
        let can_pack = app
            .world()
            .get_resource::<RenderDevice>()
            .is_some_and(|device| device.features().contains(WgpuFeatures::TEXTURE_COMPRESSION_BC));
        app.register_asset_loader(PictureLoader { can_pack });
    }
}

/// Loads what `packed://` offers: JPEG and PNG pictures.
#[derive(TypePath)]
struct PictureLoader {
    can_pack: bool,
}

impl AssetLoader for PictureLoader {
    type Asset = Image;
    type Settings = ImageLoaderSettings;
    type Error = BevyError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        settings: &ImageLoaderSettings,
        context: &mut LoadContext<'_>,
    ) -> Result<Image, BevyError> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        let place = kept_at(&bytes, settings.is_srgb);
        if self.can_pack
            && let Some(kept) = fs::read(&place).ok().and_then(from_kept)
        {
            return Ok(finished(kept, settings.is_srgb));
        }
        let since = Instant::now();
        let kind = if bytes.starts_with(b"\x89PNG") { ImageFormat::Png } else { ImageFormat::Jpeg };
        let mut image = Image::from_buffer(
            &bytes,
            ImageType::Format(kind),
            CompressedImageFormats::NONE,
            settings.is_srgb,
            settings.sampler.clone(),
            // The graphics card gets its own copy, so this one may go after that.
            RenderAssetUsages::RENDER_WORLD,
        )?;
        let (width, height) = (image.width() as usize, image.height() as usize);
        let plain = matches!(
            image.texture_descriptor.format,
            TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba8Unorm
        );
        if !plain || width.min(height) < 64 {
            return Ok(image);
        }
        let Some(data) = image.data.take() else { return Ok(image) };
        let packed = self.can_pack && width.is_multiple_of(4) && height.is_multiple_of(4);
        let made = make(data, width, height, settings.is_srgb, packed);
        if packed {
            keep(&place, &made);
            if times::wanted() {
                eprintln!("@time {} ms to pack {}", since.elapsed().as_millis(), context.path());
            }
        }
        Ok(finished(made, settings.is_srgb))
    }

    fn extensions(&self) -> &[&str] {
        &[sources::ENDING]
    }
}

/// A picture followed by all its smaller copies.
struct Made {
    data: Vec<u8>,
    width: usize,
    height: usize,
    packed: bool,
}

fn finished(made: Made, color: bool) -> Image {
    let mut image = Image { data: Some(made.data), ..default() };
    let about = &mut image.texture_descriptor;
    about.size = Extent3d { width: made.width as u32, height: made.height as u32, depth_or_array_layers: 1 };
    about.mip_level_count = count_levels(made.width, made.height);
    about.format = match (made.packed, color) {
        (true, true) => TextureFormat::Bc7RgbaUnormSrgb,
        (true, false) => TextureFormat::Bc7RgbaUnorm,
        (false, true) => TextureFormat::Rgba8UnormSrgb,
        (false, false) => TextureFormat::Rgba8Unorm,
    };
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    });
    image
}

/// Goes up when pictures are made differently, so that old ones are not used.
const VERSION: u64 = 2;
/// The folder may grow to so many bytes.
const MOST: u64 = 2 << 30;

/// Where the outcome for a picture is kept, by what is in its file.
fn kept_at(file: &[u8], color: bool) -> PathBuf {
    let about = [VERSION, file.len() as u64, color.into()];
    let (parts, rest) = file.as_chunks::<8>();
    let mut last = [0; 8];
    last[..rest.len()].copy_from_slice(rest);
    let parts = parts.iter().chain([&last]).map(|part| u64::from_le_bytes(*part));
    let (mut a, mut b) = (0x9e37_79b9_7f4a_7c15_u64, 0xc2b2_ae3d_27d4_eb4f_u64);
    for part in about.into_iter().chain(parts) {
        a = (a ^ part).wrapping_mul(0xff51_afd7_ed55_8ccd).rotate_left(29);
        b = (b.rotate_left(31) ^ part).wrapping_mul(0x9fb2_1c65_1e98_df25);
    }
    Path::new("cache").join(format!("{a:016x}{b:016x}.bc7"))
}

/// Two numbers that differ for different bytes.
pub fn hash<'a>(all: impl IntoIterator<Item = &'a [u8]>) -> [u64; 2] {
    let (mut a, mut b) = (0x9e37_79b9_7f4a_7c15_u64, 0xc2b2_ae3d_27d4_eb4f_u64);
    let mut add = |part: u64| {
        a = (a ^ part).wrapping_mul(0xff51_afd7_ed55_8ccd).rotate_left(29);
        b = (b.rotate_left(31) ^ part).wrapping_mul(0x9fb2_1c65_1e98_df25);
    };
    for bytes in all {
        let (parts, rest) = bytes.as_chunks::<8>();
        let mut last = [0; 8];
        last[..rest.len()].copy_from_slice(rest);
        add(bytes.len() as u64);
        parts.iter().chain([&last]).for_each(|part| add(u64::from_le_bytes(*part)));
    }
    [a, b]
}

fn count_levels(width: usize, height: usize) -> u32 {
    width.max(height).ilog2() + 1
}

/// How many bytes a packed picture with all its smaller copies takes.
fn packed_size(width: usize, height: usize) -> usize {
    (0..count_levels(width, height))
        .map(|level| (width >> level).max(1).div_ceil(4) * (height >> level).max(1).div_ceil(4) * 16)
        .sum()
}

/// Throws away the oldest when the folder has grown too large.
pub fn tidy() {
    let Ok(files) = fs::read_dir("cache") else { return };
    let mut files: Vec<_> = files
        .flatten()
        .filter(|file| file.path().extension().is_some_and(|kind| kind == "bc7" || kind == "stage"))
        .filter_map(|file| {
            file.metadata().ok().map(|about| (about.modified().ok(), about.len(), file.path()))
        })
        .collect();
    files.sort();
    let mut all: u64 = files.iter().map(|file| file.1).sum();
    for (_, size, path) in files {
        if all <= MOST {
            break;
        }
        if fs::remove_file(path).is_ok() {
            all -= size;
        }
    }
}

/// Reads a kept file: the picture, then its width and height. The size of the
/// whole shows whether it is complete.
fn from_kept(mut data: Vec<u8>) -> Option<Made> {
    let end = data.len().checked_sub(8)?;
    let number = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize);
    let (width, height) = (number(end)?, number(end + 4)?);
    if width == 0 || height == 0 || packed_size(width, height) != end {
        return None;
    }
    data.truncate(end);
    Some(Made { data, width, height, packed: true })
}

fn keep(place: &Path, made: &Made) {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    // Written under another name first, so that no half file is ever read.
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let half = place.with_extension(format!("{}-{count}.part", std::process::id()));
    let mut data = made.data.clone();
    data.extend((made.width as u32).to_le_bytes());
    data.extend((made.height as u32).to_le_bytes());
    let _ = fs::create_dir_all("cache");
    if fs::write(&half, &data).and_then(|()| fs::rename(&half, place)).is_err() {
        let _ = fs::remove_file(&half);
    }
    tidy();
}

fn make(data: Vec<u8>, width: usize, height: usize, color: bool, packed: bool) -> Made {
    let (all, levels) = with_mips(data, width, height, color);
    if !packed {
        return Made { data: all, width, height, packed };
    }
    let (mut start, mut wide, mut high) = (0, width, height);
    let mut data = Vec::with_capacity(all.len() / 4 + 256);
    for _ in 0..levels {
        let end = start + wide * high * 4;
        pack::pack(&all[start..end], wide, high, &mut data);
        (start, wide, high) = (end, (wide / 2).max(1), (high / 2).max(1));
    }
    Made { data, width, height, packed }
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
    fn a_kept_picture_comes_back_the_same() {
        for (width, height) in [(64, 64), (128, 64), (100, 20), (4, 256)] {
            let made = make(vec![90; width * height * 4], width, height, true, true);
            assert_eq!(made.data.len(), packed_size(width, height), "{width} by {height}");
            let mut file = made.data.clone();
            file.extend((width as u32).to_le_bytes());
            file.extend((height as u32).to_le_bytes());
            assert!(from_kept(file[1..].to_vec()).is_none(), "a part of a file is not enough");
            let kept = from_kept(file).unwrap();
            assert!(kept.data == made.data && (kept.width, kept.height) == (width, height));
        }
    }

    #[test]
    fn every_picture_is_kept_in_a_place_of_its_own() {
        let place = kept_at(b"some picture", true);
        assert_eq!(place, kept_at(b"some picture", true));
        assert_ne!(place, kept_at(b"some picture", false));
        assert_ne!(place, kept_at(b"some picturf", true));
        assert_ne!(place, kept_at(b"some picture\0", true));
    }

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
