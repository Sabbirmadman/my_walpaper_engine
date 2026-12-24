// What is in a wallpaper, for the switches and numbers in Edit mode, and the same
// scene without what is switched off. The scene file itself is never changed here.

const ORDER = ["Animals", "Plants", "Rocks and wood", "Water and mist", "Ground", "Tank and lamps", "Everything else"];
const PLANTS = /tree|fern|plant|moss|grass|flower|orchid|vine|lil(y|ies)|clover|cact|bromeliad|lea(f|ves)|anthurium|calathea|shrub|bush|mushroom|ivy|reed|bamboo|palm/i;
const HARD = /rock|stone|pebble|ledge|cliff|boulder|grit|gravel|log\b|stump|wood|trunk|branch|root|shell|bone/i;
const HOUSING = /tank|jar|glass|lamp|light|housing|strip|table|plinth|stopper|lid|frame|shelf|stand|cork/i;

/** Things that were numbered to tell them apart belong together. */
const family = (object) => (object.name || object.shape?.type || "thing").replace(/ \d+$/, "");

const countOf = (object) => object.scatter?.count ?? 1;
const between = (low, value, high) => Math.max(low, Math.min(high, value));

/**
 * The floor that an animal lives over, or that something is spread on, in square
 * units. Either is written with the object, or it is that of a zone of the
 * scene. 0 if neither is there, which the engine then says.
 */
function floorOf({ roam, scatter }, zones) {
  const { within, area, zone } = roam ?? scatter;
  const [low, high] = within ?? zones?.[zone] ?? [];
  const floor = !roam && area ? area[0] * area[1] : (high?.[0] - low?.[0]) * (high?.[2] - low?.[2]);
  return floor > 0 ? floor : 0;
}

/**
 * How many of an object there is room for, or 0 if it has a place of its own.
 * `sizeOf(object)` is its width and depth, and for an animal its length.
 */
function roomFor(object, zones, sizeOf) {
  if (!object.roam && !object.scatter) return 0;
  const floor = floorOf(object, zones);
  if (!floor) return 0;
  const { wide, deep, length } = sizeOf(object);
  if (object.roam) {
    // Each has three times its length to itself, or it looks like a crowd.
    const room = floor / (3 * length) ** 2;
    return Math.max(countOf(object), between(3, Math.round(room), 40));
  }
  // Leaves may reach over each other.
  const room = (1.5 * floor) / (wide * deep);
  return Math.max(countOf(object), between(3, Math.round(room), 600));
}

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

/**
 * `[{ name, things: [{ name, count, most, shown, needed }] }]`, in a fixed order.
 * `most` is 0 for what can't be more or fewer. A scene can be written in any
 * way, so this may fail.
 */
export function thingsIn(scene, hidden = [], sizeOf = () => ({ wide: 1, deep: 1, length: 1 })) {
  const objects = Array.isArray(scene.objects) ? scene.objects : [];
  const stoodOn = new Set(objects.map((object) => object.on).filter(Boolean));
  const groups = new Map(ORDER.map((name) => [name, new Map()]));
  for (const object of objects) {
    const name = family(object);
    const things = groups.get(group(object));
    const thing = things.get(name) ?? { name, count: 0, most: 0, shown: true, needed: false, places: true };
    const room = roomFor(object, scene.zones, sizeOf);
    thing.count += countOf(object);
    thing.places &&= room > 0;
    thing.most = thing.places ? thing.most + room : 0;
    thing.needed ||= stoodOn.has(object.name);
    thing.shown = thing.needed || !hidden.includes(name);
    things.set(name, thing);
  }
  const plain = ({ places, ...thing }) => thing;
  return [...groups].filter(([, things]) => things.size).map(([name, things]) => ({ name, things: [...things.values()].map(plain) }));
}

/** How many each object gets when there are to be so many of a thing: a map from its place in the list. */
export function shared(scene, name, number) {
  const all = scene.objects.map((object, i) => ({ i, name: family(object), count: countOf(object) })).filter((one) => one.name === name);
  const before = all.reduce((sum, { count }) => sum + count, 0);
  let left = number;
  const parts = all.map(({ i, count }) => {
    const part = before ? (count * number) / before : number / all.length;
    left -= Math.floor(part);
    return { i, count: Math.floor(part), rest: part % 1 };
  });
  for (const part of parts.sort((a, b) => b.rest - a.rest).slice(0, left)) part.count++;
  return new Map(parts.map(({ i, count }) => [i, count]));
}

/** The scene without the hidden things. What others stand on always stays. */
export function without(scene, hidden = []) {
  if (!hidden.length || !Array.isArray(scene.objects)) return scene;
  const stoodOn = new Set(scene.objects.map((object) => object.on).filter(Boolean));
  const objects = scene.objects.filter((object) => stoodOn.has(object.name) || !hidden.includes(family(object)));
  return { ...scene, objects };
}
