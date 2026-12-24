//! Models and pictures are opened a few at a time. A picture is ten times as
//! large unpacked as in its file, and four times as large as once it is packed
//! for the graphics card. All of a scene's files at once needed more than a
//! gigabyte for a moment, only to wait for each other.

use std::{
    path::{Path, PathBuf},
    sync::Mutex,
    task::{Poll, Waker},
    time::{Duration, Instant},
};

use bevy::{
    asset::io::{AssetReader, AssetReaderError, ErasedAssetReader, PathStream, Reader},
    prelude::*,
};

/// So many files may be open, from being read until their pictures are packed.
const AT_ONCE: usize = 4;
/// A file that nobody wanted any more is never heard of again.
const FORGOTTEN: Duration = Duration::from_secs(5);

struct Turns {
    open: Vec<(PathBuf, Instant)>,
    waiting: Vec<Waker>,
}

static TURNS: Mutex<Turns> = Mutex::new(Turns { open: Vec::new(), waiting: Vec::new() });

impl Turns {
    /// Whether a file may be read now. One that is open already may be.
    fn take(&mut self, path: &Path) -> bool {
        if self.open.iter().any(|(open, _)| open == path) {
            return true;
        }
        let free = self.open.len() < AT_ONCE;
        if free {
            self.open.push((path.into(), Instant::now()));
        }
        free
    }

    fn free(&mut self, is_done: impl Fn(&Path, Instant) -> bool) {
        self.open.retain(|(path, since)| !is_done(path, *since));
        if self.open.len() < AT_ONCE {
            self.waiting.drain(..).for_each(Waker::wake);
        }
    }
}

async fn turn(path: &Path) {
    std::future::poll_fn(|context| {
        // Without the list everything is read at once, which works as well.
        let Ok(mut turns) = TURNS.lock() else { return Poll::Ready(()) };
        if turns.take(path) {
            return Poll::Ready(());
        }
        turns.waiting.push(context.waker().clone());
        Poll::Pending
    })
    .await;
}

/// The pictures of these files are packed, so others may follow.
pub fn done(files: &[PathBuf]) {
    if let Ok(mut turns) = TURNS.lock() {
        let now = Instant::now();
        turns.free(|path, since| {
            files.iter().any(|file| file == path) || now.duration_since(since) > FORGOTTEN
        });
    }
}

/// Reads files as Bevy does, but each in its turn.
pub struct InTurn(pub Box<dyn ErasedAssetReader>);

impl AssetReader for InTurn {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        turn(path).await;
        self.0.read(path).await
    }

    async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        self.0.read_meta(path).await
    }

    async fn read_directory<'a>(&'a self, path: &'a Path) -> Result<Box<PathStream>, AssetReaderError> {
        self.0.read_directory(path).await
    }

    async fn is_directory<'a>(&'a self, path: &'a Path) -> Result<bool, AssetReaderError> {
        self.0.is_directory(path).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_few_files_are_open_at_once() {
        let mut turns = Turns { open: Vec::new(), waiting: Vec::new() };
        let files: Vec<_> = (0..AT_ONCE + 1).map(|i| PathBuf::from(format!("{i}.glb"))).collect();
        for file in &files[..AT_ONCE] {
            assert!(turns.take(file));
        }
        assert!(!turns.take(&files[AT_ONCE]));
        assert!(turns.take(&files[0]), "an open file can be read again");
        turns.free(|path, _| path == files[1]);
        assert!(turns.take(&files[AT_ONCE]));
    }
}
