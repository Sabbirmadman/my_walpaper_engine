# Gameplay Readability and Feedback Effects

Use this guide when a shader or effect is part of gameplay: gameplay outlines, hit flashes, damage
tints, hazard and telegraph markers, loot glows, bloom and emissive tuning, screen shake, or any VFX
that must stay readable while the player is acting. It is about whether the player can read the
action, not about how polished a single still looks.

For composition of procedural images (silhouettes, value masses, focal contrast) and the
`debug_mode` inspection ritual, see [composition-and-debugging.md](composition-and-debugging.md).
This guide complements it with gameplay roles, Bevy 0.20.1 bloom and exposure settings, feedback
timing, and A/B comparison discipline.

## Contents

- [Start From What the Player Must See](#start-from-what-the-player-must-see)
- [Colour and Semantic Hierarchy](#colour-and-semantic-hierarchy)
- [Emissive, Bloom, Hdr and Exposure in Bevy 0.20.1](#emissive-bloom-hdr-and-exposure-in-bevy-0201)
- [Figure-Ground and Silhouette Separation](#figure-ground-and-silhouette-separation)
- [Hit and Feedback VFX](#hit-and-feedback-vfx)
- [Deterministic A/B Verification](#deterministic-ab-verification)
- [Delivery Checklist](#delivery-checklist)

## Start From What the Player Must See

- Name the first two things the player must recognise at a glance (for example the player character
  and incoming hazards) and one thing they may discover slowly. Every effect is judged by whether
  those priorities survive.
- Capture failures at normal play scale with the interface present, at the smallest supported
  viewport. An effect that reads in a zoomed-in editor view can vanish at play scale.
- Inspect the background, geometry, effects and final composite separately. A marker can be correct
  on its own yet disappear under bloom or particles in the composite.
- If the project has an art direction, follow it. These rules protect readability inside any style.

## Colour and Semantic Hierarchy

- **One meaning per colour.** Reserve a danger/hazard colour and an objective colour, and use each
  only for that role. If a decorative effect, pickup, or ambient glow reuses the danger colour, the
  danger signal stops being a signal.
- **Do not rely on hue alone.** Distinguish reward or rarity tiers within one hue family by size,
  silhouette, light intensity or light height, and motion. Hue differences shrink at small sizes, in
  motion, and for colour-blind players.
- **Keep a colour-independent cue.** Shape, outline, pattern or motion should carry the meaning as
  well, so the read survives grayscale.
- Expose reserved colours as named uniform fields or Rust constants so gameplay code and shaders use
  the same values, and keep artistic controls near the top of the uniform struct.

## Emissive, Bloom, Hdr and Exposure in Bevy 0.20.1

Bloom in Bevy reads the HDR intermediate target. `Bloom` requires `bevy::camera::Hdr` (it is added
automatically by `#[require(Hdr)]`), lives in `bevy::post_process::bloom`, and runs before
tonemapping, so materials and `FullscreenMaterial` passes feed it linear HDR values.

- **Exposure:** start from the camera's default `Exposure` (`Exposure::BLENDER`, `ev100 = 9.7`,
  from `bevy::camera`). Treat "exposure 1.0" as neutral scene exposure, not as a literal
  `ev100 = 1.0`: lowering `ev100` brightens the whole frame. Do not raise scene brightness or lower
  `ev100` to make one object glow; that washes out everything else.
- **Bloom threshold:** Bevy's default `Bloom::NATURAL` uses an energy-conserving composite with a
  prefilter threshold of `0.0`, which scatters some light from every pixel. For gameplay scenes
  where pale art or bright backgrounds must stay crisp, start from a high prefilter threshold of
  about `0.88` (a starting default to tune, not a target) with `BloomCompositeMode::Additive`, which
  Bevy recommends for non-default prefilter settings.
- **Glow on purpose:** make a mesh glow by raising its linear emissive value above `1.0`
  (`StandardMaterial::emissive`, or values above `1.0` in a custom material's linear HDR output),
  not by raising `Bloom::intensity`. Bevy's own docs note that raising intensity too far makes the
  scene blurry and over-exposed.
- **Tonemapping:** prefer a tonemapper that desaturates bright colours toward white (for example
  `Tonemapping::TonyMcMapface`), so strong emissives do not shift hue into another role's colour.
- **When bloom spreads over a target**, compare the emissive source, the prefilter threshold, the
  bloom `intensity` / `low_frequency_boost`, and the tonemapper, and adjust the stage that is
  responsible.

```rust
use bevy::camera::{Exposure, Hdr};
use bevy::post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter};
use bevy::prelude::*;

// Camera: HDR target, neutral exposure, thresholded additive bloom.
commands.spawn((
    Camera3d::default(),
    Hdr,
    Exposure::BLENDER,
    Bloom {
        intensity: 0.15,
        composite_mode: BloomCompositeMode::Additive,
        prefilter: BloomPrefilter {
            threshold: 0.88, // starting default; tune against captured play frames
            threshold_softness: 0.2,
        },
        ..Bloom::NATURAL
    },
));

// Material: glow comes from linear emissive above 1.0.
let pickup = StandardMaterial {
    emissive: LinearRgba::rgb(3.0, 2.4, 0.6),
    ..default()
};
```

In a custom `Material` or `Material2d` shader, the same idea is a linear HDR output where only the
parts meant to glow exceed `1.0`:

```wgsl
// Linear HDR output for a custom Bevy material. Only glow_mask regions exceed 1.0,
// so a thresholded bloom picks them up while the base surface stays below the threshold.
fn gameplay_emissive(base_linear: vec3<f32>, glow_color: vec3<f32>, glow_mask: f32, glow_strength: f32) -> vec4<f32> {
    let glow = glow_color * max(glow_strength, 0.0) * clamp(glow_mask, 0.0, 1.0);
    return vec4<f32>(base_linear + glow, 1.0);
}
```

Do not tonemap or gamma-encode in these shaders; Bevy's camera does both after bloom.

## Figure-Ground and Silhouette Separation

- **Rim-light silhouette edges.** A view-dependent rim separates characters, enemies and important
  props from dark backdrops without brightening the whole scene. Bias the rim toward upward-facing
  edges (world `+Y` in Bevy's right-handed 3D world) when the key light comes from above, so the
  edge reads as lit rather than outlined.
- **Give hazards their own surface treatment** (rim, edge pattern, pulse or texture) so they read by
  more than colour.
- **Dark scenes:** if boundaries are lost, separate foreground and background locally through value,
  edge light, shape or negative space. Do not crush shadows to black or lift the whole scene until it
  is flat; keep intended ambiguity where the design wants it.
- **Check the worst case:** what happens when the player moves behind the brightest region, or a
  projectile crosses a bloom halo.

```wgsl
// Silhouette rim from the lighting module, biased toward upward-facing edges (+Y up).
// n and v are world-space unit normal and view direction.
fn silhouette_rim(n: vec3<f32>, v: vec3<f32>, power: f32, upward_bias: f32) -> f32 {
    let facing = clamp(dot(n, v), 0.0, 1.0);
    let rim = pow(1.0 - facing, max(power, 0.001));
    let upward = mix(1.0, clamp(n.y * 0.5 + 0.5, 0.0, 1.0), clamp(upward_bias, 0.0, 1.0));
    return rim * upward;
}
```

The `lighting` module's `rim_light(n, v, power)` gives the unbiased rim.

## Hit and Feedback VFX

- **Flash rate:** cap full-screen or large-area flashes at 2 to 3 per second, and give visual
  intensity a setting that can reach zero. Provide a reduced-motion alternative: a steady rim, tint
  or outline pulse that changes smoothly instead of strobing. Never make flashing the only channel
  that carries the information.
- **Review flashes on the final composed frame** over sliding time windows, not per effect. Several
  individually harmless flashes can overlap into a strobe.
- **One bright core per hit.** Give the main target of a swing the full impact flash and secondary
  targets a small spark, so a multi-target hit does not fill the screen with equal-strength flashes.
- **Layering:** draw danger and telegraph markers above effects and below characters, so particles,
  distortion and bloom cannot cover a warning.
- **Camera shake:** drive shake from trauma squared over smooth noise that changes over time, and
  decay trauma over time. Squaring keeps small hits subtle and big hits punchy. Draw damage numbers
  and the HUD without shake, and skip shake while a menu is open or for events off screen. In 2D,
  remember world `+Y` is up while UV and screen `+Y` point down.

```wgsl
// Hit flash envelope: rises fast, then decays over a duration of at least
// 1 / max_flashes_per_sec. The caller must also rate-limit new hits to that interval
// (use 3.0 or lower for large-area flashes).
fn hit_flash_envelope(time_since_hit: f32, duration: f32, max_flashes_per_sec: f32) -> f32 {
    let min_interval = 1.0 / max(max_flashes_per_sec, 0.001);
    let d = max(duration, min_interval);
    if (time_since_hit < 0.0 || time_since_hit > d) {
        return 0.0;
    }
    let attack = clamp(time_since_hit / (d * 0.1), 0.0, 1.0);
    let decay = 1.0 - clamp(time_since_hit / d, 0.0, 1.0);
    return attack * decay * decay;
}

// Reduced-motion alternative: a smooth pulse of the same peak strength, no abrupt on/off.
fn hit_pulse_reduced_motion(time_since_hit: f32, duration: f32) -> f32 {
    let t = clamp(time_since_hit / max(duration, 0.001), 0.0, 1.0);
    return 0.5 - 0.5 * cos(t * 6.2831853);
}

// Trauma-squared camera shake offset in world units. gradient_noise2d comes from the
// noise module (import super::bevy_shader_coding::noise::gradient_noise2d; in WESL).
fn shake_offset(trauma: f32, time: f32, frequency: f32, max_offset: vec2<f32>, seed: f32) -> vec2<f32> {
    let amount = clamp(trauma, 0.0, 1.0);
    let shake = amount * amount;
    let t = time * frequency;
    let nx = gradient_noise2d(vec2<f32>(t, seed));
    let ny = gradient_noise2d(vec2<f32>(seed + 17.0, t));
    return vec2<f32>(nx, ny) * shake * max_offset;
}

// Trauma decays linearly toward zero; add trauma on each hit and clamp to 1.
fn decay_trauma(trauma: f32, dt: f32, decay_per_sec: f32) -> f32 {
    return clamp(trauma - dt * max(decay_per_sec, 0.0), 0.0, 1.0);
}
```

Apply `shake_offset` to the camera `Transform` from Rust (trauma is gameplay state), or as a UV
offset in a `FullscreenMaterial` pass that excludes UI rendered by a separate camera.

## Deterministic A/B Verification

- **Hold everything fixed** when diagnosing or comparing: pose, camera, time, random seed and
  exposure. Change one property at a time between variants.
- **Compare 2 or 3 variants on the same captured frame** (or the same replayed moment), at the
  smallest supported viewport, with the interface present.
- **Check in grayscale** and against both bright and dark backdrops, and at the lowest and highest
  quality settings.
- **Use a fixed time for captures:** drive the effect from a uniform time set by a test or debug
  system instead of `globals.time` when you need frame-identical captures.
- Ask a concrete question of the comparison: which object can be acted on, where the safe edge ends,
  which hit was the largest. Record recognition errors or time alongside frame cost.
- A cheaper approximation is acceptable when the perceptual feature that matters at gameplay
  distance survives, including in motion.

## Delivery Checklist

- Reserved colours and their roles are listed, and no decorative effect reuses them.
- Camera has `Hdr`; bloom threshold, composite mode and emissive values are stated.
- Flash rate and reduced-motion alternative are stated for any flashing effect.
- Shake does not move the HUD.
- Shaders output linear HDR and pass `naga` validation; report the A/B captures or the procedure
  to reproduce them.
