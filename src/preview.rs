//! Sends the picture to tools/live.mjs instead of opening a window.
//!
//! Each frame goes to standard output as a length (4 bytes, little endian)
//! and a JPEG. Input comes back on standard input, one command per line:
//! `click X Y` with a position from 0 to 1, or `key NAME`.

use std::{
    io::{self, BufRead, Write},
    sync::mpsc::{self, TryRecvError},
    time::Instant,
};

use jpeg_encoder::{ColorType, Encoder};
use terrarium::tank::Tank;

use crate::{TICK, gpu, gpu::Gpu};

const WIDTH: u16 = 1280;
const HEIGHT: u16 = 720;

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let gpu = pollster::block_on(Gpu::for_image(WIDTH.into(), HEIGHT.into()))?;
    let (sender, commands) = mpsc::channel();
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                break;
            }
        }
    });

    let mut tank = Tank::new();
    let mut output = io::stdout().lock();
    let mut jpeg = Vec::new();
    let mut time = 0.0;
    let mut next = Instant::now();
    loop {
        loop {
            match commands.try_recv() {
                Ok(line) => command(&mut tank, &line),
                Err(TryRecvError::Empty) => break,
                // The live view has closed.
                Err(TryRecvError::Disconnected) => return Ok(()),
            }
        }
        tank.step(TICK.as_secs_f32());
        time += TICK.as_secs_f32();

        let rgb = gpu.picture(&tank, time)?;
        jpeg.clear();
        Encoder::new(&mut jpeg, 85).encode(&rgb, WIDTH, HEIGHT, ColorType::Rgb)?;
        output.write_all(&(jpeg.len() as u32).to_le_bytes())?;
        output.write_all(&jpeg)?;
        output.flush()?;

        next = (next + TICK).max(Instant::now());
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
}

fn command(tank: &mut Tank, line: &str) {
    let mut words = line.split_whitespace();
    match (words.next(), words.next(), words.next()) {
        (Some("click"), Some(x), Some(y)) => {
            if let (Ok(x), Ok(y)) = (x.parse(), y.parse()) {
                let at = gpu::window_to_scene(x, y, WIDTH.into(), HEIGHT.into());
                crate::click(tank, at);
            }
        }
        (Some("key"), Some("l"), _) => tank.lamp_on = !tank.lamp_on,
        _ => {}
    }
}
