//! How often a new picture is made. A tank in which something moves gets as many
//! as people chose, and one in which nothing does needs none. This saves more
//! than any faster drawing.

use std::{
    ops::RangeInclusive,
    time::{Duration, Instant},
};

use bevy::{
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    prelude::*,
    window::WindowOccluded,
    winit::{UpdateMode, WinitSettings},
};

use crate::{library::Part, tide::Tide};

/// So many pictures a second, unless people choose otherwise. 24 is what films have.
const USUAL: u32 = 24;
/// What they can choose from.
const CHOICE: RangeInclusive<u32> = 5..=120;
/// Seconds between two looks at whether anything has changed.
const ASLEEP: f32 = 1.0;
/// Whoever lets it rest also wakes it, so this only has to be long.
const RESTS: Duration = Duration::from_secs(3600);
/// For so long, the smoothing over time goes on making a still picture better.
const SETTLES: f32 = 3.0;

#[derive(Resource)]
pub struct Pace {
    /// The most pictures a second.
    most: u32,
    /// How long ago anything last changed.
    changed: f32,
    covered: bool,
    /// Someone walks around in the tank.
    playing: bool,
    /// Whether it draws nothing until this ends.
    rests: bool,
}

/// The least pictures a second while someone does, or it would feel heavy.
const PLAYING: u32 = 60;

impl Default for Pace {
    fn default() -> Self {
        Self { most: USUAL, changed: 0.0, covered: false, playing: false, rests: false }
    }
}

impl Pace {
    /// With as many pictures a second as this says, such as `30`.
    pub fn choose(&mut self, most: &str) -> Result<(), String> {
        self.most = most.trim().parse().ok().filter(|most| CHOICE.contains(most)).ok_or_else(|| {
            let (from, to) = CHOICE.into_inner();
            format!("The pictures a second have to be a whole number from {from} to {to}, not \"{most}\".")
        })?;
        self.wake();
        Ok(())
    }

    /// Something is new, such as another scene, or someone moves the view.
    pub fn wake(&mut self) {
        self.changed = 0.0;
    }

    /// While someone walks around in it, there are enough pictures for that,
    /// whatever was chosen for watching.
    pub fn play(&mut self, playing: bool) {
        self.playing = playing;
    }

    fn most(&self) -> f32 {
        if self.playing { self.most.max(PLAYING) as f32 } else { self.most as f32 }
    }

    /// Stands still while nobody can see it, and goes on where it was.
    pub fn rest(&mut self, rests: bool) {
        if self.rests && !rests {
            self.wake();
        }
        self.rests = rests;
    }

    /// The time from one picture to the next.
    pub fn wait(&self) -> Duration {
        if self.rests {
            return RESTS;
        }
        Duration::from_secs_f32(if self.covered || self.changed > SETTLES {
            ASLEEP
        } else {
            1.0 / self.most()
        })
    }

    /// The shortest time between two pictures, whatever happens.
    pub fn least(&self) -> Duration {
        Duration::from_secs_f32(1.0 / self.most())
    }
}

pub struct PacePlugin;

impl Plugin for PacePlugin {
    fn build(&self, app: &mut App) {
        let mut pace = Pace::default();
        if let Ok(most) = std::env::var("TERRARIUM_FPS")
            && let Err(problem) = pace.choose(&most)
        {
            eprintln!("{problem}");
        }
        app.insert_resource(pace).add_systems(Last, (look, set).chain());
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
    pace.changed += seconds;
    if let Some(message) = occluded.read().last() {
        pace.covered = message.occluded;
    }
    let held = buttons.is_some_and(|buttons| buttons.get_pressed().next().is_some());
    if held && motion.is_some_and(|motion| motion.delta != Vec2::ZERO)
        || scroll.is_some_and(|scroll| scroll.delta != Vec2::ZERO)
    {
        pace.wake();
    }
    // Water and fog never rest, unless everything was told to stand still. Then
    // animations write the same pose again and again, which is no move.
    let alive = !inside.is_paused() && (tide.is_some() || !moved.is_empty());
    if alive || !coming.is_empty() || pictures.read().count() > 0 {
        pace.wake();
    }
}

/// Tells the window. The live view asks for itself.
fn set(
    mut pace: ResMut<Pace>,
    settings: Option<ResMut<WinitSettings>>,
    windows: Query<(), With<Window>>,
    mut last: Local<Option<Instant>>,
) {
    let Some(mut settings) = settings else { return };
    // The live view opens its window only for walking around.
    if windows.is_empty() {
        pace.covered = false;
        (settings.focused_mode, settings.unfocused_mode) = (UpdateMode::Continuous, UpdateMode::Continuous);
        *last = None;
        return;
    }
    // Every move of the mouse over the window asks for a picture.
    if let Some(last) = *last {
        std::thread::sleep(pace.least().saturating_sub(last.elapsed()));
    }
    *last = Some(Instant::now());
    let mode = if pace.playing {
        // The wait above is enough. A second clock beside it misses turns.
        UpdateMode::Continuous
    } else {
        UpdateMode::Reactive {
            wait: pace.wait(),
            // Otherwise every move of the mouse anywhere would make a picture.
            react_to_device_events: false,
            react_to_user_events: true,
            react_to_window_events: true,
        }
    };
    settings.focused_mode = mode;
    settings.unfocused_mode = mode;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_still_tank_rests_and_a_living_one_gets_what_was_chosen() {
        let mut pace = Pace { changed: 100.0, ..default() };
        assert_eq!(pace.wait().as_secs_f32(), ASLEEP);
        pace.wake();
        assert_eq!(pace.wait(), Duration::from_secs_f32(1.0 / USUAL as f32));
        for most in [15, 60, 120] {
            pace.choose(&most.to_string()).unwrap();
            assert_eq!(pace.wait(), Duration::from_secs_f32(1.0 / most as f32));
            assert_eq!(pace.least(), pace.wait());
        }
        pace.covered = true;
        assert_eq!(pace.wait().as_secs_f32(), ASLEEP);
        pace.covered = false;
        pace.changed = 100.0;
        pace.rest(true);
        assert_eq!(pace.wait(), RESTS);
        pace.rest(false);
        assert_eq!(pace.wait(), pace.least());
    }

    #[test]
    fn the_window_is_told_too() {
        let mut app = App::new();
        app.init_resource::<Pace>().init_resource::<WinitSettings>().add_systems(Update, set);
        let asks = |app: &App| {
            let settings = app.world().resource::<WinitSettings>();
            [settings.focused_mode, settings.unfocused_mode]
        };
        // Then the live view waits by itself, or its commands would wait too.
        app.update();
        assert_eq!(asks(&app), [UpdateMode::Continuous; 2]);
        app.world_mut().spawn(Window::default());
        for most in ["15", "60"] {
            app.world_mut().resource_mut::<Pace>().choose(most).unwrap();
            app.update();
            let expected = Duration::from_secs_f32(1.0 / most.parse::<f32>().unwrap());
            for mode in asks(&app) {
                assert!(matches!(mode, UpdateMode::Reactive { wait, .. } if wait == expected), "{mode:?}");
            }
        }
        app.world_mut().resource_mut::<Pace>().play(true);
        app.update();
        assert_eq!(asks(&app), [UpdateMode::Continuous; 2]);
    }

    #[test]
    fn a_wrong_number_changes_nothing() {
        let mut pace = Pace::default();
        pace.choose("30").unwrap();
        for wrong in ["", "4", "121", "29.5", "-30", "many"] {
            assert!(pace.choose(wrong).unwrap_err().contains("from 5 to 120"), "{wrong}");
            assert_eq!(pace.most, 30);
        }
    }
}
