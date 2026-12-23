//! Builds the 3D world from a scene file, and again whenever the file changes.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::PathBuf,
    sync::Arc,
    time::SystemTime,
};

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    image::ImageLoaderSettings,
    light::{CascadeShadowConfigBuilder, GeneratedEnvironmentMapLight, NotShadowCaster, Skybox},
    prelude::*,
    render::{
        render_resource::{
            Extent3d, Face, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
        },
        storage::ShaderBuffer,
    },
};
use half::f16;

use crate::{
    air::Air,
    camera::Orbit,
    library::{self, Body, Part, Piece},
    lie,
    materials::{
        self, Glass, GlassMaterial, SceneLook, Surface, SurfaceMaterial, Water, WaterMaterial, WaterSettings,
    },
    nature::{Afloat, Drawn},
    physics::{FIXED, Loose, Physics},
    relief::Relief,
    roam::{self, Around, Clips, Roamer},
    scene::{self, Light, Object, Scene, Shape, Sky, Terrain, Texture},
    shapes::{self, Random},
    soil::Soil,
    solids::{self, Inside, Solids, some_of},
    tide::{Buffers, Tide},
    water::{Basin, Pool},
};

/// The light that a brightness of 1 stands for.
const SUN: f32 = 9_000.0;
const LAMP: f32 = 1_200_000.0;
const SKY: f32 = 1_000.0;

pub struct WorldPlugin(pub PathBuf);

/// The open scene file.
#[derive(Resource)]
pub struct SceneFile {
    path: PathBuf,
    changed: Option<SystemTime>,
    /// Whether the next version should also place the camera.
    new: bool,
}

impl SceneFile {
    pub fn open(&mut self, path: PathBuf) {
        *self = Self { path, changed: None, new: true };
    }
}

#[derive(Component, Clone, Copy)]
pub struct PartOfScene;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(SceneFile { path: self.0.clone(), changed: None, new: true })
            .insert_resource(GlobalAmbientLight::NONE)
            // Before everything else in a frame. A system that ran beside it would
            // still see the old scene, and add to what is just being removed.
            .add_systems(PreUpdate, reload);
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct Store<'w> {
    meshes: ResMut<'w, Assets<Mesh>>,
    images: ResMut<'w, Assets<Image>>,
    solids: ResMut<'w, Assets<SurfaceMaterial>>,
    waters: ResMut<'w, Assets<WaterMaterial>>,
    clears: ResMut<'w, Assets<GlassMaterial>>,
    server: Res<'w, AssetServer>,
    buffers: Buffers<'w>,
}

#[expect(clippy::too_many_arguments, reason = "each is something Bevy hands in")]
fn reload(
    mut commands: Commands,
    mut file: ResMut<SceneFile>,
    mut orbit: ResMut<Orbit>,
    mut store: Store,
    old: Query<Entity, With<PartOfScene>>,
    camera: Single<Entity, With<Camera3d>>,
    time: Res<Time<Real>>,
    mut next_look: Local<f32>,
) {
    if time.elapsed_secs() < *next_look && !file.new {
        return;
    }
    *next_look = time.elapsed_secs() + 0.2;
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

    match Scene::load(&file.path) {
        Ok(scene) => {
            for entity in &old {
                commands.entity(entity).despawn();
            }
            build(&mut commands, &mut store, &solids::fitted(&scene), *camera);
            orbit.follow(&scene.camera, file.new);
            eprintln!("@scene {}: {}", scene.name, scene.description.replace('\n', " "));
        }
        // The last good version stays on screen.
        Err(error) => eprintln!("@problem {}", error.replace('\n', " ")),
    }
    file.new = false;
}

struct Builder<'a> {
    scene: &'a Scene,
    /// By name, and whether the picture follows the shape's grain.
    solids: HashMap<(String, bool), Handle<SurfaceMaterial>>,
    clears: HashMap<String, Handle<GlassMaterial>>,
    grounds: HashMap<&'a str, (&'a Terrain, Vec3)>,
    /// Middle of the first water's surface, and half its size.
    look: SceneLook,
    /// The pieces in each model file.
    pieces: BTreeMap<&'a str, BTreeMap<String, Piece>>,
    /// The shape of each piece in each model file.
    forms: BTreeMap<&'a str, BTreeMap<String, Arc<Form>>>,
    /// The room between the panes, if there is a tank.
    inside: Option<Inside>,
    physics: Physics,
    soil: Option<Soil>,
    pool: Pool,
    drawn: Drawn,
}

fn build(commands: &mut Commands, store: &mut Store, scene: &Scene, camera: Entity) {
    let mut since = std::time::Instant::now();
    let mut lap = |what: &str| {
        if crate::times::wanted() {
            eprintln!("@time {:.0} ms to open: {what}", since.elapsed().as_secs_f32() * 1000.0);
        }
        since = std::time::Instant::now();
    };
    // The panels are only for reflections, so the backdrop leaves them out.
    let around = scene.sky.picture.as_ref().and_then(|name| surroundings(name));
    let backdrop = Sky { panels: Vec::new(), ..scene.sky.clone() };
    // One picture that goes all the way around has more to show than a repeated one.
    let fine = match &around {
        Some(_) if scene.sky.repeat <= 1 => 1536,
        Some(_) => 896,
        None => 256,
    };
    let backdrop = store.images.add(sky_image(&backdrop, around.as_ref(), fine, true));
    let sky = store.images.add(sky_image(&scene.sky, around.as_ref(), 256, false));
    commands.entity(camera).insert((
        Skybox { image: Some(backdrop), brightness: scene.sky.brightness * SKY, ..default() },
        GeneratedEnvironmentMapLight {
            environment_map: sky,
            intensity: scene.sky.brightness * SKY,
            ..default()
        },
    ));
    lap("sky");
    for light in &scene.lights {
        spawn_light(commands, light);
    }

    let mut builder = Builder {
        scene,
        solids: HashMap::new(),
        clears: HashMap::new(),
        grounds: HashMap::new(),
        look: SceneLook::default(),
        pieces: BTreeMap::new(),
        forms: BTreeMap::new(),
        inside: Inside::of(scene),
        physics: Physics::new(scene.gravity.max(0.1)),
        soil: None,
        pool: Pool::default(),
        drawn: Drawn::default(),
    };
    let mut water_at = None;
    let mut air = Air::new(scene.sky.brightness * SKY);
    for object in &scene.objects {
        match &object.shape {
            Shape::Terrain(terrain) => {
                builder.grounds.insert(&object.name, (terrain, object.position));
                if builder.soil.is_none() && object.scatter.is_none() {
                    let soil = Soil::new(&object.name, terrain, object.position);
                    builder.physics.follow(&soil);
                    builder.soil = Some(soil);
                }
            }
            Shape::Water(water) if water_at.is_none() => {
                water_at = Some((object.position + Vec3::Y * water.size.y, water.size / 2.0));
            }
            _ => {}
        }
    }
    lap("ground");
    builder.read_models();
    lap("model files");
    air.add_misters(scene, |object| {
        object.position + Vec3::Y * builder.height(object, object.position.x, object.position.z)
    });
    commands.insert_resource(air);
    builder.look = SceneLook::new(water_at);
    commands.insert_resource(SceneLook::new(water_at));
    let places = builder.arrange();
    lap("places");
    let (alive, still): (Vec<_>, Vec<_>) =
        scene.objects.iter().zip(places).partition(|(object, _)| object.roam.is_some());
    for (object, places) in still {
        builder.spawn(commands, store, object, places);
    }
    lap("still things");
    // Loose things come to rest before anyone sees them.
    let settling = if builder.physics.world.bodies.is_empty() { 1 } else { 240 };
    for step in 0..settling {
        builder.physics.step(1.0 / 60.0);
        if step > 20 && builder.physics.at_rest() {
            break;
        }
    }
    builder.physics.inside = builder.inside;
    lap("settling");
    builder.fill(scene);
    lap("water");
    if builder.pool.is_there() {
        let (relief, solids) = Relief::new(&builder.pool, &builder.physics, builder.soil.as_ref());
        let solids = store.images.add(solids);
        commands.insert_resource(relief);
        lap("solid things for the card");
        let tide = Tide::new(
            &mut builder.pool,
            solids,
            &mut store.buffers,
            &mut store.meshes,
            commands,
            PartOfScene,
        );
        if let Some(surface) = &builder.drawn.surface {
            let _ = store.meshes.insert(surface, builder.pool.mesh());
            if let Some(mut water) = store.waters.get_mut(&builder.drawn.water) {
                water.extension.drawn = tide.drawn();
                water.extension.settings.columns = builder.pool.columns().extend(0.0);
            }
        }
        commands.insert_resource(tide);
    } else {
        commands.remove_resource::<Relief>();
        commands.remove_resource::<Tide>();
    }
    // Animals come last, when there is something to stand on or swim in.
    for (object, places) in alive {
        builder.spawn(commands, store, object, places);
    }
    commands.insert_resource(builder.physics);
    commands.insert_resource(builder.pool);
    commands.insert_resource(builder.drawn);
    match builder.soil {
        Some(soil) => commands.insert_resource(soil),
        None => commands.remove_resource::<Soil>(),
    }
}

fn spawn_light(commands: &mut Commands, light: &Light) {
    match *light {
        Light::Sun { direction, color, brightness, shadows } => {
            commands.spawn((
                PartOfScene,
                DirectionalLight {
                    color: color.0.into(),
                    illuminance: brightness * SUN,
                    shadow_maps_enabled: shadows,
                    contact_shadows_enabled: shadows,
                    ..default()
                },
                CascadeShadowConfigBuilder { num_cascades: 2, maximum_distance: 30.0, ..default() }.build(),
                Transform::default().looking_to(direction.normalize_or(Vec3::NEG_Y), up_beside(direction)),
            ));
        }
        Light::Lamp { position, color, brightness, shadows } => {
            commands.spawn((
                PartOfScene,
                PointLight {
                    color: color.0.into(),
                    intensity: brightness * LAMP,
                    range: 60.0,
                    shadow_maps_enabled: shadows,
                    contact_shadows_enabled: shadows,
                    ..default()
                },
                Transform::from_translation(position),
            ));
        }
        Light::Spot { position, target, angle, color, brightness, shadows } => {
            let half = (angle / 2.0).clamp(1.0, 85.0).to_radians();
            commands.spawn((
                PartOfScene,
                SpotLight {
                    color: color.0.into(),
                    intensity: brightness * LAMP,
                    range: 60.0,
                    outer_angle: half,
                    inner_angle: half * 0.55,
                    shadow_maps_enabled: shadows,
                    contact_shadows_enabled: shadows,
                    ..default()
                },
                Transform::from_translation(position).looking_at(target, up_beside(target - position)),
            ));
        }
    }
}

/// Any upward direction that isn't the way it already points.
fn up_beside(direction: Vec3) -> Vec3 {
    if direction.normalize_or_zero().y.abs() > 0.99 { Vec3::Z } else { Vec3::Y }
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
}

struct Placed {
    place: Transform,
    part: Option<String>,
    /// What it rides on, if it moves around.
    carrier: Option<Entity>,
    /// Its body, if it can be pushed.
    loose: Option<Loose>,
    /// How far it reaches, if it lies on the water.
    afloat: Option<f32>,
}

impl Placed {
    fn place<'a, 'b>(&self, part: &'a mut EntityCommands<'b>) -> &'a mut EntityCommands<'b> {
        if let Some(Loose { body, volume }) = self.loose {
            part.insert(Loose { body, volume });
        }
        if let Some(reach) = self.afloat {
            part.insert(Afloat::new(self.place, reach));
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

impl<'a> Builder<'a> {
    /// Reads every model file that the scene uses, all at the same time.
    fn read_models(&mut self) {
        let files: BTreeSet<&'a str> = self
            .scene
            .objects
            .iter()
            .filter_map(
                |object| if let Shape::Model { file, .. } = &object.shape { Some(&**file) } else { None },
            )
            .collect();
        std::thread::scope(|scope| {
            let read = |file: &'a str| {
                let forms = library::corners(file)
                    .into_iter()
                    .map(|(name, points)| (name, Arc::new(Form::new(points))))
                    .collect();
                (file, library::pieces(file).unwrap_or_default(), forms)
            };
            let reading: Vec<_> = files.into_iter().map(|file| scope.spawn(move || read(file))).collect();
            for (file, pieces, forms) in reading.into_iter().filter_map(|one| one.join().ok()) {
                self.pieces.insert(file, pieces);
                self.forms.insert(file, forms);
            }
        });
    }

    fn form(&self, file: &str, part: Option<&str>) -> Option<&Arc<Form>> {
        self.forms.get(file)?.get(part.unwrap_or_default())
    }

    fn spawn(&mut self, commands: &mut Commands, store: &mut Store, object: &Object, places: Vec<Place>) {
        let mut copies = self.copies(commands, object, places);
        self.add_model_bodies(object, &mut copies);
        if let Shape::Model { file, animation, .. } = &object.shape {
            let material = object.material.as_ref().map(|name| self.solid(store, name, false));
            let scene = store.server.load(GltfAssetLabel::Scene(0).from_asset(file.clone()));
            let names = match &object.roam {
                Some(roam) => {
                    let hunt = roam.hunt.as_ref();
                    let [creep, strike] = [hunt.map(|hunt| &hunt.creep), hunt.map(|hunt| &hunt.animation)];
                    let moves = [roam.moving.as_ref(), roam.resting.as_ref(), roam.swimming.as_ref()];
                    let [moving, resting, swimming] = moves;
                    [moving, resting, swimming, creep, strike].map(Option::<&String>::cloned)
                }
                None => [animation.clone(), None, None, None, None],
            };
            for copy in &copies {
                if let Some(name) = &copy.part {
                    let piece = self.pieces.get(file.as_str()).and_then(|pieces| pieces.get(name));
                    let size = piece.map_or(1.0, |piece| piece.high.distance(piece.low));
                    let part = Part {
                        file: store.server.load(file.clone()),
                        name: name.clone(),
                        material: material.clone(),
                        size: size * copy.place.scale.max_element(),
                        scale: copy.place.scale.max_element(),
                    };
                    copy.place(&mut commands.spawn((part, Visibility::default())));
                    continue;
                }
                let clips = Clips::new(store.server.load(file.clone()), names.clone());
                copy.place(&mut commands.spawn((WorldAssetRoot(scene.clone()), clips)))
                    .observe(roam::connect)
                    .observe(library::layer)
                    .observe(materials::dress);
            }
            return;
        }

        // A few different versions are enough to hide that copies repeat.
        let versions = if has_seed(&object.shape) { copies.len().min(4) } else { 1 };
        let along = matches!(object.shape, Shape::Tube { .. } | Shape::Tree(_));
        let grain = object
            .material
            .as_ref()
            .and_then(|name| self.scene.materials.get(name)?.texture.as_ref())
            .map_or(1.0, |texture| texture.size.max(0.01));
        for version in 0..versions {
            let ground = copies.get(version).map(|copy| self.ground_beside(object, copy.place));
            for (mesh, look) in meshes(object, version as u32, copies.len(), grain, ground) {
                if mesh.count_vertices() == 0 {
                    continue;
                }
                if !matches!(look, Look::Water(_)) && !is_foliage(&object.shape, &look) {
                    let copies = copies.iter_mut().skip(version).step_by(versions);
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
                    let name = object.material.as_deref().unwrap_or_default();
                    let made = self.solid(store, name, false);
                    if let Some(mut own) = store.solids.get(&made).cloned() {
                        // Its points say how deep they lie, which other things' don't.
                        own.extension.settings.scan.w = 1.0;
                        self.drawn.soil = store.solids.add(own);
                    }
                    continue;
                }
                let mesh = Mesh3d(store.meshes.add(mesh));
                let copies = copies.iter().skip(version).step_by(versions);
                match look {
                    Look::Water(water) => {
                        let still = store.buffers.none();
                        let material =
                            MeshMaterial3d(store.waters.add(water_material(&water, object.position, still)));
                        if self.drawn.surface.is_none() && object.scatter.is_none() {
                            // This one runs. It gets its shape when it is filled.
                            self.drawn.surface = Some(mesh.0.clone());
                            self.drawn.water = material.0.clone();
                            commands.spawn((PartOfScene, mesh, material, NotShadowCaster, NoFrustumCulling));
                            continue;
                        }
                        for copy in copies {
                            copy.place(&mut commands.spawn((
                                mesh.clone(),
                                material.clone(),
                                NotShadowCaster,
                            )));
                        }
                    }
                    Look::Named(name) => {
                        let name = name.unwrap_or_default();
                        if self.scene.materials.get(&name).is_some_and(|material| material.opacity < 1.0) {
                            let material = MeshMaterial3d(self.clear(store, &name));
                            for copy in copies {
                                copy.place(&mut commands.spawn((
                                    mesh.clone(),
                                    material.clone(),
                                    NotShadowCaster,
                                )));
                            }
                        } else {
                            let material = MeshMaterial3d(self.solid(store, &name, along));
                            for copy in copies {
                                copy.place(&mut commands.spawn((mesh.clone(), material.clone())));
                            }
                        }
                    }
                }
            }
        }
    }

    fn copies(&mut self, commands: &mut Commands, object: &Object, places: Vec<Place>) -> Vec<Placed> {
        let places = places.into_iter();
        let Some(roam) = &object.roam else {
            return places
                .map(|Place { at, part }| Placed {
                    place: at,
                    part,
                    carrier: None,
                    loose: None,
                    afloat: None,
                })
                .collect();
        };
        let seed = object.scatter.as_ref().map_or(0, |scatter| scatter.seed);
        let mut around =
            Around { physics: &mut self.physics, soil: self.soil.as_ref(), pool: &mut self.pool };
        let mut copies = Vec::new();
        for (i, Place { at, part }) in places.enumerate() {
            let size = match &object.shape {
                Shape::Model { file, .. } => self
                    .forms
                    .get(file.as_str())
                    .and_then(|pieces| pieces.get(part.as_deref().unwrap_or_default()))
                    .map_or(Vec3::splat(0.2), |form| form.size),
                _ => Vec3::splat(0.2),
            };
            let seed = seed.wrapping_add(i as u32 * 977);
            let roamer = Roamer::new(roam, size * at.scale, &mut around, seed).named(&object.name);
            around.physics.step(1.0 / 60.0);
            let start = roamer.shown(around.physics, Transform::default(), 1.0);
            let carrier = commands.spawn((PartOfScene, roamer, start, Visibility::default())).id();
            // It turns to face its way, so only the object's own rotation stays.
            let place = Transform { translation: Vec3::ZERO, rotation: turned(object.rotation), ..at };
            copies.push(Placed { place, part, carrier: Some(carrier), loose: None, afloat: None });
        }
        copies
    }

    /// Bodies for pieces of model files. Leaves have none.
    fn add_model_bodies(&mut self, object: &Object, copies: &mut [Placed]) {
        let Shape::Model { file, .. } = &object.shape else { return };
        for copy in copies.iter_mut().filter(|copy| copy.carrier.is_none()) {
            let name = copy.part.as_deref().unwrap_or_default();
            let piece = self.pieces.get(file.as_str()).and_then(|pieces| pieces.get(name));
            let Some(form) = self.form(file, Some(name)).cloned() else { continue };
            if object.floats {
                copy.afloat = Some(form.size.xz().max_element() * copy.place.scale.x / 2.0);
                continue;
            }
            match piece.map(|piece| piece.body) {
                Some(Body::Soft) => {}
                Some(Body::Trunk) => {
                    let half = Vec3::new(0.03, 0.4, 0.03) * form.size.y;
                    self.physics.add_box(copy.place * Transform::from_xyz(0.0, half.y, 0.0), half);
                }
                _ => {
                    if object.loose {
                        copy.loose = loose(&mut self.physics, &form.outline, copy.place);
                    } else {
                        let points: Vec<_> =
                            form.outline.iter().map(|&at| copy.place.transform_point(at)).collect();
                        self.physics.add_lump(&points);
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
        let found = scene.objects.iter().find_map(|object| match &object.shape {
            Shape::Water(water) if object.scatter.is_none() => Some((object, water)),
            _ => None,
        });
        // In a dry tank there is nothing to work out.
        if found.is_none() && !scene.objects.iter().any(|object| matches!(object.shape, Shape::Mister(_))) {
            return;
        }
        let gravity = scene.gravity.max(0.1);
        let basin = match found {
            Some((object, water)) => Basin {
                middle: object.position,
                size: water.size,
                round: water.round,
                springs: &water.springs,
                gravity,
            },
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
                Basin { middle, size: size.with_y(0.0), round, springs: &[], gravity }
            }
        };
        let physics = &self.physics;
        self.pool = Pool::new(&basin, self.soil.as_ref(), |ground| {
            let top = physics.below(ground + Vec3::Y * 1.2, 1.15, FIXED)?;
            // Nothing can pass where something solid reaches down to the ground.
            let near = physics.below(ground + Vec3::Y * 0.03, 0.02, FIXED)?;
            (near.height > ground.y + 0.02).then_some(top.height)
        });
    }

    /// Finds a place for everything: first what the scene puts somewhere
    /// exactly, then scattered stones and wood, and then plants in what is left.
    fn arrange(&mut self) -> Vec<Vec<Place>> {
        let mut solids = Solids::default();
        let mut places: Vec<Vec<Place>> = self.scene.objects.iter().map(|_| Vec::new()).collect();
        for pass in 0..3 {
            for (object, places) in self.scene.objects.iter().zip(&mut places) {
                let soft = object.roam.is_some() || !self.is_solid(object);
                let turn = match &object.scatter {
                    None => 0,
                    Some(_) if !soft => 1,
                    Some(_) => 2,
                };
                if turn == pass {
                    *places = self.places(object, &mut solids);
                }
            }
        }
        places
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
                .pieces
                .get(file.as_str())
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

    /// Its real shape, before it is moved to its place.
    fn form_of(&self, object: &Object, part: Option<&str>) -> Arc<Form> {
        if let Shape::Model { file, .. } = &object.shape {
            return self.form(file, part).cloned().unwrap_or_default();
        }
        if matches!(object.shape, Shape::Tank { .. } | Shape::Terrain(_) | Shape::Water(_) | Shape::Mister(_))
        {
            return Arc::default();
        }
        let ground = None::<fn(Vec3) -> Vec3>;
        let made = meshes(object, 0, 1, 1.0, ground);
        let points = made
            .iter()
            .filter_map(|(mesh, _)| mesh.attribute(Mesh::ATTRIBUTE_POSITION)?.as_float3())
            .flat_map(|points| points.iter().copied().map(Vec3::from))
            .collect();
        Arc::new(Form::new(points))
    }

    /// The solid bodies of something. A bent branch is several, and of a tree
    /// it is the foot.
    fn bodies(&self, object: &Object, form: &Form, part: Option<&str>, at: Transform) -> Vec<solids::Body> {
        let is_tree = match &object.shape {
            Shape::Tree(_) => true,
            Shape::Model { file, .. } => self
                .pieces
                .get(file.as_str())
                .and_then(|pieces| pieces.get(part.unwrap_or_default()))
                .is_some_and(|piece| piece.body == Body::Trunk),
            _ => false,
        };
        let around = |outline: &[Vec3]| solids::Body::around(&object.name, outline, at);
        if is_tree {
            return around(&form.foot).into_iter().collect();
        }
        if let Shape::Tube { path, .. } = &object.shape {
            let near = |at: Vec3, end: Vec3| at.distance_squared(end);
            return path
                .windows(2)
                .filter_map(|ends| {
                    let long = ends[0].distance_squared(ends[1]) * 1.1;
                    let part: Vec<_> = form
                        .points
                        .iter()
                        .copied()
                        .filter(|&at| near(at, ends[0]) < long && near(at, ends[1]) < long)
                        .collect();
                    around(&outline(&part))
                })
                .collect();
        }
        around(&form.outline).into_iter().collect()
    }

    /// Moves something out of the glass and out of what is solid. Says whether
    /// it then has a place.
    fn settle(
        &self,
        object: &Object,
        form: &Form,
        part: Option<&str>,
        at: &mut Transform,
        solids: &mut Solids,
        solid: bool,
    ) -> bool {
        let Some(inside) = self.inside.filter(|inside| inside.holds(at.translation)) else { return true };
        if form.points.is_empty() || object.roam.is_some() {
            return true;
        }
        let clear_of_glass = |at: &mut Transform| {
            let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
            for &point in &form.outline {
                let point = at.transform_point(point);
                (low, high) = (low.min(point), high.max(point));
            }
            let (way, smaller) = inside.push_in(low, high);
            if smaller < 1.0 {
                at.scale *= smaller * 0.99;
            }
            at.translation += way;
            way
        };
        for _ in 0..3 {
            clear_of_glass(at);
        }
        let exact = object.scatter.is_none();
        if !solid {
            // Leaves may touch stone, not pass through it.
            let points: Vec<_> = some_of(&form.points, 220).map(|point| at.transform_point(point)).collect();
            return exact || solids.covers(&points) < 0.05;
        }
        let mut bodies = self.bodies(object, form, part, *at);
        let narrow = bodies.iter().map(solids::Body::narrow).fold(f32::MAX, f32::min);
        // Stones lean on each other, so a little is fine.
        let enough = (narrow * 0.07).min(0.05);
        for turn in 0..24 {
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
            clear_of_glass(at);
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
    fn places(&self, object: &Object, solids: &mut Solids) -> Vec<Place> {
        let rotation = turned(object.rotation);
        let scale = Vec3::from(object.scale);
        let mut names = Vec::new();
        if let Shape::Model { file, parts, .. } = &object.shape {
            names.clone_from(parts);
            if names.is_empty() {
                names.extend(
                    self.pieces.get(file.as_str()).into_iter().flat_map(|pieces| pieces.keys().cloned()),
                );
            }
        }
        let Some(scatter) = &object.scatter else {
            let at = object.position + Vec3::Y * self.height(object, object.position.x, object.position.z);
            let part = names.first().cloned();
            let mut at = Transform { translation: at, rotation, scale };
            let form = self.form_of(object, part.as_deref());
            self.settle(object, &form, part.as_deref(), &mut at, solids, self.is_solid(object));
            return vec![Place { at, part }];
        };
        let solid = self.is_solid(object);
        let shapes: Vec<_> = if names.is_empty() {
            vec![self.form_of(object, None)]
        } else {
            names.iter().map(|name| self.form_of(object, Some(name))).collect()
        };
        let mut random = Random::new(scatter.seed);
        let mut places = Vec::with_capacity(scatter.count);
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
                    let pieces = self.pieces.get(file.as_str());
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
            let Some(form) = shapes.get(which).or(shapes.first()) else { continue };
            // Leaves can bend over an edge, but not a whole cushion of moss.
            let fits = scatter.lie && !solid && ground.is_some();
            let seen = |x: f32, z: f32| self.seen_height(object, x, z);
            let hung = if fits { lie::gap(&form.points, at, seen) } else { 0.0 };
            if fits {
                let Some(laid) = lie::lie(&form.points, at, object.position.y, seen) else { continue };
                at = laid;
            }
            if !self.settle(object, form, part.as_deref(), &mut at, solids, solid) {
                continue;
            }
            if fits {
                // The glass may have pushed it to where the ground is different.
                let now = lie::gap(&form.points, at, seen);
                if now > 0.06 {
                    continue;
                }
                over.push((hung, now));
            }
            places.push(Place { at, part });
        }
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

    /// `along` makes a scanned surface follow a branch, as bark does.
    fn solid(&mut self, store: &mut Store, name: &str, along: bool) -> Handle<SurfaceMaterial> {
        let key = (name.to_string(), along);
        if let Some(made) = self.solids.get(&key) {
            return made.clone();
        }
        let material = self.scene.materials.get(name).cloned().unwrap_or_default();
        let mut settings = self.look.settings();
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
        surface.settings = settings;
        let plain = if material.texture.is_some() { 1.0 } else { 0.5 };
        let color = material.color.map_or(Color::srgb(plain, plain, plain).into(), |color| color.0);
        // Leaves are thin, so both sides show.
        let thin = material.translucency > 0.0;
        let base = StandardMaterial {
            base_color: color.into(),
            perceptual_roughness: material.roughness.clamp(0.05, 1.0),
            metallic: material.metallic,
            diffuse_transmission: material.translucency,
            emissive: color * material.glow * SKY * 4.0,
            double_sided: thin,
            cull_mode: (!thin).then_some(Face::Back),
            ..default()
        };
        let made = store.solids.add(SurfaceMaterial { base, extension: surface });
        self.solids.insert(key, made.clone());
        made
    }

    fn clear(&mut self, store: &mut Store, name: &str) -> Handle<GlassMaterial> {
        if let Some(made) = self.clears.get(name) {
            return made.clone();
        }
        let material = &self.scene.materials[name];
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
        let made = store.clears.add(GlassMaterial { base, extension: Glass {} });
        self.clears.insert(name.into(), made.clone());
        made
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

/// Width, height and depth of a cloud of points.
fn span(points: &[Vec3]) -> Vec3 {
    let low = points.iter().copied().fold(Vec3::INFINITY, Vec3::min);
    let high = points.iter().copied().fold(Vec3::NEG_INFINITY, Vec3::max);
    (high - low).max(Vec3::splat(0.001))
}

/// The shape of something, with what is asked of it again and again.
#[derive(Default)]
struct Form {
    points: Vec<Vec3>,
    /// The points furthest out.
    outline: Vec<Vec3>,
    /// The same of its lowest part, where a tree stands.
    foot: Vec<Vec3>,
    size: Vec3,
}

impl Form {
    fn new(points: Vec<Vec3>) -> Self {
        let height = points.iter().map(|at| at.y).fold(0.0, f32::max);
        let foot: Vec<_> = points.iter().copied().filter(|at| at.y < height * 0.22).collect();
        Self { outline: outline(&points), foot: outline(&foot), size: span(&points), points }
    }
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

/// Stones are about two and a half times as heavy as water.
fn loose(physics: &mut Physics, points: &[Vec3], place: Transform) -> Option<Loose> {
    let body = physics.add_loose(points, place, 2.5)?;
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
            let [wood, leaves] = shapes::tree(&tree, grain, ground);
            vec![(wood, main()), (leaves, Look::Named(tree.leaf_material))]
        }
        Shape::Plant(plant) => {
            let mut plant = plant.clone();
            plant.seed = vary(plant.seed);
            vec![(shapes::plant(&plant), main())]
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
            let across = up_beside(to).cross(to).normalize();
            let half = panel.size.map(|degrees| (degrees / 2.0).clamp(0.5, 80.0).to_radians().tan());
            (to, across, to.cross(across), half, panel.color.0 * panel.brightness)
        })
        .collect();
    let mut data = Vec::with_capacity((side * side * 6 * if small { 4 } else { 8 }) as usize);
    for face in 0..6 {
        for y in 0..side {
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
    }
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
