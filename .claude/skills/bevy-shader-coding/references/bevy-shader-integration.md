# Bevy 0.20 Shader Integration Guide (verified against Bevy v0.20.1)

How to wire shaders and the `bevy_shader_coding` helper modules into a **Bevy 0.20.1** (Rust) project.

## 0. What changed in Bevy 0.20: WESL replaces naga_oil

Bevy 0.20 moved its shaders to [WESL](https://wesl-lang.dev) and removed the `naga_oil` preprocessor
(see Bevy's migration guide `shaders_use_wesl.md`). WESL is a superset of WGSL, so the shader *language*
is still WGSL; only imports, module paths and conditionals changed.

| Bevy <= 0.19 (naga_oil) | Bevy 0.20.1 (WESL) |
|---|---|
| `.wgsl` files with `#import` | `.wesl` files with `import ...;` (semicolon, must come first in the file) |
| `#import bevy_pbr::forward_io::VertexOutput` | `import bevy_pbr::render::forward_io::VertexOutput;` |
| `#import bevy_pbr::mesh_view_bindings::globals` | `import bevy_pbr::render::mesh_view_bindings::globals;` |
| `#import bevy_sprite::mesh2d_vertex_output::VertexOutput` | `import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;` |
| `#import bevy_sprite::mesh2d_view_bindings::globals` | `import bevy_sprite_render::mesh2d::view_bindings::globals;` |
| `#import "shaders/util.wgsl"::hsv_to_rgb` | `import super::util::hsv_to_rgb;` (relative) |
| `#define_import_path my::module` | removed; a shader is importable at its asset path |
| `#ifdef FOO` / `#else` / `#endif` | `@if(FOO)` / `@else` on declarations, members, parameters, statements |
| `@group(2) @binding(#{MATERIAL_BIND_GROUP})` (pre-0.17: `@group(2)`) | `@group(constants::MATERIAL_BIND_GROUP) @binding(0)` |

- Plain `.wgsl` files **with no preprocessor directives** still load in Bevy 0.20.
- Module names now follow the shader's path inside its crate (`bevy_pbr::mesh_view_bindings` became `bevy_pbr::render::mesh_view_bindings`).
- Bevy 0.20.1 depends on `wgpu` 30, `encase` 0.12 and `wesl` 0.6 (from `crates/bevy_render/Cargo.toml` and `crates/bevy_shader/Cargo.toml` at tag `v0.20.1`).

## 1. Choosing the Right Shader Entry Point

| Use Case | Bevy 0.20 API | Rust imports | Shader imports | Bindings |
|---|---|---|---|---|
| 3D mesh material | `Material` + `MaterialPlugin<T>` | `bevy::shader::ShaderRef`, `bevy::render::render_resource::AsBindGroup` | `import bevy_pbr::render::forward_io::VertexOutput;` | `@group(constants::MATERIAL_BIND_GROUP) @binding(N)` |
| 2D mesh material | `Material2d` + `Material2dPlugin<T>` | `bevy::sprite_render::{Material2d, Material2dPlugin}`, `bevy::shader::ShaderRef` | `import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;` | `@group(constants::MATERIAL_BIND_GROUP) @binding(N)` |
| Fullscreen / post-process | `FullscreenMaterial` + `FullscreenMaterialPlugin<T>` (new-style helper around the post-process pass) | `bevy::core_pipeline::fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin}`, `bevy::render::extract_component::ExtractComponent`, `bevy::render::RenderApp` | `import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;` | `@group(0)`: 0 = previous pass texture, 1 = sampler, 2 = component uniform |
| Extended PBR | `ExtendedMaterial<StandardMaterial, T>` + `MaterialExtension` | `bevy::pbr::{ExtendedMaterial, MaterialExtension}`, `bevy::shader::ShaderRef` | `import bevy_pbr::render::pbr_fragment::pbr_input_from_standard_material;` | `@group(constants::MATERIAL_BIND_GROUP) @binding(100)` |

`ShaderRef` moved from `bevy::render::render_resource` to `bevy::shader::ShaderRef`. `Material` and `MaterialPlugin` are still in the prelude.

## 2. Built-in Time and View Bindings

```wesl
// 3D materials
import bevy_pbr::render::mesh_view_bindings::{globals, view};
// 2D materials
import bevy_sprite_render::mesh2d::view_bindings::{globals, view};
// or import the Globals type directly
import bevy_render::globals::Globals;

// globals.time        -> seconds since startup (f32, wraps after 1 hour)
// globals.delta_time  -> frame delta seconds (f32)
// globals.frame_count -> frame index (u32)
// view.world_position -> camera world position (vec3<f32>)
// view.viewport       -> vec4(x, y, width, height) in physical pixels
```

`FullscreenMaterial` only binds the previous pass texture, a sampler and the component uniform. It does **not** bind `globals`, so pass time (and resolution) in the component, as `templates/fullscreen_raymarch/` does.

## 3. Coordinate Systems & UV Conventions

- **3D World Space**: Right-handed, **+Y up**, **-Z forward**, **+X right**.
- **UV Space**: `(0, 0)` is **top-left**, **+Y down**. Use `uv_bevy_y_up(in.uv, resolution)` from the `camera` module for centered **+Y up** coordinates.
- **Clip Space Depth**: reverse-Z for 3D perspective cameras.

## 4. Linear HDR & Tonemapping Pipeline

- `Material` / `Material2d` output **linear HDR**; the camera's `Tonemapping` and sRGB encoding happen later. Do not tonemap or gamma-encode inside them.
- `FullscreenMaterial` runs in `Core3dSystems::PostProcess` **before** `tonemapping`, so it also writes linear HDR.
- HDR is a separate marker component since 0.17 (`Camera.hdr` was removed), and since 0.19 it lives at `bevy::camera::Hdr` (not in the prelude). Add `Hdr` to the camera for an HDR intermediate target, which bloom and `FullscreenMaterial` output in linear HDR benefit from.

## 5. Using the `wesl/` Library in a Bevy 0.20 Project

Asset shaders are importable at their asset path, and relative imports use `super::`. Recommended layout:

```
assets/
└── shaders/
    ├── material_3d.wesl                  # your shader / a template
    └── bevy_shader_coding/               # copy of skills/bevy-shader-coding/wesl/
        ├── common.wesl
        ├── noise.wesl
        └── ...
```

```wesl
import super::bevy_shader_coding::noise::{fbm3d, voronoi2d};
import super::bevy_shader_coding::sdf3d::sd_round_box;
```

Library modules import their siblings the same way (`import super::common::{PI};`). No Rust registration is needed: asset shaders are registered under their asset path. Bevy 0.20.1 only records hot-reload file dependencies for absolute asset imports, not relative `super::` imports, so after editing a library module you may need to re-save the importing shader (or restart) to see the change.

Alternative: bundle into one standalone plain WGSL file (no imports), which Bevy 0.20 still loads as `.wgsl`:

```sh
python3 skills/bevy-shader-coding/scripts/wgsl_tools.py bundle my_shader.wesl -o assets/shaders/my_shader.wgsl
```

## 6. Uniform Layout (encase + WebGL2)

- Use `#[derive(ShaderType)]` (`bevy::render::render_resource::ShaderType`, backed by `encase` 0.12) so Rust layouts match WGSL rules.
- Prefer `vec4<f32>` / `LinearRgba` over `vec3<f32>` in uniform structs, and pad struct sizes to multiples of 16 bytes.
- Bevy 0.20's own examples add padding only for WebGL2, guarded in Rust with `#[cfg(feature = "webgl2")]` and in WESL with `@if(SIXTEEN_BYTE_ALIGNMENT)`. Unconditional padding (as in the templates here) is valid on every backend.
- `FullscreenMaterial` components are uploaded as **dynamic uniform buffers**, but the struct layout rules are the same.

## 7. Material and Shader Changes Across Bevy 0.17 to 0.20.1

Checked against the published migration guides for 0.16 to 0.17, 0.17 to 0.18, 0.18 to 0.19 and 0.19 to 0.20, plus the compare diffs for the patch releases 0.18.1, 0.19.1 and 0.20.1.

| Release | Change | Effect on this skill |
|---|---|---|
| 0.17 | `Shader`, `ShaderRef`, `ShaderDef` moved from `bevy_render` to `bevy_shader` (`bevy::shader`) | Templates import `bevy::shader::ShaderRef` |
| 0.17 | `Material2d`, `Material2dPlugin`, `MeshMaterial2d`, `AlphaMode2d` moved to `bevy_sprite_render` (`bevy::sprite_render`) | 2D template imports from `bevy::sprite_render` |
| 0.17 | 3D bind groups renumbered (material bindings moved from group 2 to group 3); use `MATERIAL_BIND_GROUP` instead of a literal | Shaders use `@group(constants::MATERIAL_BIND_GROUP)` |
| 0.17 | `Camera.hdr` split into the `Hdr` marker component | Docs recommend `Hdr` |
| 0.17 | `FULLSCREEN_SHADER_HANDLE` replaced by the `FullscreenShader` resource (custom pipelines only) | Not used; `FullscreenMaterial` handles this |
| 0.18 | `MaterialPlugin` fields `prepass_enabled` / `shadows_enabled` replaced by `Material` methods `enable_prepass` / `enable_shadows` (also on `MaterialExtension`) | Templates use defaults; disable via the trait methods |
| 0.18 | Manual `impl AsBindGroup` must provide a `label`; pipeline descriptors hold `BindGroupLayoutDescriptor` | Templates use `#[derive(AsBindGroup)]`, unaffected |
| 0.18 | `FullscreenMaterial` introduced, ordered with render-graph `node_edges` | Fullscreen template uses this API |
| 0.19 | New `bevy_material` crate (`AlphaMode`, `OpaqueRendererMethod`, pipeline descriptors); re-exports keep most imports working | No template change |
| 0.19 | `PostProcess` set split into `EarlyPostProcess` and `PostProcess` | Default `FullscreenMaterial` placement unchanged |
| 0.19 | `FullscreenMaterial::run_in` / `run_after` / `run_before` (which replaced 0.18 `node_edges`) replaced by `schedule_configs` | Template uses the default schedule |
| 0.19 | `Hdr` moved from `bevy_render` to `bevy_camera` | Use `bevy::camera::Hdr` |
| 0.19 | `Shader` import-path getter methods removed; mesh view bind group layout changed (low-level) | Not used by templates |
| 0.19.1 | Internal fix so removing a `FullscreenMaterial` component cleans up its pipeline; no API change | None |
| 0.20 | WESL replaces naga_oil: `.wesl`, `import ...;`, `@if`, `constants::NAME`, new engine module paths; GLSL support removed | Library and templates converted to WESL |
| 0.20 | `AsBindGroup::unprepared_bind_group` renamed `build_bind_group` (manual impls only); `Material`/`MaterialExtension` gain `enable_oit`; `Tonemapping` moved to `bevy_render::view` (re-exported) | Unaffected |
| 0.20.1 | No material or shader API changes (version bumps and an internal volumetric fog shader fix) | None |
