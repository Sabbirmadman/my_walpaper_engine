//! Builds the 3D world from a scene file, and again whenever the file changes. If
//! only its animals, its light or how much water there is did, the rest of the
//! tank stays as it is (`world/animals.rs`, `world/lighting.rs` and
//! `world/filling.rs`).
//! Otherwise a new one is worked out in a thread of its own, while the old one
//! goes on, and takes its place in one go.

pub mod animals;
mod filling;
mod lighting;
pub mod shelf;

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::SystemTime,
};

use bevy::{
    asset::RenderAssetUsages,
    ecs::system::SystemState,
    image::ImageLoaderSettings,
    light::NotShadowCaster,
    prelude::*,
    render::{
        render_resource::{
            Extent3d, Face, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
        },
        storage::ShaderBuffer,
    },
};
use half::f16;
use rapier3d::prelude::RigidBodyHandle;

use shelf::{Models, Shelf};

use crate::{
    air::Air,
    away::Model,
    camera::Orbit,
    check::{self, Checks, Kind, Tag},
    edit::Editor,
    fit::{self, Near, Rooted, TOUCH},
    leaves,
    library::{self, Body, Part, Piece},
    lie,
    life::{self, Census, Clock, Living, Morsel, Pod, Table},
    materials::{
        self, Glass, GlassMaterial, SceneLook, Surface, SurfaceMaterial, Water, WaterMaterial, WaterSettings,
    },
    nature::{Afloat, Drawn},
    pace::Pace,
    physics::{FIXED, Loose, Physics},
    player::Player,
    preview::Opened,
    relief::Relief,
    roam::{self, Around, Clips, Roamer},
    scene::{self, Object, Roam, Scene, Shape, Sky, Terrain, Texture},
    shapes::{self, Random},
    shell::{Sheet, Shell, Spot},
    soil::Soil,
    solids::{self, Inside, Solids},
    stages::{self, Key, Stage},
    sway::{self, Sway},
    tide::{Buffers, Tide},
    water::{Basin, Pool},
};

/// Plants that are lower than this only cover the ground.
const COVER: f32 = 0.3;

/// Low plants with more layers of leaves than this are cushions, such as moss,
/// and carry small animals. Grass has one or two.
const CUSHION: f32 = 12.0;

pub struct WorldPlugin(pub PathBuf);

/// The open scene file.
#[derive(Resource)]
pub struct SceneFile {
    path: PathBuf,
    changed: Option<SystemTime>,
    /// Whether the next version should also place the camera.
    new: bool,
    /// What is there now.
    shown: Option<Scene>,
    /// The sky that is there now, which another scene may share.
    sky: String,
    /// Whether that may be another one than the open scene should have.
    sky_differs: bool,
    /// A sky that is being painted for the open scene.
    painting: Option<(Sky, JoinHandle<[Image; 2]>)>,
    /// What comes next.
    making: Option<Making>,
}

/// A scene that is being worked out.
struct Making {
    scene: Scene,
    /// Its sky, if that is another one.
    sky: Option<String>,
    /// Whether it should also place the camera.
    new: bool,
    /// Tells the thread that nobody wants it any more.
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Option<Built>>>,
}

impl Drop for Making {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl SceneFile {
    pub fn open(&mut self, path: PathBuf) {
        let sky = std::mem::take(&mut self.sky);
        *self = Self { sky, ..Self::of(path) };
    }

    fn of(path: PathBuf) -> Self {
        Self {
            path,
            changed: None,
            new: true,
            shown: None,
            sky: String::new(),
            sky_differs: false,
            painting: None,
            making: None,
        }
    }

    /// Has another sky painted for the open scene, and puts it up when it is
    /// done. Until then the old one stays. One is painted at a time, however
    /// often it changes meanwhile.
    fn paint(&mut self, commands: &mut Commands) {
        let Some(scene) = self.shown.as_ref().filter(|_| self.sky_differs) else { return };
        if self.painting.as_ref().is_some_and(|(_, thread)| !thread.is_finished()) {
            return;
        }
        let wanted = about(&scene.sky);
        if let Some((sky, thread)) = self.painting.take()
            && wanted != self.sky
        {
            self.sky = about(&sky);
            let shown = Sky { brightness: scene.sky.brightness, ..sky };
            match thread.join() {
                Ok(made) => commands.queue(move |world: &mut World| lighting::hang(world, made, &shown)),
                Err(_) => eprintln!("@problem This sky could not be painted"),
            }
        }
        self.sky_differs = wanted != self.sky;
        if self.sky_differs {
            let sky = scene.sky.clone();
            self.painting = Some((sky.clone(), std::thread::spawn(move || kept_sky(&sky))));
        } else {
            say(scene);
        }
    }
}

#[derive(Component, Clone, Copy)]
pub struct PartOfScene;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(SceneFile::of(self.0.clone()))
            .insert_resource(GlobalAmbientLight::NONE)
            // Before everything else in a frame. A system that ran beside it would
            // still see the old scene, and add to what is just being removed.
            .add_systems(PreUpdate, reload)
            .add_systems(PostUpdate, filling::follow);
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct Store<'w> {
    meshes: ResMut<'w, Assets<Mesh>>,
    images: ResMut<'w, Assets<Image>>,
    solids: ResMut<'w, Assets<SurfaceMaterial>>,
    waters: ResMut<'w, Assets<WaterMaterial>>,
    clears: ResMut<'w, Assets<GlassMaterial>>,
    plain: ResMut<'w, Assets<StandardMaterial>>,
    server: Res<'w, AssetServer>,
    buffers: Buffers<'w>,
}

/// Everything that has to know when another scene is there.
#[derive(bevy::ecs::system::SystemParam)]
struct Told<'w> {
    orbit: ResMut<'w, Orbit>,
    checks: ResMut<'w, Checks>,
    editor: ResMut<'w, Editor>,
}

impl Told<'_> {
    fn tell(&mut self, scene: &Scene, new: bool) {
        self.checks.forget();
        self.editor.opened(scene);
        self.orbit.follow(&scene.camera, new);
    }
}

/// Tells the app that all of the scene is there.
fn say(scene: &Scene) {
    eprintln!("@scene {}: {}", scene.name, scene.description.replace('\n', " "));
}

/// What a sky looks like, however bright it is.
fn about(sky: &Sky) -> String {
    format!("{:?}", lighting::painted(sky))
}

fn reload(
    mut commands: Commands,
    mut file: ResMut<SceneFile>,
    mut told: Told,
    old: Query<(), With<PartOfScene>>,
    opened: Option<Res<Opened>>,
    (mut pace, models): (Option<ResMut<Pace>>, Option<Res<Models>>),
    time: Res<Time<Real>>,
    mut next_look: Local<f32>,
) {
    if time.elapsed_secs() >= *next_look || file.new {
        *next_look = time.elapsed_secs() + 0.2;
        look(&mut commands, &mut file, &mut told, models.as_deref());
    }
    if file.sky_differs {
        file.paint(&mut commands);
        // The picture goes on, so that it is seen as soon as it is there.
        if let Some(pace) = &mut pace {
            pace.wake();
        }
    }
    let Some(making) = &file.making else { return };
    // The first has nothing to wait beside.
    if !making.thread.as_ref().is_none_or(JoinHandle::is_finished) && !old.is_empty() {
        if let Some(pace) = &mut pace {
            pace.wake();
        }
        return;
    }
    let Some(built) = file.making.take().and_then(Making::finish) else {
        // The last good version stays on screen.
        eprintln!("@problem This scene could not be built");
        return;
    };
    let (scene, sky, new, built) = built;
    if let Some(sky) = sky {
        file.sky = sky;
    }
    commands.queue(move |world: &mut World| put_up(world, built, new));
    if let Some(opened) = opened {
        opened.0.store(true, Ordering::Relaxed);
    }
    told.tell(&scene, new);
    say(&scene);
    file.shown = Some(scene);
}

/// Looks whether the file has changed, and starts to work out what it says now.
fn look(commands: &mut Commands, file: &mut SceneFile, told: &mut Told, models: Option<&Models>) {
    let changed = std::fs::metadata(&file.path).and_then(|data| data.modified()).ok();
    if changed.is_some() && changed == file.changed {
        return;
    }
    // Said once for a missing file, not five times a second.
    let missing_before = file.changed == Some(SystemTime::UNIX_EPOCH);
    file.changed = Some(changed.unwrap_or(SystemTime::UNIX_EPOCH));
    if changed.is_none() && missing_before {
        return;
    }
    let new = std::mem::take(&mut file.new);
    let scene = match Scene::load(&file.path) {
        Ok(scene) => scene,
        // The last good version stays on screen.
        Err(error) => return eprintln!("@problem {}", error.replace('\n', " ")),
    };
    // Whatever was being worked out is out of date.
    let new = new || file.making.take().is_some_and(|making| making.new);
    if let Some(before) = file.shown.take_if(|before| animals::only(before, &scene)) {
        let after = solids::fitted(&scene);
        commands.queue(move |world: &mut World| {
            if filling::differs(&solids::fitted(&before), &after) {
                filling::change(world, &after);
            }
            animals::change(world, &before, &after);
            lighting::put_lights(world, &after);
            lighting::set_brightness(world, &after.sky);
            if let Some(mut pace) = world.get_resource_mut::<Pace>() {
                pace.wake();
            }
        });
        told.tell(&scene, new);
        file.sky_differs = file.painting.is_some() || about(&scene.sky) != file.sky;
        if !file.sky_differs {
            say(&scene);
        }
        file.shown = Some(scene);
        return;
    }
    // It takes longer than anything else.
    (file.painting, file.sky_differs) = (None, false);
    let sky = Some(about(&scene.sky)).filter(|sky| *sky != file.sky);
    let stop = Arc::new(AtomicBool::new(false));
    let models = models.cloned().unwrap_or_default();
    let (whole, with_sky, stopped) = (solids::fitted(&scene), sky.is_some(), stop.clone());
    let thread = Some(std::thread::spawn(move || work_out(whole, with_sky, models, &stopped)));
    file.making = Some(Making { scene, sky, new, stop, thread });
}

struct Builder<'a> {
    scene: &'a Scene,
    grounds: HashMap<&'a str, (&'a Terrain, Vec3)>,
    look: SceneLook,
    models: Models,
    /// The room between the panes, if there is a tank.
    inside: Option<Inside>,
    /// The real surface of everything hard that has its place.
    shells: Vec<Shell>,
    /// What those were made from, as loose things still fall.
    hard: Vec<(Arc<Form>, Transform, Option<RigidBodyHandle>)>,
    physics: Physics,
    soil: Option<Soil>,
    pool: Pool,
    /// What there is to put into the open scene.
    steps: Vec<Step>,
    /// How far each floating plant can drift, in the order in which they are put
    /// in, and those that are still known from the last time.
    drifts: Vec<f32>,
    known_drifts: std::vec::IntoIter<f32>,
}

/// Where all copies of some objects are, as it is kept: which piece of a model
/// or which version each is, and the bits of its place.
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Settled {
    places: Vec<Vec<(Option<String>, Option<u32>, [u32; 10])>>,
    /// Where the loose ones came to rest.
    rest: Vec<[u32; 7]>,
    drifts: Vec<u32>,
}

/// Puts something into the open scene, which only the engine's own thread can.
type Step = Box<dyn FnOnce(&mut Commands, &mut Store, &mut Looks) + Send + Sync>;

/// The materials of a scene.
struct Looks<'a> {
    scene: &'a Scene,
    look: SceneLook,
    shelf: Shelf,
    drawn: Drawn,
}

fn look_of(scene: &Scene) -> SceneLook {
    let tank = Inside::of(scene).map(|Inside { low, high }| ((low + high) / 2.0, (high - low) / 2.0));
    let mut look = SceneLook::new(first_water(scene));
    look.tank = tank;
    look
}

impl<'a> Looks<'a> {
    /// Whatever there was is used again. The shelf has to be put back.
    fn new(scene: &'a Scene, world: &mut World) -> Self {
        let mut look = look_of(scene);
        if let Some(before) = world.remove_resource::<SceneLook>() {
            look.go_on_from(before);
        }
        let shelf = world.remove_resource::<Shelf>().unwrap_or_default();
        Self { scene, look, shelf, drawn: Drawn::default() }
    }
}

/// A scene that is worked out, but not to be seen yet.
struct Built {
    scene: Scene,
    /// The backdrop, and what lights the scene, unless they stay.
    sky: Option<[Image; 2]>,
    air: Air,
    steps: Vec<Step>,
    physics: Physics,
    soil: Option<Soil>,
    pool: Pool,
    relief: Option<(Relief, Image)>,
    models: Models,
}

impl Making {
    fn finish(mut self) -> Option<(Scene, Option<String>, bool, Built)> {
        let built = self.thread.take()?.join().ok().flatten()?;
        Some((self.scene.clone(), self.sky.take(), self.new, built))
    }
}

/// Says how long each part of opening a scene takes, if that is wanted.
fn laps() -> impl FnMut(&str) {
    let mut since = std::time::Instant::now();
    move |what| {
        if crate::times::wanted() {
            eprintln!("@time {:.0} ms to open: {what}", since.elapsed().as_secs_f32() * 1000.0);
        }
        since = std::time::Instant::now();
    }
}

/// Paints the surroundings: the backdrop, and what lights the scene.
fn paint_sky(sky: &Sky) -> [Image; 2] {
    // The panels are only for reflections, so the backdrop leaves them out.
    let around = sky.picture.as_ref().and_then(|name| surroundings(name));
    let backdrop = Sky { panels: Vec::new(), ..sky.clone() };
    // One picture that goes all the way around has more to show than a repeated one.
    let fine = match &around {
        Some(_) if sky.repeat <= 1 => 1536,
        Some(_) => 896,
        None => 256,
    };
    [sky_image(&backdrop, around.as_ref(), fine, true), sky_image(sky, around.as_ref(), 256, false)]
}

/// The same, from the last time if it was painted before.
fn kept_sky(sky: &Sky) -> [Image; 2] {
    // How bright it is, only the lamps have to know.
    let key = Key::default().with(lighting::painted(sky));
    let key = sky.picture.iter().fold(key, |key, picture| key.file(picture));
    // What lights the scene is always as fine as this, and comes last.
    const LIGHT: usize = 256 * 256 * 6 * 8;
    if let Some(mut backdrop) = stages::find(Stage::Sky, &key).filter(|data| data.len() > LIGHT) {
        let light = backdrop.split_off(backdrop.len() - LIGHT);
        let side = ((backdrop.len() / 24) as f64).sqrt() as u32;
        if side as usize * side as usize * 24 == backdrop.len() {
            return [cube(side, backdrop, true), cube(256, light, false)];
        }
    }
    let made = paint_sky(sky);
    let all = made.iter().filter_map(|image| image.data.as_deref()).collect::<Vec<_>>().concat();
    stages::keep(Stage::Sky, &key, all);
    made
}

/// Does everything that takes long. It is given up when `stop` is set.
fn work_out(scene: Scene, with_sky: bool, models: Models, stop: &AtomicBool) -> Option<Built> {
    let go_on = || (!stop.load(Ordering::Relaxed)).then_some(());
    let mut lap = laps();
    let sky = with_sky.then(|| kept_sky(&scene.sky));
    lap("sky");
    go_on()?;
    let mut builder = Builder::new(&scene, Physics::new(scene.gravity.max(0.1)));
    builder.models = models;
    let mut air = Air::new(scene.sky.brightness * lighting::SKY);
    for object in &scene.objects {
        if let Shape::Terrain(terrain) = &object.shape
            && builder.soil.is_none()
            && object.scatter.is_none()
        {
            let key = Key::default().with((terrain, object.position));
            let kept = stages::find(Stage::Ground, &key).map(|bytes| stages::from_bytes(&bytes));
            let is_new = kept.is_none();
            let soil = Soil::with(&object.name, terrain, object.position, kept);
            if is_new {
                stages::keep(Stage::Ground, &key, stages::to_bytes(&soil.numbers()));
            }
            builder.physics.follow(&soil);
            builder.soil = Some(soil);
        }
    }
    lap("ground");
    builder.read_models(&scene.objects);
    lap("model files");
    air.add_misters(&scene, |object| {
        object.position + Vec3::Y * builder.height(object, object.position.x, object.position.z)
    });
    let mut solids = Solids::default();
    let keys = builder.keys();
    let read = |stage, key| -> Option<Settled> { serde_json::from_slice(&stages::find(stage, key)?).ok() };
    let known = read(Stage::Hard, &keys[0]);
    let plants = known.is_some().then(|| read(Stage::Plants, &keys[1])).flatten();
    // Only plants that look for a place have to know the shape of everything.
    let known = known.and_then(|known| Some((builder.settled(&known, true, plants.is_none())?, known)));
    let (hard, rest) = match known {
        Some((mut places, known)) => {
            let waters = scene.objects.iter().filter(|object| matches!(object.shape, Shape::Water(_)));
            places.extend(waters.map(|water| (water, builder.places(water, &mut solids))));
            let count = known.rest.len();
            builder.physics.lay(known.rest);
            (places, Some(count))
        }
        None => (builder.arrange(&mut solids, true), None),
    };
    let mut settled = Settled { places: noted(&hard), ..default() };
    for (object, places) in hard {
        go_on()?;
        builder.spawn(object, places);
    }
    lap("hard things");
    let is_known = rest.is_some_and(|count| builder.physics.calm(count));
    // Loose things come to rest before anyone sees them.
    let settling = if is_known {
        0
    } else if builder.physics.world.bodies.is_empty() {
        1
    } else {
        240
    };
    for step in 0..settling {
        go_on()?;
        builder.physics.step(1.0 / 60.0);
        if step > 20 && builder.physics.at_rest() {
            break;
        }
    }
    for _ in 0..if is_known { 0 } else { 3 } {
        if !builder.dig_out() {
            break;
        }
        for _ in 0..60 {
            builder.physics.step(1.0 / 60.0);
        }
    }
    builder.physics.inside = builder.inside;
    lap("settling");
    go_on()?;
    if !is_known {
        settled.rest = builder.rest();
        stages::keep(Stage::Hard, &keys[0], serde_json::to_vec(&settled).unwrap_or_default());
    }
    // Plants grow around what lies there now. Animals come last, when there is
    // something to stand on or swim in.
    let known = plants.and_then(|known| Some((builder.settled(&known, false, false)?, known.drifts)));
    let is_known = known.is_some();
    let soft = if let Some((places, drifts)) = known {
        builder.known_drifts = drifts.into_iter().map(f32::from_bits).collect::<Vec<_>>().into_iter();
        places
    } else {
        builder.look_again();
        builder.arrange(&mut solids, false)
    };
    let mut settled = Settled { places: noted(&soft), ..default() };
    for (object, places) in soft {
        go_on()?;
        builder.spawn(object, places);
    }
    if !is_known {
        settled.drifts = builder.drifts.iter().map(|drift| drift.to_bits()).collect();
        stages::keep(Stage::Plants, &keys[1], serde_json::to_vec(&settled).unwrap_or_default());
    }
    lap("plants");
    builder.fill(&scene);
    lap("water");
    let relief = builder.pool.is_there().then(|| {
        let key = keys[0].clone().with((builder.pool.reach(), builder.pool.cell()));
        let kept = stages::find(Stage::Solids, &key);
        let is_new = kept.is_none();
        let (relief, values) = Relief::with(&builder.pool, &builder.physics, builder.soil.as_ref(), kept);
        let image = relief.image(&values);
        if is_new {
            stages::keep(Stage::Solids, &key, values);
        }
        (relief, image)
    });
    lap("solid things for the card");
    let Builder { steps, physics, soil, pool, models, .. } = builder;
    Some(Built { sky, air, steps, physics, soil, pool, relief, models, scene })
}

/// Puts a scene that was worked out in the place of the open one.
fn put_up(world: &mut World, built: Built, new: bool) {
    let mut lap = laps();
    let Built { scene, sky, air, steps, physics, soil, mut pool, relief, models } = built;
    let old: Vec<_> = world.query_filtered::<Entity, With<PartOfScene>>().iter(world).collect();
    for entity in old {
        // Some go together with what they are on.
        if let Ok(entity) = world.get_entity_mut(entity) {
            entity.despawn();
        }
    }
    if let Some(before) = world.get_resource::<Pool>() {
        pool.go_on_from(before);
    }
    let mut looks = Looks::new(&scene, world);
    if new {
        looks.shelf.next_scene();
    }
    looks.shelf.next_round();
    match sky {
        Some(made) => lighting::hang(world, made, &scene.sky),
        None => lighting::set_brightness(world, &scene.sky),
    }
    lighting::put_lights(world, &scene);
    let mut state = SystemState::<(Commands, Store)>::new(world);
    if let Ok((mut commands, mut store)) = state.get_mut(world) {
        for step in steps {
            step(&mut commands, &mut store, &mut looks);
        }
        if let Some((relief, solids)) = relief {
            filling::show(&mut commands, &mut store, &looks.drawn, &mut pool, relief, solids);
        } else {
            commands.remove_resource::<Relief>();
            commands.remove_resource::<Tide>();
        }
    }
    state.apply(world);
    // Whoever changes the scene goes on at the speed they chose.
    let chosen = world.get_resource::<Clock>().map(|clock| clock.speed).filter(|&speed| speed != 1.0);
    let asked = || std::env::var("TERRARIUM_LIFE").ok()?.parse().ok();
    let speed = chosen.or_else(asked).unwrap_or(1.0);
    world.insert_resource(Clock { day: scene.day, speed, ..default() });
    world.insert_resource(Census::default());
    world.insert_resource(looks.drawn);
    world.insert_resource(looks.look);
    world.insert_resource(looks.shelf);
    world.insert_resource(air);
    world.insert_resource(physics);
    if let Some(mut player) = world.get_resource_mut::<Player>() {
        player.tank_changed(scene.person, new);
    }
    world.insert_resource(Sway::new(scene.breeze));
    world.insert_resource(pool);
    world.insert_resource(models);
    match soil {
        Some(soil) => world.insert_resource(soil),
        None => {
            world.remove_resource::<Soil>();
        }
    }
    lap("putting it up");
    let all: Vec<_> =
        scene.objects.iter().filter(|object| object.roam.is_some()).map(|one| (one, 0)).collect();
    animals::put_in(world, &scene, all);
    if let Some(mut shelf) = world.remove_resource::<Shelf>() {
        shelf.tidy();
        if let Some(mut models) = world.get_resource_mut::<Models>() {
            models.tidy(&shelf);
        }
        world.insert_resource(shelf);
    }
    world.resource_scope(|world, mut look: Mut<SceneLook>| {
        look.tidy(
            world.resource::<Assets<bevy::gltf::GltfMaterial>>(),
            world.resource::<Assets<StandardMaterial>>(),
        );
    });
    lap("animals");
}

/// One piece of an object, with the material it should have.
enum Look {
    Named(Option<String>),
    Water(scene::Water),
}

/// Where one copy of an object goes, and which part of a model it is.
struct Place {
    at: Transform,
    part: Option<String>,
    form: Option<Arc<Form>>,
}

/// What is kept of places.
fn noted(all: &[(&Object, Vec<Place>)]) -> Vec<Vec<(Option<String>, Option<u32>, [u32; 10])>> {
    let note = |place: &Place| {
        let Transform { translation: at, rotation: turn, scale: size } = place.at;
        let bits = [at.x, at.y, at.z, turn.x, turn.y, turn.z, turn.w, size.x, size.y, size.z];
        (place.part.clone(), place.form.as_ref().map(|form| form.version), bits.map(f32::to_bits))
    };
    let is_kept = |(object, _): &&(&Object, Vec<Place>)| !matches!(object.shape, Shape::Water(_));
    all.iter().filter(is_kept).map(|(_, places)| places.iter().map(note).collect()).collect()
}

/// The real shape of a piece, before it is moved to its place.
#[derive(Default)]
struct Form {
    version: u32,
    shape: Arc<Contour>,
    /// What others have to mind. Of a tree that is only the wood.
    sheets: Vec<Sheet>,
    /// Spots on what is hard about it, or on all of a plant.
    spots: Vec<Spot>,
    /// More of them, for plants.
    fine: Vec<Spot>,
    /// No larger than a pebble.
    small: bool,
    /// Covers the ground like moss.
    cushion: bool,
}

#[derive(Clone)]
struct Placed {
    tag: Tag,
    place: Transform,
    part: Option<String>,
    /// What it rides on, if it moves around.
    carrier: Option<Entity>,
    /// Its body, if it can be pushed.
    loose: Option<Loose>,
    /// How far it reaches and can drift, if it lies on the water.
    afloat: Option<[f32; 2]>,
    form: Option<Arc<Form>>,
    /// What animals eat of it.
    table: Option<Table>,
}

impl Placed {
    fn place<'a, 'b>(&self, part: &'a mut EntityCommands<'b>) -> &'a mut EntityCommands<'b> {
        part.insert(self.tag.clone());
        if let Some(loose) = &self.loose {
            part.insert(loose.clone());
        }
        if let Some([reach, room]) = self.afloat {
            part.insert(Afloat::new(self.place, reach, room));
        }
        if let Some(table) = &self.table {
            part.insert((table.clone(), PartOfScene, self.place.with_scale(table.size())));
            return part;
        }
        match self.carrier {
            Some(carrier) => part.insert((self.place, ChildOf(carrier))),
            None => part.insert((self.place, PartOfScene)),
        }
    }
}

fn turned(degrees: Vec3) -> Quat {
    let turn = degrees * std::f32::consts::PI / 180.0;
    Quat::from_euler(EulerRot::YXZ, turn.y, turn.x, turn.z)
}

/// The place that a scene's water stands in.
fn basin_of<'a>(object: &Object, water: &'a scene::Water, gravity: f32) -> Basin<'a> {
    Basin {
        middle: object.position,
        size: water.size,
        round: water.round,
        springs: &water.springs,
        pump: water.pump,
        gravity: gravity.max(0.1),
    }
}

/// Finds the top of a stone that stands at a place on the ground.
fn stones(physics: &Physics) -> impl Fn(Vec3) -> Option<f32> {
    |ground| {
        let top = physics.below(ground + Vec3::Y * 1.2, 1.15, FIXED)?;
        // Nothing can pass where something solid reaches down to the ground.
        let near = physics.below(ground + Vec3::Y * 0.03, 0.02, FIXED)?;
        (near.height > ground.y + 0.02).then_some(top.height)
    }
}

/// The middle of the first water's surface, and half its size.
fn first_water(scene: &Scene) -> Option<(Vec3, Vec3)> {
    scene.objects.iter().find_map(|object| match &object.shape {
        Shape::Water(water) => Some((object.position + Vec3::Y * water.size.y, water.size / 2.0)),
        _ => None,
    })
}

impl<'a> Builder<'a> {
    fn new(scene: &'a Scene, physics: Physics) -> Self {
        let ground = |object: &'a Object| match &object.shape {
            Shape::Terrain(terrain) => Some((&*object.name, (terrain, object.position))),
            _ => None,
        };
        Self {
            scene,
            grounds: scene.objects.iter().filter_map(ground).collect(),
            look: look_of(scene),
            models: Models::default(),
            inside: Inside::of(scene),
            shells: Vec::new(),
            hard: Vec::new(),
            physics,
            soil: None,
            pool: Pool::default(),
            steps: Vec::new(),
            drifts: Vec::new(),
            known_drifts: Vec::new().into_iter(),
        }
    }

    /// Reads the model files that these objects use and that were not read
    /// before, all at the same time.
    fn read_models(&mut self, objects: impl IntoIterator<Item = &'a Object>) {
        let files: BTreeSet<&'a str> = objects
            .into_iter()
            .filter_map(
                |object| if let Shape::Model { file, .. } = &object.shape { Some(&**file) } else { None },
            )
            .filter(|file| !self.models.knows(file))
            .collect();
        std::thread::scope(|scope| {
            let read = |file: &'a str| {
                let mut contours: BTreeMap<_, _> = library::sheets(file)
                    .into_iter()
                    .map(|(name, sheets)| (name, Arc::new(Contour::new(sheets))))
                    .collect();
                // Of an animal only its size is asked, not its triangles.
                if contours.is_empty() {
                    contours.extend(
                        library::corners(file)
                            .into_iter()
                            .map(|(name, points)| (name, Arc::new(Contour::of(points)))),
                    );
                }
                (file, library::pieces(file).unwrap_or_default(), contours)
            };
            let reading: Vec<_> = files.into_iter().map(|file| scope.spawn(move || read(file))).collect();
            for (file, pieces, contours) in reading.into_iter().filter_map(|one| one.join().ok()) {
                self.models.learn(file, pieces, contours);
            }
        });
    }

    fn contour(&self, file: &str, part: Option<&str>) -> Option<&Arc<Contour>> {
        self.models.contours(file)?.get(part.unwrap_or_default())
    }

    fn spawn(&mut self, object: &Object, places: Vec<Place>) {
        let copies = self.copies(object, places);
        self.show(object, copies);
    }

    /// Adds the bodies of all copies, and the steps that make them seen.
    fn show(&mut self, object: &Object, mut copies: Vec<Placed>) {
        self.add_model_bodies(object, &mut copies);
        self.lay_tables(object, &mut copies);
        if object.roam.as_ref().is_some_and(|roam| roam.life.as_ref().is_some_and(|life| life.nest.is_some()))
        {
            // A little of what was found, in front of the mouth.
            let mouths: Vec<_> = copies
                .iter()
                .filter_map(|copy| {
                    let size = self.size_of(object, copy.part.as_deref()) * copy.place.scale;
                    Some((copy.carrier?, size))
                })
                .collect();
            self.steps.push(Box::new(move |commands, store, _| {
                let ball = Sphere::new(0.5).mesh().ico(1).unwrap_or_else(|_| Cuboid::default().into());
                let mesh = store.meshes.add(ball);
                let look = store.plain.add(StandardMaterial {
                    base_color: Color::srgb(0.23, 0.11, 0.05),
                    perceptual_roughness: 0.6,
                    ..default()
                });
                for (carrier, size) in mouths {
                    let at = Vec3::new(0.0, size.y * 0.55, size.z * 0.52);
                    let place =
                        Transform::from_translation(at).with_scale(Vec3::new(0.2, 0.15, 0.26) * size.z);
                    let parts = (Morsel, Mesh3d(mesh.clone()), MeshMaterial3d(look.clone()), place);
                    commands.spawn((parts, Visibility::Hidden, ChildOf(carrier)));
                }
            }));
        }
        if let Shape::Model { file, animation, .. } = &object.shape {
            let others = object.roam.as_ref().map(Roam::other_clips).unwrap_or_default();
            let names = match &object.roam {
                Some(roam) => {
                    let hunt = roam.hunt.as_ref();
                    let [creep, strike] = [hunt.map(|hunt| &hunt.creep), hunt.map(|hunt| &hunt.animation)];
                    let moves = [roam.moving.as_ref(), roam.resting.as_ref(), roam.swimming.as_ref()];
                    let [moving, resting, swimming] = moves;
                    let life = roam.life.as_ref();
                    let eating = life.and_then(|life| life.eating.as_ref());
                    let dying = life.and_then(|life| life.dying.as_ref());
                    let carrying = life.and_then(|life| life.carrying.as_ref());
                    let climb = roam.climb.as_ref().and_then(|climb| climb.animation.as_ref());
                    [moving, resting, swimming, creep, strike, eating, dying, carrying, climb]
                        .map(Option::<&String>::cloned)
                }
                None => [animation.clone(), None, None, None, None, None, None, None, None],
            };
            let size = |copy: &Placed| {
                let pieces = self.models.pieces(file);
                let piece = copy.part.as_ref().and_then(|name| pieces?.get(name));
                piece.map_or(1.0, |piece| piece.high.distance(piece.low))
            };
            let copies_there: Vec<_> = copies.iter().map(|copy| (copy.clone(), size(copy))).collect();
            let (file, material) = (file.clone(), object.material.clone());
            self.steps.push(Box::new(move |commands, store, looks| {
                let material = material.map(|name| looks.solid(store, &name, false));
                let kept = looks.shelf.file(&store.server, &file);
                let scene = store.server.load(GltfAssetLabel::Scene(0).from_asset(file.clone()));
                for (copy, size) in copies_there {
                    if let Some(name) = &copy.part {
                        let part = Part {
                            file: kept.clone(),
                            name: name.clone(),
                            material: material.clone(),
                            size: size * copy.place.scale.max_element(),
                            scale: copy.place.scale.max_element(),
                        };
                        copy.place(&mut commands.spawn((part, Visibility::default())));
                        continue;
                    }
                    let clips = Clips::new(kept.clone(), names.clone(), others.clone());
                    copy.place(&mut commands.spawn((WorldAssetRoot(scene.clone()), clips)))
                        .observe(roam::connect)
                        .observe(library::layer)
                        .observe(materials::dress);
                }
            }));
            self.remember(object, &copies);
            return;
        }

        // A few different versions are enough to hide that copies repeat.
        let mut versions = if has_seed(&object.shape) { copies.len().min(4) } else { 1 };
        // Which one it is was settled when its place was looked for.
        let which: Vec<_> = copies
            .iter()
            .enumerate()
            .map(|(i, copy)| copy.form.as_ref().map_or(i % versions.max(1), |form| form.version as usize))
            .collect();
        versions = versions.max(which.iter().max().map_or(0, |last| last + 1));
        let along = matches!(object.shape, Shape::Tube { .. } | Shape::Tree(_));
        let grain = object
            .material
            .as_ref()
            .and_then(|name| self.scene.materials.get(name)?.texture.as_ref())
            .map_or(1.0, |texture| texture.size.max(0.01));
        for version in 0..versions {
            let first = which.iter().position(|&one| one == version);
            let ground = first.and_then(|i| copies.get(i)).map(|copy| self.ground_beside(object, copy.place));
            for (mesh, look) in meshes(object, version as u32, copies.len(), grain, ground) {
                if mesh.count_vertices() == 0 {
                    continue;
                }
                if !matches!(look, Look::Water(_)) && !is_foliage(&object.shape, &look) {
                    let copies = copies
                        .iter_mut()
                        .zip(&which)
                        .filter(|(_, one)| **one == version)
                        .map(|(copy, _)| copy);
                    // The frame and edges of a tank stand where its walls are.
                    if !matches!((&object.shape, &look), (Shape::Tank { .. }, Look::Named(name)) if *name != object.material)
                    {
                        self.add_bodies(object, &mesh, copies);
                    }
                }
                let is_soil = self.soil.as_ref().is_some_and(|soil| {
                    matches!(object.shape, Shape::Terrain(_)) && soil.name == object.name
                });
                if is_soil {
                    let name = object.material.clone().unwrap_or_default();
                    self.steps.push(Box::new(move |_, store, looks| {
                        let made = looks.solid(store, &name, false);
                        let from = looks.about(&name);
                        let make = || {
                            let mut own = store.solids.get(&made).cloned().unwrap_or_default();
                            // Its points say how deep they lie, which other things' don't.
                            own.extension.settings.scan.w = 1.0;
                            store.solids.add(own)
                        };
                        looks.drawn.soil =
                            looks.shelf.solid((format!("ground of {name}"), false), from, make);
                    }));
                    continue;
                }
                let copies: Vec<_> = copies
                    .iter()
                    .zip(&which)
                    .filter(|(_, one)| **one == version)
                    .map(|(copy, _)| copy.clone())
                    .collect();
                let (at, alone) = (object.position, object.scatter.is_none());
                let print = shelf::print_of(&mesh);
                self.steps.push(Box::new(move |commands, store, looks| {
                    let mesh = Mesh3d(looks.shelf.mesh(&mut store.meshes, print, mesh));
                    match look {
                        Look::Water(water) => {
                            if looks.drawn.surface.is_none() && alone {
                                filling::spawn_surface(commands, store, &mut looks.drawn, &water, at);
                                return;
                            }
                            let still = store.buffers.none();
                            let material =
                                MeshMaterial3d(store.waters.add(water_material(&water, at, still)));
                            for copy in copies {
                                let parts = (mesh.clone(), material.clone(), NotShadowCaster);
                                copy.place(&mut commands.spawn(parts));
                            }
                        }
                        Look::Named(name) => {
                            let name = name.unwrap_or_default();
                            if looks.scene.materials.get(&name).is_some_and(|material| material.opacity < 1.0)
                            {
                                let material = MeshMaterial3d(looks.clear(store, &name));
                                for copy in copies {
                                    let parts = (mesh.clone(), material.clone(), NotShadowCaster);
                                    copy.place(&mut commands.spawn(parts));
                                }
                            } else {
                                let material = MeshMaterial3d(looks.solid(store, &name, along));
                                for copy in copies {
                                    copy.place(&mut commands.spawn((mesh.clone(), material.clone())));
                                }
                            }
                        }
                    }
                }));
            }
        }
        self.remember(object, &copies);
    }

    /// Keeps the shapes of hard things for what is placed after them.
    fn remember(&mut self, object: &Object, copies: &[Placed]) {
        if !matches!(self.kind(object), Kind::Solid | Kind::Tree) {
            return;
        }
        self.hard.extend(copies.iter().filter_map(|copy| {
            Some((copy.form.clone()?, copy.place, copy.loose.as_ref().map(|loose| loose.body)))
        }));
    }

    /// Brings back loose things that were pushed through the ground, as happens
    /// to small ones that start in a narrow gap. Says whether there were any.
    fn dig_out(&mut self) -> bool {
        let Some(soil) = &self.soil else { return false };
        let mut any = false;
        for (form, place, body) in &self.hard {
            let Some(body) = body else { continue };
            let at = self.physics.body(*body).translation();
            let half = span(&form.shape.outline).min_element() * place.scale.x / 2.0;
            let place =
                Transform { translation: at, rotation: *self.physics.body(*body).rotation(), ..*place };
            let is_under =
                |&end: &Vec3| fit::above(soil, place.transform_point(end)).is_some_and(|up| up < 0.01);
            if form.shape.outline.iter().all(is_under) {
                any = true;
                let middle = self.inside.map_or(Vec3::ZERO, |inside| (inside.low + inside.high) / 2.0);
                let at = at + (middle - at).with_y(0.0).normalize_or_zero() * 0.15;
                let up = soil.height(at.x, at.z) + 2.0 * half + 0.05;
                let body = self.physics.body_mut(*body);
                body.set_translation(at.with_y(up), true);
                body.set_linvel(Vec3::ZERO, true);
                body.set_angvel(Vec3::ZERO, true);
            }
        }
        any
    }

    /// Finds out where all hard things are, now that the loose ones have fallen.
    fn look_again(&mut self) {
        let physics = &self.physics;
        let now: Vec<_> = self
            .hard
            .drain(..)
            .map(|(form, mut place, loose)| {
                if let Some(body) = loose.map(|body| physics.body(body)) {
                    (place.translation, place.rotation) = (body.translation(), *body.rotation());
                }
                (form, place)
            })
            .collect();
        self.shells =
            check::all_at_once(now, |(form, place)| form.shells(place)).into_iter().flatten().collect();
    }

    /// What says which one the first copy of an object is.
    fn tag(&self, object: &Object) -> Tag {
        let index = self.scene.objects.iter().position(|one| std::ptr::eq(one, object)).unwrap_or(0);
        // Objects that share a name count on.
        let before = self.scene.objects[..index].iter().filter(|one| one.name == object.name).count();
        Tag {
            object: index,
            nth: 0,
            part_of: match object.shape {
                Shape::Model { .. } => None,
                _ if object.scatter.is_some() || object.roam.is_some() => None,
                _ => object.material.as_deref().map(Into::into),
            },
            name: object.name.as_str().into(),
            copy: before + 1,
            kind: self.kind(object),
        }
    }

    fn copies(&self, object: &Object, places: Vec<Place>) -> Vec<Placed> {
        let tag = self.tag(object);
        let copy = |(i, Place { at, part, form })| Placed {
            tag: Tag { copy: tag.copy + i, nth: i, ..tag.clone() },
            place: at,
            part,
            carrier: None,
            loose: None,
            afloat: None,
            form,
            table: None,
        };
        places.into_iter().enumerate().map(copy).collect()
    }

    /// Lets animals go in the tank, without the first `there`, which are in it
    /// already.
    fn set_free(&mut self, commands: &mut Commands, object: &Object, places: Vec<Place>, there: usize) {
        let Some(roam) = &object.roam else { return };
        let tag = self.tag(object);
        let seed = object.scatter.as_ref().map_or(0, |scatter| scatter.seed);
        let nest = roam.life.as_ref().and_then(|life| life.nest.as_ref()).and_then(|nest| {
            let home = self.scene.objects.iter().find(|other| other.name == *nest)?;
            let (x, z) = (home.position.x, home.position.z);
            Some(Vec3::new(x, home.position.y + self.height(home, x, z), z))
        });
        let homes = self.homes(roam);
        // Those that are not born yet have a place as well.
        let (first, all) = (places.len(), object.room());
        let is_first =
            |i: usize| i < first && there == 0 || there > 0 && (i - there) * all < (all - there) * first;
        let mut around =
            Around { physics: &mut self.physics, soil: self.soil.as_ref(), pool: &mut self.pool };
        let mut copies = Vec::new();
        let given = places.iter().map(|place| (place.at, place.part.clone())).cycle().take(all.max(first));
        for (i, (at, part)) in given.enumerate().skip(there) {
            let size = match &object.shape {
                Shape::Model { file, .. } => self
                    .models
                    .contours(file)
                    .and_then(|pieces| pieces.get(part.as_deref().unwrap_or_default()))
                    .map_or(Vec3::splat(0.2), |shape| shape.size),
                _ => Vec3::splat(0.2),
            };
            let seed = seed.wrapping_add(i as u32 * 977);
            let mut roamer = Roamer::new(roam, size * at.scale, &mut around, seed).named(&object.name);
            roamer.knows(|name| {
                let still = |other: &&Object| other.name == name && other.roam.is_none();
                let other = self.scene.objects.iter().find(still)?;
                let wide = match &other.shape {
                    Shape::Model { file, parts, .. } => self
                        .models
                        .contours(file)
                        .and_then(|pieces| pieces.get(parts.first().map_or("", String::as_str)))
                        .map_or(0.0, |shape| shape.size.x.min(shape.size.z)),
                    _ => 0.0,
                };
                Some((other.position, wide * Vec3::from(other.scale).max_element() * 0.5))
            });
            let mut living = roam.life.as_ref().map(|life| Living::new(life, nest, homes.clone(), seed));
            if let (Some(living), Some(life)) = (&living, &roam.life) {
                roamer.grow(around.physics, living.size(life));
                if life.dead {
                    // It lies where the scene has it, and turned like that.
                    let middle = at.translation + Vec3::Y * roamer.sits();
                    around.physics.body_mut(roamer.body).set_translation(middle, true);
                    roamer.facing = turned(object.rotation);
                }
            }
            if !is_first(i) {
                living = living.map(Living::unborn);
                roamer.leave(around.physics);
            }
            around.physics.step(animals::MOMENT);
            let start = roamer.shown(around.physics, Transform::default(), 1.0);
            let parts = (PartOfScene, roamer, start, Visibility::default(), Model::default());
            let carrier = commands.spawn(parts).id();
            if let Some(living) = living {
                commands.entity(carrier).insert(living);
            }
            // It turns to face its way, so only the object's own rotation stays.
            let place = Transform { translation: Vec3::ZERO, rotation: turned(object.rotation), ..at };
            let tag = Tag { copy: tag.copy + i, nth: i, ..tag.clone() };
            copies.push(Placed {
                tag,
                place,
                part,
                carrier: Some(carrier),
                loose: None,
                afloat: None,
                form: None,
                table: None,
            });
        }
        self.show_eggs(object, &copies);
        self.show(object, copies);
    }

    /// Where the objects stand at which such an animal lays its eggs.
    fn homes(&self, roam: &Roam) -> Vec<(Vec3, f32)> {
        let Some(born) = roam.life.as_ref().and_then(|life| life.born.as_ref()) else { return Vec::new() };
        let still = self.scene.objects.iter().filter(|one| one.name == *born && one.roam.is_none());
        let home = |one: &Object| {
            let (x, z) = (one.position.x, one.position.z);
            let part = match &one.shape {
                Shape::Model { parts, .. } => parts.first().map(String::as_str),
                _ => None,
            };
            let wide = self.size_of(one, part).xz().min_element() * Vec3::from(one.scale).max_element() * 0.5;
            (Vec3::new(x, one.position.y + self.height(one, x, z), z), wide)
        };
        still.map(home).collect()
    }

    /// An egg for each of these animals, for when it is in one.
    fn show_eggs(&mut self, object: &Object, copies: &[Placed]) {
        let lays = |one: &&Object| {
            let life = one.roam.as_ref().and_then(|roam| roam.life.as_ref());
            life.is_some_and(|life| {
                life.born.is_some() && life.eggs.hatches.as_ref().unwrap_or(&one.name) == &object.name
            })
        };
        let Some(mother) = self.scene.objects.iter().find(lays) else { return };
        let Some(life) = mother.roam.as_ref().and_then(|roam| roam.life.clone()) else { return };
        let size = self.size_of(mother, None) * Vec3::from(mother.scale);
        let long = life::egg_size(&life) * size.z;
        let thick = long * life.eggs.thick;
        let owners: Vec<_> = copies.iter().filter_map(|copy| copy.carrier).collect();
        self.steps.push(Box::new(move |commands, store, _| {
            let ball = Sphere::new(0.5).mesh().ico(3).unwrap_or_else(|_| Cuboid::default().into());
            let mesh = store.meshes.add(ball);
            let [red, green, blue] = life.eggs.color;
            let clear = life.eggs.clear;
            let look = store.plain.add(StandardMaterial {
                base_color: Color::srgba(red, green, blue, if clear { 0.45 } else { 1.0 }),
                alpha_mode: if clear { AlphaMode::Blend } else { AlphaMode::Opaque },
                perceptual_roughness: if clear { 0.12 } else { 0.55 },
                ..default()
            });
            // Clear things are not drawn under water, so what is inside of a
            // clear egg is a body of its own.
            let core = clear.then(|| {
                let dark = Color::srgb(red * 0.3, green * 0.3, blue * 0.3);
                store.plain.add(StandardMaterial { base_color: dark, perceptual_roughness: 0.5, ..default() })
            });
            for of in owners {
                let pod = Pod { of, size: Vec3::new(thick, thick, long), there: 0.0 };
                let parts = (PartOfScene, pod, Mesh3d(mesh.clone()), MeshMaterial3d(look.clone()));
                let mut egg =
                    commands.spawn((parts, Transform::from_scale(Vec3::splat(1e-4)), Visibility::Hidden));
                if let Some(core) = &core {
                    let place = Transform::from_scale(Vec3::splat(0.5));
                    egg.with_child((Mesh3d(mesh.clone()), MeshMaterial3d(core.clone()), place));
                }
            }
        }));
    }

    /// How large a model is before it is scaled.
    fn size_of(&self, object: &Object, part: Option<&str>) -> Vec3 {
        let Shape::Model { file, .. } = &object.shape else { return Vec3::splat(0.2) };
        self.contour(file, part).map_or(Vec3::splat(0.2), |shape| shape.size)
    }

    /// Finds the places on each copy where animals can eat.
    fn lay_tables(&mut self, object: &Object, copies: &mut [Placed]) {
        let (Some(food), Shape::Model { file, .. }) = (&object.food, &object.shape) else { return };
        let Some(contours) = self.models.contours(file) else { return };
        let flowers = if food.kind == "nectar" {
            let sheets = contours.iter().map(|(name, one)| (name.clone(), one.sheets.clone())).collect();
            library::flowers(file, &sheets)
        } else {
            BTreeMap::new()
        };
        for (i, copy) in copies.iter_mut().enumerate() {
            let name = copy.part.as_deref().unwrap_or_default();
            let Some(shape) = contours.get(name) else { continue };
            let spots = flowers.get(name).cloned().filter(|spots| !spots.is_empty());
            let spots = spots.unwrap_or_else(|| tops(&shape.sheets));
            let wide = shape.size.xz().min_element() * copy.place.scale.x / 2.0;
            let seed = object.scatter.as_ref().map_or(7, |scatter| scatter.seed) * 131 + i as u32;
            copy.table = Some(Table::new(food, spots, wide, copy.place.scale, seed));
        }
    }

    /// Bodies for pieces of model files. Leaves have none.
    fn add_model_bodies(&mut self, object: &Object, copies: &mut [Placed]) {
        let Shape::Model { file, .. } = &object.shape else { return };
        for copy in copies.iter_mut().filter(|copy| copy.carrier.is_none()) {
            let name = copy.part.as_deref().unwrap_or_default();
            let piece = self.models.pieces(file).and_then(|pieces| pieces.get(name));
            let Some(shape) = self.contour(file, Some(name)).cloned() else { continue };
            if object.floats {
                let reach = shape.size.xz().max_element() * copy.place.scale.x / 2.0;
                let room = self
                    .known_drifts
                    .next()
                    .unwrap_or_else(|| copy.form.as_ref().map_or(0.3, |form| self.drift(form, copy.place)));
                self.drifts.push(room);
                copy.afloat = Some([reach, room]);
                continue;
            }
            let real =
                |sheet: &Sheet| sheet.points.iter().map(|&at| copy.place.transform_point(at)).collect();
            match piece.map(|piece| piece.body) {
                // Leaves aren't bodies, and what only covers the ground, such as
                // clover, is walked through. Moss is walked on, and feet sink
                // into it a little.
                Some(Body::Soft) => {
                    let area: f32 = shape.sheets.iter().map(Sheet::area).sum();
                    let is_low = shape.size.y * copy.place.scale.y <= COVER;
                    if !object.loose && is_low && area > shape.size.x * shape.size.z * CUSHION {
                        let foot = Vec3::Y * piece.map_or(0.0, |piece| piece.low.y);
                        let sink = |at: Vec3| foot + (at - foot) * Vec3::new(0.94, 0.88, 0.94);
                        let points: Vec<_> =
                            shape.outline.iter().map(|&at| copy.place.transform_point(sink(at))).collect();
                        self.physics.add_lump(&points);
                    } else {
                        // Animals push the leaves aside, but nobody sits in them.
                        for leaves in shape.sheets.iter().filter(|sheet| sheet.mask.is_some()) {
                            let samples = leaves::samples(&leaves.points, &leaves.triangles);
                            self.physics.leaves.add(&samples, copy.place);
                        }
                        // The trunk and branches of a tree with leaves.
                        for wood in shape.sheets.iter().filter(|sheet| sheet.mask.is_none()) {
                            self.physics.add_surface(real(wood), wood.triangles.clone());
                        }
                    }
                }
                _ if object.loose => copy.loose = loose(&mut self.physics, &shape.outline, copy.place),
                // What stays where it is, is there exactly as it looks, so that
                // feet meet what is seen. Of a tree the wood comes first.
                Some(Body::Trunk) => {
                    if let Some(wood) = shape.sheets.first() {
                        self.physics.add_surface(real(wood), wood.triangles.clone());
                    }
                    for leaves in shape.sheets.iter().skip(1) {
                        let samples = leaves::samples(&leaves.points, &leaves.triangles);
                        self.physics.leaves.add(&samples, copy.place);
                    }
                }
                _ => {
                    for sheet in shape.sheets.iter().filter(|sheet| sheet.mask.is_none()) {
                        self.physics.add_surface(real(sheet), sheet.triangles.clone());
                    }
                }
            }
        }
    }

    /// Bodies for shapes that the engine makes itself.
    fn add_bodies<'c>(&mut self, object: &Object, mesh: &Mesh, copies: impl Iterator<Item = &'c mut Placed>) {
        let Some(points) = mesh.attribute(Mesh::ATTRIBUTE_POSITION).and_then(|points| points.as_float3())
        else {
            return;
        };
        let points: Vec<_> = points.iter().copied().map(Vec3::from).collect();
        let is_lump =
            matches!(object.shape, Shape::Sphere { .. } | Shape::Cylinder { .. } | Shape::Rock { .. });
        let outline = if object.loose || is_lump { outline(&points) } else { Vec::new() };
        for copy in copies.filter(|copy| copy.carrier.is_none()) {
            if object.loose {
                copy.loose = loose(&mut self.physics, &outline, copy.place);
                continue;
            }
            match &object.shape {
                Shape::Terrain(_) if self.soil.as_ref().is_some_and(|soil| soil.name == object.name) => {}
                Shape::Box { size } => self.physics.add_box(copy.place, *size / 2.0),
                Shape::Tank { size, thickness, .. } => {
                    // The panes go on outwards, so that nothing can be pushed
                    // through, and up, so that nothing leaps out.
                    const T: f32 = 1.0;
                    let inner = *size / 2.0 - *thickness;
                    let (tall, far) = (size.y, inner + T);
                    for (at, half) in [
                        (Vec3::NEG_Y * T, Vec3::new(far.x + T, T, far.z + T)),
                        (Vec3::new(far.x, tall, 0.0), Vec3::new(T, tall, far.z + T)),
                        (Vec3::new(-far.x, tall, 0.0), Vec3::new(T, tall, far.z + T)),
                        (Vec3::new(0.0, tall, far.z), Vec3::new(far.x + T, tall, T)),
                        (Vec3::new(0.0, tall, -far.z), Vec3::new(far.x + T, tall, T)),
                    ] {
                        self.physics.add_wall(copy.place * Transform::from_translation(at), half);
                    }
                }
                Shape::Sphere { .. } | Shape::Cylinder { .. } | Shape::Rock { .. } => {
                    let points: Vec<_> = outline.iter().map(|&at| copy.place.transform_point(at)).collect();
                    self.physics.add_lump(&points);
                }
                _ => {
                    let corners: Vec<_> = mesh
                        .indices()
                        .map(|list| list.iter().map(|i| i as u32).collect())
                        .unwrap_or_default();
                    let points = points.iter().map(|&at| copy.place.transform_point(at)).collect();
                    self.physics.add_surface(points, corners.as_chunks::<3>().0.to_vec());
                }
            }
        }
    }

    /// Fills the first water of the scene, around everything that is in it.
    fn fill(&mut self, scene: &Scene) {
        let found = filling::running(scene);
        // In a dry tank there is nothing to work out.
        if found.is_none() && !scene.objects.iter().any(|object| matches!(object.shape, Shape::Mister(_))) {
            return;
        }
        let gravity = scene.gravity.max(0.1);
        let basin = match found {
            Some((_, object, water)) => basin_of(object, water, scene.gravity),
            // Without any water there is still a place for fog.
            None => {
                let (middle, size, round) = match (&self.soil, &self.inside) {
                    (Some(soil), _) => soil.room(),
                    (None, Some(inside)) => {
                        ((inside.low + inside.high) / 2.0, inside.high - inside.low, false)
                    }
                    (None, None) => (Vec3::ZERO, Vec3::splat(12.0), false),
                };
                let middle = middle.with_y(self.inside.map_or(0.0, |inside| inside.low.y));
                Basin { middle, size: size.with_y(0.0), round, springs: &[], pump: None, gravity }
            }
        };
        self.pool = Pool::new(&basin, self.soil.as_ref(), stones(&self.physics));
    }

    /// Finds a place for everything `hard`: first what stands exactly somewhere,
    /// then what lies on that, and then scattered stones. And after those for
    /// plants and animals, again the exact ones first.
    fn arrange(&mut self, solids: &mut Solids, hard: bool) -> Vec<(&'a Object, Vec<Place>)> {
        let mut places = Vec::new();
        let scene = self.scene;
        for pass in 0..3 {
            for (i, object) in scene.objects.iter().enumerate() {
                let soft = object.roam.is_some() || matches!(self.kind(object), Kind::Plant | Kind::Floating);
                let turn = match &object.scatter {
                    None if object.on.is_some() || soft => 0,
                    None => 1,
                    Some(_) => 2,
                };
                if turn == pass && soft != hard && object.roam.is_none() {
                    places.push((i, self.places(object, solids)));
                }
            }
        }
        places.sort_by_key(|(i, _)| *i);
        places.into_iter().map(|(i, places)| (&scene.objects[i], places)).collect()
    }

    /// What there is of hard things or of plants, in the order of the scene.
    /// Nothing lies differently because of the water, so that is left out.
    fn parts(&self, hard: bool) -> Vec<&'a Object> {
        let is_soft = |object: &Object| matches!(self.kind(object), Kind::Plant | Kind::Floating);
        let is_there = |object: &&Object| object.roam.is_none() && !matches!(object.shape, Shape::Water(_));
        self.scene.objects.iter().filter(is_there).filter(|object| is_soft(object) != hard).collect()
    }

    /// What the places of all hard things follow from, and those of plants.
    fn keys(&self) -> [Key; 2] {
        let add = |mut key: Key, hard: bool| {
            for object in self.parts(hard) {
                key = key.with(object);
                if let Shape::Model { file, .. } = &object.shape {
                    key = key.file(file);
                }
            }
            key
        };
        // Of a material it only matters whether it is glass.
        let is_clear = |(_, look): &(&String, &scene::Material)| look.opacity < 1.0;
        let clear: BTreeSet<_> = self.scene.materials.iter().filter(is_clear).map(|(name, _)| name).collect();
        let hard = add(Key::default().with((self.scene.gravity, clear)), true);
        [hard.clone(), add(hard, false)]
    }

    /// The places that are known from the last time, unless they are of
    /// something else after all. `whole` is for shapes that others have to mind.
    fn settled(&self, known: &Settled, hard: bool, whole: bool) -> Option<Vec<(&'a Object, Vec<Place>)>> {
        let parts = self.parts(hard);
        if parts.len() != known.places.len() {
            return None;
        }
        let mut found = Vec::with_capacity(parts.len());
        for (object, places) in parts.into_iter().zip(&known.places) {
            let mut forms: HashMap<(Option<&str>, u32), Arc<Form>> = HashMap::new();
            let places = places.iter().map(|(part, version, bits)| {
                let [a, b, c, x, y, z, w, d, e, f] = bits.map(f32::from_bits);
                let at = Transform {
                    translation: Vec3::new(a, b, c),
                    rotation: Quat::from_xyzw(x, y, z, w),
                    scale: Vec3::new(d, e, f),
                };
                let form = version.map(|version| {
                    let make = || {
                        Arc::new(if whole {
                            self.form(object, part.as_deref(), version)
                        } else {
                            Form { version, ..default() }
                        })
                    };
                    forms.entry((part.as_deref(), version)).or_insert_with(make).clone()
                });
                Place { at, part: part.clone(), form }
            });
            found.push((object, places.collect()));
        }
        Some(found)
    }

    /// The bodies of all loose things, in the order in which they were put in.
    fn loose(&self) -> Vec<RigidBodyHandle> {
        self.hard.iter().filter_map(|(_, _, body)| *body).collect()
    }

    /// Where all loose things are now.
    fn rest(&self) -> Vec<[u32; 7]> {
        let where_is = |body| {
            let body = self.physics.body(body);
            let (at, turn) = (body.translation(), body.rotation());
            [at.x, at.y, at.z, turn.x, turn.y, turn.z, turn.w].map(f32::to_bits)
        };
        self.loose().into_iter().map(where_is).collect()
    }

    /// What the checker should take it for.
    fn kind(&self, object: &Object) -> Kind {
        let clear = |name: &String| self.scene.materials.get(name).is_some_and(|m| m.opacity < 1.0);
        if let Some(roam) = &object.roam {
            let water = self.look.water.map_or(f32::MIN, |(top, _)| top.y);
            let wet = roam.within[0].y.max(roam.within[1].y) <= water;
            return if roam.walk || roam.hop.is_some() { Kind::Walker } else { Kind::Free { wet } };
        }
        match &object.shape {
            _ if object.floats => Kind::Floating,
            Shape::Tank { .. } => Kind::Glass,
            _ if object.material.as_ref().is_some_and(clear) => Kind::Glass,
            Shape::Tree(_) => Kind::Tree,
            Shape::Plant(_) => Kind::Plant,
            Shape::Model { file, .. } => {
                let pieces = self.models.pieces(file);
                let any =
                    |body: Body| pieces.is_some_and(|pieces| pieces.values().any(|piece| piece.body == body));
                match () {
                    () if any(Body::Trunk) => Kind::Tree,
                    () if any(Body::Soft) => Kind::Plant,
                    () => Kind::Solid,
                }
            }
            _ => Kind::Solid,
        }
    }

    /// Whether nothing else can be inside of it.
    fn is_solid(&self, object: &Object) -> bool {
        let clear = |name: &String| self.scene.materials.get(name).is_some_and(|m| m.opacity < 1.0);
        if object.material.as_ref().is_some_and(clear) {
            return false;
        }
        match &object.shape {
            Shape::Lathe { outline, .. } => {
                // Something open at the top may hold other things.
                let radius = outline.iter().map(|point| point[0]).fold(0.0, f32::max);
                outline.last().is_none_or(|end| end[0] <= radius * 0.1)
            }
            Shape::Model { file, .. } => self
                .models
                .pieces(file)
                .is_some_and(|pieces| pieces.values().any(|piece| piece.body != Body::Soft)),
            Shape::Box { .. }
            | Shape::Sphere { .. }
            | Shape::Cylinder { .. }
            | Shape::Rock { .. }
            | Shape::Tube { .. }
            | Shape::Tree(_) => true,
            _ => false,
        }
    }

    /// Its real shape: that of a piece of its file, or of one of the versions
    /// that the engine makes.
    fn form(&self, object: &Object, part: Option<&str>, version: u32) -> Form {
        let shape = match &object.shape {
            Shape::Model { file, .. } => self.contour(file, part).cloned().unwrap_or_default(),
            Shape::Tank { .. } | Shape::Terrain(_) | Shape::Water(_) => Arc::default(),
            _ => {
                let made = meshes(object, version, 1, 1.0, None::<fn(Vec3) -> Vec3>);
                Arc::new(Contour::new(made.iter().filter_map(|(mesh, _)| check::sheet(mesh)).collect()))
            }
        };
        // Of a pebble there is less to look at.
        let most = object.scatter.as_ref().map_or(1.0, |scatter| scatter.sizes[1]);
        let is_small = (shape.size * Vec3::from(object.scale)).max_element() * most < 0.4;
        let sheets = shape.sheets.clone();
        let fine = if matches!(self.kind(object), Kind::Plant | Kind::Floating) {
            fit::spots(&sheets, 2400)
        } else {
            Vec::new()
        };
        let (spots, sheets) = match self.kind(object) {
            // Of a tree it is the wood that others have to mind.
            Kind::Tree => {
                let wood: Vec<_> = sheets.into_iter().filter(Sheet::is_closed).collect();
                (fit::spots(&wood, 600), wood)
            }
            Kind::Solid => (fit::spots(&sheets, if is_small { 150 } else { 600 }), sheets),
            _ => (fit::spots(&sheets, 300), Vec::new()),
        };
        let cushion = self.kind(object) == Kind::Plant && fit::is_cushion(&fine, Vec3::Y);
        Form { version, shape, sheets, spots, fine, small: is_small, cushion }
    }

    /// How far something can drift on the water without touching anything.
    fn drift(&self, form: &Form, home: Transform) -> f32 {
        let is_clear = |far: f32| {
            (0..8).all(|i| {
                let mut at = home;
                at.translation +=
                    Quat::from_rotation_y(i as f32 * std::f32::consts::FRAC_PI_4) * Vec3::X * far;
                self.trouble(form, &at, true) <= 0.0
            })
        };
        [0.3, 0.2, 0.12, 0.06].into_iter().find(|&far| is_clear(far)).unwrap_or(0.0)
    }

    /// How wrong a plant is in this place, looked at closely.
    fn trouble(&self, form: &Form, at: &Transform, floats: bool) -> f32 {
        let place = at.compute_affine();
        let look = |spots: &[Spot], up: f32| {
            let mut spots = fit::moved(spots, &place);
            spots.iter_mut().for_each(|spot| spot.at.y += up);
            let plant = Rooted::new(&place, &spots);
            self.near(&spots).plant_trouble(&spots, &plant, form.cushion, floats)
        };
        let wrong = look(&form.spots, 0.0);
        // Most places are ruled out by a few spots already.
        if wrong > 0.0 {
            wrong
        } else if floats {
            // It goes up and down with the water.
            look(&form.fine, 0.0) + look(&form.fine, -0.05) + look(&form.fine, 0.05)
        } else {
            look(&form.fine, 0.0)
        }
    }

    /// What is around some spots.
    fn near(&self, spots: &[Spot]) -> Near<'_> {
        let (low, high) = fit::bounds(spots);
        let shells = self.shells.iter().filter(|shell| shell.near(low, high, 0.3)).collect();
        Near { soil: self.soil.as_ref(), inside: self.inside, shells }
    }

    /// Lowers something hard until it lies on what is below it, and tips it or
    /// lets it into the ground a little if a side of it hangs in the air. Says
    /// whether it lies well then.
    fn lie(&self, form: &Form, at: &mut Transform, is_tree: bool, exact: bool) -> bool {
        let lowered = |mut at: Transform| {
            let spots = fit::moved(&form.spots, &at.compute_affine());
            let near = self.near(&spots);
            let touches = spots.iter().any(|spot| near.gap(spot.at, 0.5) < 0.3 * TOUCH);
            let fall = spots.iter().map(|spot| near.drop(spot.at)).fold(f32::MAX, f32::min);
            if !touches && fall < f32::MAX {
                at.translation.y -= fall + 0.01;
            }
            at
        };
        if form.spots.is_empty() {
            return true;
        }
        *at = lowered(*at);
        // Nothing is let in deeper than the bottom of the tank.
        let above_floor = |at: &mut Transform| {
            let lowest =
                form.shape.outline.iter().map(|&end| at.transform_point(end).y).fold(f32::MAX, f32::min);
            if let Some(inside) = self.inside.filter(|inside| inside.holds(at.translation)) {
                at.translation.y += (inside.low.y + 0.004 - lowest).max(0.0);
            }
        };
        above_floor(at);
        if is_tree {
            return true;
        }
        let wrong = |at: &Transform| {
            let spots = fit::moved(&form.spots, &at.compute_affine());
            let found = self.near(&spots).hanging(&spots);
            // Stricter than the checker, which looks at more spots.
            (found.part - 0.24).max(0.0) + if found.topples { 0.2 } else { 0.0 }
        };
        let mut best = (wrong(at), *at);
        if best.0 == 0.0 {
            return true;
        }
        let planned = at.rotation;
        // Like a plank with one end in the air, it tips until that end lies on
        // something too.
        for _ in 0..4 {
            // Further than this it would no longer be what was planned.
            let Some(tipped) = self.tip(form, at).filter(|it| it.rotation.angle_between(planned) < 0.25)
            else {
                break;
            };
            *at = tipped;
            best = (wrong(at), *at);
            if best.0 == 0.0 {
                return true;
            }
        }
        // A scattered one had better try another place.
        if !exact {
            return false;
        }
        let tall = span(&form.shape.outline).y * at.scale.y;
        for (degrees, sink) in
            [(5.0, 0.0), (0.0, 0.08), (10.0, 0.0), (10.0, 0.08), (15.0, 0.05), (15.0, 0.15)]
        {
            for i in 0..8 {
                let axis = Quat::from_rotation_y(i as f32 * std::f32::consts::FRAC_PI_4) * Vec3::X;
                let mut tipped = *at;
                tipped.rotation = Quat::from_axis_angle(axis, f32::to_radians(degrees)) * at.rotation;
                tipped.translation.y -= sink * tall;
                let mut tipped = lowered(tipped);
                above_floor(&mut tipped);
                let found = wrong(&tipped);
                if found < best.0 - 0.01 {
                    best = (found, tipped);
                }
            }
            if best.0 == 0.0 {
                break;
            }
        }
        *at = best.1;
        best.0 == 0.0
    }

    /// Turns something that would fall over around where it is held, until it
    /// touches something on the other side.
    fn tip(&self, form: &Form, at: &Transform) -> Option<Transform> {
        let spots = fit::moved(&form.spots, &at.compute_affine());
        let (low, high) = fit::bounds(&spots);
        let shells = self.shells.iter().filter(|shell| shell.near(low, high, 1.5)).collect();
        let near = Near { soil: self.soil.as_ref(), inside: self.inside, shells };
        let found = near.hanging(&spots);
        let (held, middle) = found.held.filter(|_| found.topples)?;
        let way = (middle - held).with_y(0.0).try_normalize()?;
        let axis = Vec3::Y.cross(way);
        // Only what is on the way down can meet something new.
        let falling: Vec<_> =
            spots.iter().map(|spot| spot.at - held).filter(|off| off.dot(way) > 0.1).collect();
        let meets = |angle: f32| {
            let turn = Quat::from_axis_angle(axis, angle);
            falling
                .iter()
                .any(|&off| near.gap(held + off, 0.5) > 0.0 && near.gap(held + turn * off, 0.5) < -0.005)
        };
        let step = 0.01;
        let (mut free, mut met) = (0.0, (1..50).map(|i| i as f32 * step).find(|&angle| meets(angle))?);
        free = f32::max(free, met - step);
        for _ in 0..5 {
            let half = (free + met) / 2.0;
            if meets(half) { met = half } else { free = half }
        }
        let turn = Quat::from_axis_angle(axis, met);
        let mut tipped = *at;
        tipped.rotation = turn * at.rotation;
        tipped.translation = held + turn * (at.translation - held);
        (met > 0.002).then_some(tipped)
    }

    /// Those of some plants that find a place where they are. What lies on the
    /// ground is fitted to it first, and `over` gets how far each stuck out
    /// before and after that.
    fn stand_all(
        &self,
        object: &Object,
        tries: Vec<(Transform, Option<String>, Arc<Form>)>,
        over: &mut Vec<(f32, f32)>,
    ) -> Vec<Place> {
        // Leaves can bend over an edge, but not a whole cushion of moss.
        let has_ground = object.on.as_deref().is_some_and(|name| self.grounds.contains_key(name));
        let fits = has_ground && !object.floats && object.scatter.as_ref().is_some_and(|scatter| scatter.lie);
        let seen = |x: f32, z: f32| self.seen_height(object, x, z);
        let found = check::all_at_once(tries, |(mut at, part, form)| {
            let points = &form.shape.points;
            let hung = if fits { lie::gap(points, at, seen) } else { 0.0 };
            if fits {
                at = lie::lie(points, at, object.position.y, seen)?;
            }
            let at = self.stand(object, &form, at)?;
            // The glass or a stone may have pushed it to where the ground is different.
            let now = if fits { lie::gap(points, at, seen) } else { 0.0 };
            (now <= 0.06).then(|| (Place { at, part, form: Some(form) }, (hung, now)))
        });
        let (places, gaps): (Vec<_>, Vec<_>) = found.into_iter().flatten().unzip();
        if fits {
            over.extend(gaps);
        }
        places
    }

    /// Finds how a plant can stand near a place without a leaf in a stone or in
    /// the ground, or a root in the air. A scattered one is turned and leaned
    /// with the slope, one with a place of its own is also moved a little, and
    /// if nothing else helps grows less long.
    fn stand(&self, object: &Object, form: &Form, first: Transform) -> Option<Transform> {
        if form.spots.is_empty() {
            return Some(first);
        }
        let exact = object.scatter.is_none();
        // Hanging or growing on something other than the ground.
        let is_held = object.on.is_none() && !object.floats;
        let slope = |at: Vec3| {
            let step = 0.12;
            let up = |x: f32, z: f32| self.height(object, at.x + x, at.z + z);
            Vec3::new(up(-step, 0.0) - up(step, 0.0), 2.0 * step, up(0.0, -step) - up(0.0, step)).normalize()
        };
        let mut best = (f32::MAX, first);
        let sizes: &[f32] = if exact && is_held { &[1.0, 0.85, 0.7, 0.55] } else { &[1.0] };
        let ways = if exact { 41 } else { 1 };
        // What hangs somewhere can also hang a little higher or lower.
        let ups: &[f32] = if exact && is_held { &[0.0, 0.25, -0.25] } else { &[0.0] };
        let tries = sizes
            .iter()
            .flat_map(|&size| ups.iter().flat_map(move |&up| (0..ways).map(move |way| (size, up, way))));
        for (size, up, way) in tries {
            let mut base = first;
            base.translation.y += up;
            if way > 0 {
                let far = [0.1, 0.25, 0.5, 0.8, 1.1][(way - 1) / 8];
                base.translation += (Quat::from_rotation_y((way % 8) as f32 * 0.785) * Vec3::X) * far;
                base.translation.y += self.height(object, base.translation.x, base.translation.z)
                    - self.height(object, first.translation.x, first.translation.z);
            }
            base.scale *= size;
            let leans: &[f32] =
                if object.floats || is_held || form.cushion { &[0.0] } else { &[0.0, 0.5, 1.0] };
            for &lean in leans {
                let lean =
                    Quat::IDENTITY.slerp(Quat::from_rotation_arc(Vec3::Y, slope(base.translation)), lean);
                for turn in if form.cushion { &[0.0][..] } else { &[0.0, 1.571, 3.142, 4.712] } {
                    let mut at = base;
                    at.rotation = lean * Quat::from_rotation_y(*turn) * base.rotation;
                    self.clear_of_glass(&form.shape.outline, &mut at);
                    if !object.floats {
                        let spots = fit::moved(&form.spots, &at.compute_affine());
                        let near = self.near(&spots);
                        let plant = Rooted::new(&at.compute_affine(), &spots);
                        let (gap, root) = near.root_gap(&spots, &plant, form.cushion);
                        let by = if is_held && gap > 0.2 * TOUCH {
                            let held = near.shells.iter().filter_map(|shell| shell.nearest(root, 1.0));
                            held.min_by(|a, b| a.0.total_cmp(&b.0)).map_or(Vec3::ZERO, |(_, on)| on - root)
                        } else if gap > 0.2 * TOUCH && gap < 0.5 {
                            Vec3::NEG_Y * (gap + 0.005)
                        } else {
                            Vec3::ZERO
                        };
                        at.translation += by;
                        self.clear_of_glass(&form.shape.outline, &mut at);
                    }
                    let wrong = self.trouble(form, &at, object.floats);
                    if wrong <= 0.0 {
                        return Some(at);
                    }
                    if wrong < best.0 {
                        best = (wrong, at);
                    }
                }
            }
        }
        exact.then_some(best.1)
    }

    /// The solid bodies of something. A bent branch is several, and of a tree
    /// it is the foot.
    fn bodies(
        &self,
        object: &Object,
        shape: &Contour,
        part: Option<&str>,
        at: Transform,
    ) -> Vec<solids::Body> {
        let is_tree = match &object.shape {
            Shape::Tree(_) => true,
            Shape::Model { file, .. } => self
                .models
                .pieces(file)
                .and_then(|pieces| pieces.get(part.unwrap_or_default()))
                .is_some_and(|piece| piece.body == Body::Trunk),
            _ => false,
        };
        let around = |outline: &[Vec3]| solids::Body::around(&object.name, outline, at);
        if is_tree {
            return around(&shape.foot).into_iter().collect();
        }
        if let Shape::Tube { path, .. } = &object.shape {
            let near = |at: Vec3, end: Vec3| at.distance_squared(end);
            return path
                .windows(2)
                .filter_map(|ends| {
                    let long = ends[0].distance_squared(ends[1]) * 1.1;
                    let part: Vec<_> = shape
                        .points
                        .iter()
                        .copied()
                        .filter(|&at| near(at, ends[0]) < long && near(at, ends[1]) < long)
                        .collect();
                    around(&outline(&part))
                })
                .collect();
        }
        around(&shape.outline).into_iter().collect()
    }

    /// Moves something in from the glass, and makes it smaller only if there is
    /// no room for it.
    fn clear_of_glass(&self, ends: &[Vec3], at: &mut Transform) {
        let Some(inside) = self.inside.filter(|inside| inside.holds(at.translation)) else { return };
        let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for &point in ends {
            let point = at.transform_point(point);
            (low, high) = (low.min(point), high.max(point));
        }
        let (way, smaller) = inside.push_in(low, high);
        if smaller < 1.0 {
            at.scale *= smaller * 0.99;
        }
        at.translation += way;
    }

    /// Moves something out of the glass and out of what is solid. Says whether
    /// it then has a place.
    fn settle(
        &self,
        object: &Object,
        shape: &Contour,
        part: Option<&str>,
        at: &mut Transform,
        solids: &mut Solids,
        solid: bool,
    ) -> bool {
        // Outside of a tank nothing has to give way.
        if self.inside.is_some_and(|inside| !inside.holds(at.translation)) {
            return true;
        }
        if shape.points.is_empty() || object.roam.is_some() {
            return true;
        }
        for _ in 0..3 {
            self.clear_of_glass(&shape.outline, at);
        }
        let exact = object.scatter.is_none();
        if !solid {
            return true;
        }
        let mut bodies = self.bodies(object, shape, part, *at);
        let narrow = bodies.iter().map(solids::Body::narrow).fold(f32::MAX, f32::min);
        // Stones lean on each other, so a little is fine.
        let enough = (narrow * 0.07).min(0.05);
        // Without a tank, what has a place of its own is put together on purpose,
        // like the lid of a jar or the arm of a cactus.
        let is_free = exact && self.inside.is_none();
        for turn in 0..if is_free { 0 } else { 24 } {
            let deepest = bodies
                .iter()
                .filter_map(|body| solids.overlap(body))
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .filter(|found| found.0 > enough);
            let Some((deep, way, other)) = deepest else { break };
            if !exact {
                return false;
            }
            if turn == 23 {
                eprintln!(
                    "@problem \"{}\" is {:.1} cm inside \"{other}\", and there is no room to move it out.",
                    object.name,
                    deep * 10.0
                );
                break;
            }
            let aside = way.with_y(0.0).try_normalize().unwrap_or(Vec3::X) * (deep - enough * 0.5);
            let before = at.translation;
            at.translation += aside;
            self.clear_of_glass(&shape.outline, at);
            let moved = at.translation - before;
            bodies.iter_mut().for_each(|body| body.shift(moved));
        }
        // Loose things only lie there for now.
        if !object.loose {
            bodies.into_iter().for_each(|body| solids.add(body));
        }
        true
    }

    fn height(&self, object: &Object, x: f32, z: f32) -> f32 {
        let ground = object.on.as_deref().and_then(|name| self.grounds.get(name));
        ground.map_or(0.0, |(terrain, at)| at.y + shapes::ground_height(terrain, x - at.x, z - at.z))
    }

    /// The height of the ground as it is drawn, where edges are rounder, or
    /// nothing where a stream runs.
    fn seen_height(&self, object: &Object, x: f32, z: f32) -> Option<f32> {
        if let Some(soil) = self.soil.as_ref().filter(|soil| object.on.as_ref() == Some(&soil.name)) {
            return (!soil.is_bed(x, z)).then(|| soil.height(x, z));
        }
        let ground = object.on.as_deref().and_then(|name| self.grounds.get(name));
        let wet = ground.is_some_and(|(land, at)| shapes::in_stream(land, x - at.x, z - at.z));
        (!wet).then(|| self.height(object, x, z))
    }

    /// Where the ground is around something, seen from that thing itself.
    fn ground_beside<'b>(&'b self, object: &'b Object, place: Transform) -> impl Fn(Vec3) -> Vec3 + 'b {
        move |at| {
            if object.on.is_none() {
                return at.with_y(0.0);
            }
            let there = place.transform_point(at);
            let ground = there.with_y(self.height(object, there.x, there.z));
            place.compute_affine().inverse().transform_point3(ground)
        }
    }

    /// Where each copy goes, clear of what is already there.
    fn places(&mut self, object: &Object, solids: &mut Solids) -> Vec<Place> {
        let rotation = turned(object.rotation);
        let scale = Vec3::from(object.scale);
        let mut names = Vec::new();
        if let Shape::Model { file, parts, .. } = &object.shape {
            names.clone_from(parts);
            if names.is_empty() {
                names.extend(self.models.pieces(file).into_iter().flat_map(|pieces| pieces.keys().cloned()));
            }
        }
        let kind = self.kind(object);
        let soft = object.roam.is_none() && matches!(kind, Kind::Plant | Kind::Floating);
        let hard = object.roam.is_none() && matches!(kind, Kind::Solid | Kind::Tree);
        let solid = self.is_solid(object);
        let Some(scatter) = &object.scatter else {
            let at = object.position + Vec3::Y * self.height(object, object.position.x, object.position.z);
            let part = names.first().cloned();
            let mut at = Transform { translation: at, rotation, scale };
            let form = Arc::new(self.form(object, part.as_deref(), 0));
            if soft {
                at = self.stand(object, &form, at).unwrap_or(at);
            } else {
                let is_inside = self.inside.is_some_and(|inside| inside.holds(at.translation));
                if hard && !object.loose && (object.on.is_some() || is_inside) {
                    self.lie(&form, &mut at, kind == Kind::Tree, true);
                }
                self.settle(object, &form.shape, part.as_deref(), &mut at, solids, solid);
                if hard {
                    self.shells.extend(form.shells(at));
                }
            }
            return vec![Place { at, part, form: Some(form) }];
        };
        // Pieces of a file, or the versions that `spawn` makes in turn.
        let forms: Vec<_> = if !names.is_empty() {
            names.iter().map(|name| Arc::new(self.form(object, Some(name), 0))).collect()
        } else if matches!(object.shape, Shape::Model { .. }) {
            Vec::new()
        } else {
            let versions = if has_seed(&object.shape) { scatter.count.clamp(1, 4) as u32 } else { 1 };
            (0..versions).map(|version| Arc::new(self.form(object, None, version))).collect()
        };
        let mut random = Random::new(scatter.seed);
        let mut places = Vec::with_capacity(scatter.count);
        // How many plants look for a place at the same time.
        const TOGETHER: usize = 48;
        let mut tries = Vec::new();
        let mut over = Vec::new();
        for _ in 0..scatter.count * 20 {
            if places.len() == scatter.count {
                break;
            }
            let (u, v) = (random.between(-1.0, 1.0), random.between(-1.0, 1.0));
            let x = object.position.x + u * scatter.area[0] / 2.0;
            let z = object.position.z + v * scatter.area[1] / 2.0;
            let y = self.height(object, x, z);
            let outside = scatter.round && u * u + v * v > 1.0;
            if outside || scatter.heights.is_some_and(|[low, high]| y < low || y > high) {
                continue;
            }
            let ground = object.on.as_deref().and_then(|name| self.grounds.get(name));
            let is_plant = match &object.shape {
                Shape::Model { file, .. } => {
                    let pieces = self.models.pieces(file);
                    pieces.is_some_and(|pieces| pieces.values().any(|piece| piece.body == Body::Soft))
                }
                shape => matches!(shape, Shape::Plant(_) | Shape::Tree(_)),
            };
            if is_plant && ground.is_some_and(|(land, at)| shapes::in_stream(land, x - at.x, z - at.z)) {
                continue;
            }
            let which = (random.unit() * names.len() as f32) as usize;
            let part = names.get(which).cloned();
            let scale = scale * random.between(scatter.sizes[0], scatter.sizes[1]);
            let translation = Vec3::new(x, y + object.position.y, z);
            let lean = scatter.tilt.to_radians();
            let mut turned = Quat::from_rotation_x(random.between(-lean, lean))
                * Quat::from_rotation_z(random.between(-lean, lean))
                * Quat::from_rotation_y(random.between(0.0, std::f32::consts::TAU));
            if scatter.lie {
                let step = 0.08;
                let up = Vec3::new(
                    self.height(object, x - step, z) - self.height(object, x + step, z),
                    2.0 * step,
                    self.height(object, x, z - step) - self.height(object, x, z + step),
                );
                turned = Quat::from_rotation_arc(Vec3::Y, up.normalize()) * turned;
            }
            let mut at = Transform { translation, rotation: turned * rotation, scale };
            let form = if names.is_empty() {
                forms.get((places.len() + tries.len()) % forms.len().max(1))
            } else {
                forms.get(which)
            };
            let Some(form) = form.cloned() else {
                places.push(Place { at, part, form: None });
                continue;
            };
            if soft {
                tries.push((at, part, form));
                // Plants don't mind each other, so many look for a place at once.
                if tries.len() == TOGETHER {
                    places.extend(self.stand_all(object, std::mem::take(&mut tries), &mut over));
                    places.truncate(scatter.count);
                    over.truncate(scatter.count);
                }
                continue;
            }
            let lies = !hard
                || object.loose
                || object.on.is_none()
                || self.lie(&form, &mut at, kind == Kind::Tree, false);
            if lies && self.settle(object, &form.shape, part.as_deref(), &mut at, solids, solid) {
                // Pebbles only have to mind each other's outline, which `solids` has.
                if hard && !object.loose && !form.small {
                    self.shells.extend(form.shells(at));
                }
                places.push(Place { at, part, form: Some(form) });
            }
        }
        places.extend(self.stand_all(object, tries, &mut over));
        places.truncate(scatter.count);
        over.truncate(scatter.count);
        if crate::times::wanted() && !over.is_empty() {
            let worst = |over: &mut dyn Iterator<Item = f32>| over.fold(0.0, f32::max) * 100.0;
            eprintln!(
                "@time {} of \"{}\" lie on the ground: {} stuck out more than 1 cm, at most {:.0} mm, and now at most {:.1} mm",
                over.len(),
                object.name,
                over.iter().filter(|over| over.0 > 0.1).count(),
                worst(&mut over.iter().map(|over| over.0)),
                worst(&mut over.iter().map(|over| over.1)),
            );
        }
        places
    }
}

impl Looks<'_> {
    /// `along` makes a scanned surface follow a branch, as bark does.
    fn solid(&mut self, store: &mut Store, name: &str, along: bool) -> Handle<SurfaceMaterial> {
        let (key, from) = ((name.to_string(), along), self.about(name));
        let (scene, look) = (self.scene, &self.look);
        self.shelf.solid(key, from, || Self::make_solid(scene, look, store, name, along))
    }

    /// Everything that a material is made from.
    fn about(&self, name: &str) -> String {
        format!("{:?} {:?}", self.scene.materials.get(name), self.look.water)
    }

    fn make_solid(
        scene: &Scene,
        look: &SceneLook,
        store: &mut Store,
        name: &str,
        along: bool,
    ) -> Handle<SurfaceMaterial> {
        let material = scene.materials.get(name).cloned().unwrap_or_default();
        let mut settings = look.settings();
        if let Some(detail) = &material.detail {
            settings.vary = detail.color.0.to_vec4().truncate().extend(detail.amount);
            settings.pattern =
                (Vec3::ONE / (detail.stretch * detail.size).max(Vec3::splat(0.001))).extend(detail.bump);
        }
        if let Some(cover) = &material.cover {
            settings.cover = cover.color.0.to_vec4().truncate().extend(cover.amount);
        }
        let scan = |texture: &Texture, along: bool| {
            Vec4::new(1.0 / texture.size.max(0.01), 1.0, if along { 1.0 } else { 0.0 }, 0.0)
        };
        let picture = |texture: &Texture, kind: &str, color: bool| {
            let file = format!("packed://textures/{}/{kind}.jpg.packed", texture.name);
            let load = store.server.load_builder();
            load.with_settings(move |settings: &mut ImageLoaderSettings| settings.is_srgb = color).load(file)
        };
        let mut surface = Surface::default();
        if let Some(texture) = &material.texture {
            settings.scan = scan(texture, along);
            surface.color = Some(picture(texture, "color", true));
            surface.normal = Some(picture(texture, "normal", false));
            surface.rough = Some(picture(texture, "arm", false));
        }
        if let Some(texture) = material.cover.as_ref().and_then(|cover| cover.texture.as_ref()) {
            settings.cover_scan = scan(texture, false);
            surface.cover_color = Some(picture(texture, "color", true));
            surface.cover_normal = Some(picture(texture, "normal", false));
        }
        if let Some(steep) = &material.steep {
            settings.steep = steep.color.0.to_vec4().truncate().extend(steep.amount);
            if let Some(texture) = &steep.texture {
                settings.steep_scan = scan(texture, false);
                surface.steep_color = Some(picture(texture, "color", true));
                surface.steep_normal = Some(picture(texture, "normal", false));
            }
        }
        let plain = if material.texture.is_some() { 1.0 } else { 0.5 };
        let color = material.color.map_or(Color::srgb(plain, plain, plain).into(), |color| color.0);
        // Leaves are thin, so both sides show, and they move.
        let thin = material.translucency > 0.0;
        settings.state.w = if thin { 1.0 } else { 0.0 };
        surface.settings = settings;
        let base = StandardMaterial {
            base_color: color.into(),
            perceptual_roughness: material.roughness.clamp(0.05, 1.0),
            metallic: material.metallic,
            diffuse_transmission: material.translucency,
            emissive: color * material.glow * lighting::SKY * 4.0,
            double_sided: thin,
            cull_mode: (!thin).then_some(Face::Back),
            ..default()
        };
        store.solids.add(SurfaceMaterial { base, extension: surface })
    }

    fn clear(&mut self, store: &mut Store, name: &str) -> Handle<GlassMaterial> {
        let (scene, from) = (self.scene, self.about(name));
        self.shelf.clear(name, from, || Self::make_clear(scene, store, name))
    }

    fn make_clear(scene: &Scene, store: &mut Store, name: &str) -> Handle<GlassMaterial> {
        let material = &scene.materials[name];
        let color = material.color.unwrap_or_default().0;
        let base = StandardMaterial {
            // This way of blending adds reflections in full, however clear the
            // glass is, so only the tint is scaled down.
            base_color: (color * material.opacity).with_alpha(material.opacity).into(),
            alpha_mode: AlphaMode::Premultiplied,
            perceptual_roughness: material.roughness.clamp(0.05, 1.0),
            metallic: material.metallic,
            ..default()
        };
        store.clears.add(GlassMaterial { base, extension: Glass {} })
    }
}

fn water_material(water: &scene::Water, at: Vec3, drawn: Handle<ShaderBuffer>) -> WaterMaterial {
    let (middle, half) = (at.xz(), water.size.xz() / 2.0);
    let (low, high) = (middle - half, middle + half);
    WaterMaterial {
        base: StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.05,
            specular_transmission: 1.0,
            ior: 1.33,
            reflectance: 0.35,
            // For an eye inside the water.
            cull_mode: None,
            ..default()
        },
        extension: Water {
            settings: WaterSettings {
                settings: Vec4::new(water.waves, water.size.length(), at.y + water.size.y, at.y),
                tint: water.color.0.to_vec4().truncate().extend(water.clear.max(0.01)),
                bounds: Vec4::new(low.x, low.y, high.x, high.y),
                columns: Vec4::ZERO,
            },
            drawn,
        },
    }
}

impl Form {
    fn shells(&self, place: Transform) -> Vec<Shell> {
        self.sheets.iter().map(|sheet| Shell::new(sheet.moved(place.compute_affine()))).collect()
    }
}

/// Width, height and depth of a cloud of points.
fn span(points: &[Vec3]) -> Vec3 {
    let low = points.iter().copied().fold(Vec3::INFINITY, Vec3::min);
    let high = points.iter().copied().fold(Vec3::NEG_INFINITY, Vec3::max);
    (high - low).max(Vec3::splat(0.001))
}

/// The shape of something, with what is asked of it again and again.
#[derive(Default)]
struct Contour {
    sheets: Vec<Sheet>,
    points: Vec<Vec3>,
    /// The points furthest out.
    outline: Vec<Vec3>,
    /// The same of its lowest part, where a tree stands.
    foot: Vec<Vec3>,
    size: Vec3,
}

impl Contour {
    fn new(sheets: Vec<Sheet>) -> Self {
        let points = sheets.iter().flat_map(|sheet| sheet.points.iter().copied()).collect();
        Self { sheets, ..Self::of(points) }
    }

    /// Of something whose triangles don't matter.
    fn of(points: Vec<Vec3>) -> Self {
        let height = points.iter().map(|at| at.y).fold(0.0, f32::max);
        let foot: Vec<_> = points.iter().copied().filter(|at| at.y < height * 0.22).collect();
        Self {
            outline: outline(&points),
            foot: outline(&foot),
            size: span(&points),
            points,
            sheets: Vec::new(),
        }
    }
}

/// Places on top of something, where an animal can sit and eat.
fn tops(sheets: &[Sheet]) -> Vec<Vec3> {
    let mut found = Vec::new();
    let mut any = Vec::new();
    for sheet in sheets {
        for all in &sheet.triangles {
            let [a, b, c] = all.map(|i| sheet.points[i as usize]);
            let up = (b - a).cross(c - a);
            any.push(((a + b + c) / 3.0, up.length()));
            if up.y > up.length() * 0.7 {
                found.push(((a + b + c) / 3.0, up.length()));
            }
        }
    }
    library::apart(if found.len() > 3 { found } else { any }, 6)
}

/// The points furthest out on every side, which are enough for a body.
fn outline(points: &[Vec3]) -> Vec<Vec3> {
    let mut found: Vec<Vec3> = (0..140)
        .filter_map(|i| {
            let y = 1.0 - (i as f32 + 0.5) / 70.0;
            let (sin, cos) = (i as f32 * 2.399_963).sin_cos();
            let way = Vec3::new(cos, 0.0, sin) * (1.0 - y * y).sqrt() + Vec3::Y * y;
            points.iter().copied().max_by(|a, b| a.dot(way).total_cmp(&b.dot(way)))
        })
        .collect();
    found.sort_by(|a, b| a.to_array().partial_cmp(&b.to_array()).unwrap_or(std::cmp::Ordering::Equal));
    found.dedup();
    found
}

/// So many more rounds the physics takes to work out what a loose thing lies
/// on. With only the usual ones, pebbles under a stone a thousand times as heavy
/// tremble and creep for ever.
const EXACTLY: usize = 8;

/// Stones are about two and a half times as heavy as water.
pub fn loose(physics: &mut Physics, points: &[Vec3], place: Transform) -> Option<Loose> {
    let body = physics.add_loose(points, place, 2.5)?;
    physics.body_mut(body).set_additional_solver_iterations(EXACTLY);
    Some(Loose { body, volume: physics.body(body).mass() / 2.5 })
}

fn is_foliage(shape: &Shape, look: &Look) -> bool {
    match (shape, look) {
        (Shape::Plant(_), _) => true,
        (Shape::Tree(tree), Look::Named(name)) => tree.leaf_material.is_some() && *name == tree.leaf_material,
        _ => false,
    }
}

fn has_seed(shape: &Shape) -> bool {
    matches!(shape, Shape::Rock { .. } | Shape::Tube { .. } | Shape::Tree(_) | Shape::Plant(_))
}

fn meshes(
    object: &Object,
    version: u32,
    copies: usize,
    grain: f32,
    ground: Option<impl Fn(Vec3) -> Vec3>,
) -> Vec<(Mesh, Look)> {
    let main = || Look::Named(object.material.clone());
    let vary = |seed: u32| seed.wrapping_add(version * 101);
    match &object.shape {
        Shape::Box { size } => vec![(Cuboid::from_size(*size).into(), main())],
        Shape::Sphere { radius } => vec![(Sphere::new(*radius).mesh().uv(48, 24), main())],
        Shape::Cylinder { radius, top, height } => {
            let shape = ConicalFrustum {
                radius_top: top.unwrap_or(*radius),
                radius_bottom: *radius,
                height: *height,
            };
            vec![(shape.mesh().resolution(64).build(), main())]
        }
        Shape::Ring { radius, thickness } => {
            let shape = Torus { minor_radius: thickness / 2.0, major_radius: *radius };
            vec![(shape.mesh().minor_resolution(24).major_resolution(96).build(), main())]
        }
        Shape::Lathe { outline, ribs, rib_depth } => {
            vec![(shapes::lathe(outline, *ribs, *rib_depth), main())]
        }
        Shape::Tube { path, radius, end, gnarl, seed } => {
            let end = end.unwrap_or(*radius);
            vec![(shapes::tube(path, *radius, end, *gnarl, vary(*seed), grain), main())]
        }
        Shape::Rock { size, smooth, seed } => {
            let detail = if copies > 20 { 7 } else { 32 };
            vec![(shapes::rock(*size, *smooth, vary(*seed), detail), main())]
        }
        Shape::Terrain(terrain) => vec![(shapes::terrain(terrain), main())],
        Shape::Tank { size, thickness, edges, frame } => {
            let [sheets, corners] = shapes::tank(*size, *thickness);
            let mut parts = vec![(sheets, main())];
            if edges.is_some() {
                parts.push((corners, Look::Named(edges.clone())));
            }
            if frame.is_some() {
                parts.push((shapes::frame(*size, *thickness), Look::Named(frame.clone())));
            }
            parts
        }
        Shape::Water(water) => vec![(shapes::water(water.size, water.round), Look::Water(water.clone()))],
        Shape::Tree(tree) => {
            let mut tree = tree.clone();
            tree.seed = vary(tree.seed);
            let [wood, mut leaves] = shapes::tree(&tree, grain, ground);
            sway::hang(&mut leaves, Some(&wood));
            vec![(wood, main()), (leaves, Look::Named(tree.leaf_material))]
        }
        Shape::Plant(plant) => {
            let mut plant = plant.clone();
            plant.seed = vary(plant.seed);
            let mut leaves = shapes::plant(&plant);
            sway::hang(&mut leaves, None);
            vec![(leaves, main())]
        }
        // A housing with a wide mouth.
        Shape::Mister(_) => {
            let outline = [[0.09, 0.0], [0.09, 0.1], [0.05, 0.13], [0.04, 0.2], [0.055, 0.22], [0.04, 0.215]];
            vec![(shapes::lathe(&outline, 0, 0.0), main())]
        }
        Shape::Model { .. } => Vec::new(),
    }
}

/// A picture of everything around.
struct Surroundings {
    wide: usize,
    high: usize,
    /// In screen colours, as the file has them.
    pixels: Vec<u8>,
    /// How many of them make one point.
    each: usize,
    /// How much light each screen colour stands for.
    light: Vec<f32>,
}

impl Surroundings {
    fn seen(&self, to: Vec3, sky: &Sky) -> LinearRgba {
        let times = sky.repeat.max(1) as f32;
        let around = to.x.atan2(-to.z) / std::f32::consts::TAU + 0.5 + sky.turn / 360.0;
        let u = (around * times).rem_euclid(1.0);
        let v = (0.5 - to.y.clamp(-1.0, 1.0).asin() / std::f32::consts::PI * times).clamp(0.0, 1.0);
        let (x, y) =
            (u * self.wide as f32 - 0.5, (v * self.high as f32 - 0.5).clamp(0.0, self.high as f32 - 1.001));
        let (left, over) = (x.rem_euclid(self.wide as f32), y);
        let (i, j) = (left as usize, over as usize);
        let at = |x: usize, y: usize| {
            let first = (y.min(self.high - 1) * self.wide + x % self.wide) * self.each;
            Vec3::from_array([0, 1, 2].map(|part| self.light[self.pixels[first + part] as usize]))
        };
        let row = |y| at(i, y).lerp(at(i + 1, y), left.fract());
        let color = row(j).lerp(row(j + 1), over.fract());
        LinearRgba::rgb(color.x, color.y, color.z)
    }
}

fn surroundings(name: &str) -> Option<Surroundings> {
    let path = std::env::current_dir().unwrap_or_default().join("assets").join(name);
    let bytes = std::fs::read(path).ok()?;
    let kind = if name.ends_with(".png") { "png" } else { "jpg" };
    let image = Image::from_buffer(
        &bytes,
        bevy::image::ImageType::Extension(kind),
        default(),
        true,
        default(),
        RenderAssetUsages::MAIN_WORLD,
    )
    .ok()?;
    let light = (0..=255u8).map(|level| LinearRgba::from(Srgba::rgb_u8(level, level, level)).red).collect();
    let (wide, high) = (image.width() as usize, image.height() as usize);
    let pixels = image.data?;
    let each = pixels.len() / (wide * high);
    (each >= 3).then_some(Surroundings { wide, high, pixels, each, light })
}

/// Three colours in four bytes, which share how bright they are. Half the size
/// of the other form, and just as smooth to look at.
fn packed(color: LinearRgba) -> u32 {
    let parts = [color.red, color.green, color.blue].map(|part| part.clamp(0.0, 65408.0));
    let most = parts[0].max(parts[1]).max(parts[2]).max(1e-6);
    let mut power = (most.log2().floor() as i32 + 1).max(-15);
    if (most / 2f32.powi(power - 9)).round() >= 512.0 {
        power += 1;
    }
    let [red, green, blue] = parts.map(|part| (part / 2f32.powi(power - 9)).round() as u32);
    red | green << 9 | blue << 18 | ((power + 15) as u32) << 27
}

/// Paints the surroundings onto the six sides of a cube. What only is looked at
/// can be `small`; what lights the scene can't.
fn sky_image(sky: &Sky, around: Option<&Surroundings>, side: u32, small: bool) -> Image {
    let panels: Vec<_> = sky
        .panels
        .iter()
        .map(|panel| {
            let to = panel.direction.normalize_or(Vec3::Y);
            let across = lighting::up_beside(to).cross(to).normalize();
            let half = panel.size.map(|degrees| (degrees / 2.0).clamp(0.5, 80.0).to_radians().tan());
            (to, across, to.cross(across), half, panel.color.0 * panel.brightness)
        })
        .collect();
    let paint = |rows: std::ops::Range<u32>| {
        let mut data = Vec::with_capacity((side * if small { 4 } else { 8 }) as usize * rows.len());
        for row in rows {
            let (face, y) = (row / side, row % side);
            for x in 0..side {
                let u = (x as f32 + 0.5) / side as f32 * 2.0 - 1.0;
                let v = (y as f32 + 0.5) / side as f32 * 2.0 - 1.0;
                let at = match face {
                    0 => Vec3::new(1.0, -v, -u),
                    1 => Vec3::new(-1.0, -v, u),
                    2 => Vec3::new(u, 1.0, v),
                    3 => Vec3::new(u, -1.0, -v),
                    4 => Vec3::new(u, -v, 1.0),
                    _ => Vec3::new(-u, -v, -1.0),
                };
                // Cube images are left-handed; the world is right-handed.
                let to = Vec3::new(at.x, at.y, -at.z).normalize();
                let blend = |t: f32| t * t * (3.0 - 2.0 * t);
                let mut color = if let Some(around) = around {
                    around.seen(to, sky)
                } else if to.y > 0.0 {
                    sky.horizon.0.mix(&sky.top.0, blend(to.y))
                } else {
                    sky.horizon.0.mix(&sky.ground.0, blend((-to.y * 3.0).min(1.0)))
                };
                for (middle, across, up, half, light) in &panels {
                    let ahead = to.dot(*middle);
                    if ahead <= 0.01 {
                        continue;
                    }
                    let inside = |way: Vec3, half: f32| {
                        ((half - (to.dot(way) / ahead).abs()) / (half * 0.12) + 0.5).clamp(0.0, 1.0)
                    };
                    color = color.mix(light, inside(*across, half[0]) * inside(*up, half[1]));
                }
                if small {
                    data.extend(packed(color).to_le_bytes());
                    continue;
                }
                for part in [color.red, color.green, color.blue, 1.0] {
                    data.extend(f16::from_f32(part).to_le_bytes());
                }
            }
        }
        data
    };
    let rows = (0..side * 6).step_by(32).map(|row| row..(row + 32).min(side * 6)).collect();
    cube(side, check::all_at_once(rows, paint).concat(), small)
}

/// A picture of all six sides around.
fn cube(side: u32, data: Vec<u8>, small: bool) -> Image {
    let size = Extent3d { width: side, height: side, depth_or_array_layers: 6 };
    let mut image = Image::new(
        size,
        TextureDimension::D2,
        data,
        if small { TextureFormat::Rgb9e5Ufloat } else { TextureFormat::Rgba16Float },
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_view_descriptor =
        Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::Cube), ..default() });
    image
}
