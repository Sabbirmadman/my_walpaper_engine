# Frog kit: one skeleton with its movements for any frog

`frog_kit.py` gives a frog a skeleton of 85 bones and five movements: `idle` (sitting, breathing, blinking), `walk`, `hop`,
`swim` and `hunt` (catches prey with its tongue, wipes its mouth and swallows; played once). The feet are placed first and the legs follow, so the same movements suit long and short legs, and a foot on the ground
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
- `tongue` is how far the tongue stretches when it shoots out: 1.15 for true tree frogs, which throw themselves forward instead,
  and 1.7 for the red-eyed family.
- The mouth is made by `frog_mouth.py`: the head is sculpted with the jaw open, then closed, so the lips are separate skin.
- It takes about two minutes.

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

Such a frog keeps its mouth shut, also in `hunt`, because most models have none. The frog grown from measurements has one.

Best is a model with legs a little spread, toes apart and eyeballs as pieces of their own. Eyes that are part of the skin can't
turn or blink; they only sink a little.

## Use in the engine

- The clips stay in place and the engine moves the frog. `walk` needs the speed that the script prints (for the tree frog
  1.18 body lengths in 1.2 s); at another speed the feet slide.
- `hop`: the engine must hold the frog still from 0 to 25 % and from 75 to 100 % of the clip, and carry it through the air in
  between.
- `hunt` starts and ends in the first pose of `idle`. The prey must be where the script prints it, 1.125 s after the start, and from
  then on it hangs on the bone `Tongue5`, just under the tip. Hide it at 1.21 s, before the mouth closes.
- `longest reach` near 1 means that a leg is stretched fully. That is right in `hop` and `swim`.

## Where the walk comes from

It was measured frame by frame from films of real walking frogs by Henry Astley, Caleb Reynaga and Emanuel Azizi on Wikimedia
Commons. The numbers are at the top of `frog_kit.py`.

The hunt follows high-speed pictures of a green tree frog in K. Nishikawa, "Neuromuscular control of prey capture in frogs"
(Phil. Trans. R. Soc. B 354, 1999), played about half as fast.
