// Pictures for the gallery. A wallpaper's is taken again once its scene, a model
// in it or the engine has changed, always from the scene's own camera and at its
// own hour. They are made one at a time and only while somebody looks at the
// gallery, as the engine on the page rests then.

import { createHash } from "node:crypto";
import { createReadStream, statSync } from "node:fs";
import path from "node:path";

/** Pictures until water falls and mist lies as they do later on. */
const LIVELY = 150;

/**
 * `wallpapers`, `assets` and `studio` are the app's, `engine()` is the program,
 * `scene(file)` a wallpaper as it is drawn, and `changed()` is told of each new one.
 */
export function createPictures({ root, wallpapers, assets, studio, engine, scene, changed }) {
  let shelf = "";
  let busy = false;
  let closed = false;
  const failed = new Set();
  const programs = new Map();

  /** What the engine is, as a new one may draw everything differently. */
  async function program() {
    const file = engine();
    if (!file) return "";
    const known = `${file} ${statSync(file, { throwIfNoEntry: false })?.mtimeMs}`;
    if (!programs.has(known)) {
      const hash = createHash("sha1");
      for await (const part of createReadStream(file)) hash.update(part);
      programs.clear();
      programs.set(known, hash.digest("hex"));
    }
    return programs.get(known);
  }

  /** Everything a picture is made from, in short. */
  function sourceOf(drawn, by) {
    const files = [...assets.usedBy(JSON.parse(drawn))].map((file) => {
      const about = statSync(path.join(root, "assets", file), { throwIfNoEntry: false });
      return `${file} ${about?.mtimeMs} ${about?.size}`;
    });
    return createHash("sha1").update([by, drawn, ...files.sort()].join("\n")).digest("hex");
  }

  async function renewWallpapers() {
    const by = await program();
    if (!by) return;
    // Those without any come first.
    const all = wallpapers.all().filter((one) => !one.removed).sort((a, b) => a.hasPicture - b.hasPicture);
    for (const { file, source } of all) {
      if (shelf !== "wallpapers") return;
      let wanted = "";
      try {
        const drawn = scene(file);
        wanted = sourceOf(drawn, by);
        if (wanted === source || failed.has(wanted)) continue;
        wallpapers.savePicture(file, await studio.photograph(drawn, LIVELY), wanted);
        changed();
      } catch (error) {
        if (closed) return;
        failed.add(wanted);
        console.log(`No picture of ${file}: ${error.message}`);
      }
    }
  }

  return {
    /** What somebody looks at in the gallery, or nothing. */
    async show(what) {
      shelf = what;
      if (busy || !shelf) return;
      busy = true;
      failed.clear(); // It may work this time.
      try {
        // They may go to another shelf meanwhile.
        for (let at = ""; at !== shelf; ) {
          at = shelf;
          if (at === "wallpapers") await renewWallpapers();
          if (at === "assets") await assets.drawMissing(() => shelf === "assets");
        }
      } finally {
        busy = false;
      }
    },
    close() {
      closed = true;
      shelf = "";
    },
  };
}
