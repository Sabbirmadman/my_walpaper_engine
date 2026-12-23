//! The scene file: a plain JSON description of everything in the picture.
//!
//! The engine knows shapes, materials, lights and water. It knows nothing about
//! any particular terrarium: that is all in the file. Unknown names are errors
//! rather than ignored, so whoever writes the file finds out about mistakes.

use std::{collections::BTreeMap, path::Path};

use bevy::prelude::*;
use serde::{Deserialize, Deserializer, de::Error};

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
    pub color: Paint,
    /// 0 is a mirror finish, 1 is completely matt.
    pub roughness: f32,
    pub metallic: f32,
    /// Below 1 it is a thin clear layer such as a sheet of glass.
    pub opacity: f32,
    /// How much light goes through and lights the far side, as in a leaf.
    pub translucency: f32,
    /// How strongly it shines by itself.
    pub glow: f32,
    /// An image in the assets folder.
    pub texture: Option<String>,
    pub detail: Option<Detail>,
    pub cover: Option<Cover>,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            color: Paint::grey(0.5),
            roughness: 0.8,
            metallic: 0.0,
            opacity: 1.0,
            translucency: 0.0,
            glow: 0.0,
            texture: None,
            detail: None,
            cover: None,
        }
    }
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
    pub color: Paint,
    /// 0 is none, 1 covers every upper side.
    pub amount: f32,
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
    pub area: [f32; 2],
    /// Spread over an oval instead of a rectangle.
    #[serde(default)]
    pub round: bool,
    /// Smallest and largest size.
    #[serde(default = "same_size")]
    pub sizes: [f32; 2],
    /// Most degrees each copy leans.
    #[serde(default)]
    pub tilt: f32,
    /// Only where the ground is between these heights.
    #[serde(default)]
    pub heights: Option<[f32; 2]>,
    #[serde(default)]
    pub seed: u32,
}

/// Moving between random places. With `on`, it also keeps to that ground.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Roam {
    /// Lowest and highest corner of the area. For walkers the heights say how
    /// high the ground may be, which keeps them out of water or off hilltops.
    pub within: [Vec3; 2],
    /// Distance each second.
    pub speed: f32,
    /// Most degrees it turns each second.
    #[serde(default = "default_turn")]
    pub turn: f32,
    /// Longest rest between trips, in seconds.
    #[serde(default)]
    pub rest: f32,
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
    },
    /// A body of clear water. The position is the middle of its base.
    Water(Water),
    /// A trunk that divides into branches, with leaves on the last ones.
    Tree(Tree),
    /// Leaves or fronds rising from one point: grass, ferns, broad leaves.
    Plant(Plant),
    /// A 3D model file (glTF or GLB) in the assets folder.
    Model {
        file: String,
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
    /// Height of small random unevenness.
    #[serde(default)]
    pub rough: f32,
    #[serde(default)]
    pub seed: u32,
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
fn default_turn() -> f32 {
    120.0
}
fn default_clear_ground() -> f32 {
    0.1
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
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let scene: Self = serde_json::from_str(text).map_err(|error| error.to_string())?;
        scene.check()?;
        Ok(scene)
    }

    /// Finds the mistakes that would otherwise draw nothing, or take forever.
    fn check(&self) -> Result<(), String> {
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
                Shape::Lathe { .. } | Shape::Model { .. } => (None, 1.0),
            };
            if size <= 0.0 {
                return Err(format!("{label} needs a size larger than 0"));
            }
            for material in object.material.iter().chain(extra) {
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
            if let Some(roam) = &object.roam {
                let [low, high] = roam.within;
                if low.cmpgt(high).any() {
                    return Err(format!("{label} roams in an area whose lowest corner is above its highest"));
                }
                if roam.walk && object.on.is_none() {
                    return Err(format!("{label} walks, so it needs \"on\" with the name of a terrain"));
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
    fn every_scene_in_the_folder_is_valid() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenes");
        let files: Vec<_> = std::fs::read_dir(folder).unwrap().map(|file| file.unwrap().path()).collect();
        assert!(files.len() >= 2);
        for file in files {
            if let Err(error) = Scene::load(&file) {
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
