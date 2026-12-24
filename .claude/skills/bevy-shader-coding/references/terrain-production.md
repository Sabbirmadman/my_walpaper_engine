# Procedural terrain: silhouette to production


Start from [`templates/fullscreen_raymarch/`](../templates/fullscreen_raymarch/) (a Bevy 0.20 `FullscreenMaterial`
raymarch canvas) for a designed valley with ridged/eroded detail, altitude/slope snow, rock strata,
grass and aerial depth. Use [`templates/material_3d/`](../templates/material_3d/) when the terrain is a displaced mesh; use
[`templates/material_2d/`](../templates/material_2d/) for a top-down height/river map. These are heightfields, not arbitrary 3D geology.

## Contents

- [Choose the representation](#choose-the-representation)
- [Build independent fields](#build-independent-fields)
- [Tracing and normals](#tracing-and-normals)
- [Materials and atmosphere](#materials-and-atmosphere)
- [Game integration and LOD](#game-integration-and-lod)
- [Quality checks](#quality-checks)
- [Sources](#sources)

## Choose the representation

| Need | Representation | Cost / limitation |
|---|---|---|
| Mountains, valleys, dunes, islands | Heightfield `y - h(xz)` | One height per horizontal point; no caves or overhangs |
| Caves, arches, undercuts | 3D density / SDF composition | More sampling and stricter distance bounds; meshing needs an extraction stage |
| Interactive terrain in a game | Chunked mesh/clipmap generated from fields | Requires LOD, seams, normals, colliders, streaming and stable coordinates |
| Real drainage/erosion | Separate simulation or constrained graph | A noise warp does not compute sediment transport or connected drainage |

The NVIDIA density-terrain source discusses a meshing pipeline. This repository's standalone examples raymarch
fields; they do not implement that chapter's marching-cubes extraction or GPU block streamer.

## Build independent fields

Choose the valley/canyon/island silhouette first. Add broad variation, then ridged or slope-damped detail. Reserve
river, road and settlement masks before adding high-frequency surface noise. Keep gameplay constraints independent
from aesthetic detail. A template's coordinate scale and altitude are artistic scene units unless explicitly
declared in meters/kilometers.

The recipe below uses `eroded_fbm` (slope-damped fBm), which is not in the `wesl/` library; here it is in WGSL:

```wgsl
fn eroded_fbm(p_in: vec2<f32>, octaves: i32) -> f32 {
    let octave_rotation = mat2x2<f32>(vec2<f32>(0.8, 0.6), vec2<f32>(-0.6, 0.8));
    var p = p_in;
    var h = 0.0;
    var amp = 0.5;
    var slope = vec2<f32>(0.0);
    for (var i = 0; i < octaves; i = i + 1) {
        let n = gradient_noise2d_deriv(p);
        slope += n.yz;
        h += amp * n.x / (1.0 + dot(slope, slope));
        amp *= 0.5;
        p = 2.0 * (octave_rotation * p);
    }
    return 2.0 * h;
}
```

```wgsl
fn terrain_planning_fields(world: vec2<f32>) -> vec2<f32> {
    var corridor: f32 = 1.0 - exp(-0.085 * world.x * world.x);
    var relief: f32 = 0.8 + 1.4 * eroded_fbm(world * 0.3, 6);
    var elevation: f32 = 0.18 + max(relief, 0.1) * corridor;
    return vec2<f32>(elevation, 1.0 - corridor);
}
```

The second channel is a planned lowland corridor. It is not guaranteed to drain downhill or connect to a river
outlet. See `noise-use-cases.md` for a deliberately designed river mask and the hybrid height helper.

`eroded_fbm` damps detail using accumulated noise slope; it gives an eroded appearance without simulating erosion.
`ridged_fbm2d` emphasizes crests, while billow gives rounded lobes. Mix different roles rather than assigning all
octaves equal importance everywhere.

## Tracing and normals

`p.y - h(p.xz)` is a vertical gap, not a signed distance. A safe global conversion requires a bound `L` on the
height gradient: divide the gap by `sqrt(1 + L*L)`. An underestimated gradient bound can skip a thin ridge. The
alpine example uses an artistic scale of 0.12 for secondary shadows/AO. It is not a proven global Lipschitz bound
for arbitrary noise amplitudes or warp strengths. Its primary intersection uses distance-proportional sampling
with 320 iterations and ten bisection steps after a crossing. That eliminates the small-gap tracer's horizon
stalling, but a sufficiently narrow feature can still be missed between coarse samples.

The procedural alpine trace first tests `alpine_ceiling`, then evaluates two eroded octaves in `alpine_may_hit`.
The remaining four eroded octaves have total amplitude at most `sqrt(0.5) * 15/32`. The upper estimate also
allows maximum ridge, broad terrain and grain contributions. Recompute both bounds and the global ceiling
after changing the height coefficients. The cached pass uses bilinear heights, so it bypasses the local
procedural test. A full-surface sampling test to catch regressions in the estimate.

For strict intersection guarantees, derive bounds for every composition or use a bracketed/refined heightfield
tracer with a sampling resolution matched to the smallest feature. For coarse-to-fine traversal, use min/max
height pyramids or hierarchical bounds. Do not increase displacement amplitude without updating traversal.

Normals should come from the same field and filtering as geometry. Analytic `gradient_noise2d_deriv` derivatives are
useful when every transform's chain rule is included. Otherwise use a finite-difference epsilon proportional to
the world-space pixel footprint; a fixed tiny epsilon makes distant snow/rock shimmer.

## Materials and atmosphere

| Field | Material use | Important control |
|---|---|---|
| Altitude | Snow line, tree line, sediment bands | World units; add a small low-frequency breakup |
| Upward normal | Snow accumulation, grass on flats, exposed rock on steep faces | Smooth transitions instead of binary masks |
| Slope / aspect | Wetness, sun-exposed versus sheltered terrain | Use the geometric normal and consistent sun direction |
| Surface grain | Rock color, roughness and fine detail | Fade frequencies that fall below a pixel |
| Planned corridor | Grass valley, river or road reservation | Carve/flatten geometry separately from painting a mask |
| Distance / height fog | Atmospheric depth between ridges | Match fog to the sky; avoid a separate grey horizon strip |

A compact alpine shader can use analytic sky color (`sky_gradient`) and height fog. A more expensive option is a
physically based atmosphere marched along the view ray. Snow is a material mask in both; neither simulates accumulation, melting
or wind transport. Rock strata affect color, not geological layers of separate geometry.

## Game integration and LOD

- Derive coordinates from stable global/chunk IDs. Camera-relative rendering can improve precision, but the
  procedural seed and phase must stay tied to the world.
- Sample the same boundary coordinates on neighboring chunks. Skirts alone hide gaps but do not make different
  height samples agree. Shared edge samples, transition meshes or geomorphing are needed for correct LOD seams.
- Evaluate geometric displacement at the mesh's resolvable scale. Put smaller detail into filtered normal or
  roughness fields. Generate colliders at a suitable gameplay resolution, not necessarily render resolution.
- **Mesh LOD for large terrains and planets:** build both a flat heightfield and a 6-face cube-sphere that stay crack-free from orbit to ground using a 2:1 balanced quadtree, explicit 2-slot edge neighbor tracking, 16-variant macro-quad edge stitching, neighbor-LOD normal repair, and canonical 3D world-direction sampling with bit-exact dyadic boundary coordinates. In Bevy, generate the LOD meshes on the CPU (or in a compute pass) and draw them with `templates/material_3d/` or a `MaterialExtension`; add a debug mode that freezes LOD selection and a debug overlay so you can verify zero cracks and zero lighting seams across all 12 cube edges and 8 cube corners during static camera sweeps.
- Bake static expensive masks when appropriate. Update terrain, biome, water, foliage and collision data together
  when the base field changes. A rendered fragment shader is not an exported terrain asset.
- Heights alone do not guarantee navigability. Slope limits, road connectivity, playable areas and water outlets
  should be explicit constraints.

## Quality checks

Render beauty plus elevation, normal, material and step-cost views. Inspect foreground,
silhouette, grazing views and multiple camera positions. No-NaN/nonblack rendering is a smoke test; it does not
prove intersection correctness or aesthetic quality. Inspect images after each field/lighting change.

For close views, add supersampling and shadow detail only after silhouettes and material separation read well.
For an engine, test across LOD transitions and chunk borders. For water/shore coupling, compare the actual surface
heights before choosing the visible material; sea-level altitude alone is insufficient when waves move.

## Sources

- [Ryan Geiss, GPU Gems 3 chapter 1](https://developer.nvidia.com/gpugems/gpugems3/part-i-geometry/chapter-1-generating-complex-procedural-terrains-using-gpu):
  density functions, caves/overhangs, GPU blocks and surface extraction; different from a simple heightfield.
- [Quilez, advanced noise](https://iquilezles.org/articles/morenoise/): derivative/slope-aware detail, credited
  by the existing `eroded_fbm` implementation.
- [The Book of Shaders, fBm](https://thebookofshaders.com/13/): octave composition and ridged shaping.
- [Kenny Pirman, `hello-terrain`](https://github.com/kenjinp/hello-terrain/blob/b203ef2b38224af7179a1213fca34cff66a60def/packages/three/src/quadtree/balance2to1.ts): 2:1 quadtree balancing and 2-slot edge seam patterns (`balance2to1.ts`, `seams.ts`).
- [SimonDev, `ProceduralTerrain_Part10`](https://github.com/SimonDevYoutube/ProceduralTerrain_Part10/blob/09448f7cf6fa98a624cb50999109cafd378295a8/src/terrain-builder-threaded-worker.js): neighbor-LOD conformity and repaired edge normals.

The local shaders compose original MIT library functions; no external shader source is copied.
