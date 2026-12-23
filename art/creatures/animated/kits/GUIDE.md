# Skeleton kits: the starting point for a new animal

Skeletons with their movements, made to be put on other models. You mark a few places on the new model. The kit then
places the bones, attaches the skin to them and writes a `.glb` with the movements for the engine.

| Kit | For | Movements |
|---|---|---|
| `fish_kit.py` | any fish | `swim`, `idle` (hovering), `dart` (fleeing) |
| `wings_kit.py`, style `butterfly` | butterflies, moths | `fly`, `rest`, `land` (played once) |
| `wings_kit.py`, style `dragonfly` | dragonflies | `fly`, `hover`, `rest` |
| `frog_kit.py`, see [FROGS.md](FROGS.md) | any frog: grown from measurements, or fitted to a model | `idle`, `walk`, `hop`, `swim`, `hunt` |

The rest of this page is about fish and winged insects. Frogs have their own page, `FROGS.md`.

Fish styles: `schooling` (tetra), `slender` (loach), `deep` (angelfish), `flowing` (guppy, betta).

The neon tetra (`../fish.py`), the monarch (`../butterfly.py`) and the emperor dragonfly (`../dragonfly.py`) are made with these
kits and are the best examples to copy.

## Making a new animal

1. **Measure it.** This draws the model over a grid with numbers, from the side, above and front:

   ```
   D:/blender/blender.exe --background --factory-startup --python animated/kits/measure.py -- source/guppy.blend measured 0 0.3
   ```

   The last two numbers are how far to turn it so that it faces -Y (its head must be on the left in the side view), and its
   length. Use the same two in step 2.

2. **Write down the places** in a small script, for example `animated/guppy.py`:

   ```python
   import os, sys
   sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), 'kits'))
   from fish_kit import *

   POINTS = {                                   # (y, z) on the middle line, (x, y, z) for paired fins, left side
       'snout': (-.15, .0),
       'gill': {'y': -.08, 'z': .0, 'height': .013},          # height: half the height of the gill cover
       'jaw': {'hinge': (-.135, -.012), 'chin': (-.148, -.004), 'lips': (-.149, .0), 'corner': (-.139, -.008)},
       'tail': {'base_top': (.06, .012), 'base_low': (.06, -.012), 'tip_top': (.15, .05), 'tip_low': (.15, -.05)},
       'median': {                              # fins on the back, and with 'up': False on the belly
           'dorsal': {'front': (-.01, .03), 'back': (.03, .025), 'tip_front': (.02, .07), 'tip_back': (.05, .04)},
           'anal': {'front': (.0, -.03), 'back': (.03, -.02), 'tip_front': (.02, -.05), 'tip_back': (.04, -.03), 'up': False}},
       'pectoral': {'front': (.014, -.07, -.015), 'back': (.013, -.065, -.02), 'tip_front': (.04, -.04, -.01), 'tip_back': (.03, -.05, -.025)},
   }
   Fish(Animal('guppy', source=os.path.join(HERE, '..', 'source', 'guppy.blend'), length=.3), POINTS, style='flowing').finish()
   ```

   Only `snout`, `gill` (its `y`) and `tail` are needed. Leave out what the animal hasn't got. For insects, copy `points()`
   from `../dragonfly.py`: wing hinges and tips, neck, waist and tail end, and four points for each leg.

3. **Run it** like any script here. It prints what it found:
   - `NOTHING FOUND for ...`: that fin or limb is not where its points say. Measure again.
   - `loop gap` should be almost 0.
   - `edges stretch` shows the worst stretch of the skin and where. The tetra and monarch reach 2 to 4. Look closely above 5
     (the dragonfly's 10 is a tiny fold inside its bent knees).
   - Hard parts such as an insect's chest must not bend: `weights()` in `../dragonfly.py` shows how to keep them stiff.
   - Insects: add `-- check` for wings that cut through something and feet that slide. A line of `{}` means no cuts.

4. **Look at it**, from the side, above and front, before it is used.

The colours of the tetra, monarch and dragonfly are made stronger by `../colours.py` (`RULES`), so that they stand out in the terrarium.
Add a line there for a new animal and call `boost_all('name')` before `finish()`.

Settings can be changed one by one: `Fish(..., style='flowing', flow=2.0, seconds=4.0)`. They are explained at `STYLES` in
`fish_kit.py`. For dragonflies, `beats=10` is the number of wing beats a second. Real ones make 30 to 40, but on a
60-frame screen that only flickers.

`swim` and `fly` print the speed that suits them. The engine moves the animal, so it should use about that speed.

## What makes a model easy

- Fins, wings, legs and eyes as separate pieces, or all fused into one skin. Both work; separate pieces give cleaner edges.
- Wings spread flat, legs standing, fins open, mouth shut, body straight.
- Enough points along the body to bend it. Skin that is a few large flat faces will crease.

## What these kits are not for

Beetles (hard wing covers), birds, snails, and fish that swim with their side fins only (rays, seahorses) need their
own movements. The eyes of fish and insects don't move on their own.

## The examples folder

`examples/` holds trials, not finished animals: the tetra pulled into three other fish shapes (`try_fishes.py`), to
show that the fish kit works on other shapes, and two frogs made with the frog kit (`try_frogs.py`).
