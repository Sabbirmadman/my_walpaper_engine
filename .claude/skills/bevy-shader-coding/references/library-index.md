# Bevy WESL/WGSL Library Index

Auto-generated from `skills/bevy-shader-coding/wesl/*.wesl` via `python3 scripts/wgsl_tools.py index`.
Contains **136 documented functions across 15 modules**.


Import any function in a Bevy 0.20 WESL shader (with the library copied to `assets/shaders/bevy_shader_coding/`) with:

```wesl
import super::bevy_shader_coding::<module>::{fn_a, fn_b};
```

Or bundle dependencies into a single standalone plain WGSL file with `python3 scripts/wgsl_tools.py bundle <shader.wesl> -o out.wgsl`.

## `bevy_shader_coding::common`

common: mathematical constants, Euclidean modulo, 2D rotation, remapping, and shaping functions. Target: WESL/WGSL (Bevy 0.20+ / wgpu / naga).

| Function | Exactness | Uses / Summary |
|---|---|---|
| `fn dot2_v2(v: vec2<f32>) -> f32` |  | Squared length of a 2D vector. *Use: cheap distance comparisons, SDF internals* |
| `fn dot2_v3(v: vec3<f32>) -> f32` |  | Squared length of a 3D vector. *Use: cheap distance comparisons, SDF internals* |
| `fn mod_f32(x: f32, y: f32) -> f32` |  | Euclidean modulo for f32 (floor-based modulo, unlike WGSL % which is a truncated remainder). *Use: repeating patterns, tiling, periodic animation* |
| `fn mod_v2(x: vec2<f32>, y: vec2<f32>) -> vec2<f32>` |  | Euclidean modulo for vec2<f32> (floor-based modulo). *Use: 2D domain repetition, tiling* |
| `fn mod_v3(x: vec3<f32>, y: vec3<f32>) -> vec3<f32>` |  | Euclidean modulo for vec3<f32> (floor-based modulo). *Use: 3D domain repetition, tiling* |
| `fn rot2(a: f32) -> mat2x2<f32>` |  | 2D counter-clockwise rotation matrix. Multiply as rot2(a) * v. Renormalizes (cos, sin) so rotations preserve distances across GPU trig implementations. *Use: spinning parts, posing limbs, rotating fBm octaves, camera roll* |
| `fn remap(x: f32, a: f32, b: f32, c: f32, d: f32) -> f32` |  | Linear remap of x from [a, b] to [c, d] (unclamped). *Use: converting ranges, rescaling noise* |
| `fn linearstep(a: f32, b: f32, x: f32) -> f32` |  | Linear ramp from 0 at a to 1 at b, clamped to [0, 1]. *Use: masks whose falloff should not ease in or out* |
| `fn cubic_pulse(c: f32, w: f32, x_in: f32) -> f32` |  | Smooth cubic bump: 1 at x == c, falling to 0 at |x - c| >= w. *Use: stripes, rings, highlights at one height, pulses in time* |
| `fn exp_impulse(x: f32, k: f32) -> f32` |  | Fast attack, exponential decay. Peaks at 1 when x == 1 / k. *Use: heartbeat motion, impacts, flashes, plucked-string envelopes* |
| `fn gain(x: f32, k: f32) -> f32` |  | Contrast curve on [0, 1] keeping 0, 0.5, and 1 fixed. k > 1 adds contrast, k < 1 flattens. *Use: tightening masks, adjusting animation easing* |
| `fn parabola(x: f32, k: f32) -> f32` |  | Parabolic arch: 0 at x = 0 and x = 1, peak 1 at x = 0.5; k sharpens. *Use: petal width along length, leaf profiles, arches* |
| `fn almost_identity(x: f32, m: f32, n: f32) -> f32` |  | Returns x when x > m; smoothly bottoms out at n when x -> 0. Requires 2n < m. *Use: avoiding hard zero in falloffs, soft floor on thickness* |

## `bevy_shader_coding::hash`

hash: bit-exact integer hashes (PCG) and float wrappers for lattice IDs. Naming: hashNM returns N floats in [0, 1) from M float inputs (expected integer-valued). Never use fract(sin(dot(p, k)) * 43758.5453): sin() varies across GPUs and degrades at large coords. Integer mixers follow Jarzynski & Olano, "Hash Functions for GPU Rendering" (JCGT 2020).

| Function | Exactness | Uses / Summary |
|---|---|---|
| `fn pcg_hash(v: u32) -> u32` |  | PCG-style 1D integer hash. *Use: seeding, per-instance randomness, building higher-dimensional hashes* |
| `fn pcg3d(v_in: vec3<u32>) -> vec3<u32>` |  | PCG 3D integer hash. *Use: 3D lattice noise, 3D Voronoi, volumetric jitter* |
| `fn pcg4d(v_in: vec4<u32>) -> vec4<u32>` |  | PCG 4D integer hash. *Use: 4D noise, animated 3D jitter, per-frame pixel noise* |
| `fn f2u(x: f32) -> u32` |  | Convert a signed integer-valued float to u32 bit pattern safely (avoids negative float -> u32 UB). |
| `fn hash11(p: f32) -> f32` |  | 1D -> 1D float hash in [0, 1). Pass integer-valued input (e.g. cell ID). *Use: 1D randomness, per-ID variation* |
| `fn hash12(p: vec2<f32>) -> f32` |  | 2D -> 1D float hash in [0, 1). Pass integer-valued cell/pixel coordinates. *Use: 2D value noise, per-tile random values, dithering* |
| `fn hash13(p: vec3<f32>) -> f32` |  | 3D -> 1D float hash in [0, 1). Pass integer-valued coordinates. *Use: 3D value noise, per-frame screen jitter* |
| `fn hash22(p: vec2<f32>) -> vec2<f32>` |  | 2D -> 2D float hash in [0, 1)^2. Pass integer-valued coordinates. *Use: 2D Voronoi feature points, 2D jitter, TPDF dither* |
| `fn hash23(p: vec3<f32>) -> vec2<f32>` |  | 3D -> 2D float hash in [0, 1)^2. *Use: animated 2D jitter, temporal sampling* |
| `fn hash32(p: vec2<f32>) -> vec3<f32>` |  | 2D -> 3D float hash in [0, 1)^3. *Use: per-tile random color, 3D offset per 2D cell* |
| `fn hash33(p: vec3<f32>) -> vec3<f32>` |  | 3D -> 3D float hash in [0, 1)^3. *Use: 3D Voronoi feature points, 3D gradient noise* |
| `fn hash44(p: vec4<f32>) -> vec4<f32>` |  | 4D -> 4D float hash in [0, 1)^4. *Use: 4D procedural variation, stochastic sampling* |

## `bevy_shader_coding::noise`

noise: value, gradient (Perlin-style), simplex, Voronoi, fBm, ridged, billow, domain warp, and curl flow. Built on bit-exact PCG integer hashes from bevy_shader_coding::hash.

| Function | Exactness | Uses / Summary |
|---|---|---|
| `fn quintic_fade2(f: vec2<f32>) -> vec2<f32>` |  | C2-continuous quintic fade 6t^5 - 15t^4 + 10t^3 for 2D. |
| `fn quintic_fade3(f: vec3<f32>) -> vec3<f32>` |  | C2-continuous quintic fade for 3D. |
| `fn quintic_fade_deriv2(f: vec2<f32>) -> vec2<f32>` |  | Derivative of quintic_fade2: 30 t^2 (t - 1)^2. |
| `fn value_noise2d_deriv(p: vec2<f32>) -> vec3<f32>` |  | 2D value noise with analytic derivatives. Returns vec3(value in [0,1], d/dx, d/dy). *Use: terrain base layers, cheap clouds, analytic normals without finite differences* |
| `fn value_noise2d(p: vec2<f32>) -> f32` |  | 2D value noise in [0, 1]. *Use: soft blotches, low-frequency color variation* |
| `fn value_noise3d(p: vec3<f32>) -> f32` |  | 3D value noise in [0, 1]. *Use: volumetric density, animated 2D noise (use z = time)* |
| `fn gradient_noise2d_deriv(p: vec2<f32>) -> vec3<f32>` |  | 2D gradient (Perlin-style) noise with analytic derivatives. Returns vec3(val in ~[-0.7,0.7], dx, dy). Less grid-aligned blockiness than value noise; prefer for fBm and terrain. *Use: fBm, terrain with analytic normals, curl flow, marble and wood distortions* |
| `fn gradient_noise2d(p: vec2<f32>) -> f32` |  | 2D gradient noise in ~[-0.7, 0.7]. *Use: fBm, procedural textures, organic masks* |
| `fn gradient_noise3d(p: vec3<f32>) -> f32` |  | 3D gradient noise in ~[-0.7, 0.7]. *Use: 3D fBm, clouds, rock displacement, solid wood/marble* |
| `fn fbm2d(p_in: vec2<f32>, octaves: i32, lacunarity: f32, gain_factor: f32) -> f32` |  | 2D fBm (fractional Brownian motion) over rotated gradient noise octaves. *Use: terrain heightfields, clouds, surface roughness, weathering* |
| `fn fbm3d(p_in: vec3<f32>, octaves: i32, lacunarity: f32, gain_factor: f32) -> f32` |  | 3D fBm over gradient noise octaves. *Use: 3D volumetric clouds, rock erosion, marble veins* |
| `fn ridged_fbm2d(p_in: vec2<f32>, octaves: i32, lacunarity: f32, gain_factor: f32) -> f32` |  | Ridged multifractal 2D noise in [0, 1] for sharp mountain crests, lightning, and cracks. *Use: alpine ridges, lightning bolts, dry mud cracks, veined rock* |
| `fn billow_fbm2d(p_in: vec2<f32>, octaves: i32, lacunarity: f32, gain_factor: f32) -> f32` |  | Billow 2D noise in [0, 1] for puffy clouds, moss, and soft pillows. *Use: cumulus clouds, moss clumps, soft foliage mounds* |
| `fn domain_warp2d(p: vec2<f32>, strength: f32) -> f32` |  | Domain-warped 2D fBm (Inigo Quilez two-stage warp). *Use: marble, smoke swirls, painterly clouds, flowing lava, organic erosion* |
| `fn curl_noise2d(p: vec2<f32>) -> vec2<f32>` |  | Divergence-free 2D curl velocity field from analytic gradient noise derivatives. *Use: fluid-like advection, smoke wisps, magical particles, flowing water streaks* |
| `fn voronoi2d(p: vec2<f32>, jitter: f32) -> vec3<f32>` |  | 2D Voronoi / Worley cellular noise. Returns vec3(f1_dist, f2_minus_f1_edge_dist, cell_hash). *Use: caustics, cobblestones, cracked mud, scales, cellular rock, foam* |

## `bevy_shader_coding::pattern`

pattern: box-filtered anti-aliased patterns (checker, grid, stripes), hex grids, bricks, and Truchet tiles. Compute derivative footprints (fwidth) in uniform control flow BEFORE branching.

| Function | Exactness | Uses / Summary |
|---|---|---|
| `fn filtered_checker(p: vec2<f32>, w_in: vec2<f32>) -> f32` |  | Box-filtered anti-aliased checkerboard in [0, 1]. Pass w = fwidth(p) computed in uniform control flow. *Use: floors, chessboards, debug UV visualization, test patterns* |
| `fn filtered_grid(p: vec2<f32>, w_in: vec2<f32>, n: f32) -> f32` |  | Box-filtered grid lines (unit cells, line width = 1 / n of a cell). Returns 1 on lines, 0 inside. *Use: blueprints, graph paper, sci-fi floors, tile grout* |
| `fn filtered_stripes(x: f32, w_in: f32) -> f32` |  | Box-filtered stripes along x with period 1 and duty cycle 0.5. Returns [0, 1]. *Use: awnings, zebra stripes, road markings, contour bands* |
| `fn hex_grid(p: vec2<f32>) -> vec4<f32>` |  | Pointy-top hexagonal grid with unit spacing between centers. Returns vec4(local_offset.x, local_offset.y, hex_id.x, hex_id.y). *Use: honeycomb, scales, hex tiles, strategy game boards* |
| `fn hex_edge_distance(local: vec2<f32>) -> f32` |  | Distance from a hex_grid local coordinate to its hexagon's edge (0.5 at center, 0 on edge). *Use: hex borders, bevels, edge wear on hex tiles* |
| `fn brick_pattern(p: vec2<f32>, aspect: f32, mortar: f32) -> vec3<f32>` |  | Brick wall tiling. Returns vec3(local_uv.x, local_uv.y, mortar_mask in [0,1]). *Use: brickwork, masonry, facades, tiled pavements* |
| `fn truchet_arcs(p: vec2<f32>, hw: f32) -> f32` |  | Truchet quarter-circle arc tiling. Returns signed distance to arcs of half-width hw. *Use: procedural mazes, pipes, Celtic weaves, sci-fi circuit traces* |

## `bevy_shader_coding::sdf2d`

sdf2d: 2D signed distance primitives centered at the origin (negative inside). Suitable for Material2d UI/HUD effects, procedural decals, and 3D extrusion/revolution profiles. Formulas follow Inigo Quilez's 2D distance catalog.

| Function | Exactness | Uses / Summary |
|---|---|---|
| `fn sd_circle(p: vec2<f32>, r: f32) -> f32` | @exact | Circle of radius r. *Use: dots, suns, bubbles, UI badges, rings* |
| `fn sd_box2d(p: vec2<f32>, b: vec2<f32>) -> f32` | @exact | Axis-aligned rectangle with half-extents b. *Use: panels, bars, windows, buttons* |
| `fn sd_rounded_box2d(p: vec2<f32>, b: vec2<f32>, r_in: vec4<f32>) -> f32` | @exact | Rounded rectangle with half-extents b and per-corner radii r = (TR, BR, TL, BL). *Use: UI cards, buttons, tags, rounded panels* |
| `fn sd_segment2d(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32` | @exact | Unsigned distance to line segment a-b. Subtract half-width to form a capsule stroke. *Use: lines, strokes, stems, clock hands, laser beams* |
| `fn sd_arc(p_in: vec2<f32>, sc: vec2<f32>, ra: f32, rb: f32) -> f32` | @exact | Circular arc symmetric about +Y. sc = vec2(sin(a), cos(a)) of half-aperture, ra = radius, rb = thickness. *Use: gauges, radial progress bars, reticles, arcs* |
| `fn sd_equilateral_triangle(p_in: vec2<f32>, r: f32) -> f32` | @exact | Equilateral triangle of radius r pointing up (+Y). *Use: play icons, warning signs, arrows, mountain silhouettes* |
| `fn sd_hexagon(p_in: vec2<f32>, r: f32) -> f32` | @exact | Regular 2D hexagon with apothem (center-to-edge distance) r. *Use: hex icons, bolts, honeycomb cells, shields* |
| `fn sd_star5(p_in: vec2<f32>, r: f32, rf: f32) -> f32` | @exact | Regular 5-pointed star. r = outer radius, rf = inner-to-outer ratio (e.g. 0.45). *Use: ratings, badges, sparkles, emblems* |
| `fn sd_moon(p_in: vec2<f32>, d: f32, ra: f32, rb: f32) -> f32` | @exact | Crescent moon: circle ra minus circle rb shifted by +d along X. *Use: moons, sickles, stylized arcs* |
| `fn sd_vesica(p_in: vec2<f32>, r: f32, d: f32) -> f32` | @exact | Vesica (lens / almond / leaf cross-section) of radius r and half-offset d. *Use: leaves, eyes, petals, gothic arches* |
| `fn sd_heart(p_in: vec2<f32>) -> f32` | @exact | Heart shape pointing down at origin, roughly [-1, 1]. *Use: health pickups, icons, emblems* |

## `bevy_shader_coding::sdf3d`

sdf3d: 3D signed distance primitives centered at the origin (negative inside). Tags: @exact true Euclidean distance, @bound never overestimates, @approx exact zero-set. Formulas follow Inigo Quilez's 3D distance catalog.

| Function | Exactness | Uses / Summary |
|---|---|---|
| `fn sd_sphere(p: vec3<f32>, r: f32) -> f32` | @exact | Sphere of radius r. *Use: planets, bubbles, balls, joints, bounding volumes* |
| `fn sd_box(p: vec3<f32>, b: vec3<f32>) -> f32` | @exact | Axis-aligned box with half-extents b. *Use: buildings, walls, crates, blocks, rooms* |
| `fn sd_round_box(p: vec3<f32>, b: vec3<f32>, r: f32) -> f32` | @exact | Rounded box with half-extents b and corner radius r. *Use: furniture, beveled stone, mechanical casings, dice* |
| `fn sd_box_frame(p_in: vec3<f32>, b: vec3<f32>, e: f32) -> f32` | @exact | Hollow box wireframe with outer half-extents b and strut thickness e. *Use: scaffolding, cages, window frames, architectural trim* |
| `fn sd_torus(p: vec3<f32>, t: vec2<f32>) -> f32` | @exact | Torus lying in the XZ plane. t = vec2(major_radius, minor_radius). *Use: rings, wheels, halos, donuts, arches* |
| `fn sd_capsule(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, r: f32) -> f32` | @exact | Capsule between endpoints a and b with radius r. *Use: limbs, branches, pipes, cables, laser beams* |
| `fn sd_vertical_capsule(p_in: vec3<f32>, h: f32, r: f32) -> f32` | @exact | Vertical capsule from (0, 0, 0) to (0, h, 0) with radius r. *Use: characters, pillars, tree trunks, posts* |
| `fn sd_cylinder(p: vec3<f32>, h: f32, r: f32) -> f32` | @exact | Vertical capped cylinder of half-height h and radius r. *Use: columns, barrels, wheels, cans, towers* |
| `fn sd_rounded_cylinder(p: vec3<f32>, ra: f32, rb: f32, h: f32) -> f32` | @exact | Rounded vertical cylinder of radius ra, bevel radius rb, and half-height h. *Use: coins, buttons, smooth columns, caps* |
| `fn sd_plane(p: vec3<f32>, n: vec3<f32>, h: f32) -> f32` | @exact | Infinite plane with unit normal n and offset h (dot(p, n) + h). *Use: ground planes, water surfaces, clipping planes* |
| `fn sd_capped_cone(p: vec3<f32>, h: f32, r1: f32, r2: f32) -> f32` | @exact | Capped cone centered vertically: half-height h, bottom radius r1, top radius r2. *Use: roofs, tree canopies, chimneys, cups, nozzles* |
| `fn sd_hex_prism(p_in: vec3<f32>, h: vec2<f32>) -> f32` | @exact | Hexagonal prism along Z. h = vec2(apothem, half_length). *Use: basalt columns, bolts, crystals, sci-fi corridors* |
| `fn sd_octahedron(p_in: vec3<f32>, s: f32) -> f32` | @exact | Regular octahedron of size s. *Use: crystals, gems, low-poly rocks, diamonds* |
| `fn sd_ellipsoid(p: vec3<f32>, r: vec3<f32>) -> f32` | @bound | Ellipsoid with semi-axes r. *Use: pebbles, heads, eggs, organic bodies, foliage blobs* |
| `fn sd_link(p: vec3<f32>, le: f32, r1: f32, r2: f32) -> f32` | @exact | Chain link along Y: le = half straight length, r1 = loop radius, r2 = wire radius. *Use: chains, handles, loops, architectural rings* |

## `bevy_shader_coding::operators`

operators: boolean CSG, smooth blends, material-preserving min, rounding, shelling, extrusion, and revolution.

| Function | Exactness | Uses / Summary |
|---|---|---|
| `fn op_union(d1: f32, d2: f32) -> f32` | @exact | Hard union of two SDFs. *Use: combining shapes* |
| `fn op_subtract(d1: f32, d2: f32) -> f32` | @bound | Hard subtraction: removes d1 from d2. *Use: carving windows, hollows, cutouts* |
| `fn op_intersect(d1: f32, d2: f32) -> f32` | @bound | Hard intersection of two SDFs. *Use: beveling, clipping shapes to bounds* |
| `fn op_smooth_union(d1: f32, d2: f32, k: f32) -> f32` | @bound | Quadratic polynomial smooth union (blend radius k > 0). *Use: organic joints, metaballs, terrain blending, melted shapes* |
| `fn op_smooth_subtract(d1: f32, d2: f32, k: f32) -> f32` | @bound | Quadratic polynomial smooth subtraction (removes d1 from d2 with blend k). *Use: smooth craters, recessed sockets, soft carvings* |
| `fn op_smooth_intersect(d1: f32, d2: f32, k: f32) -> f32` | @bound | Quadratic polynomial smooth intersection. *Use: softly chamfered intersections* |
| `fn op_min_mat(a: vec2<f32>, b: vec2<f32>) -> vec2<f32>` |  | Material-preserving hard union for vec2(distance, material_id). *Use: scene map() combining objects with different materials* |
| `fn op_smooth_union_mat(a: vec2<f32>, b: vec2<f32>, k: f32) -> vec3<f32>` |  | Material-preserving smooth union returning vec3(distance, dominant_mat_id, blend_factor). *Use: blending materials across organic joins* |
| `fn op_round(d: f32, r: f32) -> f32` | @exact | Round any SDF outward by radius r. *Use: beveling sharp corners, thickening silhouettes* |
| `fn op_onion(d: f32, t: f32) -> f32` | @exact | Hollow shell (onion) of half-thickness t around an SDF's surface. *Use: bowls, pipes, hollow shells, rings* |
| `fn op_elongate(p: vec3<f32>, h: vec3<f32>) -> vec3<f32>` | @exact | Elongate space around the origin by half-extents h before evaluating an SDF. *Use: stretching rounded shapes without distorting corner radii* |
| `fn op_extrude(d2d: f32, z: f32, h: f32) -> f32` | @exact | Extrude a 2D SDF d2d along the Z axis by half-depth h. *Use: 3D logos, architectural moldings, extruded silhouettes* |
| `fn op_revolve(p: vec3<f32>, offset: f32) -> vec2<f32>` | @exact | Map 3D point p to 2D (radius - offset, y) for revolving a 2D SDF around the Y axis. *Use: vases, chalices, pillars, pottery, bells* |

## `bevy_shader_coding::domain`

domain: coordinate folds, infinite & limited repetition, polar repetition, twist, and bend. Note: twist and bend are non-isometric; divide the resulting distance or lower raymarch step_scale.

| Function | Exactness | Uses / Summary |
|---|---|---|
| `fn op_rep(p: vec3<f32>, s: vec3<f32>) -> vec3<f32>` |  | Infinite 3D domain repetition with cell period s. Returns local coordinate in [-s/2, s/2]. *Use: endless grids, columns, procedural cities (check neighbors if cells differ!)* |
| `fn op_rep_lim(p: vec3<f32>, s: f32, lim: vec3<f32>) -> vec3<f32>` |  | Finite 3D domain repetition clamped to [-lim, lim] cell indices. *Use: finite colonnades, window rows, railing pickets* |
| `fn op_rep_polar(p: vec2<f32>, n: f32) -> vec3<f32>` |  | Polar (radial) repetition around the origin in 2D with n sectors. Returns vec3(local_p.x, local_p.y, sector_id). *Use: gears, petals, spokes, rosettes, column fluting* |
| `fn op_mirror_x(p: vec3<f32>) -> vec3<f32>` |  | Mirror symmetry across the X = 0 plane. *Use: bilaterally symmetric creatures, vehicles, architecture* |
| `fn op_twist_y(p: vec3<f32>, k: f32) -> vec3<f32>` | @approx | Twist space around the Y axis by k radians per unit height. *Use: ropes, drills, twisted columns, organic tendrils* |
| `fn op_cheap_bend(p: vec3<f32>, k: f32) -> vec3<f32>` | @approx | Cheap bend in the XY plane with curvature k. *Use: arches, curved blades, bent stems, bridges* |

## `bevy_shader_coding::raymarch`

raymarch: analytic ray intersections (sphere, plane, AABB), sphere tracing, tetrahedral normals, soft shadows, and ambient occlusion. Note: functions calling scene_map(p: vec3<f32>) -> vec2<f32> expect the host shader to define fn scene_map(p: vec3<f32>) -> vec2<f32> returning vec2(signed_distance, material_id).

| Function | Exactness | Uses / Summary |
|---|---|---|
| `fn ray_sphere(ro: vec3<f32>, rd: vec3<f32>, center: vec3<f32>, radius: f32) -> vec2<f32>` |  | Analytic ray-sphere intersection. Returns vec2(t_near, t_far); t_far < 0.0 on miss. *Use: bounding spheres, planetary atmospheres, cheap sky domes* |
| `fn ray_plane(ro: vec3<f32>, rd: vec3<f32>, n: vec3<f32>, d: f32) -> f32` |  | Analytic ray-plane intersection against dot(p, n) + d = 0. Returns -1.0 on miss/parallel. *Use: ground planes, water planes, shadow catchers* |
| `fn ray_box(ro: vec3<f32>, rd: vec3<f32>, b: vec3<f32>) -> vec2<f32>` |  | Analytic ray-AABB intersection for box centered at origin with half-extents b. Returns vec2(t_near, t_far); miss when t_near > t_far or t_far < 0.0. *Use: bounding volumes for raymarched objects, voxel slabs, volumetric boxes* |
| `fn march_epsilon(t: f32, base_eps: f32) -> f32` |  | Distance-adaptive hit threshold: grows linearly with ray distance t to avoid wasted steps far away. *Use: sphere tracing termination* |
| `fn raymarch(ro: vec3<f32>, rd: vec3<f32>, t_min: f32, t_max: f32, max_steps: i32, step_scale: f32) -> RayHit` |  | Sphere-trace scene_map(p) from ro along unit rd within [t_min, t_max]. step_scale < 1.0 (e.g. 0.7) stabilizes non-isometric deformations (twist, bend, displacement). *Use: primary rays, reflections, procedural 3D scenes* |
| `fn calc_normal(p: vec3<f32>, eps: f32) -> vec3<f32>` |  | 4-tap tetrahedral finite-difference normal of scene_map(p). *Use: SDF shading normals (cheaper than 6-tap central differences)* |
| `fn soft_shadow(ro: vec3<f32>, ld: vec3<f32>, t_min: f32, t_max: f32, k: f32) -> f32` |  | Improved soft shadow along unit light direction ld (Inigo Quilez triangulation method). k controls penumbra sharpness (higher = sharper, e.g. 8.0..32.0). Returns [0, 1]. *Use: sun shadows, key light shadows in SDF scenes* |
| `fn calc_ao(p: vec3<f32>, n: vec3<f32>) -> f32` |  | 5-tap SDF ambient occlusion along normal n. Returns [0, 1]. *Use: crevice darkening, contact grounding* |

## `bevy_shader_coding::camera`

camera: Bevy-friendly UV conversion, look-at camera basis, and primary ray generation. Note: Bevy mesh/fullscreen UVs have (0, 0) at top-left and +Y downward, while 3D world space is right-handed +Y up.

| Function | Exactness | Uses / Summary |
|---|---|---|
| `fn uv_bevy_y_up(uv: vec2<f32>, resolution: vec2<f32>) -> vec2<f32>` |  | Convert Bevy top-left UV in [0, 1]^2 (Y-down) to aspect-corrected centered UV with +Y up. One vertical half-height = 1.0. *Use: fullscreen raymarching, 2D SDF shaders in Bevy* |
| `fn frag_coord_to_uv(frag_xy: vec2<f32>, resolution: vec2<f32>) -> vec2<f32>` |  | Convert pixel coordinates (e.g. fragment position.xy, Y-down in wgpu) to centered +Y-up UV. *Use: fullscreen fragment shaders using @builtin(position)* |
| `fn make_camera(eye: vec3<f32>, look_at: vec3<f32>, roll: f32) -> CameraBasis` |  | Build an orthonormal right-handed look-at basis (right, up, forward) with optional roll in radians. *Use: procedural cameras, raymarching rigs* |
| `fn camera_ray(cam: CameraBasis, uv: vec2<f32>, focal: f32) -> vec3<f32>` |  | Primary pinhole ray direction for centered +Y-up UV and focal length (e.g. 1.8 for ~58 deg vFOV). *Use: fullscreen raymarching, procedural skies* |
| `fn fov_to_focal(vfov_radians: f32) -> f32` |  | Convert vertical field of view in radians to pinhole focal length for UV in [-1, 1]. *Use: matching Bevy PerspectiveProjection fov in procedural raymarchers* |

## `bevy_shader_coding::lighting`

lighting: physically based GGX BRDF, Schlick Fresnel, wrap diffuse, hemisphere ambient, subsurface translucency, and rim lighting in linear HDR space.

| Function | Exactness | Uses / Summary |
|---|---|---|
| `fn fresnel_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32>` |  | Schlick Fresnel approximation. f0 = vec3(0.04) for dielectrics, albedo for metals. *Use: PBR specular, water reflections, rim sheen* |
| `fn distribution_ggx(n_dot_h: f32, roughness: f32) -> f32` |  | GGX / Trowbridge-Reitz normal distribution function (NDF). *Use: microfacet specular highlights* |
| `fn visibility_smith_ggx(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32` |  | Height-correlated Smith-GGX visibility term V = G / (4 * n_dot_l * n_dot_v). *Use: PBR specular masking-shadowing* |
| `fn shade_pbr(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, albedo: vec3<f32>, roughness: f32, metallic: f32, light_color: vec3<f32>,) -> vec3<f32>` |  | Direct Cook-Torrance GGX PBR shading for one directional/point light in linear HDR. *Use: custom Bevy materials, raymarched metallic/dielectric surfaces* |
| `fn wrap_diffuse(n: vec3<f32>, l: vec3<f32>, wrap: f32) -> f32` |  | Wrap diffuse for soft shading on foliage, skin, snow, and stylized characters (wrap in [0, 1]). *Use: stylized shading, foliage, cloth, soft organic surfaces* |
| `fn hemisphere_light(n: vec3<f32>, sky_col: vec3<f32>, ground_col: vec3<f32>) -> vec3<f32>` |  | Two-tone hemisphere ambient light blending ground bounce and sky zenith by normal.y. *Use: outdoor ambient fill in raymarchers and custom materials* |
| `fn translucency(v: vec3<f32>, l: vec3<f32>, n: vec3<f32>, distortion: f32, power: f32) -> f32` |  | View-dependent backlit translucency approximation for thin leaves, wax, jade, and clouds. *Use: backlit foliage, petals, snow edges, subsurface glow* |
| `fn rim_light(n: vec3<f32>, v: vec3<f32>, power: f32) -> f32` |  | Grazing-angle rim light mask in [0, 1]. *Use: silhouette separation, stylized highlights, atmospheric edge glow* |

## `bevy_shader_coding::color`

color: linear/sRGB conversions, procedural palettes, HSV, AgX/ACES tonemapping, and TPDF dither. Note: Bevy's StandardMaterial and Camera HDR pipeline already operate in linear space and apply AgX/ACES/TonyMcMapface tonemapping + sRGB encoding. Do NOT double-tonemap inside a Bevy Material unless you are writing a standalone un-tonemapped output pass.

| Function | Exactness | Uses / Summary |
|---|---|---|
| `fn srgb_to_linear(c: vec3<f32>) -> vec3<f32>` |  | Approximate sRGB to linear conversion for hand-picked hex/CSS colors. *Use: decoding palette constants before lighting math* |
| `fn linear_to_srgb(c: vec3<f32>) -> vec3<f32>` |  | Approximate linear to sRGB conversion (only needed for standalone passes outside Bevy's sRGB surface). *Use: final output encoding in standalone passes* |
| `fn luminance(c: vec3<f32>) -> f32` |  | Rec.709 relative luminance of a linear RGB color. *Use: exposure, bloom thresholds, desaturation, contrast masks* |
| `fn iq_palette(t: f32, a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, d: vec3<f32>) -> vec3<f32>` |  | Inigo Quilez cosine color palette: a + b * cos(TAU * (c * t + d)). *Use: procedural gradients, iridescent sheen, stylized terrain/sky ramps* |
| `fn hsv_to_rgb(hsv: vec3<f32>) -> vec3<f32>` |  | Convert HSV (h in [0, 1], s in [0, 1], v in [0, 1]) to RGB. *Use: debug ID coloring, procedural color variation* |
| `fn tonemap_aces(x: vec3<f32>) -> vec3<f32>` |  | Approximate ACES filmic tonemapper (Narkowicz 2015 fit). Input: linear HDR; Output: linear [0, 1]. *Use: standalone tonemapping when Bevy camera tonemapping is disabled* |
| `fn tonemap_agx(col_in: vec3<f32>) -> vec3<f32>` |  | Minimal AgX-style sigmoid tonemapper with natural highlight desaturation. *Use: standalone HDR passes requiring smooth bright highlights without hue skew* |
| `fn dither_tpdf(frag_xy: vec2<f32>, frame: u32) -> vec3<f32>` |  | Triangular-PDF dither (+-1 LSB for 8-bit targets) to eliminate banding in skies and dark fog. *Use: final output debanding* |

## `bevy_shader_coding::atmosphere`

atmosphere: Rayleigh/Mie phase functions, procedural sky dome, sun disc, and exponential/height fog.

| Function | Exactness | Uses / Summary |
|---|---|---|
| `fn rayleigh_phase(cos_theta: f32) -> f32` |  | Rayleigh scattering phase function for cos_theta = dot(view_dir, sun_dir). *Use: atmospheric sky scattering, blue haze* |
| `fn mie_phase(cos_theta: f32, g: f32) -> f32` |  | Henyey-Greenstein Mie phase function. g in (-1, 1); ~0.76 for aerosol/sun halo. *Use: sun halo, forward-scattered clouds, god rays, underwater scatter* |
| `fn sky_gradient(rd: vec3<f32>, sun_dir: vec3<f32>, zenith_col: vec3<f32>, horizon_col: vec3<f32>, sun_col: vec3<f32>) -> vec3<f32>` |  | Simple physically inspired outdoor sky gradient with sun glow in linear HDR. *Use: raymarcher backgrounds, custom skyboxes, environment reflections* |
| `fn exp_fog(col: vec3<f32>, dist: f32, density: f32, rd: vec3<f32>, sun_dir: vec3<f32>, fog_col: vec3<f32>, sun_col: vec3<f32>,) -> vec3<f32>` |  | Exponential distance fog with optional sun in-scattering tint. *Use: outdoor depth cues, atmospheric perspective* |
| `fn height_fog(col: vec3<f32>, ro: vec3<f32>, rd: vec3<f32>, dist: f32, density: f32, falloff: f32, fog_col: vec3<f32>,) -> vec3<f32>` |  | Analytic exponential height fog integrated along a ray from ro along rd over distance dist. *Use: valley mist, alpine haze, low-lying swamp fog* |

## `bevy_shader_coding::water`

water: Gerstner wave displacement & normals, Beer-Lambert depth absorption, water Fresnel, and foam masks.

| Function | Exactness | Uses / Summary |
|---|---|---|
| `fn gerstner_wave(xz: vec2<f32>, dir: vec2<f32>, wavelength: f32, steepness: f32, time: f32) -> vec4<f32>` |  | Single Gerstner wave contribution. Returns vec4(dx, dy, dz, steepness_crest_factor). dir must be normalized 2D wave direction; steepness in [0, 1] (keep sum of steepnesses <= 1). *Use: ocean mesh vertex displacement, coastal wave synthesis* |
| `fn beer_lambert(depth: f32, absorption_coeff: vec3<f32>) -> vec3<f32>` |  | Beer-Lambert optical absorption through water of depth d (meters). Typical clear coastal absorption_coeff: vec3(0.42, 0.14, 0.06) (red absorbs fastest, blue deepest). *Use: realistic shallow-to-deep water color transitions, underwater visibility* |
| `fn water_fresnel(n: vec3<f32>, v: vec3<f32>) -> f32` |  | Dielectric water Fresnel reflectance (F0 = 0.02 for IOR 1.333). *Use: blending refracted seabed color with reflected sky color* |
| `fn water_foam_mask(water_depth: f32, crest: f32, noise_val: f32, shore_width: f32) -> f32` |  | Shoreline & wave-crest foam mask in [0, 1]. *Use: coastal foam lines, whitecaps, wake trails* |

## `bevy_shader_coding::debug`

debug: visual diagnostic modes for SDFs, normals, material IDs, raymarch step budgets, and heatmaps.

| Function | Exactness | Uses / Summary |
|---|---|---|
| `fn debug_distance(d: f32) -> vec3<f32>` |  | Visualize a signed distance value: warm outside, cool inside, with crisp iso-contours and white zero line. *Use: inspecting SDF Lipschitz violations, over-stepping, and exactness* |
| `fn debug_normal(n: vec3<f32>) -> vec3<f32>` |  | Map unit world normal in [-1, 1]^3 to [0, 1]^3 RGB. *Use: verifying surface normals, handedness, and tangent-space transforms* |
| `fn debug_id(id: f32) -> vec3<f32>` |  | Distinct color per integer material/cell ID using golden-ratio hue stepping. *Use: verifying material IDs, parcel IDs, Voronoi cells, LOD bands* |
| `fn heatmap(t_in: f32) -> vec3<f32>` |  | Smooth blue -> cyan -> green -> yellow -> red heatmap for t in [0, 1]. *Use: visualizing raymarch step counts, overdraw, frame cost, AO* |
| `fn debug_steps(steps: i32, max_steps: i32) -> vec3<f32>` |  | Visualize raymarch step utilization (steps / max_steps) as a heatmap. *Use: diagnosing expensive silhouette grazing rays and Lipschitz blowups* |
