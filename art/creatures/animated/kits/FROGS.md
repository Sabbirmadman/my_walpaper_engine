# Frog kit: one skeleton with its movements for any frog

`frog_kit.py` gives a frog a skeleton of 78 bones and four movements: `idle` (sitting, breathing, blinking), `walk`, `hop` and
`swim`. The feet are placed first and the legs follow, so the same movements suit long and short legs, and a foot on the ground
does not slide. Each frog's own skin is measured, so that its belly just touches the ground when it sits.

There are two ways to make a frog. Both write a `.glb` for the engine and a `.blend`.

## 1. Grow one from measurements

The best looking way, because skin, colours, eyes and eyelids are made to fit. `../frog.py` (European tree frog) and
`try_frogs.py` (red-eyed tree frog) are the examples to copy.

```python
from frog_body import TREE_FROG
from frog_kit import grow, save
from frog_skin import TREE_FROG_SKIN

FROG = {**TREE_FROG, 'name': 'Grey tree frog', 'thigh': .43, 'shin': .43, 'eye_size': .050}
SKIN = {**TREE_FROG_SKIN, 'back': (128, 130, 118), 'back_dark': (74, 78, 70), 'back_light': (160, 162, 148), 'spots': .8}
grow('grey_frog', FROG, SKIN, length=.40)
save('F:/.../animated/grey_frog')
```

- Measurements are parts of the body length, snout to vent = 1. Take them from photographs, from above and from the side.
  `frog_body.TREE_FROG` explains each one. The legs are given as lengths: thigh, shin, tarsus, upper_arm, forearm.
- Colours are 0-255 as seen in a photograph. `frog_skin.RED_EYED_SKIN` shows the extra ones: bars on the flanks and
  thighs, no dark stripe, an upright pupil.
- `length` is the size of the body in the scene.
- It takes about a minute and a half.

## 2. Fit one that was modelled elsewhere

For a downloaded `.blend` or `.glb`. It takes about half a minute.

1. Measure it: `D:/blender/blender.exe --background --factory-startup --python animated/kits/measure.py -- model.glb pictures 0 0.4`
   The last two numbers are how far to turn it so that it faces -Y, and its length. Give the same two to `fit`.
2. Read these places off the pictures (x sideways, y towards the tail, z up; its own left side, x > 0). A full example is in
   `try_frogs.py`.

| Name | What |
|---|---|
| `snout`, `vent` | (y, z) of both ends of the body |
| `neck`, `middle` | (y, z) where the head turns, and the middle of the belly's height. Optional |
| `width`, `height` | half the width and half the height of the body where it is widest |
| `leg` | (x, y, z) of hip, knee, heel, and where the foot begins |
| `arm` | shoulder, elbow, wrist |
| `toes`, `fingers` | for each one (where it leaves the palm, its tip), from the inside to the outside: 5 toes, 4 fingers |
| `eye`, `eye_size` | middle of the eyeball and its radius |

3. `fit('name', 'model.glb', POINTS, length=.4, spin=0)`, then `save(...)`.

Best is a model with legs a little spread, toes apart and eyeballs as pieces of their own. Eyes that are part of the skin can't
turn or blink; they only sink a little.

## Use in the engine

- The clips stay in place and the engine moves the frog. `walk` needs the speed that the script prints (for the tree frog
  1.18 body lengths in 1.2 s); at another speed the feet slide.
- `hop`: the engine must hold the frog still from 0 to 25 % and from 75 to 100 % of the clip, and carry it through the air in
  between.
- `longest reach` near 1 means that a leg is stretched fully. That is right in `hop` and `swim`.

## Where the walk comes from

It was measured frame by frame from films of real walking frogs by Henry Astley, Caleb Reynaga and Emanuel Azizi on Wikimedia
Commons. The numbers are at the top of `frog_kit.py`.
