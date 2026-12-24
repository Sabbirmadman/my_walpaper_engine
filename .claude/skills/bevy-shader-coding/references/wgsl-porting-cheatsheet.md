# GLSL / Shadertoy to Bevy WGSL Porting Cheatsheet

Quick reference for porting GLSL ES 3.00 / Shadertoy code into valid, portable Bevy WGSL.

## Types & Constructors

| GLSL | WGSL | Notes |
|---|---|---|
| `float`, `int`, `uint` | `f32`, `i32`, `u32` | Explicit float literals (`1.0`, not `1`) |
| `vec2`, `vec3`, `vec4` | `vec2<f32>`, `vec3<f32>`, `vec4<f32>` | `vec3f` also works in modern WGSL; `vec3<f32>` is universal |
| `ivec2`, `uvec3` | `vec2<i32>`, `vec3<u32>` | |
| `mat2`, `mat3`, `mat4` | `mat2x2<f32>`, `mat3x3<f32>`, `mat4x4<f32>` | Column-major in both GLSL and WGSL |
| `const float X = 1.0;` | `const X: f32 = 1.0;` | Module-scope compile-time constant |
| `float x = 1.0;` (mutable) | `var x: f32 = 1.0;` (or `var x = 1.0;`) | `let` is immutable, `var` is mutable |

## Critical Behavioral Differences

1. **`mod(x, y)` vs `%`**:
   - GLSL `mod(x, y)` is **Euclidean modulo** (`x - y * floor(x / y)`), always matching the sign of `y`.
   - WGSL `x % y` is **truncated remainder** (negative for negative `x`), which breaks negative-coordinate tiling and domain repetition!
   - **Fix**: Use `mod_f32`, `mod_v2`, `mod_v3` from `bevy_shader_coding::common`.
2. **No Function Overloading**:
   - WGSL forbids two functions with the same name and different parameter types.
   - **Fix**: Suffix by type/dimension (e.g. `dot2_v2`, `dot2_v3`, `fbm2d`, `fbm3d`).
3. **Immutable Function Parameters**:
   - In GLSL you can reassign a parameter (`p = p - c;`). In WGSL parameters are immutable!
   - **Fix**: Copy into a local variable first: `var p = p_in;`.
4. **No Ternary `a ? b : c`**:
   - **Fix**: Use `select(false_val, true_val, condition)` — **note the reversed argument order!** (false first, true second, condition last). Or use `if / else`.
5. **Math Built-in Renames**:
   - `atan(y, x)` -> `atan2(y, x)`
   - `inversesqrt(x)` -> `inverseSqrt(x)`
   - `dFdx(x)` / `dFdy(x)` -> `dpdx(x)` / `dpdy(x)`
   - `texture(s, uv)` -> `textureSample(tex, samp, uv)`
   - `texelFetch(s, ivec2(xy), 0)` -> `textureLoad(tex, vec2<i32>(xy), 0)`
   - `saturate(x)` is a **built-in** in WGSL!
6. **Strict Uniform Control Flow**:
   - `dpdx`, `dpdy`, `fwidth`, and `textureSample` (implicit derivatives) **must** be called in uniform control flow in WGSL (naga rejects them inside non-uniform `if` or loops).
   - **Fix**: Compute `let w = fwidth(p);` before branching, or use `textureSampleLevel(tex, samp, uv, lod)` inside loops/branches.
7. **WGSL Reserved Keywords**:
   - Avoid naming variables or parameters `target`, `ref`, `type`, `self`, `module`, `final`, `override`, `storage`, `uniform`, `workgroup`, `let`, `var`, `fn`.
8. **No Forward Function Declarations**:
   - WGSL resolves module-scope functions in any order within the same module, so prototypes (`vec2 map(vec3 p);`) are neither needed nor valid syntax.
