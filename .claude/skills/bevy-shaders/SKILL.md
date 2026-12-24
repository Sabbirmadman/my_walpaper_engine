---
name: bevy-shaders
description: >-
  Entry-point ground rules for ANY shader or material code in a Bevy 0.20.1 project. Load whenever
  creating, editing, reviewing, porting, or debugging Bevy shaders or materials: .wesl or .wgsl
  files, Material, Material2d, MaterialExtension, ExtendedMaterial, StandardMaterial overrides,
  FullscreenMaterial or other post-processing, custom render passes, AsBindGroup, ShaderRef,
  ShaderType uniforms, sprite/UI/mesh shaders, outlines, dissolves, distortion, lighting, or
  visual effects. Covers coordinate systems, origins and axes, WESL imports, material and pass
  APIs, bind groups and uniform layout, the linear HDR color pipeline, and WGSL portability
  rules, then routes to specialist skills such as bevy-shader-coding for procedural shaders.
license: MIT
metadata:
  tags:
    - bevy
    - rust
    - wesl
    - wgsl
    - shader
    - material
    - post-processing
    - wgpu
  category: development
---

# Bevy Shaders: Entry Point (Bevy 0.20.1)

Load this for any shader or material work in a Bevy project. It sets the Bevy 0.20.1 ground rules; pull in specialist skills (see [Specialist Skill Routing](#specialist-skill-routing)) for the work at hand.

## 1. Coordinate Systems, Origins & Handedness

| Space | Origin | Axes / range | Notes |
|---|---|---|---|
| **3D world** | `(0, 0, 0)` | Right-handed: **+X right, +Y up, -Z forward** | Default camera looks down -Z; screen right is +X, screen up is +Y. |
| **2D world** | `(0, 0)`, screen center by default | **+X right, +Y up** | Sprite `Transform.translation.z` is draw order, not depth in a 3D sense. |
| **Texture / mesh UV** | `(0, 0)` **top-left** | `(1, 1)` **bottom-right**, **+Y down** | `in.uv.y` increases downward. Flip with `1.0 - uv.y` if you need +Y up. |
| **NDC / clip** | center | X `[-1, 1]` left to right, Y `[-1, 1]` bottom to top (**+Y up**) | Z is **reverse-Z** for 3D perspective: **1 = near, 0 = far**. |
| **Screen / fragment position** | `(0, 0)` **top-left** | **+Y down**, physical pixels | `@builtin(position)` in the fragment stage; divide by `view.viewport.zw` for 0..1. |

Do not assume Shadertoy/GLSL conventions (bottom-left `fragCoord`, +Y up UVs, [0, 1] forward depth).

## 2. WESL, Not naga_oil

Bevy 0.20 replaced the `naga_oil` preprocessor with [WESL](https://wesl-lang.dev) (a WGSL superset).

- Shader assets are **`.wesl`**. Imports are `import ...;` statements, end with `;`, and must come **before any declaration**.
- Conditionals use **`@if(...)`** / `@else` instead of `#ifdef`. Shader defs are read as `constants::NAME`.
- No `#import`, `#define_import_path`, `#ifdef`, or `#{...}`. A shader is importable at its asset path; relative imports use `super::`.
- Material bind group: **`@group(constants::MATERIAL_BIND_GROUP)`**, never a literal group number.
- Engine module paths are crate-structured:

| Use | Import |
|---|---|
| 3D vertex output | `import bevy_pbr::render::forward_io::VertexOutput;` |
| 3D time / view | `import bevy_pbr::render::mesh_view_bindings::{globals, view};` |
| 2D vertex output | `import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;` |
| 2D time / view | `import bevy_sprite_render::mesh2d::view_bindings::{globals, view};` |
| Fullscreen vertex output | `import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;` |

- `globals.time` is seconds since startup; `view.world_position` is the camera position; `view.viewport` is `(x, y, width, height)` in physical pixels.
- Plain **`.wgsl`** files with no preprocessor directives still load. **GLSL support was removed** in 0.20.

## 3. Material & Pass APIs

| Goal | API | Rust location | Shader bindings |
|---|---|---|---|
| 3D mesh material | `Material` + `MaterialPlugin<T>` | prelude; `ShaderRef` from `bevy::shader::ShaderRef` | `@group(constants::MATERIAL_BIND_GROUP)` |
| 2D mesh material | `Material2d` + `Material2dPlugin<T>` | `bevy::sprite_render` | `@group(constants::MATERIAL_BIND_GROUP)` |
| Extend `StandardMaterial` | `ExtendedMaterial<StandardMaterial, T>` + `MaterialExtension` | `bevy::pbr` | extension uniforms from `@binding(100)` |
| Fullscreen / post-process | `FullscreenMaterial` + `FullscreenMaterialPlugin<T>` | `bevy::core_pipeline::fullscreen_material` | `@group(0)`: 0 previous-pass texture, 1 sampler, 2 component uniform |

- `FullscreenMaterial` is a camera component (`Component + ExtractComponent + ShaderType`). **`globals` is not bound**, so pass time and resolution in the component. It runs before tonemapping.
- Prepass/shadow participation is controlled by the `enable_prepass` / `enable_shadows` trait methods on `Material` / `MaterialExtension`.
- HDR targets: add the **`bevy::camera::Hdr`** component to the camera (`Camera.hdr` no longer exists).
- Manual `AsBindGroup` impls use `build_bind_group` (renamed from `unprepared_bind_group` in 0.20).

## 4. Color Pipeline

- `Material`, `Material2d`, and `FullscreenMaterial` output **linear HDR** color.
- Let Bevy apply the camera's `Tonemapping` and sRGB encoding. Do not tonemap or gamma-encode in these shaders, or the result is double-tonemapped / washed out.
- Add `Hdr` to the camera when you need an HDR intermediate target (bloom, HDR post-processing).

## 5. Bind Groups & Uniform Layout

- Material uniforms and textures: `@group(constants::MATERIAL_BIND_GROUP) @binding(N)`, mirrored in Rust by `#[derive(AsBindGroup)]`.
- Mirror uniform structs in Rust with `#[derive(ShaderType)]` (`encase` 0.12) so layouts follow WGSL rules.
- Prefer `vec4<f32>` / `LinearRgba` over `vec3<f32>` in uniform structs (`vec3` has 16-byte alignment and wastes the slot).
- Pad uniform struct sizes to multiples of **16 bytes** for WebGL2 compatibility.
- Preserve existing bind groups and uniform layouts unless the change requires otherwise.

## 6. WGSL / WESL Portability Rules

- **No GLSL leftovers**: use `vec2<f32>` / `mat3x3<f32>`, `atan2(y, x)`, `inverseSqrt(x)`, `dpdx` / `dpdy`, `@fragment fn fragment(...)`.
- **Modulo**: WGSL `%` truncates toward zero; use Euclidean modulo (`x - y * floor(x / y)`) for negative values.
- **No function overloading**: give variants distinct names (`fbm2d`, `fbm3d`).
- **Immutable parameters**: copy a parameter into a `var` before mutating it.
- **No ternary `? :`**: use `select(false_val, true_val, cond)` or `if / else`.
- **Hashes**: use integer PCG-style hashes, never `fract(sin(dot(...)))` sine hashes.
- **Uniform control flow**: evaluate `dpdx`, `dpdy`, `fwidth`, and implicit-LOD `textureSample` outside non-uniform branches and loops.
- **NaN guards**: `smoothstep(lo, hi, x)` needs `lo < hi`; guard `sqrt` (non-negative), `pow` (positive base), and `normalize` (non-zero).
- **Reserved keywords**: avoid identifiers such as `target`, `ref`, `type`, `module`.

## Specialist Skill Routing

Keep this skill loaded, then pull in a specialist when the work matches:

| Specialist skill | Pull in when the work involves |
|---|---|
| **`bevy-shader-coding`** | Procedural shaders and procedural art; SDFs and raymarching; noise, terrain, water, vegetation, procedural buildings; porting GLSL / Shadertoy shaders to Bevy. Ships a 15-module `wesl/` helper library, starter templates (`material_2d`, `material_3d`, `fullscreen_raymarch`), the `wgsl_tools.py` bundler / linter / `naga` checker, and 24 graphics math, readability, and review references. For gameplay outlines, hit flashes, bloom/emissive tuning, and readable VFX, read its `references/gameplay-readability.md`. |

Specialist skills are installed as siblings of this one (for example `.claude/skills/bevy-shader-coding/` next to `.claude/skills/bevy-shaders/`). If a specialist is not installed, follow the ground rules above and the project's existing shader conventions.

## Delivery

- Deliver the Rust wiring (`Material` / `Material2d` / `MaterialExtension` / `FullscreenMaterial`) and the `.wesl` shader source together.
- Validate shaders with `naga` when available and run `cargo check` in the host Bevy crate; report the results.
