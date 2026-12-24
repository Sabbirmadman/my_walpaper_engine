// Makes the asset gallery's pictures that come with the app, so that it doesn't
// have to draw them all the first time. Run it after adding or changing models.
//
//   node tools/asset_pictures.mjs [WORDS]     only files with these words in their name

import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { DatabaseSync } from "node:sqlite";

import { openAssets, starterOf } from "../app/assets.mjs";
import { createStudio } from "../app/studio.mjs";

const root = path.resolve(import.meta.dirname, "../engine");
const out = path.resolve(import.meta.dirname, "../app/starters/assets");
const engine = path.join(root, `target/release/terrarium-engine${process.platform === "win32" ? ".exe" : ""}`);
if (!existsSync(engine)) throw new Error("Build the engine first: cargo build --release");
mkdirSync(out, { recursive: true });
const studio = createStudio({ root, engine: () => engine });
const assets = openAssets({ db: new DatabaseSync(":memory:"), root, starters: out, studio, changed() {} });
for (const { file } of assets.all()) {
  if (!file.endsWith(".glb") || !file.includes(process.argv[2] ?? "")) continue;
  const small = path.join(out, starterOf(file));
  writeFileSync(small, await assets.look(file));
  // Small enough to be kept with the code.
  if (process.platform === "darwin") execFileSync("sips", ["-Z", "640", "-s", "formatOptions", "82", small], { stdio: "ignore" });
  console.log(file);
}
