//! The engine's own materials, and what water does to things.

use std::{collections::HashMap, sync::OnceLock};

use bevy::{
    asset::{AssetId, embedded_asset},
    gltf::GltfMaterial,
    mesh::MeshVertexBufferLayoutRef,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::{
        render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError},
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
    world_serialization::WorldInstanceReady,
};

use crate::{physics::Physics, roam::Roamer, soil::Soil, sway::Sway, water::Pool};

pub type SurfaceMaterial = ExtendedMaterial<StandardMaterial, Surface>;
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
    /// The animals that leaves make room for, and what pushed them. There is
    /// only one such list.
    #[storage(110, read_only)]
    pub passers: Handle<ShaderBuffer>,
}

/// Whether it is leaves, which give way to animals.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Gives(bool);

impl From<&Surface> for Gives {
    fn from(surface: &Surface) -> Self {
        Self(surface.settings.state.w > 0.5)
    }
}

/// The shader that bends leaves.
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
    /// How wet it is, whether it is skin, whether it can be seen through, and
    /// whether it is leaves.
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

/// Matches `Water` in water.wesl.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct Water {
    #[uniform(100)]
    pub settings: WaterSettings,
}

#[derive(ShaderType, Clone)]
pub struct WaterSettings {
    pub settings: Vec4,
    pub tint: Vec4,
    pub bounds: Vec4,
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
    /// Middle of the water's surface, and half its size.
    pub water: Option<(Vec3, Vec3)>,
    made: HashMap<AssetId<GltfMaterial>, Handle<SurfaceMaterial>>,
}

impl SceneLook {
    pub fn new(water: Option<(Vec3, Vec3)>) -> Self {
        Self { water, made: HashMap::new() }
    }

    pub fn settings(&self) -> SurfaceSettings {
        let mut settings = SurfaceSettings::default();
        if let Some((top, half)) = self.water {
            settings.water_top = top.extend(1.0);
            settings.water_half = half.extend(0.0);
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
        if let Some(made) = self.made.get(&id) {
            return made.clone();
        }
        let mut base = base();
        let mut settings = self.settings();
        if matches!(base.alpha_mode, AlphaMode::Mask(_)) {
            // Cut-out pictures are leaves, which glow against the light.
            base.diffuse_transmission = 0.35;
            base.perceptual_roughness = base.perceptual_roughness.max(0.55);
        }
        settings.state.w = if is_leaves { 1.0 } else { 0.0 };
        let extension = Surface { settings, ..default() };
        let made = surfaces.add(SurfaceMaterial { base, extension });
        self.made.insert(id, made.clone());
        made
    }
}

/// An animal's skin: glossy in water, and drying slowly on land.
#[derive(Component)]
pub struct Skin {
    wet: f32,
    shown: f32,
    surfaces: Vec<Handle<SurfaceMaterial>>,
}

/// Seconds until a wet animal is dry.
const DRYING: f32 = 45.0;

/// Gives a whole model from a file the engine's surfaces, once it appears.
pub fn dress(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    children: Query<&Children>,
    plain: Query<&MeshMaterial3d<StandardMaterial>>,
    materials: Res<Assets<StandardMaterial>>,
    mut surfaces: ResMut<Assets<SurfaceMaterial>>,
    look: Res<SceneLook>,
) {
    let mut own: HashMap<AssetId<StandardMaterial>, Handle<SurfaceMaterial>> = HashMap::new();
    for part in children.iter_descendants(ready.entity) {
        let Ok(old) = plain.get(part) else { continue };
        let Some(base) = materials.get(&old.0) else { continue };
        let surface = own.entry(old.0.id()).or_insert_with(|| {
            let mut settings = look.settings();
            let clear = matches!(base.alpha_mode, AlphaMode::Blend);
            settings.state = Vec4::new(0.0, 1.0, if clear { 1.0 } else { 0.0 }, 0.0);
            surfaces.add(SurfaceMaterial { base: base.clone(), extension: Surface { settings, ..default() } })
        });
        commands
            .entity(part)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(surface.clone()));
    }
    commands.entity(ready.entity).insert(Skin {
        wet: 0.0,
        shown: -1.0,
        surfaces: own.into_values().collect(),
    });
}

fn soak_and_dry(
    mut skins: Query<(&GlobalTransform, &mut Skin)>,
    mut surfaces: ResMut<Assets<SurfaceMaterial>>,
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
        for surface in &skin.surfaces {
            if let Some(mut surface) = surfaces.get_mut(surface) {
                surface.extension.settings.state.x = skin.wet;
            }
        }
    }
}

/// Tells the leaves who is where, and what pushed them.
fn make_way(
    roamers: Query<&Roamer>,
    physics: Option<Res<Physics>>,
    sway: Res<Sway>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut before: Local<Vec<Vec4>>,
) {
    let mut passers: Vec<_> = physics
        .iter()
        .flat_map(|physics| {
            roamers.iter().filter(|roamer| roamer.on_foot() && !roamer.is_away()).map(|roamer| {
                let body = physics.body(roamer.body);
                let (half, turn) = (roamer.build.all, *body.rotation());
                [
                    body.translation().extend(half.x),
                    (turn * Vec3::Z).extend(half.z),
                    (turn * Vec3::Y).extend(half.y),
                ]
            })
        })
        .collect();
    passers.sort_by(|a, b| b[1].w.total_cmp(&a[1].w));
    passers.resize(PASSERS, [Vec4::ZERO; 3]);
    let mut all = passers.concat();
    all.extend(sway.list().flatten());
    if *before != all {
        let _ = buffers.insert(AssetId::default(), ShaderBuffer::from(all.clone()));
        *before = all;
    }
}

pub struct MaterialsPlugin;

impl Plugin for MaterialsPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "surface.wesl");
        embedded_asset!(app, "bend.wesl");
        embedded_asset!(app, "glass.wesl");
        embedded_asset!(app, "water.wesl");
        app.add_plugins(MaterialPlugin::<SurfaceMaterial>::default())
            .add_plugins(MaterialPlugin::<GlassMaterial>::default())
            .add_plugins(MaterialPlugin::<WaterMaterial>::default())
            .init_resource::<SceneLook>()
            .init_resource::<Sway>()
            .add_systems(Update, soak_and_dry)
            .add_systems(PostUpdate, make_way);
        let shaders = app.world().resource::<AssetServer>();
        BEND.get_or_init(|| shaders.load("embedded://terrarium_engine/bend.wesl"));
    }
}
