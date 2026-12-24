// The page: View mode shows the wallpaper and nothing else once the pointer
// rests, Edit mode changes it, and the gallery picks another. The server says
// how things stand, and the page draws that; it keeps no truth of its own.

const byId = (id) => document.getElementById(id);
const canvas = byId("picture");
const poster = byId("poster");
const words = byId("words");
const paint = canvas.getContext("2d", { alpha: false });

let state = {}; // The latest from the server.
let mode = "view";
let list = []; // Every wallpaper, for the gallery and the arrows.
let filter = "all";
let turned = false; // Whether the person has moved the view since it was opened.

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
      else poster.removeAttribute("src");
    }
    poster.hidden = false;
    poster.classList.remove("gone");
  } else {
    posterFor = "";
    poster.classList.add("gone");
  }
}

/** Takes the gallery's picture, once the wallpaper has settled. */
let taking = null;
let takingFor = "";
function takePicture() {
  const { wallpaper, opening, status, problem, work, tools, build } = state;
  const clean = !picked && !build && !(mode === "edit" && (tools.grid || tools.outline));
  const wanted = wallpaper?.needsPicture && clean && !opening && !problem && !turned && !work.busy && status === "running" && stream;
  const which = wanted ? `${wallpaper.file} ${wallpaper.changed} ${wallpaper.hidden}` : "";
  if (which === takingFor) return;
  takingFor = which;
  clearTimeout(taking);
  if (!wanted) return;
  taking = setTimeout(() => {
    const small = make("canvas", { width: 960, height: 540 });
    const brush = small.getContext("2d");
    brush.imageSmoothingQuality = "high";
    brush.drawImage(canvas, 0, 0, 960, 540);
    const { file } = wallpaper;
    small.toBlob((blob) => fetch(`/picture?file=${encodeURIComponent(file)}`, { method: "POST", body: blob }), "image/jpeg", 0.88);
  }, 5000);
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
    turned = true;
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
  if (mode !== "edit" || event.button !== 0 || far > 5) return;
  const box = canvas.getBoundingClientRect();
  picked = true;
  tell("/input", { lines: [`pick ${(event.clientX - box.left) / box.width} ${(event.clientY - box.top) / box.height}`] });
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
  tell("/input", { lines: ["reset"] });
  turned = false;
  takePicture();
};

// --- Modes ---

function setMode(next) {
  mode = next;
  document.body.classList.replace(next === "edit" ? "view" : "edit", next);
  byId("panel").inert = next === "view";
  byId("dock").inert = next === "edit";
  if (next === "view") picked = false;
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
  if (event.key === "Escape" && !byId("gallery").hidden) return closeGallery();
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

let chosen = false; // Whether the person has picked Claude or ChatGPT.
const makers = [...document.querySelectorAll("#makers input")];
for (const input of makers) input.onchange = () => ((chosen = true), showWork());

const CONNECTION = { ready: "Signed in", found: "Installed", "signed out": "Signed out", missing: "Not installed" };
const HELP = {
  claude: { missing: "To use Claude, install Claude Code on this computer and sign in there." },
  chatgpt: {
    missing: "To use ChatGPT, install the ChatGPT app or Codex on this computer and sign in there.",
    "signed out": "Sign in to the ChatGPT app or Codex on this computer first.",
  },
};
const usable = (ai) => ["ready", "found"].includes(state.work[ai]);

function showWork() {
  const { work } = state;
  for (const input of makers) {
    const there = usable(input.value);
    input.disabled = !there;
    input.nextElementSibling.classList.toggle("there", there);
    input.nextElementSibling.querySelector("small").textContent = CONNECTION[work[input.value]];
  }
  if (!chosen || !usable(makers.find((input) => input.checked)?.value)) {
    for (const input of makers) input.checked = input === makers.find((other) => usable(other.value));
  }
  const help = makers.map((input) => HELP[input.value][work[input.value]]).filter(Boolean);
  byId("connect-help").hidden = !help.length;
  byId("connect-help").firstElementChild.textContent = help.join(" ");
  const nobody = !makers.some((input) => usable(input.value));
  byId("change").disabled = byId("create").disabled = nobody;
  byId("ready").hidden = work.busy;
  byId("working").hidden = !work.busy;
  byId("step").textContent = work.step;
  const outcome = byId("outcome");
  outcome.hidden = work.busy || !(work.error || work.note);
  outcome.textContent = work.error || work.note;
  outcome.className = work.error ? "wrong" : "";
  byId("undo").hidden = work.busy || !work.undo;
}

async function describe(fresh) {
  if (!words.value.trim()) return words.focus();
  const ai = makers.find((input) => input.checked)?.value;
  if (await tell("/describe", { ai, fresh, words: words.value })) words.value = "";
}
byId("ask").onsubmit = (event) => {
  event.preventDefault();
  describe(false);
};
byId("create").onclick = () => describe(true);
byId("stop").onclick = () => tell("/stop");
byId("undo").onclick = () => tell("/undo");
byId("connect").onclick = () => tell("/connect");

let drawnThings = "";
const unfolded = new Set();

/** A switch that shows or hides things. "mixed" means some of them. */
function lightSwitch(names, on, label) {
  const button = make("button", { type: "button", className: "switch" });
  button.setAttribute("role", "switch");
  button.setAttribute("aria-checked", on);
  button.setAttribute("aria-label", label);
  button.dataset.key = label;
  button.onclick = () => tell("/things", { names, shown: on !== true });
  return button;
}

function showThings() {
  const { groups } = state.wallpaper;
  const now = JSON.stringify(groups);
  if (now === drawnThings) return;
  drawnThings = now;
  const focused = document.activeElement?.dataset?.key;
  const free = groups.flatMap((group) => group.things).filter((thing) => !thing.needed);
  byId("show-all").hidden = free.every((thing) => thing.shown);
  byId("show-all").onclick = () => tell("/things", { names: free.map((thing) => thing.name), shown: true });
  byId("groups").replaceChildren(...groups.map(({ name, things }) => {
    const others = things.filter((thing) => !thing.needed);
    const on = others.filter((thing) => thing.shown).length;
    const summary = make("summary", {}, icon("right"), name);
    if (on < others.length) summary.append(make("small", {}, `${on + things.length - others.length} of ${things.length}`));
    const rows = things.map((thing) => {
      const row = make("li", { className: thing.shown ? "" : "off" }, capital(thing.name));
      if (thing.count > 1) row.append(make("small", {}, String(thing.count)));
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

const TOOLS = { grid: "Grid and problems", outline: "Outline everything", steps: "Show things being placed" };
const TROUBLE = {
  inside: "is inside", floats: "floats", hangs: "hangs over the ground", buried: "is buried", dry: "is out of the water",
  underground: "is partly in the ground", outside: "sticks out of the glass",
};
let drawnTools = "";

function showTools() {
  const { tools, check, build } = state;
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

async function refresh() {
  list = await (await fetch("/wallpapers")).json();
  if (!byId("gallery").hidden) showGallery();
}

function open(wallpaper) {
  closeGallery();
  if (wallpaper.file !== state.wallpaper?.file) tell("/open", { file: wallpaper.file });
}

async function favourite(wallpaper) {
  await tell("/favourite", { file: wallpaper.file, on: !wallpaper.favourite });
  refresh();
}

async function remove(wallpaper, on) {
  await tell("/remove", { file: wallpaper.file, on });
  refresh();
  if (on) toast(`${wallpaper.name} is out of the gallery.`, () => remove(wallpaper, false));
}

function originOf({ maker, made }) {
  const who = { claude: "Made by Claude", chatgpt: "Made by ChatGPT" }[maker];
  const day = new Date(made).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" });
  return who ? `${who} on ${day}` : "";
}

function card(wallpaper) {
  const { file, name, description } = wallpaper;
  const frame = make("span", { className: "frame" });
  if (wallpaper.hasPicture) frame.append(make("img", { src: pictureOf(wallpaper), alt: "", loading: "lazy" }));
  else frame.style.background = skyOf(wallpaper);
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

function showGallery() {
  const wanted = byId("search").value.trim().toLowerCase();
  const removed = byId("filters").querySelector('[data-filter="removed"]');
  removed.hidden = !list.some((wallpaper) => wallpaper.removed);
  if (removed.hidden && filter === "removed") filter = "all";
  for (const button of byId("filters").children) button.setAttribute("aria-pressed", button.dataset.filter === filter);
  const found = list.filter((wallpaper) => {
    if (wallpaper.removed !== (filter === "removed")) return false;
    if (filter === "favourites" && !wallpaper.favourite) return false;
    return `${wallpaper.name} ${wallpaper.description} ${wallpaper.words}`.toLowerCase().includes(wanted);
  });
  const cards = found.map(card);
  if (filter === "all" && !wanted) {
    const frame = make("span", { className: "frame" }, icon("plus"));
    const start = make("button", { type: "button", className: "open" }, frame, make("h2", {}, "Make a new one"), make("p", {}, "Describe it in your own words, and Claude or ChatGPT builds it."));
    start.onclick = () => {
      closeGallery();
      setMode("edit");
      words.focus();
    };
    cards.push(make("li", { className: "card new" }, start));
  }
  byId("wallpapers").replaceChildren(...cards);
  byId("empty").hidden = cards.length > 0;
  byId("empty").textContent = wanted
    ? `Nothing here matches “${byId("search").value.trim()}”.`
    : "No favourites yet. Press the heart on a wallpaper to keep it here.";
}

let cameFrom = null;
function openGallery() {
  cameFrom = document.activeElement;
  byId("gallery").hidden = false;
  byId("app").inert = true;
  byId("search").value = "";
  filter = "all";
  showGallery();
  refresh();
  byId("close-gallery").focus({ focusVisible: false });
  watch();
}
function closeGallery() {
  if (byId("gallery").hidden) return;
  byId("gallery").hidden = true;
  byId("app").inert = false;
  cameFrom?.focus({ focusVisible: false });
  watch();
  stir();
}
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
    ["Processor", `${Math.round(usage.cpu)}%`],
    ["Memory", size(usage.memory)],
    // A Mac has one memory for everything, so it says nothing about the graphics'.
    ...(usage.gpu === undefined ? [] : [["Graphics", `${Math.round(usage.gpu)}%`]]),
    ...(usage.video === undefined ? [] : [["Graphics memory", size(usage.video)]]),
    ["Pictures a second", String(usage.fps)],
  ];
  byId("usage").replaceChildren(...rows.map(([name, value]) => make("div", {}, make("dt", {}, name), make("dd", {}, value))));
}

function notice(title, detail = "") {
  const box = byId("notice");
  box.hidden = !title;
  box.firstElementChild.textContent = title;
  box.lastElementChild.textContent = detail;
}

function showState() {
  const { status, detail, problem, wallpaper } = state;
  // View mode stays free of words unless something is wrong.
  const waiting = { starting: "Starting", building: "Building the latest change" }[status];
  if (status === "failed") notice("The engine could not start", detail);
  else if (problem) notice("This wallpaper has a mistake in it", problem);
  else if (waiting && mode === "edit") notice(waiting);
  else notice("");
  showUsage(state);
  showPoster();
  showWork();
  takePicture();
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
  state = JSON.parse(event.data);
  const { wallpaper } = state;
  if (before?.file !== wallpaper?.file) turned = false;
  const key = (one) => one && `${one.file} ${one.changed} ${one.pictured}`;
  if (key(before) !== key(wallpaper)) refresh();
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
