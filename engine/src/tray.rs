//! The wallpaper's icon beside the clock of Windows, so that it can always be
//! stopped, also when the page is closed.

use std::{
    ffi::c_void,
    ptr,
    sync::{
        OnceLock,
        atomic::{AtomicIsize, Ordering},
    },
    thread,
};

type Handle = *mut c_void;

#[repr(C)]
struct Class {
    style: u32,
    answer: extern "system" fn(Handle, u32, usize, isize) -> isize,
    more: [i32; 2],
    program: Handle,
    icon: Handle,
    cursor: Handle,
    background: Handle,
    menu: *const u16,
    name: *const u16,
}

/// `NOTIFYICONDATAW`, as Windows has known it since Vista.
#[repr(C)]
struct Icon {
    size: u32,
    window: Handle,
    id: u32,
    flags: u32,
    message: u32,
    icon: Handle,
    tip: [u16; 128],
    state: [u32; 2],
    info: [u16; 256],
    version: u32,
    info_title: [u16; 64],
    info_flags: u32,
    guid: [u32; 4],
    balloon: Handle,
}

#[repr(C)]
struct Message {
    window: Handle,
    kind: u32,
    first: usize,
    second: isize,
    time: u32,
    at: [i32; 2],
    private: u32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassW(class: *const Class) -> u16;
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn CreateWindowExW(
        more: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        wide: i32,
        high: i32,
        parent: Handle,
        menu: Handle,
        program: Handle,
        about: Handle,
    ) -> Handle;
    fn DefWindowProcW(window: Handle, kind: u32, first: usize, second: isize) -> isize;
    fn GetMessageW(message: *mut Message, window: Handle, from: u32, to: u32) -> i32;
    fn DispatchMessageW(message: *const Message) -> isize;
    fn CreateIcon(
        program: Handle,
        wide: i32,
        high: i32,
        planes: u8,
        bits: u8,
        mask: *const u8,
        colours: *const u8,
    ) -> Handle;
    fn CreatePopupMenu() -> Handle;
    fn AppendMenuW(menu: Handle, flags: u32, id: usize, text: *const u16) -> i32;
    fn TrackPopupMenu(
        menu: Handle,
        flags: u32,
        x: i32,
        y: i32,
        zero: i32,
        window: Handle,
        part: *const c_void,
    ) -> i32;
    fn DestroyMenu(menu: Handle) -> i32;
    fn GetCursorPos(at: *mut [i32; 2]) -> i32;
    fn SetForegroundWindow(window: Handle) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn Shell_NotifyIconW(what: u32, icon: *const Icon) -> i32;
}

const CLICKED: u32 = 0x8001;
const SIDE: usize = 32;

/// What happens when somebody wants it to stop.
static STOP: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
/// The window that hears of the clicks. The icon belongs to it.
static WINDOW: AtomicIsize = AtomicIsize::new(0);
/// What Windows says when the bar with the icons is new and empty.
static NEW_BAR: OnceLock<u32> = OnceLock::new();

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// A leaf in a round tank, as blue, green, red and how solid it is.
fn picture() -> Vec<u8> {
    let point = |at: usize| {
        let place = |side: usize| (side as f32 + 0.5) / SIDE as f32 * 2.0 - 1.0;
        let (x, y) = (place(at % SIDE), place(at / SIDE));
        let solid = ((0.97 - x.hypot(y)) * SIDE as f32 / 2.0).clamp(0.0, 1.0);
        // Two circles that overlap make the leaf, and its middle is a line.
        let (along, across) = ((x - y) * 0.707, (x + y) * 0.707);
        let leaf = along.hypot(across.abs() + 0.45) < 0.8;
        let line = across.abs() < 0.05 && along.abs() < 0.8;
        let [red, green, blue] = if leaf && !line { [150, 205, 95] } else { [24, 52, 44] };
        [blue, green, red, (solid * 255.0) as u8]
    };
    (0..SIDE * SIDE).flat_map(point).collect()
}

/// Puts the icon there.
pub fn show(stop: impl Fn() + Send + Sync + 'static) {
    let _ = STOP.set(Box::new(stop));
    thread::spawn(|| {
        let name = wide("TerrariumTray");
        let none = ptr::null_mut();
        let class = Class {
            style: 0,
            answer,
            more: [0; 2],
            program: none,
            icon: none,
            cursor: none,
            background: none,
            menu: ptr::null(),
            name: name.as_ptr(),
        };
        // SAFETY: the texts end with a zero and stay until the end of the thread,
        // which never comes, and the window belongs to this thread.
        unsafe {
            let _ = NEW_BAR.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
            RegisterClassW(&class);
            let window =
                CreateWindowExW(0, name.as_ptr(), name.as_ptr(), 0, 0, 0, 0, 0, none, none, none, none);
            WINDOW.store(window as isize, Ordering::Relaxed);
            put(window, true);
            let mut message =
                Message { window: none, kind: 0, first: 0, second: 0, time: 0, at: [0; 2], private: 0 };
            while GetMessageW(&mut message, none, 0, 0) > 0 {
                DispatchMessageW(&message);
            }
        }
    });
}

/// Takes it away. Without that, Windows shows it until the mouse is over it.
pub fn hide() {
    let window = WINDOW.load(Ordering::Relaxed);
    if window != 0 {
        put(window as Handle, false);
    }
}

fn put(window: Handle, there: bool) {
    const ADD: u32 = 0;
    const REMOVE: u32 = 2;
    const WITH_MESSAGE_ICON_TIP: u32 = 1 | 2 | 4;
    let mut tip = [0; 128];
    for (to, letter) in tip.iter_mut().zip("Terrarium wallpaper".encode_utf16()) {
        *to = letter;
    }
    let picture = picture();
    // SAFETY: the picture has as many points as it says, and the size of the
    // description is the one that Windows expects.
    unsafe {
        let icon = CreateIcon(
            ptr::null_mut(),
            SIDE as i32,
            SIDE as i32,
            1,
            32,
            [0; SIDE * 4].as_ptr(),
            picture.as_ptr(),
        );
        let about = Icon {
            size: size_of::<Icon>() as u32,
            window,
            id: 1,
            flags: WITH_MESSAGE_ICON_TIP,
            message: CLICKED,
            icon,
            tip,
            state: [0; 2],
            info: [0; 256],
            version: 0,
            info_title: [0; 64],
            info_flags: 0,
            guid: [0; 4],
            balloon: ptr::null_mut(),
        };
        Shell_NotifyIconW(if there { ADD } else { REMOVE }, &about);
    }
}

extern "system" fn answer(window: Handle, kind: u32, first: usize, second: isize) -> isize {
    const LEFT: isize = 0x202;
    const RIGHT: isize = 0x205;
    if kind == CLICKED && (second == LEFT || second == RIGHT) {
        if ask(window) {
            hide();
            if let Some(stop) = STOP.get() {
                stop();
            }
        }
        return 0;
    }
    if NEW_BAR.get() == Some(&kind) {
        put(window, true);
    }
    // SAFETY: passed on as it came.
    unsafe { DefWindowProcW(window, kind, first, second) }
}

/// Opens the menu, and says whether somebody chose to stop.
fn ask(window: Handle) -> bool {
    const SAY_WHICH: u32 = 0x100 | 0x80;
    let mut at = [0; 2];
    // SAFETY: the text ends with a zero, and the menu is gone after this.
    unsafe {
        let menu = CreatePopupMenu();
        AppendMenuW(menu, 0, 1, wide("Stop the wallpaper").as_ptr());
        GetCursorPos(&mut at);
        // Otherwise the menu stays when somebody clicks beside it.
        SetForegroundWindow(window);
        let chosen = TrackPopupMenu(menu, SAY_WHICH, at[0], at[1], 0, window, ptr::null());
        DestroyMenu(menu);
        chosen == 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_is_as_large_as_windows_expects() {
        assert_eq!(size_of::<Icon>(), 976);
        assert_eq!(size_of::<Class>(), 72);
        assert_eq!(size_of::<Message>(), 48);
        let picture = picture();
        assert_eq!(picture.len(), SIDE * SIDE * 4);
        // Its corners can be seen through, and its middle can't.
        assert_eq!((picture[3], picture[(SIDE / 2 * SIDE + SIDE / 2) * 4 + 3]), (0, 255));
    }
}
