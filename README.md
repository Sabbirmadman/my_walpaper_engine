# Living terrariums

A 3D engine that turns a written description into a living tank: rock, plants, water, light, and animals that walk, swim, eat,
hunt, lay eggs, grow up and die. It is written in Rust with Bevy, with Rapier for the
physics. It runs on Windows and on Macs with Apple Silicon; Linux is meant to work but is not tested yet.

Nothing about a tank is built in. Each one is a single JSON file that Claude, ChatGPT or you can write.

![The dinosaur valley with its waterfall, stream and pond](pictures/dinosaur-valley.jpg)

## The dinosaur valley

| | |
|---|---|
| ![A T. rex and two raptors leave a dead triceratops beside the stream](pictures/t-rex-and-raptors.jpg) | ![A triceratops with its young, a young stegosaurus and two long-necked dinosaurs](pictures/triceratops-with-young.jpg) |
| **T. rex and raptors** at a carcass beside the stream | **Triceratops** with its young |

![A parasaurolophus with its young, and an argentinosaurus](pictures/long-neck-and-duck-bill.jpg)

**Parasaurolophus** with its young, and **argentinosaurus**.

## The rainforest terrarium

![A glass tank with a gnarled tree, a pool and a waterfall, in a living room in the evening](pictures/rainforest.jpg)

| | |
|---|---|
| ![Butterflies on orchids beside the waterfall](pictures/waterfall.jpg) | ![The old tree over moss, orchids and bromeliads](pictures/old-tree.jpg) |
| **Butterflies** at the waterfall | **The old tree** over moss and orchids |

![Dragonflies over the pool, with shrimps and tetras between the stones](pictures/pool-and-dragonflies.jpg)

**Dragonflies** over the pool, with shrimps and tetras between the stones.

## The desert jar

![A small desert in a glass jar](pictures/desert-jar.jpg)

All pictures come straight from the engine, at its highest quality.

## Start it

You need [Rust](https://rustup.rs) and [Node.js](https://nodejs.org) 22.

```
node tools/live.mjs
```

Then open http://localhost:4173. The first start builds the engine and takes a while. A change in a scene shows at once.

## Find your way

| | |
|---|---|
| [engine/SCENES.md](engine/SCENES.md) | How a tank is written |
| [engine/scenes](engine/scenes) | The tanks in the pictures |
| [engine/SPEED.md](engine/SPEED.md) | How the engine stays light |
| [engine/ANIMALS.md](engine/ANIMALS.md), [engine/DINOSAURS.md](engine/DINOSAURS.md) | How the animals really live |
| [engine/PLAN.md](engine/PLAN.md) | What is done and what is missing |
| [app](app) | The page, the gallery, and the tools for Claude and ChatGPT |

## Known faults

- Large dinosaurs stretch the grass around them sideways.
- A dinosaur that leaves its range is set back into it instead of walking home.
- Young dinosaurs have the skin and the walk of the grown ones.

## Credits

Most animals are changed versions of models by other artists. Their names and licences are in
[CREDITS.txt](art/creatures/found/ready/CREDITS.txt).
