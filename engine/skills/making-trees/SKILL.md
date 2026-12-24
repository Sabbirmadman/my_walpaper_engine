---
name: making-trees
description: How to make a realistic, light tree, palm, fern, bush or other leafy plant for a tank, with Blender scripts. Read it before making or changing any tree or plant model, so that it looks like the others, stays light, has a solid trunk and has leaves that move in the breeze.
---

# Making trees and other leafy plants

Every tree is made by a script in Blender, from scratch: a round trunk, and whole leaves that are each ONE thin bent strip
with the fine parts painted on and cut out. Don't model leaflets one by one, and don't use downloaded trees unless the person
asks for them. This needs Blender on the computer. Without it, use the plants that are there (`find_assets`).

Look first whether the plant is there already. In `scripts/plants.py`: tree fern, araucaria (monkey puzzle), feather palm, cycad, horsetails,
low ferns and mossy dead logs. In `scripts/tank_plants.py`: big tree fern with a thick, shaggy
trunk, tall horsetails, fiddleheads, driftwood and a red fern. `scripts/nests.py` makes dinosaur nests.

## Making one

    OUT=/some/new/folder blender -b --factory-startup --python-exit-code 3 -P scripts/make_grove.py -- tree_fern araucaria

- Always set `OUT` to a new folder. Without it, the files are written beside the scripts.
- `--factory-startup -b` keeps it away from a Blender that somebody has open.
- A tree takes some seconds to about a minute. Several can be made at the same time.
- For a new tree, add a function to `scripts/plants.py`, starting from the one that is most like it, and call it by its name.

| Script | What it is |
|---|---|
| `make_grove.py` | run this one |
| `plants.py`, `tank_plants.py` | one function for each plant, returning its picture and its parts a, b, c |
| `grove_kit.py` | shared tools: `Picture` (painting), `Part` (`tube`, `strip`, `build`), `save` |
| `pond_kit.py` | noise, curves and colour helpers that they all need |

## The steps

1. **Photos first.** Look at 5 to 12 photos of the real plant: whole, crown, trunk, one leaf. Compare height with width, how many
   leaves, their angle, how old ones hang, bark and colour. They are only looked at, and never go into a file.
   `references/photos.md` has those used so far.
2. **Paint one picture of 512 x 512** with formulas (`Picture.paint`). Each kind of piece has its own rectangle: living leaf, dead
   leaf, trunk, stubs. The same formula gives the height, and from that comes the normal picture.
3. **Trunk:** `tube(..., wood=True)` along a slightly bent line, 8 to 10 sides, thicker at the foot, a little uneven. It starts
   0.02 under the ground.
4. **Leaves:** one `strip` for a whole leaf, about 6 steps long and 2 to 4 across. `sag` makes its edges hang, so that it isn't
   flat. A branch with needles or scales is two crossed strips.
5. **Placing:** turn each leaf 137.5 degrees from the last, as plants do. Old ones low and flat, young ones steep, some dead ones
   hanging below. Vary length, bend, twist, side and angle a little.
6. **Joining the flat leaf to the round trunk:** `root=(direction, colour), blend=.24` lets the light and the colour of the first
   part of a leaf go over into the trunk's. The painted stalk is wider and brown at its foot.
7. **Shade and tint** go into the vertex colours (`COLOR_0`): darker inside the crown, and a slightly different green for each leaf.
   Without them it looks like plastic, so never drop them.
8. **Green:** set `Picture.green` near the plants that are there, about RGB 80, 118, 42. A brighter green looks like a cartoon.
9. **Simpler copies** for further away (`a-1`, `a-2`) are made by the same function with fewer leaves and steps. Each carries a
   `loss`, from which the engine works out when to change over. A model without them gets some from the engine by itself, but
   those change over later, so make them for what stands in a scene many times.

## So that the leaves move and the trunk holds

The leaves move a little in the breeze, and give way when an animal, a stone or a drop touches them. The engine does this on
the graphics card for every leaf by itself, so put no animation into the file. It only works if the model is put together right:

- **Wood and leaves are two materials in one mesh, and wood comes first.** Wood is solid (`tube(..., wood=True)`): it doesn't move,
  and animals can't walk through it. All the rest is leaves, cut out and double sided. The kit sorts this out from `wood`.
- **Mark only the trunk, stubs and thick branches as wood.** Thin canes, stalks and rolled young leaves should move.
- **Each leaf is a piece of its own**, whose corners don't hang together with any other leaf. The engine finds the leaves that way,
  and turns each about the place where it is held.
- **The first corners of a leaf lie on or just inside the wood.** Otherwise it seems to hang in the air when it moves.
- **Give a leaf at least 3 steps** along its length, also in the simpler copies where it can be seen, or it can't bend.

## Rules

- 1 unit is 10 cm. The origin is on the ground, at the foot. Tree fern 1.2 to 1.8 high, araucaria 2 to 2.8, feather palm 1.8 to 2.9, cycad 0.4 to 0.8.
- Up to 3,000 triangles for a tree and 1,200 for a small plant. One 512 picture for colour and one for normals in each file.
- Cut out with `alphaMode` MASK at 0.4, never half see-through. Large empty rims around a painted leaf cost more than triangles,
  so fill the rectangle well.
- Three parts (a, b, c) that really differ in height, lean and number of leaves, so that a group doesn't look copied.
- No leaf goes into the ground; `strip` lifts what would.
- Fallen wood is thinner than the trunks around it, and shorter than those trees are high.

## Before it is done

When it takes the place of a plant that is there already, keep the file's name, the names of its parts and their size, or scenes
break. Measure both in a tank: fewer triangles don't always make it faster. Show the person both pictures before replacing it.

1. Compare it with the photos, then look at it in the engine from far, near and low, beside plants that are there already.
2. Check the file: two materials with the wood first (one if it has no trunk), the triangles, `loss` on each simpler copy.
3. Put it in `assets/`, say in `assets/models.json` what it is, and look at its gallery picture: it must not be empty.
4. If anything came from somebody else, write down the licence.

Tested on 2026-12-24 with Blender 5.1.2 on Windows: tree fern, araucaria and cycad, which look the same in the engine with wood
and leaves apart as before in one piece. The other four files build as well.
