// The asset gallery: every model, ground and room a wallpaper can use, with
// what it is, how large it is, how it moves, who made it and a picture. The
// words live in assets/models.json, next to the files, so that they travel with
// them. The database keeps what was measured and the pictures.

import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";

import { readModel } from "./glb.mjs";

const TABLE = `
  CREATE TABLE IF NOT EXISTS assets (
    file     TEXT PRIMARY KEY,           -- in the assets folder
    changed  INTEGER NOT NULL,           -- when the file was, in milliseconds
    size     INTEGER NOT NULL,           -- in bytes
    measured TEXT NOT NULL DEFAULT '{}', -- pieces, movements and sizes, from the file itself
    picture  BLOB,
    pictured INTEGER NOT NULL DEFAULT 0
  ) STRICT;
`;
export const KINDS = ["Animals", "Plants", "Rocks and wood", "Grounds", "Rooms and skies", "Other"];
const WORDS = "models.json";
const PLANT = /tree|fern|plant|moss|grass|flower|orchid|vine|lily|clover|cact|bromeliad|lea(f|ves)|anthurium|calathea|shrub|periwinkle/i;
const HARD = /rock|stone|pebble|ledge|trunk|wood|log|branch/i;

const cm = (units) => Math.round(units * 100) / 10;

/** The picture that came with the app for an asset. */
export const starterOf = (file) => `${file.replaceAll("/", "__").replace(/\.\w+$/, "")}.jpg`;

export function openAssets({ db, root, starters, studio, changed }) {
  db.exec(TABLE);
  const folder = path.join(root, "assets");
  const get = db.prepare("SELECT file, changed, size, measured, pictured, picture IS NOT NULL AS hasPicture FROM assets WHERE file = ?");
  const put = db.prepare(`INSERT INTO assets (file, changed, size, measured) VALUES (?, ?, ?, ?)
    ON CONFLICT (file) DO UPDATE SET changed = excluded.changed, size = excluded.size, measured = excluded.measured, pictured = 0`);
  const picture = db.prepare("SELECT picture FROM assets WHERE file = ?");
  const draw = db.prepare("UPDATE assets SET picture = ?, pictured = ? WHERE file = ?");

  /** Every model, folder of ground pictures and sky. The raw scans in `models` are not ready to use. */
  function files() {
    const inside = (name) => (existsSync(path.join(folder, name)) ? readdirSync(path.join(folder, name)).map((file) => (name ? `${name}/${file}` : file)) : []);
    const grounds = inside("textures").filter((name) => existsSync(path.join(folder, name, "color.jpg")));
    const skies = inside("skies").filter((name) => /\.(jpe?g|png|hdr)$/i.test(name));
    const models = readdirSync(folder, { recursive: true })
      .map((name) => name.split(path.sep).join("/"))
      .filter((name) => name.endsWith(".glb") && !name.startsWith("models/"));
    return [...models, ...grounds, ...skies];
  }

  function words() {
    try {
      return JSON.parse(readFileSync(path.join(folder, WORDS), "utf8"));
    } catch {
      return [];
    }
  }

  const written = (list) => `[\n${list.map((one) => `  ${JSON.stringify(one)}`).join(",\n")}\n]\n`;

  /** The file itself, or for a ground its colours. */
  const main = (file) => path.join(folder, file.startsWith("textures/") ? `${file}/color.jpg` : file);

  function measure(file) {
    const { mtimeMs, size } = statSync(main(file));
    const now = Math.round(mtimeMs);
    const known = get.get(file);
    if (known?.changed === now && known.size === size) return known;
    let measured = {};
    try {
      if (file.endsWith(".glb")) measured = readModel(main(file));
    } catch (error) {
      measured = { problem: error.message };
    }
    put.run(file, now, size, JSON.stringify(measured));
    const ready = path.join(starters, starterOf(file));
    if (!known && existsSync(ready)) draw.run(readFileSync(ready), Date.now(), file);
    return get.get(file);
  }

  function kindOf(file, about, measured) {
    if (KINDS.includes(about.kind)) return about.kind;
    if (file.startsWith("textures/")) return "Grounds";
    if (file.startsWith("skies/")) return "Rooms and skies";
    if (measured.whole) return "Animals";
    if (HARD.test(file)) return "Rocks and wood";
    return PLANT.test(file) ? "Plants" : "Other";
  }

  /** The files a scene uses, as they are written in it. */
  function usedBy(scene) {
    const used = new Set([scene?.objects ?? []].flat().map((object) => object?.shape?.file).filter(Boolean));
    if (scene?.sky?.picture) used.add(`skies/${path.posix.basename(scene.sky.picture)}`);
    for (const material of Object.values(scene?.materials ?? {})) {
      for (const layer of [material, material?.cover]) if (layer?.texture?.name) used.add(`textures/${layer.texture.name}`);
    }
    return used;
  }

  function all(scenes = []) {
    const about = new Map(words().map((entry) => [entry.file, entry]));
    const users = scenes.map(({ name, scene }) => [name, usedBy(scene)]);
    return files().map((file) => {
      const row = measure(file);
      const measured = JSON.parse(row.measured);
      const entry = about.get(file) ?? {};
      const { whole, low, high, pieces = [], movements = [], triangles, problem } = measured;
      return {
        ...entry,
        file,
        name: entry.name ?? path.basename(file).replace(/\.\w+$/, "").replace(/[-_]+/g, " ").replace(/ \d+$/, ""),
        what: entry.what ?? "",
        kind: kindOf(file, entry, measured),
        // Wide, high and deep, in centimetres.
        size: low && !whole ? low.map((from, axis) => cm(high[axis] - from)) : null,
        pieces: whole ? [] : pieces.map((piece) => ({ name: piece.name, size: piece.low.map((from, axis) => cm(piece.high[axis] - from)) })),
        movements,
        triangles,
        problem,
        bytes: row.size,
        usedIn: users.filter(([, used]) => used.has(file)).map(([name]) => name),
        hasPicture: Boolean(row.hasPicture),
        pictured: row.pictured,
      };
    });
  }

  /** A small stage for one model, with the camera where all of it shows. */
  function stage(file, part) {
    const { whole: alive, pieces, movements, low, high } = readModel(main(file));
    const shown = pieces.filter((piece) => !part || piece.name === part);
    if (!shown.length) throw new Error(`${file} has no piece "${part}". It has: ${pieces.map((piece) => piece.name).join(", ")}`);
    // Its legs may be spread wide in the file, so its length says more than its box.
    const { length = high[2] - low[2], origin = "" } = words().find((entry) => entry.file === file) ?? {};
    const inAir = origin.startsWith("middle");
    const list = alive || part || shown[0].low[1] < -0.1 * (shown[0].high[1] - shown[0].low[1]) ? [shown[0]] : shown.slice(0, 3);
    const reach = (piece) => (alive ? Math.max(length, (high[0] - low[0]) * 0.7) : Math.max(...[0, 1, 2].map((axis) => piece.high[axis] - piece.low[axis]), 0.01));
    // Everything is made about as large as a hand, or shadows and mist would be off.
    const scale = (list.length === 1 ? 3 : 2) / Math.max(...list.map(reach));
    const widths = list.map((piece) => (piece.high[0] - piece.low[0]) * scale + 0.35);
    const whole = widths.reduce((sum, width) => sum + width, 0);
    let x = -whole / 2;
    const objects = list.map((piece, i) => {
      const at = x + widths[i] / 2 - ((piece.low[0] + piece.high[0]) / 2) * scale;
      x += widths[i];
      const resting = movements.find(({ name }) => name === "idle") ?? movements.find(({ name }) => name === "rest") ?? movements[0];
      return {
        name: `model ${i + 1}`,
        position: [alive ? 0 : at, alive ? (inAir ? 1.1 : 0) : -piece.low[1] * scale, alive ? 0 : -((piece.low[2] + piece.high[2]) / 2) * scale],
        scale,
        shape: { type: "model", file, ...(alive ? (resting && { animation: resting.name }) : { parts: [piece.name] }) },
      };
    });
    const tall = alive ? (inAir ? 2.2 : 1.1) : Math.max(...list.map((piece) => (piece.high[1] - piece.low[1]) * scale));
    const far = alive ? 5.4 : Math.max(whole * 1.02, tall * 2.1, 3.6);
    return {
      name: "Stage",
      description: "",
      sky: { top: "#59625e", horizon: "#3a413e", ground: "#222725", brightness: 0.8 },
      camera: { position: [far * 0.3, tall * 0.5 + far * 0.42, far * 0.86], target: [0, tall * (alive ? 0.4 : 0.42), 0], fov: 34 },
      lights: [
        { type: "sun", direction: [-0.55, -0.75, -0.45], color: "#fff1dc", brightness: 1, shadows: true },
        { type: "lamp", position: [-4, 4, 5], color: "#dfe8ff", brightness: 0.5 },
      ],
      materials: { floor: { color: "#2c3230", roughness: 1 } },
      objects: [{ name: "floor", shape: { type: "cylinder", radius: 60, height: 0.2 }, position: [0, -0.1, 0], material: "floor" }, ...objects],
    };
  }

  const sizes = new Map();
  /** The pieces of a model and how long it is, read again only once a file has changed. */
  function sizeIn(file) {
    const when = (name) => statSync(path.join(folder, name), { throwIfNoEntry: false })?.mtimeMs;
    const now = `${when(file)} ${when(WORDS)}`;
    if (sizes.get(file)?.now === now) return sizes.get(file);
    const { pieces = [], low, high } = files().includes(file) ? JSON.parse(measure(file).measured) : {};
    // Its legs may be spread wide in the file, so the words know better.
    const length = words().find((entry) => entry.file === file)?.length ?? (low && high[2] - low[2]);
    sizes.set(file, { now, pieces, length });
    return sizes.get(file);
  }

  /** How much room an object of a scene takes, in the engine's units. */
  function sizeOf({ shape = {}, scale = 1, scatter }) {
    const [x, , z] = Array.isArray(scale) ? scale : [scale, scale, scale];
    const [small, large] = scatter?.sizes ?? [1, 1];
    const by = (small + large) / 2;
    let [wide, deep] = [shape.size?.[0] ?? 2 * (shape.radius ?? 0), shape.size?.[2] ?? 2 * (shape.radius ?? 0)];
    const { pieces, length } = shape.file ? sizeIn(shape.file) : { pieces: [] };
    const used = pieces.filter((piece) => !shape.parts?.length || shape.parts.includes(piece.name));
    const middle = (axis) => used.reduce((sum, piece) => sum + piece.high[axis] - piece.low[axis], 0) / used.length;
    if (used.length) [wide, deep] = [middle(0), middle(2)];
    const least = (value) => Math.max(value || shape.length || 0.5, 0.05);
    return { wide: least(wide) * x * by, deep: least(deep) * z * by, length: least(length ?? deep) * z * by };
  }

  const isPicture = (file) => file.startsWith("textures/") || /\.(jpe?g|png)$/i.test(file);
  /** A picture of the asset, or of one piece of it. */
  async function look(file, part) {
    if (!files().includes(file)) throw new Error(`There is no asset ${file}.`);
    if (isPicture(file)) return readFileSync(main(file));
    if (!file.endsWith(".glb")) throw new Error("This kind of file can't be shown.");
    return studio.photograph(stage(file, part));
  }

  const failed = new Set();
  /** Makes the pictures there are none of yet, for as long as they are `wanted()`. */
  async function drawMissing(wanted) {
    for (const file of files()) {
      if (!wanted()) return;
      const row = measure(file);
      if (row.pictured || isPicture(file) || !file.endsWith(".glb") || failed.has(`${file} ${row.changed}`)) continue;
      try {
        draw.run(await look(file), Date.now(), file);
        changed();
      } catch (error) {
        if (!wanted()) return;
        failed.add(`${file} ${row.changed}`);
        console.log(`No picture of ${file}: ${error.message}`);
      }
    }
  }

  /** Reads what is new, a little at a time, so that the gallery is there at once later. */
  async function prepare() {
    for (const file of files()) {
      if (existsSync(main(file))) measure(file);
      await new Promise(setImmediate);
    }
  }

  return {
    all,
    prepare,
    look,
    drawMissing,
    usedBy,
    sizeOf,
    has: (file) => files().includes(file),
    /** For the gallery. */
    picture(file) {
      if (!files().includes(file)) return null;
      return isPicture(file) ? readFileSync(main(file)) : picture.get(file)?.picture;
    },
    /** The list of words once an asset has moved. */
    moved: (from, to) => written(words().map((entry) => (entry.file === from ? { ...entry, file: to } : entry))),
    /** The list of words with this one changed or added. */
    describe(file, about) {
      if (!files().includes(file)) throw new Error(`There is no asset ${file}.`);
      const list = words();
      const at = list.findIndex((entry) => entry.file === file);
      const entry = { ...(list[at] ?? { file }), ...about };
      for (const [name, value] of Object.entries(entry)) if (value === null || value === "") delete entry[name];
      if (at < 0) list.push(entry);
      else list[at] = entry;
      return written(list);
    },
  };
}
