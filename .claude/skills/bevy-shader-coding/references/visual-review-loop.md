# Visual Review Loop

Use this guide when a shader, material, or effect should be judged against a target: a reference
image the user supplied, a generated target frame, or the written visual contract. It turns
"keep tweaking until it looks right" into a loop with fixed captures, a scored critique from a
fresh context, and explicit rules for when to stop, change approach, or ask the user.

For the development order (visual contract, first pass, layering, debug views, refinement), see
[shader-workflow.md](shader-workflow.md). For inspecting broken terms with `debug_mode`, see
[composition-and-debugging.md](composition-and-debugging.md). For comparing gameplay variants under
fixed conditions, see [Deterministic A/B Verification](gameplay-readability.md#deterministic-ab-verification).

## Contents

- [1. Set the Target](#1-set-the-target)
- [2. Fix Before You Capture](#2-fix-before-you-capture)
- [3. Deterministic Capture in Bevy 0.20.1](#3-deterministic-capture-in-bevy-0201)
- [4. The Loop](#4-the-loop)
- [5. Scored Visual Critique](#5-scored-visual-critique)
- [6. Exit and Stall Rules](#6-exit-and-stall-rules)
- [7. Report](#7-report)

## 1. Set the Target

- If the user supplied a reference image, use it as the target.
- If a target frame is generated, ask for a real in-engine frame of the intended result, not
  concept art, a painting, or a cinematic illustration. The render will be compared against it
  closely, so it must be something the engine could actually produce.
- If a project already renders something, start from a capture of the current state and refine it,
  rather than drifting toward an unrelated look.
- If no image exists, write the visual contract from [shader-workflow.md](shader-workflow.md#1-visual-contract)
  and judge against that. Say in the report that no image target was used.

Keep the target fixed for the whole loop. If the user changes the target, start a new loop and say so.

## 2. Fix Before You Capture

Do not judge a frame that is broken for non-visual reasons. Before the first capture of a round:

1. **Shader compile errors:** run `python3 scripts/wgsl_tools.py check` (with `--require-naga` when
   `naga` is installed) and `cargo check` in the host crate. Fix WESL import errors, type errors,
   and bind group mismatches.
2. **Pipeline and runtime validation errors:** run the app and read the log for wgpu validation
   errors, missing pipelines, wrong texture formats, and failed asset loads. A magenta or black
   fallback is a bug, not a look.
3. **Orientation bugs:** confirm coordinate, UV, and axis orientation against the `bevy-shaders`
   ground rules (top-left UVs with +Y down, 3D world +Y up, reverse-Z). Use `debug_mode` views or
   axis colours to check. A flipped image will be scored as a composition failure and waste rounds.

Only fix correctness here. Do not tune the look before the capture.

## 3. Deterministic Capture in Bevy 0.20.1

Use the same fixed-condition setup as
[gameplay-readability.md](gameplay-readability.md#deterministic-ab-verification): same camera, pose,
time, seed, exposure, resolution, and quality settings every round. Drive time from a fixed uniform
or paused clock when you need frame-identical captures.

Bevy 0.20.1 captures screenshots with the `Screenshot` component and the `save_to_disk` observer
from `bevy::render::view::screenshot`:

```rust
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use std::path::Path;

/// Saves the primary window to `captures/<name>.png` and also to `captures/latest.png`.
/// Create the `captures/` directory before the first capture.
fn capture_round(commands: &mut Commands, name: &str) {
    let dir = Path::new("captures");
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(dir.join(format!("{name}.png"))));
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(dir.join("latest.png")));
}
```

- `Screenshot::primary_window()` captures the presented window, after tonemapping and sRGB
  encoding, which is what the player sees. `Screenshot::image(handle)` captures a render-target
  image instead, for offscreen or fixed-resolution captures.
- A window or LDR target saves as 8-bit sRGB PNG. A floating-point HDR target saved to `.png`
  clips values above `1.0`; use `.exr` (needs the `exr` cargo feature) or `.hdr` to keep them
  when inspecting pre-tonemap values.
- Screenshots are asynchronous. Wait until the file exists (and the `Capturing` marker is gone)
  before reading it.
- Name captures by round and time, for example `round-03-20261220-095200.png`, and keep every
  round. Never overwrite earlier rounds; they are the regression record.
- Exclude debug overlays, gizmos, and editor UI unless they are part of the target.

## 4. The Loop

1. Make a pass at the target.
2. Fix before capture (section 2), then take a deterministic capture (section 3).
3. Get a scored critique (section 5) from a fresh context.
4. Address the critique's gaps, fix before capture, and capture again.
5. Apply the exit and stall rules (section 6). If the loop continues, go to step 3.

Record each round's capture name, score, and the gaps named, so the next critique can compare.

## 5. Scored Visual Critique

The critique should come from a separate judge with a fresh context whenever the agent setup
supports subagents, so it is not grading its own work. If no fresh context is available, do the
critique as a distinct review pass and say so in the report.

Give the judge:

- the latest capture,
- the target image, or the written visual contract if there is no image,
- the previous round's capture and verdict, if any.

### Rubric

| Category | Points | Check |
|---|---|---|
| **Composition** | 0–3 | Camera, framing, and layout; position and scale of major elements; silhouette and focal area compared with the target. |
| **Lighting** | 0–3 | Palette, exposure, shadow direction and softness, contrast, atmosphere, reflections, glows. Not too dark or too light compared with the target. |
| **Materials** | 0–3 | Each surface reads as intended: texture, roughness, metalness, translucency, wetness. Nothing unintentionally blocky, plasticky, flat, or noisy. |
| **Details** | 0–1 | Fine detail, edge quality, small features, and polish that separate a close match from a finished one. |

Scores may be fractional. The total is out of 10.

### Shader Defect Checklist

Check these separately. Each one found caps the total at **6/10** until it is fixed, because it is a
correctness or pipeline defect rather than an art choice:

- **Coordinate orientation or UV flips:** mirrored or upside-down content, swapped axes, Y-up math
  used with Bevy's Y-down UVs.
- **Double tonemapping or wrong colour space:** washed-out, flat, or oversaturated output from
  tonemapping or gamma-encoding in the shader as well as the camera; sRGB colours used as linear.
- **Banding:** visible steps in gradients, skies, fog, or soft shadows.
- **Aliasing or specular shimmer:** jagged edges, crawling highlights, sparkling noise in motion.
- **NaN, Inf, or black pixels:** black or garbage specks, holes, or flickering pixels from
  unguarded `sqrt`, `pow`, `normalize`, or division.
- **Clipped HDR highlights:** large flat white areas where emissive or specular detail is lost.

### Feedback Rules

- Be precise and do not soften findings. If the structure, lighting, or camera is fundamentally
  wrong, say so.
- Every gap must be actionable: **what** is wrong, **where** in the frame, and **which** parameter,
  math, uniform, or pass to inspect. "The rock looks fake" is not actionable; "the rock's left face
  (upper-left third) has no contact shadow and the same roughness highlight as the ground; check
  the AO term and roughness uniform" is.
- Compare with the previous round. Stay consistent with earlier judgements, but do not feel obliged
  to keep or raise the score.
- **Regression rule:** if the latest capture is worse than the previous round, lower the score
  explicitly and name the regression and the round that introduced it.

### Verdict Format

```text
Round: 3
Capture: captures/round-03-<timestamp>.png
Composition: 2.0/3 - ...
Lighting: 1.5/3 - ...
Materials: 2.0/3 - ...
Details: 0.5/1 - ...
Shader defects: none | list with location
Total: 6.0/10
Change since previous round: improved | unchanged | regressed (what)
Gaps (actionable, most important first):
1. ...
```

## 6. Exit and Stall Rules

- **Done:** score is at least **8/10** and frame time meets the target FPS with no shader defects.
  Show the latest capture and ask whether the user wants more iterations.
- **Looks right but too slow:** score is at least 8/10 but FPS is below target. Apply lossless
  optimisations first (see [frame-budgets.md](frame-budgets.md)), then optimisations with minimal
  visual impact. Re-judge afterwards to confirm the visuals did not regress.
- **Stall approaching:** the best score has not improved by at least **1 point across 2 rounds**, or
  the judge has named the **same gap twice in a row**. Stop tweaking parameters. Step back and
  rethink the approach: geometry or SDF structure, lighting setup, camera placement, or pass
  architecture. Aim for a substantial change, not another small adjustment.
- **Stalled:** the rethink was tried and the score stayed the same or got worse. Do not spend more
  rounds on further dramatic changes. Stop and ask the user, showing the latest captures, the
  target, the scores per round, and the options you see.
- **Otherwise:** continue the loop.

## 7. Report

- Target used (image or written contract) and capture settings.
- Rounds completed, with capture names and scores.
- Final score by category, remaining gaps, and any shader defects.
- Which exit rule ended the loop.
- Compile and validation results (`wgsl_tools.py check`, `naga`, `cargo check`).
