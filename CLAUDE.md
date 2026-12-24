# Living terrarium wallpapers

A light, realistic 3D engine in Rust and Bevy that builds any tank from a
description, for Windows, Mac and Linux. Nothing about a tank is built in: Claude
or ChatGPT writes a scene file, and the engine makes it. It becomes a wallpaper
later, so it has to stay light.

## Read first

- `engine/SPEED.md`: how the engine stays light, what was already done or tried,
  and what comes next. **Update it whenever you change something for speed**, also
  when it didn't help.
- `engine/SCENES.md`: how a scene file is written.
- The first lines of each file in `engine/src` say what it does.

## Working here

- See it live: `node tools/live.mjs`, then http://localhost:4173. It builds
  again when a file in `engine/src` changes.
- `app/` is the app around the engine: its page, the gallery and its database,
  and the MCP tools (`app/tools.mjs`) through which Claude or ChatGPT work on
  scenes, assets, files and skills. `app/connect.mjs` is what they start.
- Say in `engine/assets/models.json` what a new asset is, and make its picture
  with `node tools/asset_pictures.mjs NAME`.
- Test: `cargo test` in `engine/`. Measure: `node tools/speed.mjs`.
- Load the skill `bevy` before work on the engine's Rust code, and `bevy-shaders`
  before work on a shader. They are for Bevy 0.20, which is newer than what you
  remember, and lead to the others. Where they differ from the code here, the
  code is right: physics uses `rapier3d` itself, not `bevy_rapier3d`. New
  libraries they name need the user's OK. Their scripts run with `python`.
- Shaders (`*.wesl`) are only checked when they run, so look for `ERROR` in the
  output after changing one, and look at a picture.
- Commit each finished, tested step on its own.
- Real simulation instead of fakes, and nothing may stick through anything else.
  Then make it light without making it uglier.
- Water is the exception: it may be drawn instead of simulated, to save
  computing. It still drains, fills from its fountain and carries what floats.
  Animals, stones and wood stay physics-based.
- Physics decides, the rest reacts. This is the standard for everything that
  moves:
  - Weight, forces, water and contact decide where a thing is and how it moves,
    and how long that takes. No timers and no set paths. A position is only set
    when something is first put in, or to free what is stuck.
  - What is not rooted, built in or half buried is loose, with its real weight.
  - What physics finds (landed, hit, fell over, in or out of water, at rest)
    triggers the fitting animation, ragdoll, splash or sound. All of it goes
    through one trigger system, not through checks of its own. Until that system
    is in `engine/src`, don't add new ways to start animations.
  - Plants keep their own system for bending. No simulated muscles.
- Several sessions may work at once. Look at `git status` first, and leave
  changes you didn't make alone.
- Models made by others need their licence in
  `art/creatures/found/ready/CREDITS.txt`.
