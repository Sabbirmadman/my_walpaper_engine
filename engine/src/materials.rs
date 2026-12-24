//! The engine's own materials, and what water does to things.

use std::{collections::HashMap, sync::OnceLock};

use bevy::{
    asset::{AssetId, embedded_asset},
    gltf::{GltfMaterial, GltfMaterialExtras},
    light::NotShadowCaster,
    mesh::{MeshTag, MeshVertexBufferLayoutRef},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::{
        render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError},
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
    world_serialization::WorldInstanceReady,
};

use crate::{
    pace::Pace,
    physics::Physics,
    roam::Roamer,
    soil::Soil,
    sway::{self, Sway},
    water::Pool,
};

pub type SurfaceMaterial = ExtendedMaterial<StandardMaterial, Surface>;
pub type FinMaterial = ExtendedMaterial<StandardMaterial, Fin>;
pub type GlassMaterial = ExtendedMaterial<StandardMaterial, Glass>;
pub type WaterMaterial = ExtendedMaterial<StandardMaterial, Water>;

/// Matches `Surface` in surface.wesl.
#[derive(Asset, TypePath, AsBindGroup, Clone, Default)]
#[bind_group_data(Gives)]
pub struct Surface {
    #[uniform(100)]
    pub settings: SurfaceSettings,
    #[texture(101)]
    #[sampler(102)]
    pub color: Option<Handle<Image>>,
    #[texture(103)]
    pub normal: Option<Handle<Image>>,
    #[texture(104)]
    pub rough: Option<Handle<Image>>,
    #[texture(105)]
    #[sampler(106)]
    pub cover_color: Option<Handle<Image>>,
    #[texture(107)]
    pub cover_normal: Option<Handle<Image>>,
    #[texture(108)]
    pub steep_color: Option<Handle<Image>>,
    #[texture(109)]
    pub steep_normal: Option<Handle<Image>>,
    /// The breeze, the animals that leaves make room for, and what pushed them.
    /// There is only one such list.
    #[storage(110, read_only)]
    pub life: Handle<ShaderBuffer>,
}

/// Whether it is leaves, which move and give way to animals.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Gives(bool);

impl From<&Surface> for Gives {
    fn from(surface: &Surface) -> Self {
        Self(surface.settings.state.w > 0.5)
    }
}

/// The shader that moves leaves.
static BEND: OnceLock<Handle<Shader>> = OnceLock::new();

/// Most animals that leaves make room for, the largest first.
const PASSERS: usize = 24;

#[derive(ShaderType, Clone, Default)]
pub struct SurfaceSettings {
    pub vary: Vec4,
    pub pattern: Vec4,
    pub cover: Vec4,
    pub water_top: Vec4,
    pub water_half: Vec4,
    pub scan: Vec4,
    pub cover_scan: Vec4,
    pub steep: Vec4,
    pub steep_scan: Vec4,
    /// Whether it is skin (the second), whose tag says how wet it is, and
    /// whether it can be seen through (the third), and whether it is leaves.
    pub state: Vec4,
}

impl MaterialExtension for Surface {
    fn fragment_shader() -> ShaderRef {
        "embedded://terrarium_engine/surface.wesl".into()
    }

    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if key.bind_group_data.0
            && let Some(bend) = BEND.get()
        {
            descriptor.vertex.shader = bend.clone();
        }
        Ok(())
    }
}

/// Skin that can be seen through, such as fins and wings.
#[derive(Asset, TypePath, AsBindGroup, Clone, Default)]
pub struct Fin {}

impl MaterialExtension for Fin {
    fn fragment_shader() -> ShaderRef {
        "embedded://terrarium_engine/fin.wesl".into()
    }

    fn prepass_fragment_shader() -> ShaderRef {
        "embedded://terrarium_engine/fin.wesl".into()
    }
}

/// Matches `Water` in water.wesl.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct Water {
    #[uniform(100)]
    pub settings: WaterSettings,
    /// How the water stands in each column, if the card moves it.
    #[storage(101, read_only)]
    pub drawn: Handle<ShaderBuffer>,
}

#[derive(ShaderType, Clone)]
pub struct WaterSettings {
    pub settings: Vec4,
    pub tint: Vec4,
    pub bounds: Vec4,
    /// Columns along x and z and how wide one is, or nothing if it lies still.
    /// The last is 1 if it is not to mirror what stands around it.
    pub columns: Vec4,
}

impl MaterialExtension for Water {
    fn vertex_shader() -> ShaderRef {
        "embedded://terrarium_engine/water.wesl".into()
    }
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
pub struct Glass {}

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

/// What materials from model files need to know about the open scene.
#[derive(Resource, Default)]
pub struct SceneLook {
    /// Middle of the water's surface when it is full, and half its size.
    pub water: Option<(Vec3, Vec3)>,
    /// The middle of the tank and half its size.
    pub tank: Option<(Vec3, Vec3)>,
    /// How high it stands now, unless it is full.
    pub line: Option<f32>,
    /// Up to where nothing grew when the scene was opened. What grows later
    /// takes longer than anyone looks on.
    bare: f32,
    /// By where they come from and whether they are leaves.
    made: HashMap<(AssetId<GltfMaterial>, bool), Handle<SurfaceMaterial>>,
    /// The skins of animals, and those that can be seen through. All of a kind
    /// share them, so that they can be drawn together.
    skins: HashMap<AssetId<StandardMaterial>, Handle<SurfaceMaterial>>,
    fins: HashMap<AssetId<StandardMaterial>, Handle<FinMaterial>>,
    /// Lights on animals that flash, such as fireflies.
    lamps: HashMap<AssetId<StandardMaterial>, Lamp>,
}

/// All animals of one kind share their lamp, so they flash together, as many
/// fireflies really do, and only one material changes.
struct Lamp {
    surface: Handle<SurfaceMaterial>,
    full: LinearRgba,
    every: f32,
    shown: f32,
}

impl SceneLook {
    pub fn new(water: Option<(Vec3, Vec3)>) -> Self {
        Self { water, bare: water.map_or(-1e9, |(top, _)| top.y), ..default() }
    }

    /// Uses the surfaces again that were made around the same water.
    pub fn go_on_from(&mut self, before: SceneLook) {
        if (self.water, self.tank) == (before.water, before.tank) {
            *self = before;
        }
    }

    /// Lets go of the surfaces whose model is not in memory any more.
    pub fn tidy(&mut self, own: &Assets<GltfMaterial>, usual: &Assets<StandardMaterial>) {
        self.made.retain(|(id, _), _| own.contains(*id));
        self.skins.retain(|id, _| usual.contains(*id));
        self.fins.retain(|id, _| usual.contains(*id));
        self.lamps.retain(|id, _| usual.contains(*id));
    }

    /// Up to where things are wet.
    pub fn line(&self) -> f32 {
        self.line.or(self.water.map(|(top, _)| top.y)).unwrap_or(f32::MIN)
    }

    pub fn settings(&self) -> SurfaceSettings {
        let mut settings = SurfaceSettings::default();
        // The ground is cut off by the glass there, with or without water.
        if let Some((middle, half)) = self.tank {
            settings.water_top = middle.with_y(-1e9).extend(0.0);
            settings.water_half = half.extend(self.bare);
        }
        if let Some((top, half)) = self.water {
            let base = top.y - 2.0 * half.y;
            let there = if self.line() > base + 0.003 { 1.0 } else { 0.0 };
            settings.water_top = top.with_y(self.line()).extend(there);
            settings.water_half = half.with_y(base).extend(self.bare);
        }
        settings
    }

    /// The same surface for every copy of a piece, so they can be drawn together.
    pub fn surface(
        &mut self,
        id: AssetId<GltfMaterial>,
        is_leaves: bool,
        base: impl FnOnce() -> StandardMaterial,
        surfaces: &mut Assets<SurfaceMaterial>,
    ) -> Handle<SurfaceMaterial> {
        if let Some(made) = self.made.get(&(id, is_leaves)) {
            return made.clone();
        }
        let mut base = base();
        if matches!(base.alpha_mode, AlphaMode::Mask(_)) {
            // Cut-out pictures are leaves, which glow against the light.
            base.diffuse_transmission = 0.35;
            base.perceptual_roughness = base.perceptual_roughness.max(0.55);
        }
        let mut settings = self.settings();
        settings.state.w = if is_leaves { 1.0 } else { 0.0 };
        let extension = Surface { settings, ..default() };
        let made = surfaces.add(SurfaceMaterial { base, extension });
        self.made.insert((id, is_leaves), made.clone());
        made
    }
}

/// An animal's skin: glossy in water, and drying slowly on land.
#[derive(Component)]
pub struct Skin {
    wet: f32,
    shown: f32,
    /// What it is drawn as. The shader finds how wet it is in their tags.
    parts: Vec<Entity>,
}

impl Skin {
    /// Makes another version of one of its parts as wet as that one.
    pub fn share(&mut self, part: Entity, version: Entity) {
        if self.parts.contains(&part) {
            self.parts.push(version);
            self.shown = -1.0;
        }
    }
}

#[cfg(test)]
impl Skin {
    pub fn of(parts: Vec<Entity>) -> Self {
        Self { wet: 0.0, shown: -1.0, parts }
    }

    pub fn count(&self) -> usize {
        self.parts.len()
    }
}

/// Seconds until a wet animal is dry.
const DRYING: f32 = 45.0;

/// Seconds from one flash to the next, which a model file says in the extras of
/// a glowing material: `{"flash": 2}`.
fn flash(extras: Option<&GltfMaterialExtras>) -> Option<f32> {
    let extras: serde_json::Value = serde_json::from_str(&extras?.value).ok()?;
    let every = extras.get("flash")?.as_f64()? as f32;
    (every.is_finite() && every > 0.0).then_some(every)
}

/// How bright a lamp is, from 0 to 1: it swells, fades more slowly, and goes out.
fn brightness(seconds: f64, every: f32) -> f32 {
    let at = (seconds / every as f64).fract() as f32;
    let light = if at < 0.2 { at / 0.2 } else { 1.0 - (at - 0.2) / 0.4 }.clamp(0.0, 1.0);
    light * light * (3.0 - 2.0 * light)
}

fn flash_lamps(
    mut look: ResMut<SceneLook>,
    mut surfaces: ResMut<Assets<SurfaceMaterial>>,
    mut pace: ResMut<Pace>,
    time: Res<Time>,
) {
    for lamp in look.lamps.values_mut() {
        let light = brightness(time.elapsed_secs_f64(), lamp.every);
        if light == lamp.shown {
            continue;
        }
        if let Some(mut surface) = surfaces.get_mut(&lamp.surface) {
            surface.base.emissive = lamp.full * light;
            lamp.shown = light;
            pace.wake();
        }
    }
}

/// Gives a whole model from a file the engine's surfaces, once it appears.
pub fn dress(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    children: Query<&Children>,
    plain: Query<(&MeshMaterial3d<StandardMaterial>, Option<&GltfMaterialExtras>)>,
    materials: Res<Assets<StandardMaterial>>,
    (mut surfaces, mut fins): (ResMut<Assets<SurfaceMaterial>>, ResMut<Assets<FinMaterial>>),
    mut look: ResMut<SceneLook>,
) {
    let mut parts = Vec::new();
    for part in children.iter_descendants(ready.entity) {
        let Ok((old, extras)) = plain.get(part) else { continue };
        let Some(base) = materials.get(&old.0) else { continue };
        if matches!(base.alpha_mode, AlphaMode::Blend) {
            // Bevy draws see-through things after the water, which would hide them.
            let fin = look.fins.entry(old.0.id()).or_insert_with(|| {
                let base = StandardMaterial { alpha_mode: AlphaMode::Mask(0.0), ..base.clone() };
                fins.add(FinMaterial { base, extension: Fin {} })
            });
            commands
                .entity(part)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert((MeshMaterial3d(fin.clone()), NotShadowCaster));
            continue;
        }
        let mut settings = look.settings();
        settings.state = Vec4::new(0.0, 1.0, 0.0, 0.0);
        let add = || {
            surfaces.add(SurfaceMaterial { base: base.clone(), extension: Surface { settings, ..default() } })
        };
        let surface = match flash(extras) {
            Some(every) => {
                let new = || Lamp { surface: add(), full: base.emissive, every, shown: -1.0 };
                &look.lamps.entry(old.0.id()).or_insert_with(new).surface
            }
            None => {
                parts.push(part);
                look.skins.entry(old.0.id()).or_insert_with(add)
            }
        };
        commands
            .entity(part)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert((MeshMaterial3d(surface.clone()), MeshTag::new(0)));
    }
    commands.entity(ready.entity).insert(Skin { wet: 0.0, shown: -1.0, parts });
}

fn soak_and_dry(
    mut skins: Query<(&GlobalTransform, &mut Skin)>,
    mut tags: Query<&mut MeshTag>,
    pool: Res<Pool>,
    soil: Option<Res<Soil>>,
    time: Res<Time>,
) {
    for (place, mut skin) in &mut skins {
        let change = if pool.covers(place.translation(), soil.as_deref()) { 2.0 } else { -1.0 / DRYING };
        skin.wet = (skin.wet + change * time.delta_secs()).clamp(0.0, 1.0);
        if (skin.wet - skin.shown).abs() < 0.02 {
            continue;
        }
        skin.shown = skin.wet;
        let mut parts = tags.iter_many_mut(&skin.parts);
        while let Some(Ok(mut tag)) = parts.fetch_next() {
            tag.value = skin.wet.to_bits();
        }
    }
}

/// Tells the leaves how the air moves, who is among them, and what pushed them.
fn make_way(
    roamers: Query<&Roamer>,
    physics: Option<Res<Physics>>,
    sway: Res<Sway>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut before: Local<Vec<Vec4>>,
) {
    let mut passers = Vec::new();
    for (roamer, physics) in physics.iter().flat_map(|physics| roamers.iter().map(move |one| (one, physics)))
    {
        if !roamer.on_foot() || roamer.is_away() {
            continue;
        }
        let body = physics.body(roamer.body);
        let (half, turn) = (roamer.build.all, *body.rotation());
        // Every leaf looks at each of them, so only those that touch some count.
        if sway::is_in(&physics.leaves, body.translation(), half.max_element()) {
            passers.push([
                body.translation().extend(half.x),
                (turn * Vec3::Z).extend(half.z),
                (turn * Vec3::Y).extend(half.y),
            ]);
        }
    }
    passers.sort_by(|a, b| b[1].w.total_cmp(&a[1].w));
    passers.resize(PASSERS, [Vec4::ZERO; 3]);
    let mut all = vec![Vec4::new(sway.breeze, 0.0, 0.0, 0.0)];
    all.extend(passers.into_iter().flatten());
    all.extend(sway.list().flatten());
    if *before != all {
        // There is only this one, so it is what a surface has without being told.
        let _ = buffers.insert(AssetId::default(), ShaderBuffer::from(all.clone()));
        *before = all;
    }
}

pub struct MaterialsPlugin;

impl Plugin for MaterialsPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "bend.wesl");
        embedded_asset!(app, "fin.wesl");
        embedded_asset!(app, "surface.wesl");
        embedded_asset!(app, "glass.wesl");
        embedded_asset!(app, "water.wesl");
        app.add_plugins(MaterialPlugin::<SurfaceMaterial>::default())
            .add_plugins(MaterialPlugin::<FinMaterial>::default())
            .add_plugins(MaterialPlugin::<GlassMaterial>::default())
            .add_plugins(MaterialPlugin::<WaterMaterial>::default())
            .init_resource::<SceneLook>()
            .init_resource::<Sway>()
            .add_systems(Update, (soak_and_dry, flash_lamps))
            .add_systems(PostUpdate, make_way);
        let shaders = app.world().resource::<AssetServer>();
        BEND.get_or_init(|| shaders.load("embedded://terrarium_engine/bend.wesl"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lamp_swells_fades_and_goes_out() {
        assert!((brightness(0.4, 2.0) - 1.0).abs() < 1e-4);
        assert!(brightness(0.2, 2.0) < 0.6 && brightness(0.8, 2.0) < 0.6);
        assert_eq!(brightness(1.5, 2.0), 0.0);
        assert!((brightness(0.4 + 2.0e7, 2.0) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn a_model_file_says_how_often_it_flashes() {
        let extras = |value: &str| GltfMaterialExtras { value: value.into() };
        assert_eq!(flash(Some(&extras(r#"{"flash": 2}"#))), Some(2.0));
        assert_eq!(flash(Some(&extras(r#"{"flash": 0}"#))), None);
        assert_eq!(flash(Some(&extras("{}"))), None);
        assert_eq!(flash(None), None);
    }
}
