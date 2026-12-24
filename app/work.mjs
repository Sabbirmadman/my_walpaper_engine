// Does what an assistant asks for over MCP. Everything ends up in the same files
// the app itself uses, so the person sees it at once and can undo it.

import { existsSync, readFileSync } from "node:fs";
import path from "node:path";

import { KINDS } from "./assets.mjs";
import { applied, named, pretty } from "./scenefile.mjs";
import { listSkills, writeSkill } from "./skills.mjs";
import { TOOLS } from "./tools.mjs";

const PROBLEM = {
  inside: "is inside", floats: "floats", hangs: "hangs over the ground", buried: "is buried", dry: "is out of the water",
  underground: "is partly in the ground", outside: "sticks out of the glass",
};

const say = (value) => ({ content: [{ type: "text", text: typeof value === "string" ? value : JSON.stringify(value, null, 1) }] });
const show = (picture, type = "image/jpeg") => ({ content: [{ type: "image", data: picture.toString("base64"), mimeType: type }] });

/**
 * `current()` is the open wallpaper's file, `open(file)` shows one, `view()` is
 * the picture on screen, or nothing while something else is drawn over it.
 */
export function createWork({ root, wallpapers, assets, files, studio, graphics, current, open, view }) {
  const scenePath = (file) => path.join(root, "scenes", file);
  const known = (file = current()) => {
    const name = String(file ?? "").replace(/^scenes\//, "");
    if (!wallpapers.has(name)) throw new Error(`There is no wallpaper ${name}. overview lists them.`);
    return name;
  };
  const read = (file) => named(JSON.parse(readFileSync(scenePath(file), "utf8")));
  const scenes = () => wallpapers.all().flatMap(({ file, name }) => {
    try {
      return [{ file, name, scene: read(file) }];
    } catch {
      return []; // One with a mistake in it uses nothing for now.
    }
  });

  async function right(scene) {
    const mistake = await studio.check(scene);
    if (mistake) throw new Error(`Nothing was changed, because the scene has a mistake: ${mistake}`);
  }

  /** Keeps the version before, and puts the new one in its place. */
  function save(file, scene, words, who) {
    const before = existsSync(scenePath(file)) ? readFileSync(scenePath(file), "utf8") : null;
    files.write(`scenes/${file}`, typeof scene === "string" ? scene : pretty(scene));
    if (before !== null) wallpapers.history.push(file, before, words ?? "", who);
  }

  function freeName(name) {
    const plain = String(name ?? "").toLowerCase().normalize("NFKD").replace(/[^a-z0-9]+/g, "-");
    const base = plain.replace(/^-|-$/g, "").slice(0, 40) || "terrarium";
    let free = base;
    for (let i = 2; existsSync(scenePath(`${free}.json`)); i++) free = `${base}-${i}`;
    return `${free}.json`;
  }

  async function problems(scene) {
    const { count, things, problems } = await studio.inspect(scene);
    if (!count) return `Everything sits right (${things} things looked at).`;
    const lines = problems.slice(0, 40).map(({ name, copy, what, other, mm, at }) =>
      `- ${name} ${copy} ${PROBLEM[what] ?? what}${other ? ` ${other}` : ""}, ${Math.round(mm)} mm${at ? `, at ${at.map((part) => Number(part.toFixed(2))).join(", ")}` : ""}`);
    return `${count} problems in ${things} things, the worst first:\n${lines.join("\n")}`;
  }

  /** How a wallpaper gets on by itself, and which kinds do not last. */
  async function lived(scene, days) {
    if (!scene.objects?.some((one) => one.roam?.life)) return "Nothing in it has a life yet. SCENES.md says how, under Things that live.";
    const { speed, animals, food, ...all } = await studio.live(scene, days);
    const kinds = Object.entries(animals).map(([name, { egg = 0, young, grown, old = 0, dead, fewest }]) =>
      `- ${name}: ${egg} eggs, ${young} young, ${grown} grown, ${old} old, ${dead} dead. Never fewer than ${fewest ?? young + grown + old}, eggs included${egg + young + grown + old ? "" : ". THEY DIED OUT"}`);
    const left = Object.entries(food).map(([kind, { places, left }]) => `- ${kind}: ${Math.round(left * 100)}% there, in ${places} places`);
    return `After ${all.days} days: ${all.born} born, ${all.died} died of age or hunger, ${all.eaten} eaten by hunters, ${all.meals} meals, ${all.pieces} pieces of bodies carried off, ${all.rotted} rotted.
Life went ${speed} times as fast as they move${speed > 1 ? ", so they eat less often and more at once, and hunters catch less than they really would" : ""}.${all.days < days * 0.95 ? ` There was not enough time for all ${days} days.` : ""}

${kinds.join("\n")}

Food:
${left.join("\n") || "- none"}`;
  }

  /** What an asset is, short enough for a list of all of them. */
  function brief({ file, name, kind, what, length, size, pieces, movements, triangles, by, licence, usedIn, ...more }) {
    const extra = Object.fromEntries(["origin", "animations", "scale for its true size"].filter((key) => more[key]).map((key) => [key, more[key]]));
    return {
      file, name, kind, what, ...(length && { length }), ...(size && { "size in cm": size }), ...extra,
      ...(pieces.length > 1 && { pieces: pieces.map((piece) => `${piece.name} ${piece.size.join("x")} cm`) }),
      ...(movements.length && { movements: movements.map((one) => `${one.name} ${one.seconds} s`) }),
      ...(triangles && { triangles }), ...(by && { by }), ...(licence && { licence }), ...(usedIn.length && { usedIn }),
    };
  }

  const DO = {
    overview() {
      const all = assets.all();
      return say({
        open: current(),
        wallpapers: wallpapers.all().filter((one) => !one.removed).map(({ file, name, description }) => ({ file, name, description })),
        assets: Object.fromEntries(KINDS.map((kind) => [kind, all.filter((one) => one.kind === kind).length]).filter(([, count]) => count)),
        skills: listSkills(root),
      });
    },
    open_wallpaper({ file }) {
      open(known(file));
      return say("It is on screen.");
    },
    read_scene: ({ file }) => say(pretty(read(known(file)))),
    async make_scene({ scene, words }, who) {
      const whole = named(scene);
      await right(whole);
      const file = freeName(whole.name);
      save(file, whole, words, who);
      wallpapers.made(file, who, words ?? "");
      open(file);
      return say(`Made ${file}, and it is on screen. ${await problems(whole)}`);
    },
    async change_scene({ file, changes, words }, who) {
      const name = known(file);
      const after = applied(read(name), changes);
      await right(after);
      // It may have been edited in the meantime.
      save(name, applied(read(name), changes), words, who);
      if (name !== current()) open(name);
      return say(`Changed ${name}. ${await problems(after)}`);
    },
    undo_change({ file }) {
      const name = known(file);
      const before = wallpapers.history.pop(name);
      if (before === undefined) throw new Error("There is no earlier version.");
      files.write(`scenes/${name}`, before);
      return say("The last change is undone.");
    },
    read_graphics: () => say(graphics.about() ?? "The engine is still starting. Try again in a moment."),
    set_graphics({ where, preset, settings, pictures_a_second }) {
      if (preset === undefined && settings === undefined && pictures_a_second === undefined) throw new Error("Say what to change. read_graphics lists what there is.");
      graphics.choose({ where, preset, settings, fps: pictures_a_second });
      return say(where === "desktop" ? "Changed for the wallpaper on the desktop." : "Changed for the page.");
    },
    check_scene: async ({ file }) => say(await problems(read(known(file)))),
    check_life: async ({ file, days = 20 }) => say(await lived(read(known(file)), Math.min(100, Math.max(1, days)))),
    async look({ file, camera }) {
      const name = known(file);
      const seen = !camera && name === current() && view();
      return show(seen || (await studio.photograph(camera ? { ...read(name), camera } : read(name))));
    },

    find_assets({ words = "", kind }) {
      const wanted = words.toLowerCase().split(/\s+/).filter(Boolean);
      const found = assets.all(scenes()).filter((one) => {
        const about = `${one.file} ${one.name} ${one.kind} ${one.what}`.toLowerCase();
        return (!kind || one.kind === kind) && wanted.every((word) => about.includes(word));
      });
      return say(found.length ? `[\n${found.map((one) => JSON.stringify(brief(one))).join(",\n")}\n]` : "Nothing like that. Leave out the words to see everything.");
    },
    look_at_asset: async ({ file, piece }) => show(await assets.look(file, piece)),
    describe_asset({ file, ...about }) {
      files.write("assets/models.json", assets.describe(file, about));
      return say("Written down.");
    },

    list_files({ folder }) {
      const removed = files.removed();
      const lines = files.list(folder).map(({ path, size }) => `${path} ${size}`);
      return say(`${lines.join("\n") || "It is empty."}${removed.length ? `\n\nRemoved, and can be put back:\n${removed.join("\n")}` : ""}`);
    },
    read_file({ path: name }) {
      const { text, picture, type } = files.read(name);
      return picture ? show(picture, type) : say(text);
    },
    async write_file({ path: name, text }, who) {
      const scene = name.match(/^scenes\/([^/]+\.json)$/)?.[1];
      if (name.endsWith(".json")) JSON.parse(text);
      files.place(name, { write: true });
      if (scene) {
        await right(text);
        const fresh = !wallpapers.has(scene);
        save(scene, text, "", who);
        if (fresh) wallpapers.made(scene, who, "");
      } else {
        files.write(name, text);
      }
      return say(`Written: ${name}`);
    },
    add_file({ from, path: name }) {
      files.add(from, name);
      return say(`Added ${name}.${name.startsWith("assets/") ? " Say what it is with describe_asset." : ""}`);
    },
    move_file({ from, to }, who) {
      const inner = (name) => name.replace(/^assets\//, "");
      if (from.startsWith("scenes/")) throw new Error("A wallpaper keeps its file name. Change its name with change_scene.");
      if (from.startsWith("assets/") !== to.startsWith("assets/")) throw new Error("Assets stay in assets.");
      const users = scenes().filter(({ scene }) => assets.usedBy(scene).has(inner(from)));
      if (users.length && /^assets\/(textures|skies)\//.test(from)) throw new Error(`Used in ${users.map((one) => one.name).join(", ")}, which finds it by its place.`);
      files.move(from, to);
      if (from.startsWith("assets/")) files.write("assets/models.json", assets.moved(inner(from), inner(to)));
      for (const { file, scene } of users) {
        for (const object of scene.objects) if (object.shape?.file === inner(from)) object.shape.file = inner(to);
        save(file, scene, `Moved ${inner(from)}`, who);
      }
      return say(`Moved to ${to}.${users.length ? ` Changed to match: ${users.map((one) => one.name).join(", ")}.` : ""}`);
    },
    remove_file({ path: name, even_if_used: anyway }) {
      const ground = name.match(/^assets\/(textures\/[^/]+)/)?.[1];
      const inner = ground ?? name.replace(/^assets\//, "");
      const users = name.startsWith("assets/") ? scenes().filter(({ scene }) => assets.usedBy(scene).has(inner)) : [];
      if (users.length && anyway !== true) throw new Error(`It stays, because it is used in ${users.map((one) => one.name).join(", ")}.`);
      if (name === "assets/models.json") throw new Error("The gallery needs that one.");
      if (name === `scenes/${current()}`) throw new Error("That wallpaper is on screen. Open another one first.");
      files.remove(name);
      return say(`Removed ${name}. restore_file puts it back.`);
    },
    restore_file({ path: name }) {
      files.restore(name);
      return say(`${name} is back.`);
    },

    read_skill({ name }) {
      const skill = listSkills(root).find((one) => one.name === name);
      if (!skill) throw new Error(`There is no skill ${name}. overview lists them.`);
      const more = skill.files.length ? `\n\nMore files, for read_file:\n${skill.files.map((file) => `skills/${name}/${file}`).join("\n")}` : "";
      return say(files.read(`skills/${name}/SKILL.md`).text + more);
    },
    save_skill(skill) {
      files.write(`skills/${skill.name}/SKILL.md`, writeSkill(skill));
      return say(`Kept as ${skill.name}.`);
    },
  };

  return {
    /** Runs one tool. `who` is the assistant, for the wallpaper's history. */
    async run(name, about, who) {
      const tool = TOOLS.find((one) => one.name === name);
      if (!tool || !Object.hasOwn(DO, name)) throw new Error(`There is no tool ${name}.`);
      const { required, properties } = tool.inputSchema;
      const given = about ?? {};
      const missing = required.filter((field) => given[field] === undefined);
      if (missing.length) throw new Error(`${name} needs ${missing.join(" and ")}.`);
      for (const [field, value] of Object.entries(given)) {
        if (!Object.hasOwn(properties, field)) throw new Error(`${name} has no field ${field}. It takes: ${Object.keys(properties).join(", ") || "nothing"}.`);
        const { type } = properties[field];
        const is = Array.isArray(value) ? "array" : typeof value;
        if (type && is !== type) throw new Error(`${field} must be ${type === "object" || type === "array" ? "an" : "a"} ${type}.`);
      }
      return DO[name](given, who);
    },
  };
}
