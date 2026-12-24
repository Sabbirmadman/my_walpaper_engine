//! How often a new picture is made. Someone who turns the view gets a smooth
//! one, a tank that lives on its own needs fewer, and one in which nothing
//! moves needs none. This saves more than any faster drawing.

use std::time::{Duration, Instant};

use bevy::{
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    prelude::*,
    window::WindowOccluded,
    winit::{UpdateMode, WinitSettings},
};

use crate::{library::Part, tide::Tide};

/// Never more pictures a second than this. 24 is what films have.
const MOST: f32 = 24.0;
/// Pictures a second while someone turns the view, and while they only look.
const TOUCHED: f32 = 60.0;
const ALIVE: f32 = 30.0;
/// Seconds between two looks at whether anything has changed.
const ASLEEP: f32 = 1.0;
/// For so long, the smoothing over time goes on making a still picture better.
const SETTLES: f32 = 3.0;

#[derive(Resource)]
pub struct Pace {
    /// How long ago someone last moved the view, and anything last changed.
    touched: f32,
    changed: f32,
    covered: bool,
}

impl Default for Pace {
    fn default() -> Self {
        Self { touched: 100.0, changed: 0.0, covered: false }
    }
}

impl Pace {
    /// Someone is moving the view.
    pub fn touch(&mut self) {
        (self.touched, self.changed) = (0.0, 0.0);
    }

    /// Something else is new, such as another scene.
    pub fn wake(&mut self) {
        self.changed = 0.0;
    }

    /// The time from one picture to the next.
    pub fn wait(&self) -> Duration {
        Duration::from_secs_f32(if self.covered || self.changed > SETTLES {
            ASLEEP
        } else if self.touched < 1.0 {
            1.0 / TOUCHED.min(MOST)
        } else {
            1.0 / ALIVE.min(MOST)
        })
    }

    /// The shortest time between two pictures, whatever happens.
    pub fn least() -> Duration {
        Duration::from_secs_f32(1.0 / MOST)
    }
}

pub struct PacePlugin;

impl Plugin for PacePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Pace>().add_systems(Last, (look, set).chain());
    }
}

/// Finds out whether the next picture would differ from this one.
fn look(
    mut pace: ResMut<Pace>,
    (time, inside): (Res<Time<Real>>, Res<Time<Virtual>>),
    moved: Query<(), Or<(Changed<GlobalTransform>, Changed<Mesh3d>)>>,
    coming: Query<(), With<Part>>,
    mut pictures: MessageReader<AssetEvent<Image>>,
    tide: Option<Res<Tide>>,
    motion: Option<Res<AccumulatedMouseMotion>>,
    scroll: Option<Res<AccumulatedMouseScroll>>,
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    mut occluded: MessageReader<WindowOccluded>,
) {
    let seconds = time.delta_secs();
    pace.touched += seconds;
    pace.changed += seconds;
    if let Some(message) = occluded.read().last() {
        pace.covered = message.occluded;
    }
    let held = buttons.is_some_and(|buttons| buttons.get_pressed().next().is_some());
    if held && motion.is_some_and(|motion| motion.delta != Vec2::ZERO)
        || scroll.is_some_and(|scroll| scroll.delta != Vec2::ZERO)
    {
        pace.touch();
    }
    // Water and fog never rest, unless everything was told to stand still. Then
    // animations write the same pose again and again, which is no move.
    let alive = !inside.is_paused() && (tide.is_some() || !moved.is_empty());
    if alive || !coming.is_empty() || pictures.read().count() > 0 {
        pace.wake();
    }
}

/// Tells the window. The live view asks for itself.
fn set(pace: Res<Pace>, settings: Option<ResMut<WinitSettings>>, mut last: Local<Option<Instant>>) {
    let Some(mut settings) = settings else { return };
    // Every move of the mouse over the window asks for a picture.
    if let Some(last) = *last {
        std::thread::sleep(Pace::least().saturating_sub(last.elapsed()));
    }
    *last = Some(Instant::now());
    let mode = UpdateMode::Reactive {
        wait: pace.wait(),
        // Otherwise every move of the mouse anywhere would make a picture.
        react_to_device_events: false,
        react_to_user_events: true,
        react_to_window_events: true,
    };
    settings.focused_mode = mode;
    settings.unfocused_mode = mode;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_still_tank_rests_and_a_touched_one_is_smooth() {
        let mut pace = Pace { touched: 100.0, changed: 100.0, covered: false };
        assert_eq!(pace.wait().as_secs_f32(), ASLEEP);
        pace.wake();
        assert_eq!(pace.wait(), Duration::from_secs_f32(1.0 / ALIVE.min(MOST)));
        pace.touch();
        assert_eq!(pace.wait(), Duration::from_secs_f32(1.0 / TOUCHED.min(MOST)));
        pace.covered = true;
        assert_eq!(pace.wait().as_secs_f32(), ASLEEP);
    }
}
