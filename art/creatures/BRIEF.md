# Creatures for a realistic 3D terrarium

You are the 3D artist for a living terrarium: a realistic glass tank with a mossy
bank, a small tree and a clear pool (see the attached picture, `world.jpg`).
Make its animals in Blender with Python scripts.

## How to work

- Build in the user's open Blender window, through the `blender` tools, so that they can watch.
  Work in small steps, so that the animal visibly grows: rough body, limbs, details, colour, skeleton, movement.
- Work only in your own scene, called `Creatures`. Never change or delete the scene called `Scene`, or anything
  else you did not make. Never open another file, reset, quit, or save over a file there. Save your work to
  `source/` with `bpy.data.libraries.write`, or with `bpy.ops.wm.save_as_mainfile(copy=True)`.
- Keep the 3D view useful to someone watching: your scene showing in the window, material preview shading, and
  the view framed on what you are working on. Play the animation for a while when an animal is finished.
- The window freezes while a script runs, so keep each script short. Do long renders and checks in a hidden
  copy instead, with `D:\blender\blender.exe --background --factory-startup --python your_script.py`.
- Work only inside this folder. Don't download anything or install add-ons; make everything yourself.
- Finish one animal completely (model, textures, skeleton, animation, export, picture) before starting
  the next, in the order below. Finished files are picked up as they appear.
- Look at every picture you render and improve what looks wrong. Judge it as a wildlife photographer
  would: right proportions, believable skin, no gaps, no stretched joints, no toy look.

## Who does what now

ChatGPT makes the bodies, skins and skeletons. Claude makes all the animations, in separate sessions, from the files in
`source/`. So don't animate any more, and leave the folder `animated/` alone. Give each animal a skeleton that can really move:

- `snail`: 6 or more bones along the foot, 3 along the neck and head, 3 in each of the four tentacles, and one for the shell.
- `gecko`: hips, 3 in the back, neck, head, jaw, 7 or more in the tail, and for each leg a shoulder or hip, an elbow or knee, a wrist
  or ankle, and the toes.
- `shrimp`: head, 6 along the abdomen, tail fan, 2 or 3 in each walking leg, one or two for each swimming leg, 3 or more in each antenna.

Deliver them in a neutral pose with smooth weights, each limb bent far enough by you to prove that it doesn't collapse, and no clips.

## The animals, in order

| File | Animal | Length | Looping animations |
|---|---|---|---|
| `fish` | Small slender schooling fish, like an ember or neon tetra, with clear fins | 0.35 | `swim`, `idle` |
| `frog` | Small green tree frog, sitting | 0.40 | `idle` (breathing throat, blink), `hop` (see below), `swim` (frog kick) |
| `butterfly` | Butterfly with patterned wings, seen from both sides | 0.40 wingspan | `fly`, `rest` (wings slowly opening and closing) |
| `snail` | Pond or garden snail with a spiral shell | 0.30 | `crawl`, `idle` |
| `gecko` | Small gecko or day lizard | 0.75 with tail | `idle`, `walk` (in place) |
| `shrimp` | Small freshwater shrimp, partly see-through | 0.28 | `swim`, `idle` (feeding legs moving) |

Lengths are in scene units: 1 unit is 10 cm, and the tank is 6.4 units wide.

`hop` stays in place, because the engine moves the frog along its arc. In the first quarter it crouches and pushes off. It is in
the air from exactly 25% to 75% of the clip: the hind legs fully stretched out behind it at take-off, then drawn in, and
the front legs reaching forward to land. In the last quarter it lands, absorbs the weight and sits again.

## The standard

The person this is for looked at the first versions and said: "These animals do not look realistic. They look very
flat and they have jagged edges." They are right. Nothing goes in until it could pass for a photograph of a real animal
at the size it has in the picture, and still looks good filling half of a 2560 x 1440 screen.

- **Reference first.** Use your image generation to make photographic references of the species: side, top, front and
  a close-up of the skin, in flat even light on a plain background. Keep them in `reference/`. Measure proportions from them.
- **One smooth body.** Not parts pushed into each other: join them (skin or metaball base, voxel remesh, then sculpted
  smoothing), so that legs, eyelids, lips and toes grow out of the body with soft folds. Subdivide until no straight edge shows
  in the outline, even close up. Up to 60,000 triangles for the body is fine.
- **Real skin.** Build the colour texture from the photographic references, projected from the matching side and blended
  across the seams, not from flat colours and noise. 2048 x 2048. Take out light and shadow that are already in the photo.
- **Depth.** Bake a normal map from a much finer version with scales, warts, folds, veins or shell ridges. Give
  roughness real variation: wet and glossy here, dull there. Darken creases a little.
- **Living eyes.** A clear, glossy, curved surface over a coloured iris with depth, seated under eyelids.
- **Light through thin parts.** Fins, wing membranes, toe webs and shrimp shells let light through at the edges.

- **Made to move.** Model every animal in an open, neutral pose with its limbs clear of the body and of each other, then
  let the skeleton fold it into its resting pose. Nothing that has to open may be fused shut: there is a real gap between
  thigh, shin, foot and belly. Test the most extreme pose of every animation from behind, above, the side and the front.
- **Mouths open.** The animals hunt, bite and swallow, so every animal with a mouth gets a real one. The upper and the
  lower jaw are separate surfaces from lip to lip, all the way back to the jaw joint below and behind the eye. Inside there is a
  cavity: palate, floor, throat, wet pink skin, and gums or tiny teeth where the species has them. The tongue is its own piece on the
  floor of the mouth. Bones: `Jaw`, with its pivot at the jaw joint, and `Tongue1` to `Tongue5` from root to tip, long enough
  to shoot out to about the length of the head for frogs and geckos. At rest the lips just meet in one fine line, without a gap
  or a hole through the cheek, and nothing of the tongue shows. No face of the lower lip may share a point with the upper lip
  except at the corners of the mouth. Never make a mouth by carving or moving points of a closed, voxel-remeshed head: remesh the head with
  the jaw already open about 35 degrees, or build the two lips and the cavity as clean loops, and close it with the `Jaw` bone.
  Test it with the jaw at 0, 20 and 45 degrees and the tongue in and out, from the side, the front and below.
- **Every side counts.** People turn the camera. No seams, patches of the wrong colour or stretched skin from any direction.
- **Dry skin.** Export the skin as it looks dry. The engine makes it wet and glossy in water and dries it again on land.

After each stage render it next to the reference from the same angle, from close up as well, and list what still gives it
away. Fix that and look again. Expect several rounds for each animal. Do not go on to the next one before it is right.

## What each exported file must be

- `export/<file>.glb`: binary glTF, everything inside the one file, no Draco or other compression.
- Realistic surface: a colour texture plus roughness and normal detail, at most 2048 x 2048, JPEG except where alpha is needed.
  Bake procedural materials, because they don't survive the export. Use only the standard glTF material;
  thin fins and wings may use alpha.
- At most about 70,000 triangles, smooth shading, no loose or inside-out parts.
- One skeleton with smooth weights, and each animation above as its own named clip that loops without a jump.
- Faces -Y in Blender, so +Z after the glTF export with "+Y up". All transforms applied.
- Origin: at the body's middle for `fish`, `shrimp` and `butterfly`; on the ground between the feet for the rest.
- No cameras, lights or floor in the file.

Also save `source/<file>.blend`, and `pictures/<file>.png`: 1280 x 720, three-quarter view, soft studio light,
rendered from the re-imported GLB so that it shows what was really exported.

After each animal, check the GLB by importing it into an empty scene, and update `creatures.json`: a list of
`{"file", "name", "length", "triangles", "clips": [{"name", "seconds"}]}` holding measured values.

At the end, say plainly which animals are finished and what is still weak about each.
