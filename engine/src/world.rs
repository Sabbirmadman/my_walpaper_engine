//! Builds the 3D world from a scene file, and again whenever the file changes.

use std::{collections::HashMap, path::PathBuf, time::SystemTime};

use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    light::{CascadeShadowConfigBuilder, GeneratedEnvironmentMapLight, NotShadowCaster, Skybox},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{
        AsBindGroup, Extent3d, Face, ShaderType, TextureDimension, TextureFormat, TextureViewDescriptor,
        TextureViewDimension,
    },
    shader::ShaderRef,
};
use half::f16;

use crate::{
    camera::Orbit,
    roam::{self, Clips, Roamer},
    scene::{self, Light, Object, Scene, Shape, Sky, Terrain},
    shapes::{self, Random},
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

#[derive(Component)]
struct PartOfScene;

type SurfaceMaterial = ExtendedMaterial<StandardMaterial, Surface>;
type GlassMaterial = ExtendedMaterial<StandardMaterial, Glass>;
type WaterMaterial = ExtendedMaterial<StandardMaterial, Water>;

/// Matches `Surface` in surface.wesl.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Surface {
    #[uniform(100)]
    settings: SurfaceSettings,
}

#[derive(ShaderType, Clone, Default)]
struct SurfaceSettings {
    vary: Vec4,
    pattern: Vec4,
    cover: Vec4,
    water_top: Vec4,
    water_half: Vec4,
}

impl MaterialExtension for Surface {
    fn fragment_shader() -> ShaderRef {
        "embedded://terrarium_engine/surface.wesl".into()
    }
}

/// Matches `Water` in water.wesl.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Water {
    #[uniform(100)]
    settings: WaterSettings,
}

#[derive(ShaderType, Clone)]
struct WaterSettings {
    settings: Vec4,
    tint: Vec4,
}

impl MaterialExtension for Water {
    fn fragment_shader() -> ShaderRef {
        "embedded://terrarium_engine/water.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Glass {}

impl MaterialExtension for Glass {
    fn fragment_shader() -> ShaderRef {
        "embedded://terrarium_engine/glass.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "surface.wesl");
        embedded_asset!(app, "glass.wesl");
        embedded_asset!(app, "water.wesl");
        app.add_plugins(MaterialPlugin::<SurfaceMaterial>::default())
            .add_plugins(MaterialPlugin::<GlassMaterial>::default())
            .add_plugins(MaterialPlugin::<WaterMaterial>::default())
            .insert_resource(SceneFile { path: self.0.clone(), changed: None, new: true })
            .insert_resource(GlobalAmbientLight::NONE)
            .add_systems(Update, reload);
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
            build(&mut commands, &mut store, &scene, *camera);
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
    solids: HashMap<String, Handle<SurfaceMaterial>>,
    clears: HashMap<String, Handle<GlassMaterial>>,
    grounds: HashMap<&'a str, (&'a Terrain, Vec3)>,
    /// Middle of the first water's surface, and half its size.
    water: Option<(Vec3, Vec3)>,
}

fn build(commands: &mut Commands, store: &mut Store, scene: &Scene, camera: Entity) {
    // The panels are only for reflections, so the backdrop leaves them out.
    let backdrop = store.images.add(sky_image(&Sky { panels: Vec::new(), ..scene.sky.clone() }));
    let sky = store.images.add(sky_image(&scene.sky));
    commands.entity(camera).insert((
        Skybox { image: Some(backdrop), brightness: scene.sky.brightness * SKY, ..default() },
        GeneratedEnvironmentMapLight {
            environment_map: sky,
            intensity: scene.sky.brightness * SKY,
            ..default()
        },
    ));
    for light in &scene.lights {
        spawn_light(commands, light);
    }

    let mut builder = Builder {
        scene,
        solids: HashMap::new(),
        clears: HashMap::new(),
        grounds: HashMap::new(),
        water: None,
    };
    for object in &scene.objects {
        match &object.shape {
            Shape::Terrain(terrain) => {
                builder.grounds.insert(&object.name, (terrain, object.position));
            }
            Shape::Water(water) if builder.water.is_none() => {
                builder.water = Some((object.position + Vec3::Y * water.size.y, water.size / 2.0));
            }
            _ => {}
        }
    }
    for object in &scene.objects {
        builder.spawn(commands, store, object);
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

/// Where one copy of an object goes.
struct Placed {
    place: Transform,
    /// What it rides on, if it moves around.
    carrier: Option<Entity>,
}

impl Placed {
    fn place<'a, 'b>(&self, part: &'a mut EntityCommands<'b>) -> &'a mut EntityCommands<'b> {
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

impl Builder<'_> {
    fn spawn(&mut self, commands: &mut Commands, store: &mut Store, object: &Object) {
        let copies = self.copies(commands, object);
        if let Shape::Model { file, animation } = &object.shape {
            let scene = store.server.load(GltfAssetLabel::Scene(0).from_asset(file.clone()));
            let (moving, resting) = match &object.roam {
                Some(roam) => (roam.moving.clone(), roam.resting.clone()),
                None => (animation.clone(), None),
            };
            for copy in &copies {
                let clips = Clips::new(store.server.load(file.clone()), moving.clone(), resting.clone());
                copy.place(&mut commands.spawn((WorldAssetRoot(scene.clone()), clips)))
                    .observe(roam::connect);
            }
            return;
        }

        // A few different versions are enough to hide that copies repeat.
        let versions = if has_seed(&object.shape) { copies.len().min(4) } else { 1 };
        for version in 0..versions {
            for (mesh, look) in meshes(object, version as u32, copies.len()) {
                if mesh.count_vertices() == 0 {
                    continue;
                }
                let mesh = Mesh3d(store.meshes.add(mesh));
                let copies = copies.iter().skip(version).step_by(versions);
                match look {
                    Look::Water(water) => {
                        let material = MeshMaterial3d(store.waters.add(water_material(&water)));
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
                            let material = MeshMaterial3d(self.solid(store, &name));
                            for copy in copies {
                                copy.place(&mut commands.spawn((mesh.clone(), material.clone())));
                            }
                        }
                    }
                }
            }
        }
    }

    fn copies(&self, commands: &mut Commands, object: &Object) -> Vec<Placed> {
        let places = self.places(object).into_iter();
        let Some(roam) = &object.roam else {
            return places.map(|place| Placed { place, carrier: None }).collect();
        };
        let ground = object.on.as_deref().and_then(|name| self.grounds.get(name)).copied();
        let seed = object.scatter.as_ref().map_or(0, |scatter| scatter.seed);
        places
            .enumerate()
            .map(|(i, place)| {
                let mut roamer = Roamer::new(roam, ground, seed.wrapping_add(i as u32 * 977));
                let start = roamer.start();
                let carrier = commands.spawn((PartOfScene, roamer, start, Visibility::default())).id();
                // It turns to face its way, so only the object's own rotation stays.
                let place = Transform { translation: Vec3::ZERO, rotation: turned(object.rotation), ..place };
                Placed { place, carrier: Some(carrier) }
            })
            .collect()
    }

    /// Where each copy goes.
    fn places(&self, object: &Object) -> Vec<Transform> {
        let rotation = turned(object.rotation);
        let scale = Vec3::from(object.scale);
        let ground = object.on.as_deref().and_then(|name| self.grounds.get(name));
        let height = |x: f32, z: f32| {
            ground.map_or(0.0, |(terrain, at)| at.y + shapes::ground_height(terrain, x - at.x, z - at.z))
        };
        let Some(scatter) = &object.scatter else {
            let at = object.position + Vec3::Y * height(object.position.x, object.position.z);
            return vec![Transform { translation: at, rotation, scale }];
        };
        let mut random = Random::new(scatter.seed);
        let mut places = Vec::with_capacity(scatter.count);
        for _ in 0..scatter.count * 20 {
            if places.len() == scatter.count {
                break;
            }
            let (u, v) = (random.between(-1.0, 1.0), random.between(-1.0, 1.0));
            let x = object.position.x + u * scatter.area[0] / 2.0;
            let z = object.position.z + v * scatter.area[1] / 2.0;
            let y = height(x, z);
            let outside = scatter.round && u * u + v * v > 1.0;
            if outside || scatter.heights.is_some_and(|[low, high]| y < low || y > high) {
                continue;
            }
            let lean = scatter.tilt.to_radians();
            let turned = Quat::from_rotation_x(random.between(-lean, lean))
                * Quat::from_rotation_z(random.between(-lean, lean))
                * Quat::from_rotation_y(random.between(0.0, std::f32::consts::TAU));
            places.push(Transform {
                translation: Vec3::new(x, y + object.position.y, z),
                rotation: turned * rotation,
                scale: scale * random.between(scatter.sizes[0], scatter.sizes[1]),
            });
        }
        places
    }

    fn solid(&mut self, store: &mut Store, name: &str) -> Handle<SurfaceMaterial> {
        if let Some(made) = self.solids.get(name) {
            return made.clone();
        }
        let material = self.scene.materials.get(name).cloned().unwrap_or_default();
        let mut settings = SurfaceSettings::default();
        if let Some(detail) = &material.detail {
            settings.vary = detail.color.0.to_vec4().truncate().extend(detail.amount);
            settings.pattern =
                (Vec3::ONE / (detail.stretch * detail.size).max(Vec3::splat(0.001))).extend(detail.bump);
        }
        if let Some(cover) = &material.cover {
            settings.cover = cover.color.0.to_vec4().truncate().extend(cover.amount);
        }
        if let Some((top, half)) = self.water {
            settings.water_top = top.extend(1.0);
            settings.water_half = half.extend(0.0);
        }
        // Leaves are thin, so both sides show.
        let thin = material.translucency > 0.0;
        let base = StandardMaterial {
            base_color: material.color.0.into(),
            base_color_texture: material.texture.as_ref().map(|file| store.server.load(file.clone())),
            perceptual_roughness: material.roughness.clamp(0.05, 1.0),
            metallic: material.metallic,
            diffuse_transmission: material.translucency,
            emissive: material.color.0 * material.glow * SKY * 4.0,
            double_sided: thin,
            cull_mode: (!thin).then_some(Face::Back),
            ..default()
        };
        let made = store.solids.add(SurfaceMaterial { base, extension: Surface { settings } });
        self.solids.insert(name.into(), made.clone());
        made
    }

    fn clear(&mut self, store: &mut Store, name: &str) -> Handle<GlassMaterial> {
        if let Some(made) = self.clears.get(name) {
            return made.clone();
        }
        let material = &self.scene.materials[name];
        let base = StandardMaterial {
            // This way of blending adds reflections in full, however clear the
            // glass is, so only the tint is scaled down.
            base_color: (material.color.0 * material.opacity).with_alpha(material.opacity).into(),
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

fn water_material(water: &scene::Water) -> WaterMaterial {
    WaterMaterial {
        base: StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.05,
            specular_transmission: 1.0,
            ior: 1.33,
            reflectance: 0.35,
            ..default()
        },
        extension: Water {
            settings: WaterSettings {
                settings: Vec4::new(water.waves, water.size.length(), 0.0, 0.0),
                tint: water.color.0.to_vec4().truncate().extend(water.clear.max(0.01)),
            },
        },
    }
}

fn has_seed(shape: &Shape) -> bool {
    matches!(shape, Shape::Rock { .. } | Shape::Tube { .. } | Shape::Tree(_) | Shape::Plant(_))
}

fn meshes(object: &Object, version: u32, copies: usize) -> Vec<(Mesh, Look)> {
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
            vec![(shapes::tube(path, *radius, end.unwrap_or(*radius), *gnarl, vary(*seed)), main())]
        }
        Shape::Rock { size, smooth, seed } => {
            let detail = if copies > 20 { 7 } else { 32 };
            vec![(shapes::rock(*size, *smooth, vary(*seed), detail), main())]
        }
        Shape::Terrain(terrain) => vec![(shapes::terrain(terrain), main())],
        Shape::Tank { size, thickness, edges } => {
            let [sheets, corners] = shapes::tank(*size, *thickness);
            let mut parts = vec![(sheets, main())];
            if edges.is_some() {
                parts.push((corners, Look::Named(edges.clone())));
            }
            parts
        }
        Shape::Water(water) => vec![(shapes::water(water.size, water.round), Look::Water(water.clone()))],
        Shape::Tree(tree) => {
            let mut tree = tree.clone();
            tree.seed = vary(tree.seed);
            let [wood, leaves] = shapes::tree(&tree);
            vec![(wood, main()), (leaves, Look::Named(tree.leaf_material))]
        }
        Shape::Plant(plant) => {
            let mut plant = plant.clone();
            plant.seed = vary(plant.seed);
            vec![(shapes::plant(&plant), main())]
        }
        Shape::Model { .. } => Vec::new(),
    }
}

/// Paints the surroundings onto the six sides of a cube.
fn sky_image(sky: &Sky) -> Image {
    const SIZE: u32 = 256;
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
    let mut data = Vec::with_capacity((SIZE * SIZE * 6 * 8) as usize);
    for face in 0..6 {
        for y in 0..SIZE {
            for x in 0..SIZE {
                let u = (x as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;
                let v = (y as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;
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
                let mut color = if to.y > 0.0 {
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
                for part in [color.red, color.green, color.blue, 1.0] {
                    data.extend(f16::from_f32(part).to_le_bytes());
                }
            }
        }
    }
    let size = Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 6 };
    let mut image = Image::new(
        size,
        TextureDimension::D2,
        data,
        TextureFormat::Rgba16Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_view_descriptor =
        Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::Cube), ..default() });
    image
}
