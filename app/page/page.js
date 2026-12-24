// The page: View mode shows the wallpaper and nothing else once the pointer
// rests, Edit mode changes it, and the gallery picks another. The server says
// how things stand, and the page draws that; it keeps no truth of its own.

const byId = (id) => document.getElementById(id);
const canvas = byId("picture");
const poster = byId("poster");
const paint = canvas.getContext("2d", { alpha: false });

let state = {}; // The latest from the server.
let mode = "view";
let list = []; // Every wallpaper, for the gallery and the arrows.
let assets = null; // Until they are known.
let skills = null;
let shelf = "wallpapers"; // What the gallery shows.
let filter = "all";

/** Tells the server to do something. Says so on the page if it can't. */
async function tell(what, about = {}) {
  try {
    const reply = await fetch(what, { method: "POST", body: JSON.stringify(about) });
    if (reply.ok) return true;
    toast(await reply.text());
  } catch {
    // The connection is gone, which the page already shows.
  }
  return false;
}

/** `make("li", { className: "card" }, child, "text")` */
function make(tag, about = {}, ...children) {
  const element = Object.assign(document.createElement(tag), about);
  element.append(...children);
  return element;
}

function icon(name) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  const use = document.createElementNS("http://www.w3.org/2000/svg", "use");
  use.setAttribute("href", `#${name}`);
  svg.append(use);
  return svg;
}

const capital = (text) => text.charAt(0).toUpperCase() + text.slice(1);
const day = (time) => new Date(time).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" });
const pictureOf = (wallpaper) => `/picture?file=${encodeURIComponent(wallpaper.file)}&v=${wallpaper.pictured}`;
/** Its sky, until there is a picture. */
const skyOf = ({ sky }) => (sky.length > 1 ? `linear-gradient(${sky.join(", ")})` : (sky[0] ?? ""));

// --- The live picture ---

let stream = null;

/** Reads pictures only while they can be seen. The engine rests otherwise. */
function watch() {
  const seen = !document.hidden && byId("gallery").hidden;
  if (!seen) {
    stream?.abort();
    stream = null;
  } else if (!stream) {
    stream = new AbortController();
    read(stream).catch(() => {});
  }
}

async function read(control) {
  try {
    const reader = (await fetch("/frames", { signal: control.signal })).body.getReader();
    let waiting = new Uint8Array(0);
    for (;;) {
      const { done, value } = await reader.read();
      if (done) return;
      const all = new Uint8Array(waiting.length + value.length);
      all.set(waiting);
      all.set(value, waiting.length);
      waiting = all;
      let latest = null;
      while (waiting.length >= 4) {
        const end = 4 + new DataView(waiting.buffer, waiting.byteOffset).getUint32(0, true);
        if (waiting.length < end) break;
        latest = waiting.subarray(4, end);
        waiting = waiting.subarray(end);
      }
      if (latest) await show(latest);
    }
  } finally {
    if (stream === control) stream = null;
  }
}

async function show(jpeg) {
  const image = await createImageBitmap(new Blob([jpeg], { type: "image/jpeg" }));
  if (canvas.width !== image.width || canvas.height !== image.height) {
    canvas.width = image.width;
    canvas.height = image.height;
  }
  paint.drawImage(image, 0, 0);
  image.close();
}

/** While another wallpaper opens, its picture from the gallery stands in. */
let posterFor = "";
function showPoster() {
  const { opening, wallpaper } = state;
  if (opening && wallpaper) {
    if (posterFor !== wallpaper.file) {
      posterFor = wallpaper.file;
      poster.style.background = skyOf(wallpaper);
      if (wallpaper.hasPicture) poster.src = pictureOf(wallpaper);
      // Without any, some browsers draw a frame for a missing picture.
      else poster.src = "data:image/gif;base64,R0lGODlhAQABAAAAACH5BAEKAAEALAAAAAABAAEAAAICTAEAOw==";
    }
    poster.hidden = false;
    poster.classList.remove("gone");
  } else {
    posterFor = "";
    poster.classList.add("gone");
  }
}

// --- Looking around ---

let moved = [0, 0];
let slid = [0, 0];
let closer = 0;
let sending = false;

/** Sends what has built up since the last reply, rather than every event. */
async function send() {
  if (sending) return;
  sending = true;
  while (moved[0] || moved[1] || slid[0] || slid[1] || closer) {
    const lines = [];
    if (moved[0] || moved[1]) lines.push(`drag ${moved.join(" ")}`);
    if (slid[0] || slid[1]) lines.push(`pan ${slid.join(" ")}`);
    if (closer) lines.push(`zoom ${closer}`);
    moved = [0, 0];
    slid = [0, 0];
    closer = 0;
    await tell("/input", { lines });
  }
  sending = false;
}

let far = 0; // How far this press has moved, to tell a click from a drag.
let picked = false;
canvas.onpointerdown = (event) => {
  far = 0;
  canvas.setPointerCapture(event.pointerId);
};
canvas.onpointerup = (event) => {
  if (event.button !== 0 || far > 5) return;
  const box = canvas.getBoundingClientRect();
  picked = true;
  // Both follow an animal that was clicked. Edit mode also says what it is.
  tell("/input", { lines: [`${mode === "edit" ? "pick" : "follow"} ${(event.clientX - box.left) / box.width} ${(event.clientY - box.top) / box.height}`] });
};
// The browser would scroll by itself with the middle button, and open a menu
// with the right one.
canvas.onmousedown = (event) => event.button === 1 && event.preventDefault();
canvas.onauxclick = canvas.oncontextmenu = (event) => event.preventDefault();
canvas.onpointermove = (event) => {
  if (!event.buttons) return;
  far += Math.abs(event.movementX) + Math.abs(event.movementY);
  const { height } = canvas.getBoundingClientRect();
  // Left turns. Middle, right, or left with Shift slides the view.
  const way = event.buttons & 6 || event.shiftKey ? slid : moved;
  way[0] += event.movementX / height;
  way[1] += event.movementY / height;
  send();
};
canvas.addEventListener("wheel", (event) => {
  event.preventDefault();
  closer -= Math.max(-3, Math.min(3, event.deltaY / 100));
  send();
}, { passive: false });
byId("reset").onclick = () => {
  tell("/input", { lines: ["pick", "reset"] });
  picked = false;
};

// --- Modes ---

function setMode(next) {
  mode = next;
  document.body.classList.replace(next === "edit" ? "view" : "edit", next);
  byId("panel").inert = next === "view";
  byId("dock").inert = next === "edit";
  tell("/tools", { editing: next === "edit" });
  if (state.work) showState();
  stir();
}
byId("mode-view").onclick = () => setMode("view");
byId("mode-edit").onclick = () => setMode("edit");
byId("panel").inert = true;

/** In View mode the controls go away while the pointer rests. */
let resting;
function stir() {
  document.body.classList.remove("idle");
  clearTimeout(resting);
  resting = setTimeout(() => {
    if (byId("dock").matches(":hover")) return;
    if (!byId("app").querySelector(":focus-visible") && byId("notice").hidden) document.body.classList.add("idle");
  }, 3000);
}
for (const event of ["pointermove", "pointerdown", "keydown"]) addEventListener(event, stir);

byId("fullscreen").onclick = () => (document.fullscreenElement ? document.exitFullscreen() : document.documentElement.requestFullscreen());

function step(by) {
  const shown = list.filter((wallpaper) => !wallpaper.removed);
  if (shown.length < 2) return;
  const at = shown.findIndex((wallpaper) => wallpaper.file === state.wallpaper?.file);
  open(shown[(Math.max(at, 0) + by + shown.length) % shown.length]);
}
byId("previous").onclick = () => step(-1);
byId("next").onclick = () => step(1);
byId("favourite").onclick = () => favourite(state.wallpaper);

addEventListener("keydown", (event) => {
  if (event.key === "Escape" && !byId("asset").hidden) return closeAsset();
  if (event.key === "Escape" && !byId("gallery").hidden) return closeGallery();
  if (event.key === "Escape" && picked) {
    picked = false;
    tell("/input", { lines: ["pick"] });
  }
  if (event.target.matches("input, textarea") || event.metaKey || event.ctrlKey || event.altKey || !byId("gallery").hidden) return;
  if (event.key === "g") openGallery();
  else if (event.key === "e") setMode(mode === "view" ? "edit" : "view");
  else if (event.key === "f") byId("fullscreen").click();
  else if (event.key === "ArrowLeft" && mode === "view") step(-1);
  else if (event.key === "ArrowRight" && mode === "view") step(1);
  else return;
  event.preventDefault();
});

// --- Edit ---

let program = "desktop";
const quoted = (text) => (/^[\w./:@-]+$/.test(text) ? text : `"${text}"`);
/** What to paste where, for each program that can be connected. */
const CONNECT = {
  code: ({ program, options }) => ["Paste this into a terminal once. After that, every new conversation has the tools.",
    `claude mcp add --scope user terrarium -- ${[program, ...options].map(quoted).join(" ")}`],
  desktop: ({ program, options }) => ["In the Claude app, open Settings, Developer, Edit Config. Put this in the file and open the app again.",
    JSON.stringify({ mcpServers: { terrarium: { command: program, args: options } } }, null, 2)],
  chatgpt: ({ program, options }) => ["Paste this into a terminal once. It needs Codex, which comes with the ChatGPT app.",
    `codex mcp add terrarium -- ${[program, ...options].map(quoted).join(" ")}`],
};

let drawnWork = "";
function showWork() {
  const { assistants, connect, log, undo } = state.work;
  const now = JSON.stringify([state.work, program]);
  if (now === drawnWork) return;
  drawnWork = now;
  const there = assistants.length > 0;
  byId("connected").textContent = there ? `${assistants.join(" and ")} ${assistants.length > 1 ? "are" : "is"} connected` : "No assistant is connected";
  byId("connected").classList.toggle("there", there);
  byId("tab-assistant").classList.toggle("there", there);
  byId("connect-help").textContent = there
    ? "Ask for what you want in its own window, such as “add a small red frog on the log”. You see it here as it happens."
    : "Claude or ChatGPT can make and change wallpapers here, with tools for scenes, assets, files and skills.";
  byId("log").replaceChildren(...log.map(({ who, title, about, state }) =>
    make("li", { className: state }, make("span", {}, title), make("small", {}, state === "failed" ? "It did not work" : about || who))));
  byId("undo").hidden = !undo;
  const [how, command] = CONNECT[program](connect);
  byId("how").textContent = how;
  byId("command").textContent = command;
  for (const button of byId("programs").children) button.setAttribute("aria-pressed", button.dataset.program === program);
}
byId("programs").onclick = ({ target }) => {
  if (!target.dataset.program) return;
  program = target.dataset.program;
  showWork();
};
byId("copy").onclick = async () => {
  try {
    await navigator.clipboard.writeText(byId("command").textContent);
    toast("Copied.");
  } catch {
    getSelection().selectAllChildren(byId("command"));
    toast(`Press ${/Mac/.test(navigator.platform) ? "Command" : "Ctrl"} C to copy it.`);
  }
};
byId("undo").onclick = () => tell("/undo");

let drawnThings = "";
const unfolded = new Set();

/** A switch that shows or hides things. "mixed" means some of them. */
function lightSwitch(names, on, label) {
  const button = make("button", { type: "button", className: "switch" });
  button.setAttribute("role", "switch");
  button.setAttribute("aria-checked", on);
  button.setAttribute("aria-label", label);
  button.dataset.key = label;
  button.onclick = () => change("/things", { names, shown: on !== true });
  return button;
}

/** Changes asked for that the server has not answered yet. */
let asked = 0;
/** Says at once that something happens, before the server does. */
async function change(what, about) {
  asked++;
  state.changing ||= "Changing the scene";
  showBusy();
  const done = await tell(what, about);
  asked--;
  // One that was refused changes nothing.
  if (!done) state.changing = "";
  showBusy();
  return done;
}

/** Numbers that were chosen, until the server has them too. */
const chosen = new Map();
let choosing;

/** The next number up or down. Large ones go in larger steps. */
function next(number, up, most) {
  const step = [[200, 20], [60, 10], [20, 5]].find(([from]) => (up ? number >= from : number > from))?.[1] ?? 1;
  return Math.max(0, Math.min(most, up ? (Math.floor(number / step) + 1) * step : (Math.ceil(number / step) - 1) * step));
}

/** Less and more, with the number between them. */
function counter({ name, most }, number) {
  const button = (up) => {
    const label = `${up ? "More" : "Fewer"}: ${name}`;
    const one = make("button", { type: "button", title: up ? "More" : "Fewer", disabled: number === (up ? most : 0) }, icon(up ? "plus" : "less"));
    one.setAttribute("aria-label", label);
    one.dataset.key = label;
    one.onclick = () => {
      chosen.set(name, next(number, up, most));
      showThings();
      clearTimeout(choosing);
      // Several presses are one change.
      choosing = setTimeout(sendNumbers, 300);
    };
    return one;
  };
  return make("span", { className: "counter" }, button(false), make("output", {}, String(number)), button(true));
}

async function sendNumbers() {
  for (const [name, number] of [...chosen]) {
    if (await change("/number", { name, number })) continue;
    chosen.delete(name);
    showThings();
  }
}

function showThings() {
  const { groups } = state.wallpaper;
  const numberOf = ({ name, count, shown }) => chosen.get(name) ?? (shown ? count : 0);
  for (const thing of groups.flatMap((group) => group.things)) {
    if (chosen.get(thing.name) === (thing.shown ? thing.count : 0)) chosen.delete(thing.name);
  }
  const now = JSON.stringify([groups, [...chosen]]);
  if (now === drawnThings) return;
  drawnThings = now;
  const focused = document.activeElement?.dataset?.key;
  const free = groups.flatMap((group) => group.things).filter((thing) => !thing.needed);
  byId("show-all").hidden = free.every((thing) => thing.shown);
  byId("show-all").onclick = () => change("/things", { names: free.map((thing) => thing.name), shown: true });
  byId("groups").replaceChildren(...groups.map(({ name, things }) => {
    const others = things.filter((thing) => !thing.needed);
    const on = others.filter((thing) => thing.shown).length;
    const summary = make("summary", {}, icon("right"), name);
    if (on < others.length) summary.append(make("small", {}, `${on + things.length - others.length} of ${things.length}`));
    const rows = things.map((thing) => {
      const row = make("li", { className: thing.shown ? "" : "off" }, capital(thing.name));
      if (thing.most && !thing.needed) row.append(counter(thing, numberOf(thing)));
      else if (thing.count > 1) row.append(make("small", {}, String(thing.count)));
      // What others stand on has no switch.
      row.append(thing.needed ? make("small", {}, "Always there") : lightSwitch([thing.name], thing.shown, capital(thing.name)));
      return row;
    });
    const fold = make("details", { open: unfolded.has(name) }, summary, make("ul", {}, ...rows));
    fold.ontoggle = () => (fold.open ? unfolded.add(name) : unfolded.delete(name));
    if (!others.length) return fold;
    const all = lightSwitch(others.map((thing) => thing.name), on === 0 ? false : on === others.length || "mixed", `All of ${name.toLowerCase()}`);
    return make("div", { className: "row" }, fold, all);
  }));
  if (focused) byId("groups").querySelector(`[data-key="${CSS.escape(focused)}"]`)?.focus();
}

let drawnGraphics = "";
/** Whose picture the settings are for: the page's, or the one on the desktop. */
let whose = "page";

/** The presets and every single setting, as the engine lists them. */
function showGraphics() {
  const { graphics, desktop } = state;
  byId("graphics").hidden = !graphics;
  byId("graphics-where").hidden = !desktop?.possible;
  const now = JSON.stringify([graphics, whose]);
  if (now === drawnGraphics || !graphics) return;
  drawnGraphics = now;
  const { preset, settings, fps } = graphics[whose];
  const choose = (wanted) => tell("/graphics", { where: whose, ...wanted });
  const focused = document.activeElement?.dataset?.key;
  for (const button of byId("graphics-where").children) {
    button.setAttribute("aria-pressed", button.dataset.where === whose);
    button.onclick = () => {
      whose = button.dataset.where;
      showGraphics();
    };
  }
  for (const button of byId("fps").children) {
    button.setAttribute("aria-pressed", Number(button.dataset.fps) === fps);
    button.onclick = () => choose({ fps: Number(button.dataset.fps) });
  }
  byId("presets").replaceChildren(...graphics.presets.map(({ name, title }) => {
    const button = make("button", { type: "button", onclick: () => choose({ preset: name }) }, title);
    button.dataset.key = `preset ${name}`;
    button.setAttribute("aria-pressed", name === preset);
    return button;
  }));
  const known = graphics.presets.find((one) => one.name === preset);
  if (!known) byId("presets").append(make("span", {}, "Own"));
  byId("preset-what").textContent = known?.about ?? "You changed single settings yourself. A click on another one takes all of its settings.";
  byId("settings").replaceChildren(...settings.map(({ name, title, choices, chosen, fixed }) => {
    const { title: which, about } = choices.find((one) => one.name === chosen);
    const what = make("p", { id: `setting-${name}` }, fixed ?? about);
    if (choices.length === 1) return make("div", {}, make("div", { className: "row" }, make("span", {}, title), make("span", {}, which)), what);
    const select = make("select", { disabled: Boolean(fixed), onchange: () => choose({ settings: { [name]: select.value } }) },
      ...choices.map((one) => make("option", { value: one.name, selected: one.name === chosen }, one.title)));
    select.dataset.key = `setting ${name}`;
    select.setAttribute("aria-describedby", what.id);
    return make("div", {}, make("label", { className: "row" }, title, select), what);
  }));
  if (focused) byId("graphics").querySelector(`[data-key="${CSS.escape(focused)}"]`)?.focus();
}

/** Why the wallpaper on the desktop draws nothing right now. */
const RESTS = {
  covered: "It rests while other windows cover it.",
  "full screen": "It rests while something runs in full screen.",
  locked: "It rests while the computer is locked.",
  battery: "It rests while the computer runs on battery.",
};
/** The button in View mode puts the open tank there, or takes it away again. */
const putOnDesktop = (on) => tell("/desktop", { on });

function showDesktop() {
  const { desktop = {}, wallpaper } = state; // An older app may not know it.
  byId("tab-desktop").hidden = byId("on-desktop").hidden = !desktop.possible;
  if (!desktop.possible && !byId("page-desktop").hidden) openTab("tank");
  byId("wallpaper").hidden = !desktop.possible;
  if (!desktop.possible) return;
  const { file, rests, busy, screens, screen, battery, starts } = desktop;
  const same = Boolean(file) && file === wallpaper?.file;
  const button = byId("on-desktop");
  button.setAttribute("aria-pressed", same);
  button.setAttribute("aria-label", same ? "Take it off the desktop" : "Set as wallpaper");
  button.onclick = () => putOnDesktop(!same);
  byId("desktop-put").onclick = () => putOnDesktop(true);
  byId("desktop-stop").onclick = () => putOnDesktop(false);
  byId("desktop-put").hidden = same;
  byId("desktop-stop").hidden = !file;
  for (const one of [button, byId("desktop-put"), byId("desktop-stop")]) one.disabled = Boolean(busy);
  const what = !file ? "Puts this tank behind the icons of your desktop. Your own picture stays as it is."
    : `${same ? "This tank" : "Another tank"} is on your desktop, also when this page is closed. ${RESTS[rests] ?? ""}`;
  byId("desktop-what").textContent = busy === "putting" ? "Putting it on your desktop…" : busy ? "Taking it away…" : what;
  const list = byId("desktop-screen");
  byId("desktop-screens").hidden = screens.length < 2;
  if (list.children.length !== screens.length) {
    list.replaceChildren(...screens.map(({ name, wide, high, main }, at) => make("option", { value: name }, `${at + 1}: ${wide} × ${high}${main ? ", main" : ""}`)));
  }
  list.value = screens.some((one) => one.name === screen) ? screen : screens.find((one) => one.main)?.name;
  list.onchange = () => tell("/desktop", { screen: list.value });
  for (const [name, on] of Object.entries({ starts, battery })) {
    const button = byId(`desktop-${name}`);
    button.setAttribute("aria-checked", on);
    button.onclick = () => tell("/desktop", { [name]: !on });
  }
}

const TOOLS = { grid: "Grid and problems", outline: "Outline everything", steps: "Show things being placed" };
const TROUBLE = {
  inside: "is inside", floats: "floats", hangs: "hangs over the ground", buried: "is buried", dry: "is out of the water",
  underground: "is partly in the ground", outside: "sticks out of the glass",
};
let drawnTools = "";

function showTools() {
  const { tools, check, build } = state;
  showGraphics();
  showDesktop();
  byId("hint").textContent = build
    ? `Placing ${build.step} of ${build.of}: ${build.name}`
    : "Drag to look around. Scroll to come closer. Click a thing to choose it.";
  const now = JSON.stringify([tools, check]);
  if (now === drawnTools) return;
  drawnTools = now;
  const focused = document.activeElement?.dataset?.key;
  byId("tool-list").replaceChildren(...Object.entries(TOOLS).map(([name, label]) => {
    const button = lightSwitch([], tools[name], label);
    button.onclick = () => tell("/tools", { [name]: !tools[name] });
    return make("li", {}, label, button);
  }));
  if (focused) byId("tool-list").querySelector(`[data-key="${CSS.escape(focused)}"]`)?.focus();
  byId("checked").hidden = !check;
  byId("problems").replaceChildren();
  if (!check) return;
  byId("checked").textContent = check.count
    ? `${check.count} ${check.count === 1 ? "problem" : "problems"} in ${check.things} things`
    : `Everything sits right (${check.things} things).`;
  byId("problems").append(...check.problems.map(({ name, copy, what, other, mm }) =>
    make("li", {}, `${capital(name)} ${copy} ${TROUBLE[what] ?? what}${other ? ` ${other}` : ""}, ${Math.round(mm)} mm`)));
}
byId("check").onclick = () => tell("/check");
byId("replay").onclick = () => tell("/replay");

// --- Gallery ---

const get = async (what) => (await fetch(what)).json();
/** Asks again for what the gallery shows, or for one shelf of it before it is opened. */
async function refresh(which = byId("gallery").hidden ? "wallpapers" : shelf) {
  // The arrows and the heart need the wallpapers too.
  list = await get("/wallpapers");
  if (which === "assets") assets = await get("/assets");
  if (which === "skills") skills = await get("/skills");
  if (!byId("gallery").hidden) showGallery();
}

function open(wallpaper) {
  closeGallery();
  if (wallpaper.file !== state.wallpaper?.file) tell("/open", { file: wallpaper.file });
}

/** Shows a change at once. The server's answer follows, and is right if it differs. */
function showNow(wallpaper, about) {
  list = list.map((one) => (one.file === wallpaper.file ? { ...one, ...about } : one));
  if (!byId("gallery").hidden) showGallery();
}

async function favourite(wallpaper) {
  showNow(wallpaper, { favourite: !wallpaper.favourite });
  await tell("/favourite", { file: wallpaper.file, on: !wallpaper.favourite });
  refresh();
}

async function remove(wallpaper, on) {
  showNow(wallpaper, { removed: on });
  await tell("/remove", { file: wallpaper.file, on });
  refresh();
  if (on) toast(`${wallpaper.name} is out of the gallery.`, () => remove(wallpaper, false));
}

function originOf({ maker, made }) {
  // Older ones were written down in small letters.
  const who = { claude: "Claude", chatgpt: "ChatGPT" }[maker] ?? maker;
  return who ? `Made by ${who} on ${day(made)}` : "";
}

function card(wallpaper) {
  const { file, name, description } = wallpaper;
  const frame = make("span", { className: "frame" });
  if (wallpaper.hasPicture) frame.append(make("img", { src: pictureOf(wallpaper), alt: "" }));
  else {
    frame.style.background = skyOf(wallpaper);
    frame.append(make("span", { className: "none" }, "Its picture is on its way"));
  }
  const pick = make("button", { type: "button", className: "open" }, frame, make("h2", {}, name), make("p", {}, description));
  pick.onclick = () => open(wallpaper);

  const heart = make("button", { type: "button", className: "round heart", title: "Favourite" }, icon("heart"));
  heart.setAttribute("aria-label", `Favourite: ${name}`);
  heart.setAttribute("aria-pressed", wallpaper.favourite);
  heart.onclick = () => favourite(wallpaper);
  const now = file === state.wallpaper?.file;
  const corner = make("div", { className: "corner" });
  if (wallpaper.removed) {
    const back = make("button", { type: "button", textContent: "Put back" });
    back.style.width = "auto";
    back.onclick = () => remove(wallpaper, false);
    corner.append(back);
  } else {
    if (!now) {
      const bin = make("button", { type: "button", className: "round", title: "Remove from the gallery" }, icon("bin"));
      bin.setAttribute("aria-label", `Remove from the gallery: ${name}`);
      bin.onclick = () => remove(wallpaper, true);
      corner.append(bin);
    }
    corner.append(heart);
  }
  const item = make("li", { className: now ? "card now" : "card" }, pick, corner);
  if (now) pick.setAttribute("aria-current", "true");
  item.style.setProperty("--lamp", bright(wallpaper.lamp));
  return item;
}

let another = null;
function newCard() {
  const frame = make("span", { className: "frame" }, icon("plus"));
  const start = make("button", { type: "button", className: "open" }, frame, make("h2", {}, "Make a new one"), make("p", {}, "Describe it to Claude or ChatGPT, and watch it being built here."));
  start.onclick = () => {
    closeGallery();
    setMode("edit");
    openTab("assistant");
    if (!state.work.assistants.length) byId("connect").open = true;
  };
  return make("li", { className: "card new" }, start);
}

const assetPicture = ({ file, pictured }) => `/asset-picture?file=${encodeURIComponent(file)}&v=${pictured}`;
const seen = (asset) => asset.hasPicture || /^textures\/|\.(jpe?g|png)$/i.test(asset.file);
function assetCard(asset) {
  const frame = make("span", { className: "frame" });
  if (seen(asset)) frame.append(make("img", { src: assetPicture(asset), alt: "", loading: "lazy" }));
  const pick = make("button", { type: "button", className: "open" }, frame, make("h2", {}, capital(asset.name)), make("p", {}, asset.what || asset.kind));
  pick.onclick = () => openAsset(asset);
  return make("li", { className: "card" }, pick);
}

function skillCard({ name, description, text }) {
  const title = make("div", {}, make("h2", {}, capital(name.replaceAll("-", " "))), make("p", {}, description));
  return make("li", { className: "skill" }, make("details", {}, make("summary", {}, icon("right"), title), make("pre", {}, text)));
}

// Cards stay as they are until something about them changes, so that nothing
// flickers and the keyboard stays where it is.
const cards = new Map();
function cardsOf(some, build) {
  return some.map((one) => {
    const id = `${shelf} ${one.file ?? one.name}`;
    const about = JSON.stringify([one, one.file === state.wallpaper?.file]);
    const before = cards.get(id);
    if (before?.about === about) return before;
    const now = { about, item: build(one), old: before?.item };
    cards.set(id, now);
    return now;
  });
}

/** Puts them in, and leaves the keyboard on the same button of a card that was made anew. */
function lay(place, some) {
  const at = document.activeElement;
  const from = some.find((one) => one.old?.contains(at));
  const which = from ? [...from.old.querySelectorAll("button, summary")].indexOf(at) : -1;
  const items = some.map((one) => one.item);
  if (items.length !== place.children.length || items.some((item, i) => item !== place.children[i])) place.replaceChildren(...items);
  if (from) (from.item.querySelectorAll("button, summary")[which] ?? from.item.querySelector("button, summary")).focus();
  for (const one of some) delete one.old;
}

/** What each shelf holds, its filters, how one looks, and what to say if there is none. */
const SHELVES = {
  wallpapers: {
    all: () => list,
    filters: () => [["all", "All"], ["favourites", "Favourites"], ...(list.some((one) => one.removed) ? [["removed", "Removed"]] : [])],
    fits: (one) => one.removed === (filter === "removed") && (filter !== "favourites" || one.favourite),
    words: (one) => `${one.name} ${one.description} ${one.words}`,
    card,
    none: "No favourites yet. Press the heart on a wallpaper to keep it here.",
  },
  assets: {
    all: () => assets,
    filters: () => [["all", "All"], ...new Set((assets ?? []).map((one) => one.kind))].map((kind) => (Array.isArray(kind) ? kind : [kind, kind])),
    fits: (one) => filter === "all" || one.kind === filter,
    words: (one) => `${one.name} ${one.kind} ${one.what} ${one.file}`,
    card: assetCard,
    none: "Nothing here yet.",
  },
  skills: {
    all: () => skills,
    filters: () => [],
    fits: () => true,
    words: (one) => `${one.name} ${one.description} ${one.text}`,
    card: skillCard,
    none: "No skills yet. Assistants keep here what they learned and tested, so that the next one starts out knowing it.",
  },
};

function showGallery() {
  const wanted = byId("search").value.trim().toLowerCase();
  const { all, filters, fits, words, card, none } = SHELVES[shelf];
  const choices = filters();
  if (!choices.some(([name]) => name === filter)) filter = "all";
  for (const tab of byId("shelves").children) {
    tab.setAttribute("aria-selected", tab.dataset.shelf === shelf);
    tab.tabIndex = tab.dataset.shelf === shelf ? 0 : -1;
  }
  byId("filters").hidden = !choices.length;
  byId("filters").replaceChildren(...choices.map(([name, label]) => {
    const button = make("button", { type: "button", textContent: label });
    button.dataset.filter = name;
    button.setAttribute("aria-pressed", name === filter);
    return button;
  }));
  const some = cardsOf((all() ?? []).filter((one) => fits(one) && words(one).toLowerCase().includes(wanted)), card);
  if (shelf === "wallpapers" && filter === "all" && !wanted) some.push({ item: (another ??= newCard()) });
  byId("cards").className = shelf;
  lay(byId("cards"), some);
  byId("empty").hidden = some.length > 0 || !all(); // Not before it is known.
  byId("empty").textContent = wanted ? `Nothing here matches “${byId("search").value.trim()}”.` : none;
  byId("show-credits").parentElement.hidden = shelf === "skills";
}

let shownAsset = null;
function openAsset(asset) {
  shownAsset = asset;
  byId("asset").hidden = false;
  byId("gallery").inert = true;
  byId("asset-picture").hidden = !seen(asset);
  if (seen(asset)) byId("asset-picture").src = assetPicture(asset);
  byId("asset-name").textContent = capital(asset.name);
  byId("asset-what").textContent = asset.what;
  const facts = [
    ["Kind", asset.kind],
    ["Size", asset.size && asset.pieces.length < 2 ? `${asset.size.join(" × ")} cm` : asset.length && `${Math.round(asset.length * 1000) / 100} cm long`],
    ["Pieces", asset.pieces.length > 1 && asset.pieces.map((piece) => `${piece.name}: ${piece.size.join(" × ")} cm`).join("\n")],
    ["Moves", asset.movements.map((one) => one.name.replaceAll("_", " ")).join(", ")],
    ["Triangles", asset.triangles?.toLocaleString()],
    ["Made by", asset.by],
    ["Licence", asset.licence],
    ["File", asset.file],
    ["Problem", asset.problem],
  ].filter(([, value]) => value);
  byId("asset-facts").replaceChildren(...facts.flatMap(([name, value]) => [make("dt", {}, name), make("dd", {}, value)]));
  byId("asset-stays").textContent = asset.usedIn.length ? `Used in ${asset.usedIn.join(" and ")}, so it can’t be removed.` : "";
  // A ground is a folder of pictures.
  byId("asset-remove").hidden = asset.usedIn.length > 0 || asset.file.startsWith("textures/");
  byId("close-asset").focus({ focusVisible: false });
}
function closeAsset() {
  byId("asset").hidden = true;
  byId("gallery").inert = false;
}
byId("close-asset").onclick = closeAsset;
byId("asset-remove").onclick = async () => {
  const { file, name } = shownAsset;
  if (!(await tell("/file/remove", { path: `assets/${file}` }))) return;
  closeAsset();
  refresh();
  toast(`${capital(name)} is removed.`, async () => {
    await tell("/file/restore", { path: `assets/${file}` });
    refresh();
  });
};

let cameFrom = null;
function openGallery() {
  cameFrom = document.activeElement;
  byId("gallery").hidden = false;
  byId("app").inert = true;
  setShelf("wallpapers");
  byId("close-gallery").focus({ focusVisible: false });
  watch();
  // So that the other shelves are there at once.
  for (const which of ["assets", "skills"]) refresh(which);
}
function closeGallery() {
  if (byId("gallery").hidden) return;
  byId("gallery").hidden = true;
  tell("/gallery", { shelf: "" });
  byId("app").inert = false;
  cameFrom?.focus({ focusVisible: false });
  watch();
  stir();
}
function setShelf(next) {
  shelf = next;
  filter = "all";
  byId("search").value = "";
  byId("gallery").scrollTop = 0;
  showGallery();
  refresh();
  tell("/gallery", { shelf });
}
byId("shelves").onclick = ({ target }) => target.dataset.shelf && setShelf(target.dataset.shelf);
byId("shelves").onkeydown = (event) => {
  const by = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
  if (!by) return;
  const tabs = [...byId("shelves").children];
  const next = tabs[(tabs.indexOf(event.target) + by + tabs.length) % tabs.length];
  setShelf(next.dataset.shelf);
  next.focus();
};
byId("open-gallery").onclick = openGallery;
byId("close-gallery").onclick = closeGallery;
byId("search").oninput = showGallery;
byId("filters").onclick = ({ target }) => {
  if (!target.dataset.filter) return;
  filter = target.dataset.filter;
  showGallery();
};

byId("show-credits").onclick = async ({ currentTarget: button }) => {
  const credits = byId("credits");
  if (!credits.childElementCount) {
    const all = await (await fetch("/credits")).json();
    credits.append(...all.map(({ title, by, licence, link, changed }) =>
      make("li", {}, `${title} by ${by}, ${licence}${changed ? ", changed for this app" : ""}. ${link}`)));
  }
  credits.hidden = !credits.hidden;
  button.setAttribute("aria-expanded", !credits.hidden);
};

let fading;
function toast(text, undo) {
  const box = byId("toast");
  box.firstElementChild.textContent = text;
  box.lastElementChild.hidden = !undo;
  box.lastElementChild.onclick = () => ((box.hidden = true), undo());
  box.hidden = false;
  clearTimeout(fading);
  fading = setTimeout(() => (box.hidden = true), 7000);
}

// --- What the server says ---

/** A lamp's colour, light enough for dark words on it. */
function bright(color) {
  if (!color) return "#ffe6c4";
  let parts = [1, 3, 5].map((at) => parseInt(color.slice(at, at + 2), 16));
  const light = () => (0.2126 * parts[0] + 0.7152 * parts[1] + 0.0722 * parts[2]) / 255;
  while (light() < 0.66) parts = parts.map((part) => part + (255 - part) * 0.15);
  return `rgb(${parts.map(Math.round).join(" ")})`;
}

function showUsage({ usage }) {
  if (!usage) return byId("usage").replaceChildren();
  const size = (mb) => (mb >= 1000 ? `${(mb / 1024).toFixed(1)} GB` : `${Math.round(mb)} MB`);
  const rows = [
    ["CPU", `${Math.round(usage.cpu)}%`],
    ["RAM", size(usage.memory)],
    // A Mac has one memory for everything, so it says nothing about the graphics'.
    ...(usage.gpu === undefined ? [] : [["GPU", `${Math.round(usage.gpu)}%`]]),
    ...(usage.video === undefined ? [] : [["GPU memory", size(usage.video)]]),
    ["Pictures a second", String(usage.fps)],
  ];
  byId("usage").replaceChildren(...rows.map(([name, value]) => make("div", {}, make("dt", {}, name), make("dd", {}, value))));
}

// --- Life in the tank ---

/** A time in the largest unit that fits, such as "3 minutes". */
function span(seconds) {
  const [size, unit] = [[86400, "day"], [3600, "hour"], [60, "minute"]].find(([size]) => seconds >= size) ?? [1, "second"];
  const count = Math.floor(seconds / size);
  return `${count} ${unit}${count === 1 ? "" : "s"}`;
}

const STAGES = { egg: "Egg", spawn: "Spawn", young: "Young", "half-grown": "Half-grown", grown: "Grown", old: "Old", dead: "Dead" };

/** How fast time goes, how old the tank is, and the animal that was clicked. */
function showLife() {
  const { life, animal } = state;
  const known = life?.speed !== undefined;
  byId("life").hidden = !known;
  if (known) {
    for (const button of byId("time").children) button.setAttribute("aria-pressed", Number(button.dataset.time) === life.speed);
    byId("age").textContent = `${span(life.seconds)} old, ${life.born} born, ${life.died} died${life.eaten ? `, ${life.eaten} of them eaten` : ""}`;
  }
  // One that was just clicked is shown, whatever part was open.
  if (animal && byId("animal").hidden) openTab("tank");
  byId("animal").hidden = !animal;
  if (!animal) return;
  byId("animal-name").textContent = `${capital(animal.name)}${animal.copy > 1 ? ` ${animal.copy}` : ""}`;
  byId("animal-does").textContent = [animal.wants && `${capital(animal.wants)}.`, animal.why && `${capital(animal.why)}.`].filter(Boolean).join(" ");
  const rows = [
    ["Stage", STAGES[animal.stage] ?? capital(animal.stage ?? "")],
    ["Age", animal.age === undefined ? "" : `${span(animal.age)}${animal.lives ? ` of about ${span(animal.lives)}` : ""}`],
    ["Size", animal.size === undefined ? "" : `${Math.round(animal.size * 100)} % of grown`],
    ["Hunger", animal.hunger === undefined ? "" : `${Math.round(animal.hunger * 100)} %`],
  ];
  byId("animal-is").replaceChildren(...rows.filter(([, what]) => what).map(([name, what]) => make("div", {}, make("dt", {}, name), make("dd", {}, what))));
}
for (const button of byId("time").children) button.onclick = () => tell("/input", { lines: [`time ${button.dataset.time}`] });

// --- The tabs of the panel ---

/** Shows one part of the panel, and remembers it. */
function openTab(name) {
  for (const tab of byId("tabs").children) {
    const open = tab.dataset.tab === name;
    tab.setAttribute("aria-selected", open);
    tab.tabIndex = open ? 0 : -1;
    byId(`page-${tab.dataset.tab}`).hidden = !open;
  }
  localStorage.setItem("tab", name);
}
byId("tabs").onclick = ({ target }) => target.dataset.tab && openTab(target.dataset.tab);
byId("tabs").onkeydown = (event) => {
  const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
  if (!step) return;
  event.preventDefault();
  event.stopPropagation(); // The same keys go to another wallpaper.
  const tabs = [...byId("tabs").children].filter((tab) => !tab.hidden);
  const next = tabs[(tabs.indexOf(document.activeElement) + step + tabs.length) % tabs.length];
  openTab(next.dataset.tab);
  next.focus();
};
const lastTab = localStorage.getItem("tab");
openTab(byId(`tab-${lastTab}`) ? lastTab : "tank");

/** A small sign on the picture while something is put in, taken out or opened. */
function showBusy() {
  const { changing, opening, status } = state;
  const busy = status === "running" && !state.problem && (changing || (opening && "Opening") || (asked && "Changing the scene"));
  byId("busy").hidden = !busy;
  if (busy) byId("busy").lastElementChild.textContent = busy;
}

function notice(title, detail = "") {
  const box = byId("notice");
  box.hidden = !title;
  box.firstElementChild.textContent = title;
  box.lastElementChild.textContent = detail;
  box.classList.toggle("calm", Boolean(state.renewing));
}

function showState() {
  const { status, renewing, detail, problem, wallpaper, changing, opening } = state;
  // View mode of the finished app stays free of words unless something is wrong.
  const waiting = { starting: "Starting", building: "Building the latest change", waiting: "The engine file is in use" }[renewing || status];
  const before = renewing === "building" && status === "running" ? "Until it is ready, this is the version before." : "";
  if (status === "failed") notice("The engine could not start", detail);
  else if (problem) notice("This wallpaper has a mistake in it", problem);
  // Both have the same place, and what someone just did comes first.
  else if (status === "running" && (changing || opening || asked)) notice("");
  else if (waiting && (mode === "edit" || state.developing)) notice(waiting, detail || before);
  else notice("");
  showBusy();
  document.body.classList.toggle("developing", state.developing);
  showUsage(state);
  showLife();
  showPoster();
  showWork();
  if (!wallpaper) return;
  document.documentElement.style.setProperty("--lamp", bright(wallpaper.lamp));
  byId("name").textContent = wallpaper.name;
  byId("origin").textContent = originOf(wallpaper) || wallpaper.description;
  byId("favourite").setAttribute("aria-pressed", wallpaper.favourite);
  showThings();
  showTools();
}

let lost = false;
const events = new EventSource("/events");
events.onmessage = (event) => {
  if (lost) return location.reload();
  const before = state.wallpaper;
  const newest = ({ drawn, work }) => `${drawn} ${work?.log[0]?.id} ${work?.log[0]?.state}`;
  const last = newest(state);
  state = JSON.parse(event.data);
  const { wallpaper } = state;
  if (before?.file !== wallpaper?.file) picked = false;
  const key = (one) => one && `${one.file} ${one.changed} ${one.pictured}`;
  if (key(before) !== key(wallpaper) || newest(state) !== last) refresh();
  showState();
};
events.onerror = () => {
  lost = true;
  notice("Terrarium has stopped", "Open it again to go on.");
};
document.addEventListener("visibilitychange", watch);
tell("/tools", { editing: false }); // This page always starts in View mode.
watch();
stir();
