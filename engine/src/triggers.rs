//! What happens to a body, and what follows from it. Physics alone says how it
//! is (states) and what has just happened (events): contacts, speed, weight and
//! the level of the water, never a clock. Everything that reacts listens here:
//! clips, going limp, and later sounds. Other parts of the engine send their
//! own events the same way: they `add` a name when the engine starts, and
//! `tell` an animal's senses when it happens. Nothing here changes for that.
//!
//! Every state has two thresholds, one to begin and one to end, so that it
//! doesn't flicker. How hard something is counts for the size of the body: 1 is
//! what it is to fall as far as it is long, for an ant and for a T. rex.

use std::sync::RwLock;

use bevy::prelude::*;
use serde::{
    Deserialize, Deserializer,
    de::{Error, IntoDeserializer, value},
};

/// How a body is. Several can be true at once.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum State {
    #[serde(rename = "standing")]
    Standing,
    #[serde(rename = "in the air")]
    InAir,
    /// Faster than it could have leapt down, and without having leapt.
    #[serde(rename = "falling")]
    Falling,
    #[serde(rename = "in water")]
    InWater,
    #[serde(rename = "under water")]
    UnderWater,
    #[serde(rename = "out of water")]
    OutOfWater,
    #[serde(rename = "on its side")]
    OnSide,
    #[serde(rename = "at rest")]
    AtRest,
    #[serde(rename = "carried")]
    Carried,
    /// On its feet and getting somewhere.
    #[serde(rename = "going")]
    Going,
    /// Turning on the spot, seen from the animal.
    #[serde(rename = "turning left")]
    TurningLeft,
    #[serde(rename = "turning right")]
    TurningRight,
}

/// What has just happened to it.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Event {
    #[serde(rename = "touched")]
    Touched,
    #[serde(rename = "hit")]
    Hit,
    #[serde(rename = "landed")]
    Landed,
    #[serde(rename = "went into water")]
    IntoWater,
    #[serde(rename = "came out of water")]
    FromWater,
    #[serde(rename = "knocked over")]
    KnockedOver,
    #[serde(rename = "stuck")]
    Stuck,
    #[serde(rename = "came to rest")]
    CameToRest,
    #[serde(rename = "set off")]
    SetOff,
}

const ALL: [Event; 9] = [
    Event::Touched,
    Event::Hit,
    Event::Landed,
    Event::IntoWater,
    Event::FromWater,
    Event::KnockedOver,
    Event::Stuck,
    Event::CameToRest,
    Event::SetOff,
];
const EVENTS: usize = ALL.len();

/// What an animal's mind sends: something frightened it, or it is so hungry that
/// it can't sleep.
pub const STARTLED: &str = "startled";
pub const HUNGRY: &str = "hungry";

/// Names that needs and senses will send, once they are there.
const RESERVED: [&str; 6] = [
    "reached food",
    "reached water",
    "reached nest",
    "prey in reach",
    "attacked",
    // As hard as the weight that comes down.
    "step",
];

/// The names of events that other parts of the engine send.
static ADDED: RwLock<Vec<&'static str>> = RwLock::new(Vec::new());

/// Lets scenes react to an event that isn't found by physics. This has to come
/// before a scene is read, so at the start of the engine.
#[cfg_attr(not(test), allow(dead_code, reason = "needs and senses will send the first ones"))]
pub fn add(name: &'static str) {
    let mut added = ADDED.write().unwrap_or_else(|broken| broken.into_inner());
    if !added.contains(&name) {
        added.push(name);
    }
}

/// The same name as it was added, if it was.
fn added(name: &str) -> Option<&'static str> {
    if let Some(sent) = [STARTLED, HUNGRY].into_iter().find(|sent| *sent == name) {
        return Some(sent);
    }
    let added = ADDED.read().unwrap_or_else(|broken| broken.into_inner());
    added.iter().copied().find(|one| *one == name)
}

/// What physics knows about a body after a step.
#[derive(Clone, Copy, Debug)]
pub struct Facts {
    pub speed: Vec3,
    /// Something holds it up from below, or it holds on to something.
    pub touches: bool,
    /// How far it is above the ground.
    pub gap: f32,
    /// How much of it is under water, from 0 to 1.
    pub depth: f32,
    /// How upright it is: 1 on its feet, 0 on its side, -1 on its back.
    pub up: f32,
    pub carried: bool,
    /// Whether going down fast would be a fall, and not what it wants.
    pub falls: bool,
    /// How fast it turns, in radians a second. To its left is more than 0.
    pub turns: f32,
    /// The change of speed that another body gave it, if one touches it.
    pub push: Option<f32>,
}

/// What a body feels, kept from step to step.
#[derive(Clone, Debug)]
pub struct Senses {
    states: u16,
    /// How hard each event was, or less than 0 if it didn't happen.
    events: [f32; EVENTS],
    /// What other parts have told it, how hard that was, and whether that
    /// counts for this picture or only for the next.
    told: Vec<(&'static str, f32, bool)>,
    /// Its speed before this step.
    was: Vec3,
    /// How fast it has been lately, so that a turn at the end of a swing isn't
    /// taken for rest.
    lately: f32,
    pushed: bool,
    /// Whether it has felt anything yet. What it finds first is no event.
    begun: bool,
}

impl Default for Senses {
    fn default() -> Self {
        Self {
            states: 0,
            events: [-1.0; EVENTS],
            told: Vec::new(),
            was: Vec3::ZERO,
            lately: 0.0,
            pushed: false,
            begun: false,
        }
    }
}

/// From this on a push is a hit, and less is only a touch.
const HIT: f32 = 0.3;

impl Senses {
    pub fn is(&self, state: State) -> bool {
        self.states & 1 << state as u16 != 0
    }

    /// How hard it was, if it has happened since the last picture.
    pub fn has(&self, event: Event) -> Option<f32> {
        Some(self.events[event as usize]).filter(|hard| *hard >= 0.0)
    }

    /// All that has happened since the last picture, and how hard it was.
    pub fn events(&self) -> impl Iterator<Item = (Event, f32)> {
        ALL.into_iter().filter_map(|event| Some((event, self.has(event)?)))
    }

    /// Before the steps of a new picture.
    pub fn forget(&mut self) {
        self.events = [-1.0; EVENTS];
        // Whenever it is told something, that counts for exactly one picture.
        self.told.retain(|(.., now)| !now);
        for (.., now) in &mut self.told {
            *now = true;
        }
    }

    /// Something that another part of the engine has found, by a name that it
    /// has added.
    #[cfg_attr(not(test), allow(dead_code, reason = "needs and senses will send the first ones"))]
    pub fn tell(&mut self, name: &'static str, hard: f32) {
        self.told.push((name, hard, false));
    }

    /// For what only the animal itself can know, such as being stuck.
    pub fn note(&mut self, event: Event, hard: f32) {
        let before = &mut self.events[event as usize];
        *before = before.max(hard);
    }

    /// How fast it was before the last step.
    pub fn speed_before(&self) -> Vec3 {
        self.was
    }

    /// It has got up by itself, so what threw it is over.
    pub fn stands_up(&mut self) {
        *self = Self::default();
    }

    fn set(&mut self, state: State, is: bool) -> bool {
        let before = self.is(state);
        let bit = 1 << state as u16;
        self.states = if is { self.states | bit } else { self.states & !bit };
        self.begun && before != is
    }

    /// Between two thresholds it stays as it was.
    fn between(&mut self, state: State, value: f32, begins: f32, ends: f32) -> bool {
        let is = if self.is(state) { value > ends } else { value > begins };
        self.set(state, is)
    }

    /// After a step of physics. `long` is how long it is.
    pub fn feel(&mut self, facts: Facts, long: f32, gravity: f32, seconds: f32) {
        let unit = (2.0 * gravity * long).sqrt().max(1e-4);
        let was = std::mem::replace(&mut self.was, facts.speed);

        let wet = self.between(State::InWater, facts.depth, 0.35, 0.12);
        self.between(State::UnderWater, facts.depth, 0.97, 0.85);
        let swims = self.is(State::InWater);
        self.set(State::OutOfWater, !swims);
        if wet {
            let hard = was.length() / unit;
            self.note(if swims { Event::IntoWater } else { Event::FromWater }, hard);
        }

        self.set(State::Carried, facts.carried);
        let free = !facts.touches && !swims && !facts.carried;
        let flew = self.is(State::InAir);
        let flies = free && (flew || facts.gap > long * 0.1);
        if self.set(State::InAir, flies) && flew && facts.touches {
            // Coming off the ground for a moment on the way isn't worth telling.
            let hard = -was.y / unit;
            if hard > 0.05 {
                self.note(Event::Landed, hard);
            }
        }

        let down = if flies && facts.falls { -facts.speed.y / unit } else { 0.0 };
        self.between(State::Falling, down, 1.1, 0.5);

        let tipped = self.between(State::OnSide, 1.0 - facts.up, 0.65, 0.35);
        if tipped && self.is(State::OnSide) {
            self.note(Event::KnockedOver, was.length() / unit);
        }
        let stands = facts.touches && !swims && !facts.carried && !self.is(State::OnSide);
        self.set(State::Standing, stands);
        // Lengths a second, since a large one takes longer for the same step.
        let goes = if stands { facts.speed.with_y(0.0).length() / long } else { 0.0 };
        self.between(State::Going, goes, 0.06, 0.03);
        let turns = if stands && !self.is(State::Going) { facts.turns } else { 0.0 };
        self.between(State::TurningLeft, turns, 0.15, 0.05);
        self.between(State::TurningRight, -turns, 0.15, 0.05);

        match facts.push.map(|push| push / unit) {
            Some(hard) if hard > HIT => self.note(Event::Hit, hard),
            Some(hard) if !self.pushed && self.begun => self.note(Event::Touched, hard),
            _ => {}
        }
        self.pushed = facts.push.is_some();

        // Fast things count at once, slow ones only when they stay slow.
        let fast = facts.speed.length() / unit;
        self.lately = fast.max(self.lately * (-5.0 * seconds).exp());
        let rests = if self.is(State::AtRest) { self.lately < 0.04 } else { self.lately < 0.012 };
        if self.set(State::AtRest, rests && !flies) {
            let event = if self.is(State::AtRest) { Event::CameToRest } else { Event::SetOff };
            self.note(event, fast);
        }
        self.begun = true;
    }
}

/// What it does when something happens, besides playing a clip.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Deed {
    /// Its body is left to physics until it lies still.
    #[serde(rename = "go limp")]
    Limp,
    /// It gets up from where it sleeps.
    #[serde(rename = "wake up")]
    Wake,
    /// Nothing, instead of what all do.
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum When {
    Is(State),
    Happens(Event),
    /// An event that another part of the engine has added.
    Told(&'static str),
}

impl<'de> Deserialize<'de> for When {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let name = String::deserialize(from)?;
        let same = || -> value::StrDeserializer<value::Error> { name.as_str().into_deserializer() };
        if let Ok(state) = State::deserialize(same()) {
            return Ok(Self::Is(state));
        }
        if let Ok(event) = Event::deserialize(same()) {
            return Ok(Self::Happens(event));
        }
        if let Some(name) = added(&name) {
            return Ok(Self::Told(name));
        }
        Err(D::Error::custom(if RESERVED.contains(&name.as_str()) {
            format!("nothing tells an animal \"{name}\" yet, so \"when\" can't wait for it")
        } else {
            format!("\"when\" doesn't know \"{name}\". SCENES.md lists what can happen to an animal")
        }))
    }
}

/// One line of `reacts` in a scene, such as
/// `{"when": "hit", "harder than": 2, "do": "go limp"}`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Reaction {
    pub when: When,
    /// 1 is a fall as far as it is long.
    #[serde(default, rename = "harder than")]
    pub harder: f32,
    /// The clip it plays: as long as the state lasts, or once for an event.
    #[serde(default)]
    pub animation: Option<String>,
    #[serde(default, rename = "do")]
    pub deed: Option<Deed>,
}

/// What every animal on foot does, unless its scene says otherwise.
pub const USUAL: [Reaction; 5] = [
    Reaction { when: When::Is(State::Falling), harder: 0.0, animation: None, deed: Some(Deed::Limp) },
    Reaction { when: When::Happens(Event::Hit), harder: 0.5, animation: None, deed: Some(Deed::Limp) },
    Reaction { when: When::Happens(Event::Hit), harder: 0.0, animation: None, deed: Some(Deed::Wake) },
    Reaction { when: When::Told(STARTLED), harder: 0.0, animation: None, deed: Some(Deed::Wake) },
    Reaction { when: When::Told(HUNGRY), harder: 0.0, animation: None, deed: Some(Deed::Wake) },
];

impl Reaction {
    /// Whether this is what happens now.
    pub fn answers(&self, senses: &Senses) -> bool {
        match self.when {
            When::Is(state) => senses.is(state),
            When::Happens(event) => senses.has(event).is_some_and(|hard| hard >= self.harder),
            When::Told(name) => {
                senses.told.iter().any(|&(one, hard, now)| now && one == name && hard >= self.harder)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: f32 = 1.0 / 60.0;
    const GRAVITY: f32 = 30.0;
    const LONG: f32 = 0.5;

    fn standing() -> Facts {
        Facts {
            speed: Vec3::ZERO,
            touches: true,
            gap: 0.0,
            depth: 0.0,
            up: 1.0,
            carried: false,
            falls: true,
            turns: 0.0,
            push: None,
        }
    }

    #[test]
    fn it_goes_or_turns_but_not_both() {
        let mut senses = settled();
        count(&mut senses, [Facts { turns: 0.4, ..standing() }; 3]);
        assert!(senses.is(State::TurningLeft) && !senses.is(State::TurningRight));
        // Between the two thresholds it stays as it is.
        count(&mut senses, [Facts { turns: 0.1, ..standing() }; 3]);
        assert!(senses.is(State::TurningLeft));
        count(&mut senses, [Facts { turns: -0.4, ..standing() }; 3]);
        assert!(senses.is(State::TurningRight) && !senses.is(State::TurningLeft));
        count(&mut senses, [Facts { turns: -0.4, speed: Vec3::Z * LONG, ..standing() }; 3]);
        assert!(senses.is(State::Going) && !senses.is(State::TurningRight));
    }

    /// Lets it feel one after the other, and counts how often each event came.
    fn count(senses: &mut Senses, all: impl IntoIterator<Item = Facts>) -> [u32; EVENTS] {
        let mut found = [0; EVENTS];
        for facts in all {
            senses.forget();
            senses.feel(facts, LONG, GRAVITY, STEP);
            for (found, hard) in found.iter_mut().zip(senses.events) {
                *found += u32::from(hard >= 0.0);
            }
        }
        found
    }

    fn settled() -> Senses {
        let mut senses = Senses::default();
        count(&mut senses, [standing(); 120]);
        assert!(senses.is(State::Standing) && senses.is(State::AtRest) && senses.is(State::OutOfWater));
        senses
    }

    /// A fall from `high`, and the time on the ground after it.
    fn fall(high: f32, depth: impl Fn(f32) -> f32) -> Vec<Facts> {
        let (mut at, mut speed) = (high, 0.0);
        let mut all = Vec::new();
        while at > 0.0 {
            speed -= GRAVITY * STEP;
            at += speed * STEP;
            let facts = Facts { speed: Vec3::Y * speed, touches: false, gap: at.max(0.0), ..standing() };
            all.push(Facts { depth: depth(at), ..facts });
        }
        all.extend([Facts { depth: depth(0.0), ..standing() }; 120]);
        all
    }

    #[test]
    fn a_dropped_one_lands_once_and_comes_to_rest() {
        let mut senses = settled();
        let found = count(&mut senses, fall(LONG, |_| 0.0));
        assert_eq!(found[Event::Landed as usize], 1);
        assert_eq!(found[Event::SetOff as usize], 1);
        assert_eq!(found[Event::CameToRest as usize], 1);
        assert_eq!(found[Event::Hit as usize], 0);
        assert!(senses.is(State::Standing) && !senses.is(State::InAir));
        // As hard as falling its own length is 1.
        let mut senses = settled();
        for facts in fall(LONG, |_| 0.0) {
            senses.forget();
            senses.feel(facts, LONG, GRAVITY, STEP);
            if let Some(hard) = senses.has(Event::Landed) {
                assert!((hard - 1.0).abs() < 0.1, "{hard}");
            }
        }
    }

    #[test]
    fn a_bump_on_the_way_is_no_landing() {
        let mut senses = settled();
        let hop = Facts { speed: Vec3::Y * -0.01, touches: false, gap: LONG * 0.2, ..standing() };
        let found = count(&mut senses, [hop, hop, standing(), hop, standing()]);
        assert_eq!(found[Event::Landed as usize], 0);
    }

    #[test]
    fn it_goes_into_water_once_and_out_when_that_is_taken_away() {
        let mut senses = settled();
        let found = count(&mut senses, fall(1.0, |at| (1.0 - at / 0.3).clamp(0.0, 1.0)));
        assert_eq!(found[Event::IntoWater as usize], 1);
        assert_eq!(found[Event::Landed as usize], 0);
        assert!(senses.is(State::UnderWater) && !senses.is(State::Standing));
        // The level goes down slowly, with waves on it.
        let falls = (0..300).map(|i| {
            let depth = 1.0 - i as f32 / 250.0 + 0.05 * (i as f32 * 0.7).sin();
            Facts { depth: depth.clamp(0.0, 1.0), ..standing() }
        });
        let found = count(&mut senses, falls);
        assert_eq!(found[Event::FromWater as usize], 1);
        assert_eq!(found[Event::IntoWater as usize], 0);
        assert!(senses.is(State::OutOfWater) && senses.is(State::Standing));
    }

    #[test]
    fn a_soft_bump_is_a_touch_and_a_hard_one_a_hit() {
        let unit = (2.0 * GRAVITY * LONG).sqrt();
        let mut senses = settled();
        let bump = |hard: f32| Facts { push: Some(hard * unit), ..standing() };
        let found = count(&mut senses, [bump(0.05); 20]);
        assert_eq!((found[Event::Touched as usize], found[Event::Hit as usize]), (1, 0));
        count(&mut senses, [standing()]);
        let found = count(&mut senses, [bump(2.0), bump(0.05), bump(0.05), standing()]);
        assert_eq!((found[Event::Touched as usize], found[Event::Hit as usize]), (0, 1));
        let limp: Reaction =
            serde_json::from_str(r#"{"when": "hit", "harder than": 1.5, "do": "go limp"}"#).unwrap();
        for (hard, answers) in [(2.0, true), (1.0, false)] {
            senses.forget();
            senses.feel(bump(hard), LONG, GRAVITY, STEP);
            assert_eq!(limp.answers(&senses), answers);
        }
    }

    #[test]
    fn it_is_knocked_over_once() {
        let mut senses = settled();
        let tips = (0..60).map(|i| {
            let up = (i as f32 * 0.03).cos() + 0.04 * (i as f32).sin();
            Facts { up, ..standing() }
        });
        let found = count(&mut senses, tips);
        assert_eq!(found[Event::KnockedOver as usize], 1);
        assert!(senses.is(State::OnSide) && !senses.is(State::Standing));
    }

    #[test]
    fn nothing_happens_to_what_was_there_from_the_start() {
        let mut senses = Senses::default();
        let wet = Facts { depth: 1.0, touches: false, ..standing() };
        assert_eq!(count(&mut senses, [wet; 5]), [0; EVENTS]);
    }

    #[test]
    fn a_scene_names_states_and_events() {
        let read = |text: &str| serde_json::from_str::<Reaction>(text);
        let flaps = read(r#"{"when": "out of water", "animation": "flap"}"#).unwrap();
        assert_eq!(flaps.when, When::Is(State::OutOfWater));
        assert!(flaps.answers(&settled()));
        assert_eq!(read(r#"{"when": "landed"}"#).unwrap().when, When::Happens(Event::Landed));
        let says = |text: &str| read(text).unwrap_err().to_string();
        assert!(says(r#"{"when": "whenever"}"#).contains("doesn't know \"whenever\""));
        for name in RESERVED {
            assert!(says(&format!(r#"{{"when": "{name}"}}"#)).contains("yet"), "{name}");
        }
        for (state, name) in [
            (State::Going, "going"),
            (State::TurningLeft, "turning left"),
            (State::TurningRight, "turning right"),
        ] {
            assert_eq!(read(&format!(r#"{{"when": "{name}"}}"#)).unwrap().when, When::Is(state));
        }
    }

    #[test]
    fn other_parts_send_events_of_their_own() {
        let text = r#"{"when": "smelled a flower", "harder than": 0.5}"#;
        assert!(serde_json::from_str::<Reaction>(text).is_err());
        add("smelled a flower");
        let sniffs: Reaction = serde_json::from_str(text).unwrap();
        let mut senses = settled();
        senses.tell("smelled a flower", 0.2);
        senses.forget();
        assert!(!sniffs.answers(&senses));
        // It counts from the start of the next picture, and only for that one.
        senses.tell("smelled a flower", 0.8);
        assert!(!sniffs.answers(&senses));
        senses.forget();
        assert!(sniffs.answers(&senses));
        senses.forget();
        assert!(!sniffs.answers(&senses));
    }
}
