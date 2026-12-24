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
   `TERRARIUM_GRAPHICS="corners off contact off glow off size full"` leaves
   effects out, which says what each one costs.
4. Compare a picture from before with one from after. Lighter must not mean
   uglier.
5. Commit each step on its own, so that a step that turns out badly is easy to
   take back.

Lower a limit when something gets lighter. Raise one only for something that is
worth it, and say what in the commit. The times allowed are for the graphics
card named in the file; on another one, compare before and after instead.

## Rules that keep it light

- **Draw only what changed.** `pace.rs` decides how often a picture is made:
  so many a second as people choose on the page (`fps 30`, or `TERRARIUM_FPS=30`
  from the start), 24 if they don't, one a second when nothing moves, and none
  while nobody can see the wallpaper. Do not
  write to a `Transform` that stays the same, or a still tank never rests.
- **Work out once what stays the same.** `ambient.rs` blurs the sky once per
  scene instead of in every picture.
- **Share work between pictures.** `shade.rs` lets the lamps take turns drawing
  their shadows. Each lamp with shadows draws the whole tank again, so use as
  few as the scene needs.
- **Leave alone what did not change.** When only animals of the scene file did,
  `world/animals.rs` takes those out or puts them in, and the tank stays. In the
  forest, no picture came for 12 s before, and now for 0.1 to 0.3 s. Water
  that is switched off or on runs out or in (`world/filling.rs`), and nothing else
  is touched: 0.2 to 0.6 s without a picture at most. Lamps, sun and sky only
  change themselves (`world/lighting.rs`). Another sky is painted beside the
  picture first, in 0.7 s. The sky
  stays as well when the next scene has the same one. It took 4 s, and is
  painted by all cores now.
- **Never let the picture wait.** `world.rs` works out a changed scene in a thread
  of its own, while the old one goes on, and puts it up in one go. In the forest
  no picture comes for about 0.5 s, instead of 12, mostly until the new things have
  reached the card. Both are in memory for that time.
- **Make a thing once and use it again.** `world/shelf.rs` keeps model files,
  materials and worked-out shapes over a change of the scene, so the card has
  them already. A model file that was written to is read again, and what two
  scenes in a row don't use is let go. All animals of a kind share their
  materials; how wet each one is goes along as a number of its own (`MeshTag`), so
  they are still drawn together. The forest went from 722 to 125 kinds of mesh and
  material, and from 115 to 38 materials, with the same 728,000 triangles.
- **Keep what took long on disk.** `stages.rs` puts the painted sky, the ground,
  where stones came to rest, where plants stand and the distances for the card
  into the folder `cache`. Each is found by what it was made from, so a plant
  moves no stone, and a lamp works out nothing. When the code behind a stage
  changes, it is made again by itself. The folder stays under 2 GB, oldest first.
- **Give memory back.** `spare.rs` takes blocks of 64 KB and more straight from the
  system, and `main.rs` asks the card's driver for small blocks (`MemoryUsage`).
  Before, each changed plant in the forest left 65 to 100 MB behind on Windows. It
  was no leak, what the program holds stays at about 340 MB. What was freed was
  kept, in gaps too small to use again. Now 25 changes end at 1,180 MB, and the
  last ones add 2 to 5 MB each. Before, 7 changes ended at 1,410.
- **Never leave more than two pictures unfinished.** What the driver needs to take
  orders for a picture is only used again, never given back, so memory follows the
  most that were ever unfinished at once. See "Unfinished pictures" below.
- **Do nothing for what is not there.** A dry tank has no water to work out.
- **Draw a smaller picture and scale it up.** `upscale.rs` draws two thirds of
  each side, so less than half of the points, and puts several pictures together
  into a sharp one, in the way of AMD's FSR 2. It is made for every graphics
  card, but not tried on Apple's yet.
- **Let people choose how it is drawn.** `graphics.rs` has the one list of what
  there is: the size, smoothing, shadows where things touch, dark corners, glow
  and reflections, and three presets that choose all of it. Everything works from
  one picture to the next (`graphics preset light`), and
  `TERRARIUM_GRAPHICS="preset light"` starts that way, also for
  `tools/speed.mjs`. What is chosen for the page and for the wallpaper is kept
  apart, and the wallpaper starts light. A new setting has to say what it saves.
- **Draw see-through skin as solid points with gaps,** as `fin.wesl` does for fins
  and wings. Bevy draws blended things after the water, so they would vanish
  behind it, and every layer would cost again.
- **Make many things from few models.** Copies of one model share its mesh and its
  material, and the card draws them together. In the forest, 22 shore stones come
  from 7 models and 420 pebbles from 5, each with its own size and turn. Before
  adding a model, try scaling, turning or sinking one that is there.
- **Use no more detail than can be seen.** `library.rs` picks the simplest
  version of a model that looks the same at its distance.
- **Choose one lamp by chance instead of asking all.** `touch.rs` looks for
  contact shadows for one lamp at each point, stronger ones more often, and the
  pictures put together by `upscale.rs` add up to all of them. So more lamps don't
  cost more there. It changes Bevy's own shader, so look at it again after a new
  version of Bevy: it says `ERROR` when it no longer fits.
- **Think slowly about life.** `life.rs` looks at everyone four times a second,
  not in every step, and writes a plant's size only when the change can be seen.
- **Move heavy work to the graphics card,** and keep the processor for the
  animals and the physics.

## How the light works

There is no ray tracing. The sun, lamps and spotlights of a scene are ordinary
lights with shadow maps: a picture of the tank from each lamp says what it
reaches. One picture of the sky lights everything softly and shows in shiny
things. Dark corners (SSAO), contact shadows and reflections in the water are
worked out from the finished depth of the picture.

Other engines do the same in more ways. Unity bakes the light of things that
never move, and mixes it with live lights. Godot offers baked light as its
fastest way, and live bounced light as its dearest. Unreal's Lumen works bounced
light out live by tracing rays, and is made for much stronger computers than a
wallpaper may use.

## What was measured

At 1920x1080 on a Radeon RX 7600, in the forest, in ms of the card for a picture.
Compare only within a row, because other tanks were open too.

| Change | Before | After |
|---|---|---|
| Smaller shadow maps, lamps taking turns, simpler models | 20.3 | 17.2 |
| Two thirds of each side, scaled up | 29.4 | 21.4 |
| Contact shadows for one lamp instead of three | 11.9 | 11.6 |
| The same at 3840x2160, only drawing solid things | 14.4 | 12.5 |
| No shadows on clear glass and water, with the row above (other tanks open) | 21.4 | 14.0 |
| Light quality instead of normal (other tanks open) | 18.7 | 14.0 |
| The same at 3840x2160 | 24.5 | 17.4 |
| The same in the desert jar | 3.1 | 2.6 |
| The same in the desert jar at 3840x2160 | 7.8 | 6.1 |

Light and normal took turns every four seconds in one run. Next to its neighbours
in time, light took 21 to 29 % less in all, and 28 to 36 % less for solid things.
Shadows, water and animals cost the same in both.

Light also lets simpler models take over at half the distance (`UNSEEN_IN_LIGHT`
in `library.rs`), as it draws only a quarter of the points. The forest went from
728,000 to 519,000 triangles and the dinosaur valley from 781,000 to 571,000. In the
forest that was worth about 1.1 ms of 9 on its own (0.2 to 1.6), and it changes
while running, with nothing loaded again. Up close it can hardly be seen.

On a MacBook Air with an M5, contact shadows alone took about 9 of 27 ms, which
is far more than here. Whatever is done for speed has to be tried on both.

Life in the forest (`life.rs`, with 10 ants and 2 snails more) showed no
difference on the M5: 1.0 to 1.6 cores and 40 to 42 % of the graphics part with
it and without the ants, and that much from one run to the next. All animals
together think for 0.1 ms.

Legs that feel for the real ground (`legs.rs`) and animals that climb, in the
forest: 10.5 ms of the card for a picture before and 10.6 after, 6.4 and 5.9 % of
the processor. That is no difference. What keeps it cheap:

- A foot that carries weight keeps its place and doesn't look for a new one.
- Feet ask the physics, which knows the stones already, and `soil.rs`, which is a
  grid. Nothing looks through the triangles of a model.

`TERRARIUM_FEET=FILE` says how well they stand: how far each foot is from what is
under it, and how deep anything is inside something else.

Leaves that move (`sway.rs`, `bend.wesl`), in the forest, two runs each in turns: 7.3 and
7.2 ms of the card for a picture before, 7.9 and 7.7 after. The processor showed no
clear difference. It is the card that bends each leaf, so nothing is sent for a leaf:
only one short list for all of them, with the breeze, at most 24 animals that are
among leaves, and at most 48 pushes. Where each leaf is held is worked out once for
a model, while the scene opens: 0.2 s for all 174 meshes of the forest, 0.05 of them
for the old tree. A picture also needs to know where a leaf was in the last one, or
`upscale.rs` would smear it, so the breeze is worked out twice.

What life, ways and following cost together, on the M5 at 1920x1080, against
af2f51a, which had none of them. Times are the processor's, in ms for a picture
while someone only looks:

| | Forest, before | Forest, now | Valley, before | Valley, now |
|---|---|---|---|---|
| Pictures a second | 24 | 24 | 20 to 21 | 19 to 22 |
| Of one core | 78 % | 77 % | 119 % | 117 % |
| Animals, with the ways they look for | 0.10 | 0.19 | 0.03 | 0.14 |
| Life | none | under 0.005 | none | nothing lives there yet |
| Following an animal in the open | none | 0.04 | none | 0.02 |
| Following an ant among stones | none | 0.27 | none | not measured |

- The search for a way itself is 0.5 to 0.8 ms of work a second in the forest.
- Following cost 0.72 ms with an ant while something hid it: the camera tried up
  to 36 directions in every picture. Now it does that four times a second.
- The valley didn't reach 24 pictures a second on the M5, with or without these
  three. That was the stones, see below.

### A tank that stands still

With `time 0` nothing moves, so one picture a second is enough: 5 in 5 seconds on
the M5, against 121 before. Animations write the same pose again and again while
the clock stands, which `pace.rs` took for moves.

### Stones that never lay still

In the dinosaur valley on the M5, while someone only looks:

| | Before | After |
|---|---|---|
| Pictures a second | 20 to 21 | 24 |
| Of one core | 117 to 120 % | 81 % |
| Longest wait for a picture | 190 to 230 ms | 86 ms |
| Own work for a picture | about 30 ms | 6 ms |
| Physics in that | 7 to 9 ms | 4.2 ms |

The forest is as it was: 24 pictures and 77 % of one core. Let the Mac rest for
half a minute before each run: without that, the old version came to only 18.

- **A heavy stone on small ones needs more rounds.** With the 4 that Rapier takes,
  pebbles under a stone a thousand times as heavy trembled and crept up to 5 cm
  in half a minute. With 8 more (`EXACTLY` in `world.rs`) they lie, and physics
  got lighter, because what lies costs nothing.
- **The map for drops** (`relief.rs`) measured the ground again for each pebble that
  had moved 1.2 mm, which took most of the main thread. Now it waits for a fifth
  of a cell, joins what lies side by side, and finds at most 1000 distances for
  one picture (`AT_ONCE`). The flat sides of a stone answer most of them.
- **Not solved yet: animals keep stones awake.** Whoever turns an animal with
  `set_rotation` moves it by hand for Rapier, which then wakes everything near it,
  and with that whole piles, in every step. Turning it with a speed instead
  (`set_angvel`) let all but 1 or 2 of 465 stones sleep while nobody bumped into
  them. That is in `roam.rs`.
- Tried, and worse: sending single stones to sleep in a pile that is awake. Rapier
  then forgets what they touch, and they sank into each other and burst apart.

### How many pictures a second

The forest at 1920x1080 as the live view shows it, on a Radeon RX 7600, with
another live view open. Each number was measured twice for ten seconds, in the
order 15, 24, 30, 60, 60, 30, 24, 15, counting the pictures that really came:

| Chosen | Came | Of the processor | Of the card |
|---|---|---|---|
| 15 | 15.0 and 15.1 | 3.8 and 4.2 % | 33 % |
| 24 | 24.0 and 23.9 | 4.5 and 5.4 % | 46 % |
| 30 | 30.0 and 30.1 | 6.4 and 6.0 % | 55 % |
| 60 | 60.0 and 60.1 | 11.3 and 10.9 % | 68 % |

- The desert jar gives one picture a second with each of them, as nothing moves.
- The forest reaches 60 only when nothing else needs the computer. While other
  sessions built, it was 41 to 56. The page offers no more than that.
- A stone falls equally fast at 15, 24, 30, 60 and 120, and lands on a thin
  ground (a test in `nature.rs`). Water, animals and physics take small steps of
  their own, up to six in a picture. Floating leaves lost time below 20 pictures
  a second, now they don't.
- Pictures come evenly on average, but some a little late and the next one soon
  after: at 24, one gap in twenty is about 80 ms instead of 42.

### What the processor does for a picture

The forest with 62 animals at 1920x1080, 24 pictures a second, on an i5-11500 with 12
threads, in ms of one thread, all threads together. A build with Bevy's `trace`
counted each step by the thread's own cycles, over 720 pictures. Other programs
running make the same work up to a fifth dearer, so take these as sizes.

| Step | ms |
|---|---|
| Feet on the real ground (`legs.rs`), with about 4500 rays | 10.7 |
| Lists of what to draw, for the camera and each lamp's shadows | 6.1 |
| Handing the work to the card | 5.5 |
| Physics, without the feet's rays | 5.3 |
| Running Bevy's steps one after another | 3.6 |
| Playing the animations: 2967 bones | 3.1 |
| Placing all 7482 parts | 3.0 |
| Animals: deciding and walking | 2.2 |
| Preparing lamps, materials and the rest | 2.0 |
| Drawing steps: solid, glass, glow, scaling | 1.8 |
| Finding what is in view | 1.6 |
| Water | 0.8 |
| Skins and the rest | 0.9 |
| **What a wallpaper needs** | **about 47** |
| Only for the live view: copying and packing | 25.6 |

Threads that wake up and wait add some more. It was up to 17 ms in that build, but
part of that is the counting itself.

The feet were measured again in the ordinary build, as counting each ray makes
rays look twice as dear: 7.5 to 16.8 ms, all on the main thread. Before they felt
for the ground, animals sent about 500 rays a picture, and `stand` took 0.2 ms.
The share of the whole computer, as in the comparison further up, swings by more
than that between two looks, so it cannot show it.

What to do first:

1. Fewer rays for feet. Nobody sees where an ant's foot stands, and an animal that
   rests needs none.
2. Fewer lists: each lamp with shadows adds its own.
3. Bones of small animals in every second picture only.
4. Let piles of stones sleep (see above); up to 120 were awake under water, though
   nothing touched them at that moment.

### Walking around in it

While someone walks in the tank, there are at least 60 pictures a second (`pace.rs`),
whatever was chosen for watching, because the view has to follow the hand. In the
forest it kept 59. From turning the head to the picture that shows it, about 70 ms
pass before the page gets it. On the page itself it is about 105 ms (86 to 130), which is
more than a hand forgives; the engine's own window would save the way there.

Going in looks for the place with the best view. Looking 96 ways from each of the
60 nearest places held the picture up for 0.2 to 0.9 s. Now 24 places that are
apart from each other are compared, 48 ways each, and it takes about 0.1 s.

### What the live view costs on top

The live view packs each picture as a JPEG, which a wallpaper never does. Colour
at half the fineness, as in films, brought that from 30.3 to 18.8 ms of one core
for a picture of the forest, and from 600 to 447 KB. Enlarged beside each other
they look the same.

### As wallpaper

`wallpaper.rs` draws straight into a window behind the icons, so nothing is copied or
packed. The forest on the whole screen, 2560x1440, normal quality, 24 pictures a
second, with other sessions building, on the i5-11500 and the RX 7600. The processor
time is counted by its own cycles, of all threads together:

| | Processor, ms a second | Of the whole processor | Card |
|---|---|---|---|
| Drawing | 1350 to 1440, so 56 to 60 a picture | 11 to 12 % | 35 % |
| Drawing the desert jar, two pictures a second | 33 | 0.3 % | not measured |
| At rest, both tanks | 1.9 to 2.4 | 0.02 % | 0 % |

The page and the wallpaper have graphics settings of their own, and the wallpaper
starts light. The forest at 2560x1440, each step in turn with the usual one, on a busy
computer. So compare within a column, not with the table above:

| | Card, ms a picture | Card's share at 24 a second | At 15 a second |
|---|---|---|---|
| High | 20.6 | | |
| Normal | 14.3 | 55 % | |
| Light | 10.6 | 32 % | 25 % |
| Light, a third of each side | 8.1 | 27 % | |
| The same without the small shadows, dark corners, glow and reflections | 7.8 | | |

- Fewer pictures save more than a still smaller one, which is clearly softer. What is
  left at the lowest settings, 7.8 ms, doesn't depend on how finely it is drawn.
- **The share says little on its own.** The card runs slower when it has little to do,
  and the same work then takes a larger share. One and the same step gave 38 to 58 %.
- It rests while windows cover its screen, in full screen, while the computer is
  locked and, if wanted, on battery. Then no picture is drawn at all. It keeps its
  1.6 GB of memory (0.6 to 0.9 in the jar), so that it is there again at once.
- Late pictures are fewer than in the live view, where one gap in twenty is about
  80 ms. With the screen locked, 95 of 100 gaps were at most 50 ms and the longest 68.
  With windows in front and the computer in use it was about 60 and 98 ms.
- **A driver that never sleeps.** At first a thread of AMD's Vulkan driver used up to a
  whole core at rest. That happened whenever the last picture came right after the
  window was shown, and never after some seconds of drawing. So it draws for four
  seconds after it was put somewhere, also when nobody sees it. What did not help:
  other ways to hand over pictures (mailbox, immediate), giving the window's pictures
  back (worse), hiding the window, Windows' settings for programs that rest, and
  one picture a second.
- Count cycles when measuring something that wakes up often (`QueryThreadCycleTime`).
  The processor time that Windows shows said 0.3 of a core where it was a whole one.

### How long a change takes

In the forest, in seconds, with other tanks open. Before all this, each of them
took about 12 s, and the picture stood still for as long.

| Change | There after | Longest without a picture |
|---|---|---|
| Animals more, fewer, none | at once | 0.2 |
| Water off or on | at once, then it runs | 0.6 |
| Lamps and sun, how bright the sky is | at once | 0.1 |
| Another sky | 1 | 0.15 |
| Plants as they were before | 1.0 | 0.5 to 0.7 |
| Plants in new places | 3 | 0.5 |
| Stones in new places | 7.4 | not measured |

The first picture of the forest comes after 11 to 12 s the first time, and after 5
to 6 s every other time. The desert jar takes 4.4 and 2.0 s.

### How fast the gallery answers

Every click in it shows within 30 ms, also the first one. The cards stay when nothing
in them changed, a heart or a removal shows before the app has answered, and the
lists of the other shelves are fetched when the gallery opens.

Its pictures come from the engine, one at a time, 9 to 25 s each, and only for what
has changed: the scene, a model in it or the engine. While other sessions were
building, the app then stood still for up to 16 s, because it waited for the disk
after each change to its database: 244 ms in the middle and up to 4.5 s, 60 times in
a row. With `synchronous = NORMAL` it is 1 ms, and the longest wait seen in the app
was 0.8 s. Small files for the engine are now written without waiting as well.

### Tried, and no help

All in the forest on the Radeon, so a Mac may still answer differently.

- **Reading the depth less often** in each step of the contact shadows, once
  instead of five times: no difference. The number of steps is what costs.
- **8 steps instead of 16** now saves only 0.4 ms at 3840x2160, so it stays 16.
- **Letting neighbouring points look for different lamps inside Bevy's loops:** no
  difference. The card works on points in groups, and does every lamp that any
  of them needs. That is why the search comes after the loops.
- **Leaving out shadow lookups for lamps behind a surface,** also for the back of
  leaves: no difference.
- **A ground that leaves out what moss covers,** and patterns that hardly show: no
  difference. All that `surface.wesl` adds is 0.9 of 14 ms at 3840x2160.
- **Fewer and larger drops** in light quality, with the same water: half as many
  saved 0.16 ms of 7, no more than the times vary by. A quarter as many saved 0.3,
  and the fall looked streaky. The pool itself hardly costs anything (0.1 ms), so
  a coarser one is not worth it either.
- **Leaving out the finest level of the surface pictures** in light quality: it
  would free 89 of 130 MB in the forest, but the card's memory went from 802 to
  797 MB and the time stayed the same. The pictures would also have to be read
  again at each change.

- **Bevy's steps on one thread instead of six:** 40.9 and 41.7 ms a picture, in turns
  within one run. No difference.
- **Two threads instead of six for Bevy's steps**, as those that place parts spin
  while they wait: 12 to 20 % less in three comparisons, but more in others, and
  once only 20 pictures a second. Not clear, so it stays six. Try it again on a
  computer that does nothing else.
- **Drawing without lists made by the card** (`NoIndirectDrawing`): runs, but was not
  measured well enough to say. Changing it in a running tank hangs.

### Models without simpler versions

`simpler.rs` makes them for any model that brings none, with the library meshopt:
up to four, with about 40, 15, 6 and 2.5 % of the triangles. They use the points of
the full model, so skin, joints and picture stay as they are. How far each is off
is measured on its surface, and says when it takes over, as for ours. A version that
is off by more than 6 % of the model's size is left out, and parts of fewer than 400
triangles stay as they are. Physics and the checks only ever use the full model.

One thread makes them while the full model is shown: 0.5 to 1.4 s for a dinosaur,
17 s for all 17 in the valley. They are kept in `cache` (0.8 MB for the 17), and
read in 1 to 8 ms the next time. The valley went from 708,000 to 619,000 triangles,
and in light quality from 571,000 to 395,000. In normal quality that saved about
0.4 ms of 20, which is hardly more than the times vary by.

They change over later than ours, as they are more careful: with only them, the
forest had about 1,400,000 triangles instead of 728,000. So versions made by hand
are still worth it for what stands in a scene hundreds of times.

Leaves with a front and a back in one place shrank away at first, because there is
no edge between the two. Now only the front is made simpler, and the back follows.

### What each kind of thing costs

In the forest at 1920x1080, of 10.4 ms, by leaving one kind out at a time:

| Left out | Saves, in ms |
|---|---|
| Moss (189,000 triangles) | 2.5 |
| All animals | 1.8 |
| Water plants, vines, ferns, grass and clover | 0.5 |
| Pebbles, rocks and wood | 0.5 |
| The six kinds of flowers together | 0.3 |

In light quality moss still takes 2.2 ms, the fog machine 0.6 and the old tree
nothing that can be measured. So lighter flowers would hardly help, and lighter moss
would. When its simpler versions took over at half the distance, it had 102,000
triangles and the picture took 0.9 ms less of 7.4 in normal quality. It looked the
same at first, but not in a tank with nothing but moss: see "Lighter moss".

All simpler versions at half the distance, at 1920x1080 in normal quality, one group
at a time between two pictures as usual, while other sessions were drawing too. So
the times are too long, and only good for comparing:

| At half the distance | Forest, of 10.1 ms | Dinosaur valley, of 16.1 ms |
|---|---|---|
| Moss | 1.5 (86,000 triangles fewer) | 1.8 (149,000) |
| Everything but moss and animals | 0.4 (111,000) | 0.8 (169,000) |
| Animals | 0.1 (9,000) | nothing (18,000) |
| All of it | 2.5 (207,000) | 3.8 (277,000) |

So it is moss that is worth it, and the animals can keep what they have. The size of
the triangles doesn't say so: where the finest moss ends today, half of its triangles
are larger than 147 points, and those of most animals smaller than one. On the Mac,
leaving out all moss saves only about 0.2 of 15.3 ms, so there it hardly matters.

### Four times the ground in the dinosaur valley

The tank went from 23.4 x 9.9 to 47 x 20. The first try, with the same density of
plants, drew 0.96 million triangles against 0.61, and took about half again as long.
With the moss cut to a few small cushions, and grass in groups with bare ground
between instead, it is 0.74 million and takes **less** than the small tank did:

| At 1920x1080, `fps 60` | Card, ms a picture | Pictures a second |
|---|---|---|
| Small tank | 8.5 to 9.6 | mostly 58 to 59 |
| Large tank | 6.5 | mostly 58 to 60 |

The second lamp keeps its shadows (without them it was about 1 ms less). One moss
clump has 600 to 6,000 triangles, a clump of grass 150 to 1,500. The share of the
processor swung from 5 to 30 % for the same scene with other sessions working, so it
says nothing here: measure it on an idle computer.

### Lighter moss

Half the distance alone was not good enough: in a tank with nothing but moss, dark
patches showed where the simplest version took over, and some were there before too.
Its few large cards were each lit in a direction of their own. Now a card that stands
for many is lit like all of them together, and there are four simpler versions instead
of two: 2100, 1100, 600 and 270 triangles of 6000. The full one is as it was.

Where each takes over was found by looking (`losses` in `tools/build_library.py`): 38
small steps nearer, over and away again, each picture against one with only full moss.
From step to step, the light in blocks of 24 points jumps about as much as with the
moss before: 99.5 % of them by less than 9.3 nearer, 20.1 over it and 10.6 away,
before 8.3, 23.2 and 11.8 (of 255).

| At 1920x1080 | Triangles of moss | Whole picture |
|---|---|---|
| Forest | 189,000, now 99,000 | about 0.2 to 0.7 ms less, of 8.6 |
| Dinosaur valley, before it grew | 277,000, now 163,000 | about 0.7 ms less, of 9.4 |

The times are from switching between the old and the new distances within one run, nine
times each, while the live view was running, and vary by more than they differ in the
forest. The solid things alone took 0.7 and 0.9 ms less.

### What the water costs

In the forest at 1920x1080 in normal quality, with as much time between two pictures
as in the live view (1/24 s). One part was left out for a second, then none, and so
on, 14 times each. The user's live view was running, and the card's changing speed was
taken out with the time for ssao, which has nothing to do with water. Everything
together took 8.8 ms, 2.8 of them for water.

| Left out | Saves, in ms | Where |
|---|---|---|
| Drops and bubbles: moving and drawing them | 2.0 | tide 1.1, see-through things 0.5, the rest elsewhere |
| Flowing water (then nothing falls either, so fewer drops are seen) | 0.95 | tide 0.55, see-through things 0.4 |
| Drawing the surface | 0.85 | of which mirroring 0.3 and looking through 0.15 |
| Drawing the fog (it is still moved, together with the drops) | nothing | |
| All of the water | 2.8 | |

On the processor all of it takes 0.8 of 47 ms, half of that for `relief.rs`.

### Smooth edges on what moves

What is new in a picture, such as a beating wing, has no earlier pictures to be
put together from, so its edges had steps and dots. `upscale.wesl` smooths only
such points, and sharpening went from 0.5 to 0.3, because it made the dots
stronger (0.8 was worst). The pattern of dots on butterflies and dragonflies fell
by about a third at both qualities. Its cost was too small to tell from other
tanks. A ratio of 1.7 flickered as much as 2.0 and had hardly fewer dots, so light
has 2.0.

### Measuring something small

Other open tanks disturb a time by more than most changes save. What worked: put
both ways into one program, switch every two seconds while it runs, compare each
time only with the ones right before and after it, count only the fastest quarter
of the pictures, and draw at 3840x2160, where shaders weigh more.

## What is hidden

- Things outside the picture are skipped. A lamp still draws the shadows of all it
  shines on. With the whole forest in view, all of them can reach the picture. Close
  up, only about half do (600,000 to 860,000 of 1,300,000 to 1,500,000 triangles for
  each lamp). Leaving the others out saved 0.3 to 0.8 ms of 10, and nothing in the
  usual view, so it is not built.
- A first quick pass notes only how far away everything is. After it, a point
  that is hidden behind another, like a trunk's foot inside a rock, is not
  coloured, and colouring is the dear part.
- Its triangles are still gone through, once for the picture and once for every
  lamp. That is not saved yet. Things that never move could lose the triangles
  that lie inside others when a scene opens; `shell.rs` can already tell which
  ones do.
- Bevy can also skip whole things that are hidden (`OcclusionCulling`). It is
  not on, and not tried. In a glass tank, little is hidden as a whole.

## Ways around things

Animals on foot feel out the ground before they set off (`ways.rs`), a few
hundred looks for each trip. In the forest that is 0.55 s of work in ten
minutes, and about 2 ms at most for one trip (M5).

- It first took up to 38 ms, which would be seen as a stutter. Rapier goes
  through a detailed model very slowly for a ball (43 µs a look) and quickly for
  a capsule (0.3 µs). So ask with capsules, never with balls.
- A long body also feels out the ground under its nose and tail, three to four
  rays a step, to lie along it. Level, it stuck its nose into every bank.
- Frogs that walk search the same way, and only leap where that finds none. In the
  forest nothing changed that can be measured: 10.8 ms of the card before and after,
  4.3 and 4.2 % of the processor.
- Nothing is kept between trips. That would have to follow what is dug and
  pushed, for almost no gain.
- Ants once gave up and set off again many times a second. `TERRARIUM_TIMES=1`
  says each search, so look for that after changing what animals decide.

## Whole lives

Kinds that have young need room for more animals than there are. Those that were
not there yet were only hidden, and still cost as much as the others: all of
their joints were moved and animated for every picture. This was missed at first,
because 24 pictures a second hide it, and because the time was not in "animals"
or "life" but in the engine's own part around them.

Now the whole model is switched off (`Disabled`, in `away.rs`) from ten pictures
after an animal has left until it is there again. The small record of its life
stays. Measured on the Mac with `fps 60`, the forest at its start, the three
versions in turns, three rounds, means:

| | pictures a second | processor for a picture | own part |
|---|---|---|---|
| before whole lives (f7d917e) | 55 | 65 ms | 10.7 ms |
| with whole lives, others only hidden (e4ef513) | 42 | 77 ms | 23.7 ms |
| with whole lives, others switched off | 52 | 70 ms | 12.9 ms |

The valley costs the same with and without lives (64 to 65 ms and 63 to 67 ms).
What is left: a forest that has lived for some minutes at 20 times the speed
reached 46 pictures a second, with ten searches for a way each second, the
longest 40 ms. Those should be spread over several pictures. In the valley,
contacts between bodies (physics, 5 ms) are the largest part of the engine's own.

The Mac runs at different speeds at different times: the same scene took 28 ms
once and 65 ms a few minutes later. Compare versions only in turns, several
times, and at 60 pictures a second, since 24 hide the difference.

An animal's place is also written only when it moves, which spares the joints of
those that rest.

## Unfinished pictures

The live view once held 7.9 GB after a new build. What the program itself holds
(290 MB) and what it asks of the card (420 MB) stayed the same all the time. The
rest was the driver's: wgpu keeps every list of orders it ever needed, each with
memory of its own, and gives none back. While a tank loads, pictures were drawn
but nobody got them, so nothing waited for the card. On a busy card hundreds piled
up, most of all with a new build, whose shaders the driver first has to prepare.

Now `preview.rs` waits when two are unfinished, also while a tank loads. Measured
with the dinosaur valley, Normal, 30 a second, a program name the driver doesn't
know, and four other engines on the card:

| most unfinished | at the first picture | 20 s later, in use | pictures a second |
|---|---|---|---|
| no limit while loading, then 3 (before) | 3,222 MB | 2,765 MB | 16 |
| 3 | 1,573 MB | 1,404 MB | 18 |
| 2 (now) | 1,449 MB | 953 MB | 17 |

- Two instead of three costs 0 to 0.4 ms a picture when it draws as fast as it can
  (17.6 and 17.6 ms in the valley, 16.4 and 16.2 in the forest, 10.9 and 10.6 in
  the jar, taking turns every second in the same run), and nothing at 30 a second.
- In ten minutes, what is in use went from 928 to 934 MB with Normal and from 898
  to 894 with Light.
- After four changes of tank it is 800 to 950 MB.
- The driver keeps the shaders it prepared by the whole path of the program, not by
  what is in it. For a path it doesn't know it prepares them all again: the valley
  then takes 9 to 12 s to start instead of 5, and about 200 MB more until it ends.
  So the live view and the wallpaper use the same few names again for new builds.
  The live view held 948 MB the first time and 742 the second. Only that first
  time goes over 1 GB when tanks are changed too, to 1.1 or 1.2.
- Windows counts what is on the card as the program's private memory as well. So
  compare what is in use.
- Asking Windows to give back unused parts of all heaps (`HeapOptimizeResources`)
  freed nothing.
- To find such a thing, make the card busy. On a free one it never showed.

## Why not AMD's own FSR

Since version 2.4 of its kit (October 2026) FSR also works with Vulkan, which we
draw with here, and on this card. But it needs AMD's own finished files and a new
driver, works on AMD's newer cards only, and not on a Mac. So our own scaling is
what every computer gets. AMD's could be offered on top of it later, where it
runs.

## What comes next

Measured parts say what is worth doing, so measure before starting one.

1. Work out only what is near a change. New places for stones still settle all of
   them again, about 7 s in the forest, though the old tank goes on meanwhile.
   Of the 1.0 s for what is known already, 0.8 go into making the bodies of the
   hard things.
2. Take work off the processor: physics, and the number of drawing steps.
3. Join models into new ones, such as two or three rocks into one boulder. A
   scene can already put them into each other; joining them once when the scene
   loads, without the faces hidden inside, would save those faces.
4. Bake what never changes: the light of fixed lamps on fixed things. It saves
   part of the shadow work and of the lamps in the shaders. Animals, moving
   plants and water would still need live light, and a scene would take longer to
   load, or need more memory.
5. Make pictures in between (frame generation), once 24 a second is not the limit
   any more.
