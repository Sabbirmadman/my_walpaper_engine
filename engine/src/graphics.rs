//! What people can choose about how a tank is drawn. All of it stands in one
//! list here, and the page and the assistants show what this list says. What is
//! chosen, the app keeps, for the page and the wallpaper apart. It only ever changes the picture, never what happens in the tank.

use bevy::{
    anti_alias::fxaa::Fxaa,
    pbr::{ContactShadows, ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel},
    post_process::bloom::Bloom,
    prelude::*,
};
use serde_json::{Value, json};

use crate::{camera::Eye, materials::WaterMaterial, upscale::Upscale};

/// One thing that can be chosen, and what each choice does.
struct Setting {
    name: &'static str,
    title: &'static str,
    choices: &'static [Choice],
    /// Which choice each of the presets takes.
    presets: [usize; PRESETS.len()],
    /// The wallpaper always has the points of its screen.
    only_page: bool,
}

struct Choice {
    name: &'static str,
    title: &'static str,
    about: &'static str,
    does: Does,
}

#[derive(Clone, Copy)]
enum Does {
    /// Shows a picture of so many points in the page.
    Points(u32, u32),
    /// Draws the picture so many times smaller along each side.
    Shrink(f32),
    /// The way back to the full size. There is only one so far.
    Grow,
    Smooth(Smoothing),
    /// In so many steps it looks for what lies close by, in the way of the light.
    Contact(u32),
    Corners(bool),
    Glow(bool),
    Mirror(bool),
}
use Does::*;

#[derive(Clone, Copy, PartialEq)]
enum Smoothing {
    /// Puts several pictures together, which scaling up does anyway.
    OverTime,
    /// Blurs the steps in each picture (FXAA).
    Simple,
    Not,
}

struct Preset {
    name: &'static str,
    title: &'static str,
    about: &'static str,
}

const PRESETS: [Preset; 3] = [
    Preset {
        name: "light",
        title: "Light",
        about: "Uses the least of the graphics card and looks a little softer.",
    },
    Preset {
        name: "normal",
        title: "Normal",
        about: "Looks good and leaves the graphics card room for other things.",
    },
    Preset {
        name: "high",
        title: "High",
        about: "Draws every point. The finest picture, and it uses the most of the graphics card.",
    },
];
const NORMAL: usize = 1;
/// Where the smoothing of edges is in the list. Its first choice is the one that
/// goes with every size.
const EDGES: usize = 3;
/// Where the size is, and its choice that draws every point.
const SIZE: usize = 1;
const FULL: usize = 0;

const SETTINGS: &[Setting] = &[
    Setting {
        name: "resolution",
        title: "Resolution",
        choices: &[
            Choice {
                name: "720p",
                title: "1280 × 720",
                about: "Enough for a small window.",
                does: Points(1280, 720),
            },
            Choice {
                name: "1080p",
                title: "1920 × 1080",
                about: "Sharp in most windows.",
                does: Points(1920, 1080),
            },
            Choice {
                name: "1440p",
                title: "2560 × 1440",
                about: "For a large screen. The processor has more to send, too.",
                does: Points(2560, 1440),
            },
        ],
        presets: [1, 1, 2],
        only_page: true,
    },
    Setting {
        name: "size",
        title: "Upscaling",
        choices: &[
            Choice {
                name: "full",
                title: "Full size, 100 %",
                about: "Draws every point. The finest, and it uses the most of the graphics card.",
                does: Shrink(1.0),
            },
            Choice {
                name: "quality",
                title: "Quality, 67 %",
                about: "Draws 67 % of each side and works out the rest. Hardly any difference to be seen.",
                does: Shrink(1.5),
            },
            Choice {
                name: "balanced",
                title: "Balanced, 59 %",
                about: "Draws 59 % of each side. A little softer.",
                does: Shrink(1.7),
            },
            Choice {
                name: "performance",
                title: "Performance, 50 %",
                about: "Draws half of each side. Softer, mostly where something moves.",
                does: Shrink(2.0),
            },
            Choice {
                name: "ultra",
                title: "Ultra performance, 33 %",
                about: "Draws a third of each side. Clearly softer, for weak graphics cards.",
                does: Shrink(3.0),
            },
        ],
        presets: [3, 1, 0],
        only_page: false,
    },
    Setting {
        name: "method",
        title: "Upscaling with",
        choices: &[Choice {
            name: "built-in",
            title: "Built in",
            about: "Our own way, which runs on every graphics card.",
            does: Grow,
        }],
        presets: [0, 0, 0],
        only_page: false,
    },
    Setting {
        name: "edges",
        title: "Smooth edges (anti-aliasing)",
        choices: &[
            Choice {
                name: "time",
                title: "Over time",
                about: "Puts several pictures together. The smoothest and calmest.",
                does: Smooth(Smoothing::OverTime),
            },
            Choice {
                name: "simple",
                title: "Simple",
                about: "Blurs the steps in edges a little. Leaves have dots, and thin things flicker.",
                does: Smooth(Smoothing::Simple),
            },
            Choice {
                name: "off",
                title: "Off",
                about: "Edges have steps, leaves have dots, and thin things flicker.",
                does: Smooth(Smoothing::Not),
            },
        ],
        presets: [0, 0, 0],
        only_page: false,
    },
    Setting {
        name: "contact",
        title: "Shadows where things touch",
        choices: &[
            Choice {
                name: "on",
                title: "On",
                about: "Small dark shadows right where things stand on something.",
                does: Contact(16),
            },
            Choice {
                name: "off",
                title: "Off",
                about: "Only the larger shadows. A little less work for the graphics card.",
                does: Contact(0),
            },
        ],
        presets: [0, 0, 0],
        only_page: false,
    },
    Setting {
        name: "corners",
        title: "Dark corners",
        choices: &[
            Choice {
                name: "on",
                title: "On",
                about: "It gets darker in corners and below things, where little light comes.",
                does: Corners(true),
            },
            Choice {
                name: "off",
                title: "Off",
                about: "Corners and the undersides of things are lighter.",
                does: Corners(false),
            },
        ],
        presets: [0, 0, 0],
        only_page: false,
    },
    Setting {
        name: "glow",
        title: "Glow",
        choices: &[
            Choice {
                name: "on",
                title: "On",
                about: "Bright things shine a little into what is around them.",
                does: Glow(true),
            },
            Choice {
                name: "off",
                title: "Off",
                about: "Bright things end at their edge.",
                does: Glow(false),
            },
        ],
        presets: [0, 0, 0],
        only_page: false,
    },
    Setting {
        name: "reflections",
        title: "Reflections in the water",
        choices: &[
            Choice {
                name: "on",
                title: "On",
                about: "The water mirrors the stones, plants and animals around it.",
                does: Mirror(true),
            },
            Choice {
                name: "off",
                title: "Off",
                about: "The water only mirrors the room.",
                does: Mirror(false),
            },
        ],
        presets: [0, 0, 0],
        only_page: false,
    },
];

/// Why the edges can't be chosen below full size.
const SMOOTH_ANYWAY: &str =
    "Below full size the upscaling smooths the edges over time. Other ways can only be chosen at full size.";

/// What was chosen, in the order of the list.
#[derive(Resource, Clone, PartialEq, Debug)]
pub struct Graphics([usize; SETTINGS.len()]);

impl Default for Graphics {
    fn default() -> Self {
        Self::preset(NORMAL)
    }
}

impl Graphics {
    fn preset(preset: usize) -> Self {
        Self(std::array::from_fn(|i| SETTINGS[i].presets[preset]))
    }

    /// Takes names and what to choose for them, such as `size full glow off`.
    /// `preset light` chooses all of them at once. If anything is wrong, nothing
    /// changes.
    pub fn choose(&mut self, words: &str) -> Result<(), String> {
        let words: Vec<_> = words.split_whitespace().collect();
        if words.is_empty() {
            return Err(format!("Say what to change, such as \"size full\". There are: {}.", names()));
        }
        let mut new = self.clone();
        for pair in words.chunks(2) {
            let &[name, wanted] = pair else {
                return Err(format!("There is nothing chosen for \"{}\".", pair[0]));
            };
            if name == "preset" {
                let found = PRESETS.iter().position(|preset| preset.name == wanted);
                new = Self::preset(
                    found.ok_or_else(|| unknown("preset", wanted, PRESETS.iter().map(|one| one.name)))?,
                );
                continue;
            }
            let at = SETTINGS
                .iter()
                .position(|setting| setting.name == name)
                .ok_or_else(|| format!("There is no setting \"{name}\". There are: {}.", names()))?;
            let choices = SETTINGS[at].choices;
            new.0[at] = choices
                .iter()
                .position(|choice| choice.name == wanted)
                .ok_or_else(|| unknown(name, wanted, choices.iter().map(|one| one.name)))?;
        }
        if new.shrinks() && new.0[EDGES] != 0 {
            // Whoever changes the size as well doesn't have to know this.
            if !words.contains(&"size") {
                return Err(SMOOTH_ANYWAY.into());
            }
            new.0[EDGES] = 0;
        }
        *self = new;
        Ok(())
    }

    /// Whether the picture is drawn smaller than it is shown.
    fn shrinks(&self) -> bool {
        self.chosen().any(|choice| matches!(choice.does, Shrink(ratio) if ratio > 1.0))
    }

    fn chosen(&self) -> impl Iterator<Item = &'static Choice> {
        SETTINGS.iter().zip(self.0).map(|(setting, at)| &setting.choices[at])
    }

    /// How many points the picture in the page has.
    pub fn points(&self) -> UVec2 {
        let points = self.chosen().find_map(|choice| match choice.does {
            Points(wide, high) => Some(UVec2::new(wide, high)),
            _ => None,
        });
        points.unwrap_or(UVec2::new(1920, 1080))
    }

    /// Whether water mirrors what stands around it.
    fn mirrors(&self) -> bool {
        self.chosen().any(|choice| matches!(choice.does, Mirror(true)))
    }
}

/// Everything that can be chosen, for the page and the assistants.
pub fn offers() -> Value {
    let tell = |one: &Choice| json!({"name": one.name, "title": one.title, "about": one.about});
    let presets = PRESETS.iter().enumerate().map(|(at, one)| {
        let takes =
            |setting: &Setting| (setting.name.into(), setting.choices[setting.presets[at]].name.into());
        let chooses: serde_json::Map<_, _> = SETTINGS.iter().map(takes).collect();
        json!({"name": one.name, "title": one.title, "about": one.about, "chooses": chooses})
    });
    let settings = SETTINGS.iter().enumerate().map(|(at, setting)| {
        let size = &SETTINGS[SIZE];
        let needs = json!({"setting": size.name, "choice": size.choices[FULL].name, "why": SMOOTH_ANYWAY});
        json!({
            "name": setting.name,
            "title": setting.title,
            "choices": setting.choices.iter().map(tell).collect::<Vec<_>>(),
            "only_page": setting.only_page,
            // Until then its first choice counts.
            "needs": if at == EDGES { needs } else { Value::Null },
        })
    });
    json!({"presets": presets.collect::<Vec<_>>(), "settings": settings.collect::<Vec<_>>()})
}

fn names() -> String {
    let all: Vec<_> = std::iter::once("preset").chain(SETTINGS.iter().map(|setting| setting.name)).collect();
    all.join(", ")
}

fn unknown(name: &str, wanted: &str, all: impl Iterator<Item = &'static str>) -> String {
    format!("There is no \"{wanted}\" for {name}. There are: {}.", all.collect::<Vec<_>>().join(", "))
}

pub struct GraphicsPlugin;

impl Plugin for GraphicsPlugin {
    fn build(&self, app: &mut App) {
        let mut graphics = Graphics::default();
        if let Ok(words) = std::env::var("TERRARIUM_GRAPHICS")
            && let Err(problem) = graphics.choose(&words)
        {
            eprintln!("{problem}");
        }
        app.insert_resource(graphics)
            .add_message::<AssetEvent<WaterMaterial>>()
            .add_systems(Update, (apply.run_if(resource_changed::<Graphics>), mirror));
    }
}

/// From 0 to 1. More than this shows the steps in the edges of moving things.
const SHARPNESS: f32 = 0.3;

/// Everything here works from one picture to the next. Some effects are part of
/// how each surface is drawn. Taking such a component from the camera, or adding
/// it, makes everything vanish until all surfaces are prepared again, so those
/// stay and only do nothing.
fn apply(mut commands: Commands, graphics: Res<Graphics>, eye: Single<Entity, With<Eye>>) {
    let mut camera = commands.entity(*eye);
    let (mut ratio, mut smoothing) = (1.0, Smoothing::OverTime);
    for choice in graphics.chosen() {
        match choice.does {
            Shrink(by) => ratio = by,
            Grow => {}
            Smooth(how) => smoothing = how,
            // Without any steps the shader doesn't look.
            Contact(linear_steps) => {
                camera.insert(ContactShadows { linear_steps, thickness: 0.08, length: 0.12 });
            }
            Corners(true) => {
                let quality_level = ScreenSpaceAmbientOcclusionQualityLevel::High;
                camera.insert(ScreenSpaceAmbientOcclusion { quality_level, ..default() });
            }
            // Nothing is so close that it would count.
            Corners(false) => {
                let quality_level = ScreenSpaceAmbientOcclusionQualityLevel::Low;
                camera.insert(ScreenSpaceAmbientOcclusion { quality_level, radius: 1e-4, ..default() });
            }
            Glow(true) => {
                camera.insert(Bloom { intensity: 0.06, ..Bloom::NATURAL });
            }
            Glow(false) => {
                camera.remove::<Bloom>();
            }
            // The page and the water look themselves.
            Points(..) | Mirror(_) => {}
        }
    }
    let mut upscale = Upscale::new(ratio, SHARPNESS);
    upscale.over_time = smoothing == Smoothing::OverTime;
    camera.insert((upscale.finer(), upscale));
    if smoothing == Smoothing::Simple {
        camera.insert(Fxaa::default());
    } else {
        camera.remove::<Fxaa>();
    }
}

/// Tells all water whether to mirror what stands around it, also new water.
fn mirror(
    graphics: Res<Graphics>,
    mut changes: MessageReader<AssetEvent<WaterMaterial>>,
    waters: Option<ResMut<Assets<WaterMaterial>>>,
) {
    let new = changes
        .read()
        .filter(|event| !matches!(event, AssetEvent::Removed { .. } | AssetEvent::Unused { .. }))
        .count()
        > 0;
    let Some(mut waters) = waters.filter(|_| new || graphics.is_changed()) else { return };
    let blind = if graphics.mirrors() { 0.0 } else { 1.0 };
    let other: Vec<_> = waters
        .iter()
        .filter(|(_, water)| water.extension.settings.columns.w != blind)
        .map(|(id, _)| id)
        .collect();
    for id in other {
        if let Some(mut water) = waters.get_mut(id) {
            water.extension.settings.columns.w = blind;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materials::{Water, WaterSettings};

    fn chosen(graphics: &Graphics, name: &str) -> &'static str {
        let at = SETTINGS.iter().position(|setting| setting.name == name).unwrap();
        SETTINGS[at].choices[graphics.0[at]].name
    }

    #[test]
    fn presets_and_single_settings_are_chosen_by_name() {
        let mut graphics = Graphics::default();
        for (at, preset) in PRESETS.iter().enumerate() {
            graphics.choose(&format!("preset {}", preset.name)).unwrap();
            assert_eq!(graphics, Graphics::preset(at));
        }
        graphics.choose("preset normal").unwrap();
        graphics.choose("contact off glow off").unwrap();
        assert_eq!((chosen(&graphics, "contact"), chosen(&graphics, "glow")), ("off", "off"));
        assert_eq!(chosen(&graphics, "size"), "quality");
        // What was changed can be changed on top of a preset at once.
        graphics.choose("preset light size full").unwrap();
        assert_eq!((chosen(&graphics, "size"), chosen(&graphics, "glow")), ("full", "on"));
        graphics.choose("resolution 1440p").unwrap();
        assert_eq!(graphics.points(), UVec2::new(2560, 1440));
    }

    #[test]
    fn everything_it_offers_can_be_chosen() {
        let offers = offers();
        for preset in offers["presets"].as_array().unwrap() {
            // Every preset says what it chooses for each setting.
            let words = preset["chooses"].as_object().unwrap();
            let words: Vec<_> =
                words.iter().map(|(name, choice)| format!("{name} {}", choice.as_str().unwrap())).collect();
            let (mut one, mut other) = (Graphics::default(), Graphics::default());
            one.choose(&words.join(" ")).unwrap();
            other.choose(&format!("preset {}", preset["name"].as_str().unwrap())).unwrap();
            assert_eq!(one, other);
        }
        for setting in offers["settings"].as_array().unwrap() {
            for choice in setting["choices"].as_array().unwrap() {
                let (name, choice) = (setting["name"].as_str().unwrap(), choice["name"].as_str().unwrap());
                let mut graphics = Graphics::default();
                graphics.choose("size full").unwrap();
                graphics.choose(&format!("{name} {choice}")).unwrap();
                assert_eq!(chosen(&graphics, name), choice);
            }
        }
    }

    #[test]
    fn a_mistake_changes_nothing_and_says_what_there_is() {
        let mut graphics = Graphics::default();
        for (words, says) in [
            ("", "There are: preset, resolution, size"),
            ("size", "nothing chosen for \"size\""),
            ("size huge", "There are: full, quality"),
            ("glow off haze on", "no setting \"haze\""),
            ("preset best", "There are: light, normal, high"),
        ] {
            let problem = graphics.choose(words).unwrap_err();
            assert!(problem.contains(says), "{problem}");
            assert_eq!(graphics, Graphics::default());
        }
    }

    #[test]
    fn what_was_chosen_reaches_the_camera() {
        let mut app = App::new();
        app.add_plugins(GraphicsPlugin);
        let eye = app.world_mut().spawn(Eye).id();
        app.update();
        let look = |app: &App| {
            let eye = app.world().entity(eye);
            let upscale = eye.get::<Upscale>().unwrap();
            let steps = eye.get::<ContactShadows>().unwrap().linear_steps;
            (upscale.ratio, upscale.over_time, eye.contains::<Fxaa>(), eye.contains::<Bloom>(), steps)
        };
        assert_eq!(look(&app), (1.5, true, false, true, 16));
        let mut change = |words: &str| {
            app.world_mut().resource_mut::<Graphics>().choose(words).unwrap();
            app.update();
            // Without it, all surfaces would have to be prepared again.
            assert!(app.world().entity(eye).contains::<ScreenSpaceAmbientOcclusion>());
            look(&app)
        };
        assert_eq!(change("size full glow off contact off corners off"), (1.0, true, false, false, 0));
        assert_eq!(change("edges simple"), (1.0, false, true, false, 0));
        assert_eq!(change("edges off"), (1.0, false, false, false, 0));
        assert_eq!(change("preset light"), (2.0, true, false, true, 16));
    }

    #[test]
    fn edges_are_only_chosen_at_full_size() {
        assert_eq!((SETTINGS[EDGES].name, SETTINGS[SIZE].name), ("edges", "size"));
        assert_eq!(SETTINGS[SIZE].choices[FULL].name, "full");
        assert_eq!(offers()["settings"][EDGES]["needs"]["why"], SMOOTH_ANYWAY);
        let mut graphics = Graphics::default();
        assert_eq!(graphics.choose("edges off").unwrap_err(), SMOOTH_ANYWAY);
        graphics.choose("size full edges off").unwrap();
        assert_eq!(chosen(&graphics, "edges"), "off");
        graphics.choose("size balanced edges off").unwrap();
        assert_eq!(chosen(&graphics, "edges"), "time");
    }

    #[test]
    fn all_water_is_told_whether_to_mirror() {
        let mut app = App::new();
        app.init_resource::<Assets<WaterMaterial>>().add_plugins(GraphicsPlugin);
        app.world_mut().spawn(Eye);
        let water = || WaterMaterial {
            base: default(),
            extension: Water {
                settings: WaterSettings {
                    settings: Vec4::ZERO,
                    tint: Vec4::ONE,
                    bounds: Vec4::ZERO,
                    columns: Vec4::ZERO,
                },
                drawn: default(),
            },
        };
        let mut waters = app.world_mut().resource_mut::<Assets<WaterMaterial>>();
        let first = waters.add(water());
        let blind = |app: &App, water: &Handle<WaterMaterial>| {
            app.world().resource::<Assets<WaterMaterial>>().get(water).unwrap().extension.settings.columns.w
        };
        app.update();
        assert_eq!(blind(&app, &first), 0.0);
        app.world_mut().resource_mut::<Graphics>().choose("reflections off").unwrap();
        app.update();
        assert_eq!(blind(&app, &first), 1.0);
        // Another tank opens.
        let next = app.world_mut().resource_mut::<Assets<WaterMaterial>>().add(water());
        let id = next.id();
        app.world_mut().write_message(AssetEvent::Added { id });
        app.update();
        assert_eq!(blind(&app, &next), 1.0);
    }
}
