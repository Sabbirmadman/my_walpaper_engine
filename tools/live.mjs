// Live view: the app while it is being worked on. It rebuilds and restarts the
// engine whenever the code or artwork changes. Edits to a scene file show up
// without a restart.
//
//   node tools/live.mjs        the 3D engine, on http://localhost:4173
//   node tools/live.mjs 2d     the earlier flat version

import { spawn, execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readdirSync, rmSync, statSync, watch } from "node:fs";
import path from "node:path";

const flat = process.argv[2] === "2d";
const root = path.resolve(import.meta.dirname, "..", flat ? "." : "engine");
const program = flat ? "terrarium" : "terrarium-engine";
const watched = flat ? ["src", "assets", "Cargo.toml"] : ["src", "Cargo.toml"];
const port = Number(process.env.PORT ?? 4173);
const windows = process.platform === "win32";
const exe = windows ? ".exe" : "";
const copies = path.join(root, "target", "live");

// Clear copies left behind if an earlier live view was closed abruptly.
if (existsSync(copies)) {
  for (const old of readdirSync(copies).filter((file) => file.startsWith(`${program}-`))) {
    try {
      rmSync(path.join(copies, old));
    } catch {
      // Still running in another live view.
    }
  }
}

const app = flat
  ? await (await import("./flat.mjs")).createFlat({ root, port })
  : await (await import("../app/server.mjs")).createApp({ root, port, developing: true });
console.log(`Live view: ${app.url}`);

function report(status, detail = "") {
  console.log(status + (detail ? `\n${detail}` : ""));
  app.report(status, detail);
}

let building = false;
let buildAgain = false;
let builds = 0;

// Rust may have been installed after this terminal was opened, in which case
// its folders are only in the saved user settings.
function rustSettings() {
  const env = { ...process.env };
  for (const name of windows ? ["CARGO_HOME", "RUSTUP_HOME"] : []) {
    if (env[name]) continue;
    try {
      const saved = execFileSync("reg", ["query", "HKCU\\Environment", "/v", name], { encoding: "utf8", stdio: "pipe" });
      env[name] = saved.match(/REG_\w+\s+(.+)/)[1].trim();
    } catch {
      // Not set, so Rust is in its usual place.
    }
  }
  const home = env.CARGO_HOME ?? path.join(env.USERPROFILE ?? env.HOME, ".cargo");
  const cargo = path.join(home, "bin", `cargo${exe}`);
  return { env, cargo: existsSync(cargo) ? cargo : "cargo" };
}
const rust = rustSettings();

function build() {
  if (building) {
    buildAgain = true;
    return;
  }
  building = true;
  report("building");
  let output = "";
  const cargo = spawn(rust.cargo, ["build", "--message-format=short"], { cwd: root, env: rust.env });
  cargo.stderr.on("data", (data) => (output += data));
  cargo.on("error", (error) => (output += error.message));
  cargo.on("close", (code) => {
    building = false;
    if (buildAgain) {
      buildAgain = false;
      build();
    } else if (code === 0) {
      start();
    } else {
      // The last working version keeps running underneath.
      const errors = output.split(/\r?\n/).filter((line) => /error|-->/.test(line));
      report("failed", (errors.length ? errors.join("\n") : output).slice(0, 4000));
    }
  });
}

const finished = path.join(root, "target", "debug", `${program}${exe}`);

function start() {
  // Run a copy, because Windows won't let a running program be rebuilt.
  mkdirSync(copies, { recursive: true });
  const copy = path.join(copies, `${program}-${process.pid}-${++builds}${exe}`);
  copyFileSync(finished, copy);
  app.start(copy, () => rmSync(copy, { force: true }));
}

// Windows also reports files that were only read, so look whether one changed.
function lastChange() {
  const files = watched.flatMap((place) => {
    const whole = path.join(root, place);
    if (!statSync(whole).isDirectory()) return [whole];
    return readdirSync(whole, { recursive: true }).map((name) => path.join(whole, name));
  });
  return files.map((file) => {
    const about = statSync(file, { throwIfNoEntry: false });
    return about?.isFile() ? `${file} ${about.mtimeMs} ${about.size}` : "";
  }).join("\n");
}

let waiting;
let built = lastChange();
function buildIfChanged() {
  const now = lastChange();
  if (now === built) return;
  built = now;
  build();
}
for (const place of watched) {
  watch(path.join(root, place), { recursive: place !== "Cargo.toml" }, () => {
    clearTimeout(waiting);
    waiting = setTimeout(buildIfChanged, 300);
  });
}
// Building can take minutes, and until then the last version is better than a
// still picture.
if (existsSync(finished)) start();
build();
