# Memory trials, and what was found about the grass

State of 2026-12-24, when the work was stopped. Nothing here is part of the engine.

## Memory fault: done, 374308a on 3d-engine

Cause, fix and numbers are in engine/SPEED.md, "Unfinished pictures".
Not measured: the wallpaper itself (someone was at the computer, and it draws only
while the desktop can be seen). A window waits for the card by itself after about
three pictures; three took 1.4 GB on a busy card in the preview, and two 0.95. If the
wallpaper is too large, try `desired_maximum_frame_latency: Some(1)` for its window.
Not solved: about 200 MB more for the first run under a file name that the driver
doesn't know (1.1 to 1.2 GB once tanks are changed too).

The scripts expect to lie in `work/` of a copy with `engine/terrarium.exe`:

- `leak.mjs SCENE OTHERS SECONDS "line|line;line"`: one engine, with others that keep
  the card busy (`work/hog.exe`, a copy of the engine); how fast its memory grows.
- `long.mjs MINUTES SCENE PRESET...`: each minute's average.
- `lv.mjs SECONDS OTHERS`: the real live view with a pretended builder.
- `mem.mjs`: the app, with every line that it sends to the engine and its time.
- `map.py PID FILE` and `mapdiff.py FILE FILE`: what kinds of blocks a process has.
- `trial-preview.rs`, `trial-spare.rs`: say what the program and the card hold
  (`TERRARIUM_MEM=1`), and choose or alternate the limit (`TERRARIUM_LIMIT=2`, `9`).

## Grass drawn out by large animals: only read, nothing changed

- `bend.wesl`, `bent()`: each animal on foot is one egg as large as its body
  (`make_way` in materials.rs, `build.all`). Points inside are moved to just around
  it, and nothing limits how far, so blades of grass get many times their length.
- `swung()` does limit it, to 0.6 of the distance from the stem.
- A point knows only how far it is from its stem (`UV_1.x`, made by `grown` in
  sway.rs), not where that is. To turn a blade about its root and keep its length,
  the shader needs the root too, so `grown` would have to store it: it has it as
  `stem`.
- `make_way` sends the places of now only. The prepass bends `previous_world_position`
  with them too, so the upscaler smears. Pushes already carry `was`; passers need it.
- Feet: legs.rs keeps `sole`, `last` and `held` for each leg. `planted()` gives only
  those that carry weight. The valley's triceratops, stegosaurus and argentinosaurus
  name no `feet` in the scene; legs.rs then has to find them itself.
- Whoever goes on: feet of large animals as small shapes, the egg only for small ones
  close to the ground, belly and tail only if they are that low, 24 shapes at most.

## Time buttons: not begun

The page has them prepared (a5a5e00). They show once "@life" has "speed" in it.
