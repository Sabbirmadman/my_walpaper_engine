//! Fog from misters, and the light that falls on everything too small to be lit
//! by the engine. What fog does once it is out is in fall.wesl.

use bevy::{
    asset::embedded_asset,
    ecs::system::SystemParam,
    mesh::MeshVertexBufferLayoutRef,
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::{
        render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError},
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};

use crate::{
    fall::{BLOWN, BubbleMaterial, Speck},
    relief::Relief,
    scene::{self, Object, Scene, Shape},
    shapes::Random,
    water::Pool,
};

pub struct AirPlugin;

impl Plugin for AirPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "air.wesl");
        app.add_plugins(MaterialPlugin::<AirMaterial>::default())
            .add_systems(PostUpdate, light_up.run_if(resource_exists::<Air>));
    }
}

/// Fog and falling drops.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct AirMaterial {
    #[uniform(0)]
    pub shining: Shining,
    #[storage(1, read_only)]
    pub specks: Handle<ShaderBuffer>,
    /// The puffs from far to near, among other things.
    #[storage(2, read_only)]
    pub places: Handle<ShaderBuffer>,
}

impl Material for AirMaterial {
    fn vertex_shader() -> ShaderRef {
        "embedded://terrarium_engine/air.wesl".into()
    }
    fn fragment_shader() -> ShaderRef {
        "embedded://terrarium_engine/air.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // Falling water is seen from both sides.
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

struct Blower {
    at: Vec3,
    way: Vec3,
    mister: scene::Mister,
    /// Part of a puff that is waiting to come out.
    due: f32,
}

#[derive(Resource)]
pub struct Air {
    blowers: Vec<Blower>,
    random: Random,
    /// Light that comes from everywhere.
    pub around: f32,
    clock: f32,
}

impl Air {
    pub fn new(around: f32) -> Self {
        Self { blowers: Vec::new(), random: Random::new(71), around, clock: 0.0 }
    }

    pub fn add_misters(&mut self, scene: &Scene, place: impl Fn(&Object) -> Vec3) {
        for object in &scene.objects {
            let Shape::Mister(mister) = &object.shape else { continue };
            let turn = object.rotation * std::f32::consts::PI / 180.0;
            let way = Quat::from_euler(EulerRot::YXZ, turn.y, turn.x, turn.z) * Vec3::Y;
            let mouth = place(object) + way * 0.24 * Vec3::from(object.scale).y;
            self.blowers.push(Blower { at: mouth, way, mister: mister.clone(), due: 0.0 });
        }
    }

    fn spread(&mut self) -> Vec3 {
        Vec3::from_array(std::array::from_fn(|_| self.random.between(-1.0, 1.0)))
    }

    /// Fog comes out of the misters.
    pub fn blow(&mut self, seconds: f32) -> Vec<Speck> {
        self.clock += seconds;
        let mut puffs = Vec::new();
        for i in 0..self.blowers.len() {
            let Blower { at, way, mister, .. } = &self.blowers[i];
            let (at, way, mister) = (*at, *way, mister.clone());
            if let Some([runs, rests]) = mister.runs
                && self.clock % (runs + rests).max(0.1) > runs
            {
                continue;
            }
            self.blowers[i].due += seconds * 11.0 * mister.amount.clamp(0.0, 4.0);
            while self.blowers[i].due > 1.0 {
                self.blowers[i].due -= 1.0;
                if puffs.len() >= BLOWN {
                    break;
                }
                puffs.push(Speck {
                    at: at + self.spread() * 0.02,
                    size: 0.1,
                    speed: way * 2.6 * mister.speed + self.spread() * 0.7 * mister.speed,
                    lasts: mister.lasts.max(0.5) * self.random.between(0.7, 1.3),
                    state: self.random.between(0.05, 0.11),
                    seed: self.random.unit() * 40.0,
                    extra: mister.color.0.to_vec3().extend(1.0),
                    ..default()
                });
            }
        }
        puffs
    }
}

/// Matches `Lamp` in specks.wesl.
#[derive(Clone, Copy, Default, PartialEq, ShaderType)]
pub struct Lamp {
    at: Vec3,
    /// The cosines at the edge of its cone, and where it is full.
    outer: f32,
    way: Vec3,
    inner: f32,
    light: Vec4,
}

/// Matches `Shining` in specks.wesl.
#[derive(Clone, Default, PartialEq, ShaderType)]
pub struct Shining {
    /// The walls that keep the air in: lowest corner, then highest.
    low: Vec4,
    high: Vec4,
    around: f32,
    count: u32,
    lamps: [Lamp; 24],
}

/// Where light comes from, for things too small to be lit by the engine.
#[derive(SystemParam)]
pub struct Lamps<'w, 's> {
    air: Res<'w, Air>,
    lamps: Query<'w, 's, (&'static PointLight, &'static GlobalTransform)>,
    spots: Query<'w, 's, (&'static SpotLight, &'static GlobalTransform)>,
}

impl Lamps<'_, '_> {
    fn all(&self) -> Shining {
        let part = (4.0 * std::f32::consts::PI).powi(2);
        let light =
            |color: Color, strength: f32| (LinearRgba::from(color).to_vec3() * strength / part).extend(0.0);
        let lamps = self.lamps.iter().map(|(lamp, place)| Lamp {
            at: place.translation(),
            outer: -3.0,
            way: Vec3::NEG_Y,
            inner: -2.0,
            light: light(lamp.color, lamp.intensity),
        });
        let spots = self.spots.iter().map(|(spot, place)| Lamp {
            at: place.translation(),
            outer: spot.outer_angle.cos(),
            way: place.forward().as_vec3(),
            inner: spot.inner_angle.cos(),
            light: light(spot.color, spot.intensity),
        });
        let mut shining = Shining { around: self.air.around, ..default() };
        for (place, lamp) in shining.lamps.iter_mut().zip(lamps.chain(spots)) {
            *place = lamp;
            shining.count += 1;
        }
        shining
    }
}

/// Tells the shaders where light comes from, whenever that has changed.
fn light_up(
    lamps: Lamps,
    pool: Res<Pool>,
    relief: Option<Res<Relief>>,
    mut airs: ResMut<Assets<AirMaterial>>,
    mut bubbles: ResMut<Assets<BubbleMaterial>>,
) {
    let mut shining = lamps.all();
    (shining.low, shining.high) = (Vec4::splat(-1e6), Vec4::splat(1e6));
    if relief.is_some_and(|relief| relief.closed) {
        let (middle, half, _) = pool.walls();
        let (low, high) = (middle - half, middle + half);
        (shining.low, shining.high) =
            (Vec4::new(low.x, -1e6, low.y, 0.0), Vec4::new(high.x, 1e6, high.y, 0.0));
    }
    let old: Vec<_> = airs.iter().filter(|(_, air)| air.shining != shining).map(|(id, _)| id).collect();
    for id in old {
        if let Some(mut air) = airs.get_mut(id) {
            air.shining = shining.clone();
        }
    }
    let old: Vec<_> = bubbles.iter().filter(|(_, one)| one.shining != shining).map(|(id, _)| id).collect();
    for id in old {
        if let Some(mut bubble) = bubbles.get_mut(id) {
            bubble.shining = shining.clone();
        }
    }
}
