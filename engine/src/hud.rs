//! Lines, panels and letters over the picture, measured in its points. All of
//! it is one flat mesh that is made anew whenever something in it changes.

use std::sync::Arc;

use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    camera::visibility::{NoFrustumCulling, RenderLayers},
    image::ImageType,
    light::NotShadowCaster,
    mesh::{Indices, MeshVertexBufferLayoutRef},
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::render_resource::{
        AsBindGroup, Extent3d, PrimitiveTopology, RenderPipelineDescriptor, SpecializedMeshPipelineError,
        TextureDimension, TextureFormat,
    },
    shader::ShaderRef,
};
use serde::Deserialize;

/// Only the camera for lines and letters sees these.
pub const LAYER: usize = 7;

/// Where each letter is in letters.png, which was made from Fira Sans.
#[derive(Deserialize, Clone)]
struct Letters {
    /// Size of the letters in that picture.
    size: f32,
    wide: f32,
    high: f32,
    line: f32,
    up: f32,
    /// Left, top and width of each from the space on, and how far it is to the next.
    letters: Vec<[f32; 4]>,
}

/// What is drawn over the next picture.
#[derive(Resource)]
pub struct Paint {
    /// Size of the picture.
    pub size: Vec2,
    letters: Option<Arc<Letters>>,
    drawn: Strokes,
}

/// All that is painted, as corners and triangles.
#[derive(Default, PartialEq)]
struct Strokes {
    corners: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    list: Vec<u32>,
}

impl Default for Paint {
    fn default() -> Self {
        let letters = serde_json::from_str(include_str!("letters.json")).ok().map(Arc::new);
        Self { size: Vec2::new(1920.0, 1080.0), letters, drawn: Strokes::default() }
    }
}

impl Paint {
    pub fn clear(&mut self) {
        self.drawn = Strokes::default();
    }

    fn corner(&mut self, at: Vec2, uv: Vec2, color: Color) {
        let part = at / self.size;
        self.drawn.corners.push([part.x * 2.0 - 1.0, 1.0 - part.y * 2.0, 0.0]);
        self.drawn.uvs.push(uv.to_array());
        self.drawn.colors.push(color.to_linear().to_f32_array());
    }

    /// A filled shape without dents.
    pub fn shape(&mut self, outline: &[Vec2], color: Color) {
        let first = self.drawn.corners.len() as u32;
        // The first few points of the letters' picture are solid.
        let solid = self.letters.as_ref().map_or(Vec2::ZERO, |all| Vec2::new(3.5 / all.wide, 3.5 / all.high));
        for &at in outline {
            self.corner(at, solid, color);
        }
        self.drawn.list.extend((2..outline.len() as u32).flat_map(|i| [first, first + i - 1, first + i]));
    }

    pub fn line(&mut self, from: Vec2, to: Vec2, width: f32, color: Color) {
        let side = (to - from).normalize_or(Vec2::X).perp() * width / 2.0;
        self.shape(&[from + side, to + side, to - side, from - side], color);
    }

    pub fn dot(&mut self, at: Vec2, radius: f32, color: Color) {
        let outline: Vec<_> = (0..20)
            .map(|i| at + Vec2::from_angle(i as f32 * std::f32::consts::TAU / 20.0) * radius)
            .collect();
        self.shape(&outline, color);
    }

    pub fn arrow(&mut self, from: Vec2, to: Vec2, width: f32, color: Color) {
        let way = (to - from).normalize_or_zero();
        let head = (width * 4.5).min(from.distance(to));
        let neck = to - way * head;
        self.line(from, neck, width, color);
        self.shape(&[to, neck + way.perp() * head * 0.42, neck - way.perp() * head * 0.42], color);
    }

    pub fn panel(&mut self, low: Vec2, size: Vec2, color: Color) {
        let radius = 7.0_f32.min(size.min_element() / 2.0);
        let mut outline = Vec::with_capacity(24);
        for (i, corner) in
            [Vec2::ONE, Vec2::new(0.0, 1.0), Vec2::ZERO, Vec2::new(1.0, 0.0)].iter().enumerate()
        {
            let middle = low + Vec2::splat(radius) + corner * (size - 2.0 * radius);
            outline.extend((0..=5).map(|step| {
                let angle = (i as f32 + step as f32 / 5.0) * std::f32::consts::FRAC_PI_2;
                middle + Vec2::from_angle(angle) * radius
            }));
        }
        self.shape(&outline, color);
    }

    fn letter(&self, letter: char) -> Option<[f32; 4]> {
        let all = self.letters.as_ref()?;
        let i = (letter as usize).checked_sub(32).filter(|&i| i < all.letters.len()).unwrap_or(31);
        all.letters.get(i).copied()
    }

    pub fn width(&self, text: &str, size: f32) -> f32 {
        let grown = size / self.letters.as_ref().map_or(1.0, |all| all.size);
        text.chars().filter_map(|letter| self.letter(letter)).map(|letter| letter[3]).sum::<f32>() * grown
    }

    /// One line of text. `at` is its left end, halfway up its small letters.
    pub fn text(&mut self, at: Vec2, text: &str, size: f32, color: Color) {
        let Some(all) = self.letters.clone() else { return };
        let grown = size / all.size;
        // Whole points keep the letters sharp.
        let mut at = Vec2::new(at.x, at.y - (all.up - all.size * 0.27) * grown).round();
        for letter in text.chars() {
            let Some([left, top, wide, next]) = self.letter(letter) else { continue };
            let first = self.drawn.corners.len() as u32;
            for corner in [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y] {
                let size = Vec2::new(wide, all.line);
                let uv = (Vec2::new(left, top) + corner * size) / Vec2::new(all.wide, all.high);
                self.corner(at + (corner * size - Vec2::X * 2.0) * grown, uv, color);
            }
            self.drawn.list.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
            at.x += next * grown;
        }
    }
}

impl Strokes {
    fn mesh(&self) -> Mesh {
        // Kept, because the card asks again after two changes in a row.
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.corners.clone());
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs.clone());
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors.clone());
        mesh.insert_indices(Indices::U32(self.list.clone()));
        mesh
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Ink {
    #[texture(0)]
    #[sampler(1)]
    letters: Handle<Image>,
}

impl Material for Ink {
    fn vertex_shader() -> ShaderRef {
        "embedded://terrarium_engine/hud.wesl".into()
    }
    fn fragment_shader() -> ShaderRef {
        "embedded://terrarium_engine/hud.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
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
        layout: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        pipeline.vertex.buffers = vec![layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(1),
            Mesh::ATTRIBUTE_COLOR.at_shader_location(2),
        ])?];
        pipeline.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Component)]
struct Sheet;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "hud.wesl");
        app.add_plugins(MaterialPlugin::<Ink>::default()).init_resource::<Paint>().add_systems(Last, show);
    }
}

/// The letters as one number for each point, which nothing else tampers with.
fn letters() -> Option<Image> {
    let kind = ImageType::Extension("png");
    let usage = RenderAssetUsages::default();
    let picture =
        Image::from_buffer(include_bytes!("letters.png"), kind, default(), false, default(), usage).ok()?;
    let size = Extent3d { width: picture.width(), height: picture.height(), depth_or_array_layers: 1 };
    let alpha = picture.data?.as_chunks::<4>().0.iter().map(|point| point[3]).collect();
    let usage = RenderAssetUsages::RENDER_WORLD;
    Some(Image::new(size, TextureDimension::D2, alpha, TextureFormat::R8Unorm, usage))
}

fn show(
    mut commands: Commands,
    mut paint: ResMut<Paint>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut inks: ResMut<Assets<Ink>>,
    sheet: Query<Entity, With<Sheet>>,
    mut kept: Local<Option<(Handle<Mesh>, Handle<Ink>)>>,
    mut before: Local<Strokes>,
) {
    let drawn = std::mem::take(&mut paint.drawn);
    if drawn.list.is_empty() {
        for entity in &sheet {
            commands.entity(entity).despawn();
        }
        return;
    }
    // A still tank only rests if nothing is sent again that is there already.
    if *before == drawn && !sheet.is_empty() {
        return;
    }
    let made = drawn.mesh();
    *before = drawn;
    // Always the same mesh with other contents, so that only those are sent to
    // the graphics card.
    if let (Some((mesh, _)), false) = (&*kept, sheet.is_empty()) {
        let _ = meshes.insert(mesh, made);
        return;
    }
    if kept.is_none() {
        let Some(letters) = letters() else { return };
        *kept = Some((meshes.reserve_handle(), inks.add(Ink { letters: images.add(letters) })));
    }
    if let Some((mesh, ink)) = &*kept {
        let _ = meshes.insert(mesh, made);
        let hidden = (NoFrustumCulling, NotShadowCaster, RenderLayers::layer(LAYER));
        commands.spawn((Sheet, Mesh3d(mesh.clone()), MeshMaterial3d(ink.clone()), hidden));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_are_as_wide_as_they_say_and_unknown_ones_are_question_marks() {
        let paint = Paint::default();
        assert!(paint.width("mmm", 20.0) > 2.0 * paint.width("iii", 20.0));
        assert_eq!(paint.width("\u{e9}", 20.0), paint.width("?", 20.0));
        assert!((paint.width("fern", 40.0) - 2.0 * paint.width("fern", 20.0)).abs() < 1e-3);
        assert!(letters().is_some_and(|picture| picture.data.is_some_and(|data| data[0] == 255)));
    }

    #[test]
    fn everything_painted_is_made_of_whole_triangles() {
        let mut paint = Paint::default();
        paint.panel(Vec2::new(10.0, 10.0), Vec2::new(200.0, 60.0), Color::BLACK);
        paint.text(Vec2::new(20.0, 30.0), "log bridge", 18.0, Color::WHITE);
        paint.arrow(Vec2::ZERO, Vec2::new(0.0, 90.0), 4.0, Color::WHITE);
        assert_eq!(paint.drawn.list.len() % 3, 0);
        assert!(paint.drawn.list.iter().all(|&i| (i as usize) < paint.drawn.corners.len()));
        assert_eq!(paint.drawn.corners.len(), paint.drawn.uvs.len());
        assert_eq!(paint.drawn.corners.len(), paint.drawn.colors.len());
    }
}
