# Free animals found on the web

Searched 23-24 December 2026. Nothing has been bought. The user downloads the files from their own Sketchfab account.
The budget is zero, so every recommendation here is free. All are on Sketchfab, which offers GLB for each one.

**CC0** means free for anything, no credit needed. **CC-BY** means free for anything, including a published or sold app, as long as the author is credited.

## Short answer

| Animal | What to do |
|---|---|
| Frog | None. The user saw the Japanese Tree Frog and rejected it |
| Shrimp, ant, fly, spider, beetle, worm | Done: use the matched and animated files in `found/ready/` |
| Gecko, snail | Keep our own bodies: nothing free is better. They still need animation |
| Fish, butterfly | Keep our own, already animated |

Shop screenshots should not be put on our animals: those pictures belong to the sellers, and the app may be published.
The CC0 scans give the same thing legally. They are photographed from real animals, and their skin may be copied onto our bodies.

## Ready to use: `found/ready/`

Six animals, all brought to one standard so that they match each other, our own animals and the plants. The user asked for boosted colours that stand out, so they are bright and strongly coloured. Pictures: `found/ready/all-animals.jpg` (with our own animals) and `found/ready/muted-and-boosted.jpg` (the first, duller version above the present one).

Shared by all: 1 unit = 10 cm, facing +Z in glTF, one skeleton, every clip moves every bone, no Draco, skins of 2048 at most, no metal, no baked light. The clips stay in place: the engine moves the animal.

| File | Length | Triangles | Bones | Size | Clips that loop (seconds) | Played once (seconds) |
|---|---|---|---|---|---|---|
| `ant.glb` | 0.13 | 22,000 | 53 | 5.5 MB | walk 2.5, carry 2.5, idle 3.33, dig 1.04 | grab 2.5, bite 2.08, eat 3.33, drink 3.33, jump 2.5 |
| `beetle.glb` | 0.27 | 60,000 | 111 | 12.0 MB | idle 6, walk 1, run 1, groom 4, eat 4, fly 2 | takeoff 2.5, land 2.5 |
| `fly.glb` | 0.12 | 12,200 | 23 | 6.4 MB | idle 4, walk 0.6, groom 4, fly 1 | |
| `shrimp.glb` | 0.34 with claws | 48,000 | 59 | 5.5 MB | swim 2, idle 6 | |
| `spider.glb` | 0.35 with legs | 50,700 | 109 | 6.1 MB | walk 1.67, walk_fast 0.5, run 0.33, walk_back 1.67, idle 4 | |
| `worm.glb` | 0.25 | 34,200 | 13 | 2.3 MB | crawl 3.58, idle 4.96 | |

Speed that suits each clip at scale 1, in units a second (multiply by the object's scale):

- fly: walk 0.061
- beetle: walk 0.11, run 0.31
- spider: walk 0.11, walk_back 0.11 backwards, walk_fast about 0.43, run about 0.5
- worm: crawl 0.011
- ant: no clear value. Its feet barely leave the ground in the original clip. Start at 0.05 and judge by eye.

`found/ready/` also holds **our own gecko and snail with boosted colours** (`gecko.glb`, `snail.glb`, picture `gecko-and-snail.jpg`). They are copies of `export/` in which only the colour pictures changed (`boost.py`). They have a skeleton but no movements yet, so use these copies when animating them.

Worth knowing:

- **Beetle:** takeoff rises 0.11 units inside the clip, fly stays at that height, and land comes down again. Don't add that height a second time.
- **Fly:** in `fly` the legs hang 0.024 units below the origin. 10 wing beats a second.
- **Ant:** `carry` is the walk with the jaws held as in `grab`. Nothing is in its jaws yet. `dig` reaches below the ground on purpose.
- **Shrimp:** the origin is in the middle of the body. It shows the claws in front and the legs trailing.
- **Not tried in the engine yet.** Everything was checked in Blender only.

What was changed: the ant got an orange-brown skin with bands (it was flat black) and lost an orange ball; the fly lost its marble plate; the shrimp lost its colour cube, got a normal material, and has a fifth of its triangles; the beetle went from 14 metal materials to 2 without metal; the worm is golden instead of white; the spider has rounder legs and an idle clip made here. Fly and shrimp had no skeleton, so theirs and all their clips were made here.

To build them again: `make_ready.py -- <animal>`, then for the fly and shrimp `animate.py -- <animal>` (both in `found/`, run with hidden Blender).

**Credits:** the texts in `found/ready/CREDITS.txt` must appear in the app if it is published. Only the shrimp is free of that.

## The original downloads, checked in Blender

All six opened without errors, and every clip was played.

| File in `found/` | Triangles | Bones | Real clips | Faces (glTF) |
|---|---|---|---|---|
| `shrimp/shrimp.glb` | 221,875 and a colour cube | none | none | -X |
| `ant/ant.glb` | 47,868 | 53 | 16, among them Walk 2.5, idle 3.33 | see `make_ready.py` |
| `fly/fly.glb` | 12,521 with the plate | none | none | +Z |
| `spider/spider.glb` | 8,458 | 109 | walk 1.65, fast 0.5, run 0.32, backward 1.65, turn left and right 3.12, one empty | -Z |
| `beetle/beetle.glb` | 91,988 | 111 | idle 6, walk 1, run 1, groom 4, feed 4, take-off 2.5, fly 2, land 2.5 | +Z |
| `worm/worm.glb` | 5,704 | 13 | walk 3.58, stand 4.96 | +X |

- **Spider:** the turning clips move the animal by about four body lengths, so they were left out.
- **Beetle:** its feed clip left the wings open after another clip. Fixed in the ready version.

## How far each one was checked

- Licence, triangles, textures and size come from Sketchfab's own data for each model; clip names and lengths from its 3D viewer.
- "Seen moving" means I watched it in the viewer. "Seen still" means only a still view or the preview picture.
- Scale, facing, skeleton quality and whether clips loop can only be checked after downloading.
- Sizes are for Sketchfab's GLB. The "k" figures are thousands of triangles.
- The CC0 animals by ffish.asia have one long clip called `Animation`. It has to be cut into walk, idle and so on.

## Gecko

Ours is a gold dust day gecko with a working mouth and tongue, but no animation yet.

| Model | Licence | Triangles | Clips (seconds) | Textures, size |
|---|---|---|---|---|
| [Leopard Gecko Game-Ready](https://sketchfab.com/3d-models/9547d01197f346938259283ddb6d0903) by WildMesh | CC-BY | 84k | Idle 2.88, Tongue stretch 1.83 | 4096, 40.2 MB |
| [Japanese Gecko scan](https://sketchfab.com/3d-models/f6d71f41fb80426f80f9e54758123635) by ffish.asia | CC0 | 262k | none | 4096, 20.8 MB |
| [Lizard](https://sketchfab.com/3d-models/2405fa5c4338474ebb646a21aaf81f2d) by Froggreen | CC-BY | 7k | attack 1.6, idle 1.6, walk 1.63 | 2048, 15.1 MB |

- **Leopard Gecko:** the only good free gecko with a moving mouth and tongue. Idle seen moving. Eyes and smile are slightly cartoon-like, there is no walk, and it is heavy.
- **Japanese Gecko scan:** real skin, legs spread in a natural pose. No skeleton, and the mouth is probably closed (not checked). Good reference for skin and proportions.
- **Lizard:** has walk and attack, but looks like a tuatara, not a gecko. Seen still.

**Recommendation: keep our gecko and animate it.** Its mouth already opens and it looks better than the free ones. The scan is worth having as a skin reference.

## Tree frog

| Model | Licence | Triangles | Clips (seconds) | Textures, size |
|---|---|---|---|---|
| [Japanese Tree Frog](https://sketchfab.com/3d-models/eaab4311b5ee4d16b5235ff30c8ba1a1) by ffish.asia | CC0 | 19k | `Animation` 15.17 | 2048, 4.6 MB |
| [Schlegel's Green Tree Frog](https://sketchfab.com/3d-models/218caec043db49d4b41855ab7e92765d) by ffish.asia | CC0 | 16k | `Animation` 10.38 | 2048, 3.7 MB |
| [Japanese Mountain Brown Frog](https://sketchfab.com/3d-models/f67a3fc6513f43559ba4e8ca1201391e) by ffish.asia | CC0 | 23k | `Animation` 10.38 | 2048, 4.2 MB |

- **Japanese Tree Frog:** seen moving. Real skin, the mouth opens and is pink inside, the legs bend cleanly, and it blinks. The preview picture shows the tongue out, catching prey.
- **Schlegel's:** seen moving. Bright green, with a clean walk and long leg stretches. Closest in colour to ours.
- **Mountain Brown Frog:** the author describes it as showing how the frog swims. Useful as a source of swimming motion. Seen still.

**Recommendation: none.** The user looked at the Japanese Tree Frog on 24 December 2026 and does not want it used. The other two are by the same author in the same style, so they are off the download list as well.

## Snail

| Model | Licence | Triangles | Clips | Textures, size |
|---|---|---|---|---|
| [Snail](https://sketchfab.com/3d-models/dbf11eaef4574ad8ad8b1b3e57d33bf9) by Jungle Jim | CC-BY | 50k | none | 2048, 3.2 MB |
| [Snail in the Water](https://sketchfab.com/3d-models/28f1adcb72c140e29300d1dfe9cff8fd) by Rafael Rodrigues | CC-BY | 36k | none | 4096, 86.2 MB |

- **Jungle Jim's snail:** very good wet body and shell, small file. Only the long eye stalks are visible, without the lower feelers.
- **Snail in the Water:** looks good, but very heavy and comes with a scene around it.

**Recommendation: keep our snail and animate the crawl.** I found no free, realistic, animated snail with a trustworthy origin. Jungle Jim's could be a second kind later.

## Ant

| Model | Licence | Triangles | Clips (seconds) | Textures, size |
|---|---|---|---|---|
| [Game-Ready Worker Ant](https://sketchfab.com/3d-models/b48893d316cc4b2f98ec1d1e37027e6a) by Msassasa | CC-BY | 48k | 16: Walk 2.5, idle 3.33, grab 2.5, bite 2.08, dig 1.04, eat 3.33, drink 3.33, Jump 2.5 and more | 1024, 3.1 MB |
| [Ant Walking](https://sketchfab.com/3d-models/97e9841cd8e34c60bd1e63737fa011eb) by majidakbarimoganjogi | CC-BY | 14k | Take 001 3.33 | 4096, 6.0 MB |

- **Worker Ant:** realistic, small file, seen moving. No clip named "carry", but `grab` and `Walk` can be combined. For an ant colony the triangles must be cut a lot.
- **Caution:** the same uploader also posts models that look taken from games. Nothing points to that for the ant, and they offer its Blender file, but its origin is not proven.
- **Ant Walking:** lighter, with one walk clip only. The fallback if the origin worries us. Seen still.

**Recommendation: Worker Ant.** Ask the uploader about its origin before the app is published.

## Fly

| Model | Licence | Triangles | Clips | Textures, size |
|---|---|---|---|---|
| [Housefly](https://sketchfab.com/3d-models/5fe7cbd25f9a446d8bae005893d010dd) by Schmoldt5000 | CC-BY | 13k | none | 2048, 17.1 MB |
| [Musca domestica](https://sketchfab.com/3d-models/157900941156422fbd9dcdfc38a3be19) by Digital Archive of Natural History | CC0 | 97k | none | 4096, 18.2 MB |

- **Housefly:** very good looking, clean see-through wings, light. Seen still.
- **Musca domestica:** a scan of a real fly. Wings and legs are rougher and it is heavy. Seen still.

**Recommendation: Housefly by Schmoldt5000.** I found no good free animated fly. Fast wings and a simple walk are easy to add.

## Freshwater shrimp

| Model | Licence | Triangles | Clips (seconds) | Textures, size |
|---|---|---|---|---|
| [Flat-tailed Freshwater Shrimp](https://sketchfab.com/3d-models/097bfa2ffe1c4bc59bdab22c4203991b) by ffish.asia | CC0 | 222k | none | 4096, 20.0 MB |
| [Macrobrachium rosenbergii](https://sketchfab.com/3d-models/fbeca11a9b524df0b43f341d4152cc69) by BlueMesh | CC-BY | 56k | Idle 10.42 | 4096, 31.2 MB |
| [Mysis Shrimp V1](https://sketchfab.com/3d-models/1bafcc23798f4ff9ac838e58aab111ad) by ucdavisterc | CC-BY | 91k | eat 5.33, idle 2.67 and 5.33, walk 2.13, walk start 3.33, walk end | 2048, 8.4 MB |

- **Flat-tailed Shrimp:** a real freshwater shrimp with short claws, the right kind for the tank. Needs fewer triangles and a skeleton. Seen still.
- **Macrobrachium:** beautiful and animated, but a big prawn with long claws, and it has no swim. Only a close-up was seen.
- **Mysis:** the most clips, but it looks flat and dark.

**Recommendation: Flat-tailed Shrimp.** We have no shrimp yet, so this replaces the body GPT would have made.

## Small fish

| Model | Licence | Triangles | Clips (seconds) | Textures, size |
|---|---|---|---|---|
| [Rice Fish (medaka)](https://sketchfab.com/3d-models/2505f19d127044b0b304ace799b4cd3b) by ffish.asia | CC0 | 10k | `Animation` 7.04 | 2048, 2.9 MB |
| [Neon Tetra](https://sketchfab.com/3d-models/2fabf5db754746b7b81ebfa0bbe99161) by BlueMesh | CC-BY | 1.5k | one, 4.0 | 1024, 1.8 MB |
| [Guppy, female](https://sketchfab.com/3d-models/feab250d4ab544de8eb7fda9fc1c2978) by Nestaeric | CC-BY | 7k | swim 4.0, swim 5.5 | 2048, 16.6 MB |

- **Medaka:** seen moving. A real small fish with real scales. The movement I saw was slight.
- **Neon Tetra:** pretty, but too simple up close, and ours is better.
- **Guppy:** seen still.

**Recommendation: keep our neon tetra**, and add the medaka if a second kind of fish is wanted.

## Butterfly

| Model | Licence | Triangles | Clips (seconds) | Textures, size |
|---|---|---|---|---|
| [Monarch Butterfly](https://sketchfab.com/3d-models/9682aebc9f93491b9cf1d0b2f021a87f) by Animal Animator | CC-BY | 36k | Flight loop 0.53, Perched idle 6.0, Takeoff 0.68, Landing 1.4, in-place versions, wings spread pose | 4096, 12.6 MB |
| [Small White](https://sketchfab.com/3d-models/e84c4b53815043f4b5c58faf60f93646) by ffish.asia | CC0 | 14k | `Animation` 7.5 | 2048, 3.1 MB |

- **Monarch:** excellent, with a take-off clip that ours lacks. Seen still. The author asks for this credit: "Monarch Butterfly (Danaus plexippus) - Animated", animalanimator.com.
- **Small White:** a real white butterfly, good as a second kind. Seen still.

**Recommendation: keep our monarch**, which already flies, rests and lands. This Monarch is the best replacement if ours disappoints.

## Beetle

| Model | Licence | Triangles | Clips (seconds) | Textures, size |
|---|---|---|---|---|
| [Figeater Beetle](https://sketchfab.com/3d-models/a171973067f84514b260d82b439c108f) by Animal Animator | CC-BY | 92k | Idle 6.0, Walk 1.0, Run 1.0, Groom 4.0, Feed 4.0, Take-off 2.5, Fly 2.0, Land 2.5 | 23 of 2048, 71.9 MB |
| [Japanese Rhinoceros Beetle](https://sketchfab.com/3d-models/5ab766d125cd4e4d943e8907a262a3a7) by ffish.asia | CC0 | 16k | `Animation` 12.46 | 2048, 4.0 MB |

- **Figeater:** green and copper, with every clip we could want. Heavy: triangles and textures must be cut down. Seen still.
- **Rhinoceros Beetle:** real and light, but a large beetle for the tank, with one clip. Seen still.

**Recommendation: Figeater Beetle**, made lighter.

## Worm

| Model | Licence | Triangles | Clips (seconds) | Textures, size |
|---|---|---|---|---|
| [Food Worm](https://sketchfab.com/3d-models/fbb94d18056846a0a6c1a0cd6d142383) by kep | CC-BY | 6k | stand 4.96, walk 3.58 | 1024, 1.4 MB |
| [Animated Worm](https://sketchfab.com/3d-models/ec1c5f1e647049ef9e5cf7b135c8af6d) by DesertDev | CC-BY | 22k | one, 4.98 | none, 1.0 MB |

- **Food Worm:** a pale grub, like a mealworm, not an earthworm. Seen still.
- **Animated Worm:** earthworm shape, but it has no skin at all. Seen still.

**Recommendation: Food Worm** as a grub in the soil. If an earthworm is wanted, use the Animated Worm with a new skin.

## Spider

| Model | Licence | Triangles | Clips (seconds) | Textures, size |
|---|---|---|---|---|
| [Wolf Spider](https://sketchfab.com/3d-models/6392e4cfb64d407182fdad2cea9e0abe) by Dreaming In Alternation 27 | CC-BY | 8k | walk 1.65, run 0.32, fast 0.5, back 1.65, turn left 3.12, turn right 3.12 | 4096, 23.0 MB |
| [Animated Spider](https://sketchfab.com/3d-models/af87017501fc44e39a33c220f2435100) by Shadocks | CC-BY | 21k | attack 1.25, idle 1.25, walk 0.83, run 0.42, die 1.96 and more | 4096, 16.0 MB |

- **Wolf Spider:** realistic stripes, light, good set of walks. The author says it is their own work. No idle or attack, and the page is tagged "noai", meaning it may not be used to train AI. Seen still.
- **Animated Spider:** has attack and idle, but some people report missing clips and broken legs.

**Recommendation: Wolf Spider.**

## Left out, and why

- **Paid:** the best were an animated green gecko by Zacxophone (Fab, from $29.99) and an American green tree frog by Dibia Digital (Superhive, $79, 32 clips).
- **Not for commercial use:** the DigitalLife3D geckos.
- **Probably taken from games or from Microsoft:** ThatMelGuy's beetles, spuma's ant, several "Bee" models, the "Basical snail".
- **No clear right to use:** "The Swallowtail" butterfly says all rights reserved.
- **Unsuitable:** the Tsukushi Snail is CC0 and animated, but the body is dead and shrunken.
- Poly Haven, Smithsonian, Blend Swap, itch.io and Quaternius were not searched one by one.

## Free photos for skins

iNaturalist has CC0 and CC-BY photos of real animals: day gecko 99 CC0 and 177 CC-BY, garden snail 3,334 and 12,599, cherry shrimp 22 and 61, neon tetra 5 and 16, housefly 429 and 1,981. Choose by the licence on each photo, and note the author for CC-BY.

## Files recommended for download

| Animal | File | Source | Licence | Size |
|---|---|---|---|---|
| Shrimp | Flat-tailed Freshwater Shrimp | Sketchfab, ffish.asia | CC0 | 20.0 MB |
| Ant | Game-Ready Worker Ant | Sketchfab, Msassasa | CC-BY | 3.1 MB |
| Fly | Housefly | Sketchfab, Schmoldt5000 | CC-BY | 17.1 MB |
| Spider | Wolf Spider | Sketchfab, Dreaming In Alternation 27 | CC-BY | 23.0 MB |
| Beetle | Figeater Beetle | Sketchfab, Animal Animator | CC-BY | 71.9 MB |
| Worm | Food Worm | Sketchfab, kep | CC-BY | 1.4 MB |
| **Total** | 6 files | | | **136.5 MB** |

Optional: Japanese Gecko scan (CC0, 20.8 MB) as a skin reference, and medaka (CC0, 2.9 MB) as a second fish.

The user said yes to these on 24 December 2026, took the frogs off the list, and downloaded the six files the same day. The unchanged files and their licences are in `found/<animal>/`.

## Preview pictures

- [Leopard Gecko Game-Ready](https://media.sketchfab.com/models/9547d01197f346938259283ddb6d0903/thumbnails/76354d0ecdbc4c45bbcd3346e9c7e6b6/38b3070f3221482c8cee5505607fe651.jpeg)
- [Japanese Gecko scan](https://media.sketchfab.com/models/f6d71f41fb80426f80f9e54758123635/thumbnails/433435a3ab734f3abd5430bf5010e188/c757f1d7f3cf4943acfc987e1c459324.jpeg)
- [Lizard](https://media.sketchfab.com/models/2405fa5c4338474ebb646a21aaf81f2d/thumbnails/4ea4e3a04beb454ab100f524664e68fc/365b31d57ae64f6eb81239781c889d74.jpeg)
- [Japanese Tree Frog](https://media.sketchfab.com/models/eaab4311b5ee4d16b5235ff30c8ba1a1/thumbnails/2973d895a13145c1b93c2317dd5b8cae/feff00a717da4a1eb10b19af2b68a056.jpeg)
- [Schlegel's Green Tree Frog](https://media.sketchfab.com/models/218caec043db49d4b41855ab7e92765d/thumbnails/1e9f4f9cb35f4c9ca2a56517caae1890/1121499f179e4d528bebb0bc3c1e3992.jpeg)
- [Japanese Mountain Brown Frog](https://media.sketchfab.com/models/f67a3fc6513f43559ba4e8ca1201391e/thumbnails/08899a889b0345ab968170d878a1c694/8d501208a65d41f19b57d51d96bd6513.jpeg)
- [Snail](https://media.sketchfab.com/models/dbf11eaef4574ad8ad8b1b3e57d33bf9/thumbnails/91d032f663bd450b993e0d82421d9ec4/9346ddc9ffdd46d0867fee3c4349093e.jpeg)
- [Snail in the Water](https://media.sketchfab.com/models/28f1adcb72c140e29300d1dfe9cff8fd/thumbnails/4cdbdbe63ce84193a8e7a5f36e747a61/a56813f729d148c48d8314b667369b29.jpeg)
- [Game-Ready Worker Ant](https://media.sketchfab.com/models/b48893d316cc4b2f98ec1d1e37027e6a/thumbnails/19271c2a7526448abaa0db301211a32e/365f5652a3ba42478e7dce8e2275b7dd.jpeg)
- [Ant Walking](https://media.sketchfab.com/models/97e9841cd8e34c60bd1e63737fa011eb/thumbnails/f8222d90ba154d73b161cf7217bee2d9/0414a78b491f40e5bb4d317ea02e62ae.jpeg)
- [Housefly](https://media.sketchfab.com/models/5fe7cbd25f9a446d8bae005893d010dd/thumbnails/deb399ed432547a6bed7013bf2392237/ca4579be66c0416ca07efea16f4f26cd.jpeg)
- [Musca domestica](https://media.sketchfab.com/models/157900941156422fbd9dcdfc38a3be19/thumbnails/490d1055f1af484f99e732db8af66784/1e34a00e5e7d4c3dafc8be9748dee8b7.jpeg)
- [Flat-tailed Freshwater Shrimp](https://media.sketchfab.com/models/097bfa2ffe1c4bc59bdab22c4203991b/thumbnails/5f49d09cd9b047d3a74180e2a45d2662/8a1095f1fa404a5f937553fec6b3142b.jpeg)
- [Macrobrachium rosenbergii](https://media.sketchfab.com/models/fbeca11a9b524df0b43f341d4152cc69/thumbnails/fd88249162a349448dfadddb1353b34a/c86f9ac1a76b4a87a6a7226c9238a1ff.jpeg)
- [Mysis Shrimp V1](https://media.sketchfab.com/models/1bafcc23798f4ff9ac838e58aab111ad/thumbnails/02044ee677324e5aab0eccd58e09ff38/bf2542652f7742cf9ca05333c1f91382.jpeg)
- [Rice Fish (medaka)](https://media.sketchfab.com/models/2505f19d127044b0b304ace799b4cd3b/thumbnails/6e877c8470c94ec384174cc70157b0a0/1c29809de1d64bcda1a3b06ff40ebc6d.jpeg)
- [Neon Tetra](https://media.sketchfab.com/models/2fabf5db754746b7b81ebfa0bbe99161/thumbnails/018bb02e7c134c24ac1d9936f273de1e/cacb8cdf6161477f912ea6e3da58b7fa.jpeg)
- [Guppy, female](https://media.sketchfab.com/models/feab250d4ab544de8eb7fda9fc1c2978/thumbnails/def9b1ab653b4df6be38289b78245d12/69f6500cc9294fa19da7b2d9f30beed0.jpeg)
- [Monarch Butterfly](https://media.sketchfab.com/models/9682aebc9f93491b9cf1d0b2f021a87f/thumbnails/5cb0289936df42b58196c1da74cfa6ad/1a7a81b229c24887aeaef38fdef43653.jpeg)
- [Small White](https://media.sketchfab.com/models/e84c4b53815043f4b5c58faf60f93646/thumbnails/c7418fb3c35e45f09675f4aecaa4b1b2/c75f5e83fb9342c6b39ce8fbf05ffacc.jpeg)
- [Figeater Beetle](https://media.sketchfab.com/models/a171973067f84514b260d82b439c108f/thumbnails/36a0b3d17a2e4fc38db2290143c91f33/ef8aecca0bb64ee2a746bfed8bd6cdad.jpeg)
- [Japanese Rhinoceros Beetle](https://media.sketchfab.com/models/5ab766d125cd4e4d943e8907a262a3a7/thumbnails/da2e3b7a45354df381f91b70f03481d5/b97af338a92c4d1db559c959c2b97569.jpeg)
- [Food Worm](https://media.sketchfab.com/models/fbb94d18056846a0a6c1a0cd6d142383/thumbnails/a6d9c1d6b09544eab4ff11a767a35fba/ab27e57df66741468056c0c84dad364c.jpeg)
- [Animated Worm](https://media.sketchfab.com/models/ec1c5f1e647049ef9e5cf7b135c8af6d/thumbnails/4c04dbb105da4e34baa0fb08a709b518/c51146ce4f3c4654a25ac6f8bc45be76.jpeg)
- [Wolf Spider](https://media.sketchfab.com/models/6392e4cfb64d407182fdad2cea9e0abe/thumbnails/bde447444a62417e8865a31fea6b114a/42793ec613734b4ebd19fdbabd4f2dbc.jpeg)
- [Animated Spider](https://media.sketchfab.com/models/af87017501fc44e39a33c220f2435100/thumbnails/123b764417244678a17aad044efe2e4c/0d57e6d9d93a4d59bb166d612be48162.jpeg)
