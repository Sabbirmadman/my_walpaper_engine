//! What was made once and can be used again when the scene changes: model files
//! with everything in them, what is known about their shapes, and materials.
//! The card keeps them too, so nothing has to be sent there again.

use std::{collections::BTreeMap, path::Path, sync::Arc, time::SystemTime};

use bevy::{gltf::Gltf, mesh::Indices, platform::collections::HashMap, prelude::*};

use super::{Contour, Piece};
use crate::{
    materials::{GlassMaterial, SurfaceMaterial},
    mips,
};

#[derive(Resource, Default)]
pub struct Shelf {
    /// Counts the scenes that were opened.
    scene: u32,
    files: HashMap<String, Kept<Handle<Gltf>>>,
    /// Materials by their name, and whether the picture follows the grain.
    solids: HashMap<(String, bool), Kept<Handle<SurfaceMaterial>>>,
    clears: HashMap<(String, bool), Kept<Handle<GlassMaterial>>>,
    /// Counts how often everything was put up.
    round: u32,
    /// Shapes that were worked out here, by what is in them, and the last round
    /// that used each.
    meshes: HashMap<[u64; 2], (Handle<Mesh>, u32)>,
}

/// What tells a shape from all others.
pub fn print_of(mesh: &Mesh) -> [u64; 2] {
    let about = format!("{:?}", mesh.primitive_topology());
    let order: Vec<u8> = match mesh.indices() {
        Some(Indices::U16(all)) => all.iter().flat_map(|one| one.to_le_bytes()).collect(),
        Some(Indices::U32(all)) => all.iter().flat_map(|one| one.to_le_bytes()).collect(),
        None => Vec::new(),
    };
    let names: Vec<_> = mesh.attributes().map(|(about, _)| about.name).collect();
    let numbers = mesh.attributes().map(|(_, values)| values.get_bytes());
    let names = names.iter().map(|name| name.as_bytes());
    mips::hash([about.as_bytes(), &order].into_iter().chain(names).chain(numbers))
}

struct Kept<T> {
    what: T,
    /// Everything that it was made from. When that changes, it is made anew.
    from: String,
    /// The last scene that used it.
    used: u32,
}

fn take<K: std::hash::Hash + Eq, T: Clone>(
    shelf: &mut HashMap<K, Kept<T>>,
    scene: u32,
    key: K,
    from: String,
    make: impl FnOnce() -> T,
) -> T {
    if let Some(kept) = shelf.get_mut(&key).filter(|kept| kept.from == from) {
        kept.used = scene;
        return kept.what.clone();
    }
    let what = make();
    shelf.insert(key, Kept { what: what.clone(), from, used: scene });
    what
}

impl Shelf {
    /// Another scene is opened, not the same one changed.
    pub fn next_scene(&mut self) {
        self.scene += 1;
    }

    /// Everything is about to be put up once more.
    pub fn next_round(&mut self) {
        self.round += 1;
    }

    /// The same shape as before, if there was one, so that the card has it
    /// already and no memory is asked for.
    pub fn mesh(&mut self, meshes: &mut Assets<Mesh>, print: [u64; 2], mesh: Mesh) -> Handle<Mesh> {
        let kept = self.meshes.entry(print).or_insert_with(|| (meshes.add(mesh), 0));
        kept.1 = self.round;
        kept.0.clone()
    }

    /// Lets go of what neither this scene nor the one before has used. Shapes
    /// take the most room, and wait for one change only.
    pub fn tidy(&mut self) {
        let last = self.round.saturating_sub(1);
        self.meshes.retain(|_, (_, used)| *used >= last);
        let least = self.scene.saturating_sub(1);
        self.files.retain(|_, kept| kept.used >= least);
        self.solids.retain(|_, kept| kept.used >= least);
        self.clears.retain(|_, kept| kept.used >= least);
    }

    /// A model file. It is read again when it was changed.
    pub fn file(&mut self, server: &AssetServer, file: &str) -> Handle<Gltf> {
        let from = format!("{:?}", changed(file));
        if self.files.get(file).is_some_and(|kept| kept.from != from) {
            // While anyone holds the old one, it would be handed out again.
            self.files.remove(file);
        }
        take(&mut self.files, self.scene, file.into(), from, || server.load(file.to_string()))
    }

    pub fn solid(
        &mut self,
        key: (String, bool),
        from: String,
        make: impl FnOnce() -> Handle<SurfaceMaterial>,
    ) -> Handle<SurfaceMaterial> {
        take(&mut self.solids, self.scene, key, from, make)
    }

    pub fn clear(
        &mut self,
        name: &str,
        from: String,
        make: impl FnOnce() -> Handle<GlassMaterial>,
    ) -> Handle<GlassMaterial> {
        take(&mut self.clears, self.scene, (name.into(), false), from, make)
    }
}

/// When a model file was last written to.
fn changed(file: &str) -> Option<SystemTime> {
    std::fs::metadata(Path::new("assets").join(file)).and_then(|about| about.modified()).ok()
}

/// What is known about the model files that were read. Copies share it.
#[derive(Resource, Default, Clone)]
pub struct Models(BTreeMap<String, Known>);

#[derive(Clone)]
struct Known {
    changed: Option<SystemTime>,
    pieces: Arc<BTreeMap<String, Piece>>,
    /// The shape of each piece.
    contours: Arc<BTreeMap<String, Arc<Contour>>>,
}

impl Models {
    /// Whether this file was read, and has not changed since.
    pub fn knows(&self, file: &str) -> bool {
        self.0.get(file).is_some_and(|known| known.changed == changed(file))
    }

    pub fn learn(
        &mut self,
        file: &str,
        pieces: BTreeMap<String, Piece>,
        contours: BTreeMap<String, Arc<Contour>>,
    ) {
        let known =
            Known { changed: changed(file), pieces: Arc::new(pieces), contours: Arc::new(contours) };
        self.0.insert(file.into(), known);
    }

    /// Forgets the files that no shelf has any more.
    pub fn tidy(&mut self, shelf: &Shelf) {
        self.0.retain(|file, _| shelf.files.contains_key(file));
    }

    pub fn pieces(&self, file: &str) -> Option<&BTreeMap<String, Piece>> {
        self.0.get(file).map(|known| &*known.pieces)
    }

    pub fn contours(&self, file: &str) -> Option<&BTreeMap<String, Arc<Contour>>> {
        self.0.get(file).map(|known| &*known.contours)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_material_is_kept_for_as_long_as_two_scenes_go_without_it() {
        let mut shelf = Shelf::default();
        let mut made = 0;
        let mut ask = |shelf: &mut Shelf, name: &str, from: &str| {
            shelf.solid((name.into(), false), from.into(), || {
                made += 1;
                Handle::default()
            });
            made
        };
        assert_eq!(ask(&mut shelf, "stone", "grey"), 1);
        assert_eq!(ask(&mut shelf, "stone", "grey"), 1, "it was there already");
        assert_eq!(ask(&mut shelf, "stone", "red"), 2, "it looks different now");
        shelf.next_scene();
        ask(&mut shelf, "sand", "yellow");
        shelf.tidy();
        assert_eq!(shelf.solids.len(), 2, "the scene before may come back");
        shelf.next_scene();
        ask(&mut shelf, "sand", "yellow");
        shelf.tidy();
        assert_eq!(shelf.solids.len(), 1);
    }

    #[test]
    fn the_same_shape_is_kept_once() {
        let (mut shelf, mut meshes) = (Shelf::default(), Assets::<Mesh>::default());
        let mut add = |shelf: &mut Shelf, size: f32| {
            let mesh = Mesh::from(Cuboid::new(size, 1.0, 1.0));
            shelf.mesh(&mut meshes, print_of(&mesh), mesh)
        };
        let first = add(&mut shelf, 1.0);
        assert_eq!(first, add(&mut shelf, 1.0));
        assert_ne!(first, add(&mut shelf, 1.001));
        for left in [2, 1] {
            shelf.next_round();
            add(&mut shelf, 1.0);
            shelf.tidy();
            assert_eq!(shelf.meshes.len(), left);
        }
    }
}
