# Cinematic shots and GPU rendering


Use this guide when a shader looks convincing in a still but breaks down as the camera or subject moves. Start with the user's target. A single Bevy material or `FullscreenMaterial` pass must work with the inputs it is given (its uniforms, `globals.time`, and the previous-pass texture). An installed skill can propose extra passes for a capable host, but a single-pass deliverable must remain playable on its own.

## Contents

- [Stage the action](#stage-the-action)
- [Six motion tests](#six-motion-tests)
- [Make the surface explain the light](#make-the-surface-explain-the-light)
- [Choose work by lifetime](#choose-work-by-lifetime)
- [Measure and verify](#measure-and-verify)

## Stage the action

Save a frame before the event, the instant the subject changes state and a frame showing the consequence. Render them with fixed exposure. View the silhouette at thumbnail size, then the contact or highlight at delivery size. If the action is hard to read in depth and material IDs, fix placement or timing first.

- **Scale and lens.** Pick a physical unit. Set field of view with `fov_to_focal`. Move the camera to change the relationship between foreground and background. For a thin-lens depth-of-field ray (offset the ray origin on the lens aperture and aim it through the focal plane), use the focus target's positive forward depth, `dot(target - ro, cam[2])`. Start each aperture sample from the original camera position because the helper moves its input origin.
- **Framing.** Project extreme points such as antennae, a wing tip or a spray arc with the camera's clip-from-world matrix. Check positive depth before interpreting UVs. Inspect intermediate positions through the shutter, including the fastest reversal. A clean center frame can still have a clipped blur trail.
- **Contact.** Track a point on each contacting surface. During a planted interval, measure normal separation and relative tangential drift in the moving support's frame. Mark the release time. If a foot slides with the camera still, inspect the pose and support mappings before adjusting shadows.
- **Exposure time.** Sample a pose, camera, lens and moving light at consistent times. Compare the projected path of the fastest feature with the spacing between shutter samples. Use more temporal samples or analytic swept coverage if it breaks into dots. Never sample another shot across a cut. For a loop, compare velocity as well as position on either side of the seam.

## Six motion tests

These examples come from procedural films. Apply the physical relationship to a new subject. The tests can be run with simple masks before building expensive materials.

| Film | Relationship to preserve | Failure to look for |
|---|---|---|
| After Rain | Plant feet on the curved fern. Let the support rebound on release. Give the hindwing its own twist and recovery. | Step through the downstroke. Check the feet, wing clearance and shadow at the same sample time. |
| Crosswind | Advance a body along a curve while holding its loaded span against sand. Carry scales on the body and leave pressure marks on the bed. | Freeze the camera and follow a scale against a grain. A released track should remain fixed as the animal advances. |
| New Earth | Drive spray, steam, ripples and the reflected plume from one impact position and time. Carry the cooling crust with the molten surface. | Check one frame before and after contact. Follow a foreground crest through the reflected light. |
| Winter Mail | Derive rolling angle from signed travel divided by wheel radius. Solve the rod endpoint from the crank position, guide axis and fixed length. | Check rod length over a full revolution. A tilted camera can disguise a sliding wheel. |
| Umbra | Launch fragments from the visible fissure. Use a shared acceleration for debris and a consistent light direction for the ring gap and terrain shadow. | Track an isolated glint across several frames. Check that small rocks sit on the actual triangulated surface. |
| First Song | Keep skin markings in rest coordinates. Deform the visible body and shadow together. Move the eyelid over the curved cornea. | Move the camera across the eye. The reflected scene should shift over the recessed iris while pigment stays attached. |

## Make the surface explain the light

**Eyes and fine structures.** Match the anatomy. Compound eyes need facet orientation and coverage. A vertebrate eye needs a curved wet exterior, a recessed iris, lids with thickness and occlusion at the rim. Rotate the view or light independently to expose painted catchlights. Give silhouette hairs and ridges actual coverage. For unresolved scales, blend toward average coverage and roughness using `projected_error_px` (WGSL helper in [forest LOD and temporal stability](forest-lod-temporal.md)). Compute derivatives in uniform control flow before cell selection or wrapping.

**Clear water.** Turn off fine noise. Build the broad shape and its shading normal from the same wave phase. `water_wave_d` (WGSL helper in [water quality](water-quality.md); `wesl/water.wesl` provides `gerstner_wave` for displacement) returns height, both horizontal derivatives and the Laplacian. Pass a world-space footprint in meters. Use `fresnel_dielectric` with the incident and transmitted media in the correct order. Check total internal reflection before using a refracted direction. Apply `beer_transmittance` over the path inside the medium. For a drop, trace the exit interface too. Test whether nearby details move through the bead as the viewing angle changes. See [water quality](water-quality.md).

**Smoke, steam and ice.** Intersect the volume bounds, clamp the far distance to the nearest solid on the same ray and skip empty intervals. An analytic volume step that accepts a source per unit length and handles the zero-extinction limit. Validate any early transmittance cutoff against hot emission behind dense smoke. Render the light and density separately when a plume looks like a uniform glow.

**Color.** Keep the template's established resolve order. The [standard AA path](rendering-pipeline.md#antialiasing-and-filtering) tone maps each spatial sample, averages and encodes once. In a custom film renderer, accumulate scene-linear shutter and lens radiance before the display transform. Document any change of order. Highlights can differ even with identical exposure.

## Choose work by lifetime

First decide what changes the result. Compare a reused pass against a version computed at every sample of the same exposure.

| Lifetime | Candidate work | Invalidation or test |
|---|---|---|
| Asset or seed | Generate a surface atlas, static mesh or spatial hierarchy once. Use instanced draws for repeated geometry. | Key by generator version, parameters, scale and seed. Retain offscreen shadow casters. |
| Frame | Share a slowly varying light field or remote grove over shutter samples. | Check fast light changes and parallax. The After Rain grove could be shared while the nearby wing and fern needed fresh poses. |
| View or pass | Reduce resolution on smooth scattering before changing silhouette resolution. | First Song used quarter width and height for its native water column, giving one ray per 16 output pixels. Inspect depth edges after reconstruction. |
| Secondary reflection | Reuse density and lighting, then integrate from the reflected viewpoint. | New Earth kept visible steam at UHD and used a 1600 × 900 reflection with 800 × 450 steam. Test bright crests and newly visible areas. |
| Ray or hit | Hoist ray-invariant setup. Evaluate expensive attributes after finding a winner. | Preserve displacement, coverage, IDs and all runners-up that affect bevels or blends. |

**Distance bounds.** Respect `@exact`, `@bound` and `@approx`. Extend culling bounds for motion, deformation and smooth blending. If a compact polynomial smooth minimum has radius `k`, a candidate can be skipped only when its lower bound clears the blend region and any secondary query. Preserve signed thresholds when squaring distances. Profile large per-fragment arrays against keeping only the required winners and recomputing cheap sites. A bisection refinement of a bracketed hit can refine a bracketed crossing. It cannot recover a thin wall stepped over entirely.

**Feedback.** Use separate read and write textures. Specify pass order, formats, filtering, clear values and the first valid frame. Reproject the previous deformed point. Reject out-of-bounds UVs, changed depth and changed feature IDs with temporal validity checks (in-bounds UV, matching depth, matching feature ID). A reflection may need a virtual hit. Compare with history disabled and inspect newly revealed pixels. Reset or replay state on a cut, seek, resize or context restore. In Bevy, implement feedback with ping-pong render targets (`Image` assets used as render targets) driven by custom render-graph nodes or `FullscreenMaterial` passes. See [shimmer diagnostics](forest-lod-temporal.md#motion-compensated-shimmer-and-disocclusion).

**Bevy / wgpu runtime.** Let Bevy's pipeline cache reuse compiled pipelines and specialize them once per key. Reuse render-target images and buffers instead of recreating them per frame. Check that the chosen texture format supports the filtering and blending you use (`wgpu` features such as float filtering). Keep CPU readback out of the frame loop; map buffers asynchronously and read them a few frames later. Bound outstanding frames. Drive animation from Bevy's `Time` rather than wall-clock reads. Pause work for hidden windows and change live resolution only after sustained misses or sustained headroom.

**Optional compute passes.** wgpu can update a grid by drawing to alternating textures. On native backends and WebGPU, consider compute for shared volumes, geometry generation or visibility lists. Check device limits and resource formats. Include transfers, synchronization and fallback behavior in the comparison. Keep the portable deliverable intact. Porting alone establishes no performance gain.

## Measure and verify

1. Use [paired measurements](frame-budgets.md#compare-two-versions-of-a-shader) with one GPU workload at a time. Lock resolution, exposure, seed, quality, camera and history. Separate cold compilation from warm draws. For GPU pass timings, use Bevy's `RenderDiagnosticsPlugin` (wgpu timestamp queries) and read results a few frames later rather than stalling the frame. Label draw plus synchronous readback as wall time.
2. Compare the worst crop, the full frame and a short sequence at normal speed. Check a second angle and a reset. Inspect floating-point output for non-finite values before encoding. Report the renderer string, buffer dimensions, sample count, median, p95 and visible regression. Keep a speed-only change when the gain repeats and the image survives.
3. For an offline film, key cached shots on source dependencies, settings, seeds and frame ranges. Decode the final export. Verify frame timestamps, joins, color tags and audio sync. Check the same critical motion after compression. Keep films, timing logs and review sheets outside the installed skill.
