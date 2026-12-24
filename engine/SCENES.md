# How to write a terrarium scene

A scene is one JSON file that describes everything in the picture. The engine draws it in realistic 3D and redraws
it whenever the file changes. Nothing is built in: every tank, plant, stone and light comes from the file, so a
scene can be anything that these parts can make, not only what the examples show.

Unknown field names and impossible values are errors. Check a file with `terrarium-engine --check FILE`.

## Space

- Right-handed: x goes right, y goes up, z comes towards the viewer. 1 unit is about 10 cm.
- A tank is about 6 units wide, 3.5 high and 3 deep, with its base at y = 0 and its middle at x = 0, z = 0.
- Rotations are `[x, y, z]` in degrees. Colours are `"#rrggbb"`.

## The file

```
{
  "name": "Forest pool",                 short, shown in the scene list
  "description": "One or two sentences", what it shows, shown under the picture
  "sky": {...}, "camera": {...}, "lights": [...], "materials": {...}, "zones": {...}, "objects": [...]
}
```

Write the parts in this order, and in `objects` put the surface it stands on first, then the container, the ground,
the water, and then everything else from large to small. With the app's tools, send it with `make_scene` and go on
with `change_scene` in small steps: each says what floats, sinks or sticks through something, and `look` shows it.

**sky** is the room around the tank. Unless the person wants another place, use the living room of a house, with
`"picture": "skies/house-evening.jpg"` (lamps lit, dusk outside; suits most) or `"skies/house-sunset.jpg"` (low sun
from a window on the left; then let the main light be a sun with direction about `[0.86, -0.42, -0.46]`). In both
rooms the tank stands on a table against the end wall, so make that table: a top of 17.6 by 8.4 with its back edge at
z -4.4, just under the tank, with legs down to y -7.7. Look at it from the front, from about `[1.6, 3.7, 16]` with
`fov` 37. For another place, leave out `picture` and give `top`, `horizon` and `ground` (colours).
`brightness` is 1 at first, and `panels` are windows and lights that only show as reflections in glass and water:
`{"direction": [x, y, z], "size": [width, height in degrees], "color", "brightness"}`. Use one to three panels, or
glass and water look dull. Keep the sky colours dim and calm, so that the tank stands out.

**camera**: `position`, `target`, `fov` (32 to 37 suits a tank), `exposure` (0; +1 doubles the light).
A tank fills the picture well from `[2.6, 3.0, 9.6]` looking at `[0, 1.35, 0]`.

**lights**, each with `color`, `brightness` (1) and `shadows`:

- `{"type": "sun", "direction": [x, y, z]}`: parallel light, pointing the way it shines. 0.5 to 2.
- `{"type": "spot", "position", "target", "angle"}`: the usual lamp above a tank. About 3 from 7 units away.
- `{"type": "lamp", "position"}`: shines all round. 0.3 to 0.8 to soften shadows, less for small glows.

Use one main light with shadows, and one or two weak ones without. For night, use dim blue light rather than none.

**materials** is a list of names, each with:

| Field | Meaning |
|---|---|
| `color` | main colour. Natural things are darker and greyer than you expect: soil `#4a3524`, leaf `#4f7d2c` |
| `roughness` | 0.05 polished, 0.35 waxy leaf, 0.6 wet stone, 0.95 soil |
| `metallic` | 0, or 1 for metal |
| `opacity` | below 1 makes a thin clear sheet: glass is 0.03, coloured glass edges 0.55 |
| `translucency` | light through leaves, petals and jelly: 0.25 to 0.5. Only for thin or soft things |
| `glow` | shines by itself: 0.05 to 0.5 for glowing mushrooms or crystals, 1 and up for a lamp |
| `detail` | natural variation: `{"color", "size", "amount", "bump", "stretch"}`. Give it to nearly everything |
| `cover` | moss or snow on upper sides: `{"color", "amount"}`, amount 0 to 1 |

In `detail`, `color` is what the colour varies towards, `size` is the largest patch in units (bark 0.16, soil 0.22,
rock 0.5), `amount` is 0 to 1, `bump` is 0 to 1 for surface roughness, and `stretch` lengthens the pattern along each
axis: `[1, 4, 1]` for bark, `[3, 0.4, 3]` for layered rock, `[9, 1, 1]` for a wooden table.

## Objects

```
{ "name": "ferns", "shape": {"type": ...}, "material": "fern",
  "position": [x, y, z], "rotation": [x, y, z], "scale": 1 or [x, y, z],
  "on": "bank", "scatter": {...}, "roam": {...} }
```

- **`name`**: give every object its own name. Changes refer to it.
- **`on`**: the name of a terrain. The height in `position` is then measured from the ground there, so use about -0.03
  to root a plant, and 0.1 or less for a stone. Without it, the height is from y = 0.
- **`scatter`**: many random copies around `position`:
  `{"count", "area": [width, depth], "round", "sizes": [smallest, largest], "tilt": degrees, "heights": [low, high], "seed"}`.
  Instead of `area`, `"zone": "name"` spreads them over that zone's floor.
  `heights` only allows places where the ground is that high, which keeps plants out of water. The area must stay
  inside the container. `"lie": true` lays each copy along the ground instead of upright. Soft things such as moss then
  also move in from the edge of a ledge, and get smaller where there is no room, so that nothing hangs over it. Scatter grass, pebbles, ferns and litter: natural scenes have hundreds of small things.

The engine makes things sit right by itself. Stones and logs are lowered until they rest on something and are tipped a
little if one side is in the air. Plants are turned, leaned with the slope and, if they have a place of their own, moved
by up to 11 cm, so that no leaf is in a stone. So give rough places, and:

- What reaches over water or between two banks needs something under **both** ends: put a stone with `on` there first.
- A log or rock that still hangs after a turn of 14 degrees stays as it was written, and is reported.
- Without a tank, for example in a jar, stones and logs with a place of their own stay where you put them sideways.

### Shapes

| Type | Fields | Position is |
|---|---|---|
| `box` | `size` [x, y, z] | its centre |
| `sphere` | `radius` | its centre |
| `cylinder` | `radius`, `top` (radius, for cones), `height` | its centre |
| `ring` | `radius`, `thickness` | its centre, lying flat |
| `lathe` | `outline`: [distance from the middle, height] points from bottom to top, `ribs`, `rib_depth` | height 0 of the outline |
| `tube` | `path`: 3D points, `radius`, `end` (radius), `gnarl` 0 to 1, `seed` | added to the path |
| `rock` | `size`, `smooth` 0 chiselled to 1 river stone, `seed` | its centre |
| `terrain` | `size` [width, depth], `round`, `height`, `hills`, `rough`, `seed` | the middle of its base |
| `tank` | `size`, `thickness` (0.09), `edges` (material for corners and rim) | the middle of its base |
| `water` | `size`, `round`, `color`, `clear` (how far you can see), `waves` 0 to 1, `springs`, `pump` | the middle of its base |
| `tree` | `height`, `radius`, `levels` 1 to 4, `branches`, `spread`, `crooked`, `droop`, `leaves`, `leaf` [length, width], `leaf_material`, `seed` | its foot |
| `plant` | `leaves`, `length`, `width`, `spread`, `bend`, `stem`, `leaflets`, `seed` | its foot |
| `model` | `file`, `animation` | set by the model |

- **model** needs no simpler versions for further away. The engine makes them by itself the first time, and keeps them.
- **lathe** makes anything round: jars, bowls, pots, mushrooms, cactuses (with `ribs`), bells, shells. For a glass jar
  give the outline of the outside only, starting at `[0, -0.06]`.
- **tube** makes driftwood, roots, vines, stems, coral arms and pipes. Give the path at least 4 points, bent unevenly.
- **terrain** is `height` high where flat. `hills` are `{"at": [x, z], "radius", "height"}`; a negative height makes a
  hollow. Raise the back and one side, and keep the front low. Make it 0.04 smaller than the inside of a tank.
- **water** fills up from its base, so use the ground's base height, and a `size` a little smaller than the inside.
  Ground above its top is a shore. Leave it out for a dry scene. Its colour should be pale; `clear` is 2 to 4.
  `springs` are `{"at": [x, z], "flow"}`: water comes out of the ground there and runs back to the pool. A `flow` of
  0.01 is a trickle, 0.1 a stream. Taking the water out of an open scene drains it, and the springs fill it again. If
  that takes too long, `pump` is how much they bring together each second until it is full, such as 0.3.
- **tree**: 3 levels of 5 or 6 branches with 20 leaves look full. At most 40,000 leaves. Leave out `leaves` for a dead tree.
  Leaning it with `rotation` a few degrees looks natural.
- **plant**: grass is 26 leaves of 0.32 x 0.018. A fern has `leaflets` 22, `spread` 70, `bend` 1. A broad plant has 12 leaves
  of 0.95 x 0.3 with `stem` 0.45. Upright water weed has a small `spread`. A flower is short wide leaves with `spread` 70.

### Things that move

`roam` makes an object, and each scattered copy, travel between random places:
`{"within": [[lowest corner], [highest corner]], "speed", "turn", "rest", "walk", "clear", "moving", "resting"}`.

- The corners are real positions in the scene, not relative to the object. Keep them 0.2 inside the glass.
- **Swimmers**: the top corner at least 0.15 below the water surface. Set `on` to the ground, so they keep `clear` of it.
- **Fliers**: the lowest corner above the plants.
- **Walkers**: `"walk": true` with `on`. The corner heights then say how high the ground may be where they walk, so
  start just above the water to keep them dry. They and frogs go round what is solid (models of one opaque part, such as
  eggs, nests, stones and logs) and round each other, over ground of up to 45 degrees. Leave gaps wider than the largest of them.
  A long one needs its own length to turn round, so give it open places too.
- `speed` is units each second: snail 0.03, frog 0.25, fish 0.5, butterfly 0.8. `rest` is the longest pause in seconds.
- `moving` and `resting` name the model's animations. A model that stays put uses `animation` in its shape instead.
- Fireflies: `firefly.glb` with `scatter` and `roam`, `"lands": true`, `"moving": "fly"` and `"resting": "idle"`. They flash by
  themselves, together, and show best in a dim scene. Any model flashes if a glowing material in its file has the extras
  `{"flash": 3}`, the seconds from one flash to the next.
- **Legs** are found by themselves in the model, for any skeleton. Each foot looks for the real ground or stone, stays put
  while it carries weight, and steps when it has to. Only when a model's feet aren't found, or arms are taken for legs,
  name the joints at their ends in `feet`. Then name all feet: whatever isn't named is no leg.
- **Leaves** move by themselves: a gentle breeze, and they give way to animals and swing after them. `"breeze"` at the top of
  the file says how strong it is: 1 if left out, 0 for none, 5 at most. In a model of a plant or tree the first part is its
  wood, which stays still, unless it is cut out (alpha mask). All other parts are leaves that grow on it.
- **Walking around in it:** in every tank someone small can walk about, seen through their eyes. `"person"` at the top of the
  file says how tall they are: 0.7 if left out. It should fit the animals and stones, and there has to be a dry, open place
  to stand on.
- `climb` lets a walker go up trunks, stones and glass now and then:
  `{"often" (0 to 1), "speed", "animation", "stride"}`. All of it can be left out, as in `"climb": {}`.
  A frog whose `climb` has an `animation` also walks with it, and leaps only where walking doesn't get it there. It hauls
  itself out of the water up steep banks and stones too. Without that it can only leap.
- Glowing dust: tiny glowing spheres with `scatter` and `roam`.
- Birds and pterosaurs: without `flight` a flier drifts from place to place. With it, its own speed holds it up: it banks
  to turn, flaps to climb and keeps its speed, and glides in between. `speed` is its cruising speed, `within` its sky,
  `moving` the flapping clip and `resting` the gliding one. A sky at least 3 deep leaves it room to turn.
  `"flight": {"walk", "stand", "takeoff", "walk_speed", "stride", "wary", "every"}` names its clips on the ground.
  With `habits` that are `at` things (eggs, a carcass), it comes down about every `every` seconds while no walking
  animal is within `wary` of the thing, walks up to it, plays the habit's clip, and leaps back into the air. It leaves
  early when one comes too near. In the model, the origin is the middle of the body in the flying clips and the ground
  under it in those for the ground.

### What happens to it

Physics says how each animal is and what has just happened to it, and `reacts` inside `roam` says what it then does:

- A frog that swims while it is in water, and is only knocked out by a hard blow:
  `"reacts": [{"when": "in water", "animation": "swim"}, {"when": "hit", "harder than": 2, "do": "go limp"}]`
- A T. rex that roars when something bumps into it, and stays on its feet:
  `"reacts": [{"when": "hit", "animation": "roar"}, {"when": "hit", "do": "nothing"}]`

- How it is, for as long as it lasts: `standing`, `in the air`, `falling`, `in water`, `under water`, `out of water`, `on its side`,
  `at rest`, `carried`, `going`, `turning left`, `turning right`. `animation` then repeats until that ends.
- What happens, once: `touched`, `hit`, `landed`, `went into water`, `came out of water`, `knocked over`, `stuck`, `came to rest`,
  `set off`. `animation` then plays once. `harder than` compares with a fall as far as the animal is long, which is 1. So the same
  number suits an ant and a T. rex. A push of less than 0.3 is a `touched`, a harder one a `hit`.
- `"do": "go limp"` leaves its body and legs to physics until it lies still, and then it gets up. All that walk or leap do that when they
  fall or are hit harder than 0.5. `"do": "nothing"` stops that. It needs legs whose `feet` are known.
- What its mind sends: `startled` when it has to flee, and `hungry` when it is too hungry to sleep. Both wake it, as a `hit` does:
  that is `"do": "wake up"`, and `"do": "nothing"` lets it sleep on.
- Not sent yet, and refused until they are: `reached food`, `reached water`, `reached nest`, `prey in reach`, `attacked`, `step`.

### Things that live

An object with `food` is somewhere to eat, and an animal with a `life` goes there, grows old, dies and is followed by others. So a tank
keeps itself going: light brings the food back, plants grow, bodies are carried off or rot and feed the plants around them, and
two grown ones lay eggs, out of which young ones hatch and grow up.

`"food": {"kind", "refill", "grows"}` on a model that stays put. Each copy has its own.

- `kind` is any word that animals then name. `nectar` is in the flowers of a plant, which are found by their colour. Everything else is on
  all of it: `algae` on water plants, `leaves`, `dead wood` on logs, `small pools` in bromeliads.
- `refill` is the hours of life until it is all there again.
- `grows` is the days until a plant is full-grown. It starts smaller, and shrinks a little where it is eaten. What it needs at full size is kept free.

`"life": {...}` inside `roam`:

| | |
|---|---|
| `eats` | kinds of food, `bodies` for animals that died, and `"NAME eggs"` for the eggs of another animal. Who finds nothing for eight meals starves. Hunters use `hunt` instead |
| `eating`, `meal`, `hungry` | the animation, how many seconds a meal takes, and seconds until the next |
| `days` | the least and most days a real one lives. Without them it doesn't age. Here that goes by in minutes: about 10 for a fly, 20 for a frog or fish, 40 for a large dinosaur, and whoever lives longer there does here too |
| `minutes` | how many minutes one of middling age lives here, if that should differ |
| `dying`, `rolls` | the animation, or how many degrees it rolls over: 172 for beetles and flies, 88 for fish and butterflies |
| `born` | where two grown ones lay their eggs: a kind of food, `"water"` for a shallow place, or the name of an object, such as a nest on dry ground within their zone. Without it they have no young |
| `eggs` | `{"count", "days", "every", "size", "thick", "color", "clear", "hatches"}`: how many at once, days until they hatch and until the next ones, how long one is compared to the grown animal, how thick for its length, its colour, and whether light goes through. `hatches` names another animal of the scene if the young have their own model. A chrysalis is an egg as well |
| `young`, `grown` | how large it hatches (0.05 to 1), and after which part of its life it is full-grown (0.3 if left out). A butterfly comes out with small wings that spread quickly: 0.4 and 0.08 |
| `becomes` | the name of another animal of the scene that it turns into at the end of its days, at the size it has then |
| `most` | how many there can be with their eggs, twice the count if left out. They lay seldom when there are more than at the start, and more often when few are left |
| `dead` | it lies there dead from the start, where the object is, for others to eat |
| `nest`, `carrying` | for ants: the name of the object they live in. They carry pieces of bodies there with this animation |

`"day": 600` at the top of the file is how many seconds a day of the tank takes (3600 if left out). In it light brings food back, plants
grow and bodies rot. Fliers need `"lands": true` to sit on
flowers. Keep hunters few: about 12 flies for 4 frogs that are `hungry` every 400 seconds. The last two of a kind are never hunted.
`node tools/lives.mjs NAME` lets a tank live for two hours in a few minutes and says which kinds die out.
`engine/ANIMALS.md` says how each animal really lives, and what it eats.

### Zones

A tank with different kinds of land or water gets `zones`: a name for each part, with its lowest and highest corner,
such as `"zones": {"sea": [[-8, 0.4, 1], [-4, 1.4, 3]], "beach": [[-4, 1.9, -2], [2, 2.5, 3]], "forest": [...]}`.
Then `"zone": "beach"` takes the place of `within` in `roam`, and of `area` in `scatter`. Give every animal a zone that
suits it and plant each zone with what grows there. With `"prefers": "meadow"` it wanders only in that zone, and goes to
the rest of its own just to eat or to lay eggs: large animals stay in the open, where they can be seen, and still find
the ferns behind the trees. Food and nests have to be within its zone. A hunter only goes after what is in its own zone
or right at its edge, so let two zones overlap a little where hunters and prey should meet, and keep them apart where
they shouldn't.

Walkers can also live together. All of this goes inside `roam`:

- `sleep`: it grows tired, looks for a flat, dry and quiet place, lies down, sleeps and gets up again:
  `"sleep": {"every": 360, "seconds": 120}`. `every` is how many seconds of walking make it tired. Standing counts half, eating
  twice and running three times. `seconds` is how long it then sleeps. Its model needs the animations `lie`, `sleep` and `rise`,
  each starting how the one before ends; other names go in `"animations": ["sit down", "nap", "get up"]`. A model without them
  stands still for as long. A hit, fear or great hunger wakes it earlier.
- `habits`: things it does between trips, each `{"animation", "often", "seconds", "at"}`. `often` is compared with an
  ordinary rest, which is 1. `at` is `"water"`, to walk to a shore and drink, or the name of an object to walk to and
  stop at, such as a carcass or a bush. Without `at` it does it where it stands (graze, call).
- `chase`: `{"prey": [names], "every", "speed", "animation", "stride", "attack", "sight", "seconds", "catches"}`. Now and then
  it runs after the nearest of those it sees, and plays `attack` when it gets there. One that eats does so only when it is
  hungry. `catches` (0.15) is how often a grown one with a life dies when it is caught, young and old ones three times as
  often, but the fewer there are of a kind, the more seldom, and the last one never.
- `flee`: `{"speed", "animation", "stride"}`, how it runs when something comes after it. Without it, a little faster
  than it walks.
- `follows`: the name of the walker it keeps close to and runs away with, as a young one does with its mother.

`stride` is how far one round of the animation carries it, in body lengths.

## What makes it look real

- One clear subject, off centre, with lower things around it and some empty ground.
- Three sizes of everything: a few large, some medium, many small.
- Varied, muted colours from one family, and one small accent.
- Every natural material has `detail`. Nothing natural is perfectly straight, even or evenly spaced.
- Things sit in the ground, not on it, and nothing pokes through the glass.

## Looking at it like an editor

`terrarium-engine --inspect scenes/NAME.json` lists everything that clips, floats, hangs over, is buried or sticks out of
the glass, worst first, as text and then as one line of JSON, and ends. Lengths are in mm (one unit is 100 mm).

`terrarium-engine --live 20 scenes/NAME.json` lets the tank live for 20 days without drawing it and says 40 times how everyone is,
with the `fewest` there ever were of each kind. Use it after changing who eats whom: no kind may die out. With `TERRARIUM_LIFE=30`
in front, life goes 30 times as fast as the animals move, which is quicker. They then eat less often than hunger would ask, and each
meal does for more, so nobody starves because its legs are too slow. Hunters catch less than they really would.

The running preview takes these lines on its input:

| Line | What it does |
|---|---|
| `check`, `check json` | the same list from the picture as it is now, in lines that start with `@check` |
| `grid on`, `grid off` | floor grid, axes, list of problems, and a red outline around everything that is wrong. Animals are followed and looked at again every second |
| `outline all`, `outline off` | a line around everything: blue stone and wood, green plants, yellow animals |
| `pick X Y` | chooses what is at that part of the picture (0 to 1): its outline, name, place, size and arrows. An animal is followed as well. `pick` alone lets go of it |
| `follow X Y` | goes along with the animal at that part of the picture. Beside all animals it returns to the view from before. Alone, it only takes the marks of `pick` away |
| `life` | says how everyone is, as `@life` and JSON: seconds and days of the tank gone by, born, died, eaten, how many are eggs, young, grown, old, dead or not born yet, where eggs and bodies lie, and how much food is left |
| `time 5`, `time 0` | lets everyone age, grow and get hungry 5 times as fast. They still move at their real speed. At 0 everything stands still, except the view |
| `build on`, `build off` | whether what is new in a scene file is shown one thing after the other |
| `build again` | shows once more how the whole scene is put together |

While things get their place there is a line `@build {"step", "of", "name", "copies"}` for each, and `@build {"done":true}`.
