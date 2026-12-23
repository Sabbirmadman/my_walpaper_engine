//! Where models and pictures are read from.
//!
//! A model file holds its own pictures, and Bevy would unpack every one of them
//! at each start. So models are handed over with their pictures taken out, as
//! files of their own under `packed://`, which [`crate::mips`] loads without
//! unpacking. `packed://library/moss.glb/0.packed` is the first picture inside
//! that model, and `packed://textures/bark/color.jpg.packed` is a picture file.

use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

use bevy::{
    asset::io::{
        AssetReader, AssetReaderError, AssetSourceBuilder, AssetSourceId, PathStream, Reader, VecReader,
        file::FileAssetReader,
    },
    prelude::*,
};
use serde_json::Value;

/// The ending of everything that `packed://` offers.
pub const ENDING: &str = "packed";

/// Has to happen before Bevy's own plugins are added.
pub fn register(app: &mut App, assets: &Path) {
    let (models, pictures) = (assets.to_path_buf(), assets.to_path_buf());
    app.register_asset_source(
        AssetSourceId::Default,
        AssetSourceBuilder::new(move || {
            Box::new(Models { files: FileAssetReader::new(&models), root: models.clone() })
        }),
    )
    .register_asset_source(
        ENDING,
        AssetSourceBuilder::new(move || Box::new(Pictures { root: pictures.clone() })),
    );
}

/// The folder `assets`, but with the pictures taken out of models.
struct Models {
    files: FileAssetReader,
    root: PathBuf,
}

/// The pictures in the folder `assets`, also those inside models.
struct Pictures {
    root: PathBuf,
}

fn problem(error: io::Error, path: &Path) -> AssetReaderError {
    if error.kind() == io::ErrorKind::NotFound {
        AssetReaderError::NotFound(path.to_path_buf())
    } else {
        error.into()
    }
}

impl AssetReader for Models {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        let bytes = std::fs::read(self.root.join(path)).map_err(|error| problem(error, path))?;
        Ok(VecReader::new(match path.extension().and_then(|kind| kind.to_str()) {
            Some("glb") => without_pictures(&bytes, path).unwrap_or(bytes),
            Some("gltf") => text_without_pictures(&bytes, path).unwrap_or(bytes),
            _ => bytes,
        }))
    }

    async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        AssetReader::read_meta(&self.files, path).await
    }

    async fn read_directory<'a>(&'a self, path: &'a Path) -> Result<Box<PathStream>, AssetReaderError> {
        AssetReader::read_directory(&self.files, path).await
    }

    async fn is_directory<'a>(&'a self, path: &'a Path) -> Result<bool, AssetReaderError> {
        AssetReader::is_directory(&self.files, path).await
    }
}

impl AssetReader for Pictures {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        picture(&self.root, path).map(VecReader::new).map_err(|error| problem(error, path))
    }

    // They have no settings of their own, and can only be asked for one by one.
    async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        Err::<VecReader, _>(AssetReaderError::NotFound(path.to_path_buf()))
    }

    async fn read_directory<'a>(&'a self, path: &'a Path) -> Result<Box<PathStream>, AssetReaderError> {
        Err(AssetReaderError::NotFound(path.to_path_buf()))
    }

    async fn is_directory<'a>(&'a self, _: &'a Path) -> Result<bool, AssetReaderError> {
        Ok(false)
    }
}

/// The bytes of a picture as they are in the folder or in a model, still as a
/// JPEG or PNG.
fn picture(root: &Path, path: &Path) -> io::Result<Vec<u8>> {
    let file = path.with_extension("");
    let model = file.parent().filter(|model| model.extension().is_some_and(|kind| kind == "glb"));
    let Some(model) = model else { return std::fs::read(root.join(file)) };
    let wrong = || io::Error::new(io::ErrorKind::InvalidData, "there is no such picture in the model");
    let number: usize = file.file_name().and_then(|name| name.to_str()?.parse().ok()).ok_or_else(wrong)?;
    let mut model = File::open(root.join(model))?;
    let mut start = [0; 20];
    model.read_exact(&mut start)?;
    let length = about_length(&start).ok_or_else(wrong)?;
    let mut about = vec![0; length];
    model.read_exact(&mut about)?;
    let about: Value = serde_json::from_slice(&about)?;
    let view = about["images"][number]["bufferView"].as_u64().ok_or_else(wrong)?;
    let view = &about["bufferViews"][view as usize];
    let from = view["byteOffset"].as_u64().unwrap_or(0);
    let mut bytes = vec![0; view["byteLength"].as_u64().ok_or_else(wrong)? as usize];
    model.seek(SeekFrom::Start(20 + length as u64 + 8 + from))?;
    model.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// How long the descriptive part of a GLB file is, from its first 20 bytes.
fn about_length(start: &[u8]) -> Option<usize> {
    let number = |at: usize| Some(u32::from_le_bytes(start.get(at..at + 4)?.try_into().ok()?));
    (start.starts_with(b"glTF") && start.get(16..20)? == b"JSON").then(|| number(12))?.map(|n| n as usize)
}

/// A GLB file that names its pictures instead of holding them. None if it can't
/// be understood, which Bevy then explains better.
fn without_pictures(bytes: &[u8], path: &Path) -> Option<Vec<u8>> {
    let rest = 20 + about_length(bytes)?;
    let mut about = text_without_pictures(bytes.get(20..rest)?, path)?;
    about.resize(about.len().next_multiple_of(4), b' ');
    let rest = bytes.get(rest..)?;
    let mut made = Vec::with_capacity(20 + about.len() + rest.len());
    made.extend(&bytes[..8]);
    made.extend((20 + about.len() as u32 + rest.len() as u32).to_le_bytes());
    made.extend((about.len() as u32).to_le_bytes());
    made.extend(b"JSON");
    made.extend(about);
    made.extend(rest);
    Some(made)
}

fn text_without_pictures(about: &[u8], path: &Path) -> Option<Vec<u8>> {
    let mut about: Value = serde_json::from_slice(about).ok()?;
    let model = path.to_str()?.replace('\\', "/").replace('%', "%25");
    let folder = model.rsplit_once('/').map_or(String::new(), |(folder, _)| format!("{folder}/"));
    for (number, image) in about["images"].as_array_mut().into_iter().flatten().enumerate() {
        let image = image.as_object_mut()?;
        let place = match image.get("uri").and_then(Value::as_str) {
            Some(uri) if uri.starts_with("data:") || uri.contains("://") => continue,
            Some(uri) => format!("{folder}{uri}"),
            None => format!("{model}/{number}"),
        };
        image.remove("bufferView");
        image.insert("uri".into(), format!("{ENDING}://{place}.{ENDING}").into());
    }
    serde_json::to_vec(&about).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_taken_out_of_a_model_and_found_again() {
        let (root, path) = (Path::new("assets"), Path::new("library/moss.glb"));
        let whole = std::fs::read(root.join(path)).unwrap();
        let made = without_pictures(&whole, path).unwrap();
        assert_eq!(u32::from_le_bytes(made[8..12].try_into().unwrap()) as usize, made.len());
        let about = |bytes: &[u8]| -> Value {
            serde_json::from_slice(&bytes[20..20 + about_length(bytes).unwrap()]).unwrap()
        };
        let (before, after) = (about(&whole), about(&made));
        // What follows, the points and triangles, is untouched.
        let rest = |bytes: &[u8]| bytes[20 + about_length(bytes).unwrap()..].to_vec();
        assert!(rest(&whole) == rest(&made));
        assert_eq!(before["meshes"], after["meshes"]);
        let images = after["images"].as_array().unwrap();
        assert!(!images.is_empty());
        for (number, image) in images.iter().enumerate() {
            assert!(image.get("bufferView").is_none());
            let uri = image["uri"].as_str().unwrap();
            assert_eq!(uri, format!("packed://library/moss.glb/{number}.packed"));
            let bytes = picture(root, Path::new(uri.strip_prefix("packed://").unwrap())).unwrap();
            assert!(bytes.starts_with(b"\xff\xd8\xff") || bytes.starts_with(b"\x89PNG"));
            let view =
                &before["bufferViews"][before["images"][number]["bufferView"].as_u64().unwrap() as usize];
            assert_eq!(bytes.len() as u64, view["byteLength"].as_u64().unwrap());
        }
    }

    #[test]
    fn a_picture_beside_a_model_is_found_too() {
        let about = br#"{"images":[{"uri":"textures/a%20b.jpg"},{"uri":"data:image/png;base64,AA"}]}"#;
        let made = text_without_pictures(about, Path::new("models/fern/fern.gltf")).unwrap();
        let made: Value = serde_json::from_slice(&made).unwrap();
        assert_eq!(made["images"][0]["uri"], "packed://models/fern/textures/a%20b.jpg.packed");
        assert_eq!(made["images"][1]["uri"], "data:image/png;base64,AA");
    }
}
