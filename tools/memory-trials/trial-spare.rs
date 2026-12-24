//! Large blocks of memory straight from the system, on a Mac and on Windows.
//! What usually hands out memory there keeps blocks that were freed, which
//! after loading a scene are hundreds of megabytes that still count as used. On
//! a Mac it offers no way to hand them back: `malloc_zone_pressure_relief` does
//! nothing there. On Windows, small blocks that stay end up between them, and
//! with every change of a scene more was kept.

use std::{
    alloc::{GlobalAlloc, Layout, System},
    ffi::c_void,
    ptr,
};

#[global_allocator]
static MEMORY: Memory = Memory;

struct Memory;

pub static BIG: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
pub static SMALL: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
fn note(layout: Layout, sign: i64) {
    let to = if is_large(layout) { &BIG } else { &SMALL };
    to.fetch_add(sign * layout.size() as i64, std::sync::atomic::Ordering::Relaxed);
}

/// From how many bytes on a block comes straight from the system. That takes
/// longer, so not for the many small ones.
const LARGE: usize = 64 << 10;

/// The same for every call about one block, as each gets the same layout.
fn is_large(layout: Layout) -> bool {
    layout.size() >= LARGE && layout.align() <= PAGE
}

#[cfg(target_os = "macos")]
mod pages {
    use super::{c_void, ptr};

    /// The system hands out whole pages of this size.
    pub const PAGE: usize = 16 << 10;

    unsafe extern "C" {
        fn mmap(at: *mut c_void, size: usize, may: i32, kind: i32, file: i32, from: i64) -> *mut c_void;
        fn munmap(at: *mut c_void, size: usize) -> i32;
    }

    const READ_AND_WRITE: i32 = 1 | 2;
    const PRIVATE_WITHOUT_FILE: i32 = 0x2 | 0x1000;

    /// Empty pages, or null when there are none.
    pub fn map(size: usize) -> *mut u8 {
        // SAFETY: a new block of its own, which overlaps nothing.
        let block = unsafe { mmap(ptr::null_mut(), size, READ_AND_WRITE, PRIVATE_WITHOUT_FILE, -1, 0) };
        // It says -1 when there is none.
        if block.addr() == usize::MAX { ptr::null_mut() } else { block.cast() }
    }

    /// Gives a block back.
    ///
    /// # Safety
    /// It has to come from `map` with this size, and nobody may use it any more.
    pub unsafe fn unmap(block: *mut u8, size: usize) {
        // SAFETY: the caller sees to it.
        unsafe { munmap(block.cast(), size) };
    }
}

#[cfg(windows)]
mod pages {
    use super::{c_void, ptr};

    /// The system hands out whole pages of this size.
    pub const PAGE: usize = 4 << 10;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn VirtualAlloc(at: *mut c_void, size: usize, kind: u32, may: u32) -> *mut c_void;
        fn VirtualFree(at: *mut c_void, size: usize, kind: u32) -> i32;
    }

    const COMMIT_AND_RESERVE: u32 = 0x1000 | 0x2000;
    const READ_AND_WRITE: u32 = 0x4;
    const RELEASE: u32 = 0x8000;

    /// Empty pages, or null when there are none.
    pub fn map(size: usize) -> *mut u8 {
        // SAFETY: a new block of its own, which overlaps nothing.
        unsafe { VirtualAlloc(ptr::null_mut(), size, COMMIT_AND_RESERVE, READ_AND_WRITE).cast() }
    }

    /// Gives a block back.
    ///
    /// # Safety
    /// It has to come from `map`, and nobody may use it any more.
    pub unsafe fn unmap(block: *mut u8, _size: usize) {
        // SAFETY: the caller sees to it. The system knows the size, and wants 0.
        unsafe { VirtualFree(block.cast(), 0, RELEASE) };
    }
}

use pages::{PAGE, map, unmap};

// SAFETY: every block comes from `map` or `System` as a whole, and goes back to
// the one it came from, which its layout tells.
unsafe impl GlobalAlloc for Memory {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note(layout, 1);
        // SAFETY: the caller keeps the rules of `GlobalAlloc`.
        if is_large(layout) { map(layout.size()) } else { unsafe { System.alloc(layout) } }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note(layout, 1);
        // New pages are empty already.
        // SAFETY: as above.
        if is_large(layout) { map(layout.size()) } else { unsafe { System.alloc_zeroed(layout) } }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        note(layout, -1);
        if is_large(layout) {
            // SAFETY: it came from `map` with this size.
            unsafe { unmap(block, layout.size()) };
        } else {
            // SAFETY: it came from `System` with this layout.
            unsafe { System.dealloc(block, layout) };
        }
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: the caller sees to it that the size fits the alignment.
        let wanted = unsafe { Layout::from_size_align_unchecked(size, layout.align()) };
        match (is_large(layout), is_large(wanted)) {
            // SAFETY: it came from `System` with this layout.
            (false, false) => {
                note(layout, -1);
                note(wanted, 1);
                return unsafe { System.realloc(block, layout, size) };
            }
            // It still fits its pages, and needs no fewer.
            (true, true) if layout.size().div_ceil(PAGE) == size.div_ceil(PAGE) => {
                note(layout, -1);
                note(wanted, 1);
                return block;
            }
            _ => {}
        }
        // SAFETY: both blocks are at least as large as what is copied, and the
        // old one is given back with the layout it came with.
        unsafe {
            let new = self.alloc(wanted);
            if !new.is_null() {
                ptr::copy_nonoverlapping(block, new, layout.size().min(size));
                self.dealloc(block, layout);
            }
            new
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn blocks_keep_what_is_in_them_while_they_grow_and_shrink() {
        let mut list: Vec<u32> = Vec::new();
        for i in 0..400_000 {
            list.push(i);
        }
        assert!(list.iter().copied().eq(0..400_000));
        for length in [300_000, 65_537, 65_536, 65_535, 10] {
            list.truncate(length);
            list.shrink_to_fit();
            assert!(list.iter().copied().eq(0..length as u32), "{length}");
        }
        assert!(vec![0u8; 5 << 20].iter().all(|&byte| byte == 0));
    }
}
