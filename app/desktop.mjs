// The wallpaper on the desktop. It is the same engine, but as a program of its
// own that goes on when the page and this app are closed. It gets its orders
// from a file and ends when that is gone (see wallpaper.rs), so whoever opens the
// app later can still change or stop it.

import { execFile, spawn } from "node:child_process";
import { copyFileSync, readdirSync, readFileSync, renameSync, rmSync, statSync, utimesSync, writeFileSync } from "node:fs";
import path from "node:path";

/** So often it looks whether the wallpaper is still there, while there is one. */
const LOOKS = 1500;
/** It may take so long until it has said that it is there, or until it is gone. */
const PATIENCE = 15_000;

/** Where Windows keeps what it starts when this person signs in. */
const STARTS = ["HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run", "/v", "TerrariumWallpaper"];
const registry = (...what) => new Promise((done) => {
  execFile("reg", what, { windowsHide: true }, (error, answer) => done(error ? null : answer));
});

const pause = (time) => new Promise((done) => setTimeout(done, time));

function runs(id) {
  try {
    process.kill(id, 0); // Only asks whether it is there.
    return true;
  } catch (error) {
    return error.code === "EPERM";
  }
}

/** Puts the text there in one go, so that nobody reads half of it. */
function replace(file, text) {
  writeFileSync(`${file}.new`, text);
  renameSync(`${file}.new`, file);
}

/**
 * `folder` is for its files, `settings` keeps texts by their name, `engine()`
 * gives the program, and `drawn()` how pictures are to be drawn, as lines for the
 * engine. It calls `changed()` whenever `about()` would say something else.
 */
export function createDesktop({ root, folder, settings, engine, drawn, changed }) {
  const orders = path.join(folder, "wallpaper.txt");
  const state = path.join(folder, "wallpaper.state");
  const possible = process.platform === "win32";
  let { file = null, screen = "", battery = false } = JSON.parse(settings.setting("desktop") ?? "{}");
  let screens = [];
  let starts = false; // Whether Windows starts it.
  let now = null; // What the wallpaper says of itself.
  let busy = "";
  let looking;
  let closed = false;

  const keep = () => settings.set("desktop", JSON.stringify({ file, screen, battery }));
  const copyOf = (name) => path.join(folder, `wallpaper-${name}`);

  function read() {
    try {
      const said = JSON.parse(readFileSync(state, "utf8"));
      return runs(said.process) ? said : null;
    } catch {
      return null;
    }
  }

  function look() {
    if (closed) return;
    const before = JSON.stringify(now);
    now = read();
    // It has ended by itself, or with the computer. If Windows starts it, that may
    // still be to come.
    if (!now && !busy) {
      clearInterval(looking);
      looking = undefined;
      if (!starts) rmSync(orders, { force: true });
    } else looking ??= setInterval(look, LOOKS);
    if (JSON.stringify(now) !== before) changed();
  }

  function order() {
    const lines = [`home ${root}`, `open ${copyOf(file)}`, `screen ${screen}`, drawn(), `battery ${battery ? "rest" : "go on"}`];
    replace(orders, `${lines.join("\n")}\n`);
  }

  function clear(prefix, except) {
    for (const name of readdirSync(folder)) {
      if (!name.startsWith(prefix) || name === except) continue;
      try {
        rmSync(path.join(folder, name), { force: true });
      } catch {
        // Still running. The next time, then.
      }
    }
  }

  /**
   * A copy of the program, as the engine may be built again. Two names take
   * turns: the driver keeps its prepared shaders by the name of a program, and
   * prepares them all again for one it doesn't know.
   */
  function program() {
    const from = engine();
    if (!from) throw new Error("The engine is still starting. Try again in a moment.");
    const { mtimeMs, size } = statSync(from);
    const names = [1, 2].map((number) => `desktop-${number}${path.extname(from)}`);
    const same = names.find((name) => {
      const about = statSync(path.join(folder, name), { throwIfNoEntry: false });
      return about?.size === size && Math.abs(about.mtimeMs - mtimeMs) < 1;
    });
    const name = same ?? names.find((one) => one !== read()?.program);
    clear("desktop-", name);
    if (!same) {
      const copy = path.join(folder, name);
      copyFileSync(from, copy);
      utimesSync(copy, new Date(), new Date(mtimeMs));
    }
    return path.join(folder, name);
  }

  /** The console that the engine has as a program would be seen without this. */
  const starting = (name) => `conhost.exe --headless "${path.join(folder, name)}" --wallpaper "${orders}"`;
  async function startWithWindows(on) {
    const answer = on
      ? await registry("add", ...STARTS, "/t", "REG_SZ", "/d", starting(path.basename(program())), "/f")
      : await registry("delete", ...STARTS, "/f");
    starts = (await registry("query", ...STARTS)) !== null;
    changed();
    if (answer === null || starts !== on) throw new Error("Windows did not allow that change.");
  }

  /** Asks the engine which screens there are. */
  function askScreens() {
    const from = possible && !screens.length && engine();
    if (!from) return;
    execFile(from, ["--screens"], { cwd: root, windowsHide: true }, (error, answer) => {
      if (error || closed) return;
      screens = JSON.parse(answer);
      changed();
    });
  }

  async function until(done, problem) {
    for (const end = Date.now() + PATIENCE; !done(); await pause(100)) if (Date.now() > end) throw new Error(problem);
  }

  async function doing(what, work) {
    if (busy) throw new Error("One moment, the wallpaper is still changing.");
    busy = what;
    changed();
    try {
      await work();
    } finally {
      busy = "";
      look();
      changed();
    }
  }

  async function stop() {
    rmSync(orders, { force: true });
    await until(() => !read(), "The wallpaper doesn't stop. Its program is called desktop- in the Task Manager.");
    clear("wallpaper");
  }

  return {
    askScreens,
    about: () => ({ possible, file: now || busy === "putting" ? file : null, rests: now?.rests ?? null, busy, screens, screen, battery, starts }),
    /** Whether changes of this scene have to be shown there too. */
    shows: (name) => Boolean(now) && name === file,

    /** Puts this tank on the desktop, or in the place of the one that is there. */
    put: (name, text) => doing("putting", async () => {
      if (!possible) throw new Error("The wallpaper only works on Windows so far.");
      const next = program();
      file = name;
      replace(copyOf(name), text);
      clear("wallpaper-", `wallpaper-${name}`);
      if (now && now.program !== path.basename(next)) await stop().then(() => replace(copyOf(name), text));
      order();
      keep();
      if (read()) return;
      const wallpaper = spawn(next, ["--wallpaper", orders], { cwd: root, detached: true, stdio: "ignore", windowsHide: true });
      let failed = false;
      wallpaper.on("error", () => (failed = true)).on("exit", () => (failed = true)).unref();
      await until(() => failed || read(), "The wallpaper doesn't start.");
      // The program may have another name now.
      if (starts) await startWithWindows(true);
      if (failed) throw new Error("The wallpaper could not start.");
    }),
    update: (name, text) => replace(copyOf(name), text),
    /** After a change of how pictures are drawn. */
    redraw: () => now && order(),
    takeAway: () => doing("stopping", stop),
    async choose(wanted) {
      if (wanted.screen !== undefined) {
        if (!screens.some((one) => one.name === wanted.screen)) throw new Error("That screen is not connected.");
        screen = wanted.screen;
      }
      if (wanted.battery !== undefined) battery = wanted.battery === true;
      keep();
      if (now) order();
      if (wanted.starts !== undefined && possible) await startWithWindows(wanted.starts === true);
    },
    /** Looks what is there already when the app opens. */
    async begin() {
      if (!possible) return;
      starts = (await registry("query", ...STARTS)) !== null;
      look();
      changed();
    },
    /** The wallpaper itself goes on. */
    close() {
      closed = true;
      clearInterval(looking);
    },
  };
}
