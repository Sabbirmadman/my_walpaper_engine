# Keeping it light

A terrarium runs all day behind other work, so it has to be much lighter than a
game. What counts is not how many pictures a second it can reach, but how much
of the computer it takes while someone only looks at it.

## After every change

1. Close other tanks and games, because they share the graphics card.
2. Run `cargo build` in `engine/`, then `node tools/speed.mjs` in the project's
   folder. It takes about two minutes and says `TOO MUCH` if a scene goes over
   its limit in `speed-limits.json`.
3. If it does, run it again with `--parts` to see which part of drawing grew.
   `TERRARIUM_WITHOUT=ssao,contact,bloom,smoothing` leaves effects out, which
   says what each one costs.
4. Compare a picture from before with one from after. Lighter must not mean
   uglier.
5. Commit each step on its own, so that a step that turns out badly is easy to
   take back.

Lower a limit when something gets lighter. Raise one only for something that is
worth it, and say what in the commit. The times allowed are for the graphics
card named in the file; on another one, compare before and after instead.

## Rules that keep it light

- **Draw only what changed.** `pace.rs` decides how often a picture is made:
  never more than 24 a second for now, and one a second when nothing moves. Do
  not write to a `Transform` that stays the same, or a still tank never rests.
- **Work out once what stays the same.** `ambient.rs` blurs the sky once per
  scene instead of in every picture.
- **Share work between pictures.** `shade.rs` lets the lamps take turns drawing
  their shadows. Each lamp with shadows draws the whole tank again, so use as
  few as the scene needs.
- **Do nothing for what is not there.** A dry tank has no water to work out.
- **Use no more detail than can be seen.** `library.rs` picks the simplest
  version of a model that looks the same at its distance.
- **Move heavy work to the graphics card,** and keep the processor for the
  animals and the physics.
