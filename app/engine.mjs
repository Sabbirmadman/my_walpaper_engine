// Runs the program that draws, and passes on its pictures and notes. When it is
// started again, the newer one takes over with its first picture, so the last
// good one stays on screen until then.

import { spawn } from "node:child_process";
import { createInterface } from "node:readline";

/**
 * `options()` gives the program's options each time it starts, and `first()` the
 * commands that it gets before anything else. It calls
 * `report(status, detail)`, `note(kind, text)` with what it says of the scene,
 * `graphics(list)` with what can be chosen about the picture, `usage(numbers)`,
 * `build(step)` while things get their place, `check(result)` with what clips or
 * floats, `inside(where)` when someone walks into the tank or out of it,
 * `life(kind, what)` with how the tank and the chosen animal are doing, and
 * `picture(jpeg, frame)`, where the frame has the length in front.
 */
export function createEngine({ root, options, first = () => "", report, note, graphics, usage, build, check, inside = () => {}, life = () => {}, picture }) {
  let shown = null;
  let binary = "";
  let started = 0;
  let watched = true;
  const programs = new Map(); // With the order they were started in.

  function start(file, done = () => {}) {
    const number = ++started;
    const next = spawn(file, options(), { cwd: root, stdio: ["pipe", "pipe", "pipe"], windowsHide: true });
    programs.set(next, number);
    let pending = Buffer.alloc(0);
    let errors = "";
    let drawing = false;
    let frames = 0;
    let since = Date.now();
    next.stdin.on("error", () => {});
    if (first()) next.stdin.write(`${first()}\n`);
    next.on("error", (error) => (errors += error.message));
    createInterface({ input: next.stderr }).on("line", (line) => {
      // Lines with an @ are for us. Everything else is the engine's own log.
      const [, kind, text] = line.match(/^@(scene|problem|usage|build|check|graphics|inside|life|animal) (.*)/) ?? [];
      if (kind === "graphics") {
        // The newest one counts, also before its first picture.
        if (number === started) graphics(JSON.parse(text));
      } else if (kind === "usage") {
        if (shown !== next) return;
        usage({ ...JSON.parse(text), fps: Math.round((frames * 1000) / (Date.now() - since)) });
        frames = 0;
        since = Date.now();
      } else if (kind === "build" || kind === "check") {
        if (shown !== next) return;
        try {
          (kind === "build" ? build : check)(JSON.parse(text));
        } catch {
          // Meant for a person.
        }
      } else if (kind === "inside") {
        if (shown === next) inside(text);
      } else if (kind === "life" || kind === "animal") {
        if (shown !== next) return;
        try {
          life(kind, JSON.parse(text));
        } catch {
          // An older engine says it for a person.
        }
      } else if (!kind) {
        errors = `${errors}${line}\n`.slice(-4000);
        if (/ERROR/.test(line) && !/vulkan::instance/.test(line)) console.log(line);
      } else if (shown === next || !drawing) {
        if (kind === "problem") console.log(line);
        note(kind, text);
      }
    });
    next.stdout.on("data", (data) => {
      pending = Buffer.concat([pending, data]);
      while (pending.length >= 4 && pending.length >= 4 + pending.readUInt32LE(0)) {
        const end = 4 + pending.readUInt32LE(0);
        const frame = pending.subarray(0, end);
        pending = pending.subarray(end);
        if (!drawing) {
          drawing = true;
          // An older build that was slow to start is no longer wanted.
          if (number < started && shown) {
            next.stdin.end();
            return;
          }
          shown = next;
          binary = file;
          // A newer one may still be opening, and takes over when it is ready.
          for (const [other, its] of programs) if (its < number) other.stdin.end();
          report("running");
        }
        if (shown !== next) return;
        frames++;
        picture(frame.subarray(4), frame);
        flow();
      }
    });
    next.on("close", (code) => {
      programs.delete(next);
      done();
      if (shown === next) shown = null;
      // One that stops before its first picture leaves the last good one running.
      if (!shown && programs.size === 0) report("failed", errors || `The engine stopped (${code}).`);
      else if (!drawing && number === started) report("failed", errors.slice(-1500));
    });
  }

  // With nobody watching, stop reading. The engine then waits for us and uses
  // no processor or graphics time.
  function flow() {
    if (watched) shown?.stdout.resume();
    else shown?.stdout.pause();
  }

  return {
    start,
    command: (line) => shown?.stdin.write(`${line}\n`),
    binary: () => binary,
    watch(on) {
      watched = on;
      flow();
    },
    close() {
      for (const program of programs.keys()) program.stdin.end();
    },
  };
}
