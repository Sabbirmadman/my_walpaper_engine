# How the animals really live

Research for turning the rainforest tank into a living system: who eats whom, where each animal lives, how it is
born, dies and is cleared up, and which animations that needs. Written 24 December 2026.

**How to read it**

- Every important fact links to its source. **†** means that only a search extract of that page was read, often because
  the page blocks automated reading. Check those before relying on an exact number.
- **Guess** means that no source was found, or that it is a design choice. "Not found" means it was looked for.
- Many general facts link to Wikipedia, because several better sites blocked reading. They are good enough for a wallpaper,
  not for a biology book.
- Lengths: 1 unit is 10 cm. "u/s" is units each second. Scene values are from `scenes/forest-pool.json` on that day.
- Clips were read from the `.glb` files in `assets/` on that day. The frog, fish and butterfly are being worked on in other
  sessions, so look again before starting one that is listed as missing.

**Contents**: [Short answer](#short-answer) · [The models](#which-species-each-model-is) · [The animals](#the-animals) ·
[Food web](#food-web) · [Decay and clean-up](#decay-and-clean-up) · [Plants](#plants) ·
[Who does not belong](#who-does-not-belong-together) · [New models](#new-models-worth-having) ·
[Missing animations](#missing-animations-most-useful-first) · [Time and speed](#time-and-speed) ·
[Building order](#building-order)

## Short answer

The ideas we started with, checked:

| Idea | Verdict |
|---|---|
| Flies look for nectar | **Partly.** Many flies visit flowers. The house fly, which our model is, lives mainly on dead matter and sweet fluids |
| Tree frogs climb, go to water and eat flies | **True**, but mostly at night. By day they sit still on a leaf |
| Fish search for food | **True.** They pick tiny animals off leaves, roots and wood, and eat little algae |
| Shrimp eat algae | **True for small shrimps, not for our model.** Ours is a long-armed river prawn, whose relatives also eat insects, snails and fish |
| Geckos eat flies and spiders | **True**, and our species also drinks nectar and eats pollen and soft fruit |
| Dragonflies visit flowers for nectar | **False.** Adults eat flying insects. They sit near flowers because prey comes there |
| Dragonflies perch on tall stems | **True for many species, wrong for ours.** The emperor rarely settles |
| Fireflies are eaten by geckos and frogs | **Depends on the firefly.** One American firefly can kill a lizard. The *Luciola* group has no such poison |
| Ants eat what has died | **True.** In one rainforest they took more than half of all food left on the ground |

Three things matter most for the engine:

1. **Half of the animals are awake by day and half by night.** The scene has no night, so half of them are doing the wrong thing
   at any moment. Day and night is the largest single gain in realism.
2. **Nothing can climb, perch on a stem or keep together as a group.** Fliers settle only on fairly level places
   (`perch` in `roam.rs`), and walkers stay on the ground. Gecko, frog, snail, dragonfly and tetra all need one of these.
3. **A closed tank of this size cannot really feed its hunters.** Hidden stocks of food, which grow from light and from dead
   matter, make it believable without adding food from outside. See [Food web](#food-web).

## Which species each model is

| Model | Species | How sure | Clips in the model |
|---|---|---|---|
| `fish` | Neon tetra, *Paracheirodon innesi* | Certain, named in `creatures.json` | swim, idle, dart |
| `frog` | European tree frog, *Hyla arborea* | Certain, named in `frog.py` | idle, walk, hop, swim, hunt |
| `butterfly` | Monarch, *Danaus plexippus* | Certain | fly, rest, land |
| `dragonfly` | Emperor, *Anax imperator* | Certain, named in `dragonfly_shape.py` | fly, hover, rest |
| `gecko` | Gold dust day gecko, *Phelsuma laticauda* | High: named in `FOUND.md`, and the red marks and blue eyelids fit | **none** (it has 53 bones, a jaw and a tongue) |
| `shrimp` | Long-armed river prawn, *Macrobrachium japonicum* | Certain, named in its licence file | swim, idle |
| `snail` | A banded garden snail, closest to the grove snail, *Cepaea nemoralis* | Medium: made up, not measured from one species | crawl, idle |
| `spider` | Rabid wolf spider, *Rabidosa rabida* | Certain, named by its maker | walk, walk_fast, run, walk_back, idle |
| `beetle` | Figeater, *Cotinis mutabilis* | Certain, named by its maker | idle, walk, run, groom, eat, takeoff, fly, land |
| `ant` | Not named. Its colour and slim shape suggest a weaver ant, *Oecophylla* | Low | walk, idle, grab, bite, dig, eat, drink, jump, carry |
| `fly` | House fly, *Musca domestica* | High: sold as "Housefly", but its belly was recoloured orange | idle, walk, groom, fly |
| `worm` | Not an earthworm. A beetle grub, most like a mealworm, *Tenebrio molitor* | Medium: its maker calls it "Food Worm" | crawl, idle |
| `firefly` | Genji firefly, *Nipponoluciola cruciata* (*Luciola cruciata* until 2022), a male | Certain, made here from formulas | idle, walk, fly, takeoff, land, die |

**Sizes.** Every animal is shown at its true size: 1 unit is 10 cm. Measured on 24 December 2026, without legs and feelers unless it says so.
`scale` is what a scene has to give so that the model comes out right.

| Model | At scale 1 | Real | Right `scale` |
|---|---|---|---|
| `fish` | 35 mm with tail | [about 4 cm][tetra-wiki] with tail | 1.0 |
| `frog` | 38 mm, nose to rump | [males 32 to 43, females 40 to 50 mm][frog-size]† | 0.95 to 1.2 |
| `butterfly` | wings 40 mm across | [86 to 124 mm][monarch-adw] | **2.3** (91 mm) |
| `dragonfly` | wings 40 mm across, 31 mm long | [104 mm across][emperor-wiki], [78 mm long][bds-emperor]† | **2.6** (103 mm) |
| `beetle` | 22 mm | [17 to 34 mm][cotinis-key]† | 0.9 to 1.5 |
| `spider` | 22 mm | [female 16 to 21 mm, male 11 to 12 mm][rabidosa]† | 0.75 to 0.95 |
| `fly` | 9.4 mm | [4 to 8 mm][fly-size]† | 0.45 to 0.85 |
| `shrimp` | 30 mm | [about 92 mm][prawn-size]†, surely a large one | **1.6** (48 mm, a guess at a middling one) |
| `gecko` | 75 mm with tail | [10 to 13 cm][golddust] with tail | 1.5 |
| `ant` | 11 mm | [5 to 10 mm][oecophylla], if it is a weaver ant | 0.6 to 0.75 |
| `worm` | 25 mm | [5 cm][bohart] as a full-grown figeater grub | 2.0 |
| `snail` | 30 mm stretched out | body length not found; [shell 18 to 25 mm wide][snail-size]† | not settled |
| `firefly` | 14 mm | [male 10.5 to 16.5 mm][genji] | 0.85 to 1.1 |

---

# The animals

## Neon tetra (`fish`)

**Home and place.** Clear and tea-coloured side streams of the upper Amazon, at [20 to 26 °C][fishbase]. In the tank: open water
between plants and wood, middle depth, out of strong light. It is [shy of light][tetra-paper].

**Food.** [Worms, small insects, crustaceans and plant matter][fishbase], and [probably thread algae and fallen fruit][sf]. The
best wild study is of its close relative, the cardinal tetra: that one is [mainly a hunter of tiny animals living on sunken
leaves, roots and water plants][cardinal]. Water fleas and midge larvae were the usual prey, and only 12.5% of the
stomachs held algae. So a tetra pecks at surfaces and at specks in the water. It does not graze.

**Eaten by.** Larger fish. In this tank: the river prawn, mostly at night (guess, from the food of other *Macrobrachium*).

**Movement.** It [swims in short bursts and glides, at a few centimetres a second, and rarely leaves the group; the smallest
group seen was about 6 to 8][tetra-paper]. That is roughly 0.2 to 0.5 u/s, so the scene's 0.38 is right. At night it rests and
its [blue and red fade to grey or black][tetra-wiki].

**Life.** [Eggs hatch in 24 to 36 hours, and the young swim freely 3 to 4 days later][sf]. Eggs and young dislike light. It lives
[normally 2 to 3 years][tetra-wiki] in an aquarium. A dead fish is eaten by prawns, snails and microbes.

| Behaviour to show | Animation |
|---|---|
| Loose group that turns together and closes up when frightened | `swim`, `dart`: in the model. The engine lacks grouping |
| Burst and glide | `swim`, `idle`: in the model |
| Pecks at a leaf, wood or a drifting speck, then backs off | **missing**: peck |
| Hangs still and pale at night | `idle`: in the model. Needs a colour fade |
| Dies, tips over, sinks | **missing**: dead |

## Tree frog (`frog`)

**Home and place.** The European tree frog lives in [hedges, brambles and reed beds in full sun, up to 10 m high in trees, and often
several kilometres from water][naturalis]. It [avoids dark, thick forest][frog-wiki]. In the tank: broad leaves, branches and the top
of the log. It comes to the ground and water mainly at night.

**Day and night.** [Mostly active at dusk and night, but often seen basking by day][naturalis].

**Food.** [Spiders, flies, beetles, butterflies and smooth caterpillars][frog-wiki], and it leaps at flying insects. A close
relative, *Hyla cinerea*, can push its tongue [only a few millimetres past its jaws, so it has to throw its whole body
forward][hyla-tongue]†. Our `hunt` clip already does this.

**Eaten by.** Snakes, birds and large spiders. A review found [374 reports of spiders catching frogs, mostly in the American
tropics][spider-frogs]†. That takes a much larger spider than ours.

**Water.** Frogs [take in water through the skin of the belly][frog-general]. In one tree frog, *Hyla japonica*, [special skin low on the
belly does this][pelvic]†. So a frog that goes to drink **sits down with its belly in shallow water** and does not use its mouth. How
often is not found.

**Rest.** A red-eyed tree frog sleeps by day [stuck under a leaf with its eyes shut][natgeo]†, [legs tucked in so that it looks
flat][natzoo]. When disturbed it opens its eyes and shows its bright feet and sides.

**Life.**

| | European tree frog | Red-eyed tree frog |
|---|---|---|
| Eggs | [800 to 1,000, in walnut-sized clumps][frog-wiki] in still water | [About 40, on a leaf above the water][redeye-adw] |
| Hatching | [10 to 14 days][frog-wiki] | [6 or 7 days, sooner if a wasp or snake attacks][warkentin] |
| Tadpole | [Three months][frog-wiki] | [A month or more][warkentin] |
| Life | [About 9 years wild, up to 22 kept][skansen] | [About 5 years wild][redeye-adw] |

Tadpoles of the red-eyed frog are eaten by [dragonfly larvae, shrimps and fish][warkentin]. Its eggs on a leaf that drop as tadpoles into
the pool would be the best birth scene in the tank.

| Behaviour to show | Animation |
|---|---|
| Stalks and catches a fly | `walk`, `hunt`: in the model |
| Climbs a stem or trunk with slow, gripping steps | **missing**: climb |
| Sits on a branch or leaf | `idle`: in the model, but **missing**: a gripping pose for round branches |
| Sleeps flat by day with eyes shut | **missing**: sleep |
| Sits belly down in shallow water | **missing**: soak (the sleep pose with eyes open could serve at first) |
| Calls at night with a swollen throat | **missing**: call |

## Gold dust day gecko (`gecko`)

**Home and place.** [Trees in the tropical forest of northern Madagascar and nearby islands, and houses][golddust]. In the tank:
trunks, large leaves, vines and the glass. A close relative is [usually found clinging to upright surfaces][phelsuma-adw]. It rarely
needs the ground.

**Day and night.** [Active by day][golddust], unlike most geckos.

**Food.** [Insects, nectar, pollen, soft fruit, and smaller lizards][golddust]. The group is known to eat [crickets, flies and
moths][wildmad]. A larger relative eats [ants, beetles and many kinds of small spiders][phelsuma-mad]. So flies and small spiders are right. Our species even
[prefers coloured nectar to clear nectar][nectar], and on Mauritius a related gecko is [an important pollinator that carries
pollen on its head and throat][mongabay]. **Gecko on flower is one of the best scenes here, and it is true.**

**Eaten by.** [Birds, mammals and other reptiles][phelsuma-adw]. Nothing in this tank eats a grown one.

**Movement.** Runs, stops, looks. A house gecko of similar size climbed at [47 cm/s][gecko-load] (4.7 u/s), and geckos running
straight up take [about 30 steps and cover 15 body lengths a second][gecko-wall]†. These are full-speed runs. Speed for our species is
not found. Suggested: walk 0.3 u/s, rush 2 u/s (guess). It [cleans its eyes with its tongue][phelsuma], as it has no eyelids that
close. Males [do not accept other males][golddust]: keep one male.

**Life.** [1 or 2 eggs, which hatch after 40 to 45 days at 28 °C; adult at 10 to 12 months; up to 15 years when kept][golddust]. It
[eats its shed skin][gecko-gen], and like most lizards [can drop its tail][gecko-gen].

| Behaviour to show | Animation |
|---|---|
| Walks and runs up a trunk or the glass | **missing**: walk, climb, run |
| Clings still, breathes, turns its head | **missing**: idle |
| Creeps up and snaps up a fly or spider | **missing**: strike |
| Licks nectar from a flower | **missing**: lick |
| Licks its own eye | **missing**: eye lick |

## River prawn (`shrimp`)

**Home and place.** Rivers of Japan and Taiwan. In one Japanese river it lives [up to 83 km from the sea][shimanto]. In the tank:
the bottom, under wood and between stones, near the inflow.

**Food. The model is not an algae shrimp.** Wild food of this exact species was not found. Relatives eat both plants and animals:
one river species had [fish, molluscs, small water animals and algae][mlar]† in its stomach, another [mostly plant matter, with more
insects as it grew][mbras]†. The group is also known as [greedy hunters of snails][macro]. It will clean up dead fish, and may
take a weak or sleeping tetra (guess for this species).

**Life.** It [needs brackish water for its young][mjap], so **it cannot breed in this pool.** Length of life is not found.

**For algae, use a dwarf shrimp.** The cherry shrimp, *Neocaridina davidi*, eats [biofilm, algae and dead matter, leaves living plants
alone, and spends most of its time looking for food][cherry]. It carries [20 to 30 eggs for 2 to 3 weeks; the young hatch as tiny
adults of about 1 mm, with no larval stage][cherry], and lives [1 to 2 years][cherry]. It breeds in fresh water, so it can keep a
population going. The Amano shrimp eats algae too, but [its young need the sea][amano].

| Behaviour to show | Animation |
|---|---|
| Walks over wood and leaves, picking food to its mouth with quick small claws | **missing**: walk and pick |
| Swims slowly with its belly legs | `swim`: in the model |
| Shoots backwards with a flick of the tail | **missing**: tail flick |
| Rests, feelers moving | `idle`: in the model |
| Female fans the eggs under her body | **missing**, low priority. Needs egg geometry |

## Emperor dragonfly (`dragonfly`)

**Home and place.** Ponds and lakes in Europe, Africa and Asia. In the tank: sunny air over the pool.

**Food.** Adults eat [flying insects][umd-dragon], [particularly small flies, on sunny days][bds-life], and the emperor also
[butterflies, other dragonflies and tadpoles][emperor-wiki]. **No source says that adults drink nectar.** Flowers draw the insects it hunts.
The emperor [rarely settles, even eating its prey in flight][bds-emperor].

**Hunting numbers**, from [480 filmed trials with smaller perching species][combes]: caught 90 to 97% of fruit flies, 67 to 79% of
mosquitoes, and **56 to 67% of house flies**. They started from a perch, often at prey 0.5 to 1 m away for mosquitoes, and went
back to it to eat. The same researcher says that they [catch prey with their feet, that the catch and the glide back take about 1 to 1.5
seconds, and that they may eat 30 mosquitoes a day, perhaps hundreds][dragon-lab].

**Movement.** Large ones cruise at [about 16 km/h][dragonfly-wiki] (44 u/s). Patrolling ones keep [0.3 to 1 m above the
water][may]†. A 1.2 m tank is far too small. [Kept adults starve if the space is too small, because they only eat prey in the
air][dragon-lab].

**Eaten by.** Birds, larger dragonflies, frogs and spiders (the last two from general knowledge, not checked).

**Life.** Eggs go [into floating pondweed, laid by the female alone][bds-emperor], and hatch in [2 to 5 weeks; larvae usually take one
or two years; adults often live no more than a week or two, at times 6 to 8 weeks][bds-life]. Larvae hunt [insect larvae, worms, snails,
tadpoles and small fish][bds-life], so one larva in the pool would hunt the tetras. The change to an adult on a stem takes
[up to three hours][bds-life]. The skin stays behind on the stem.

| Behaviour to show | Animation |
|---|---|
| Patrols the pool, hangs still, turns sharply | `fly`, `hover`: in the model |
| Sits on a stem, wings open, watching | `rest`: in the model, **but the scene plays `hover` instead**. The engine cannot land it on a stem |
| Darts up, takes a fly from the air, returns and chews | **missing**: catch, eat |
| Lands and takes off | **missing**: land, takeoff |
| Dips its tail into the water plants to lay eggs | **missing**: lay eggs |

## Monarch (`butterfly`)

**Home and place.** Open land with milkweed in North America and beyond, not dark rainforest. In the tank: sunny air near flowers.

**Food.** Adults drink [nectar][monarch-adw]. Caterpillars eat [only milkweeds][monarch-ndsu]†, and the tank has none, so **it cannot breed here**.

**Eaten by.** Very little here. It is [poisonous to animals with backbones, and the orange warns them][monarch-adw]. Frogs and geckos should
leave it alone, or spit it out once. Dragonflies and spiders can take butterflies.

**Movement.** [About 9 km/h][monarch-wiki] (25 u/s). Our 0.9 u/s is a slow flutter, which suits the size. How long it stays on a flower is
not found: 5 to 20 seconds is a guess.

**Life.** [Egg 3 to 8 days; egg to adult 25 days in warm summers, up to seven weeks in cool springs][monarch-wiki]; a [chrysalis for
9 to 15 days][monarch-adw]; adults live [2 to 5 weeks][monarch-wiki].

**A real rainforest butterfly fits better:** the zebra longwing, *Heliconius charithonia*. It [eats pollen as well as nectar and
sleeps in groups of up to 60][zebra-wiki], [lives up to six months][zebra-nhm], and its caterpillars eat [passionflower][zebra-wiki].

| Behaviour to show | Animation |
|---|---|
| Flutters from flower to flower | `fly`, `land`: in the model |
| Drinks with an uncurled tongue, wings slowly opening | `rest`: in the model. **missing**: drink, and the tongue itself |
| Leaves a flower | **missing**: takeoff |
| Sleeps hanging with closed wings, in a group | **missing**: hang asleep |
| Comes out of its chrysalis and pumps up its wings | **missing**, later. Needs a chrysalis model |

## House fly (`fly`)

**Home and place.** Lives near people and animals all over the world, not in deep forest. In the tank: sunny leaves, stones and
anything that rots. At night it rests on [ceilings, or outdoors on leaves, long grass and bushes][fly-wiki].

**Food.** [Liquids, and solids softened with its own spit: mostly animal matter, dead animals and dung, but also sweet liquids and
rotting fruit][fly-wiki]. Many other flies visit flowers: in farmland, flies other than hoverflies were [82% of the flies on flowers and
carried 84% of the pollen carried by flies][forgotten]†. **So flies on flowers are true to nature, even if this one species prefers
the fallen fruit below.** Show both.

**Eaten by.** [Birds, reptiles, amphibians, insects and spiders][fly-wiki]. It is the main food of the hunters in this tank.

**Movement.** [Active by day, most in the afternoon heat; short bursts of up to 15 miles an hour][fly-adw] (67 u/s). A house fly can leave
the ground in about [7 thousandths of a second][fly-takeoff]†. Walking speed is not found.

**Life.** Up to 500 eggs in batches of 75 to 150 in rotting matter. [Eggs hatch within a day; egg to adult takes 7 to 10 days at
best; adults live 2 to 4 weeks][fly-wiki]. This is the fastest large insect here, which makes it the right engine for the food web:
**dead matter becomes flies**.

| Behaviour to show | Animation |
|---|---|
| Sits, rubs its front legs, cleans its wings | `groom`: in the model |
| Walks in short stops and starts | `walk`: in the model, but not used: the scene plays only `fly` and `groom` |
| Dabs at a flower or fallen fruit with its mouth | **missing**: feed. Needs a mouth part that comes down |
| Gone in an instant when a frog moves | `fly`: in the model. A takeoff clip would hardly be seen |
| Lies on its back, legs curled | **missing**: dead |

## Wolf spider (`spider`)

**Home and place.** [Woods, meadows and tall grass][spider-dnr] in the eastern United States, often [hidden in leaf litter][spider-mdc].
In the tank: the shore, litter, stones and low plants. It makes no web for catching.

**Day and night.** [Hunts both][spider-dnr]. In a lamp its [eyes shine][wolf-wiki]: a good night effect.

**Food.** [Mainly insects and smaller wolf spiders][spider-dnr]: flies, ants, crickets. It [waits, then rushes out; small prey is bitten at
once, large prey is first held in a basket of legs][spider-dnr]. Some wolf spiders leap [1.5 to 2 body lengths][rovner]†.

**Eaten by.** [Other wolf spiders and snakes][spider-adw]. Here also frog and gecko: tree frogs [do eat spiders][frog-wiki].

**Life.** [168 to 365 eggs in a round sac][spider-adw] that she [carries on her spinnerets][spider-mdc]. The young ride on her back for [a week or
two][spider-dnr]; another source says [sometimes six months][spider-adw], which looks doubtful for the riding itself. It lives [up to about two
years][spider-adw].

| Behaviour to show | Animation |
|---|---|
| Sits still for a long time, turns sharply to a movement | `idle`: in the model. **missing**: turn on the spot |
| Rushes at a fly and leaps on it | `run`: in the model. **missing**: pounce |
| Holds and chews the prey | **missing**: eat (the model has moving fangs) |
| Backs away from a frog | `walk_back`: in the model |
| Carries an egg sac, then a crowd of young | walks as usual. Needs the sac and the young as models |

## Figeater beetle (`beetle`)

**Home and place.** From the [United States to northern South America][figeater]: one of the few that fits an American rainforest edge. In the
tank: flowers, fruit, bark, and the ground for laying eggs.

**Food.** Adults eat [cactus fruit and tree sap][bohart] by nature, [ripe fruit, and visit flowers][figeater]. They are not hunters and do not
eat dead animals. **It needs a fruit or a sap spot, and the tank has none.**

**Eaten by.** Few here: it is large and hard. A frog may try a small beetle (guess).

**Movement.** [Active by day, most in the early morning][figeater], with a loud, clumsy flight.

**Life.** One year. [Eggs hatch in about a week. The grubs burrow and feed in rotting plants, and crawl on their backs][ipm]. They grow to
[5 cm and pupate in spring][bohart].

| Behaviour to show | Animation |
|---|---|
| Flies in, bumps down, folds its wings | `takeoff`, `fly`, `land`: in the model, **but the scene only lets it walk** |
| Feeds on fruit, sap or a flower | `eat`: in the model |
| Cleans itself | `groom`: in the model |
| Climbs a stem or bark | `walk`: in the model. The engine cannot climb |
| Dead on its back | **missing**: dead |

## Ants (`ant`)

**Home and place.** Every rainforest has them. If it is a weaver ant (*Oecophylla*, Asia, Australia and Africa), it lives [in trees, in nests of living
leaves sewn with silk][weaver]. A simpler and equally true choice is a ground nest in the soil or in the hollow log.

**Food.** Weaver ants hunt [small insects, mainly beetles, flies and wasps, and drink the sweet honeydew of plant lice][oecophylla]. Ants also
clear up: on Borneo they [took more than half of the food left on the forest floor, including dead animals, seeds and fruit][ants-phys]. In an
American forest **every** dead insect put out was taken by ants, [half of them within 3.75 minutes][ants-usgs]†. Speed is what makes it look real.

**Eaten by.** Spiders, frogs and other ants. One search extract says that *Hyla japonica*, a tree frog, ate mostly
ants in one place, but the page behind it could not be confirmed.

**Movement.** One finds food, returns, and soon many follow the same line. Weaver ants work [by day][weaver-day]†. Walking speed for this
species is not found. Suggested 0.2 u/s (guess); `FOUND.md` says to start its clip at 0.05.

**Life.** A colony may live [about eight years][oecophylla]. Life of one worker is not found. Workers carry out their own dead: in one species
[15% of fresh bodies were removed, but 80% after one to six days][myrmica]†.

| Behaviour to show | Animation |
|---|---|
| Line of ants between nest and food | `walk`, `idle`: in the model. The engine lacks trails |
| Bites a piece off a dead animal | `bite`, `grab`: in the model |
| Carries it home, holding it up | `carry`: in the model. The engine must hang the piece on its jaws |
| Several pull one large body together | **missing**: pull backwards |
| Two meet and touch feelers | **missing**: greet |
| Digs, drinks at a drop | `dig`, `drink`: in the model |

This animal is the most complete one: it can start work without a new animation. One ant at 13 mm is large. Real weaver
ants measure [5 to 10 mm][oecophylla], so use scale 0.6 to 0.75.

## Snail (`snail`)

**Home and place.** The grove snail comes from Europe. In the tank: leaves, bark, glass and damp litter.

**Day and night.** [Active at night. On summer mornings it climbs to a raised, shady place][snail-adw]. Wake it also when the fog machines run (guess).

**Food.** [Dead plants rather than fresh ones][snail-adw]. True tree snails scrape [fungi, bacteria and algae from leaves][hawaii]†. A small one in Costa Rica
spent [11 hours on each leaf and visited two a day][tikoconus]†.

**Eaten by.** [Birds, mice and rats][snail-adw]; here firefly larvae. Prawns take water snails.

**Movement.** Measured for the garden snail: [4.47 cm in 30 seconds on a smooth level surface, 4.06 cm straight up, and about half on
rough ground][pembury]. That is **0.015 u/s**. `SCENES.md` suggests 0.03, twice too fast.

**Life.** [30 to 80 eggs, which hatch in 15 to 20 days; adult after up to three years; 2.3 years on average, at most about six in the
wild][snail-adw]. The empty shell stays for a long time. Shells give lime back to the soil (general knowledge).

| Behaviour to show | Animation |
|---|---|
| Glides up glass or bark, leaving a shiny trail | `crawl`: in the model. The engine cannot climb or draw a trail |
| Scrapes a dead leaf or algae with a nodding head | **missing**: graze |
| Pulls in one eye stalk, or goes into its shell | **missing**: hide |
| Sleeps by day, sealed to a leaf | **missing**: the end pose of hide |

## Grub (`worm`)

**What it is.** The larva of a beetle, not an earthworm. A mealworm lives in [dark, moist corners, grain and bird nests][mealworm-uf] and
eats [plants and dead insects][mealworm-wiki].

**The best use:** call it the grub of our own beetle. Fig beetle grubs [feed in rotting plants][ipm], are [thick, off-white and curl into a C at
rest][bohart]. The model is thinner than that, but the story fits: beetle lays eggs, grub eats litter, beetle comes out.

**Place.** Inside soil and rotting wood, away from light. Seen only when something digs, or when it crosses the litter at night.

**Eaten by.** Frogs, ants, spiders and beetles.

**Life.** Mealworm: [eggs 4 to 19 days, 9 to 20 skins as a larva, pupa 3 to 30 days][mealworm-wiki], [whole cycle about 10 months][mealworm-uf].

| Behaviour to show | Animation |
|---|---|
| Crawls through litter | `crawl`: in the model |
| Digs itself in | **missing**: burrow |
| Curls up when touched | **missing**: curl |
| Chews rotting wood | **missing**, low priority |

A real earthworm would be a good extra: it [eats dead plants][litter] and pulls leaves into the soil.

## Genji firefly (`firefly`)

**What they are.** Beetles, whose light is made mainly [to find a mate][firefly-wiki].

**Are they poisonous? It depends on the group, and this decides the food web.**

- American *Photinus* hold heart poisons called lucibufagins. [One is enough to kill a lizard, and pet tree frogs died too][cornell].
- A study in 2024 found these poisons [only in one group, the Lampyrinae, and in none of the others tested, the *Luciola* group
  among them][lbg].
- *Pteroptyx*, the fireflies of Asia that [flash together in trees][pteroptyx], [belong to that same group][pteroptyx], though the
  study did not name them. "Without this poison" is not proof of "good to eat".

**Ours is a Genji firefly**, which was called *Luciola cruciata* until 2022. So frogs and geckos may eat it. Geckos are asleep when fireflies fly,
so in practice the hunters are the **frog and the wolf spider**. For more drama, add one poisonous kind that a frog spits out.
It suits this tank well: its larva [lives in the water and eats water snails][genji].

**Looks.** Males are [10.5 to 16.5 mm long, with a reddish pink neck shield with a dark mark, and black wing covers][genji]. That source puts the
light on the sixth plate of the belly. The model has it on the sixth and seventh, as males of this group usually have (general knowledge, not checked).

**Place.** [Marshes and wet woods][firefly-wiki]: low air above the shore at dusk, resting under leaves by day.

**Food.** Larvae eat [snails, slugs and other larvae][firefly-wiki]. Some Brazilian larvae hunt [water snails in marshes][brazil]†. Adults
eat little: [many do not feed at all][nps], and others take [nectar and pollen][firefly-wiki].

**Life.** [Eggs 3 to 4 weeks, pupa 1 to 2.5 weeks, adults a few weeks][firefly-wiki]. As a larva [one to two years][nps].

**Light.** One well-known American species gives [five to eight flashes, then eight seconds of darkness][nps], and neighbours fall into step.
Genji males flash [every two seconds in western Japan and every four in the north][genji], all together; [the females don't fly while
they flash][genji]. Adults [eat nothing and live less than three weeks][genji].

| Behaviour to show | Animation |
|---|---|
| Drifts slowly upwards while flashing | `fly`, and the engine makes it flash every 3 seconds, all together. `takeoff` and `land` are in the model, but not played yet |
| Sits on a leaf and answers with a glow | `idle`, `walk`: in the model |
| Dies | `die`: in the model |
| Whole group slowly falls into step | engine only |
| Larva hunts a snail, with a faint glow | **missing**, later. The grub model could stand in |

---

# Food web

## Who eats what

Five stocks feed everything. They need no model of their own: a number for each place is enough, shown as a green film, drops in flowers,
specks in water or brown leaves.

| Stock | Grows from | Shown as |
|---|---|---|
| Nectar and pollen | Light and a living flower | Flower open or closed; nothing else needed |
| Algae and biofilm | Light in water and on wet stone, glass and bark | Slight green tint |
| Plankton and tiny water animals | Algae, and dead matter in water | A few drifting specks |
| Litter, fallen fruit, fungi | Plants that shed, plus damp | Brown leaves, fruit, small mushrooms |
| Dead animals | Everything that dies | The body itself |

| Eater | Food | How |
|---|---|---|
| Butterfly | Nectar | Lands on a flower and drinks |
| Beetle, grown | Fruit, sap, flowers | Flies in and chews for minutes |
| Fly, grown | Nectar, fruit juice, dead animals | Walks over it, dabs with its mouth |
| Maggots | Dead animals, rotting fruit | Inside the food, out of sight |
| Grub | Litter, rotten wood | In the soil and logs |
| Springtails | [Fungi, plant matter, animal remains][springtail] | Tiny specks on the litter |
| Dwarf shrimp (new) | Algae, biofilm, dead matter | Picks over every surface |
| Snail | Dead leaves, algae, fungi | Scrapes slowly at night |
| Ant | Dead animals, honeydew, small insects, fruit | Line from the nest, carries pieces home |
| Tetra | Plankton, midge larvae, a little algae | Pecks at surfaces and specks |
| River prawn | Dead fish, snails, insects, algae, now and then a tetra | Walks at night and grabs with long claws |
| Wolf spider | Flies, ants, fireflies, small spiders | Waits, rushes, holds with its legs |
| Dragonfly | Flies, fireflies at dusk, small butterflies | Takes them out of the air |
| Tree frog | Flies, ants, spiders, fireflies, grubs | Stalks, lunges, sticks and swallows |
| Day gecko | Flies, small spiders; nectar, pollen, fruit | Snaps from a trunk; licks flowers |
| Firefly larva | Snails, grubs | Creeps up and bites |
| Ants, maggots, shrimps, prawns, fungi | Whatever has died | See the next part |

**The main loop:** light → plants → litter and fruit → maggots and grubs → flies → frog, gecko, spider, dragonfly → body → ants and
maggots → soil → plants.

## Where this is not realistic

Only about [10% of the energy][ten] passes from one level to the next. So a gram of frog needs about ten grams of insects, and these a hundred
grams of plants and litter. One tank of 120 x 52 cm cannot carry five frogs, a gecko, a spider and a dragonfly for years. In real closed tanks
the hunters starve first. Prawns, monarchs and emperors could not breed here at all.

**A believable simplification** (all design choices):

1. **Matter goes round, energy comes from light.** Every body, dropping and dead leaf returns to the soil stock of that spot. Plants there grow
   from it.
2. **Prey breeds out of sight, but from something.** Flies hatch only from rotting matter or a body, at that place. Today a fly that was eaten simply
   comes back. Hatching from last week's dead leaf is the same amount of work and tells the story.
3. **Hunters stop early.** They get hungry slower when prey is scarce. In the scene a frog is hungry again after 25 seconds. That empties any tank.
   Use minutes.
4. **The last pair is safe.** Hunters ignore a kind that is down to its last few. Eggs and pupae count as a reserve.
5. **Hunters are few.** Suggested start (guess): 16 tetras, 8 dwarf shrimps, 1 prawn, 2 or 3 frogs, 1 gecko, 1 spider, 1 dragonfly, 3 butterflies,
   2 beetles, 15 flies, 20 ants, 3 snails, 10 fireflies.
6. **Death by age is slow, and birth fills the gap.** An animal that dies is followed by a young one that grows up, not by a full-grown one that appears.

# Decay and clean-up

Bodies go through [five stages: fresh, swollen, active decay, late decay, dry remains, and blowflies and flesh flies come first][decomp].
For a wallpaper: **fresh → dull and sunken → pieces taken → dry remains → a patch of better soil.** Leave out swelling, maggots in close-up and
anything bloody.

| Body | Who clears it | Real time | Suggested in the tank |
|---|---|---|---|
| Dead insect on land | Ants | [Half taken within 3.75 minutes][ants-usgs]† | Found in 1 to 5 minutes, gone 10 minutes later |
| Frog, gecko | Flies first, then ants with small pieces | Small bodies in the Amazon were [buried by one beetle in less than a day][carrion]; for a frog: not found | 1 to 3 hours |
| Dead fish, shrimp | Prawn, dwarf shrimps, snails, microbes | Not found | 30 to 60 minutes, sinks first |
| Snail | Flies and ants take the body, the shell stays | Not found | Shell stays for days and slowly fades |
| Dead leaf | Fungi, springtails, grubs, snails, worms | [About 3.6 months in a forest in Cameroon][korup]† | 2 to 5 days, green → brown → lace → gone |

- **Ants** do the visible work. They [bite into the body, eat it, and also hunt the maggots][ants-carrion].
- **The figeater does not eat dead animals.** A carrion or dung beetle would. In Peru one kind, *Coprophanaeus lancifer*, [removed 93% of the
  small bodies in the wet season][carrion] by burying them where they lay.
- **Springtails** [break litter into smaller pieces and keep the microbes in check][springtail]. White specks that hop are enough.
- **Fungi**: small mushrooms rise from logs and wet litter for a day or two and sink again. They are the best sign of decay without a dead body.
- **Snails, grubs, worms** make litter disappear from below. No clip is needed for that.
- **Killed animals** leave little: a frog swallows its prey whole; a spider drops a dry husk that an ant takes away.

# Plants

## Which plant matters to whom

What the models are is known from their file names. The kind of water plant, orchid, vine and moss is not known.

| In the scene | Matters to | Why |
|---|---|---|
| `periwinkle` (wildflowers) | Butterfly, flies, beetle, gecko | The main nectar source. The Madagascar periwinkle [flowers all year in the tropics][periwinkle], and comes from the gecko's home island. Which periwinkle the model shows is not certain |
| `orchid` | Gecko, butterfly | Many orchids give no nectar (general knowledge). Use as a rare extra |
| `bromeliad` | Frog, flies, gecko | Its cup [holds water, in which some tree frogs and many insects breed][phytotelma]. The flowers [have nectar][brom]. Best nursery on land |
| `anthurium` | Beetles, small insects; frog | [Thrips and beetles visit the flower][anthurium]†. The broad leaves are frog beds |
| `calathea` | Frog, snail, spider | Broad leaves to sleep under and to hang eggs from |
| `fern`, `moss` | Spider, ants, springtails, young of all kinds | Damp cover |
| `water-lily` | Dragonfly, frog, beetles, flies | Landing place; [beetles pollinate many water lilies][lily]; tetras hide below |
| `water-plants` | Tetras, shrimps, dragonfly | Food grows on the leaves; [dragonflies lay eggs in them][bds-emperor] |
| `old-tree`, `trunks`, `vines` | Gecko, frog, ants, snail, grubs | Roads into the upper half of the tank; sap, bark, rotting wood |
| `grass`, `clover` | Flies at night, spider | Perches and cover |

**What is missing for the food web:** a fallen or hanging fruit, a sap spot on the old tree, small mushrooms, and tall upright stems in the pool
(reeds or rushes) for the dragonfly.

## Growing slowly

Growth rates for these plants were not found, so all of this is a guess to be tuned by eye:

- A plant grows from 60% to 100% of its size in about a week of running time, faster over a rich patch of soil.
- A new fern leaf comes up rolled and opens over hours. Old leaves turn yellow, then brown, bend down and fall as litter.
- Flowers open in the morning, give nectar, close or fade after a few days, and new ones follow elsewhere. Nectar refills in about an hour after a visit.
- Algae slowly darken stones and glass where the light falls. Shrimps and snails leave cleaner paths. It is the clearest sign that they really feed.
- One plant in the tank changes visibly each hour, never all at once.

# Who does not belong together

The animals come from four continents, and no wild place holds them all.

| Animal | Comes from | Trouble in this tank | Closest fit for an American rainforest |
|---|---|---|---|
| Neon tetra | Upper Amazon | None | Keep |
| Figeater beetle | USA to northern South America | Forest edge rather than deep forest | Keep |
| European tree frog | Europe | Avoids dark forest, sleeps in winter | **Red-eyed tree frog.** Already made: `art/creatures/animated/kits/examples/red_eyed_frog.glb`, with all five clips |
| Monarch | Open land, North America | No milkweed, a third of its real size | Zebra longwing, same wing skeleton |
| Emperor dragonfly | Europe, Africa, Asia | Far too large and restless, rarely perches | A small skimmer (family Libellulidae) that sits on stems. The [species in the film study][combes] are 33 to 48 mm long |
| Day gecko | Madagascar | None in climate; wrong continent | Small American day geckos of the genus *Gonatodes* (general knowledge). Whether they drink nectar was not checked, so **keep ours** |
| River prawn | Japan, Taiwan | Hunts small animals, cannot breed | *Macrobrachium brasiliense* looks much alike; plus dwarf shrimps for the algae |
| Wolf spider | Eastern USA | Meadow rather than rainforest | A small tropical wolf spider or wandering spider. Looks close enough: keep |
| Grove snail | Europe | Likes it cooler | A tropical tree snail such as *Orthalicus*, which [eats algae on trunks and leaves][tikoconus]†: new shell colours |
| House fly | Everywhere with people | Not a forest fly | Call it a forest blowfly or flesh fly. Same body and life |
| Weaver ant | Asia, Australia, Africa | Wrong continent if it is one | Any ground-nesting forest ant. Do not name it |
| Grub | Grain stores | Not a forest animal | Call it the figeater's grub |

**Two honest ways out:** call it an "American rainforest" and change frog, butterfly and dragonfly, or call it a "rainforest of the world", as a zoo
hall does. The first costs little, because the frog exists already and the other two come from the same kit.

**Pairs to watch:** prawn with tetras; dragonfly larva with tetras; frog with a gecko small enough to swallow (keep the gecko larger); two
male geckos; monarch and any backboned hunter (poison).

# New models worth having

The user allowed new models on 24 December 2026, made in Blender or downloaded, as long as all look alike in quality and colour.

| Model | Needed for | Make or download |
|---|---|---|
| **Firefly** | Night, the user's wish | **Made** on 24 December 2026: `art/creatures/animated/firefly.py`. Its light is a material of its own, "Firefly light", which tells the engine how often to flash |
| **Dwarf shrimp** | Eats algae, the missing link in the water | **Make**, with the prawn's skeleton: short claws, clearer body. No free one was found, but the [ffish.asia collection][sk-ffish]† (about 3,000 models, many CC0) is worth a look by hand |
| **Red-eyed tree frog** | A true rainforest frog, egg scene | **Exists.** Only colours and quality to check |
| **Small skimmer dragonfly** | Perching on stems | **Make** from `dragonfly_shape.py`, or start from the CC0 [Greater Blue Skimmer scan][sk-skimmer]† (about 30,000 triangles) |
| **Zebra longwing** | Rainforest butterfly | **Make** with the wing kit: long narrow wings, new skin, and a tongue |
| Fallen fruit, mushrooms, reed stems | Beetle, flies, decay, dragonfly perch | Make, or look on Poly Haven (CC0), where the plants come from |
| Frog eggs, tadpole | Frog life cycle | Make. The tadpole can use the fish skeleton |
| Egg sac, tiny spiders, chrysalis, pupa, springtail | Life cycles | Make, very simple, small on screen |

**The shared standard**, taken from `art/creatures/BRIEF.md`, `FOUND.md` and the files themselves:

- 1 unit is 10 cm; faces +Z in glTF; stands on the ground at its origin, or has it in the middle of the body for swimmers and fliers.
- One skeleton, smooth weights. Clips loop without a jump and stay in place, because the engine moves the animal.
- About 10,000 to 60,000 triangles, fewer for anything that comes in crowds. Skins up to 2048, colour plus roughness and bumps. No metal, no baked
  light, no compression. Skin drawn dry: the engine makes it wet.
- Bright, strong colours like `found/ready/all-animals.jpg`. Render every new animal in that same picture next to the others before accepting it.
- Licence CC0 or CC-BY only, with the credit added to `CREDITS.txt`. No "non-commercial" files and nothing taken from games.
- The speed limits in `SPEED.md` still hold.

# Missing animations, most useful first

Clip names are suggestions. "Once" means played once, not looped.

| # | Animal | Clip | What the animator should make |
|---|---|---|---|
| 1 | Gecko | `idle`, `walk`, `run` | Belly close to the surface, legs spread wide, body bending in an S from side to side. Diagonal legs move together, and toes peel up and press down again. One walk must work on the ground and straight up. In idle it breathes at the throat and turns its head in small jerks |
| 2 | All | `die` (once) | Insects and spider: legs fold in and the body rolls onto its back or side. Frog and gecko: sink onto the belly, eyes close. Fish and shrimp: tip onto the side, go limp. The last picture is the dead pose, held for a long time. Quiet, not dramatic |
| 3 | Frog | `climb`, `sit_branch` | Slow climb up a stem: reach with one front hand, spread the toe pads, press, then draw up the opposite hind leg. Then a sitting pose with hands and feet gripping a round branch as thick as its forearm, breathing |
| 4 | Fish | `peck` (once) | Tilts the head down about 30 degrees, darts forward a quarter of its length, opens and shuts the mouth on something, backs off with its side fins. Under one second |
| 5 | Shrimp | `walk_pick` | Walks on its hind walking legs, while the small front claws pick at the ground in quick turns and carry bits to the mouth, left and right. Feelers sweep. Matters most on the new dwarf shrimp |
| 6 | Gecko | `strike` (once), `lick` | Strike: creeps, freezes, lunges half a body length, jaws snap, two gulps. Lick: head bent into a flower, broad pink tongue lapping three or four times a second |
| 7 | Spider | `pounce` (once), `eat` | Front legs lift, it leaps up to two body lengths, all legs close around the prey like a basket and the fangs go in. Then it sits over the prey with small chewing movements |
| 8 | Butterfly | `drink`, `takeoff` (once) | Needs a tongue: a thin tube that uncurls from a spiral and dips into the flower while the wings open and close slowly. Takeoff: wings clap down, legs push, up it goes |
| 9 | Dragonfly | `land`, `takeoff`, `catch` (each once), `eat` | Lands on a stem tip, legs forward. Catch: pitches up in flight, all legs swing forward as a basket and close. Eat: sits, holding the prey at its mouth, jaws working |
| 10 | Frog | `sleep`, `soak` | Sleep: flat on a leaf, legs tucked under, eyes shut, slow breath. Soak: low squat with hind legs a little apart, belly down in water, eyes open |
| 11 | Snail | `graze`, `hide` (once) | Graze: head sways left and right in slow strokes with the mouth on the ground. Hide: eye stalks roll in, then the head and foot pull into the shell. Played backwards it comes out |
| 12 | Fly | `feed` | Needs a mouth part: a short soft trunk that drops from the head, dabs, and folds away, with small steps between |
| 13 | Firefly | done | `idle`, `walk`, `fly`, `takeoff`, `land` and `die` are in the model, and it flashes. What is left is an evening to see it in |
| 14 | Ant | `pull`, `greet` | Pull: walks backwards, jaws closed on a load, legs braced. Greet: two ants stop head to head, feelers drumming |
| 15 | Shrimp | `flick` (once) | Tail snaps under the body, and it shoots backwards two body lengths |
| 16 | Frog | `call` | Upright, the throat blows up into a round balloon and sinks again, five or six times |
| 17 | Grub | `burrow` (once), `curl` (once) | Head goes down and the body follows in waves until gone. Curl: closes into a C |
| 18 | Dragonfly | `lay_eggs` | Sits on a floating leaf, tail bent down into the water, dabbing |

## Who makes what

One animator session per animal, as each needs that animal's Blender file to itself. What only moves bones that are there already, in a simple way, is
made on the Mac with a script. Numbers are those of the table above.

| Animator session | Clips | Why a session of its own |
|---|---|---|
| Gecko | 1, 6 and its `die` | Has a body and a tongue, but not one movement yet. The most work, and the largest gain |
| Frog | 3, 10, 16 and its `die` | Gripping hands, closing eyes and a throat that swells |
| Shrimp, then a dwarf shrimp | 5, 15 and its `die` | Many small legs that work apart from each other |
| Spider | 7 and its `die` | Eight legs around something it caught |
| Butterfly and dragonfly | 8, 9, 18 and their `die` | The butterfly needs a tongue. Both land with their legs |
| Snail | 11 and its `die` | The body has to go into the shell without sticking through it |

| On the Mac, by script | Clips | How |
|---|---|---|
| Fish | 4 and `die` | The skeleton is ours, and `fish.py` makes its clips from numbers |
| Fly, beetle, ant | `die` | Legs fold in and the body rolls over: one script for all three |
| Fly | 12 | One small trunk with two bones, and dabbing |
| Ant | 14 | `pull` is `walk` backwards with the jaws of `carry`. `greet` is `idle` with drumming feelers |
| Grub | 17 and `die` | A row of 13 bones: a wave and a curl |

Order: the Mac's `die` clips and the gecko first. The ants cannot clean up before something can die, and the gecko cannot be shown before it moves.

**In the models already, but not used:** beetle takeoff, fly, land, eat and groom; dragonfly `rest`; butterfly `rest` and `land`; fly `walk`; fish `dart`;
every ant clip, as the scene has no ants; snail and grub, which are not in the scene either.

# Time and speed

**Flight has to be slowed down.** A real fly or dragonfly crosses this tank in a fraction of a second. Our 1 to 1.5 u/s is ten or more times slower than nature,
and right for a calm wallpaper. Keep the short moments fast: strike, takeoff, dart, pounce. Snails, tetras and ants can move at true speed.

**A life clock** (design choice). Let **one hour of running time be one day of life**, 24 times faster than nature. It keeps all real lengths in
proportion, and something happens every day without rushing. Ages must then be saved when the program closes.

| | Real | At that clock |
|---|---|---|
| Fly, egg to adult | 7 to 10 days | 7 to 10 hours |
| Fly, adult | 2 to 4 weeks | 14 to 28 hours |
| Dragonfly, adult | 1 to 8 weeks | 7 to 56 hours |
| Monarch, adult | 2 to 5 weeks | 14 to 35 hours |
| Red-eyed frog eggs | 6 to 7 days | 6 to 7 hours |
| Tetra eggs | 24 to 36 hours | 1 to 1.5 hours |
| Dwarf shrimp, life | 1 to 2 years | 15 to 30 days |
| Tetra, life | 2 to 3 years | 30 to 46 days |
| Tree frog, life | about 9 years | about 137 days |
| Dead leaf | 3.6 months | 4 to 5 days |

Stages that take years (beetle grub, firefly and dragonfly larva) stay out of sight, so they may be shortened freely.

**Day and night is a separate clock**, and best follows the real time of the user, so that fireflies come out in the evening (guess).

| Awake by day | Awake at night | Both |
|---|---|---|
| Gecko, butterfly, dragonfly, fly, beetle, tetra, weaver ant | Tree frog, snail, firefly; prawn and grub (guess) | Wolf spider; dwarf shrimp (guess) |

# Building order

Each stage shows something new and can stop there.

1. **Use what is there.** Let the beetle fly and eat, the fly walk, the dragonfly `rest`, the butterfly `rest` and `land`. Put ants, a snail at 0.015 u/s
   and a few grubs into the scene. No new animation needed.
2. **Settling on things.** Named resting places on flowers, stems, leaves and branches, and landing on them. Butterfly and fly visit flowers, the
   dragonfly sits on a stem. Nectar as a number that empties and refills.
3. **Bodies and ants.** An animal can die and stays lying. Ants find it, carry pieces home, and it is gone. Clip 2, plus `carry`, which exists.
4. **Water food.** Algae and plankton stocks, tetras in a group that peck, dwarf shrimps that graze. Clips 4 and 5.
5. **Climbing.** Walking on trunks, stems and glass. Gecko, frog and snail move up. Clips 1 and 3.
6. **More hunters.** `Hunt` today is built around a frog's tongue and settled prey. Open it to a pounce (spider), a snap on a trunk (gecko) and a catch in the air
   (dragonfly). Clips 6, 7 and 9.
7. **Day and night, fireflies.** Light that changes, who sleeps when. Flashing in step is done. Clip 10.
8. **Births.** Flies hatch from rotting matter instead of coming back. Then shrimps, tetras, spiders with young, frog eggs on a leaf. Young are small copies that grow.
9. **Plants that live.** Growing, flowering, fading, litter, mushrooms, richer soil.
10. **Balance.** Run it for days at high speed, and count each kind. No kind may die out or take over. Then tune hunger, births and ages.

# Still open

- Whether the ant is a weaver ant, and which orchid, periwinkle and water plants the models show.
- Not found: walking speed of house fly and ant, food of *M. japonicum* itself, how long a butterfly stays on a flower, how often a frog soaks, how many flies a
  frog or gecko needs each day, growth rates of the plants, time for a frog's body to disappear.
- Pages marked † should be opened by hand before an exact number from them goes into the app's text.

<!-- Sources -->

[fishbase]: https://fishbase.se/summary/10691
[sf]: https://www.seriouslyfish.com/species/paracheirodon-innesi/
[cardinal]: https://www.scielo.br/j/aa/a/Bzq3fRCHNRSWpdwfWnDwfQr/
[tetra-paper]: https://arxiv.org/pdf/2212.12514
[tetra-wiki]: https://en.wikipedia.org/wiki/Neon_tetra
[naturalis]: https://reptiles-and-amphibians.linnaeus.naturalis.nl/linnaeus_ng/app/views/species/taxon.php?id=98999
[frog-wiki]: https://en.wikipedia.org/wiki/European_tree_frog
[frog-general]: https://en.wikipedia.org/wiki/Frog
[hyla-tongue]: https://scilit.com/publications/d0b7d6fa7ce86241bd3fed833f20aa81
[spider-frogs]: https://dx.doi.org/10.1636/0161-8202-48.1.26
[pelvic]: https://asknature.org/strategy/skin-regulates-water-absorption
[natgeo]: https://www.nationalgeographic.com/animals/amphibians/facts/red-eyed-tree-frog
[natzoo]: https://nationalzoo.si.edu/animals/news/new-zoo-red-eyed-tree-frogs
[redeye-adw]: https://animaldiversity.org/accounts/Agalychnis_callidryas/
[warkentin]: https://sites.bu.edu/warkentinlab/research/animals/red-eyed-treefrogs/
[skansen]: https://www.skansen.se/en/european-tree-frog/
[golddust]: https://en.wikipedia.org/wiki/Gold_dust_day_gecko
[phelsuma]: https://en.wikipedia.org/wiki/Phelsuma
[phelsuma-adw]: https://animaldiversity.org/accounts/Phelsuma_madagascariensis/
[phelsuma-mad]: https://en.wikipedia.org/wiki/Madagascar_day_gecko
[wildmad]: https://www.wildmadagascar.org/wildlife/phelsuma.html
[nectar]: https://par.nsf.gov/servlets/purl/10278338
[mongabay]: https://news.mongabay.com/2007/04/neon-green-gecko-key-to-preventing-mauritian-plant-extinction/
[gecko-load]: https://sicb.org/?p=36435
[gecko-wall]: https://cob.silverchair.com/jeb/article/209/2/i/16264/DRIVING-GECKOS-UP-THE-WALL
[gecko-gen]: https://en.wikipedia.org/wiki/Gecko
[shimanto]: https://www.jstage.jst.go.jp/article/suisan/advpub/0/advpub_18-00056/_article/-char/en
[mlar]: https://epubs.icar.org.in/index.php/IJF/article/download/10188/16205/494742
[mbras]: https://agris.fao.org/search/en/records/675ad5c40ce2cede71d2b047
[macro]: https://en.wikipedia.org/wiki/Macrobrachium
[mjap]: https://mdpi.com/1424-2818/14/8/617
[cherry]: https://en.wikipedia.org/wiki/Neocaridina_davidi
[amano]: https://en.wikipedia.org/wiki/Caridina_multidentata
[bds-emperor]: https://british-dragonflies.org.uk/species/emperor-dragonfly/
[bds-life]: https://british-dragonflies.org.uk/odonata/life-cycle-and-biology/
[emperor-wiki]: https://en.wikipedia.org/wiki/Emperor_dragonfly
[umd-dragon]: https://extension.umd.edu/resource/woodland-wildlife-spotlight-dragonfly
[dragonfly-wiki]: https://en.wikipedia.org/wiki/Dragonfly
[combes]: https://combeslab.faculty.ucdavis.edu/wp-content/uploads/sites/594/2020/01/2013-Combesetal_Capture-Success-and-Efficiency-of-Dragonflies.pdf
[may]: https://cob.silverchair.com/jeb/article/158/1/325/6246/Dragonfly-Flight-Power-Requirements-at-High-Speed
[dragon-lab]: https://phys.org/news/2011-10-dragonflies-aces-insect-world.pdf
[monarch-adw]: https://animaldiversity.org/accounts/Danaus_plexippus/
[monarch-wiki]: https://en.wikipedia.org/wiki/Monarch_butterfly
[monarch-ndsu]: https://www.ndsu.edu/agriculture/extension/publications/monarch-butterfly-part-1-migration-and-life-cycle
[zebra-wiki]: https://en.wikipedia.org/wiki/Heliconius_charithonia
[zebra-nhm]: https://www.nhm.ac.uk/discover/spotlight--the-zebra-butterfly.html
[fly-wiki]: https://en.wikipedia.org/wiki/Housefly
[fly-adw]: https://animaldiversity.org/accounts/Musca_domestica/
[fly-takeoff]: https://uk.news.yahoo.com/houseflies-off-five-times-faster-192819495.html
[forgotten]: https://research-information.bris.ac.uk/en/publications/the-forgotten-flies-the-importance-of-non-syrphid-diptera-as-poll/
[spider-dnr]: https://dnr.illinois.gov/education/wildaboutpages/wildaboutinvertebrates/wildaboutspiders/family-lycosidae/waspwolfspiderrr.html
[spider-mdc]: https://mdc.mo.gov/discover-nature/field-guide/rabid-wolf-spider
[spider-adw]: https://animaldiversity.org/accounts/Rabidosa_rabida/
[wolf-wiki]: https://en.wikipedia.org/wiki/Wolf_spider
[rovner]: https://www.americanarachnology.org/journal-joa/joa-all-articles/article/download/JoA_v8_p201_grey.pdf/
[figeater]: https://en.wikipedia.org/wiki/Figeater_beetle
[ipm]: https://ipm.ucanr.edu/home-and-landscape/green-fruit-beetle
[bohart]: https://bohart.ucdavis.edu/sites/g/files/dgvnsk4616/files/media/documents/note_73_fig_beetles.pdf
[weaver]: https://en.wikipedia.org/wiki/Weaver_ant
[oecophylla]: https://en.wikipedia.org/wiki/Oecophylla_smaragdina
[weaver-day]: https://pmc.ncbi.nlm.nih.gov/articles/PMC10906178
[ants-phys]: https://phys.org/news/2017-08-ants-dominate-tropical-rainforests.pdf
[ants-usgs]: https://pubs.usgs.gov/publication/1007618
[ants-carrion]: https://agris.fao.org/search/en/records/65de50936eef00c2cea067ac
[myrmica]: https://link.springer.com/article/10.1007/s10886-013-0365-1
[snail-adw]: https://animaldiversity.org/accounts/Cepaea_nemoralis
[pembury]: https://research-repository.st-andrews.ac.uk/bitstream/10023/24786/1/Pembury_Smith_2021_How_fast_is_a_snail_JZool_AAM.pdf
[hawaii]: https://peerj.com/articles/11789
[tikoconus]: https://revistas.uned.ac.cr/index.php/cuadernos/article/view/3311
[mealworm-uf]: https://entnemdept.ufl.edu/projex/gallery/dl/Stored_Product_Pests/text/yellow_mealworm.htm
[mealworm-wiki]: https://en.wikipedia.org/wiki/Mealworm
[firefly-wiki]: https://en.wikipedia.org/wiki/Firefly
[cornell]: https://news.cornell.edu/node/278835
[lbg]: https://pmc.ncbi.nlm.nih.gov/articles/PMC11197309/
[pteroptyx]: https://en.wikipedia.org/wiki/Pteroptyx
[nps]: https://www.nps.gov/grsm/learn/nature/fireflies.htm
[brazil]: https://doi.org/10.1603/0013-8746%282001%29094%5B0129%3AFCLFSB%5D2.0.CO%3B2
[springtail]: https://en.wikipedia.org/wiki/Springtail
[ten]: https://en.wikipedia.org/wiki/Ecological_efficiency
[decomp]: https://en.wikipedia.org/wiki/Decomposition
[carrion]: https://data.mendeley.com/datasets/k9jyfrfv76
[korup]: https://boris.unibe.ch/53831/1/Newbery_Chuyong.pdf
[litter]: https://en.wikipedia.org/wiki/Plant_litter
[periwinkle]: https://en.wikipedia.org/wiki/Catharanthus_roseus
[phytotelma]: https://en.wikipedia.org/wiki/Phytotelma
[brom]: https://en.wikipedia.org/wiki/Bromeliaceae
[anthurium]: https://www.botany.one/how-anthurium-species-share-pollinators/
[lily]: https://en.wikipedia.org/wiki/Nymphaeaceae
[sk-ffish]: https://sketchfab.com/ffishAsia-and-floraZia/models
[sk-skimmer]: https://sketchfab.com/3d-models/cc0-greater-blue-skimmer-cde335d1ac534a99a6a4e1d8ac816329
[genji]: https://en.wikipedia.org/wiki/Nipponoluciola_cruciata
[frog-size]: https://www.inaturalist.org/guide_taxa/895814
[cotinis-key]: https://keys.lucidcentral.org/keys/v3/exotic_scarab_pests/key/lucid_key_to_scarabs/Media/Html/entities/cotinis_mutabilis.htm
[rabidosa]: https://bugguide.net/node/view/26084
[fly-size]: https://dimensions.com/element/housefly-musca-domestica
[prawn-size]: https://tokunoshima-whcc-com.pages.dev/en/discover-world-heritage-wildlife/animals/b1-a-37
[snail-size]: https://en.wikipedia.org/wiki/Cepaea_nemoralis
