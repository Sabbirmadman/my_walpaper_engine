// Don't open a console window next to the finished app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod gpu;
mod preview;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use gpu::Gpu;
use terrarium::tank::{Tank, Vec2};
use winit::{
    application::ApplicationHandler,
    dpi::{PhysicalPosition, PhysicalSize},
    event::{ElementState, MouseButton, StartCause, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Fullscreen, Window, WindowId},
};

/// 30 frames a second.
const TICK: Duration = Duration::from_nanos(1_000_000_000 / 30);
/// Start the clock again now and then, before it is too big to be precise.
const CLOCK_RESTART: f32 = 3600.0;

/// Clicking the lamp switches it. Clicking the water feeds the fish.
fn click(tank: &mut Tank, at: Vec2) {
    if Tank::is_over_lamp(at) {
        tank.lamp_on = !tank.lamp_on;
    } else if Tank::is_over_water(at) {
        tank.feed(at.x);
    }
}

struct App {
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    tank: Tank,
    time: f32,
    mouse: PhysicalPosition<f64>,
    minimised: bool,
    next_tick: Instant,
}

impl App {
    fn key(&mut self, key: KeyCode) {
        let Some(window) = &self.window else { return };
        match key {
            KeyCode::KeyL => self.tank.lamp_on = !self.tank.lamp_on,
            KeyCode::F11 => window.set_fullscreen(match window.fullscreen() {
                Some(_) => None,
                None => Some(Fullscreen::Borderless(None)),
            }),
            KeyCode::Escape => window.set_fullscreen(None),
            _ => {}
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let screen = event_loop.primary_monitor().map_or(0, |monitor| monitor.size().width);
        let width = if screen >= 1600 { 1440 } else { 960 };
        let attributes = Window::default_attributes()
            .with_title("Terrarium   |   Click the water to feed   Click the lamp or press L for light   F11 full screen")
            .with_inner_size(PhysicalSize::new(width, width * 9 / 16));
        let window = Arc::new(event_loop.create_window(attributes).expect("could not open a window"));
        let gpu = pollster::block_on(Gpu::for_window(window.clone())).expect("could not start graphics");
        self.window = Some(window);
        self.gpu = Some(gpu);
    }

    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        if self.minimised || !matches!(cause, StartCause::ResumeTimeReached { .. }) {
            return;
        }
        self.tank.step(TICK.as_secs_f32());
        self.time = (self.time + TICK.as_secs_f32()) % CLOCK_RESTART;
        if let Some(window) = &self.window {
            window.request_redraw();
        }
        // After a hiccup, carry on from now instead of rushing to catch up.
        self.next_tick = (self.next_tick + TICK).max(Instant::now());
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        event_loop.set_control_flow(if self.minimised {
            ControlFlow::Wait
        } else {
            ControlFlow::WaitUntil(self.next_tick)
        });
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                self.minimised = size.width == 0 || size.height == 0;
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(size);
                }
            }
            WindowEvent::CursorMoved { position, .. } => self.mouse = position,
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                let Some(window) = &self.window else { return };
                let size = window.inner_size();
                let (width, height) = (size.width as f32, size.height as f32);
                let (x, y) = (self.mouse.x as f32 / width, self.mouse.y as f32 / height);
                click(&mut self.tank, gpu::window_to_scene(x, y, width, height));
            }
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() && !event.repeat => {
                if let PhysicalKey::Code(key) = event.physical_key {
                    self.key(key);
                }
            }
            WindowEvent::RedrawRequested => {
                if let Some(gpu) = &self.gpu {
                    gpu.show(&self.tank, self.time);
                }
            }
            _ => {}
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().any(|argument| argument == "--preview") {
        return preview::run();
    }
    let mut app = App {
        window: None,
        gpu: None,
        tank: Tank::new(),
        time: 0.0,
        mouse: PhysicalPosition::new(0.0, 0.0),
        minimised: false,
        next_tick: Instant::now(),
    };
    Ok(EventLoop::new()?.run_app(&mut app)?)
}
