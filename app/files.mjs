// The folders that belong to the person: scenes, assets and skills. An assistant
// can list, read, add, move and remove files there, and nowhere else. What is
// removed goes to a folder of its own and can be put back.

import {
  copyFileSync, existsSync, lstatSync, mkdirSync, readdirSync, readFileSync, realpathSync, renameSync, rmSync, statSync, writeFileSync,
} from "node:fs";
import path from "node:path";

/** What may be kept in each folder. */
const FOLDERS = {
  scenes: [".json"],
  assets: [".glb", ".jpg", ".jpeg", ".png", ".hdr", ".json", ".txt", ".md"],
  skills: [".md", ".txt", ".json", ".jpg", ".jpeg", ".png", ".py", ".mjs", ".js"],
};
/** Can be read, but not changed. */
const GUIDES = ["SCENES.md", "ANIMALS.md", "DINOSAURS.md"];
const PICTURES = { ".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".png": "image/png" };
/** Only these come in from elsewhere, so that nothing private can be read that way. */
const FROM_OUTSIDE = [".glb", ".jpg", ".jpeg", ".png", ".hdr"];
const LARGEST = 200_000_000;
const STARTS = { ".glb": "glTF", ".jpg": "\xff\xd8", ".jpeg": "\xff\xd8", ".png": "\x89PNG" };

export function createFiles({ root }) {
  const bin = path.join(root, "removed");
  for (const folder of Object.keys(FOLDERS)) mkdirSync(path.join(root, folder), { recursive: true });

  /** The whole path of a name such as `assets/fish.glb`, if it may be used. */
  function place(name, { write = false, folder = false } = {}) {
    if (typeof name !== "string" || !name || /[\0\\]/.test(name)) throw new Error("Give a path such as assets/fish.glb.");
    const parts = path.posix.normalize(name).split("/").filter(Boolean);
    const inner = parts.join("/");
    if (!write && GUIDES.includes(inner)) return path.join(root, inner);
    if (path.isAbsolute(name) || !Object.hasOwn(FOLDERS, parts[0]) || parts.some((part) => part.startsWith("."))) {
      throw new Error(`Only files in ${Object.keys(FOLDERS).join(", ")} can be used, and ${GUIDES.join(" and ")} can be read. Not: ${name}`);
    }
    if (!folder && parts.length < 2) throw new Error(`${name} is a folder.`);
    if (write && !FOLDERS[parts[0]].includes(path.extname(inner).toLowerCase())) {
      throw new Error(`${parts[0]} only holds ${FOLDERS[parts[0]].join(", ")} files.`);
    }
    const whole = path.join(root, inner);
    // A linked folder could lead somewhere else.
    let there = folder ? whole : path.dirname(whole);
    while (!existsSync(there)) there = path.dirname(there);
    const out = path.relative(realpathSync(root), realpathSync(there));
    if (out.startsWith("..") || path.isAbsolute(out)) throw new Error(`${name} leads out of the app's folder.`);
    return whole;
  }

  function existing(name) {
    const whole = place(name);
    if (!statSync(whole, { throwIfNoEntry: false })?.isFile()) throw new Error(`There is no ${name}.`);
    return whole;
  }

  /** Makes room for a file. Those that came with the app are links, and are never written through. */
  function clear(whole) {
    mkdirSync(path.dirname(whole), { recursive: true });
    if (lstatSync(whole, { throwIfNoEntry: false })?.isSymbolicLink()) rmSync(whole);
  }

  function put(whole, data) {
    const start = STARTS[path.extname(whole).toLowerCase()];
    if (start && data.subarray(0, start.length).toString("latin1") !== start) throw new Error(`That is not really a ${path.extname(whole)} file.`);
    clear(whole);
    writeFileSync(`${whole}.new`, data);
    renameSync(`${whole}.new`, whole);
  }

  function carry(from, to) {
    mkdirSync(path.dirname(to), { recursive: true });
    // What a link points to goes away with an old version of the app.
    if (lstatSync(from).isSymbolicLink()) {
      copyFileSync(from, to);
      rmSync(from);
    } else {
      renameSync(from, to);
    }
  }

  return {
    place,
    has: (name) => {
      try {
        return Boolean(existing(name));
      } catch {
        return false;
      }
    },
    list(name = "") {
      const folders = name ? [name] : Object.keys(FOLDERS);
      return folders.flatMap((folder) => {
        const whole = place(folder, { folder: true });
        if (!existsSync(whole)) throw new Error(`There is no folder ${folder}.`);
        return readdirSync(whole, { recursive: true })
          .filter((file) => !file.split(path.sep).some((part) => part.startsWith(".")))
          .map((file) => ({ path: path.posix.join(folder, file.split(path.sep).join("/")), about: statSync(path.join(whole, file), { throwIfNoEntry: false }) }))
          .filter(({ about }) => about?.isFile())
          .map(({ path, about }) => ({ path, size: about.size }));
      });
    },
    /** `{ text }`, or `{ picture, type }`. */
    read(name) {
      const whole = existing(name);
      const type = PICTURES[path.extname(whole).toLowerCase()];
      if (type) return { picture: readFileSync(whole), type };
      if (/\.(glb|hdr)$/i.test(whole)) throw new Error("That is not text. Use look_at_asset to see it.");
      return { text: readFileSync(whole, "utf8") };
    },
    write: (name, data) => put(place(name, { write: true }), Buffer.from(data)),
    /** Copies a file from elsewhere on this computer. */
    add(from, name) {
      const whole = place(name, { write: true });
      if (existsSync(whole)) throw new Error(`There already is a ${name}. Move or remove it first.`);
      const about = path.isAbsolute(from ?? "") && statSync(from, { throwIfNoEntry: false });
      if (!about?.isFile()) throw new Error("Give the whole path of a file on this computer.");
      if (about.size > LARGEST) throw new Error("That file is larger than 200 MB.");
      if (!FROM_OUTSIDE.includes(path.extname(from).toLowerCase())) throw new Error(`Only ${FROM_OUTSIDE.join(", ")} files can be added. Use write_file for text.`);
      if (path.extname(from).toLowerCase() !== path.extname(name).toLowerCase()) throw new Error("Keep the same kind of file.");
      put(whole, readFileSync(from));
    },
    move(from, to) {
      const whole = place(to, { write: true });
      if (existsSync(whole)) throw new Error(`There already is a ${to}.`);
      carry(existing(from), whole);
    },
    remove(name) {
      place(name, { write: true });
      const kept = path.join(bin, name);
      const from = existing(name);
      if (existsSync(kept)) renameSync(kept, `${kept}.${Date.now()}`);
      carry(from, kept);
    },
    restore(name) {
      const whole = place(name, { write: true });
      const kept = path.join(bin, name);
      if (!existsSync(kept)) throw new Error(`${name} was not removed.`);
      if (existsSync(whole)) throw new Error(`There is a new ${name} already.`);
      carry(kept, whole);
    },
    removed: () => (existsSync(bin) ? readdirSync(bin, { recursive: true, withFileTypes: true }) : [])
      .filter((entry) => entry.isFile() && !/\.\d{13}$/.test(entry.name))
      .map((entry) => path.relative(bin, path.join(entry.parentPath, entry.name)).split(path.sep).join("/")),
  };
}
