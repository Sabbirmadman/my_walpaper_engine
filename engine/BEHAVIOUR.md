# How animals behave: the plan

One system for every animal, from ants to dinosaurs. The engine knows **needs, senses, groups and families**, and never a
species. What an animal is like is written down beside its model and in the scene, by a person, Claude, ChatGPT or any
other agent. Facts about real animals are in `ANIMALS.md` (forest) and `DINOSAURS.md`.

Part 1 is built. The rest is a plan, so names may still change until each part is there. `SCENES.md` always says what works now.

## Plug and play

1. **The model brings its behaviour along.** `models.json` already says what an animal is and which animation does what. Its
   ordinary behaviour goes there too. A scene then needs only the name of the file and how many.
2. **The scene changes what it wants**, for one kind or one animal: hungrier, braver, a mother of those two.
3. **Everything has a sensible default.** Without a drinking animation it doesn't drink. Without others of its kind it lives alone.
4. **Mistakes are explained in words**, as they are now, so an agent can correct itself without knowing the code.
5. **Agents can check their work**: `check_life` lets days go by in minutes and says who ate, died, was born, was held up and
   which need was never met.

## What an animal has

```json
"behaviour": {
  "needs": {
    "food":  {"from": ["leaves"], "every": 90,  "do": "eat",   "seconds": [20, 40]},
    "water": {"from": ["water"],  "every": 180, "do": "drink", "seconds": [4, 8]},
    "rest":  {"every": 300, "do": "idle", "seconds": [60, 120]}
  },
  "group":  {"with": ["stegosaurus"], "near": 2, "as": "herd"},
  "family": {"nest": "nest", "guards": 1.5, "young stay": 0.5, "grown after": 20},
  "fears":  {"of": ["trex", "raptor"], "within": 3, "do": "face", "young": "hide behind"},
  "hunts":  {"prey": ["pachy"], "every": 300, "how": "rush", "seconds": [2, 4], "catches": 0.1},
  "awake":  "day"
}
```

- **Needs** go from 0 to 1. The largest one decides, and fear comes before all. It finishes what it began unless something
  much more urgent comes up, so it never wavers between two things. This is what ends aimless walking: *every trip has a reason*.
- **Senses**: how far it sees, whether something is hidden behind a stone, and alarm that spreads. One startled animal startles
  those near it a moment later.
- **Groups**: `herd` (grazes together, young in the middle), `pack` or `mob` (comes to the same prey), `school` and `swarm`
  (keeps its distance and direction), `pair`, or none. The leader moves on, the others follow in their own time.
- **Families**: nest, eggs, guarding, young that follow, hide behind a parent and grow up. The young then join a group of their own.
- **Meeting others** is one table: flee, face, hide, freeze, chase away, ignore. A grown Triceratops faces a hunter, its young run
  behind it, a frog freezes, a fly takes off.
- **Life** stays as it is: age, death, bodies that feed others, births where there is enough food.

What the scene can say today keeps working and becomes the first settings of this: `habits` are needs, `hunt` and `chase` are two
ways to hunt, `follows` is a family of two, and `flee` is one answer to a fear.

## Parts, in this order

| # | Part | Done when |
|---|---|---|
| 1 | **Ways around things** (`ways.rs`), built | Eggs, stones, walls and slopes no longer hold up walkers and frogs. At a carcass they still crowd each other, until part 6 |
| 2 | **Needs** decide, in one place, for walkers, hoppers, swimmers and fliers | Every trip has a reason that can be read out |
| 3 | **Senses and fear** | A charge startles those near it. They run 4 to 8 s, look back and return after 30 to 60 s |
| 4 | **Groups** | A herd stays together around nests and stones, tetras swim as a school |
| 5 | **Families and nests** | Parents visit and guard, young stay near, hatch and grow up |
| 6 | **Hunting for all**: rush, ambush, tongue, pounce, catch in the air, and feeding on a carcass in turns | Most hunts fail, only one charge at a time, 60 s of calm after it |
| 7 | **Behaviour beside each model**, and tools to read, set and check it | An agent that never saw the project adds a new animal with it |
| 8 | **Day and night**, sleep and hiding places | Half the forest wakes when the other half sleeps |

Parts 2 to 6 react through the one trigger system that `CLAUDE.md` asks for: physics and needs say what happened, and animations,
sounds and ragdolls answer. Part 2 waits for it, or is built together with it.

## The dinosaur tank with it

From `DINOSAURS.md`, all of it as settings and none of it in the code:

| | Group | Family | When a hunter charges | Feeds on |
|---|---|---|---|---|
| T. rex | alone | visits its nest | | carcass, now and then a hunt |
| Velociraptor | mob of 2 or 3 | visits its nest | jumps back from the T. rex | scraps while the T. rex rests, small prey |
| Triceratops | alone, the young together | parent within one length of the nest | faces it, young behind | ferns, cycads |
| Stegosaurus | alone or a few | visits its nest | turns its back and swings its tail | ferns, horsetails |
| Pachycephalosaurus | small herd, bumps heads | visits its nest | first to look up and run | low plants |
| Argentinosaurus | herd | does not guard; young go off together | keeps walking | tree crowns |

## Still missing for that

- Animations: tail swing, bumping heads, lying down, hatching, and a calm look around with a raised head.
- Food on the dinosaur plants (`food` in the scene), and a `life` for the dinosaurs.
- A large body that died has to be an obstacle. For now others can walk over it.
