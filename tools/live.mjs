// Live view: shows what the Rust app is drawing on a web page, and rebuilds and
// restarts it whenever the code or artwork changes. Edits to a scene file show
// up without a restart.
//
//   node tools/live.mjs        the 3D engine, on http://localhost:4173
//   node tools/live.mjs 2d     the earlier flat version

import { spawn, execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readdirSync, rmSync, watch } from "node:fs";
import { createServer } from "node:http";
import path from "node:path";
import { createInterface } from "node:readline";

const flat = process.argv[2] === "2d";
const root = path.resolve(import.meta.dirname, "..", flat ? "." : "engine");
const program = flat ? "terrarium" : "terrarium-engine";
const watched = flat ? ["src", "assets", "Cargo.toml"] : ["src", "Cargo.toml"];
const scenes = path.join(root, "scenes");
const port = Number(process.env.PORT ?? 4173);
const windows = process.platform === "win32";
const exe = windows ? ".exe" : "";
const copies = path.join(root, "target", "live");

const viewers = new Set();
const listeners = new Set();
let state = { status: "starting", detail: "", scene: "", problem: "" };
let sceneFile = "scenes/forest-pool.json";
let app = null;
let lastFrame = null;
let building = false;
let buildAgain = false;
let builds = 0;

function report(status, detail = "") {
  state = { ...state, status, detail };
  console.log(status + (detail ? `\n${detail}` : ""));
  tell();
}

function tell() {
  for (const listener of listeners) listener.write(`data: ${JSON.stringify(state)}\n\n`);
}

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

function start() {
  // Run a copy, because Windows won't let a running program be rebuilt.
  mkdirSync(copies, { recursive: true });
  const copy = path.join(copies, `${program}-${process.pid}-${++builds}${exe}`);
  copyFileSync(path.join(root, "target", "debug", `${program}${exe}`), copy);

  const next = spawn(copy, flat ? ["--preview"] : ["--preview", sceneFile], { cwd: root, stdio: ["pipe", "pipe", "pipe"] });
  const previous = app;
  let pending = Buffer.alloc(0);
  let errors = "";
  let started = false;
  next.stdin.on("error", () => {});
  createInterface({ input: next.stderr }).on("line", (line) => {
    // Notes about the scene file. Everything else is the app's own log.
    const [, kind, text] = line.match(/^@(scene|problem) (.*)/) ?? [];
    if (!kind) {
      errors = `${errors}${line}\n`.slice(-4000);
      if (/ERROR/.test(line) && !/vulkan::instance/.test(line)) console.log(line);
    } else if (app === next) {
      state = kind === "scene" ? { ...state, scene: text, problem: "" } : { ...state, problem: text };
      console.log(line);
      tell();
    }
  });
  next.stdout.on("data", (data) => {
    pending = Buffer.concat([pending, data]);
    while (pending.length >= 4 && pending.length >= 4 + pending.readUInt32LE(0)) {
      const end = 4 + pending.readUInt32LE(0);
      const frame = pending.subarray(4, end);
      pending = pending.subarray(end);
      if (!started) {
        started = true;
        previous?.stdin.end();
        report("running");
      }
      show(frame);
    }
  });
  next.on("close", (code) => {
    rmSync(copy, { force: true });
    if (app === next) {
      app = null;
      report("failed", errors || `the app stopped (${code})`);
    }
  });
  app = next;
  pauseWhenUnwatched();
}

function show(frame) {
  lastFrame = Buffer.concat([
    Buffer.from(`--frame\r\nContent-Type: image/jpeg\r\nContent-Length: ${frame.length}\r\n\r\n`),
    frame,
    Buffer.from("\r\n"),
  ]);
  for (const viewer of viewers) {
    // Skip frames for a slow page rather than falling behind.
    if (!viewer.writableNeedDrain) viewer.write(lastFrame);
  }
  pauseWhenUnwatched();
}

// With nobody watching, stop reading. The app then waits for us and uses no
// processor or graphics time.
function pauseWhenUnwatched() {
  if (!app) return;
  if (viewers.size === 0 && lastFrame) app.stdout.pause();
  else app.stdout.resume();
}

const flatInput = `view.onclick = (event) => {
    const box = view.getBoundingClientRect();
    send("click " + (event.clientX - box.left) / box.width + " " + (event.clientY - box.top) / box.height);
  };
  document.getElementById("lamp").onclick = () => send("key l");`;

const solidInput = `let moved = [0, 0], closer = 0, busy = false;
  // Send what has built up since the last reply, rather than every event.
  async function flush() {
    if (busy) return;
    busy = true;
    while (moved[0] || moved[1] || closer) {
      const commands = [];
      if (moved[0] || moved[1]) commands.push("drag " + moved.join(" "));
      if (closer) commands.push("zoom " + closer);
      moved = [0, 0];
      closer = 0;
      for (const command of commands) await send(command).catch(() => {});
    }
    busy = false;
  }
  view.onpointerdown = (event) => view.setPointerCapture(event.pointerId);
  view.onpointermove = (event) => {
    if (!event.buttons) return;
    const height = view.getBoundingClientRect().height;
    moved = [moved[0] + event.movementX / height, moved[1] + event.movementY / height];
    flush();
  };
  view.addEventListener("wheel", (event) => {
    event.preventDefault();
    closer -= Math.max(-3, Math.min(3, event.deltaY / 100));
    flush();
  }, { passive: false });
  document.getElementById("reset").onclick = () => send("reset");
  const picker = document.getElementById("scene");
  async function list() {
    const { files, open } = await (await fetch("/scenes")).json();
    picker.replaceChildren(...files.map((file) => new Option(file.replace(/\\.json$/, "").replaceAll("-", " "), file)));
    picker.value = open;
  }
  picker.onfocus = list;
  picker.onchange = () => send("open " + picker.value);
  list();`;

const page = `<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<title>Terrarium live view</title>
<style>
  html, body { margin: 0; height: 100%; background: #0b1110; color: #dfe9e4; font: 14px/1.5 system-ui, sans-serif; }
  body { display: grid; grid-template-rows: 1fr auto; }
  main { min-height: 0; display: grid; place-items: center; }
  img { max-width: 100%; max-height: 100%; min-height: 0; cursor: pointer; }
  footer { display: flex; flex-wrap: wrap; gap: 4px 20px; align-items: center; padding: 10px 16px; border-top: 1px solid #24302c; }
  #status { font-weight: 600; }
  #status::before { content: ""; display: inline-block; width: 9px; height: 9px; margin-right: 8px; border-radius: 50%; background: #e0b34c; }
  #status.running::before { background: #58c48a; }
  #status.failed::before { background: #e5695e; }
  button { font: inherit; color: inherit; background: #1b2623; border: 1px solid #35453f; border-radius: 6px; padding: 4px 12px; cursor: pointer; }
  button:hover { background: #25332f; }
  select { font: inherit; color: inherit; background: #1b2623; border: 1px solid #35453f; border-radius: 6px; padding: 4px 8px; }
  .solid img { cursor: grab; touch-action: none; }
  .solid img:active { cursor: grabbing; }
  span.help { color: #93a69e; }
  #about { flex-basis: 100%; margin: 0; }
  #about:empty { display: none; }
  pre { flex-basis: 100%; margin: 4px 0 0; max-height: 30vh; overflow: auto; white-space: pre-wrap; color: #f0a79f; }
  pre:empty { display: none; }
</style>
<body class="${flat ? "flat" : "solid"}">
<main><img id="view" draggable="false" alt="Live picture from the terrarium app"></main>
<footer>
  <span id="status" role="status">Connecting</span>
  ${
    flat
      ? `<button id="lamp">Lamp on or off</button>
  <span class="help">Click the water to feed the fish.</span>`
      : `<label>Scene <select id="scene"></select></label>
  <button id="reset">Reset view</button>
  <span class="help">Drag to look around. Scroll to move closer.</span>`
  }
  <p id="about"></p>
  <pre id="detail"></pre>
</footer>
<script>
  const view = document.getElementById("view");
  const status = document.getElementById("status");
  const send = (command) => fetch("/input", { method: "POST", body: command });
  const names = { starting: "Starting", building: "Building the latest change", running: "Live", failed: "Build problem" };
  view.src = "/stream?" + Date.now();
  ${flat ? flatInput : solidInput}
  const events = new EventSource("/events");
  let lost = false;
  events.onmessage = (event) => {
    const { status: now, detail, problem, scene } = JSON.parse(event.data);
    status.textContent = names[now];
    status.className = now;
    document.getElementById("detail").textContent = detail || (problem && "Scene file: " + problem);
    document.getElementById("about").textContent = scene;
    if (lost) location.reload();
  };
  events.onerror = () => { lost = true; status.textContent = "Live view stopped"; status.className = "failed"; };
</script>
</html>`;

function sceneFiles() {
  return existsSync(scenes) ? readdirSync(scenes).filter((file) => file.endsWith(".json")) : [];
}

const server = createServer((request, response) => {
  // Only this computer's own pages may use it.
  const local = /^(localhost|127\.0\.0\.1)(:\d+)?$/;
  const origin = request.headers.origin?.replace(/^https?:\/\//, "");
  if (!local.test(request.headers.host ?? "") || (origin && origin !== request.headers.host)) {
    response.writeHead(403).end();
    return;
  }
  const url = request.url.split("?")[0];
  if (url === "/") {
    response.writeHead(200, { "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-store" }).end(page);
  } else if (url === "/stream") {
    response.writeHead(200, { "Content-Type": "multipart/x-mixed-replace; boundary=frame", "Cache-Control": "no-store" });
    viewers.add(response);
    if (lastFrame) response.write(lastFrame);
    response.on("close", () => {
      viewers.delete(response);
      pauseWhenUnwatched();
    });
    pauseWhenUnwatched();
  } else if (url === "/events") {
    response.writeHead(200, { "Content-Type": "text/event-stream", "Cache-Control": "no-store" });
    response.write(`data: ${JSON.stringify(state)}\n\n`);
    listeners.add(response);
    response.on("close", () => listeners.delete(response));
  } else if (url === "/scenes") {
    const list = { files: sceneFiles(), open: path.basename(sceneFile) };
    response.writeHead(200, { "Content-Type": "application/json", "Cache-Control": "no-store" }).end(JSON.stringify(list));
  } else if (url === "/input" && request.method === "POST") {
    let body = "";
    request.on("data", (data) => (body = (body + data).slice(0, 200)));
    request.on("end", () => {
      let command = body.replace(/[\r\n]/g, " ");
      const [, wanted] = command.match(/^open (.*)/) ?? [];
      if (wanted !== undefined) {
        // Only files that are in the scenes folder.
        if (!sceneFiles().includes(wanted)) return response.writeHead(404).end();
        sceneFile = `scenes/${wanted}`;
        command = `open ${sceneFile}`;
      }
      app?.stdin.write(command + "\n");
      response.writeHead(204).end();
    });
  } else {
    response.writeHead(404).end();
  }
});
server.listen(port, "127.0.0.1", () => console.log(`Live view: http://localhost:${port}`));

// Clear copies left behind if an earlier live view was closed abruptly.
if (existsSync(copies)) {
  for (const old of readdirSync(copies)) {
    try {
      rmSync(path.join(copies, old));
    } catch {
      // Still running in another live view.
    }
  }
}

let waiting;
for (const place of watched) {
  watch(path.join(root, place), { recursive: place !== "Cargo.toml" }, () => {
    clearTimeout(waiting);
    waiting = setTimeout(build, 300);
  });
}
build();
