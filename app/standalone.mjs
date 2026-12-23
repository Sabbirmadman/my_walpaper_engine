// The app as people get it: the finished engine, with no need for its source
// code. The window starts this and opens the address it prints.
//
//   node standalone.mjs ENGINE RESOURCES

import { cpSync, existsSync, lstatSync, mkdirSync, readdirSync, rmSync, symlinkSync } from "node:fs";
import path from "node:path";

import { createApp } from "./server.mjs";

const [engine, resources] = process.argv.slice(2).map((name) => path.resolve(name));
const { HOME, LOCALAPPDATA, XDG_DATA_HOME } = process.env;
const places = {
  darwin: () => path.join(HOME, "Library/Application Support"),
  win32: () => LOCALAPPDATA,
  linux: () => XDG_DATA_HOME || path.join(HOME, ".local/share"),
};
// Everything a person makes stays here when the app is replaced by a newer one.
const home = process.env.TERRARIUM_HOME || path.join(places[process.platform](), "Terrarium");
const scenes = path.join(home, "scenes");
mkdirSync(scenes, { recursive: true });

// The app may have been moved since the last time.
for (const name of ["assets", "SCENES.md"]) {
  const link = path.join(home, name);
  if (lstatSync(link, { throwIfNoEntry: false })) rmSync(link, { recursive: lstatSync(link).isDirectory() });
  const from = path.join(resources, name);
  if (name === "assets") symlinkSync(from, link, "junction");
  else cpSync(from, link);
}
for (const file of readdirSync(path.join(resources, "scenes"))) {
  if (!existsSync(path.join(scenes, file))) cpSync(path.join(resources, "scenes", file), path.join(scenes, file));
}

const app = await createApp({ root: home });
app.start(engine);
console.log(`Terrarium: ${app.url}`);

function quit() {
  app.close();
  process.exit();
}
process.on("SIGTERM", quit);
process.on("SIGINT", quit);
// The window holds the other end, so this also ends if the window crashes.
process.stdin.on("end", quit).on("error", quit).resume();
