//! Keeps what takes long to work out about a scene in the folder `cache`: the
//! painted sky, the ground, where stones came to rest, where plants found a
//! place, how far everything is from something solid, and the simpler versions of
//! models. Each stage is found by
//! what it was made from and nothing else, so a new plant doesn't move a stone,
//! and a new lamp works out nothing.

use std::{
    fmt::Write,
    fs::{self, File},
    path::{Path, PathBuf},
    sync::{
        LazyLock,
        atomic::{AtomicU32, Ordering},
    },
    time::SystemTime,
};

use crate::mips::{self, hash};

/// Goes up when the way in which stages are written changes.
const VERSION: u64 = 1;

/// The parts of this program that a stage is worked out by. When one changes,
/// whatever it made before is made again, so nobody has to think of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Sky,
    Ground,
    /// Where everything hard is, and where the loose things came to rest.
    Hard,
    Plants,
    /// Distances to solid things, for the graphics card.
    Solids,
    /// Versions of a model with fewer triangles.
    Simpler,
}

impl Stage {
    fn name(self) -> &'static str {
        match self {
            Self::Sky => "sky",
            Self::Ground => "ground",
            Self::Hard => "hard",
            Self::Plants => "plants",
            Self::Solids => "solids",
            Self::Simpler => "simpler",
        }
    }

    fn made_by(self) -> [u64; 2] {
        static WORLD: LazyLock<[u64; 2]> = LazyLock::new(|| hash([include_bytes!("world.rs").as_slice()]));
        static GROUND: LazyLock<[u64; 2]> =
            LazyLock::new(|| hash([include_bytes!("soil.rs").as_slice(), include_bytes!("shapes.rs")]));
        static PLACES: LazyLock<[u64; 2]> = LazyLock::new(|| {
            hash([
                include_bytes!("fit.rs").as_slice(),
                include_bytes!("lie.rs"),
                include_bytes!("shell.rs"),
                include_bytes!("solids.rs"),
                include_bytes!("physics.rs"),
                include_bytes!("library.rs"),
            ])
        });
        static RELIEF: LazyLock<[u64; 2]> =
            LazyLock::new(|| hash([include_bytes!("relief.rs").as_slice(), include_bytes!("water.rs")]));
        static SIMPLER: LazyLock<[u64; 2]> =
            LazyLock::new(|| hash([include_bytes!("simpler.rs").as_slice()]));
        let parts: &[&[u64; 2]] = match self {
            Self::Sky => &[&WORLD],
            Self::Ground => &[&GROUND],
            Self::Hard | Self::Plants => &[&WORLD, &GROUND, &PLACES],
            Self::Solids => &[&WORLD, &GROUND, &PLACES, &RELIEF],
            Self::Simpler => &[&SIMPLER],
        };
        let all: Vec<u8> = parts.iter().flat_map(|part| part.iter()).flat_map(|n| n.to_le_bytes()).collect();
        hash([&*all])
    }
}

/// Everything that a stage is made from, as text.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Key(String);

impl Key {
    pub fn with(mut self, part: impl std::fmt::Debug) -> Self {
        // Writing into a text always works.
        let _ = write!(self.0, "{part:?};");
        self
    }

    /// A file that is read for it: how long it is, and when it was written.
    pub fn file(self, file: &str) -> Self {
        let about = fs::metadata(Path::new("assets").join(file)).ok();
        self.with((file, about.map(|about| (about.len(), about.modified().ok()))))
    }

    pub fn place(&self, stage: Stage) -> PathBuf {
        let [a, b] = stage.made_by();
        let [c, d] = hash([self.0.as_bytes()]);
        let all: Vec<u8> = [VERSION, a, b, c, d].iter().flat_map(|n| n.to_le_bytes()).collect();
        let [a, b] = hash([&*all]);
        Path::new("cache").join(format!("{}-{a:016x}{b:016x}.stage", stage.name()))
    }
}

/// How many bytes at the end say whether the rest is whole.
const SEAL: usize = 16;

/// What was kept, if it is there and whole.
pub fn find(stage: Stage, key: &Key) -> Option<Vec<u8>> {
    let place = key.place(stage);
    let mut data = fs::read(&place).ok()?;
    let end = data.len().checked_sub(SEAL)?;
    let seal = hash([&data[..end]]).map(u64::to_le_bytes).concat();
    if data[end..] != seal {
        return None;
    }
    data.truncate(end);
    // The ones that nobody asks for go first when the folder is full.
    if let Ok(file) = File::options().write(true).open(&place) {
        let _ = file.set_modified(SystemTime::now());
    }
    Some(data)
}

/// Keeps it for the next time, in a thread of its own. If that fails, it is
/// worked out again.
pub fn keep(stage: Stage, key: &Key, mut data: Vec<u8>) {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let place = key.place(stage);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    std::thread::spawn(move || {
        data.extend(hash([&*data]).map(u64::to_le_bytes).concat());
        // Written under another name first, so that no half file is ever read.
        let half = place.with_extension(format!("{}-{count}.part", std::process::id()));
        let _ = fs::create_dir_all("cache");
        if fs::write(&half, &data).and_then(|()| fs::rename(&half, &place)).is_err() {
            let _ = fs::remove_file(&half);
        }
        mips::tidy();
    });
}

/// Many numbers as bytes, and back.
pub fn to_bytes(all: &[f32]) -> Vec<u8> {
    all.iter().flat_map(|number| number.to_le_bytes()).collect()
}

pub fn from_bytes(bytes: &[u8]) -> Vec<f32> {
    bytes.as_chunks::<4>().0.iter().map(|part| f32::from_le_bytes(*part)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stage_is_found_by_what_it_was_made_from() {
        let key = |what: &str| Key::default().with(what).with(Some(2.5));
        assert_eq!(key("stone").place(Stage::Hard), key("stone").place(Stage::Hard));
        assert_ne!(key("stone").place(Stage::Hard), key("sand").place(Stage::Hard));
        assert_ne!(key("stone").place(Stage::Hard), key("stone").place(Stage::Plants));
    }

    #[test]
    fn a_broken_file_counts_as_none() {
        let key = Key::default().with("only for a test").with(std::process::id());
        let place = key.place(Stage::Ground);
        assert_eq!(find(Stage::Ground, &key), None);
        let data = to_bytes(&[1.5, -2.0, 0.0]);
        keep(Stage::Ground, &key, data.clone());
        for _ in 0..200 {
            if place.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(find(Stage::Ground, &key).as_ref(), Some(&data));
        assert_eq!(from_bytes(&data), [1.5, -2.0, 0.0]);
        let mut broken = fs::read(&place).unwrap();
        broken[5] ^= 1;
        fs::write(&place, &broken).unwrap();
        assert_eq!(find(Stage::Ground, &key), None);
        fs::write(&place, &broken[..9]).unwrap();
        assert_eq!(find(Stage::Ground, &key), None);
        fs::remove_file(&place).unwrap();
    }
}
