// The app itself: runs the engine, keeps the wallpapers, assets and skills, and
// serves the page that shows them. Only this computer's own pages may use it,
// and assistants through connect.mjs.

import { randomBytes } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, watch, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import path from "node:path";
import { DatabaseSync } from "node:sqlite";

import { openAssets } from "./assets.mjs";
import { createDesktop } from "./desktop.mjs";
import { createEngine } from "./engine.mjs";
import { createFiles } from "./files.mjs";
import { createGraphics } from "./graphics.mjs";
import { addressFile } from "./home.mjs";
import { listSkills, readSkill } from "./skills.mjs";
import { createStudio } from "./studio.mjs";
import { recounted } from "./scenefile.mjs";
import { shared, thingsIn, without } from "./things.mjs";
import { TOOLS } from "./tools.mjs";
import { createPictures } from "./pictures.mjs";
import { openWallpapers } from "./wallpapers.mjs";
import { createWork } from "./work.mjs";

const FIRST = "forest-pool.json";
/** For pictures of the gallery, whose address changes with them. */
const KEPT = "private, max-age=31536000, immutable";
const LARGEST_WORK = 8_000_000; // A whole scene, or a long text.
/** Pictures of the last scene that can still be on their way when it changes. */
const LATE = 8;
/** What assistants did last, for the page. */
const LOG = 5;
/** After an assistant's last change, more are expected for so long. */
const MORE_COMING = 60_000;
/** What the page may tell the engine by itself. The keys are those of someone in the tank. */
const INPUT = /^((drag|pan|zoom|reset|pick|follow|turn|enter|leave|time)( -?[\d.e+-]+){0,2}|keys( (w|a|s|d|shift|space|c)){0,7})$/;
const PAGE = {
  "/": ["index.html", "text/html; charset=utf-8"],
  "/style.css": ["style.css", "text/css; charset=utf-8"],
  "/page.js": ["page.js", "text/javascript; charset=utf-8"],
  "/walk.js": ["walk.js", "text/javascript; charset=utf-8"],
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
    const owner = file.match(/^(?:shown|studio)-(\d+)[-.]/)?.[1];
    if (!owner) continue;
    try {
      process.kill(Number(owner), 0); // Only asks whether it is there.
    } catch (error) {
      if (error.code === "ESRCH") rmSync(path.join(folder, file), { force: true });
    }
  }
}

/** How an assistant is called, from what its program calls itself. */
function called(name) {
  if (/claude/i.test(name)) return "Claude";
  if (/chatgpt|codex|openai/i.test(name)) return "ChatGPT";
  return name.replace(/[^\p{L}\p{N} .-]/gu, "").slice(0, 40).trim() || "An assistant";
}

/**
 * `root` holds the scenes, assets, skills and the database. Nothing is drawn
 * until `start(binary)` is called with the engine. `developing` shows what it
 * uses of the computer in View mode too.
 */
export function createApp({ root, port = 0, developing = false }) {
  const scenes = path.join(root, "scenes");
  const folder = path.join(root, "target", "live");
  const starters = path.join(import.meta.dirname, "starters");
  mkdirSync(folder, { recursive: true });
  const db = new DatabaseSync(path.join(root, "wallpapers.db"));
  // Everything waits while the disk confirms a change, which takes seconds when
  // it is busy. So it is only asked after 40 MB. A power cut may undo the last
  // changes then, but breaks nothing.
  db.exec("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA wal_autocheckpoint = 10000; PRAGMA foreign_keys = ON;");
  const files = createFiles({ root });
  const wallpapers = openWallpapers({ db, scenes, starters });
  wallpapers.sync();

  const viewers = new Set();
  const listeners = new Set();
  // `inside` is true while the person walks around in the tank, or "window" if
  // the engine shows that in a window of its own, and `nowhere` if
  // there is no place in it for that. `opening` lasts until the first picture of
  // the wallpaper that was picked, and `changing` says what is being done until
  // the picture shows it. `renewing` is building or waiting while a new engine is
  // made, and the one before may still draw until then.
  // `life` is how fast time goes, how old the tank is and who was born and died,
  // and `animal` the one that was clicked.
  let state = { life: null, animal: null, status: "starting", renewing: "", detail: "", problem: "", usage: null, opening: true, changing: "", build: null, check: null, drawn: 0, inside: false, nowhere: false };
  // What helps with making a scene. All of it is drawn into the picture, so
  // only Edit mode has it.
  let tools = { grid: false, outline: false, steps: true };
  let editing = false;
  // For the whole app, not for one wallpaper.
  const graphics = createGraphics({ settings: wallpapers, changed: (place, lines) => (place === "desktop" ? desktop.redraw() : command(lines)) });
  let told = "";
  let late = 0;
  let lastPicture = null;
  // Whether the last picture shows the scene as it is now.
  let settled = false;

  // The assistants that are connected, and what they did last.
  const assistants = new Map();
  const token = randomBytes(24).toString("base64url");
  let log = [];
  let logged = 0;
  let making = null;

  // The engine draws a copy of the open scene, without what is switched off.
  const shown = path.join(folder, `shown-${process.pid}.json`);
  clearOldCopies(folder);
  let file = [wallpapers.setting("open"), FIRST, wallpapers.all()[0]?.file].find((name) => name && wallpapers.has(name));
  let text = "";
  let scene = {};
  let groups = [];
  let groupsOf = "";
  let unlisted = "";

  // --- What the page is told ---

  const news = () => {
    const wallpaper = about();
    return `data: ${JSON.stringify({ ...state, problem: state.problem || unlisted, developing, graphics: graphics.about(), tools, work: working(), desktop: desktop.about(), wallpaper })}\n\n`;
  };
  let closed = false;
  const tell = () => {
    if (closed) return; // The database is gone by then.
    useTools();
    const message = news();
    for (const listener of listeners) listener.write(message);
  };
  function report(status, detail = "") {
    // Only a new engine says that it runs, and nobody is in its tank yet.
    state = { ...state, status, detail: detail || (state.renewing && state.detail), inside: state.inside && status !== "running" };
    if (status === "failed") state.renewing = "";
    tell();
  }
  /** What tools/live.mjs says of the engine it builds. */
  function renewing(status, detail) {
    const makes = status === "building" || status === "waiting";
    if (!makes) return report(status, detail);
    state = { ...state, renewing: status, detail };
    tell();
  }
  function working() {
    return {
      assistants: [...new Set(assistants.values())],
      connect: { program: process.execPath, options: [path.join(import.meta.dirname, "connect.mjs"), root] },
      log,
      undo: Boolean(file && wallpapers.history.has(file)),
    };
  }
  /** Tells the engine which tools to show, if that has changed. */
  function useTools(again = false) {
    const lines = [
      `grid ${editing && tools.grid ? "on" : "off"}`,
      `outline ${editing && tools.outline ? "all" : "off"}`,
      // How the tank is doing is only counted while somebody reads it.
      `life ${editing ? "on" : "off"}`,
      // Things get their place one after the other only while a scene is made.
      `build ${editing && tools.steps && making ? "on" : "off"}`,
    ].join("\n");
    if (lines === told && !again) return;
    told = lines;
    engine.command(lines);
  }
  function about() {
    const row = file && wallpapers.one(file);
    if (!row) return null;
    // Sizes come from the model files, and this is asked several times a second.
    const now = `${file} ${text.length} ${row.changed} ${row.hidden}`;
    if (now !== groupsOf) {
      // One odd scene must not end the whole program, as this runs from timers.
      try {
        groups = thingsIn(scene, row.hidden, assets.sizeOf);
        unlisted = "";
      } catch (error) {
        console.log(`The things in ${file} can't be listed: ${error.message}`);
        if (!groupsOf.startsWith(`${file} `)) groups = [];
        unlisted = "Something in its file is written in a way that can't be read, so its things can't be listed here.";
      }
      groupsOf = now;
    }
    return { ...row, groups };
  }

  // --- The open wallpaper ---

  /** The open scene as it is drawn, without what is switched off. */
  function withoutHidden() {
    try {
      scene = JSON.parse(text);
      return JSON.stringify(without(scene, wallpapers.one(file)?.hidden));
    } catch {
      return text; // The engine says what is wrong with it.
    }
  }

  /** Writes what the engine is to draw, which notices by itself. `changing` says on the page what is done. */
  function present(changing = "Changing the scene") {
    text = readFileSync(path.join(scenes, file), "utf8");
    const drawn = withoutHidden();
    // In one go, so that it never reads half a file.
    writeFileSync(`${shown}.new`, drawn);
    renameSync(`${shown}.new`, shown);
    engine.command("look");
    if (desktop.shows(file)) desktop.update(file, drawn);
    settled = false;
    late = 0;
    state = { ...state, changing, build: null, check: null };
  }

  function open(name) {
    file = name;
    wallpapers.sync();
    wallpapers.opened(file);
    wallpapers.set("open", file);
    state = { ...state, problem: "", opening: true, life: null, animal: null };
    present("Opening");
    command(`open ${shown}`);
    watched();
    tell();
  }

  function look() {
    wallpapers.sync();
    try {
      if (file && readFileSync(path.join(scenes, file), "utf8") !== text) present();
    } catch {
      // It was taken away; the engine keeps drawing the last version.
    }
    tell();
  }
  let waiting;
  const watcher = watch(scenes, () => {
    clearTimeout(waiting);
    waiting = setTimeout(look, 120);
  });

  // --- The desktop and the engine ---

  const desktop = createDesktop({ root, folder, settings: wallpapers, engine: () => engine.binary(), drawn: () => graphics.lines("desktop"), changed: () => tell() });
  desktop.begin();

  const engine = createEngine({
    root,
    options: () => ["--preview", shown],
    first: () => graphics.lines("page"),
    report(status, detail) {
      if (status === "running") {
        useTools(true); // It may be a new engine.
        state = { ...state, life: null, animal: null };
        desktop.askScreens();
      }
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
    inside(where) {
      state = { ...state, inside: where === "window" ? where : where === "true", nowhere: where === "nowhere" };
      tell();
    },
    life(kind, what) {
      state = { ...state, [kind]: what };
      tell();
    },
    note(kind, text) {
      state = { ...state, problem: kind === "problem" ? text : "" };
      late = LATE;
      tell();
    },
    graphics(list) {
      graphics.offered(list);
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
      if (!late || --late > 0) return;
      settled = true;
      if (!state.opening && !state.changing) return;
      state = { ...state, opening: false, changing: "" };
      watched();
      tell();
    },
  });
  const command = engine.command;
  const watched = () => engine.watch(viewers.size > 0 || !lastPicture || Boolean(state.opening));

  function start(binary, done) {
    if (file) present("");
    engine.start(binary, done);
  }

  // --- Assets, and what assistants do ---

  function drew() {
    state = { ...state, drawn: state.drawn + 1 }; // The gallery looks again then.
    tell();
  }
  const studio = createStudio({ root, engine: engine.binary });
  const assets = openAssets({ db, root, starters: path.join(starters, "assets"), studio, changed: drew });
  const work = createWork({
    root, wallpapers, assets, files, studio, open, graphics,
    current: () => file,
    view: () => (settled && viewers.size && !state.build && !(editing && (tools.grid || tools.outline)) ? lastPicture : null),
  });
  const pictures = createPictures({
    root, wallpapers, assets, studio, engine: engine.binary, changed: drew,
    scene: (name) => JSON.stringify(without(JSON.parse(readFileSync(path.join(scenes, name), "utf8")), wallpapers.one(name)?.hidden)),
  });
  const readScenes = () => wallpapers.all().flatMap(({ file, name }) => {
    try {
      return [{ name, scene: JSON.parse(readFileSync(path.join(scenes, file), "utf8")) }];
    } catch {
      return [];
    }
  });

  /** Runs a tool, and says on the page who does what. */
  async function use(who, { name, about = {} }) {
    const { title, annotations } = TOOLS.find((tool) => tool.name === name) ?? {};
    const entry = { id: ++logged, who, title: title ?? name, about: String(about.words || about.file || about.path || about.name || about.from || "").slice(0, 160), state: "running" };
    log = [entry, ...log].slice(0, LOG);
    if (title && !annotations.readOnlyHint) {
      clearTimeout(making);
      making = setTimeout(() => {
        making = null;
        tell();
      }, MORE_COMING);
    }
    tell();
    const finish = (change) => {
      log = log.map((one) => (one.id === entry.id ? { ...one, ...change } : one));
      look();
    };
    try {
      const answer = await work.run(name, about, who);
      finish({ state: "done" });
      return answer;
    } catch (error) {
      finish({ state: "failed" });
      return { content: [{ type: "text", text: error.message }], isError: true };
    }
  }

  // --- The page and its requests ---

  /** The things that can be switched. */
  const free = () => (about()?.groups ?? []).flatMap((group) => group.things).filter((thing) => !thing.needed);

  /** Requests that change something: what they send, and what they do with it. */
  const actions = {
    "/open": ({ file: name }) => open(known(name)),
    "/favourite": ({ file: name, on }) => wallpapers.favourite(known(name), on === true),
    "/remove": ({ file: name, on }) => wallpapers.remove(known(name), on === true),
    // The shelf of the gallery that somebody looks at. They needn't wait for its pictures.
    "/gallery": ({ shelf }) => void pictures.show(["wallpapers", "assets"].includes(shelf) ? shelf : "").catch((error) => console.log(error)),
    "/things": ({ names, shown: on }) => {
      if (!Array.isArray(names) || !file) throw new Error("Nothing to switch.");
      const there = free().filter((thing) => names.includes(thing.name) && thing.shown !== (on === true));
      if (!there.length) return;
      const hidden = new Set(wallpapers.one(file).hidden);
      for (const { name } of there) on === true ? hidden.delete(name) : hidden.add(name);
      wallpapers.hide(file, [...hidden]);
      const what = there.length === 1 ? there[0].name : `${there.length} kinds of things`;
      present(`${on === true ? "Putting in" : "Taking out"} ${what}`);
    },
    // Another number of one kind of thing, which is kept in the scene. With 0 it
    // is only switched off, so that its number is still known.
    "/number": ({ name, number }) => {
      look();
      const thing = free().find((one) => one.name === name);
      if (!thing || !Number.isInteger(number) || number < 0 || number > thing.most) throw new Error("There can't be that many.");
      const before = thing.shown ? thing.count : 0;
      if (number === before) return;
      const hidden = wallpapers.one(file).hidden.filter((other) => other !== name);
      if (number && number !== thing.count) files.write(`scenes/${file}`, recounted(text, shared(scene, name, number)));
      wallpapers.sync();
      wallpapers.hide(file, number ? hidden : [...hidden, name]);
      present(`${number > before ? "Putting in" : "Taking out"} ${name}`);
    },
    "/undo": () => {
      const before = file && wallpapers.history.pop(file);
      if (before) files.write(`scenes/${file}`, before);
    },
    "/tools": (wanted) => {
      if (typeof wanted.editing === "boolean") editing = wanted.editing;
      for (const name of Object.keys(tools)) if (typeof wanted[name] === "boolean") tools = { ...tools, [name]: wanted[name] };
      if (!editing) command("follow"); // Only the marks go, an animal is still followed.
    },
    "/graphics": (wanted) => graphics.choose(wanted),
    "/desktop": async ({ on, ...wanted }) => {
      if (on === true) await desktop.put(known(file), withoutHidden());
      else if (on === false) await desktop.takeAway();
      else await desktop.choose(wanted);
    },
    "/check": () => command("check json"),
    "/replay": () => command("build again"),
    "/input": ({ lines }) => {
      if (!Array.isArray(lines)) throw new Error("Nothing to do.");
      if (lines.includes("enter")) state = { ...state, nowhere: false }; // It may go well this time.
      for (const line of lines.slice(0, 8)) if (INPUT.test(line)) command(line);
    },
    "/file/remove": async ({ path: name }) => {
      // The same rules as for an assistant: what is used stays.
      await work.run("remove_file", { path: name }, "");
    },
    "/file/restore": ({ path: name }) => files.restore(name),
  };

  /** What the page asks for. */
  const lists = {
    "/wallpapers": () => {
      wallpapers.sync();
      return wallpapers.all();
    },
    "/assets": () => assets.all(readScenes()),
    "/skills": () => listSkills(root).map((skill) => ({ ...skill, text: readSkill(files.read(`skills/${skill.name}/SKILL.md`).text).text })),
    "/credits": credits,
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
    const answer = (code, type, data, keep = "no-store") => response.writeHead(code, { "Content-Type": type, "Cache-Control": keep }).end(data);
    const json = (data) => answer(200, "application/json", JSON.stringify(data));
    const url = new URL(request.url, "http://localhost");
    const post = request.method === "POST";
    try {
      if (url.pathname === "/tool" || url.pathname === "/connected") {
        // Only for the bridge, which reads the key from this person's own folder.
        if (request.headers.authorization !== `Bearer ${token}`) return response.writeHead(401).end();
        const who = called(decodeURIComponent(request.headers["x-assistant"] ?? ""));
        if (url.pathname === "/tool") return json(await use(who, JSON.parse((await body(request, LARGEST_WORK)).toString())));
        response.writeHead(200, { "Content-Type": "text/plain", "Cache-Control": "no-store" }).flushHeaders();
        assistants.set(response, who);
        response.on("close", () => {
          assistants.delete(response);
          tell();
        });
        tell();
      } else if (post && Object.hasOwn(actions, url.pathname)) {
        await actions[url.pathname](JSON.parse((await body(request, 40_000)).toString() || "{}"));
        response.writeHead(204).end();
        if (url.pathname !== "/input") tell();
      } else if (url.pathname === "/picture") {
        const picture = wallpapers.picture(known(url.searchParams.get("file")));
        if (picture) answer(200, "image/jpeg", picture, KEPT);
        else response.writeHead(404).end();
      } else if (post) {
        response.writeHead(404).end();
      } else if (url.pathname === "/asset-picture") {
        const picture = assets.picture(url.searchParams.get("file"));
        if (picture) answer(200, picture[0] === 0x89 ? "image/png" : "image/jpeg", picture);
        else response.writeHead(404).end();
      } else if (Object.hasOwn(PAGE, url.pathname)) {
        const [name, type] = PAGE[url.pathname];
        answer(200, type, readFileSync(path.join(import.meta.dirname, "page", name)));
      } else if (Object.hasOwn(lists, url.pathname)) {
        json(lists[url.pathname]());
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

  const place = addressFile(root);
  function close() {
    if (closed) return;
    closed = true;
    watcher.close();
    clearTimeout(waiting);
    clearTimeout(making);
    pictures.close();
    studio.close();
    desktop.close();
    engine.close();
    rmSync(shown, { force: true });
    // Another copy may have been opened since.
    if (existsSync(place) && readFileSync(place, "utf8").includes(token)) rmSync(place);
    db.close();
  }

  return new Promise((resolve, reject) => {
    server.on("error", reject);
    server.listen(port, "127.0.0.1", () => {
      const url = `http://localhost:${server.address().port}`;
      rmSync(place, { force: true });
      writeFileSync(place, JSON.stringify({ url, token, pid: process.pid }), { mode: 0o600 });
      assets.prepare().catch((error) => console.log(`Not all assets can be read: ${error.message}`));
      resolve({
        start(...program) {
          state = { ...state, renewing: "", detail: "" };
          start(...program);
          tell();
        },
        report: renewing,
        close,
        url,
      });
    });
  });
}
