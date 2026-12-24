# What is being made now

The user's wishes of 2026-12-24, and when each counts as done. The main session keeps this file, checks every part by running and
watching it, and only then marks it. A part that only passes its unit tests is not done.

In the user's words: the dinosaurs' walk and animations are bad; too much computing for so little; no way to set a tank as the
wallpaper; no life cycle to be seen; frogs that get into the water can't get out; a first-person mode "where me as a character with
all the animations, I can jump into the terrarium and it will be a playable level"; better UI, behaviour, worlds and geology; and a
time frame that shows a life "from the small eggs or little babies to growing a large dinosaur or fish", its death, and who eats it.

| # | Part | Who | Done when | State |
|---|---|---|---|---|
| 1 | **Wallpaper** | models session | One button on the page puts the open tank behind the desktop icons on Windows, on the screen that is picked, and takes it away again. It comes back after a restart if wanted, and rests while something covers it or a game runs. Later Mac and Linux | in on Windows (6251cb3): button, screen, start with Windows, rests at 0 %, own graphics settings that start light (48eff26). Missing: Mac and Linux |
| 2 | **Frogs** | frog session | They get out of the pool everywhere a real frog could, walk slowly, leap only for a reason, and are never stuck for more than 20 s in 10 minutes | out of the water within 4 s, walking, hardly ever stuck (87f4e86). Missing: they crowd at the waterfall and lie on each other, feet slide 12 to 56 % |
| 3 | **Walking of the dinosaurs** | dinosaur session: clips; frog session: feet and turning | A planted foot slides less than 5 % of the way its body goes, for each kind, grown and young. Weight shifts from leg to leg, tail and neck follow, big ones are slow and heavy. They start, stop and turn with steps. Seen from the side, close up, as a row of pictures | T. rex (also turning, start, stop), triceratops, argentinosaurus: new clips in, the last two loosened (d422807); raptor walks upright (597a940). Missing: the engine plays them and holds the feet, heavy bodies stay level and out of deep water, stegosaurus and parasaurolophus |
| 4 | **Life cycle** | Mac session | In both tanks: egg or spawn, young, half-grown, grown, old, dead, eaten or rotten, and new eggs. Each stage has its size and looks. Numbers stay in balance for 3 generations without help | in for the forest (82d4710), as fast as before: 25 minutes of life gave 118 births, 132 deaths, no kind died out. For the dinosaurs it is ready (51331a2: 16 hatched, 5 eaten) and comes with their larger tank. Missing: hunters in the forest catch nobody, bodies lie about too long |
| 5 | **Time** | Mac session, page: models session | At normal speed a small animal lives about 10 minutes, a frog or fish 20, a large dinosaur 40. Pause, 1, 5 and 20 times as fast. The page shows how old the tank is and, for an animal that is clicked, its stage, age, hunger and what it wants | speeds in (82d4710), buttons ready but hidden (a5a5e00). Missing: "@life" with the speed, and "@animal" |
| 6 | **Behaviour** | Mac session | The parts of `BEHAVIOUR.md`: needs, fear, groups, families, hunting, feeding on the dead in turns. Every trip has a reason that can be read out. Sleep in the T. rex and the ambush of the raptors come in here | open |
| 7 | **First person** | fish session | One button takes the user into any tank as a small person: WASD, mouse, Shift to run, Space to jump, crouch, swim, climb out of water. Own body with idle, walk, run, jump, fall, land and swim. Nothing is walked through. Animals notice: small ones flee, hunters come. Escape leads back | walking, jumping, swimming (4299712), button, keys and mouse on the page (9345ef1). Missing: a full-screen window of its own, since the page lags about 0.1 s, a body, animals that notice |
| 8 | **Worlds and geology** | dinosaur session | Rock that lies in layers, with cracks, ledges, rubble below cliffs and gravel sorted by the water; soil in layers at the glass; banks that slope so that animals get in and out; the volcano. The large animals live in front, on open ground, where they can be seen, not behind trunks at the back. Before and after pictures from the same view | open front in (f47a5ed). Now: the user wants the valley twice as wide and deep, animals as large as they are, a range for each family and food in several places, since all crowd in one strip |
| 9 | **UI** | models session | The FPS setting and the graphics panel, then the whole page in one style: gallery, open tank, animals, time, wallpaper, "Go inside". Everything can be found without explaining, and every click answers within 0.1 s | FPS and graphics panel in (48eff26), four tabs (fe93ece), says when it builds (977c473). Missing: time buttons, gallery |
| 10 | **Less computing** | everyone, for what they add | A steady 24 in both tanks with nothing else running. As wallpaper at rest under 5 % of the processor and 15 % of the Radeon. Each part says in `SPEED.md` what it costs | processor table in `SPEED.md`; feet are the largest part |

## Rules for this work

- First what the user sees at once: 1, 2, 3, then 4 and 5, then the rest. Parts of different sessions run side by side.
- One owner for each file: `roam.rs`, `legs.rs`, `physics.rs`, `skeleton.rs` frog session; `life.rs`, `habits.rs`, `hunt.rs`, `ways.rs`, `follow.rs`
  Mac session; `relief.rs`, water, fog and the new `player.rs` fish session; `app/` and `upscale.rs` models session; dinosaur models and
  `dinosaur-valley.json` dinosaur session. Who needs a change in another's file asks for it.
- What happens starts animations through one trigger system, which the frog session makes with the first animal that needs it.
- Small commits, each tested. Every report has numbers and pictures, and says what does not work yet.
- Downloads need the user's OK first: name, source, licence and size.
