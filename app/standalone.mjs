// The app as people get it: the finished engine, with no need for its source
// code. The window starts this and opens the address it prints.
//
//   node standalone.mjs ENGINE RESOURCES

import { cpSync, existsSync, lstatSync, mkdirSync, readdirSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import path from "node:path";

import { homeFolder } from "./home.mjs";
import { createApp } from "./server.mjs";

const [engine, resources] = process.argv.slice(2).map((name) => path.resolve(name));
const home = homeFolder();
mkdirSync(home, { recursive: true });
for (const guide of ["SCENES.md", "ANIMALS.md", "DINOSAURS.md"]) cpSync(path.join(resources, guide), path.join(home, guide));

// What came with the app before, so that what a person removed stays away.
const list = path.join(home, "came-with-app.json");
const before = new Set(existsSync(list) ? JSON.parse(readFileSync(list, "utf8")) : []);
const now = ["scenes", "assets", "skills"].flatMap((folder) =>
  readdirSync(path.join(resources, folder), { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile() && !entry.name.startsWith("."))
    .map((entry) => path.relative(resources, path.join(entry.parentPath, entry.name))),
);
const WORDS = path.join("assets", "models.json");
for (const name of now) {
  const [from, to] = [path.join(resources, name), path.join(home, name)];
  const there = lstatSync(to, { throwIfNoEntry: false });
  if (name === WORDS && there) {
    // The person's own words stay, and what is new gets those of the app.
    const [own, ours] = [to, from].map((file) => JSON.parse(readFileSync(file, "utf8")));
    const known = new Set(own.map((entry) => entry.file));
    const more = ours.filter((entry) => !known.has(entry.file));
    if (more.length) writeFileSync(to, `[\n${[...own, ...more].map((entry) => `  ${JSON.stringify(entry)}`).join(",\n")}\n]\n`);
  } else if (there?.isSymbolicLink()) {
    // The app may have been moved since the last time.
    rmSync(to);
    symlinkSync(from, to);
  } else if (!there && !before.has(name)) {
    mkdirSync(path.dirname(to), { recursive: true });
    // Large files are only linked. All others can be changed.
    if (name.startsWith("assets") && name !== WORDS && process.platform !== "win32") symlinkSync(from, to);
    else cpSync(from, to);
  }
}
writeFileSync(list, JSON.stringify([...new Set([...before, ...now])]));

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
