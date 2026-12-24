//! The scene file: a plain JSON description of everything in the picture.
//!
//! The engine knows shapes, materials, lights and water. It knows nothing about
//! any particular terrarium: that is all in the file. Unknown names are errors
//! rather than ignored, so whoever writes the file finds out about mistakes.

use std::{collections::BTreeMap, path::Path};

use bevy::prelude::*;
use serde::{Deserialize, Deserializer, de::Error};

use crate::{library, triggers::Reaction};

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub name: String,
    /// The words the scene was made from. Shown beside the live view.
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub sky: Sky,
    pub camera: Camera,
    #[serde(default)]
    pub lights: Vec<Light>,
    #[serde(default)]
    pub materials: BTreeMap<String, Material>,
    /// How strongly everything is pulled down, in units per second squared.
    #[serde(default = "default_gravity")]
    pub gravity: f32,
    /// How tall someone is who walks around in it.
    #[serde(default = "default_person")]
    pub person: f32,
    /// How strongly the air moves the leaves. 1 is a gentle breeze, 0 is none.
    #[serde(default = "default_breeze")]
    pub breeze: f32,
    /// How many seconds a day in the life of its animals and plants lasts.
    #[serde(default = "default_day")]
    pub day: f32,
    /// Named parts of the scene, such as a sea, a beach or a forest: the lowest
    /// and highest corner of each. Animals live in one and plants fill one, by
    /// its name. Where two overlap, those of both meet.
    #[serde(default)]
    pub zones: BTreeMap<String, [Vec3; 2]>,
    pub objects: Vec<Object>,
}

/// The surroundings: the backdrop, and what glass and water reflect.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields, default)]
pub struct Sky {
    pub top: Paint,
    pub horizon: Paint,
    pub ground: Paint,
    pub brightness: f32,
    /// A picture of the surroundings, all the way around, twice as wide as it
    /// is high. It takes the place of the three colours.
    pub picture: Option<String>,
    /// Degrees that the picture is turned.
    pub turn: f32,
    /// How many times it fits around. 3 is for a picture that shows a third.
    pub repeat: u32,
    /// Bright panels such as windows, which show up as reflections.
    pub panels: Vec<Panel>,
}

impl Default for Sky {
    fn default() -> Self {
        Self {
            top: Paint::grey(0.10),
            horizon: Paint::grey(0.05),
            ground: Paint::grey(0.02),
            brightness: 1.0,
            picture: None,
            turn: 0.0,
            repeat: 1,
            panels: Vec::new(),
        }
    }
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Panel {
    /// Where it is, seen from the middle of the scene.
    pub direction: Vec3,
    /// Width and height in degrees.
    pub size: [f32; 2],
    pub color: Paint,
    #[serde(default = "one")]
    pub brightness: f32,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Camera {
    pub position: Vec3,
    pub target: Vec3,
    /// Vertical field of view in degrees.
    #[serde(default = "default_fov")]
    pub fov: f32,
    /// Stops brighter (positive) or darker (negative).
    #[serde(default)]
    pub exposure: f32,
    /// Strength of the colours: 1 is as they are.
    #[serde(default = "default_vivid")]
    pub vivid: f32,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Light {
    /// Parallel light from far away.
    Sun {
        direction: Vec3,
        #[serde(default)]
        color: Paint,
        #[serde(default = "one")]
        brightness: f32,
        #[serde(default = "yes")]
        shadows: bool,
    },
    /// A lamp shining in every direction.
    Lamp {
        position: Vec3,
        #[serde(default)]
        color: Paint,
        #[serde(default = "one")]
        brightness: f32,
        #[serde(default)]
        shadows: bool,
    },
    /// A lamp shining in a cone.
    Spot {
        position: Vec3,
        target: Vec3,
        /// Full width of the cone in degrees.
        #[serde(default = "default_cone")]
        angle: f32,
        #[serde(default)]
        color: Paint,
        #[serde(default = "one")]
        brightness: f32,
        #[serde(default = "yes")]
        shadows: bool,
    },
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields, default)]
pub struct Material {
    /// Grey if it isn't given, or a scanned surface's own colours. With a
    /// scanned surface it tints it.
    pub color: Option<Paint>,
    /// 0 is a mirror finish, 1 is completely matt.
    pub roughness: f32,
    pub metallic: f32,
    /// Below 1 it is a thin clear layer such as a sheet of glass.
    pub opacity: f32,
    /// How much light goes through and lights the far side, as in a leaf.
    pub translucency: f32,
    /// How strongly it shines by itself.
    pub glow: f32,
    pub texture: Option<Texture>,
    pub detail: Option<Detail>,
    pub cover: Option<Cover>,
    /// What shows where it is too steep for soil to lie. An `amount` of 0.5
    /// begins at about 60 degrees, more begins earlier.
    pub steep: Option<Cover>,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            color: None,
            roughness: 0.8,
            metallic: 0.0,
            opacity: 1.0,
            translucency: 0.0,
            glow: 0.0,
            texture: None,
            detail: None,
            cover: None,
            steep: None,
        }
    }
}

/// A scanned surface: a folder in assets/textures with its pictures.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Texture {
    pub name: String,
    /// How much of the scene one picture covers.
    #[serde(default = "one")]
    pub size: f32,
}

/// Natural unevenness in colour and surface.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Detail {
    /// The colour it varies towards.
    pub color: Paint,
    /// Size of the largest patches.
    pub size: f32,
    #[serde(default = "one")]
    pub amount: f32,
    /// How rough the surface feels, from 0 to about 1.
    #[serde(default)]
    pub bump: f32,
    /// Stretches the pattern along each axis, for bark or layered rock.
    #[serde(default = "ones")]
    pub stretch: Vec3,
}

/// Something growing or lying on the upper sides, such as moss or snow.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Cover {
    #[serde(default)]
    pub color: Paint,
    /// 0 is none, 1 covers every upper side.
    pub amount: f32,
    #[serde(default)]
    pub texture: Option<Texture>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Object {
    #[serde(default)]
    pub name: String,
    pub shape: Shape,
    #[serde(default)]
    pub material: Option<String>,
    /// With `on`, the height is measured from the ground there.
    #[serde(default)]
    pub position: Vec3,
    /// Degrees around x, y and z.
    #[serde(default)]
    pub rotation: Vec3,
    #[serde(default)]
    pub scale: Scale,
    /// The name of a terrain to stand on.
    #[serde(default)]
    pub on: Option<String>,
    #[serde(default)]
    pub scatter: Option<Scatter>,
    /// Makes it, and any copies, move around by itself.
    #[serde(default)]
    pub roam: Option<Roam>,
    /// Not fixed in place: it falls, rolls and can be pushed.
    #[serde(default)]
    pub loose: bool,
    /// Lies on the water, rides its waves and tugs at its stem in a current,
    /// like the leaves of water lilies. Its `position` height doesn't matter.
    #[serde(default)]
    pub floats: bool,
    /// Animals find something to eat here.
    #[serde(default)]
    pub food: Option<Food>,
}

/// Something that is eaten and comes back by itself. Each copy has its own.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Food {
    /// Any word. Animals name it in what they eat. `nectar` is in the flowers
    /// of a plant, everything else is on all of it.
    pub kind: String,
    /// Hours of life until it is all there again.
    #[serde(default = "one")]
    pub refill: f32,
    /// Days until it is full-grown. It starts smaller, and gets smaller again
    /// where it is eaten.
    #[serde(default)]
    pub grows: Option<f32>,
}

/// How an animal lives: what it eats, how old it gets, and where it is born.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Life {
    /// Kinds of food, as objects name them. `bodies` are animals that died.
    #[serde(default)]
    pub eats: Vec<String>,
    /// The animation for eating, and how many seconds that takes.
    #[serde(default)]
    pub eating: Option<String>,
    #[serde(default = "default_meal")]
    pub meal: f32,
    /// Seconds until it is hungry again.
    #[serde(default = "default_hunger")]
    pub hungry: f32,
    /// The least and the most days a real one lives. Without them it doesn't
    /// age. Here that goes by in minutes, see `minutes`.
    #[serde(default)]
    pub days: Option<[f32; 2]>,
    /// How many minutes one of middling age lives here. Left out, it follows
    /// from the days: 10 for a fly, 20 for a frog, 40 for a large dinosaur.
    #[serde(default)]
    pub minutes: Option<f32>,
    /// The animation for dying. Without one it stops moving and lies down,
    /// rolled over by so many degrees.
    #[serde(default)]
    pub dying: Option<String>,
    #[serde(default)]
    pub rolls: f32,
    /// Where two grown ones lay their eggs: at a kind of food, in `water`, or at
    /// an object, such as a nest. Without it they have no young.
    #[serde(default)]
    pub born: Option<String>,
    #[serde(default)]
    pub eggs: Eggs,
    /// How large it hatches, compared to a full-grown one, and after which part
    /// of its life it is full-grown.
    #[serde(default = "default_young")]
    pub young: f32,
    #[serde(default = "default_grown")]
    pub grown: f32,
    /// The name of another animal that it turns into at the end of its days,
    /// as a tadpole becomes a frog.
    #[serde(default)]
    pub becomes: Option<String>,
    /// How many there can be at most, with their eggs. Twice as many as at the
    /// start if left out.
    #[serde(default)]
    pub most: Option<usize>,
    /// It lies there dead from the start, for others to eat.
    #[serde(default)]
    pub dead: bool,
    /// The name of the object where it lives. It carries food there instead of
    /// eating it at once, playing this animation, and calls the others.
    #[serde(default)]
    pub nest: Option<String>,
    #[serde(default)]
    pub carrying: Option<String>,
}

/// The eggs of an animal, or whatever else its young come out of.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields, default)]
pub struct Eggs {
    pub count: usize,
    /// Days until they hatch, and between two times that eggs are laid. Left
    /// out, both follow from how long the animal lives.
    pub days: Option<f32>,
    pub every: Option<f32>,
    /// How long one is, compared to a full-grown animal, and how thick for that.
    pub size: Option<f32>,
    pub thick: f32,
    pub color: [f32; 3],
    /// Whether light goes through them, as through the spawn of a frog.
    pub clear: bool,
    /// The name of the animal that hatches, if that is another object.
    pub hatches: Option<String>,
}

impl Default for Eggs {
    fn default() -> Self {
        Self {
            count: 2,
            days: None,
            every: None,
            size: None,
            thick: 0.7,
            color: [0.85, 0.8, 0.7],
            clear: false,
            hatches: None,
        }
    }
}

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(untagged)]
pub enum Scale {
    Even(f32),
    Each(Vec3),
}

impl Default for Scale {
    fn default() -> Self {
        Self::Even(1.0)
    }
}

impl From<Scale> for Vec3 {
    fn from(scale: Scale) -> Vec3 {
        match scale {
            Scale::Even(all) => Vec3::splat(all),
            Scale::Each(each) => each,
        }
    }
}

/// Many copies spread at random around the object's position.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Scatter {
    pub count: usize,
    /// Width and depth.
    #[serde(default)]
    pub area: [f32; 2],
    /// Or the name of a zone, to spread all over its floor.
    #[serde(default)]
    pub zone: Option<String>,
    /// Spread over an oval instead of a rectangle.
    #[serde(default)]
    pub round: bool,
    /// Smallest and largest size.
    #[serde(default = "same_size")]
    pub sizes: [f32; 2],
    /// Most degrees each copy leans.
    #[serde(default)]
    pub tilt: f32,
    /// Lie along the slope of the ground, instead of standing upright.
    #[serde(default)]
    pub lie: bool,
    /// Only where the ground is between these heights.
    #[serde(default)]
    pub heights: Option<[f32; 2]>,
    #[serde(default)]
    pub seed: u32,
}

/// Moving between random places. With `on`, it also keeps to that ground.
#[derive(Deserialize, Debug, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct Roam {
    /// Lowest and highest corner of the area. For walkers the heights say how
    /// high the ground may be, which keeps them out of water or off hilltops.
    #[serde(default)]
    pub within: [Vec3; 2],
    /// Or the name of a zone it lives in, which gives those corners.
    #[serde(default)]
    pub zone: Option<String>,
    /// Name of the zone in which it wanders, if it only goes to the rest of its
    /// own for something, such as food or its nest.
    #[serde(default)]
    pub prefers: Option<String>,
    /// The corners of that.
    #[serde(skip)]
    pub wanders: Option<[Vec3; 2]>,
    /// Distance each second.
    pub speed: f32,
    /// Most degrees it turns each second.
    #[serde(default = "default_turn")]
    pub turn: f32,
    /// Longest rest between trips, in seconds.
    #[serde(default)]
    pub rest: f32,
    /// Travel in leaps along the ground.
    #[serde(default)]
    pub hop: Option<Hop>,
    /// Stay on the ground instead of swimming or flying.
    #[serde(default)]
    pub walk: bool,
    /// Distance swimmers and fliers keep above the ground.
    #[serde(default = "default_clear_ground")]
    pub clear: f32,
    /// Names of the model's animations to play while moving and resting.
    #[serde(default)]
    pub moving: Option<String>,
    #[serde(default)]
    pub resting: Option<String>,
    /// How far one round of the moving animation carries it, in body lengths.
    /// The animation then keeps pace with it, so that feet don't slide.
    #[serde(default)]
    pub stride: Option<f32>,
    /// Names of the joints at the end of each leg. They then find the ground,
    /// however uneven it is, and the animal stands on all of them.
    #[serde(default)]
    pub feet: Vec<String>,
    /// Played by a land animal that has fallen into deep water.
    #[serde(default)]
    pub swimming: Option<String>,
    /// How soft its body is, from 0 (firm) to 1. A soft one is squeezed by the
    /// ground, by stones and by others, and wobbles when it lands.
    #[serde(default)]
    pub soft: f32,
    /// For fliers: now and then they settle on the ground, a stone or a log.
    #[serde(default)]
    pub lands: bool,
    /// Catches other animals that have settled near it.
    #[serde(default)]
    pub hunt: Option<Hunt>,
    /// Goes up trunks, stones and glass now and then. Only for what walks or
    /// leaps, and only with `feet` do its feet find holds there.
    #[serde(default)]
    pub climb: Option<Climbs>,
    /// Lives: eats, grows old, dies, and others are born.
    #[serde(default)]
    pub life: Option<Life>,
    /// For walkers: things it does now and then, such as grazing or drinking.
    #[serde(default)]
    pub habits: Vec<Habit>,
    /// Goes after other walkers now and then.
    #[serde(default)]
    pub chase: Option<Chase>,
    /// How it runs from a chaser. Without it, a little faster than it walks.
    #[serde(default)]
    pub flee: Option<Run>,
    /// Name of the walker it keeps close to, as a young one does its mother.
    #[serde(default)]
    pub follows: Option<String>,
    /// For fliers: held up by their own speed, as birds and pterosaurs are.
    #[serde(default)]
    pub flight: Option<Flight>,
    /// What it does when something happens to it, before what all do anyway.
    #[serde(default)]
    pub reacts: Vec<Reaction>,
    /// For walkers: grows tired, and then lies down somewhere and sleeps.
    #[serde(default)]
    pub sleep: Option<Sleep>,
}

/// Rest as a need. Walking, hunting and eating make it grow, and lying down
/// takes it away.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields, default)]
pub struct Sleep {
    /// Lying down, sleeping and getting up. Each starts how the one before ends.
    /// A model without them stands and rests for as long.
    pub animations: [String; 3],
    /// After how many seconds of walking it is tired.
    pub every: f32,
    /// How long it sleeps then.
    pub seconds: f32,
}

impl Default for Sleep {
    fn default() -> Self {
        Self { animations: ["lie", "sleep", "rise"].map(String::from), every: 360.0, seconds: 120.0 }
    }
}

/// Flying by one's own speed: banking to turn, flapping to climb, gliding. With
/// habits `at` things, it also comes down, walks up to them and feeds.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields, default)]
pub struct Flight {
    /// Names of the clips on the ground, and for leaping into the air.
    pub walk: Option<String>,
    pub stand: Option<String>,
    pub takeoff: Option<String>,
    /// Distance each second on foot, and how far one round of the walk carries
    /// it, in body lengths.
    pub walk_speed: Option<f32>,
    pub stride: Option<f32>,
    /// It stays up while a walker is this near to what it wants to eat.
    pub wary: f32,
    /// Seconds from one meal until it wants the next.
    pub every: f32,
}

impl Default for Flight {
    fn default() -> Self {
        Self {
            walk: None,
            stand: None,
            takeoff: None,
            walk_speed: None,
            stride: None,
            wary: 2.0,
            every: 40.0,
        }
    }
}

impl Object {
    /// How many copies there can be: of an animal that has young, more than
    /// there are at the start.
    pub fn room(&self) -> usize {
        let count = self.scatter.as_ref().map_or(1, |scatter| scatter.count);
        let life = self.roam.as_ref().and_then(|roam| roam.life.as_ref());
        life.map_or(count, |life| {
            let twice = if life.born.is_some() { count * 2 } else { count };
            life.most.unwrap_or(twice).max(count)
        })
    }
}

/// How an animal climbs. Steep sides are found by themselves.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Climbs {
    /// How often it goes up something near instead of along the ground, from 0
    /// to 1.
    #[serde(default = "default_often")]
    pub often: f32,
    /// Distance each second.
    #[serde(default)]
    pub speed: Option<f32>,
    /// Name of the animation, if it isn't the one for creeping or moving.
    #[serde(default)]
    pub animation: Option<String>,
    /// How far one round of that goes, in lengths of its body.
    #[serde(default)]
    pub stride: Option<f32>,
}

fn default_often() -> f32 {
    0.3
}

impl Roam {
    /// The animations besides the usual ones: those of the habits, then for
    /// chasing, attacking and fleeing. Without a name it is the moving one.
    pub fn other_clips(&self) -> Vec<Option<String>> {
        let mut clips: Vec<_> = self.habits.iter().map(|habit| Some(habit.animation.clone())).collect();
        let chase = self.chase.as_ref();
        let run = chase.map(|chase| chase.animation.clone());
        clips.push(run.clone());
        clips.push(chase.and_then(|chase| chase.attack.clone()));
        clips.push(self.flee.as_ref().map(|flee| flee.animation.clone()).or(run));
        // Then those of the ground for a flier: walking, standing, leaping off.
        if let Some(flight) = &self.flight {
            clips.extend([flight.walk.clone(), flight.stand.clone(), flight.takeoff.clone()]);
        }
        clips.extend(self.reacts.iter().map(|reaction| reaction.animation.clone()));
        clips.extend(self.sleep.iter().flat_map(|sleep| sleep.animations.clone().map(Some)));
        clips
    }

    /// Which of those belongs to one of its reactions.
    pub fn reaction_clip(&self, reaction: usize) -> usize {
        self.habits.len() + if self.flight.is_some() { 6 } else { 3 } + reaction
    }

    /// Which of those is for lying down. Sleeping and getting up come after it.
    pub fn bed_clip(&self) -> Option<usize> {
        self.sleep.as_ref().map(|_| self.reaction_clip(self.reacts.len()))
    }
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Habit {
    pub animation: String,
    /// "water", or the name of an object it goes to first. Without it, it does
    /// this where it stands.
    #[serde(default)]
    pub at: Option<String>,
    /// How often, compared with an ordinary rest, which is 1.
    #[serde(default = "one")]
    pub often: f32,
    /// How long it goes on.
    #[serde(default = "default_habit_seconds")]
    pub seconds: f32,
}

fn default_habit_seconds() -> f32 {
    6.0
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Chase {
    /// Names of the walkers it goes after.
    pub prey: Vec<String>,
    /// Seconds between one go and the next.
    #[serde(default = "default_every")]
    pub every: f32,
    pub speed: f32,
    /// Played while running, and how far one round of it goes, in body lengths.
    pub animation: String,
    #[serde(default)]
    pub stride: Option<f32>,
    /// Played once it has caught up.
    #[serde(default)]
    pub attack: Option<String>,
    /// From how far away it sees prey.
    #[serde(default = "default_chase_sight")]
    pub sight: f32,
    /// Longest it keeps running.
    #[serde(default = "default_chase_seconds")]
    pub seconds: f32,
    /// How often a grown one that it caught up with dies of it, from 0 to 1, if
    /// that one has a life. Young and old ones get away less often.
    #[serde(default = "default_catches")]
    pub catches: f32,
}

fn default_catches() -> f32 {
    0.15
}

fn default_every() -> f32 {
    60.0
}

fn default_chase_sight() -> f32 {
    5.0
}

fn default_chase_seconds() -> f32 {
    8.0
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub speed: f32,
    pub animation: String,
    #[serde(default)]
    pub stride: Option<f32>,
}

/// How an animal catches others with its tongue. Lengths are in lengths of its
/// own body, and belong to the model's animation, as do the times.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Hunt {
    /// Names of the objects it eats.
    pub prey: Vec<String>,
    /// Name of the animation, played once from the start.
    pub animation: String,
    /// How long that lasts in seconds.
    pub seconds: f32,
    /// How far in front of it the tongue lands, and how high above the ground.
    pub reach: f32,
    pub height: f32,
    /// Seconds until the tongue is there, and until the mouth has closed.
    pub strike: f32,
    pub swallow: f32,
    /// The joint at the tip of the tongue.
    pub tongue: String,
    /// The animation for creeping up, and how far one round of it goes.
    pub creep: String,
    pub stride: f32,
    /// From how far away it notices prey.
    #[serde(default = "default_sight")]
    pub sight: f32,
    /// Seconds until it is hungry again.
    #[serde(default = "default_hungry")]
    pub hungry: f32,
}

/// One leap. The animation's middle half is the time in the air.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Hop {
    pub length: f32,
    pub height: f32,
    /// From crouching to sitting again.
    #[serde(default = "one")]
    pub seconds: f32,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Shape {
    Box {
        size: Vec3,
    },
    Sphere {
        radius: f32,
    },
    /// Give a different `top` radius for a cone or a tapered post.
    Cylinder {
        radius: f32,
        #[serde(default)]
        top: Option<f32>,
        height: f32,
    },
    Ring {
        radius: f32,
        thickness: f32,
    },
    /// An outline of [distance from the middle, height] turned around the
    /// upright axis: jars, bowls, pots, mushrooms, cactuses.
    Lathe {
        outline: Vec<[f32; 2]>,
        /// Upright folds around the outside, as on a cactus.
        #[serde(default)]
        ribs: u32,
        #[serde(default)]
        rib_depth: f32,
    },
    /// A round length following a path: driftwood, roots, vines, pipes.
    Tube {
        path: Vec<Vec3>,
        radius: f32,
        /// Radius at the far end.
        #[serde(default)]
        end: Option<f32>,
        /// Lumpiness, from 0 to about 1.
        #[serde(default)]
        gnarl: f32,
        #[serde(default)]
        seed: u32,
    },
    Rock {
        size: Vec3,
        /// 0 is chiselled, 1 is a smooth river stone.
        #[serde(default = "half")]
        smooth: f32,
        #[serde(default)]
        seed: u32,
    },
    /// Ground with hills and hollows, solid down to its base.
    Terrain(Terrain),
    /// Five sheets making an open box. The position is the middle of its base.
    Tank {
        size: Vec3,
        thickness: f32,
        /// Material for the corners and rim.
        #[serde(default)]
        edges: Option<String>,
        /// Material for a solid frame around the base and the rim.
        #[serde(default)]
        frame: Option<String>,
    },
    /// A body of clear water. The position is the middle of its base.
    Water(Water),
    /// A trunk that divides into branches, with leaves on the last ones.
    Tree(Tree),
    /// Leaves or fronds rising from one point: grass, ferns, broad leaves.
    Plant(Plant),
    /// A small machine that puffs out fog, which sinks and creeps over the
    /// ground. Turn it to say where it blows; straight up if it isn't turned.
    Mister(Mister),
    /// A 3D model file (glTF or GLB) in the assets folder.
    Model {
        file: String,
        /// Which pieces of the file to choose from. All of them if none is named.
        #[serde(default)]
        parts: Vec<String>,
        /// Name of the animation to play if it doesn't roam.
        #[serde(default)]
        animation: Option<String>,
    },
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Terrain {
    /// Width and depth.
    pub size: [f32; 2],
    #[serde(default)]
    pub round: bool,
    /// Height of flat ground above its base.
    pub height: f32,
    #[serde(default)]
    pub hills: Vec<Hill>,
    /// Flat steps with steep sides, for terraces, cliffs and waterfalls.
    #[serde(default)]
    pub shelves: Vec<Shelf>,
    /// Beds that water runs down in. They always lead downhill.
    #[serde(default)]
    pub streams: Vec<Stream>,
    /// Height of small random unevenness.
    #[serde(default)]
    pub rough: f32,
    #[serde(default)]
    pub seed: u32,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Shelf {
    pub at: [f32; 2],
    /// Width and depth.
    pub size: [f32; 2],
    /// Of its flat top, above the base of the terrain.
    pub height: f32,
    /// Degrees around the upright axis.
    #[serde(default)]
    pub turn: f32,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Mister {
    /// How thick the fog gets: 1 is a good cloud.
    #[serde(default = "one")]
    pub amount: f32,
    /// How fast it is blown out.
    #[serde(default = "one")]
    pub speed: f32,
    /// Seconds until a puff has dissolved.
    #[serde(default = "default_lasts")]
    pub lasts: f32,
    /// Seconds that it runs and then pauses, or it never stops.
    #[serde(default)]
    pub runs: Option<[f32; 2]>,
    #[serde(default)]
    pub color: Paint,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Stream {
    /// From the top down to the pool.
    pub path: Vec<[f32; 2]>,
    pub width: f32,
    pub depth: f32,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Hill {
    pub at: [f32; 2],
    pub radius: f32,
    /// Negative makes a hollow.
    pub height: f32,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Water {
    /// Width, height and depth.
    pub size: Vec3,
    #[serde(default)]
    pub round: bool,
    #[serde(default = "water_tint")]
    pub color: Paint,
    /// How far you can see before the tint takes over.
    #[serde(default = "default_clear")]
    pub clear: f32,
    /// Wave strength, from 0 (still) to about 1.
    #[serde(default = "default_waves")]
    pub waves: f32,
    /// Where water comes out of the ground, pumped round from the pool. It
    /// runs from there down to the lowest place it can reach.
    #[serde(default)]
    pub springs: Vec<Spring>,
    /// How much all springs bring together each second while the pool fills up,
    /// if their usual flow would take too long.
    #[serde(default)]
    pub pump: Option<f32>,
}

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Spring {
    pub at: [f32; 2],
    /// How much comes out each second. 0.01 is a trickle and 0.1 a stream.
    pub flow: f32,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Tree {
    pub height: f32,
    pub radius: f32,
    /// How many times it divides, 0 to 4.
    pub levels: u32,
    /// Branches on each part.
    pub branches: u32,
    /// Degrees that branches lean away from their parent.
    #[serde(default = "default_spread")]
    pub spread: f32,
    /// How crooked it grows, from 0 to about 1.
    #[serde(default = "half")]
    pub crooked: f32,
    /// Bends branches down (positive) or up (negative).
    #[serde(default)]
    pub droop: f32,
    /// Leaves on each last branch.
    #[serde(default)]
    pub leaves: u32,
    /// Length and width of a leaf.
    #[serde(default = "default_leaf")]
    pub leaf: [f32; 2],
    #[serde(default)]
    pub leaf_material: Option<String>,
    /// Roots that show above the ground.
    #[serde(default = "default_roots")]
    pub roots: u32,
    #[serde(default)]
    pub seed: u32,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Plant {
    /// How many leaves or fronds.
    pub leaves: u32,
    pub length: f32,
    pub width: f32,
    /// Degrees that the outer leaves lean.
    #[serde(default = "default_spread")]
    pub spread: f32,
    /// How far leaves bend over, from 0 to about 2.
    #[serde(default = "half")]
    pub bend: f32,
    /// Part of the length that is bare stem, from 0 to 1.
    #[serde(default)]
    pub stem: f32,
    /// Pairs of small leaves along each frond, for ferns and palms.
    #[serde(default)]
    pub leaflets: u32,
    #[serde(default)]
    pub seed: u32,
}

/// A colour written as `#rrggbb`.
#[derive(Debug, Clone, Copy)]
pub struct Paint(pub LinearRgba);

impl Paint {
    fn grey(level: f32) -> Self {
        Self(Color::srgb(level, level, level).into())
    }
}

impl Default for Paint {
    fn default() -> Self {
        Self::grey(1.0)
    }
}

impl<'de> Deserialize<'de> for Paint {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        let color = Srgba::hex(&text)
            .map_err(|_| D::Error::custom(format!("\"{text}\" is not a color like \"#3a7d44\"")))?;
        Ok(Self(color.into()))
    }
}

fn one() -> f32 {
    1.0
}
fn half() -> f32 {
    0.5
}
fn yes() -> bool {
    true
}
fn ones() -> Vec3 {
    Vec3::ONE
}
fn same_size() -> [f32; 2] {
    [1.0, 1.0]
}
fn default_fov() -> f32 {
    35.0
}
fn default_lasts() -> f32 {
    9.0
}
fn default_gravity() -> f32 {
    30.0
}
fn default_person() -> f32 {
    0.7
}
fn default_roots() -> u32 {
    6
}
fn default_vivid() -> f32 {
    1.25
}
fn default_turn() -> f32 {
    120.0
}
fn default_clear_ground() -> f32 {
    0.1
}
fn default_sight() -> f32 {
    1.8
}
fn default_breeze() -> f32 {
    1.0
}

fn default_day() -> f32 {
    3600.0
}
fn default_meal() -> f32 {
    8.0
}
fn default_hunger() -> f32 {
    90.0
}
fn default_young() -> f32 {
    0.4
}
fn default_grown() -> f32 {
    0.3
}
fn default_hungry() -> f32 {
    25.0
}
fn default_cone() -> f32 {
    70.0
}
fn default_spread() -> f32 {
    45.0
}
fn default_leaf() -> [f32; 2] {
    [0.2, 0.1]
}
fn default_clear() -> f32 {
    4.0
}
fn default_waves() -> f32 {
    0.3
}
fn water_tint() -> Paint {
    Paint(Color::srgb(0.55, 0.80, 0.78).into())
}

impl Scene {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let scene = Self::parse(&text)?;
        scene.check_files()?;
        Ok(scene)
    }

    /// Finds models and surfaces that don't exist.
    fn check_files(&self) -> Result<(), String> {
        let plain = |name: &str| !name.contains("..") && !Path::new(name).is_absolute();
        if let Some(picture) = &self.sky.picture
            && (!plain(picture) || !Path::new("assets").join(picture).exists())
        {
            return Err(format!("the sky uses the picture \"{picture}\", which doesn't exist"));
        }
        for (name, material) in &self.materials {
            let cover = material.cover.as_ref().and_then(|cover| cover.texture.as_ref());
            let steep = material.steep.as_ref().and_then(|steep| steep.texture.as_ref());
            for texture in material.texture.iter().chain(cover).chain(steep) {
                let folder = Path::new("assets/textures").join(&texture.name);
                if !plain(&texture.name) || !folder.join("color.jpg").exists() {
                    return Err(format!(
                        "the material \"{name}\" uses the texture \"{}\", which doesn't exist",
                        texture.name
                    ));
                }
            }
        }
        for object in &self.objects {
            let Shape::Model { file, parts, .. } = &object.shape else { continue };
            if !plain(file) {
                return Err(format!("the model \"{file}\" must be inside the assets folder"));
            }
            let pieces = library::pieces(file)?;
            if let Some(part) = parts.iter().find(|part| !pieces.contains_key(*part)) {
                let names: Vec<_> = pieces.keys().map(String::as_str).collect();
                return Err(format!("\"{file}\" has no part \"{part}\". It has: {}", names.join(", ")));
            }
        }
        Ok(())
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let mut scene: Self = serde_json::from_str(text).map_err(|error| error.to_string())?;
        scene.fill_zones()?;
        scene.check()?;
        Ok(scene)
    }

    /// Gives what lives in a zone that zone's corners, and spreads a scatter
    /// over the floor of its zone.
    fn fill_zones(&mut self) -> Result<(), String> {
        for (name, [low, high]) in &self.zones {
            if low.cmpgt(*high).any() {
                return Err(format!("the zone \"{name}\" has its lowest corner above its highest"));
            }
        }
        for object in &mut self.objects {
            let label = &object.name;
            let find = |zone: &str| {
                let missing = || format!("\"{label}\" is in the zone \"{zone}\", which is not in the file");
                self.zones.get(zone).copied().ok_or_else(missing)
            };
            if let Some(roam) = &mut object.roam {
                match (&roam.zone, roam.within == [Vec3::ZERO; 2]) {
                    (Some(zone), true) => roam.within = find(zone)?,
                    (None, false) => {}
                    (Some(_), false) => {
                        return Err(format!("\"{label}\" has a zone and \"within\": give one"));
                    }
                    (None, true) => {
                        return Err(format!("\"{label}\" roams, so it needs a zone or \"within\""));
                    }
                }
                roam.wanders = roam.prefers.as_deref().map(find).transpose()?;
            }
            if let Some(scatter) = &mut object.scatter {
                match (&scatter.zone, scatter.area == [0.0; 2]) {
                    (Some(zone), true) => {
                        let [low, high] = find(zone)?;
                        let middle = (low + high) / 2.0;
                        (object.position.x, object.position.z) = (middle.x, middle.z);
                        scatter.area = [high.x - low.x, high.z - low.z];
                    }
                    (None, false) => {}
                    (Some(_), false) => return Err(format!("\"{label}\" has a zone and \"area\": give one")),
                    (None, true) => {
                        return Err(format!("\"{label}\" is scattered, so it needs a zone or \"area\""));
                    }
                }
            }
        }
        Ok(())
    }

    /// Finds the mistakes that would otherwise draw nothing, or take forever.
    fn check(&self) -> Result<(), String> {
        if self.day <= 0.0 {
            return Err("a day needs more than 0 seconds".into());
        }
        if self.camera.position.distance(self.camera.target) < 0.01 {
            return Err("the camera's position and target are the same place".into());
        }
        for (number, object) in self.objects.iter().enumerate() {
            let label = if object.name.is_empty() {
                format!("object {}", number + 1)
            } else {
                format!("\"{}\"", object.name)
            };
            let (extra, size) = match &object.shape {
                Shape::Tank { edges, size, .. } => (edges.as_ref(), size.min_element()),
                Shape::Tree(tree) => (tree.leaf_material.as_ref(), tree.height.min(tree.radius)),
                Shape::Water(water) => (None, water.size.min_element()),
                Shape::Terrain(terrain) => (None, terrain.size[0].min(terrain.size[1])),
                Shape::Box { size } | Shape::Rock { size, .. } => (None, size.min_element()),
                Shape::Plant(plant) => (None, plant.length.min(plant.width)),
                Shape::Sphere { radius } | Shape::Cylinder { radius, .. } | Shape::Tube { radius, .. } => {
                    (None, *radius)
                }
                Shape::Ring { radius, thickness } => (None, radius.min(*thickness)),
                Shape::Lathe { .. } | Shape::Model { .. } | Shape::Mister(_) => (None, 1.0),
            };
            if size <= 0.0 {
                return Err(format!("{label} needs a size larger than 0"));
            }
            let frame = match &object.shape {
                Shape::Tank { frame, .. } => frame.as_ref(),
                _ => None,
            };
            for material in object.material.iter().chain(extra).chain(frame) {
                if !self.materials.contains_key(material) {
                    return Err(format!(
                        "{label} uses the material \"{material}\", which is not in the file"
                    ));
                }
            }
            if let Some(ground) = &object.on
                && !self.objects.iter().any(|other| {
                    other.name == *ground && matches!(other.shape, Shape::Terrain(_)) && other.on.is_none()
                })
            {
                return Err(format!("{label} stands on \"{ground}\", which is not a terrain in the file"));
            }
            if let Some(food) = &object.food {
                if !matches!(object.shape, Shape::Model { .. }) || object.roam.is_some() {
                    return Err(format!("{label} has food, which only models that stay put can have"));
                }
                if food.refill <= 0.0 || food.grows.is_some_and(|days| days <= 0.0) {
                    return Err(format!("{label} has food that needs more than 0 hours and days"));
                }
            }
            if let Some(life) = object.roam.as_ref().and_then(|roam| roam.life.as_ref()) {
                let is_food = |kind: &str| {
                    self.objects.iter().any(|other| other.food.as_ref().is_some_and(|food| food.kind == kind))
                };
                let is_there = |name: &str| self.objects.iter().any(|other| other.name == name);
                let is_animal = |name: &str| {
                    self.objects.iter().any(|other| {
                        other.name == name && other.roam.as_ref().is_some_and(|roam| roam.life.is_some())
                    })
                };
                for kind in &life.eats {
                    let eggs = kind.strip_suffix(" eggs").is_some_and(is_animal);
                    if kind != "bodies" && !eggs && !is_food(kind) {
                        return Err(format!("{label} needs \"{kind}\", which no object has as its \"food\""));
                    }
                }
                if let Some(born) = &life.born
                    && born != "water"
                    && !is_food(born)
                    && !is_there(born)
                {
                    return Err(format!(
                        "{label} lays its eggs at \"{born}\", which is neither food, water nor an object here"
                    ));
                }
                for other in life.eggs.hatches.iter().chain(&life.becomes) {
                    if !is_animal(other) {
                        return Err(format!("{label} needs \"{other}\", an animal with a life of its own"));
                    }
                }
                if !(0.02..=1.0).contains(&life.grown) || life.eggs.count == 0 || life.eggs.count > 40 {
                    return Err(format!("{label} needs grown from 0.02 to 1, and 1 to 40 eggs"));
                }
                if let Some(nest) = &life.nest
                    && !self.objects.iter().any(|other| other.name == *nest)
                {
                    return Err(format!("{label} lives in \"{nest}\", which is not in the file"));
                }
                if life.minutes.is_some_and(|minutes| minutes <= 0.0) {
                    return Err(format!("{label} has to live for more than 0 minutes"));
                }
                if life.days.is_some_and(|[least, most]| least <= 0.0 || most < least)
                    || !(0.05..=1.0).contains(&life.young)
                {
                    return Err(format!(
                        "{label} needs days above 0, the least first, and young from 0.05 to 1"
                    ));
                }
            }
            if let Some(roam) = &object.roam {
                let [low, high] = roam.within;
                if low.cmpgt(high).any() {
                    return Err(format!("{label} roams in an area whose lowest corner is above its highest"));
                }
                if (roam.walk || roam.hop.is_some()) && object.on.is_none() {
                    return Err(format!("{label} walks, so it needs \"on\" with the name of a terrain"));
                }
                let social = !roam.habits.is_empty()
                    || roam.chase.is_some()
                    || roam.flee.is_some()
                    || roam.follows.is_some();
                if roam.flight.is_some() {
                    if roam.walk || roam.hop.is_some() {
                        return Err(format!("{label} has \"flight\", so it can't \"walk\" or \"hop\""));
                    }
                    if roam.chase.is_some() || roam.flee.is_some() || roam.follows.is_some() {
                        return Err(format!("{label} flies, so it can't chase, flee or follow"));
                    }
                    if roam.habits.iter().any(|habit| habit.at.as_deref().is_none_or(|at| at == "water")) {
                        return Err(format!(
                            "{label} flies, so each habit needs \"at\" with a thing to eat at"
                        ));
                    }
                } else if social && !roam.walk {
                    return Err(format!(
                        "{label} has habits, but only an animal with \"walk\" or \"flight\" can"
                    ));
                }
                if let Some(sleep) = &roam.sleep {
                    if !roam.walk {
                        return Err(format!("{label} has \"sleep\", but only an animal with \"walk\" can"));
                    }
                    if !(sleep.every >= 1.0 && sleep.seconds >= 1.0) {
                        return Err(format!(
                            "{label}: \"every\" and \"seconds\" of \"sleep\" are at least 1"
                        ));
                    }
                }
                let named = |name: &str| self.objects.iter().any(|other| other.name == name);
                let walks = |name: &str| {
                    let walker = |other: &&Object| other.roam.as_ref().is_some_and(|roam| roam.walk);
                    self.objects.iter().filter(walker).any(|other| other.name == name)
                };
                for habit in &roam.habits {
                    if let Some(at) = &habit.at
                        && at != "water"
                        && !named(at)
                    {
                        return Err(format!("{label} goes to \"{at}\", which is not in the file"));
                    }
                }
                let prey = roam.chase.iter().flat_map(|chase| &chase.prey);
                for other in prey.chain(&roam.follows) {
                    if !walks(other) {
                        return Err(format!(
                            "{label} looks for \"{other}\", but no walking animal has that name"
                        ));
                    }
                }
            }
            match &object.shape {
                Shape::Lathe { outline, .. } if outline.len() < 2 => {
                    return Err(format!("{label} needs at least 2 points in its outline"));
                }
                Shape::Tube { path, .. } if path.len() < 2 => {
                    return Err(format!("{label} needs at least 2 points in its path"));
                }
                Shape::Tree(tree) => {
                    let ends = (tree.branches as f64).powi(tree.levels as i32);
                    if tree.levels > 4 || ends * (tree.leaves.max(1) as f64) > 40_000.0 {
                        return Err(format!(
                            "{label} has too many branches or leaves (the most is 40,000 leaves)"
                        ));
                    }
                }
                Shape::Plant(plant) if plant.leaves as u64 * (plant.leaflets as u64 * 2 + 1) > 20_000 => {
                    return Err(format!("{label} has too many leaves (the most is 20,000)"));
                }
                _ => {}
            }
            if let Shape::Tree(tree) = &object.shape
                && tree.roots > 20
            {
                return Err(format!("{label} has too many roots (the most is 20)"));
            }
            if let Some(hop) = object.roam.as_ref().and_then(|roam| roam.hop)
                && (hop.length <= 0.0 || hop.height < 0.0 || hop.seconds < 0.1)
            {
                return Err(format!("{label} needs a hop with a length above 0 and at least 0.1 seconds"));
            }
            if object.scatter.as_ref().is_some_and(|scatter| scatter.count > 5_000) {
                return Err(format!("{label} is scattered too many times (the most is 5,000)"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_object(object: &str) -> Result<Scene, String> {
        Scene::parse(&format!(
            r#"{{"name": "Test", "camera": {{"position": [0, 1, 5], "target": [0, 0, 0]}}, "objects": [{object}]}}"#
        ))
    }

    #[test]
    fn a_zone_gives_its_corners() {
        let text = |roam: &str| {
            format!(
                r#"{{"name": "t", "camera": {{"position": [0, 1, 5], "target": [0, 0, 0]}},
                "zones": {{"sea": [[-4, 0, -1], [-2, 1, 3]]}},
                "objects": [{{"name": "fish", "shape": {{"type": "sphere", "radius": 0.1}},
                    "scatter": {{"count": 3, "zone": "sea"}}, "roam": {{{roam}"speed": 1}}}}]}}"#
            )
        };
        let scene = Scene::parse(&text(r#""zone": "sea", "#)).unwrap();
        let fish = &scene.objects[0];
        assert_eq!(fish.roam.as_ref().unwrap().within, scene.zones["sea"]);
        assert_eq!(fish.scatter.as_ref().unwrap().area, [2.0, 4.0]);
        assert_eq!((fish.position.x, fish.position.z), (-3.0, 1.0));
        assert_eq!(fish.roam.as_ref().unwrap().wanders, None);
        let scene = Scene::parse(&text(r#""within": [[-9, 0, -9], [9, 1, 9]], "prefers": "sea", "#)).unwrap();
        assert_eq!(scene.objects[0].roam.as_ref().unwrap().wanders, Some(scene.zones["sea"]));
        assert!(Scene::parse(&text(r#""zone": "land", "#)).unwrap_err().contains("land"));
        assert!(Scene::parse(&text("")).unwrap_err().contains("needs a zone"));
    }

    #[test]
    fn every_scene_in_the_folder_is_valid() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenes");
        let files: Vec<_> = [folder.clone(), folder.join("tests")]
            .iter()
            .flat_map(|folder| std::fs::read_dir(folder).unwrap().map(|file| file.unwrap().path()))
            .collect();
        assert!(files.len() >= 2);
        // Beside them lies what was put into the sandbox.
        for file in files.iter().filter(|file| file.extension().is_some_and(|kind| kind == "json")) {
            if let Err(error) = Scene::load(file) {
                panic!("{}: {error}", file.display());
            }
        }
    }

    #[test]
    fn mistakes_are_explained() {
        for (object, expected) in [
            (r#"{"shape": {"type": "sphere", "radius": 1}, "colour": "red"}"#, "colour"),
            (r#"{"shape": {"type": "dragon"}}"#, "dragon"),
            (r#"{"shape": {"type": "sphere", "radius": 0}}"#, "larger than 0"),
            (r#"{"shape": {"type": "sphere", "radius": 1}, "material": "gold"}"#, "gold"),
            (r#"{"shape": {"type": "sphere", "radius": 1}, "on": "hill"}"#, "hill"),
            (
                r#"{"shape": {"type": "tree", "height": 1, "radius": 1, "levels": 9, "branches": 9}}"#,
                "too many",
            ),
        ] {
            let error = with_object(object).unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
        assert!(with_object(r#"{"shape": {"type": "sphere", "radius": 1}}"#).is_ok());
    }
}
