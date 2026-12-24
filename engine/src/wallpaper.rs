//! The tank as wallpaper: a window behind the icons of the desktop, on Windows.
//!
//!     terrarium-engine --wallpaper target/live/wallpaper.txt
//!
//! This is a program of its own, so it goes on when the page is closed. The file
//! holds its orders, one on each line:
//!
//!     home C:\Users\me\Terrarium
//!     open target/live/wallpaper.json
//!     screen \\.\DISPLAY1
//!     graphics preset light
//!     fps 30
//!     battery rest
//!
//! `home` is the folder with the assets, for when Windows starts it.
//!
//! It follows every change of the file, and ends when the file is gone. Beside it,
//! in `wallpaper.state`, it says how it is doing, such as
//! `{"process":1234,"program":"terrarium-engine.exe","rests":"covered"}`.
//!
//! The icon beside the clock (tray.rs) stops it too, by removing that file.
//!
//! While nobody can see it, it draws nothing at all: when windows cover its
//! screen, something runs in full screen, the computer is locked, or, if wanted,
//! on battery. `--screens` lists the screens it can be on.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use bevy::{math::IRect, prelude::*};

use crate::pace::Pace;

/// What the wallpaper has to be like.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Orders {
    pub home: Option<PathBuf>,
    pub scene: PathBuf,
    /// As Windows calls it, or nothing for the main one.
    pub screen: String,
    /// How it is drawn, see `graphics.rs`.
    pub graphics: Option<String>,
    /// The most pictures a second.
    pub fps: Option<String>,
    /// Whether to rest while no cable is in.
    pub save_battery: bool,
}

impl Orders {
    fn from(text: &str) -> Self {
        let mut orders = Self::default();
        for line in text.lines() {
            let (what, how) = line.split_once(' ').unwrap_or((line, ""));
            match what {
                "home" => orders.home = Some(how.into()),
                "open" => orders.scene = how.into(),
                "screen" => orders.screen = how.into(),
                "graphics" => orders.graphics = Some(how.into()),
                "fps" => orders.fps = Some(how.into()),
                "battery" => orders.save_battery = how == "rest",
                _ => {}
            }
        }
        orders
    }

    /// Nothing when there are none any more, which means that it has to stop.
    pub fn read(file: &Path) -> io::Result<Option<Self>> {
        match fs::read_to_string(file) {
            Ok(text) => Ok(Some(Self::from(&text))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }
}

/// Whether nothing of a screen can be seen behind these windows. A gap narrower
/// than a hundredth of the screen doesn't count.
#[cfg_attr(not(windows), allow(dead_code))]
fn is_covered(screen: IRect, windows: &[IRect]) -> bool {
    const POINTS: i32 = 100;
    (0..POINTS * POINTS).all(|at| {
        let part = IVec2::new(at % POINTS, at / POINTS) * 2 + 1;
        let point = screen.min + screen.size() * part / (POINTS * 2);
        windows.iter().any(|window| window.contains(point))
    })
}

#[cfg(windows)]
pub use here::{WallpaperPlugin, only_one, screens, window};

#[cfg(windows)]
mod here {
    use std::{
        ffi::c_void,
        fs, process, ptr,
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, AtomicIsize, Ordering},
            mpsc,
        },
        thread,
        time::{Duration, Instant},
    };

    use bevy::{
        ecs::system::NonSendMarker,
        render::{Render, RenderApp, RenderSystems, render_resource::PipelineCache},
        window::{PrimaryWindow, RawHandleWrapper, WindowPosition, WindowResolution},
        winit::{EventLoopProxyWrapper, WinitUserEvent},
    };
    use serde_json::json;

    use super::*;
    use crate::{graphics::Graphics, library::Part, tray, world::SceneFile};

    type Handle = *mut c_void;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Sides {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    impl Sides {
        fn rect(self) -> IRect {
            IRect::new(self.left, self.top, self.right, self.bottom)
        }
    }

    #[repr(C)]
    struct About {
        size: u32,
        whole: Sides,
        /// Without the taskbar.
        free: Sides,
        flags: u32,
        name: [u16; 32],
    }

    #[repr(C)]
    #[derive(Default)]
    struct Power {
        cable: u8,
        rest: [u8; 11],
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetProcessDpiAwarenessContext(context: isize) -> i32;
        fn EnumDisplayMonitors(
            device: Handle,
            clip: *const Sides,
            each: extern "system" fn(Handle, Handle, *const Sides, isize) -> i32,
            to: isize,
        ) -> i32;
        fn GetMonitorInfoW(monitor: Handle, about: *mut About) -> i32;
        fn EnumWindows(each: extern "system" fn(Handle, isize) -> i32, to: isize) -> i32;
        fn FindWindowW(class: *const u16, title: *const u16) -> Handle;
        fn FindWindowExW(parent: Handle, after: Handle, class: *const u16, title: *const u16) -> Handle;
        fn GetClassNameW(window: Handle, name: *mut u16, most: i32) -> i32;
        fn IsWindow(window: Handle) -> i32;
        fn IsWindowVisible(window: Handle) -> i32;
        fn IsIconic(window: Handle) -> i32;
        fn GetWindowLongPtrW(window: Handle, which: i32) -> isize;
        fn SetWindowLongPtrW(window: Handle, which: i32, to: isize) -> isize;
        fn GetLayeredWindowAttributes(window: Handle, key: *mut u32, alpha: *mut u8, flags: *mut u32) -> i32;
        fn GetAncestor(window: Handle, which: u32) -> Handle;
        fn SetParent(window: Handle, parent: Handle) -> Handle;
        fn SetWindowPos(
            window: Handle,
            after: Handle,
            x: i32,
            y: i32,
            wide: i32,
            high: i32,
            flags: u32,
        ) -> i32;
        fn MapWindowPoints(from: Handle, to: Handle, points: *mut IVec2, count: u32) -> i32;
        fn SendMessageTimeoutW(
            window: Handle,
            message: u32,
            first: usize,
            second: isize,
            flags: u32,
            most: u32,
            answer: *mut usize,
        ) -> isize;
    }

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmGetWindowAttribute(window: Handle, which: u32, to: *mut c_void, size: u32) -> i32;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHQueryUserNotificationState(state: *mut i32) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemPowerStatus(power: *mut Power) -> i32;
        fn CreateMutexW(security: *const c_void, own: i32, name: *const u16) -> Handle;
        fn WaitForSingleObject(what: Handle, most: u32) -> u32;
        fn GetCurrentProcess() -> Handle;
        fn TerminateProcess(process: Handle, code: u32) -> i32;
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    fn text(wide: &[u16]) -> String {
        String::from_utf16_lossy(wide.split(|&letter| letter == 0).next().unwrap_or_default())
    }

    // --- Screens ---

    #[derive(Clone, Debug, PartialEq)]
    struct Screen {
        name: String,
        whole: IRect,
        free: IRect,
        main: bool,
    }

    fn all_screens() -> Vec<Screen> {
        extern "system" fn each(monitor: Handle, _: Handle, _: *const Sides, to: isize) -> i32 {
            // SAFETY: `to` is the list below, which outlives the call.
            let list = unsafe { &mut *(to as *mut Vec<Screen>) };
            let mut about = About {
                size: size_of::<About>() as u32,
                whole: Sides::default(),
                free: Sides::default(),
                flags: 0,
                name: [0; 32],
            };
            // SAFETY: the size says how much may be written.
            if unsafe { GetMonitorInfoW(monitor, &mut about) } != 0 {
                list.push(Screen {
                    name: text(&about.name),
                    whole: about.whole.rect(),
                    free: about.free.rect(),
                    main: about.flags & 1 != 0,
                });
            }
            1
        }
        let mut list = Vec::new();
        // SAFETY: sizes are only true for a program that asks for real points, and
        // `each` gets the list while this call runs.
        unsafe {
            SetProcessDpiAwarenessContext(-4);
            EnumDisplayMonitors(ptr::null_mut(), ptr::null(), each, &raw mut list as isize);
        }
        list
    }

    /// The one that is wanted. While it isn't connected, the main one.
    fn screen(name: &str) -> Option<Screen> {
        let all = all_screens();
        let named = all.iter().find(|screen| screen.name == name);
        named.or(all.iter().find(|screen| screen.main)).or(all.first()).cloned()
    }

    /// Prints them as one line of JSON.
    pub fn screens() {
        let list = all_screens().into_iter().map(|Screen { name, whole, main, .. }| {
            json!({ "name": name, "wide": whole.width(), "high": whole.height(), "main": main })
        });
        println!("{}", json!(list.collect::<Vec<_>>()));
    }

    // --- The window ---

    /// Only one wallpaper runs at a time. One that starts itself again waits here
    /// for the end of the one before.
    pub fn only_one() -> bool {
        // SAFETY: the name ends with a zero. The handle is meant to stay open.
        let waited = unsafe {
            let turn = CreateMutexW(ptr::null(), 0, wide("Local\\TerrariumWallpaper").as_ptr());
            WaitForSingleObject(turn, 10_000)
        };
        const MINE: u32 = 0;
        const LEFT_BEHIND: u32 = 0x80;
        waited == MINE || waited == LEFT_BEHIND
    }

    /// Bevy never shows it. That way it draws when it is told to, and not when
    /// Windows asks for it.
    pub fn window(orders: &Orders) -> Window {
        let whole = screen(&orders.screen).map_or(IRect::new(0, 0, 1920, 1080), |screen| screen.whole);
        let size = whole.size().as_uvec2();
        Window {
            title: "Terrarium wallpaper".into(),
            resolution: WindowResolution::new(size.x, size.y).with_scale_factor_override(1.0),
            position: WindowPosition::At(whole.min),
            decorations: false,
            resizable: false,
            skip_taskbar: true,
            focused: false,
            visible: false,
            ..default()
        }
    }

    /// The window of the desktop that lies behind the icons.
    fn behind_icons() -> Option<Handle> {
        extern "system" fn each(window: Handle, to: isize) -> i32 {
            // SAFETY: `to` is `icons` below, which outlives the call.
            unsafe {
                if !FindWindowExW(window, ptr::null_mut(), wide("SHELLDLL_DefView").as_ptr(), ptr::null())
                    .is_null()
                {
                    *(to as *mut Handle) = window;
                    return 0;
                }
            }
            1
        }
        let (worker, mut icons, mut answer) = (wide("WorkerW"), ptr::null_mut::<c_void>(), 0);
        // SAFETY: all texts end with a zero, and the rest are windows or null.
        unsafe {
            let desktop = FindWindowW(wide("Progman").as_ptr(), ptr::null());
            if desktop.is_null() {
                return None;
            }
            // This is what makes Windows draw the icons and what is behind them in
            // windows of their own. It does so for its own change of pictures.
            SendMessageTimeoutW(desktop, 0x052C, 0xD, 1, 0, 1000, &mut answer);
            EnumWindows(each, &raw mut icons as isize);
            // Newer versions of Windows 11 keep both inside the desktop.
            let inside = icons == desktop;
            let (parent, mut after) =
                if inside { (desktop, ptr::null_mut()) } else { (ptr::null_mut(), icons) };
            loop {
                after = FindWindowExW(parent, after, worker.as_ptr(), ptr::null());
                if after.is_null() {
                    return Some(desktop);
                }
                if IsWindowVisible(after) != 0 {
                    return Some(after);
                }
            }
        }
    }

    const STYLE: i32 = -16;
    const MORE_STYLE: i32 = -20;
    const CHILD: isize = 0x4000_0000;
    const WITH_FRAME: isize = 0x80CF_0000_u32 as isize;
    const NEVER_ACTIVE: isize = 0x0800_0000;
    const IN_TASKBAR: isize = 0x0004_0000;
    const PARENT: u32 = 1;
    const NOT_ACTIVE: u32 = 0x10;
    const NEW_FRAME: u32 = 0x20;
    const SHOW: u32 = 0x40;

    /// Puts the window behind the icons, over the whole screen.
    fn put(window: Handle, whole: IRect, shown: bool) -> bool {
        let Some(behind) = behind_icons() else { return false };
        // SAFETY: both are windows, and this runs where the own one was made.
        unsafe {
            let style = GetWindowLongPtrW(window, STYLE);
            SetWindowLongPtrW(window, STYLE, style & !WITH_FRAME | CHILD);
            let more = GetWindowLongPtrW(window, MORE_STYLE);
            SetWindowLongPtrW(window, MORE_STYLE, more & !IN_TASKBAR | NEVER_ACTIVE);
            // It answers with the parent before, and there was none.
            SetParent(window, behind);
            if GetAncestor(window, PARENT) != behind {
                return false;
            }
            let mut corner = whole.min;
            MapWindowPoints(ptr::null_mut(), behind, &mut corner, 1);
            // Newer versions have the icons beside it, and they stay in front.
            let icons =
                FindWindowExW(behind, ptr::null_mut(), wide("SHELLDLL_DefView").as_ptr(), ptr::null());
            let size = whole.size();
            let how = NOT_ACTIVE | NEW_FRAME | if shown { SHOW } else { 0 };
            SetWindowPos(window, icons, corner.x, corner.y, size.x, size.y, how) != 0
        }
    }

    // --- Whether anybody can see it ---

    /// The windows in front of the desktop that nothing shines through.
    fn windows_in_front() -> Vec<IRect> {
        extern "system" fn each(window: Handle, to: isize) -> i32 {
            const CLOAKED: u32 = 14;
            const FRAME: u32 = 9;
            const SEE_THROUGH: isize = 0x20;
            const LAYERED: isize = 0x0008_0000;
            let (mut cloaked, mut frame, mut name) = (0_u32, Sides::default(), [0; 32]);
            // SAFETY: `to` is the list below, and each size says what may be written.
            unsafe {
                if IsWindowVisible(window) == 0 || IsIconic(window) != 0 {
                    return 1;
                }
                // On another desktop, or an app that Windows has put to sleep.
                DwmGetWindowAttribute(window, CLOAKED, (&raw mut cloaked).cast(), 4);
                let style = GetWindowLongPtrW(window, MORE_STYLE);
                if cloaked != 0 || style & SEE_THROUGH != 0 {
                    return 1;
                }
                let (mut alpha, mut flags) = (0, 0);
                let solid = style & LAYERED == 0
                    || GetLayeredWindowAttributes(window, ptr::null_mut(), &mut alpha, &mut flags) != 0
                        && flags & 1 == 0
                        && (flags & 2 == 0 || alpha == 255);
                GetClassNameW(window, name.as_mut_ptr(), 32);
                let desktop = ["Progman", "WorkerW"].contains(&text(&name).as_str());
                if solid && !desktop && DwmGetWindowAttribute(window, FRAME, (&raw mut frame).cast(), 16) == 0
                {
                    (*(to as *mut Vec<IRect>)).push(frame.rect());
                }
            }
            1
        }
        let mut list = Vec::new();
        // SAFETY: `each` gets the list while this call runs.
        unsafe { EnumWindows(each, &raw mut list as isize) };
        list
    }

    /// Why nothing has to be drawn, if so.
    fn why_rest(screen: &Screen, save_battery: bool) -> Option<&'static str> {
        let (mut state, mut power) = (0, Power::default());
        // SAFETY: both are places for what each call writes.
        unsafe {
            SHQueryUserNotificationState(&mut state);
            GetSystemPowerStatus(&mut power);
        }
        match state {
            1 => Some("locked"),
            2..=4 => Some("full screen"),
            _ if save_battery && power.cable == 0 => Some("battery"),
            _ => is_covered(screen.free, &windows_in_front()).then_some("covered"),
        }
    }

    // --- Following the orders ---

    /// So often it looks at its orders and at the other windows.
    const LOOKS: Duration = Duration::from_millis(500);

    /// So long it draws after it was put somewhere, also when nobody can see it.
    /// AMD's driver waits for more pictures then, and until they come, a thread
    /// of it uses a whole core.
    const WARMS_UP: Duration = Duration::from_secs(4);
    /// A new tank has so long to get ready, also when nobody can see it.
    const OPENS: Duration = Duration::from_secs(20);

    /// What the thread that looks around has found.
    #[derive(Clone, PartialEq)]
    struct Now {
        /// Nothing means that it is over.
        orders: Option<Orders>,
        whole: IRect,
        rests: Option<&'static str>,
    }

    #[derive(Resource)]
    struct News(Mutex<mpsc::Receiver<Now>>);

    /// The own window, for the thread that looks whether it is still there.
    #[derive(Resource, Clone, Default)]
    struct Own(Arc<AtomicIsize>);

    /// Whether the graphics card has everything, so that no half picture is shown.
    #[derive(Resource, Clone, Default)]
    struct Ready(Arc<AtomicBool>);

    #[derive(Resource)]
    struct Wallpaper {
        orders: Orders,
        whole: IRect,
        /// Put behind the icons, and shown there.
        put: bool,
        shown: bool,
        /// Whether nobody could see it.
        rests: bool,
        /// Until then it draws anyway, so that a new tank is ready when it is seen.
        ready: Option<Instant>,
    }

    pub struct WallpaperPlugin {
        pub file: PathBuf,
        pub orders: Orders,
    }

    impl Plugin for WallpaperPlugin {
        fn build(&self, app: &mut App) {
            let (own, ready) = (Own::default(), Ready::default());
            app.insert_resource(own.clone())
                .insert_resource(ready.clone())
                .insert_resource(Wallpaper {
                    orders: self.orders.clone(),
                    whole: IRect::default(),
                    put: false,
                    shown: false,
                    rests: false,
                    ready: None,
                })
                .insert_resource(News(Mutex::new(mpsc::channel().1)))
                .add_systems(PostStartup, begin(self.file.clone(), own))
                .add_systems(First, (follow, place).chain());
            app.sub_app_mut(RenderApp)
                .insert_resource(ready)
                .add_systems(Render, prepared.after(RenderSystems::Render));
        }
    }

    /// Follows the first orders, and starts the thread that looks around.
    fn begin(
        file: PathBuf,
        own: Own,
    ) -> impl FnMut(Commands, Res<EventLoopProxyWrapper>, Res<Wallpaper>, ResMut<Graphics>, ResMut<Pace>)
    {
        move |mut commands, proxy, wallpaper, mut graphics, mut pace| {
            draw_as(&wallpaper.orders, &mut graphics, &mut pace);
            let (to, news) = mpsc::channel();
            commands.insert_resource(News(Mutex::new(news)));
            let (file, own, orders) = (file.clone(), own.clone(), wallpaper.orders.clone());
            let proxy = (**proxy).clone();
            let own_file = file.clone();
            tray::show(move || {
                let _ = fs::remove_file(&own_file);
            });
            thread::spawn(move || {
                look_around(&file, &own, orders, |now| {
                    let _ = to.send(now);
                    let _ = proxy.send_event(WinitUserEvent::WakeUp);
                });
            });
        }
    }

    fn look_around(file: &Path, own: &Own, mut orders: Orders, tell: impl Fn(Now)) {
        let state = file.with_extension("state");
        let program = std::env::current_exe().unwrap_or_default();
        let program = program.file_name().unwrap_or_default().to_string_lossy();
        let mut told = None;
        loop {
            let there = Orders::read(file);
            if let Ok(Some(new)) = &there {
                orders = new.clone();
            }
            if matches!(there, Ok(None)) {
                let _ = fs::remove_file(&state);
                tell(Now { orders: None, whole: IRect::default(), rests: None });
                return;
            }
            if let Some(screen) = screen(&orders.screen) {
                let rests = why_rest(&screen, orders.save_battery);
                let now = Now { orders: Some(orders.clone()), whole: screen.whole, rests };
                if told.as_ref() != Some(&now) {
                    let text =
                        json!({ "process": process::id(), "program": program, "rests": rests }).to_string();
                    let _ = fs::write(&state, text);
                    tell(now.clone());
                    told = Some(now);
                }
            }
            thread::sleep(LOOKS);
            let window = own.0.load(Ordering::Relaxed) as Handle;
            // SAFETY: it may ask about any window, also one that is gone.
            if !window.is_null() && unsafe { IsWindow(window) } == 0 {
                begin_again();
            }
        }
    }

    /// When the desktop of Windows starts anew, it takes all windows in it along.
    fn begin_again() -> ! {
        thread::sleep(Duration::from_secs(3));
        if let Ok(program) = std::env::current_exe() {
            let _ = process::Command::new(program).args(std::env::args_os().skip(1)).spawn();
        }
        end(0);
    }

    /// Ends the program at once. Bevy would wait forever for the end of a window
    /// that belongs to the desktop, and the driver of the card sometimes takes ten
    /// seconds to tidy up. Windows takes the window away with the program.
    fn end(code: i32) -> ! {
        tray::hide();
        // SAFETY: it only ends this program itself.
        unsafe { TerminateProcess(GetCurrentProcess(), code as u32) };
        process::exit(code);
    }

    fn draw_as(orders: &Orders, graphics: &mut ResMut<Graphics>, pace: &mut Pace) {
        // Only what is new, because every change of it is passed on.
        let mut new = Graphics::clone(graphics);
        if let Some(words) = &orders.graphics
            && let Err(problem) = new.choose(words)
        {
            eprintln!("{problem}");
        }
        graphics.set_if_neq(new);
        if let Some(fps) = &orders.fps
            && let Err(problem) = pace.choose(fps)
        {
            eprintln!("{problem}");
        }
    }

    fn follow(
        news: Res<News>,
        mut wallpaper: ResMut<Wallpaper>,
        mut pace: ResMut<Pace>,
        mut file: ResMut<SceneFile>,
        mut graphics: ResMut<Graphics>,
    ) {
        let Ok(news) = news.0.lock() else { return };
        for now in news.try_iter() {
            let Some(orders) = now.orders else {
                end(0);
            };
            if orders.scene != wallpaper.orders.scene {
                file.open(orders.scene.clone());
                wallpaper.ready = Some(Instant::now() + OPENS);
            }
            if orders != wallpaper.orders {
                draw_as(&orders, &mut graphics, &mut pace);
                wallpaper.orders = orders;
            }
            if now.whole != wallpaper.whole {
                wallpaper.whole = now.whole;
                wallpaper.put = false;
            }
            wallpaper.rests = now.rests.is_some();
        }
        let ready = wallpaper.ready.is_none_or(|ready| ready < Instant::now());
        pace.rest(wallpaper.rests && wallpaper.shown && ready);
    }

    fn prepared(ready: Res<Ready>, shaders: Res<PipelineCache>, mut drawn: Local<u32>) {
        *drawn += 1;
        if *drawn > 10 && shaders.waiting_pipelines().next().is_none() || *drawn > 600 {
            ready.0.store(true, Ordering::Relaxed);
        }
    }

    /// Has to run on the thread the window belongs to, or both wait forever.
    fn place(
        _here: NonSendMarker,
        mut wallpaper: ResMut<Wallpaper>,
        window: Query<&RawHandleWrapper, With<PrimaryWindow>>,
        coming: Query<(), With<Part>>,
        (own, ready): (Res<Own>, Res<Ready>),
        mut pace: ResMut<Pace>,
        mut tries: Local<u32>,
    ) {
        let Ok(window) = window.single() else { return };
        let wgpu::rwh::RawWindowHandle::Win32(window) = window.get_window_handle() else { return };
        let window = window.hwnd.get() as Handle;
        if wallpaper.whole.is_empty() {
            return;
        }
        let show = !wallpaper.shown && ready.0.load(Ordering::Relaxed) && coming.is_empty();
        if !wallpaper.put || show {
            wallpaper.put = put(window, wallpaper.whole, show || wallpaper.shown);
            wallpaper.shown |= show && wallpaper.put;
            // It may have been about to rest for another reason, and for longer.
            let warm = Instant::now() + WARMS_UP;
            wallpaper.ready = Some(wallpaper.ready.map_or(warm, |ready| ready.max(warm)));
            pace.wake();
            if wallpaper.put {
                own.0.store(window as isize, Ordering::Relaxed);
            } else {
                *tries += 1;
                if *tries > 600 {
                    eprintln!(
                        "@problem The desktop of Windows can't be found, so there is no place for the wallpaper."
                    );
                    end(1);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_are_read_line_by_line() {
        let orders = Orders::from(
            "home C:\\My tanks\nopen some where/tank.json\nscreen \\\\.\\DISPLAY2\ngraphics preset light\nfps 30\nnew thing\n",
        );
        assert_eq!(orders.home, Some(PathBuf::from("C:\\My tanks")));
        assert_eq!(orders.scene, PathBuf::from("some where/tank.json"));
        assert_eq!((orders.screen.as_str(), orders.save_battery), ("\\\\.\\DISPLAY2", false));
        assert_eq!(orders.graphics.as_deref(), Some("preset light"));
        assert_eq!(orders.fps.as_deref(), Some("30"));
        assert!(Orders::from("battery rest").save_battery);
    }

    #[test]
    fn it_ends_when_its_file_is_gone() {
        let file = std::env::temp_dir().join(format!("terrarium-orders-{}", std::process::id()));
        fs::write(&file, "open a.json").unwrap();
        assert_eq!(Orders::read(&file).unwrap().unwrap().scene, PathBuf::from("a.json"));
        fs::remove_file(&file).unwrap();
        assert!(Orders::read(&file).unwrap().is_none());
    }

    #[test]
    fn it_only_rests_behind_windows_that_hide_all_of_it() {
        let screen = IRect::new(-1920, 0, 0, 1040);
        assert!(!is_covered(screen, &[]));
        // A window over the whole screen reaches a little further than it.
        assert!(is_covered(screen, &[IRect::new(-1928, -8, 8, 1048)]));
        let (left, right) = (IRect::new(-1920, 0, -960, 1040), IRect::new(-960, 0, 0, 1040));
        assert!(!is_covered(screen, &[left]));
        assert!(is_covered(screen, &[left, right]));
        // The same size on another screen.
        assert!(!is_covered(screen, &[IRect::new(0, 0, 1920, 1040)]));
        assert!(!is_covered(screen, &[IRect::new(-1920, 0, 0, 900)]));
    }
}
