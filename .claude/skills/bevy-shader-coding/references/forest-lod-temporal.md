# Forest LOD and temporal shimmer diagnostics


Benchmarking tree representations requires generating one seeded tree as both an exact 3D triangle mesh and a GPU-baked multi-view atlas, sharing lighting, sun, sky, and root-anchored wind across bands, and measuring shimmer separately from disocclusion. In Bevy, compare the `all-mesh`, `upright-cards`, `parallax-impostors`, and `lod-2band` modes by switching a mode uniform (or swapping materials) in the same scene, with the mesh trees drawn through `templates/material_3d/` and the impostors as instanced boxes.

## Contents

- [Dual representation from one seed](#dual-representation-from-one-seed)
- [Parallax impostor marching](#parallax-impostor-marching)
- [Two-band LOD and shared wind](#two-band-lod-and-shared-wind)
- [Motion-compensated shimmer and disocclusion](#motion-compensated-shimmer-and-disocclusion)

## Dual representation from one seed

Generate the canonical tree once per seed with root at `(0, 0, 0)` and normalized height `[0, 1]`. Store trunk, articulated boughs, and needle clusters with vertex normals, vertex AO, material ID (`0` wood, `1` foliage), translucency thickness, and root-anchored wind weights.

Bake the exact GPU mesh into an `8 × 8` full-sphere octahedral atlas (`64` views at `128 × 128` texels = `1024 × 1024`):
- **Albedo + coverage (`RGBA8`)**: `linear_to_srgb` base albedo and binary silhouette alpha (`4,194,304` bytes).
- **Normal + AO (`RGBA8`)**: object-space normal and baked vertex AO (`4,194,304` bytes).
- **Depth + material (`RGBA16F`)**: orthographic signed depth `dot(p - center, view_dir) / radius` in `[-1, 1]`, material ID, and thickness (`8,388,608` bytes).

Total steady-state atlas footprint is `16,777,216` bytes (`16.00 MiB`). Using `NEAREST` filtering on depth avoids smearing empty sky depth across branch silhouettes.

## Parallax impostor marching

Rasterize an instanced bounding box expanded slightly for wind sway (front-face culling, e.g. a `Material` with front-face culling so rays entering the box remain valid). Transform the camera ray into canonical un-rotated tree space, intersect the box with `ray_box`, and encode the view direction into octahedral grid coordinates to select the nearest atlas slice from the enclosing octahedral triangle.

March the selected view across the box interval in canonical coordinates:

```wgsl
// Sample orthographic slice depth at a ray position and test against a thin surface shell.
fn impostor_shell_hit(ray_depth_norm: f32, atlas_depth_norm: f32, atlas_cov: f32, shell_width: f32) -> bool {
    return atlas_cov > 0.5 && ray_depth_norm <= atlas_depth_norm && ray_depth_norm >= atlas_depth_norm - shell_width;
}
```

When the ray crosses into a view's shell (`shell_width` around `0.15` in normalized radius units), refine the hit with five binary-search steps, perform a coverage-weighted `2 × 2` filter for albedo and normal within the tile, and write the fragment depth (`@builtin(frag_depth)`) from the reconstructed world hit so impostors intersect terrain slopes and adjacent 3D meshes accurately.

By contrast, an `upright-cards` baseline rotates a single front slice around Y to face the camera without depth offset or view blending, exposing silhouette error and luminance shimmer under vertical or lateral camera motion.

## Two-band LOD and shared wind

Select near 3D meshes versus far parallax impostors per instance using `projected_error_px` (not in `wesl/camera.wesl`; WGSL implementation below):

```wgsl
fn projected_error_px(world_error: f32, depth: f32, focal: f32, image_height: f32) -> f32 {
    return max(world_error, 0.0) * max(focal, 0.0) * max(image_height, 0.0) / (2.0 * max(depth, 1e-5));
}
```

```wgsl
// Partition tree instances by projected geometric detail error in screen pixels.
fn use_near_tree_mesh(tree_scale: f32, forward_depth: f32, focal: f32, image_height: f32, threshold_px: f32) -> bool {
    var detail_error_world: f32 = 0.024 * tree_scale;
    return projected_error_px(detail_error_world, forward_depth, focal, image_height) >= threshold_px;
}
```

Apply the same root-anchored macro bend (`pow(y_norm, 1.45)`) in canonical space to both the 3D mesh vertices and the ray coordinates inside the parallax impostor march so crowns sway together across the LOD boundary. Evaluate `shade_forest_surface` identically on mesh, impostor, upright card, and terrain fragments with warm backlit foliage translucency and aerial fog.

## Motion-compensated shimmer and disocclusion

To distinguish temporal flicker from legitimate camera parallax, output each fragment's previous-frame deformed world position (`prev_world_pos`) and representation ID (`0` sky, `1` terrain, `2` mesh, `3` impostor, `4` card). Reproject `prev_world_pos` with the previous frame's view-projection matrix, reject out-of-bounds UVs, sky/foreground mismatches, or depth discontinuities (`abs(prev_depth - expected_prev_dist) > 0.10 * expected_prev_dist + 0.45`), and compute `abs(cur_lum - prev_lum)` only on mutually visible pixels.

Use deterministic fixture camera paths in a test scene (`still`, `strafe`, `wind-only`, `disocclusion`, `cut`) and diagnostic modes (`0` final, `1` silhouette/coverage, `2` world normals, `3` LOD band, `4` luminance shimmer error, `5` disocclusion mask) to inspect failing frames before tuning thresholds or adding a coarser canopy band.
