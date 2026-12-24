# Subject Routing


Start here when the request names a subject ("a jellyfish", "a snowy mountain", "a neon logo"). Each row gives the
rendering model, the library functions that do the heavy lifting, the template to start from, and the reference
section with the formulas. The formula files use geometry-first names; this table maps them to subjects.

## Contents

- [Choosing a rendering model](#choosing-a-rendering-model)
- [Characters and creatures](#characters-and-creatures)
- [Plants and nature objects](#plants-and-nature-objects)
- [Landscapes, sky and weather](#landscapes-sky-and-weather)
- [Built and manufactured things](#built-and-manufactured-things)
- [Materials and surfaces](#materials-and-surfaces)
- [2D graphics and motion design](#2d-graphics-and-motion-design)
- [Formal names to subjects](#formal-names-to-subjects)

## Choosing a rendering model

| The image is... | Model | Template |
|---|---|---|
| flat graphic, poster, icon, logo, UI, pattern | 2D distance fields + antialiased fill (`smoothstep` over one pixel) | `templates/material_2d/` |
| sculpted 3D objects, characters, still lifes | SDF raymarching | `templates/fullscreen_raymarch/` |
| landscape, terrain | heightfield march (scaled bound) | `templates/fullscreen_raymarch/` + [terrain production](terrain-production.md) |
| sea, ocean, lake surface | heightfield trace in a wave slab + Fresnel reflection | `templates/fullscreen_raymarch/` + [water quality](water-quality.md) |
| clouds, smoke, fog volumes, nebulae, fire | volume integration | `templates/fullscreen_raymarch/` + [rendering pipeline](rendering-pipeline.md) "Volumes" |
| sparse heterogeneous fog, ratio tracking, brick majorant grid | 3D DDA empty-brick skipping + ratio tracking vs fine quadrature | `templates/fullscreen_raymarch/` + a 3D brick-grid texture baked by a compute or render pass |
| Morpho, iridescent butterfly wing | absorbing wing pigment under angle-dependent scale return | `templates/fullscreen_raymarch/` |
| sea gooseberry, comb jelly | analytic optical path, eight moving comb rows, back-to-front compositing | `templates/fullscreen_raymarch/` |
| black hole, accretion disk | null-ray orbital integration and disk-plane intersections | `templates/fullscreen_raymarch/` |
| flow engraving, wind map, streamline print | line integral convolution of paper noise | `templates/material_2d/` |
| woods, meadow edges, riparian vegetation | Stable founder groves, moisture-dependent species and a crown-derived understory | `templates/material_2d/` (top-down view); [vegetation habitats](vegetation-habitats.md) |
| growing spots, labyrinth patterns, paintable chemical field | persistent two-channel reaction-diffusion | ping-pong render targets updated by a custom `FullscreenMaterial` pass each frame |
| static terrain on a moving camera | feedback height atlas and procedural fallback | cached height atlas in a render target + `templates/fullscreen_raymarch/` |
| agate, gemstone cross-section, mineral strata | warped contours, filtered growth bands, Voronoi quartz faces | `templates/material_2d/` |
| patina, layered wear, breaking up repeated surface grain | Blend three seeded samples on a triangular lattice. Keep object-local wear in a separate coordinate system. | `templates/material_3d/` / `templates/material_2d/`; [material sampling study](material-sampling.md) |
| texture, material swatch, wallpaper | 2D procedural pattern | `templates/material_2d/` |
| comparing noise families / learning noise | 2D scalar-field board | `templates/material_2d/`; [noise use cases](noise-use-cases.md) |
| game heightmap, biome map, designed river | 2D height + separate masks | `templates/material_2d/`; `hybrid_terrain_height` ([noise use cases](noise-use-cases.md)) |
| city, skyscraper, procedural building facade | SDF massing + filtered material fields | `templates/fullscreen_raymarch/`; [procedural buildings](procedural-buildings.md); `building_profile`, `facade_window_mask` |
| alpine valley, snow/rock biome, production terrain | designed heightfield + material masks | `templates/fullscreen_raymarch/`; [terrain production](terrain-production.md) |
| clear coast, lagoon, shallow refractive water | water/land heightfields + secondary rays | `templates/fullscreen_raymarch/` / `templates/material_3d/`; [water quality](water-quality.md); `water_wave_d`, `fresnel_dielectric`, `beer_transmittance` (see water quality) |

## Characters and creatures

| Subject | Build with | Formulas |
|---|---|---|
| head, body, torso | `sd_ellipsoid` masses joined with `op_smooth_union`; `sd_round_cone` (WGSL helper in [sdf library guide](sdf-library-guide.md)) for neck and snout | couples-sdf 17 (bilobed carrier), cookbook "Bilateral Organic SDF Composition" |
| eye sockets, nostrils, mouth corners | sphere subtraction or `op_smooth_subtract` of an ellipsoid | couples-sdf 18 (paired concavity) |
| eyes | `sd_sphere` + analytic `ray_sphere` for glossy cornea; iris from `voronoi2d` / radial `cubic_pulse` | couples-materials 18 (radial ring field) |
| eyelids, lips, eyebrows | capped torus, `sd_arc` (2D), hollow sphere shells | couples-sdf 19 (aperture curve), 22 (clipped shell) |
| limbs, fingers, tails, tentacles | `sd_round_cone`, `sd_capsule`, swept quadratic Bezier tubes | sdf-library-guide "Booleans and smooth blends" |
| hair, fur, whiskers | swept quadratic Bezier strands, `curl_noise2d` for flow, anisotropic highlights | couples-sdf 21 (strand perturbation) |
| skin | `wrap_diffuse`, `translucency` + thickness estimates, red-tinted terminator | rendering-pipeline "Lighting" |
| cloth, knit | fabric-style micro displacement (step_scale 0.7) | couples-sdf 23 |
| jellyfish, ghosts, glass creatures | hollow sphere shell, `op_onion`, `translucency`, additive glow | couples-sdf 22 |

## Plants and nature objects

| Subject | Build with | Formulas |
|---|---|---|
| flower, petals | `op_rep_polar` + `sd_uneven_capsule` / `sd_vesica`; neighbor-checked for varied petals | sdf-library-guide "Repetition" |
| leaves | `sd_vesica` (2D) extruded with `op_extrude`, veins from `voronoi2d` | couples-materials 12 |
| trees (stylized) | `sd_cone` (WGSL helper in [formula couples sdf](formula-code-couples-sdf.md)) tiers + `sd_cylinder` trunk; forests with neighbor-checked repetition | couples-sdf 24-25 |
| grass, foliage clumps | density fields placed on a grid with suitability masks | couples-terrain 19-21 |
| rocks, pebbles | `sd_round_box` / `sd_ellipsoid` + `fbm3d` displacement, `voronoi2d` facets | sdf-library-guide "Deformation" |
| coral, sponge, bone | gyroid field `dot(sin(p), cos(p.zxy))` intersected with a bounding shape | [sdf library guide](sdf-library-guide.md)
| shells, horns | `sd_capped_torus` ([rendering pipeline](rendering-pipeline.md) helper), `op_twist_y`, `op_onion` | sdf-library-guide "Deformation" |
| fruit | spheres and ellipsoids, `op_smooth_subtract` dimples, `voronoi2d` skin pores | couples-sdf 9 |

## Landscapes, sky and weather

| Subject | Build with | Formulas |
|---|---|---|
| mountains | `eroded_fbm` height, `ridged_fbm2d` crests, slope/altitude masks | couples-terrain 1-12, [terrain production](terrain-production.md) |
| snow | upward-facing accumulation mask (`n.y`) + altitude + noise breakup | couples-terrain 22 |
| desert dunes | `ridged_fbm2d` along one axis + `domain_warp2d`, low sun | couples-terrain 23 (layered ridge) |
| ocean, lakes | [water quality](water-quality.md): dispersive exp-sine waves with analytic slope and curvature, `fresnel_schlick` sky reflection, GGX glint with distance roughness, curvature foam; calm lakes: `ray_plane` + simplex-noise ripples ([noise use cases](noise-use-cases.md)) | rendering-pipeline "Lighting" |
| sky, sunset | `sky_gradient` or `simple_sky` ([rendering pipeline](rendering-pipeline.md)); `sun_disk` | rendering-pipeline "Sky, fog and aerial perspective" |
| clouds | volumetric clouds: coverage fBm, Beer-powder darkening, dual Henyey-Greenstein phase, analytic volume steps | rendering-pipeline "Volumes" |
| fog, mist, haze | `exp_fog`, `height_fog`, aerial perspective with horizon-clamped sky | couples-terrain 13-14 |
| night sky, stars | per-cell `hash32` stars, blackbody colors, twinkle with `sin(globals.time)` | `templates/material_2d/` |
| fire, lava, embers | `fbm3d`, `domain_warp2d` / `curl_noise2d`, simplex noise with animated rotation ([noise use cases](noise-use-cases.md)) for churning flow, blackbody color (1200-1800 K), additive glow, AgX | rendering-pipeline "Volumes" |
| rain, snowfall | repeated streaks with `op_rep` + per-cell `hash12` phase | sdf-library-guide "Repetition" |

## Built and manufactured things

| Subject | Build with | Formulas |
|---|---|---|
| buildings, rooms | `sd_box` / `sd_round_box`, `op_subtract` windows with `op_rep_lim` | sdf-library-guide "Repetition" |
| brick or stone tower | radial row-cell space, staggered rows, interstitial mortar shell | couples-sdf 13-16, cookbook "Cylindrical Modular Cell Lattice" |
| machinery, sci-fi panels | chamfered union, engraved panel lines, `sd_box_frame` | library-index (operators) |
| stairs, terraces, ziggurats | stepped union of repeated boxes | library-index (operators) |
| columns, pillars | `sd_cylinder` + `op_rep_polar` flutes, `op_rep_lim` colonnades | sdf-library-guide "Repetition" |
| vases, bottles, chess pieces | 2D profile + `op_revolve` | sdf-library-guide "From 2D to 3D" |
| chains, rings, jewelry | `sd_link`, `sd_torus`, metal `shade_pbr(metal = 1)` | rendering-pipeline "Color and materials" |
| text-like logos, badges | 2D SDFs + `op_extrude`, `sd_star5`, `sd_hexagon` | sdf-library-guide "From 2D to 3D" |
| glass objects | analytic `ray_sphere`/`ray_box` + `fresnel_schlick` + refracted sky | rendering-pipeline "Lighting" |

## Materials and surfaces

| Subject | Build with | Formulas |
|---|---|---|
| marble, agate | `domain_warp2d_qr` (color from q and r; [noise use cases](noise-use-cases.md)) | `templates/material_2d/` |
| wood | rings: `fract(radius * k + fbm2d)`, grain stretched along one axis | couples-materials 18 |
| cracked mud, crackle glaze | `voronoi_border2d` (constant-width cracks; WGSL helper in [noise use cases](noise-use-cases.md)) | `templates/material_2d/` |
| tiles, honeycomb, scales | `hex_grid` + `hex_edge_distance` bevels, per-tile `hash12` color | `templates/material_2d/` |
| checkerboard floors | `filtered_checker` with ray-footprint width | `templates/fullscreen_raymarch/` |
| rust, dirt, wear | `fbm2d` / `fbm3d` masks biased by gravity and curvature, edge wear from AO | couples-materials 15-16 |
| metal, plastic, ceramic | `shade_pbr` roughness/metallic, `env_brdf_approx` sky reflections | rendering-pipeline "Lighting" |
| weaves, mazes, circuits | `truchet_arcs`, mirrored domain repetition | `templates/material_2d/` |

## 2D graphics and motion design

| Subject | Build with | Formulas |
|---|---|---|
| poster, landscape silhouette | ridges from `fbm2d` lines, layered back to front, perceptually mixed (Oklab) sky | `templates/material_2d/` |
| icons, UI shapes | `sd_rounded_box2d` (per-corner), `sd_circle`, `sdf_stroke` (couples-materials 4) | couples-materials 3-4 |
| loaders, gauges, rings | `sd_arc`, `op_onion`, time-driven aperture | couples-materials 25-26 |
| charts, badges, signage | pie/arc sectors (pie charts, radar sweeps), horseshoe (magnets, U-bends), parabola segment (arches, domes), egg (eggs, drops, cartoon heads) shapes built from [sdf library guide](sdf-library-guide.md) primitives |
| kaleidoscopes, mandalas | `op_rep_polar`, coordinate folding, `iq_palette` | sdf-library-guide "Repetition" |
| retro sunsets, synthwave | `filtered_stripes`, `filtered_grid` in perspective, `tonemap_aces` | `templates/material_2d/` |
| looping animation | integer-frequency `cos(TAU * t)`, `iq_palette` with integer c | couples-materials 25 |

## Formal names to subjects

The formula files name operators by geometry so they stay reusable. Typical subjects:

| Formal name | Typical subjects |
|---|---|
| bilobed (organic) carrier | head + cranium, torso + pelvis, gourd, snowman, peanut |
| paired concavity carve | eye sockets, nostrils, dimples |
| parametric arc aperture curve | eyelids, mouths, smiles, slits |
| soft parametric groove | lip line, crease, seam, wrinkle |
| anisotropic strand field | hair, fur, grass blades, fibers |
| ellipsoidal shell clipped by half-space | eyelid, helmet, beetle shell, hood |
| radial row-cell space | brick tower, beehive, pinecone, shingled roof |
| interstitial shell | mortar, grout, membrane between cells |
| accumulation mask | snow, dust, moss on top surfaces |
| coverage field | clouds, foliage canopy, fog banks |
| sparse stochastic spot field | freckles, stars, sparkles, pores |
| stratified material channels | rock / grass / snow layering |
