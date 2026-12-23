// What is in a wallpaper, for the switches in Edit mode, and the same scene
// without what is switched off. The scene file itself is never changed here.

const ORDER = ["Animals", "Plants", "Rocks and wood", "Water and mist", "Ground", "Tank and lamps", "Everything else"];
const PLANTS = /tree|fern|plant|moss|grass|flower|orchid|vine|lil(y|ies)|clover|cact|bromeliad|lea(f|ves)|anthurium|calathea|shrub|bush|mushroom|ivy|reed|bamboo|palm/i;
const HARD = /rock|stone|pebble|ledge|cliff|boulder|grit|gravel|log\b|stump|wood|trunk|branch|root|shell|bone/i;
const HOUSING = /tank|jar|glass|lamp|light|housing|strip|table|plinth|stopper|lid|frame|shelf|stand|cork/i;

/** Things that were numbered to tell them apart belong together. */
const family = (object) => (object.name || object.shape?.type || "thing").replace(/ \d+$/, "");

function group({ name = "", shape = {}, roam }) {
  if (roam) return "Animals";
  if (shape.type === "water" || shape.type === "mister") return "Water and mist";
  if (shape.type === "terrain") return "Ground";
  if (shape.type === "tank") return "Tank and lamps";
  if (shape.type === "plant" || shape.type === "tree") return "Plants";
  if (shape.type === "rock") return "Rocks and wood";
  const words = `${name} ${shape.file ?? ""}`;
  if (HARD.test(name)) return "Rocks and wood";
  if (PLANTS.test(words)) return "Plants";
  if (HARD.test(words)) return "Rocks and wood";
  return HOUSING.test(words) ? "Tank and lamps" : "Everything else";
}

/** `[{ name, things: [{ name, count, shown, needed }] }]`, in a fixed order. */
export function thingsIn(scene, hidden = []) {
  const objects = Array.isArray(scene.objects) ? scene.objects : [];
  const stoodOn = new Set(objects.map((object) => object.on).filter(Boolean));
  const groups = new Map(ORDER.map((name) => [name, new Map()]));
  for (const object of objects) {
    const name = family(object);
    const things = groups.get(group(object));
    const thing = things.get(name) ?? { name, count: 0, shown: true, needed: false };
    thing.count += object.scatter?.count ?? 1;
    thing.needed ||= stoodOn.has(object.name);
    thing.shown = thing.needed || !hidden.includes(name);
    things.set(name, thing);
  }
  return [...groups].filter(([, things]) => things.size).map(([name, things]) => ({ name, things: [...things.values()] }));
}

/** The scene without the hidden things. What others stand on always stays. */
export function without(scene, hidden = []) {
  if (!hidden.length || !Array.isArray(scene.objects)) return scene;
  const stoodOn = new Set(scene.objects.map((object) => object.on).filter(Boolean));
  const objects = scene.objects.filter((object) => stoodOn.has(object.name) || !hidden.includes(family(object)));
  return { ...scene, objects };
}
