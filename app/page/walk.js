// Going into the tank as someone small: a button in the dock, and then the keys
// and the mouse belong to that person until Escape is pressed. It brings its own
// button, styles and hint, and takes the keys before page.js gets them.
//
// Where the engine can, it shows this in a window of its own over the whole
// screen and reads the keys itself, because that is quicker than any page.
// Then this only waits until the person is out again.

const KEYS = {
  KeyW: "w", ArrowUp: "w", KeyS: "s", ArrowDown: "s", KeyA: "a", ArrowLeft: "a", KeyD: "d", ArrowRight: "d",
  ShiftLeft: "shift", ShiftRight: "shift", Space: "space", KeyC: "c",
};
/** So far the head turns for each pixel of the mouse, in radians. */
const TURN = 0.0022;
/** The hint goes away so long after the first steps. */
const LEARNT = 6000;

document.head.append(Object.assign(document.createElement("style"), { textContent: `
  #walk { position: absolute; z-index: 4; inset: 0; outline: none; touch-action: none; }
  #walk.ready { cursor: none; }
  #walk .keys { position: absolute; bottom: 26px; left: 50%; translate: -50%; display: flex; flex-wrap: wrap; justify-content: center; gap: 8px 20px; width: max-content; max-width: calc(100% - 36px); padding: 12px 20px; border-radius: 20px; background: rgb(18 22 21 / 0.62); -webkit-backdrop-filter: blur(20px); backdrop-filter: blur(20px); transition: opacity 0.6s; }
  #walk .keys.learnt { opacity: 0; }
  #walk .keys span { display: flex; align-items: center; gap: 7px; }
  #walk kbd { min-width: 26px; padding: 2px 7px; border-radius: 7px; background: rgb(255 255 255 / 0.16); font: inherit; font-weight: 600; text-align: center; }
  #walk .rest { position: absolute; top: 24px; left: 50%; translate: -50%; width: max-content; max-width: calc(100% - 36px); padding: 11px 18px; border-radius: 14px; background: rgb(18 22 21 / 0.86); font-weight: 500; }
  #walk.ready .rest { display: none; }
  #walk.away { cursor: pointer; }
  #walk:is(.away, .asked) :is(.rest, .keys) { display: none; }
  body.walking #dock, body.walking #busy { visibility: hidden; }
` }));

const button = Object.assign(document.createElement("button"), { type: "button", id: "go-inside" });
button.setAttribute("aria-label", "Go inside and walk around");
button.innerHTML = `<svg viewBox="0 0 24 24"><circle cx="13" cy="4.8" r="1.9"/><path d="m8 11.2 3.4-2.7 3 .9 1.3 2.8 2.8 1M11.4 8.5l-.8 5.3 3.2 2.6.8 4.6M10.6 13.8 9.8 17l-3 3.8"/></svg>`;
document.getElementById("mode-edit").after(button);

/** Everything there is while someone is inside, and nothing otherwise. */
let visit = null;

/** Tells the engine, always in the order in which it happened. */
async function send(about) {
  if (about.sending) return;
  about.sending = true;
  while (about.lines.length || about.right || about.down) {
    const lines = about.lines.splice(0, 7);
    if (about.right || about.down) lines.push(`turn ${about.right.toFixed(4)} ${about.down.toFixed(4)}`);
    about.right = about.down = 0;
    try {
      await fetch("/input", { method: "POST", body: JSON.stringify({ lines }) });
    } catch {
      break; // The app is gone, which the page already shows.
    }
  }
  about.sending = false;
}

function hold(name, down) {
  const { held } = visit;
  if (held.has(name) === down) return;
  if (down) held.add(name);
  else held.delete(name);
  visit.lines.push(["keys", ...held].join(" "));
  send(visit);
}

function letGo() {
  if (!visit.held.size) return;
  visit.held.clear();
  visit.lines.push("keys");
  send(visit);
}

const isReady = () => document.pointerLockElement === visit?.cover;

/** The middle of the screen that this page is on, in the points of all screens. */
function screenPoint() {
  const [x, y] = [screenX + outerWidth / 2, screenY + outerHeight / 2];
  return `${Math.round(x * devicePixelRatio)} ${Math.round(y * devicePixelRatio)}`;
}

/** Holds the mouse. Some browsers don't allow that, and then it is followed as it is. */
async function lock() {
  const { cover } = visit;
  try {
    // As the hand moves it, without what the system adds for quick moves.
    await cover.requestPointerLock({ unadjustedMovement: true });
  } catch {
    try {
      await cover.requestPointerLock();
    } catch (error) {
      // Right after Escape it is only refused for a moment, and a click helps.
      if (visit && error.name !== "NotAllowedError" && error.name !== "SecurityError") loosen();
    }
  }
}

/** Turns with a mouse that is not held. At the edge of the picture it can't go on, so there the turning does. */
function loosen() {
  if (visit.loose) return;
  const { cover } = visit;
  const here = visit;
  visit.loose = true;
  cover.classList.add("ready");
  let before = performance.now();
  const turnOn = (now) => {
    if (visit !== here) return;
    const seconds = Math.min(0.1, (now - before) / 1000);
    before = now;
    const [x, y] = here.edge;
    if (x || y) {
      here.right += x * 2.4 * seconds;
      here.down += y * 1.4 * seconds;
      send(here);
    }
    requestAnimationFrame(turnOn);
  };
  requestAnimationFrame(turnOn);
}

/** From -1 to 1: how far into the outer eighth of the picture this is. */
const push = (at, all) => {
  const part = (at / all) * 2 - 1;
  return Math.sign(part) * Math.min(1, Math.max(0, (Math.abs(part) - 0.75) / 0.2));
};

async function enter() {
  if (visit) return;
  const cover = Object.assign(document.createElement("div"), { id: "walk", className: "asked", tabIndex: -1 });
  cover.innerHTML = `
    <p class="rest" role="status">Click the picture to go on looking around</p>
    <div class="keys"><span><kbd>W</kbd><kbd>A</kbd><kbd>S</kbd><kbd>D</kbd>Walk and swim</span><span><kbd>Shift</kbd>Faster</span>
    <span><kbd>Space</kbd>Jump, climb, swim up</span><span><kbd>C</kbd>Crouch, dive</span><span><kbd>Esc</kbd>Go out</span></div>`;
  visit = { cover, held: new Set(), lines: [`enter ${screenPoint()}`], right: 0, down: 0, sending: false, learnt: 0, news: null, inside: false, loose: false, edge: [0, 0] };
  const here = visit;
  document.getElementById("stage").append(cover);
  document.body.classList.add("walking");
  cover.focus({ preventScroll: true });
  cover.onpointerdown = (event) => {
    event.preventDefault();
    if (visit.inside === "window") {
      // It may be behind other windows.
      visit.lines.push(`enter ${screenPoint()}`);
      send(visit);
    } else if (visit.inside && !isReady() && !visit.loose) lock();
  };
  cover.onpointermove = (event) => {
    if (!isReady() && !visit.loose) return;
    if (visit.loose) {
      const box = cover.getBoundingClientRect();
      visit.edge = [push(event.clientX - box.left, box.width), push(event.clientY - box.top, box.height)];
    }
    visit.right += event.movementX * TURN;
    visit.down += event.movementY * TURN;
    send(visit);
  };
  cover.onpointerleave = () => (here.edge = [0, 0]);
  cover.oncontextmenu = (event) => event.preventDefault();
  // Asked before listening, or this would still hear of the last time.
  await send(visit);
  if (visit !== here) return;
  here.news = new EventSource("/events");
  // Another tank was opened, there is no room in this one, or the engine is new.
  here.news.onmessage = ({ data }) => {
    const { inside, nowhere } = JSON.parse(data);
    if (visit !== here) return;
    if (nowhere) say("There is no dry, open place in this tank to stand on.");
    if (nowhere || (visit.inside && !inside)) leave();
    else if (inside && !visit.inside) {
      visit.inside = inside;
      cover.classList.remove("asked");
      cover.classList.toggle("away", inside === "window");
      if (inside !== "window") lock();
    }
  };
}

function leave() {
  if (!visit) return;
  const { cover, news } = visit;
  visit.lines.push("keys", "leave");
  send(visit);
  news?.close();
  clearTimeout(visit.learnt);
  visit = null;
  cover.remove();
  document.body.classList.remove("walking");
  if (document.pointerLockElement === cover) document.exitPointerLock();
  button.focus({ preventScroll: true, focusVisible: false });
}

function say(text) {
  const box = document.getElementById("toast");
  box.firstElementChild.textContent = text;
  box.lastElementChild.hidden = true;
  box.hidden = false;
  setTimeout(() => (box.hidden = true), 7000);
}

button.onclick = enter;
document.addEventListener("pointerlockchange", () => {
  if (!visit || visit.loose) return;
  const { cover } = visit;
  const was = cover.classList.contains("ready");
  cover.classList.toggle("ready", isReady());
  if (!was || isReady()) return;
  letGo();
  // The browser keeps Escape for itself and only lets go of the mouse. It also
  // does that for another window, and then one comes back to where one was.
  if (document.hasFocus()) leave();
});
addEventListener("blur", () => visit && letGo());
addEventListener("pagehide", () => {
  // The page is going away, so nothing may be waited for.
  if (visit) navigator.sendBeacon("/input", JSON.stringify({ lines: ["keys", "leave"] }));
});
for (const kind of ["keydown", "keyup"]) {
  addEventListener(kind, (event) => {
    if (!visit) return;
    // With these held, it is meant for the browser or the system.
    const name = KEYS[event.code];
    if (kind === "keydown" && (event.metaKey || event.altKey || (event.ctrlKey && !name))) return;
    event.stopImmediatePropagation();
    if (event.code === "Escape" && kind === "keydown") {
      event.preventDefault();
      return leave();
    }
    if (!name) return;
    event.preventDefault();
    if (visit.inside !== true) return;
    hold(name, kind === "keydown");
    visit.learnt ||= setTimeout(() => visit?.cover.querySelector(".keys").classList.add("learnt"), LEARNT);
  }, { capture: true });
}
