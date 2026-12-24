// The app itself: runs the engine, keeps the wallpapers, and serves the page
// that shows them. Only this computer's own pages may use it.

import { existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, watch, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import path from "node:path";

import { createDescriber } from "../tools/describe.mjs";
import { createEngine } from "./engine.mjs";
import { thingsIn, without } from "./things.mjs";
import { openWallpapers } from "./wallpapers.mjs";

const FIRST = "forest-pool.json";
const LARGEST_PICTURE = 2_000_000;
/** Pictures of the last scene that can still be on their way when it changes. */
const LATE = 8;
const PAGE = {
  "/": ["index.html", "text/html; charset=utf-8"],
  "/style.css": ["style.css", "text/css; charset=utf-8"],
  "/page.js": ["page.js", "text/javascript; charset=utf-8"],
};

/** Whose models are in the wallpapers. Their licences ask for it to be shown. */
function credits() {
  const places = ["../licences/models.txt", "../art/creatures/found/ready/CREDITS.txt"];
  const file = places.map((place) => path.join(import.meta.dirname, place)).find((place) => existsSync(place));
  if (!file) return [];
  const lines = readFileSync(file, "utf8").matchAll(/^\w+ +"(.+)" by (.+), (CC[^,]*), (https:\S+)(.*)$/gm);
  return [...lines].map(([, title, by, licence, link, rest]) => ({ title, by, licence, link, changed: rest.includes("changed") }));
}

/** Copies left behind by an app that was closed abruptly. */
function clearOldCopies(folder) {
  for (const file of readdirSync(folder)) {
    const owner = file.match(/^shown-(\d+)\.json/)?.[1];
    if (!owner) continue;
    try {
      process.kill(Number(owner), 0); // Only asks whether it is there.
    } catch (error) {
      if (error.code === "ESRCH") rmSync(path.join(folder, file), { force: true });
    }
  }
}

/**
 * `root` holds the scenes, assets and the database. Nothing is drawn until
 * `start(binary)` is called with the engine.
 */
export function createApp({ root, port = 0 }) {
  const scenes = path.join(root, "scenes");
  const folder = path.join(root, "target", "live");
  mkdirSync(folder, { recursive: true });
  const wallpapers = openWallpapers({
    database: path.join(root, "wallpapers.db"),
    scenes,
    starters: path.join(import.meta.dirname, "starters"),
  });
  wallpapers.sync();

  const viewers = new Set();
  const listeners = new Set();
  // `opening` lasts until the first picture of the wallpaper that was picked.
  let state = { status: "starting", detail: "", problem: "", usage: null, opening: true, build: null, check: null };
  // What helps with making a scene. All of it is drawn into the picture, so
  // only Edit mode has it.
  let tools = { grid: false, outline: false, steps: true };
  let editing = false;
  let told = "";
  let late = 0;
  let lastPicture = null;

  // The engine draws a copy of the open scene, without what is switched off.
  const shown = path.join(folder, `shown-${process.pid}.json`);
  clearOldCopies(folder);
  let file = [wallpapers.setting("open"), FIRST, wallpapers.all()[0]?.file].find((name) => name && wallpapers.has(name));
  let text = "";
  let scene = {};

  // --- What the page is told ---

  const news = () => `data: ${JSON.stringify({ ...state, tools, work: describer.state(), wallpaper: about() })}\n\n`;
  const tell = () => {
    useTools();
    const message = news();
    for (const listener of listeners) listener.write(message);
  };
  function report(status, detail = "") {
    state = { ...state, status, detail };
    tell();
  }
  /** Tells the engine which tools to show, if that has changed. */
  function useTools(again = false) {
    const lines = [
      `grid ${editing && tools.grid ? "on" : "off"}`,
      `outline ${editing && tools.outline ? "all" : "off"}`,
      // Things get their place one after the other only while a scene is made.
      `build ${editing && tools.steps && describer.state().busy ? "on" : "off"}`,
    ].join("\n");
    if (lines === told && !again) return;
    told = lines;
    engine.command(lines);
  }
  function about() {
    const row = file && wallpapers.one(file);
    if (!row) return null;
    return { ...row, groups: thingsIn(scene, row.hidden), needsPicture: row.pictured < row.changed };
  }

  // --- The open wallpaper ---

  /** Writes what the engine is to draw. It notices by itself. */
  function present() {
    text = readFileSync(path.join(scenes, file), "utf8");
    let drawn = text;
    try {
      scene = JSON.parse(text);
      drawn = JSON.stringify(without(scene, wallpapers.one(file)?.hidden));
    } catch {
      // The engine says what is wrong with it.
    }
    // In one go, so that it never reads half a file.
    writeFileSync(`${shown}.new`, drawn);
    renameSync(`${shown}.new`, shown);
    state = { ...state, build: null, check: null };
  }

  function open(name) {
    file = name;
    wallpapers.sync();
    wallpapers.opened(file);
    wallpapers.set("open", file);
    state = { ...state, problem: "", opening: true };
    late = 0;
    present();
    command(`open ${shown}`);
    watched();
    tell();
  }

  let waiting;
  watch(scenes, () => {
    clearTimeout(waiting);
    waiting = setTimeout(() => {
      wallpapers.sync();
      try {
        if (file && readFileSync(path.join(scenes, file), "utf8") !== text) present();
      } catch {
        // It was taken away; the engine keeps drawing the last version.
      }
      tell();
    }, 120);
  });

  // --- The engine ---

  const engine = createEngine({
    root,
    options: () => ["--preview", shown],
    report(status, detail) {
      if (status === "running") useTools(true); // It may be a new engine.
      report(status, detail);
    },
    build(step) {
      // A replay leaves this on.
      if (step.done) useTools(true);
      state = { ...state, build: step.done ? null : step };
      tell();
    },
    check({ count, things, problems }) {
      state = { ...state, check: { count, things, problems: problems.slice(0, 40) } };
      tell();
    },
    note(kind, text) {
      state = { ...state, problem: kind === "problem" ? text : "" };
      late = LATE;
      tell();
    },
    usage(usage) {
      state = { ...state, usage };
      tell();
    },
    picture(jpeg, frame) {
      lastPicture = jpeg;
      // Skip pictures for a slow page rather than falling behind.
      for (const viewer of viewers) if (!viewer.writableNeedDrain) viewer.write(frame);
      if (state.opening && late && --late === 0) {
        state = { ...state, opening: false };
        watched();
        tell();
      }
    },
  });
  const command = engine.command;
  const watched = () => engine.watch(viewers.size > 0 || !lastPicture || Boolean(state.opening));

  function start(binary, done) {
    if (file) present();
    engine.start(binary, done);
  }

  // --- Claude and ChatGPT ---

  const named = (whole) => path.basename(whole);
  const describer = createDescriber({
    root,
    engine: engine.binary,
    show(whole) {
      if (path.dirname(whole) === scenes) open(named(whole));
      else command(`open ${whole}`); // A scene that is still being made.
    },
    current: () => path.join(scenes, file ?? ""),
    view: () => lastPicture,
    tell,
    made: (whole, ai, words) => wallpapers.made(named(whole), ai, words),
    history: {
      has: (whole) => wallpapers.history.has(named(whole)),
      push: (whole, ...rest) => wallpapers.history.push(named(whole), ...rest),
      pop: (whole) => wallpapers.history.pop(named(whole)),
    },
    hidden: () => wallpapers.one(file)?.hidden ?? [],
  });

  // --- The page and its requests ---

  /** Requests that change something: what they send, and what they do with it. */
  const actions = {
    "/open": ({ file: name }) => open(known(name)),
    "/favourite": ({ file: name, on }) => wallpapers.favourite(known(name), on === true),
    "/remove": ({ file: name, on }) => wallpapers.remove(known(name), on === true),
    "/things": ({ names, shown: on }) => {
      if (!Array.isArray(names) || !file) throw new Error("Nothing to switch.");
      const there = thingsIn(scene).flatMap((group) => group.things).filter((thing) => !thing.needed);
      const hidden = new Set(wallpapers.one(file).hidden);
      for (const { name } of there) if (names.includes(name)) on === true ? hidden.delete(name) : hidden.add(name);
      wallpapers.hide(file, [...hidden]);
      present();
    },
    "/describe": ({ ai, fresh, words }) => {
      if (!["claude", "chatgpt"].includes(ai)) throw new Error("Choose Claude or ChatGPT.");
      if (typeof words !== "string" || !words.trim()) throw new Error("Describe what you want first.");
      if (!engine.binary()) throw new Error("The engine is still starting.");
      if (describer.state().busy) throw new Error("It is still working on the last one.");
      describer.run({ ai, fresh: fresh === true, words: words.trim().slice(0, 6000) }).catch((error) => console.log(error.message));
    },
    "/connect": () => describer.connect(),
    "/stop": () => describer.stop(),
    "/undo": () => describer.undo(),
    "/tools": (wanted) => {
      if (typeof wanted.editing === "boolean") editing = wanted.editing;
      for (const name of Object.keys(tools)) if (typeof wanted[name] === "boolean") tools = { ...tools, [name]: wanted[name] };
      if (!editing) command("pick");
    },
    "/check": () => command("check json"),
    "/replay": () => command("build again"),
    "/input": ({ lines }) => {
      if (!Array.isArray(lines)) throw new Error("Nothing to do.");
      for (const line of lines.slice(0, 8)) if (/^(drag|pan|zoom|reset|pick)( -?[\d.e+-]+){0,2}$/.test(line)) command(line);
    },
  };

  function known(name) {
    if (typeof name !== "string" || !wallpapers.has(name)) throw new Error("That wallpaper is no longer there.");
    return name;
  }

  function body(request, largest) {
    return new Promise((resolve, reject) => {
      const parts = [];
      let size = 0;
      request.on("data", (data) => {
        size += data.length;
        if (size <= largest) parts.push(data);
      });
      request.on("end", () => (size > largest ? reject(new Error("That is too large.")) : resolve(Buffer.concat(parts))));
      request.on("error", reject);
    });
  }

  const server = createServer(async (request, response) => {
    const origin = request.headers.origin?.replace(/^https?:\/\//, "");
    const host = request.headers.host ?? "";
    if (!/^(localhost|127\.0\.0\.1)(:\d+)?$/.test(host) || (origin && origin !== host)) return response.writeHead(403).end();
    const answer = (code, type, data) => response.writeHead(code, { "Content-Type": type, "Cache-Control": "no-store" }).end(data);
    const url = new URL(request.url, "http://localhost");
    const post = request.method === "POST";
    try {
      if (post && Object.hasOwn(actions, url.pathname)) {
        actions[url.pathname](JSON.parse((await body(request, 40_000)).toString() || "{}"));
        response.writeHead(204).end();
        if (url.pathname !== "/input") tell();
      } else if (url.pathname === "/picture") {
        const name = known(url.searchParams.get("file"));
        if (post) {
          const picture = await body(request, LARGEST_PICTURE);
          if (picture.readUInt16BE(0) !== 0xffd8) throw new Error("That is not a picture.");
          wallpapers.savePicture(name, picture);
          response.writeHead(204).end();
          return tell();
        }
        const picture = wallpapers.picture(name);
        if (picture) answer(200, "image/jpeg", picture);
        else response.writeHead(404).end();
      } else if (post) {
        response.writeHead(404).end();
      } else if (Object.hasOwn(PAGE, url.pathname)) {
        const [name, type] = PAGE[url.pathname];
        answer(200, type, readFileSync(path.join(import.meta.dirname, "page", name)));
      } else if (url.pathname === "/wallpapers") {
        wallpapers.sync();
        answer(200, "application/json", JSON.stringify(wallpapers.all()));
      } else if (url.pathname === "/credits") {
        answer(200, "application/json", JSON.stringify(credits()));
      } else if (url.pathname === "/frames") {
        response.writeHead(200, { "Content-Type": "application/octet-stream", "Cache-Control": "no-store" });
        response.flushHeaders();
        viewers.add(response);
        if (lastPicture) {
          const length = Buffer.alloc(4);
          length.writeUInt32LE(lastPicture.length);
          response.write(Buffer.concat([length, lastPicture]));
        }
        response.on("close", () => {
          viewers.delete(response);
          watched();
        });
        watched();
      } else if (url.pathname === "/events") {
        response.writeHead(200, { "Content-Type": "text/event-stream", "Cache-Control": "no-store" });
        response.write(news());
        listeners.add(response);
        response.on("close", () => listeners.delete(response));
      } else {
        response.writeHead(404).end();
      }
    } catch (error) {
      if (!response.headersSent) answer(400, "text/plain; charset=utf-8", error.message);
    }
  });

  function close() {
    describer.stop();
    engine.close();
    rmSync(shown, { force: true });
    wallpapers.close();
  }

  return new Promise((resolve, reject) => {
    server.on("error", reject);
    server.listen(port, "127.0.0.1", () => {
      resolve({ start, report, close, url: `http://localhost:${server.address().port}` });
    });
  });
}
