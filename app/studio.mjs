// Asks the engine about a scene without touching the one on screen: whether the
// file is right, what clips or floats in it, and how it looks.

import { execFile, spawn } from "node:child_process";
import { mkdirSync } from "node:fs";
import { rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

/** The picture sharpens, and models finish loading, over the first second or two. */
const SETTLED = 60;
const LONGEST = 40_000;
/** Where nothing moves, the engine soon sends only one picture a second. */
const AT_REST = 700;
/** For letting a tank live, and about how many seconds go by in it meanwhile. */
const LIVED = 60_000;
const SECONDS = 700;

/** `engine()` is the program. Only one thing is asked at a time, to stay light. */
export function createStudio({ root, engine }) {
  const folder = path.join(root, "target", "live");
  mkdirSync(folder, { recursive: true });
  let queue = Promise.resolve();
  let number = 0;
  let closed = false;
  const running = new Set();

  /** Gives `work` a file with this scene in it, once all before it are done. */
  function withScene(scene, work) {
    const file = path.join(folder, `studio-${process.pid}-${++number}.json`);
    const result = queue.then(async () => {
      // Right after the app was opened, which an assistant's first call may do.
      for (const until = Date.now() + LONGEST; !engine() && !closed && Date.now() < until; ) await sleep(250);
      if (closed) throw new Error("The app is closing.");
      if (!engine()) throw new Error("The engine is not running yet. Its window says why, or try again in a minute.");
      // Nobody waits for the disk here, which takes seconds when it is busy.
      await writeFile(file, typeof scene === "string" ? scene : JSON.stringify(scene));
      try {
        return await work(file);
      } finally {
        rm(file, { force: true }).catch(() => {});
      }
    });
    queue = result.catch(() => {});
    return result;
  }

  function run(options, { env = {}, timeout = LONGEST } = {}) {
    return new Promise((resolve) => {
      const child = execFile(engine(), options, { cwd: root, windowsHide: true, timeout, maxBuffer: 16_000_000, env: { ...process.env, ...env } }, (error, out, errors) => {
        running.delete(child);
        resolve({ error, out, errors });
      });
      running.add(child);
    });
  }

  /** What is wrong with the file, or nothing. */
  const check = (scene) =>
    withScene(scene, async (file) => {
      const { error, errors } = await run(["--check", file]);
      return error ? errors.trim().replaceAll(file, "the scene") || error.message : "";
    });

  /** What clips, floats, hangs or sticks out: `{ count, things, problems }`. */
  const inspect = (scene) =>
    withScene(scene, async (file) => {
      const { error, out, errors } = await run(["--inspect", file]);
      const line = out.split("\n").findLast((text) => text.startsWith("{"));
      if (!line) throw new Error(errors.match(/@problem (.*)/)?.[1] ?? error?.message ?? "The engine said nothing.");
      return JSON.parse(line);
    });

  /** How everyone is after some days, as the engine's `@life` says, and how fast life went. */
  const live = (scene, days) =>
    withScene(scene, async (file) => {
      const speed = Math.min(60, Math.max(1, Math.ceil((days * (scene.day ?? 3600)) / SECONDS)));
      const { errors } = await run(["--live", String(days), file], { env: { TERRARIUM_LIFE: String(speed) }, timeout: LIVED });
      const last = errors.split("\n").findLast((line) => line.startsWith("@life "));
      if (!last) throw new Error(errors.match(/@problem (.*)/)?.[1] ?? "The engine said nothing.");
      return { speed, ...JSON.parse(last.slice(6)) };
    });

  /** A JPEG of the scene from its own camera, after so many pictures. */
  const photograph = (scene, settled = SETTLED) =>
    withScene(scene, (file) => new Promise((resolve, reject) => {
      const child = spawn(engine(), ["--preview", file], { cwd: root, windowsHide: true });
      running.add(child);
      let bytes = Buffer.alloc(0);
      let frames = 0;
      let last = 0;
      let picture = null;
      let problem = "";
      const timer = setTimeout(() => child.kill(), LONGEST);
      child.stderr.setEncoding("utf8").on("data", (data) => (problem ||= data.match(/@problem (.*)/)?.[1] ?? ""));
      child.stdout.on("data", (data) => {
        bytes = Buffer.concat([bytes, data]);
        while (!picture && bytes.length >= 4 && bytes.length >= 4 + bytes.readUInt32LE(0)) {
          const size = 4 + bytes.readUInt32LE(0);
          const rests = frames >= SETTLED / 2 && Date.now() - last > AT_REST;
          last = Date.now();
          if (++frames === settled || rests) {
            picture = Buffer.from(bytes.subarray(4, size));
            child.stdin.end();
          }
          bytes = bytes.subarray(size);
        }
      });
      child.stdin.on("error", () => {});
      child.on("error", () => {});
      child.on("close", () => {
        clearTimeout(timer);
        running.delete(child);
        if (picture) resolve(picture);
        else reject(new Error(problem || "The engine made no picture."));
      });
    }));

  return {
    check,
    inspect,
    live,
    photograph,
    close() {
      closed = true;
      for (const child of running) child.kill();
    },
  };
}
