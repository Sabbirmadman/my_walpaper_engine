//! The view for making scenes, like the editor of a game engine: an outline
//! around the real shape of a thing, its name and place beside it, arrows for
//! the three directions, a floor grid, and a list of what is wrong. While a
//! scene is being made, it shows each new thing as it gets its place.
//!
//! None of this is there, or costs anything, until it is asked for.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use bevy::{
    asset::embedded_asset,
    camera::{
        CameraOutputMode, RenderTarget,
        primitives::Aabb,
        visibility::{NoFrustumCulling, RenderLayers, VisibilityRange},
    },
    core_pipeline::{
        fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin},
        tonemapping::{DebandDither, Tonemapping},
    },
    ecs::entity_disabling::Disabled,
    light::NotShadowCaster,
    mesh::{MeshVertexBufferLayoutRef, skinning::SkinnedMesh},
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::{
        RenderApp,
        extract_component::ExtractComponent,
        render_resource::{
            AsBindGroup, BlendState, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
        },
    },
    shader::ShaderRef,
    transform::TransformSystems,
};

use crate::{
    camera::Eye,
    check::{Checks, Drawn, Kind, Known, Tag, Trouble},
    follow::{self, Animals, Follow},
    hud::{self, Paint},
    library::Part,
    materials::SurfaceMaterial,
    pace::Pace,
    physics::Physics,
    scene::{Object, Scene, Shape},
    soil::Soil,
};

/// Only the camera for outlines sees the flat shapes.
const LAYER: usize = 6;

const CHOSEN: Color = Color::srgb(1.0, 0.56, 0.08);
const BAD: Color = Color::srgb(1.0, 0.2, 0.18);
const DONE: Color = Color::srgb(0.35, 0.88, 0.52);
const TEXT: Color = Color::srgb(0.95, 0.97, 0.98);
const QUIET: Color = Color::srgb(0.66, 0.72, 0.76);
const PANEL: Color = Color::srgba(0.045, 0.055, 0.065, 0.86);
const AXES: [(Vec3, Color, &str); 3] = [
    (Vec3::X, Color::srgb(0.96, 0.27, 0.3), "X"),
    (Vec3::Y, Color::srgb(0.5, 0.84, 0.2), "Y"),
    (Vec3::Z, Color::srgb(0.24, 0.55, 1.0), "Z"),
];

/// Which things have a line around them.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Around {
    /// What is chosen or being placed, and with the grid what is wrong.
    #[default]
    Needed,
    All,
}

/// One object of the scene that is getting its place.
#[derive(Clone)]
struct Step {
    object: usize,
    name: String,
    /// What it is, in a word.
    what: &'static str,
    /// Where it is, if it has no shape of its own to draw a line around.
    room: Option<(Vec3, Vec3)>,
    is_ground: bool,
    copies: usize,
    seconds: f32,
}

#[derive(Resource, Default)]
pub struct Editor {
    pub around: Around,
    /// Whether to show new things one after the other.
    pub building: bool,
    /// A spot in the picture, from 0 to 1, where something was clicked.
    pub pick: Option<Vec2>,
    chosen: Option<(usize, usize)>,
    /// Every object of the open scene, and what the file says about it.
    objects: Vec<Step>,
    known: BTreeMap<(String, usize), String>,
    steps: VecDeque<Step>,
    placed: Vec<Step>,
    /// Seconds since the first of `steps` began.
    since: f32,
    /// Seconds of waiting for model files.
    waited: f32,
    hiding: bool,
    title: String,
    /// How clearly the keys for walking around are shown, from 0 to 1.
    pub keys: Option<f32>,
}

impl Editor {
    /// Takes note of a scene that was just opened. What is new in it, or has
    /// changed, is shown while it gets its place.
    pub fn opened(&mut self, scene: &Scene) {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        let mut known = BTreeMap::new();
        let mut new = Vec::new();
        // What was still waiting for its place goes on waiting: while a scene is
        // being written, the next part can come before the last one is shown.
        let mut before: HashMap<&str, usize> = HashMap::new();
        let mut waiting = Vec::new();
        for step in &self.objects {
            let count = before.entry(&step.name).or_default();
            *count += 1;
            if self.steps.iter().any(|other| other.object == step.object) {
                waiting.push((step.name.clone(), *count));
            }
        }
        self.objects.clear();
        for (i, object) in scene.objects.iter().enumerate() {
            let count = counts.entry(&object.name).or_default();
            *count += 1;
            let key = (object.name.clone(), *count);
            let about = format!("{object:?}");
            let step = Step::new(i, object);
            self.objects.push(step.clone());
            if self.known.get(&key) != Some(&about) || waiting.contains(&key) {
                new.push(step);
            }
            known.insert(key, about);
        }
        self.known = known;
        self.title.clone_from(&scene.name);
        self.chosen = None;
        // Steps of the scene before would hide things of this one.
        self.start(if self.building { new } else { Vec::new() });
    }

    /// Nothing is chosen any more.
    pub fn let_go(&mut self) {
        (self.pick, self.chosen) = (None, None);
    }

    /// Shows how the whole scene is put together, once more.
    pub fn again(&mut self) {
        self.building = true;
        self.start(self.objects.clone());
    }

    fn start(&mut self, mut new: Vec<Step>) {
        // The ground first, as everything stands on it.
        new.sort_by_key(|step| !step.is_ground);
        // A large scene shouldn't take minutes.
        let whole: f32 = new.iter().map(|step| step.seconds).sum();
        let faster = (45.0 / whole.max(1.0)).min(1.0);
        new.iter_mut().for_each(|step| step.seconds *= faster);
        self.steps = new.into();
        self.placed.clear();
        (self.since, self.waited) = (0.0, 0.0);
        self.hiding = !self.steps.is_empty();
    }

    /// Whether anything is drawn over the picture.
    fn is_open(&self, grid: bool) -> bool {
        grid || self.around == Around::All || self.chosen.is_some() || !self.steps.is_empty()
    }

    /// How many copies of the first step have their place by now.
    fn shown(&self) -> usize {
        self.steps.front().map_or(0, |step| {
            // The last quarter of its time is for looking at it.
            let part = (self.since / (0.75 * step.seconds)).min(1.0);
            ((step.copies as f32 * part).ceil() as usize).max(1)
        })
    }

    /// Whether a thing is still to come.
    fn is_waiting(&self, tag: &Tag) -> bool {
        let first = self.steps.front().filter(|step| step.object == tag.object);
        if first.is_some() {
            return tag.nth >= self.shown() || self.since == 0.0;
        }
        self.steps.iter().any(|step| step.object == tag.object)
    }
}

impl Step {
    fn new(i: usize, object: &Object) -> Self {
        let (what, room) = match &object.shape {
            Shape::Terrain(_) => ("ground", None),
            Shape::Water(water) => {
                let half = Vec3::new(water.size.x, 0.0, water.size.z) / 2.0;
                ("water", Some((object.position - half, object.position + half + Vec3::Y * water.size.y)))
            }
            Shape::Mister(_) => ("mist", None),
            _ => ("", None),
        };
        let copies = object.scatter.as_ref().map_or(1, |scatter| scatter.count.max(1));
        Self {
            object: i,
            name: if object.name.is_empty() { format!("object {}", i + 1) } else { object.name.clone() },
            what,
            room,
            is_ground: what == "ground",
            copies,
            seconds: if what == "ground" { 1.8 } else { (0.9 + 0.04 * copies as f32).min(2.6) },
        }
    }
}

/// A flat copy of something that is drawn, for its outline.
#[derive(Component)]
pub struct Flat;

/// The outline a thing has now, and the flat copies that make it.
#[derive(Component)]
struct Lined {
    color: Color,
    copies: Vec<Entity>,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Stencil {
    #[uniform(0)]
    settings: StencilSettings,
    #[texture(1)]
    #[sampler(2)]
    picture: Option<Handle<Image>>,
}

/// Matches `Settings` in stencil.wesl.
#[derive(ShaderType, Clone)]
struct StencilSettings {
    color: Vec4,
    cut: Vec4,
}

impl Material for Stencil {
    fn fragment_shader() -> ShaderRef {
        "embedded://terrarium_engine/stencil.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(
        _: &MaterialPipeline,
        pipeline: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        pipeline.primitive.cull_mode = None;
        Ok(())
    }
}

/// Makes outlines of the flat shapes: how far off they are and how wide, and
/// how much the shape is tinted. Matches `Rim` in rim.wesl.
#[derive(Component, ExtractComponent, Clone, Copy, ShaderType, Default)]
#[extract_app(RenderApp)]
struct Rim {
    look: Vec4,
}

impl FullscreenMaterial for Rim {
    fn fragment_shader() -> ShaderRef {
        "embedded://terrarium_engine/rim.wesl".into()
    }
}

/// One of the two cameras that see only what the editor adds.
#[derive(Component)]
struct Over;

pub struct EditPlugin;

impl Plugin for EditPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "stencil.wesl");
        embedded_asset!(app, "rim.wesl");
        app.add_plugins((
            hud::HudPlugin,
            MaterialPlugin::<Stencil>::default(),
            FullscreenMaterialPlugin::<Rim>::default(),
        ))
        .init_gizmo_group::<Floor>()
        .add_systems(Update, (build, choose, line).chain())
        .add_systems(
            PostUpdate,
            (follow.before(TransformSystems::Propagate), write.after(TransformSystems::Propagate)),
        );
    }
}

/// Goes through the things that are getting their place.
fn build(
    mut editor: ResMut<Editor>,
    mut pace: ResMut<Pace>,
    time: Res<Time<Real>>,
    waiting: Query<(), With<Part>>,
    // Also those of animals that are not there.
    mut tags: Query<(&Tag, &mut Visibility), Allow<Disabled>>,
) {
    if !editor.hiding {
        return;
    }
    // Every step has to be seen, also where nothing moves by itself.
    pace.wake();
    let step = time.delta_secs().min(0.1);
    editor.waited += step;
    if editor.steps.is_empty() {
        editor.hiding = false;
    } else if waiting.is_empty() || editor.waited > 30.0 {
        if editor.since == 0.0 {
            let (first, count) = (&editor.steps[0], editor.steps.len() + editor.placed.len());
            let about = serde_json::json!({
                "step": editor.placed.len() + 1, "of": count, "name": first.name, "copies": first.copies,
            });
            eprintln!("@build {about}");
        }
        editor.since += step;
        if editor.since >= editor.steps[0].seconds {
            editor.since = 0.0;
            let done = editor.steps.pop_front();
            editor.placed.extend(done);
            if editor.steps.is_empty() {
                eprintln!("@build {{\"done\":true}}");
            }
        }
    }
    for (tag, mut shown) in &mut tags {
        let now = if editor.is_waiting(tag) { Visibility::Hidden } else { Visibility::Inherited };
        shown.set_if_neq(now);
    }
}

/// Chooses what was clicked, or nothing beside everything.
fn choose(
    mut editor: ResMut<Editor>,
    camera: Option<Single<(&Camera, &GlobalTransform), With<Eye>>>,
    tags: Query<(Entity, &Tag)>,
    drawn: Drawn,
    soil: Option<Res<Soil>>,
    (mut follow, animals): (ResMut<Follow>, Animals),
) {
    let (Some(spot), Some(camera)) = (editor.pick.take(), camera) else { return };
    let (camera, eye) = *camera;
    let Some(size) = camera.logical_viewport_size() else { return };
    let Ok(ray) = camera.viewport_to_world(eye, spot * size) else { return };
    let mut known = Known::default();
    let ground = soil
        .and_then(|soil| soil.hit(ray.origin, *ray.direction, 60.0))
        .map_or(60.0, |at| at.distance(ray.origin));
    let nearest = tags
        .iter()
        .filter(|(_, tag)| tag.kind != Kind::Glass)
        .filter_map(|(entity, tag)| {
            let far = drawn.hit(entity, ray.origin, *ray.direction, &mut known)?;
            (far < ground).then_some((far, tag.key()))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    // Animals first, as most are small and don't sit still.
    let animal = animals.at(spot, camera, eye, follow::SLACK / 2.0);
    let thing = animal.or(nearest.map(|(_, thing)| thing));
    editor.chosen = thing.filter(|&thing| editor.chosen != Some(thing));
    match animal {
        Some(animal) if editor.chosen.is_some() => follow.start(animal),
        _ => follow.let_go(),
    }
}

/// The colour for things of a kind, if all of them have a line around them.
fn color_of(kind: Kind) -> Option<Color> {
    match kind {
        Kind::Solid => Some(Color::srgb(0.55, 0.75, 1.0)),
        Kind::Tree | Kind::Plant | Kind::Floating => Some(Color::srgb(0.55, 1.0, 0.6)),
        Kind::Walker | Kind::Free { .. } => Some(Color::srgb(1.0, 0.85, 0.3)),
        Kind::Glass => None,
    }
}

/// Gives things the outline they should have now.
#[expect(clippy::too_many_arguments, clippy::type_complexity, reason = "each is something Bevy hands in")]
fn line(
    mut commands: Commands,
    editor: Res<Editor>,
    checks: Res<Checks>,
    mut tags: Query<(Entity, &Tag, Option<&mut Lined>)>,
    children: Query<&Children>,
    drawn: Query<
        (&Mesh3d, Option<&SkinnedMesh>, Option<&VisibilityRange>, Option<&MeshMaterial3d<SurfaceMaterial>>),
        Without<Flat>,
    >,
    surfaces: Res<Assets<SurfaceMaterial>>,
    mut stencils: ResMut<Assets<Stencil>>,
    mut made: Local<HashMap<(u32, usize, AssetId<Image>), Handle<Stencil>>>,
) {
    let wrong: BTreeSet<_> = if checks.grid && editor.steps.is_empty() {
        checks.wrong().map(|(tag, _)| tag.key()).collect()
    } else {
        BTreeSet::new()
    };
    let open = editor.is_open(checks.grid);
    if !open {
        made.clear();
    }
    for (entity, tag, lined) in &mut tags {
        let thing = tag.key();
        let placing = editor.steps.front().is_some_and(|step| step.object == tag.object);
        let color = if !open || editor.is_waiting(tag) {
            None
        } else if editor.chosen == Some(thing) || (placing && tag.kind != Kind::Glass) {
            Some(CHOSEN)
        } else if wrong.contains(&thing) {
            Some(BAD)
        } else if editor.around == Around::All {
            color_of(tag.kind)
        } else {
            None
        };
        if lined.as_ref().map(|lined| lined.color) == color {
            continue;
        }
        if let Some(mut old) = lined {
            for copy in old.copies.drain(..) {
                commands.entity(copy).try_despawn();
            }
            commands.entity(entity).remove::<Lined>();
        }
        let Some(color) = color else { continue };
        // Things beside each other need different numbers.
        let number = 1 + (tag.object * 7 + tag.copy) % 60;
        let mut copies = Vec::new();
        for one in std::iter::once(entity).chain(children.iter_descendants(entity)) {
            let Ok((mesh, skin, range, surface)) = drawn.get(one) else { continue };
            let base = surface.and_then(|surface| surfaces.get(surface)).map(|surface| &surface.base);
            let cut = base
                .and_then(|base| if let AlphaMode::Mask(cut) = base.alpha_mode { Some(cut) } else { None });
            let picture = cut.and_then(|_| base?.base_color_texture.clone());
            let flat = color.to_linear();
            let key = (
                color.to_srgba().to_u8_array().iter().fold(0, |all, &part| (all << 8) | u32::from(part)),
                number,
                picture.as_ref().map(Handle::id).unwrap_or_default(),
            );
            let stencil = made.entry(key).or_insert_with(|| {
                let settings = StencilSettings {
                    color: Vec4::new(flat.red, flat.green, flat.blue, 0.2 + number as f32 / 80.0),
                    cut: Vec4::splat(if picture.is_some() { cut.unwrap_or(0.5) } else { 0.0 }),
                };
                stencils.add(Stencil { settings, picture })
            });
            let mut copy = commands.spawn((
                Flat,
                ChildOf(one),
                mesh.clone(),
                MeshMaterial3d(stencil.clone()),
                RenderLayers::layer(LAYER),
                NotShadowCaster,
            ));
            if let Some(skin) = skin {
                // It bends in the shader, so its own box says little.
                copy.insert((skin.clone(), NoFrustumCulling));
            }
            if let Some(range) = range {
                copy.insert(range.clone());
            }
            copies.push(copy.id());
        }
        // Models that are still being loaded get theirs later.
        if !copies.is_empty() {
            commands.entity(entity).insert(Lined { color, copies });
        }
    }
}

/// Keeps the cameras for outlines and letters where the real one is, while
/// they are needed.
fn follow(
    mut commands: Commands,
    editor: Res<Editor>,
    checks: Res<Checks>,
    eye: Option<Single<(&Transform, Ref<Projection>, Option<Ref<RenderTarget>>), (With<Eye>, Without<Over>)>>,
    mut over: Query<(Entity, &mut Transform, &mut Projection, Option<&mut Rim>), With<Over>>,
) {
    let Some(eye) = eye else { return };
    let (place, lens, target) = eye.into_inner();
    if !editor.is_open(checks.grid) && editor.keys.is_none() {
        for (entity, ..) in &over {
            commands.entity(entity).despawn();
        }
        return;
    }
    for (entity, mut mine, mut lens_too, rim) in &mut over {
        if let Some(target) = target.as_ref().filter(|target| target.is_changed()) {
            commands.entity(entity).insert(RenderTarget::clone(target));
        }
        // Written only if it is new, or a still tank would never rest.
        mine.set_if_neq(*place);
        if lens.is_changed() {
            *lens_too = Projection::clone(&lens);
        }
        if let Some(mut rim) = rim {
            let tint = if editor.around == Around::All { 0.0 } else { 0.1 };
            let look = Vec4::new(2.2, 2.0, tint, 0.0);
            if rim.look != look {
                rim.look = look;
            }
        }
    }
    if !over.is_empty() {
        return;
    }
    for (order, layer, blend) in
        [(1, LAYER, BlendState::ALPHA_BLENDING), (2, hud::LAYER, BlendState::PREMULTIPLIED_ALPHA_BLENDING)]
    {
        let clear = ClearColorConfig::None;
        let camera = Camera {
            order,
            clear_color: ClearColorConfig::Custom(Color::NONE),
            output_mode: CameraOutputMode::Write { blend_state: Some(blend), clear_color: clear },
            ..default()
        };
        let mut made = commands.spawn((
            Over,
            Camera3d::default(),
            camera,
            Tonemapping::None,
            DebandDither::Disabled,
            RenderLayers::layer(layer),
            *place,
            Projection::clone(&lens),
            if layer == LAYER { Msaa::Off } else { Msaa::Sample4 },
        ));
        if layer == LAYER {
            made.insert(Rim::default());
        }
        if let Some(target) = &target {
            made.insert(RenderTarget::clone(target));
        }
    }
}

/// The floor grid, which things in front of it hide.
#[derive(Default, Reflect, GizmoConfigGroup)]
struct Floor;

/// Where things are in the picture.
struct Sight<'a> {
    camera: &'a Camera,
    eye: &'a GlobalTransform,
    /// How long one unit is in the picture, a unit away.
    grown: f32,
}

impl Sight<'_> {
    fn spot(&self, at: Vec3) -> Option<Vec2> {
        self.camera.world_to_viewport(self.eye, at).ok()
    }

    /// How long something of so many points is there.
    fn long(&self, at: Vec3, points: f32) -> f32 {
        points * (at - self.eye.translation()).dot(*self.eye.forward()).max(0.1) / self.grown
    }
}

/// Draws the grid, the arrows, the names and the lists.
#[expect(clippy::too_many_arguments, clippy::type_complexity, reason = "each is something Bevy hands in")]
fn write(
    editor: Res<Editor>,
    checks: Res<Checks>,
    mut paint: ResMut<Paint>,
    mut floor: Gizmos<Floor>,
    eye: Option<Single<(&Camera, &GlobalTransform, &Projection), With<Eye>>>,
    tags: Query<(Entity, &Tag, &GlobalTransform)>,
    children: Query<&Children>,
    boxes: Query<(&Aabb, &GlobalTransform), Without<Flat>>,
    (soil, physics): (Option<Res<Soil>>, Option<Res<Physics>>),
) {
    paint.clear();
    let Some(eye) = eye else { return };
    let (camera, eye, lens) = *eye;
    let Some(size) = camera.logical_viewport_size() else { return };
    if let Some(clear) = editor.keys {
        paint.size = size;
        draw_keys(&mut paint, size, clear);
    }
    if !editor.is_open(checks.grid) {
        return;
    }
    paint.size = size;
    let half = if let Projection::Perspective(lens) = lens { (lens.fov / 2.0).tan() } else { 0.3 };
    let sight = Sight { camera, eye, grown: size.y / (2.0 * half) };
    let paint = &mut *paint;
    // How large everything is, as pictures can have any size.
    let unit = size.y / 1080.0;

    if checks.grid {
        let room = physics.as_ref().and_then(|physics| physics.inside);
        let (low, high) = room.map_or((Vec3::splat(-4.0), Vec3::splat(4.0)), |room| (room.low, room.high));
        draw_floor(&mut floor, paint, &sight, low, high, unit);
    }
    draw_compass(paint, eye, Vec2::new(78.0, size.y / unit - 84.0) * unit, unit);

    let bounds = |entity: Entity| {
        let parts = std::iter::once(entity).chain(children.iter_descendants(entity));
        let corners = parts.filter_map(|one| boxes.get(one).ok()).flat_map(|(aabb, place)| {
            (0..8).map(move |i| {
                let way = Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2 & 1) as f32) * 2.0 - 1.0;
                place.transform_point(Vec3::from(aabb.center) + Vec3::from(aabb.half_extents) * way)
            })
        });
        corners.fold(None, |all: Option<(Vec3, Vec3)>, at| {
            Some(all.map_or((at, at), |(low, high)| (low.min(at), high.max(at))))
        })
    };

    let mut taken = Vec::new();
    if let Some(step) = editor.steps.front() {
        draw_steps(paint, &editor, unit);
        let part = (editor.since / (0.75 * step.seconds)).min(1.0);
        if let Some(soil) = soil.as_ref().filter(|_| step.is_ground) {
            sweep(paint, &sight, soil, part, unit);
        }
        if let Some((low, high)) = step.room {
            draw_box(paint, &sight, low, high, unit);
            let place = (low + high) / 2.0;
            draw_arrows(paint, &sight, place, unit);
        }
        let shown = editor.shown();
        let newest = tags.iter().filter(|(_, tag, _)| tag.object == step.object && tag.nth < shown);
        if let Some((entity, tag, place)) = newest.max_by_key(|(_, tag, _)| tag.nth)
            && editor.since > 0.0
        {
            let at = place.translation();
            let top = bounds(entity).map_or(at, |(low, high)| ((low + high) / 2.0).with_y(high.y));
            draw_arrows(paint, &sight, at, unit);
            let name = if step.copies > 1 {
                format!("{} {} of {}", step.name, tag.nth + 1, step.copies)
            } else {
                step.name.clone()
            };
            let lines = vec![(name, TEXT), (place_of(at), QUIET)];
            draw_label(paint, sight.spot(top), lines, &mut taken, unit);
        }
        return;
    }

    let chosen = tags.iter().find(|(_, tag, _)| editor.chosen == Some(tag.key()));
    if let Some((entity, tag, place)) = chosen {
        let at = place.translation();
        let (low, high) = bounds(entity).unwrap_or((at, at));
        draw_arrows(paint, &sight, at, unit);
        let mut lines = vec![(format!("{} {}", tag.name, tag.copy), TEXT), (place_of(at), QUIET)];
        let mm = (high - low) * 100.0;
        lines.push((format!("{:.0} x {:.0} x {:.0} mm", mm.x, mm.y, mm.z), QUIET));
        let troubles: Vec<_> = checks
            .wrong()
            .filter(|(wrong, _)| wrong.key() == tag.key() && checks.knows(tag.kind))
            .map(|(_, trouble)| (trouble.short(), BAD))
            .collect();
        if troubles.is_empty() && checks.knows(tag.kind) {
            lines.push(("nothing wrong with it".into(), DONE));
        }
        lines.extend(troubles);
        draw_label(paint, sight.spot(((low + high) / 2.0).with_y(high.y)), lines, &mut taken, unit);
    }
    if !checks.grid {
        return;
    }
    draw_problems(paint, &checks, unit);
    let mut listed: Vec<(&Tag, Vec<&Trouble>)> = Vec::new();
    for (tag, trouble) in checks.wrong() {
        if let Some((_, all)) = listed.iter_mut().find(|(other, _)| other.key() == tag.key()) {
            all.push(trouble);
        } else if listed.len() < LISTED {
            listed.push((tag, vec![trouble]));
        }
    }
    let labels: Vec<_> = listed
        .iter()
        .filter_map(|(wrong, troubles)| {
            // Animals have gone on since they were looked at.
            let place = tags.iter().find(|(_, tag, _)| tag.key() == wrong.key());
            let at = place.map_or(troubles[0].at.into(), |(_, _, place)| troubles[0].place(place));
            let mut lines = vec![(format!("{} {}", wrong.name, wrong.copy), TEXT)];
            lines.extend(troubles.iter().map(|trouble| (trouble.short(), BAD)));
            Label::new(paint, sight.spot(at)?, lines, BAD, &mut taken, unit)
        })
        .collect();
    // No line goes over the letters of another one.
    labels.iter().for_each(|label| label.point(paint, unit));
    labels.iter().for_each(|label| label.write(paint, unit));
}

/// How many of the worst things have their name beside them.
const LISTED: usize = 8;

fn place_of(at: Vec3) -> String {
    // Without a minus in front of nothing.
    let [x, y, z] = at.to_array().map(|part| (part * 100.0).round() / 100.0 + 0.0);
    format!("x {x:.2}   y {y:.2}   z {z:.2}")
}

fn draw_floor(floor: &mut Gizmos<Floor>, paint: &mut Paint, sight: &Sight, low: Vec3, high: Vec3, unit: f32) {
    let (first, last) = ((low - 3.0).floor(), (high + 3.0).ceil());
    let y = low.y + 0.012;
    let fine = |i: i32| if i % 5 == 0 { 0.5 } else { 0.22 };
    let color = |i: i32| Color::srgba(0.8, 0.86, 0.9, fine(i));
    for x in first.x as i32..=last.x as i32 {
        let color = if x == 0 { AXES[2].1 } else { color(x) };
        floor.line(Vec3::new(x as f32, y, first.z), Vec3::new(x as f32, y, last.z), color);
    }
    for z in first.z as i32..=last.z as i32 {
        let color = if z == 0 { AXES[0].1 } else { color(z) };
        floor.line(Vec3::new(first.x, y, z as f32), Vec3::new(last.x, y, z as f32), color);
    }
    // Numbers in front of the scene and beside it, where nothing hides them.
    let back = sight.eye.translation();
    let front = if back.z > 0.0 { high.z + 1.0 } else { low.z - 1.0 };
    let side = if back.x > 0.0 { high.x + 1.0 } else { low.x - 1.0 };
    let mut number = |at: Vec3, value: i32| {
        if let Some(spot) = sight.spot(at) {
            let text = value.to_string();
            let wide = paint.width(&text, 17.0 * unit);
            paint.text(spot - Vec2::X * wide / 2.0, &text, 17.0 * unit, TEXT.with_alpha(0.8));
        }
    };
    for x in low.x.ceil() as i32..=high.x.floor() as i32 {
        number(Vec3::new(x as f32, y, front), x);
    }
    for z in low.z.ceil() as i32..=high.z.floor() as i32 {
        number(Vec3::new(side, y, z as f32), z);
    }
}

/// Which way is which, in the corner of the picture.
/// Says which keys someone in the tank has, along the bottom of the picture.
fn draw_keys(paint: &mut Paint, size: Vec2, clear: f32) {
    const KEYS: [(&str, &str); 5] = [
        ("W A S D", "Walk and swim"),
        ("Shift", "Faster"),
        ("Space", "Jump, climb, swim up"),
        ("C", "Crouch, dive"),
        ("Esc", "Go out"),
    ];
    let unit = size.y / 1080.0;
    let (letters, gap, edge) = (17.0 * unit, 26.0 * unit, 7.0 * unit);
    let wide = |key: &str, what: &str| {
        paint.width(key, letters) + 2.0 * edge + 9.0 * unit + paint.width(what, letters)
    };
    let all = KEYS.iter().map(|(key, what)| wide(key, what) + gap).sum::<f32>() - gap;
    let mut at = Vec2::new((size.x - all) / 2.0, size.y - 58.0 * unit);
    let widths = KEYS.map(|(key, what)| wide(key, what));
    let half = Vec2::new(24.0, 27.0) * unit;
    paint.panel(at - half, Vec2::new(all + 2.0 * half.x, 2.0 * half.y), PANEL.with_alpha(0.62 * clear));
    for ((key, what), wide) in KEYS.into_iter().zip(widths) {
        let box_wide = paint.width(key, letters) + 2.0 * edge;
        let (low, high) = (at - Vec2::Y * 15.0 * unit, 30.0 * unit);
        paint.panel(low, Vec2::new(box_wide, high), Color::WHITE.with_alpha(0.17 * clear));
        paint.text(at + Vec2::X * edge, key, letters, TEXT.with_alpha(clear));
        paint.text(at + Vec2::X * (box_wide + 9.0 * unit), what, letters, TEXT.with_alpha(clear));
        at.x += wide + gap;
    }
}

fn draw_compass(paint: &mut Paint, eye: &GlobalTransform, at: Vec2, unit: f32) {
    paint.dot(at, 58.0 * unit, PANEL.with_alpha(0.55));
    let back = eye.rotation().inverse();
    let mut arrows = AXES.map(|(way, color, name)| (back * way, color, name));
    arrows.sort_by(|a, b| a.0.z.total_cmp(&b.0.z));
    for (way, color, name) in arrows {
        let tip = at + Vec2::new(way.x, -way.y) * 40.0 * unit;
        paint.line(at, tip, 3.0 * unit, color);
        paint.dot(tip, 10.0 * unit, color);
        let wide = paint.width(name, 15.0 * unit);
        paint.text(tip - Vec2::X * wide / 2.0, name, 15.0 * unit, Color::BLACK);
    }
}

/// The three arrows at a thing, always of the same size in the picture.
fn draw_arrows(paint: &mut Paint, sight: &Sight, at: Vec3, unit: f32) {
    let Some(from) = sight.spot(at) else { return };
    let long = sight.long(at, 95.0 * unit);
    let mut arrows = AXES.map(|(way, color, name)| (at + way * long, color, name));
    let far = |at: Vec3| at.distance(sight.eye.translation());
    arrows.sort_by(|a, b| far(b.0).total_cmp(&far(a.0)));
    for (tip, color, name) in arrows {
        let Some(tip) = sight.spot(tip) else { continue };
        paint.arrow(from, tip, 4.0 * unit, color);
        let at = tip + (tip - from).normalize_or_zero() * 13.0 * unit;
        paint.text(at - Vec2::X * 5.0 * unit, name, 18.0 * unit, color);
    }
    paint.dot(from, 5.0 * unit, TEXT);
}

fn draw_box(paint: &mut Paint, sight: &Sight, low: Vec3, high: Vec3, unit: f32) {
    let corner = |i: usize| Vec3::select(BVec3::new(i & 1 > 0, i & 2 > 0, i & 4 > 0), high, low);
    for i in 0..8 {
        for axis in [1, 2, 4].into_iter().filter(|axis| i & axis == 0) {
            if let (Some(a), Some(b)) = (sight.spot(corner(i)), sight.spot(corner(i | axis))) {
                paint.line(a, b, 2.5 * unit, CHOSEN);
            }
        }
    }
}

/// The shape of the ground as a net that is laid over it from left to right.
fn sweep(paint: &mut Paint, sight: &Sight, soil: &Soil, part: f32, unit: f32) {
    let (low, step) = (soil.low(), 0.25);
    let long = soil.size().as_vec3() * soil.cell;
    let (wide, deep) = ((long.x / step) as i32, (long.z / step) as i32);
    let until = (wide as f32 * part) as i32;
    let point = |x: i32, z: i32| {
        let at = Vec2::new(low.x + x as f32 * step, low.z + z as f32 * step);
        let up = soil.height(at.x, at.y);
        let spot = (up > low.y + 0.05).then(|| sight.spot(Vec3::new(at.x, up + 0.01, at.y)))?;
        spot.map(|spot| (spot, up))
    };
    for x in 0..=until {
        for z in 0..=deep {
            let Some((here, up)) = point(x, z) else { continue };
            let color = if x == until && part < 1.0 { TEXT } else { CHOSEN.with_alpha(0.6) };
            for next in [(x + 1 <= until).then(|| point(x + 1, z)), Some(point(x, z + 1))] {
                // Over the edge of the ground it would only hang down.
                if let Some((next, _)) = next.flatten().filter(|next| (next.1 - up).abs() < 1.5 * step) {
                    paint.line(here, next, 1.5 * unit, color);
                }
            }
        }
    }
}

/// A name beside a thing, moved up where another one is in the way.
struct Label {
    /// What it belongs to, in the picture.
    spot: Vec2,
    low: Vec2,
    size: Vec2,
    lines: Vec<(String, Color)>,
    color: Color,
}

impl Label {
    /// `None` if there is nothing to say.
    fn new(
        paint: &Paint,
        spot: Vec2,
        lines: Vec<(String, Color)>,
        color: Color,
        taken: &mut Vec<Rect>,
        unit: f32,
    ) -> Option<Self> {
        let widest = lines.iter().map(|(text, _)| paint.width(text, LETTER * unit)).reduce(f32::max)?;
        let size = Vec2::new(widest + 26.0 * unit, (ROW * lines.len() as f32 + 12.0) * unit);
        // The lists have the right side of the picture.
        let last = Vec2::new(paint.size.x - LIST * unit, paint.size.y) - size - 8.0 * unit;
        let mut low =
            (spot + Vec2::new(26.0, -30.0) * unit - Vec2::Y * size.y).clamp(Vec2::splat(8.0 * unit), last);
        for _ in 0..12 {
            let mine = Rect::from_corners(low, low + size);
            let Some(other) = taken.iter().find(|other| !other.intersect(mine).is_empty()) else { break };
            low.y = other.min.y - size.y - 6.0 * unit;
            if low.y < 8.0 * unit {
                low = Vec2::new((other.max.x + 8.0 * unit).min(last.x), spot.y.min(last.y));
            }
        }
        taken.push(Rect::from_corners(low, low + size));
        Some(Self { spot, low, size, lines, color })
    }

    /// Draws the line from the thing.
    fn point(&self, paint: &mut Paint, unit: f32) {
        let near = self.spot.clamp(self.low, self.low + self.size);
        paint.line(self.spot, near, 2.0 * unit, self.color);
        paint.dot(self.spot, 4.5 * unit, self.color);
    }

    fn write(&self, paint: &mut Paint, unit: f32) {
        let Self { low, size, .. } = *self;
        paint.panel(low, size, PANEL);
        paint.shape(
            &[
                low + Vec2::new(0.0, 7.0) * unit,
                low + Vec2::new(4.0, 7.0) * unit,
                low + Vec2::new(4.0 * unit, size.y - 7.0 * unit),
                low + Vec2::new(0.0, size.y - 7.0 * unit),
            ],
            self.color,
        );
        for (i, (text, color)) in self.lines.iter().enumerate() {
            let at = low + Vec2::new(14.0, 6.0 + ROW * (i as f32 + 0.5)) * unit;
            paint.text(at, text, LETTER * unit, *color);
        }
    }
}

/// The name of what is chosen or being placed.
fn draw_label(
    paint: &mut Paint,
    spot: Option<Vec2>,
    lines: Vec<(String, Color)>,
    taken: &mut Vec<Rect>,
    unit: f32,
) {
    if let Some(label) = spot.and_then(|spot| Label::new(paint, spot, lines, CHOSEN, taken, unit)) {
        label.point(paint, unit);
        label.write(paint, unit);
    }
}

/// Size of the letters of names, and how high each of their lines is.
const LETTER: f32 = 18.0;
const ROW: f32 = 24.0;

/// How wide the lists at the right are, with their margin.
const LIST: f32 = 400.0;

/// A list at the right side: a title, how much is done, and rows with a mark.
fn draw_list(paint: &mut Paint, title: &str, note: &str, done: Option<f32>, rows: &[Row], unit: f32) {
    let row = 27.0 * unit;
    let head = if done.is_some() { 60.0 } else { 46.0 } * unit;
    let size = Vec2::new((LIST - 24.0) * unit, head + row * rows.len() as f32 + 10.0 * unit);
    let low = Vec2::new(paint.size.x - size.x - 16.0 * unit, 16.0 * unit);
    let inner = size.x - 32.0 * unit;
    paint.panel(low, size, PANEL);
    let left = low.x + 16.0 * unit;
    paint.text(Vec2::new(left, low.y + 24.0 * unit), title, 20.0 * unit, TEXT);
    let wide = paint.width(note, 18.0 * unit);
    paint.text(Vec2::new(left + inner - wide, low.y + 24.0 * unit), note, 18.0 * unit, QUIET);
    if let Some(done) = done {
        let at = Vec2::new(left, low.y + 45.0 * unit);
        paint.line(at, at + Vec2::X * inner, 5.0 * unit, QUIET.with_alpha(0.3));
        paint.line(at, at + Vec2::X * inner * done, 5.0 * unit, CHOSEN);
    }
    for (i, one) in rows.iter().enumerate() {
        let at = Vec2::new(left, low.y + head + row * (i as f32 + 0.5));
        let mark = at + Vec2::X * 6.0 * unit;
        match one.mark {
            Mark::Done => {
                let points = [Vec2::new(-5.0, 0.0), Vec2::new(-1.0, 4.0), Vec2::new(6.0, -5.0)];
                let [a, b, c] = points.map(|point| mark + point * unit);
                paint.line(a, b, 2.5 * unit, DONE);
                paint.line(b, c, 2.5 * unit, DONE);
            }
            Mark::Now => {
                let points = [Vec2::new(-4.0, -6.0), Vec2::new(6.0, 0.0), Vec2::new(-4.0, 6.0)];
                paint.shape(&points.map(|point| mark + point * unit), CHOSEN);
            }
            Mark::Bad => paint.dot(mark, 4.5 * unit, BAD),
            Mark::Later => paint.dot(mark, 3.0 * unit, QUIET.with_alpha(0.6)),
        }
        let color = if matches!(one.mark, Mark::Later) { QUIET } else { TEXT };
        let wide = paint.width(&one.note, 17.0 * unit);
        let mut name = one.name.clone();
        while paint.width(&name, 18.0 * unit) > inner - wide - 36.0 * unit && !name.is_empty() {
            name.pop();
        }
        paint.text(at + Vec2::X * 24.0 * unit, &name, 18.0 * unit, color);
        paint.text(Vec2::new(left + inner - wide, at.y), &one.note, 17.0 * unit, QUIET);
    }
}

struct Row {
    mark: Mark,
    name: String,
    note: String,
}

enum Mark {
    Done,
    Now,
    Later,
    Bad,
}

/// What has its place, what is getting it and what comes next.
fn draw_steps(paint: &mut Paint, editor: &Editor, unit: f32) {
    let note = |step: &Step| if step.copies > 1 { format!("{}x", step.copies) } else { step.what.into() };
    let before = editor.placed.len().saturating_sub(9);
    let mut rows: Vec<_> = editor.placed[before..]
        .iter()
        .map(|step| Row { mark: Mark::Done, name: step.name.clone(), note: note(step) })
        .collect();
    let count = editor.placed.len() + editor.steps.len();
    for (i, step) in editor.steps.iter().take(6).enumerate() {
        let now = i == 0;
        let note = if now && step.copies > 1 {
            format!("{} of {}", editor.shown(), step.copies)
        } else {
            note(step)
        };
        rows.push(Row { mark: if now { Mark::Now } else { Mark::Later }, name: step.name.clone(), note });
    }
    if editor.steps.len() > 6 {
        let name = format!("and {} more", editor.steps.len() - 6);
        rows.push(Row { mark: Mark::Later, name, note: String::new() });
    }
    let done = editor.placed.len() as f32 / count.max(1) as f32;
    let title =
        if editor.since > 0.0 { format!("Building {}", editor.title) } else { "Loading models".into() };
    draw_list(paint, &title, &format!("{} / {count}", editor.placed.len() + 1), Some(done), &rows, unit);
}

fn draw_problems(paint: &mut Paint, checks: &Checks, unit: f32) {
    if !checks.is_ready() {
        return draw_list(paint, "Looking at every object", "", None, &[], unit);
    }
    let count = checks.wrong().count();
    let mut rows: Vec<_> = checks
        .wrong()
        .take(14)
        .map(|(_, one)| Row {
            mark: Mark::Bad,
            name: format!("{} {}", one.name, one.copy),
            note: one.short(),
        })
        .collect();
    if count > 14 {
        rows.push(Row {
            mark: Mark::Later,
            name: format!("and {} smaller ones", count - 14),
            note: String::new(),
        });
    }
    if count == 0 {
        rows.push(Row { mark: Mark::Done, name: "Everything sits right".into(), note: String::new() });
    }
    let title = format!("{count} problem{}", if count == 1 { "" } else { "s" });
    draw_list(paint, &title, &format!("{} things", checks.things()), None, &rows, unit);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(objects: &str) -> Scene {
        serde_json::from_str(&format!(r#"{{"name": "test", "camera": {{"position": [0, 2, 9], "target": [0, 1, 0]}}, "objects": [{objects}]}}"#)).unwrap()
    }

    const STONE: &str = r#"{"name": "stone", "shape": {"type": "sphere", "radius": 1}}"#;
    const BALL: &str = r#"{"name": "ball", "shape": {"type": "sphere", "radius": 2}}"#;
    const LARGER: &str = r#"{"name": "ball", "shape": {"type": "sphere", "radius": 3}}"#;

    #[test]
    fn only_what_is_new_or_changed_is_shown_again() {
        let mut editor = Editor { building: true, ..default() };
        let names = |editor: &Editor| editor.steps.iter().map(|step| step.name.clone()).collect::<Vec<_>>();
        editor.opened(&scene(STONE));
        assert_eq!(names(&editor), ["stone"]);
        editor.opened(&scene(&format!("{STONE}, {BALL}")));
        assert_eq!(names(&editor), ["stone", "ball"], "the first one still waits");
        editor.steps.clear();
        editor.opened(&scene(&format!("{STONE}, {LARGER}")));
        assert_eq!(names(&editor), ["ball"]);
        editor.steps.clear();
        editor.opened(&scene(&format!("{STONE}, {LARGER}")));
        assert!(editor.steps.is_empty());
        editor.again();
        assert_eq!(names(&editor), ["stone", "ball"]);
        editor.building = false;
        editor.opened(&scene(BALL));
        assert!(editor.steps.is_empty(), "nothing of the old scene hides the new one");
    }

    #[test]
    fn copies_get_their_place_one_after_the_other_and_never_take_minutes() {
        let mut editor = Editor { building: true, ..default() };
        let many = r#"{"name": "many", "shape": {"type": "sphere", "radius": 1},
            "scatter": {"count": 100, "area": [4, 4]}}"#;
        editor.opened(&scene(&[many; 60].join(",")));
        assert!(editor.steps.iter().map(|step| step.seconds).sum::<f32>() < 45.5);
        let tag =
            |object, nth| Tag { object, nth, name: "many".into(), copy: 1, kind: Kind::Solid, part_of: None };
        assert!(editor.is_waiting(&tag(0, 0)), "nothing before the models are there");
        editor.since = editor.steps[0].seconds * 0.375;
        assert!(!editor.is_waiting(&tag(0, 40)) && editor.is_waiting(&tag(0, 60)));
        assert!(editor.is_waiting(&tag(1, 0)));
        editor.since = editor.steps[0].seconds;
        assert!(!editor.is_waiting(&tag(0, 99)));
    }
}
