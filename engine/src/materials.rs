//! The engine's own materials, and what water does to things.

use std::collections::HashMap;

use bevy::{
    asset::{AssetId, embedded_asset},
    gltf::GltfMaterial,
    light::NotShadowCaster,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::{
        render_resource::{AsBindGroup, ShaderType},
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
    world_serialization::WorldInstanceReady,
};

use crate::{soil::Soil, water::Pool};

pub type SurfaceMaterial = ExtendedMaterial<StandardMaterial, Surface>;
pub type FinMaterial = ExtendedMaterial<StandardMaterial, Fin>;
pub type GlassMaterial = ExtendedMaterial<StandardMaterial, Glass>;
pub type WaterMaterial = ExtendedMaterial<StandardMaterial, Water>;

/// Matches `Surface` in surface.wesl.
#[derive(Asset, TypePath, AsBindGroup, Clone, Default)]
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
}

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
    /// How wet it is, whether it is skin, and whether it can be seen through.
    pub state: Vec4,
}

impl MaterialExtension for Surface {
    fn fragment_shader() -> ShaderRef {
        "embedded://terrarium_engine/surface.wesl".into()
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
        base: impl FnOnce() -> StandardMaterial,
        surfaces: &mut Assets<SurfaceMaterial>,
    ) -> Handle<SurfaceMaterial> {
        if let Some(made) = self.made.get(&id) {
            return made.clone();
        }
        let mut base = base();
        if matches!(base.alpha_mode, AlphaMode::Mask(_)) {
            // Cut-out pictures are leaves, which glow against the light.
            base.diffuse_transmission = 0.35;
            base.perceptual_roughness = base.perceptual_roughness.max(0.55);
        }
        let extension = Surface { settings: self.settings(), ..default() };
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
    (mut surfaces, mut fins): (ResMut<Assets<SurfaceMaterial>>, ResMut<Assets<FinMaterial>>),
    look: Res<SceneLook>,
) {
    let mut own_fins: HashMap<AssetId<StandardMaterial>, Handle<FinMaterial>> = HashMap::new();
    let mut own: HashMap<AssetId<StandardMaterial>, Handle<SurfaceMaterial>> = HashMap::new();
    for part in children.iter_descendants(ready.entity) {
        let Ok(old) = plain.get(part) else { continue };
        let Some(base) = materials.get(&old.0) else { continue };
        if matches!(base.alpha_mode, AlphaMode::Blend) {
            // Bevy draws see-through things after the water, which would hide them.
            let fin = own_fins.entry(old.0.id()).or_insert_with(|| {
                let base = StandardMaterial { alpha_mode: AlphaMode::Mask(0.0), ..base.clone() };
                fins.add(FinMaterial { base, extension: Fin {} })
            });
            commands
                .entity(part)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert((MeshMaterial3d(fin.clone()), NotShadowCaster));
            continue;
        }
        let surface = own.entry(old.0.id()).or_insert_with(|| {
            let mut settings = look.settings();
            settings.state = Vec4::new(0.0, 1.0, 0.0, 0.0);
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

pub struct MaterialsPlugin;

impl Plugin for MaterialsPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "fin.wesl");
        embedded_asset!(app, "surface.wesl");
        embedded_asset!(app, "glass.wesl");
        embedded_asset!(app, "water.wesl");
        app.add_plugins(MaterialPlugin::<SurfaceMaterial>::default())
            .add_plugins(MaterialPlugin::<FinMaterial>::default())
            .add_plugins(MaterialPlugin::<GlassMaterial>::default())
            .add_plugins(MaterialPlugin::<WaterMaterial>::default())
            .init_resource::<SceneLook>()
            .add_systems(Update, soak_and_dry);
    }
}
