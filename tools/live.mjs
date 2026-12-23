// Live view: shows what the Rust app is drawing on a web page, and rebuilds and
// restarts it whenever the code or artwork changes. Edits to a scene file show
// up without a restart.
//
//   node tools/live.mjs        the 3D engine, on http://localhost:4173
//   node tools/live.mjs 2d     the earlier flat version

import { spawn, execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readdirSync, rmSync, statSync, watch } from "node:fs";
import { createServer } from "node:http";
import path from "node:path";
import { createInterface } from "node:readline";

import { createDescriber } from "./describe.mjs";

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
let state = { status: "starting", detail: "", scene: "", problem: "", usage: null, build: null, check: null };
let sceneFile = "scenes/forest-pool.json";
// What the editor view shows. A new build of the engine is told again.
let tools = { grid: false, outline: false, steps: true };
let showingSteps = false;
// The program whose picture is shown. A newer one takes over with its first
// picture, and every other one is told to stop, so there is never more than one.
let app = null;
const programs = new Set();
let running = "";
let lastFrame = null;
let lastPicture = null;
let building = false;
let buildAgain = false;
let builds = 0;

function report(status, detail = "") {
  state = { ...state, status, detail };
  console.log(status + (detail ? `\n${detail}` : ""));
  tell();
}

function tell() {
  // Things get their place one after the other only while somebody makes a scene.
  const wanted = tools.steps && Boolean(describer?.state().busy);
  if (wanted !== showingSteps) {
    showingSteps = wanted;
    app?.stdin.write(`build ${wanted ? "on" : "off"}\n`);
  }
  for (const listener of listeners) listener.write(news());
}

function news() {
  return `data: ${JSON.stringify({ ...state, tools, work: describer?.state(), file: path.basename(sceneFile) })}\n\n`;
}

const describer = flat
  ? null
  : createDescriber({
      root,
      engine: () => running,
      show(file) {
        if (path.dirname(file) === scenes) sceneFile = `scenes/${path.basename(file)}`;
        app?.stdin.write(`open ${file}\n`);
      },
      current: () => path.join(root, sceneFile),
      view: () => lastPicture,
      tell,
    });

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

  const number = builds;
  const next = spawn(copy, flat ? ["--preview"] : ["--preview", sceneFile], { cwd: root, stdio: ["pipe", "pipe", "pipe"] });
  programs.add(next);
  let pending = Buffer.alloc(0);
  let errors = "";
  let started = false;
  let frames = 0;
  let since = Date.now();
  next.stdin.on("error", () => {});
  createInterface({ input: next.stderr }).on("line", (line) => {
    // Notes about the scene file. Everything else is the app's own log.
    const [, kind, text] = line.match(/^@(scene|problem|usage|build|check) (.*)/) ?? [];
    if (kind === "usage") {
      if (app !== next) return;
      state = { ...state, usage: { ...JSON.parse(text), fps: Math.round((frames * 1000) / (Date.now() - since)) } };
      frames = 0;
      since = Date.now();
      tell();
    } else if (!kind) {
      errors = `${errors}${line}\n`.slice(-4000);
      if (/ERROR/.test(line) && !/vulkan::instance/.test(line)) console.log(line);
    } else if (kind === "build" || kind === "check") {
      if (app !== next) return;
      try {
        const found = JSON.parse(text);
        if (kind === "check") state = { ...state, check: { count: found.count, things: found.things, problems: found.problems.slice(0, 40) } };
        else state = { ...state, build: found.done ? null : found };
        tell();
      } catch {
        // Meant for a person.
      }
    } else if (app === next || !started) {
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
        // An older build that was slow to start is no longer wanted.
        if (number < builds && app) {
          next.stdin.end();
          return;
        }
        app = next;
        running = copy;
        for (const other of programs) if (other !== next) other.stdin.end();
        if (tools.grid) next.stdin.write("grid on\n");
        if (tools.outline) next.stdin.write("outline all\n");
        if (showingSteps) next.stdin.write("build on\n");
        state = { ...state, build: null };
        report("running");
      }
      if (app !== next) return;
      frames++;
      show(frame);
    }
  });
  next.on("close", (code) => {
    programs.delete(next);
    rmSync(copy, { force: true });
    if (app === next) app = null;
    // One that stops before its first picture leaves the last good one running.
    if (!app && programs.size === 0) report("failed", errors || `the app stopped (${code})`);
    else if (!started && number === builds) report("failed", errors.slice(-1500));
  });
}

function show(frame) {
  lastPicture = frame;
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

const solidInput = `let moved = [0, 0], slid = [0, 0], closer = 0, busy = false;
  // Send what has built up since the last reply, rather than every event.
  async function flush() {
    if (busy) return;
    busy = true;
    while (moved[0] || moved[1] || slid[0] || slid[1] || closer) {
      const commands = [];
      if (moved[0] || moved[1]) commands.push("drag " + moved.join(" "));
      if (slid[0] || slid[1]) commands.push("pan " + slid.join(" "));
      if (closer) commands.push("zoom " + closer);
      moved = [0, 0];
      slid = [0, 0];
      closer = 0;
      for (const command of commands) await send(command).catch(() => {});
    }
    busy = false;
  }
  let far = 0;
  view.onpointerdown = (event) => { far = 0; view.setPointerCapture(event.pointerId); };
  // A click without moving chooses what is there.
  view.onpointerup = (event) => {
    if (event.button !== 0 || far > 5) return;
    const box = view.getBoundingClientRect();
    send("pick " + (event.clientX - box.left) / box.width + " " + (event.clientY - box.top) / box.height);
  };
  // The browser would scroll by itself with the middle button, and open a menu
  // with the right one.
  view.onmousedown = (event) => { if (event.button === 1) event.preventDefault(); };
  view.onauxclick = view.oncontextmenu = (event) => event.preventDefault();
  view.onpointermove = (event) => {
    if (!event.buttons) return;
    far += Math.abs(event.movementX) + Math.abs(event.movementY);
    const height = view.getBoundingClientRect().height;
    // Left turns. Middle, right, or left with Shift slides the view.
    const way = event.buttons & 6 || event.shiftKey ? slid : moved;
    way[0] += event.movementX / height;
    way[1] += event.movementY / height;
    flush();
  };
  view.addEventListener("wheel", (event) => {
    event.preventDefault();
    closer -= Math.max(-3, Math.min(3, event.deltaY / 100));
    flush();
  }, { passive: false });
  document.getElementById("reset").onclick = () => send("reset");
  const switches = {
    grid: (on) => "grid " + (on ? "on" : "off"),
    outline: (on) => "outline " + (on ? "all" : "off"),
    steps: (on) => "steps " + (on ? "on" : "off"),
  };
  for (const [name, command] of Object.entries(switches)) {
    const button = document.getElementById(name);
    button.onclick = () => send(command(button.getAttribute("aria-pressed") !== "true"));
  }
  document.getElementById("again").onclick = () => send("build again");
  document.getElementById("check").onclick = () => send("check json");
  document.getElementById("close").onclick = () => { document.getElementById("found").hidden = true; };
  const kinds = { inside: "is inside", floats: "floats", hangs: "hangs over the ground", buried: "is buried", underground: "is partly in the ground", outside: "sticks out of the glass" };
  let lastCheck = "";
  function showTools({ tools, build, check }) {
    for (const name of Object.keys(switches)) document.getElementById(name).setAttribute("aria-pressed", tools[name]);
    document.getElementById("placing").textContent = build ? "Placing " + build.step + " of " + build.of + ": " + build.name + (build.copies > 1 ? ", " + build.copies + " of them" : "") : "";
    const now = JSON.stringify(check);
    if (!check || now === lastCheck) return;
    lastCheck = now;
    document.getElementById("count").textContent = check.count === 0 ? "Everything sits right (" + check.things + " things)" : check.count + (check.count === 1 ? " problem" : " problems") + " in " + check.things + " things";
    document.getElementById("problems").replaceChildren(...check.problems.map((one) => {
      const row = document.createElement("li");
      row.textContent = one.name + " " + one.copy + " " + (kinds[one.what] ?? one.what) + (one.other ? " " + one.other : "") + ", " + Math.round(one.mm) + " mm";
      return row;
    }));
    document.getElementById("found").hidden = false;
  }
  const picker = document.getElementById("scene");
  async function list() {
    const { files, open } = await (await fetch("/scenes")).json();
    picker.replaceChildren(...files.map((file) => new Option(file.replace(/\\.json$/, "").replaceAll("-", " "), file)));
    picker.value = open;
  }
  picker.onfocus = list;
  picker.onchange = () => send("open " + picker.value);
  list();

  const words = document.getElementById("words");
  const ai = document.getElementById("ai");
  const progress = document.getElementById("progress");
  async function describe(fresh) {
    if (!words.value.trim()) return words.focus();
    const body = JSON.stringify({ ai: ai.value, fresh, words: words.value });
    const reply = await fetch("/describe", { method: "POST", body });
    if (reply.ok) words.value = "";
    else progress.textContent = await reply.text();
  }
  document.getElementById("create").onclick = () => describe(true);
  document.getElementById("change").onclick = () => describe(false);
  document.getElementById("stop").onclick = () => fetch("/stop", { method: "POST" });
  document.getElementById("undo").onclick = () => fetch("/undo", { method: "POST" });
  let chosen = false;
  function showWork(work, file) {
    if (picker.value !== file) list();
    for (const option of ai.options) option.disabled = !work[option.value];
    if (!chosen && !work.claude && work.chatgpt) ai.value = "chatgpt";
    chosen = true;
    document.getElementById("create").disabled = document.getElementById("change").disabled = work.busy;
    document.getElementById("stop").hidden = !work.busy;
    document.getElementById("undo").hidden = work.busy || !work.undo;
    progress.className = work.busy ? "busy" : work.error ? "error" : "";
    progress.textContent = work.step || work.error || work.note;
  }`;

const page = `<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<title>Terrarium live view</title>
<style>
  html, body { margin: 0; height: 100%; background: #0b1110; color: #dfe9e4; font: 14px/1.5 system-ui, sans-serif; }
  body { display: grid; grid-template-rows: 1fr auto; }
  main { min-height: 0; display: grid; place-items: center; container-type: size; }
  .picture { position: relative; aspect-ratio: 16 / 9; width: min(100cqw, 100cqh * 16 / 9); }
  img { width: 100%; height: 100%; display: block; cursor: pointer; }
  #usage { position: absolute; top: 12px; left: 12px; margin: 0; padding: 8px 12px; display: grid; grid-template-columns: auto auto; gap: 2px 12px; background: rgb(8 14 12 / 0.72); border-radius: 6px; font-size: 13px; font-variant-numeric: tabular-nums; pointer-events: none; }
  #usage:empty { display: none; }
  #usage dt { color: #a9bbb3; }
  #usage dd { margin: 0; }
  #found { position: absolute; right: 12px; bottom: 12px; width: min(380px, 60%); max-height: 55%; box-sizing: border-box; display: flex; flex-direction: column; padding: 10px 12px; background: rgb(8 14 12 / 0.86); border-radius: 6px; font-size: 13px; }
  #found[hidden] { display: none; }
  #found header { display: flex; justify-content: space-between; align-items: center; gap: 12px; font-weight: 600; }
  #problems { margin: 6px 0 0; padding-left: 22px; overflow: auto; }
  #problems:empty { display: none; }
  .tools { display: flex; flex-wrap: wrap; gap: 6px; }
  button[aria-pressed="true"] { background: #8a4d12; border-color: #ff8c1a; }
  button[aria-pressed="true"]:hover { background: #9c5815; }
  #placing { flex-basis: 100%; margin: 0; color: #ffb066; font-variant-numeric: tabular-nums; }
  #placing:empty { display: none; }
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
  form { flex-basis: 100%; display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin: 0 0 6px; }
  form label { flex-basis: 100%; font-weight: 600; }
  textarea { flex: 1 1 320px; min-height: 44px; box-sizing: border-box; resize: vertical; font: inherit; color: inherit; background: #131c1a; border: 1px solid #35453f; border-radius: 6px; padding: 8px 10px; }
  textarea::placeholder { color: #82958d; }
  #create { background: #2c6e4f; border-color: #3d8a66; }
  #create:hover { background: #337d5a; }
  button:disabled { opacity: 0.45; cursor: default; }
  :focus-visible { outline: 2px solid #7fd0a8; outline-offset: 2px; }
  #progress { flex-basis: 100%; margin: 0; color: #b9c9c2; }
  #progress:empty { display: none; }
  #progress.error { color: #f0a79f; }
  #progress.busy::before { content: ""; display: inline-block; width: 9px; height: 9px; margin-right: 8px; border-radius: 50%; background: #e0b34c; animation: pulse 1.2s ease-in-out infinite; }
  @keyframes pulse { 50% { opacity: 0.25; } }
  @media (prefers-reduced-motion: reduce) { #progress.busy::before { animation: none; } }
  #about { flex-basis: 100%; margin: 0; }
  #about:empty { display: none; }
  pre { flex-basis: 100%; margin: 4px 0 0; max-height: 30vh; overflow: auto; white-space: pre-wrap; color: #f0a79f; }
  pre:empty { display: none; }
</style>
<body class="${flat ? "flat" : "solid"}">
<main><div class="picture"><img id="view" draggable="false" alt="Live picture from the terrarium app"><dl id="usage" aria-label="What this app uses of the computer"></dl>${
  flat
    ? ""
    : `<section id="found" aria-label="Result of the check" hidden><header><span id="count" role="status"></span><button type="button" id="close">Close</button></header><ol id="problems"></ol></section>`
}</div></main>
<footer>
  ${
    flat
      ? ""
      : `<form onsubmit="return false">
    <label for="words">Describe a terrarium, or a change to this one</label>
    <textarea id="words" rows="2" maxlength="6000" placeholder="A foggy mangrove swamp at dawn, with roots in dark water"></textarea>
    <select id="ai" aria-label="Who makes it"><option value="claude">Claude</option><option value="chatgpt">ChatGPT</option></select>
    <button type="button" id="create">Create new</button>
    <button type="button" id="change">Change this one</button>
    <button type="button" id="stop" hidden>Stop</button>
    <button type="button" id="undo" hidden>Undo change</button>
    <p id="progress" role="status"></p>
  </form>`
  }
  <span id="status" role="status">Connecting</span>
  ${
    flat
      ? `<button id="lamp">Lamp on or off</button>
  <span class="help">Click the water to feed the fish.</span>`
      : `<label>Scene <select id="scene"></select></label>
  <button id="reset">Reset view</button>
  <div class="tools" role="group" aria-label="Editor view">
    <button id="grid" aria-pressed="false" title="Shows a grid, arrows, and a red line around everything that clips or floats">Grid and problems</button>
    <button id="outline" aria-pressed="false" title="Draws a line around every object">Outline all</button>
    <button id="steps" aria-pressed="true" title="While a terrarium is being made, shows each thing as it gets its place">Show building live</button>
    <button id="again" title="Shows once more how this scene is put together">Replay building</button>
    <button id="check" title="Looks for everything that clips or floats">Check</button>
  </div>
  <p id="placing" role="status"></p>
  <span class="help">Click a thing to choose it. Drag to look around. Drag with the middle button to move sideways. Scroll to move closer.</span>`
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
  const usageBox = document.getElementById("usage");
  function showUsage(usage) {
    if (!usage) return usageBox.replaceChildren();
    const size = (mb) => (mb >= 1000 ? (mb / 1024).toFixed(1) + " GB" : Math.round(mb) + " MB");
    const rows = [
      ["CPU", usage.cpu.toFixed(1) + "%"],
      ["RAM", size(usage.memory)],
      ["GPU", usage.gpu.toFixed(1) + "%"],
      ["GPU memory", size(usage.video)],
      ["Pictures", usage.fps + " a second"],
    ];
    usageBox.replaceChildren(...rows.flatMap(([name, value]) => {
      const term = document.createElement("dt");
      const detail = document.createElement("dd");
      term.textContent = name;
      detail.textContent = value;
      return [term, detail];
    }));
  }
  const events = new EventSource("/events");
  let lost = false;
  events.onmessage = (event) => {
    const news = JSON.parse(event.data);
    const { status: now, detail, problem, scene, work, file, usage } = news;
    showUsage(usage);
    status.textContent = names[now];
    status.className = now;
    document.getElementById("detail").textContent = detail || (problem && "Scene file: " + problem);
    document.getElementById("about").textContent = scene;
    if (work) {
      showWork(work, file);
      showTools(news);
    }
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
    response.write(news());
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
        tell();
      }
      const [, tool, how] = command.match(/^(grid|outline|steps) (\w+)/) ?? [];
      if (tool) {
        tools = { ...tools, [tool]: how !== "off" };
        tell();
      }
      // Whether steps are shown is told by itself, when there are any.
      if (tool !== "steps") app?.stdin.write(command + "\n");
      response.writeHead(204).end();
    });
  } else if (url === "/describe" && request.method === "POST" && describer) {
    let body = "";
    request.on("data", (data) => (body = (body + data).slice(0, 20_000)));
    request.on("end", () => {
      try {
        const { ai, fresh, words } = JSON.parse(body);
        if (!["claude", "chatgpt"].includes(ai) || typeof words !== "string" || !words.trim()) throw new Error("Nothing to do.");
        if (!running) throw new Error("The engine is still starting.");
        describer.run({ ai, fresh: Boolean(fresh), words: words.trim().slice(0, 6000) }).catch((error) => console.log(error.message));
        response.writeHead(202).end();
      } catch (error) {
        response.writeHead(400).end(error.message);
      }
    });
  } else if (url === "/stop" && request.method === "POST") {
    describer?.stop();
    response.writeHead(204).end();
  } else if (url === "/undo" && request.method === "POST") {
    describer?.undo();
    response.writeHead(204).end();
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
build();
