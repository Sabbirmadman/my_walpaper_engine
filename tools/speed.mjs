// Measures how much of the computer each scene takes, and says whether that is
// more than engine/speed-limits.json allows.
//
//   node tools/speed.mjs                    every scene that has a limit
//   node tools/speed.mjs desert-jar         only this one
//   node tools/speed.mjs --size 2560x1440   at another size, without limits
//   node tools/speed.mjs --parts            also what each part of drawing takes
//   node tools/speed.mjs --engine FILE      another version of the engine
//   node tools/speed.mjs --fast             only as fast as it can
//
// TERRARIUM_GRAPHICS="corners off contact off glow off size full" leaves effects
// out, which says what they cost.
//
// Each scene runs twice: as fast as it can, which says how much one picture
// costs, and as the live view shows it, which says what it uses while you only
// look at it. Close other tanks first, because they share the graphics card.
// The times allowed are for the card named in speed-limits.json.

import { spawn, execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), "..", "engine");
const windows = process.platform === "win32";
const limits = JSON.parse(readFileSync(path.join(root, "speed-limits.json"), "utf8"));

const words = process.argv.slice(2);
const option = (name) => {
  const at = words.indexOf(name);
  return at < 0 ? undefined : words.splice(at, 2)[1];
};
const flag = (name) => {
  const at = words.indexOf(name);
  return at >= 0 && words.splice(at, 1).length > 0;
};
const size = option("--size");
const seconds = Number(option("--seconds") ?? 24);
const engine = path.resolve(option("--engine") ?? path.join(root, "target", "debug", `terrarium-engine${windows ? ".exe" : ""}`));
const parts = flag("--parts");
const fastOnly = flag("--fast");
const scenes = words.length ? words : Object.keys(limits.scenes);
if (!existsSync(engine)) {
  console.error(`Build the engine first: there is no ${engine}`);
  process.exit(2);
}

/** Processor time that a program has used so far, in seconds. */
function processorTime(id) {
  if (windows) return undefined; // The engine says it itself.
  const time = execFileSync("ps", ["-o", "time=", "-p", String(id)], { encoding: "utf8" }).trim();
  return time.split(/[-:]/).reduce((sum, part) => sum * 60 + Number(part), 0);
}

const middle = (list) => [...list].sort((a, b) => a - b)[Math.floor(list.length / 2)];

/** Runs one scene and gathers what the engine says about itself. */
function run(scene, how) {
  return new Promise((resolve, reject) => {
    const program = spawn(engine, [...how, `scenes/${scene}.json`], {
      cwd: root,
      stdio: ["pipe", "pipe", "pipe"],
      env: { ...process.env, TERRARIUM_TIMES: "1" },
    });
    const found = { rate: [], card: [], cpu: [], gpu: [], memory: 0, video: 0, triangles: 0, errors: [], parts: {} };
    let rest = "";
    let told = 0;
    let pictures = 0;
    let warm; // When the first pictures were through, and what had been used by then.
    const startCounting = () => {
      if (!warm) warm = { at: performance.now(), used: processorTime(program.pid), pictures };
    };
    let pending = 0;
    let head = Buffer.alloc(0);
    program.stdout.on("data", (data) => {
      // Only counts the pictures: a length, and then so many bytes.
      while (data.length) {
        if (pending > 0) {
          const taken = Math.min(pending, data.length);
          pending -= taken;
          data = data.subarray(taken);
          if (pending === 0) pictures++;
          continue;
        }
        const taken = 4 - head.length;
        head = Buffer.concat([head, data.subarray(0, taken)]);
        data = data.subarray(taken);
        if (head.length === 4) {
          pending = head.readUInt32LE(0);
          head = Buffer.alloc(0);
        }
      }
    });
    program.stderr.on("data", (data) => {
      const lines = (rest + data).split(/\r?\n/);
      rest = lines.pop();
      for (const line of lines) {
        const [, kind, text] = line.match(/^@(measured|usage|problem) (.*)/) ?? [];
        // The first ones are from while it was still opening.
        if (kind === "measured") {
          if (++told < 2) continue;
          startCounting();
          const { rate, card } = JSON.parse(text);
          // Metal does not say how long the card took. Then there is only the rate.
          if (Object.keys(card).length && !(card.main_opaque_pass_3d > 0.1)) continue;
          found.rate.push(rate);
          found.card.push(Object.values(card).reduce((sum, one) => sum + one, 0));
          found.parts = card;
        } else if (kind === "usage" && told >= 2) {
          const { cpu, gpu, memory, video } = JSON.parse(text);
          found.cpu.push(cpu);
          found.gpu.push(gpu);
          Object.assign(found, { memory, video });
        } else if (kind === "problem" || (/ERROR|panicked/.test(line) && !/vulkan::instance/.test(line))) {
          found.errors.push(line);
        }
        const [, triangles] = line.match(/^@time (\d+) triangles in view/) ?? [];
        if (triangles) found.triangles = Number(triangles);
      }
    });
    const timer = setTimeout(() => {
      if (warm) {
        const passed = (performance.now() - warm.at) / 1000;
        found.shown = (pictures - warm.pictures) / passed;
        const used = processorTime(program.pid);
        if (used !== undefined) found.cores = (used - warm.used) / passed;
      }
      program.stdin.end();
      program.kill();
    }, seconds * 1000);
    program.on("error", reject);
    program.on("close", () => {
      clearTimeout(timer);
      if (!found.card.length) return reject(new Error(`${scene} did not get going: ${found.errors.join("; ") || "too little time"}`));
      resolve(found);
    });
  });
}

/** How many other tanks are open now. */
function others() {
  try {
    const list = windows ? execFileSync("tasklist", { encoding: "utf8" }) : execFileSync("ps", ["-axo", "comm"], { encoding: "utf8" });
    return list.split("\n").filter((line) => line.includes("terrarium-engine")).length;
  } catch {
    return 0;
  }
}

const open = others();
if (open) console.log(`Another tank is open (${open}). It shares the graphics card, so the times below are too high.`);

let failed = false;
for (const scene of scenes) {
  const at = size ?? limits.size;
  const fast = await run(scene, ["--measure", at]);
  const calm = fastOnly ? undefined : await run(scene, ["--preview"]);
  // The first ones may be from before everything was there.
  const cost = Math.min(...fast.card.slice(-2)) || undefined;
  // What it keeps the card busy with each second while you look at it. Unlike
  // percentages, this can't be blurred by the card slowing its clock down.
  const now = {
    picture: cost,
    second: calm && cost && (cost * calm.shown) / 10,
    triangles: fast.triangles / 1e6,
    memory: calm?.memory || undefined,
  };
  console.log(`\n${scene} at ${at}`);
  console.log(`  flat out   ${middle(fast.rate).toFixed(0)} pictures a second, ${cost ? `${cost.toFixed(2)} ms of the card for each, ` : ""}${now.triangles.toFixed(2)} million triangles`);
  if (calm) {
    const processor = calm.cpu.length ? `${middle(calm.cpu).toFixed(1)} % of the processor` : `${(calm.cores * 100).toFixed(0)} % of one core`;
    const card = calm.gpu.length ? `, ${middle(calm.gpu).toFixed(0)} % of the card at the speed it chose` : "";
    const full = cost ? `, ${now.second.toFixed(1)} % of the card's full strength` : "";
    console.log(`  looking    ${calm.shown.toFixed(1)} pictures a second${full}${card}, ${processor}${calm.memory ? `, ${calm.memory} MB` : ""}`);
  }
  if (parts) {
    for (const [name, value] of Object.entries(fast.parts).sort((a, b) => b[1] - a[1])) {
      if (value >= 0.02) console.log(`    ${value.toFixed(2).padStart(6)} ms  ${name}`);
    }
  }
  for (const error of new Set([...fast.errors, ...(calm?.errors ?? [])])) {
    console.log(`  ERROR ${error}`);
    failed = true;
  }
  const allowed = limits.scenes[scene];
  if (size || !allowed) continue;
  const names = {
    picture: "ms of the card for a picture",
    second: "% of the card while you look",
    triangles: "million triangles",
    memory: "MB of memory",
  };
  for (const [name, most] of Object.entries(allowed)) {
    if (now[name] === undefined || now[name] <= most) continue;
    console.log(`  TOO MUCH: ${now[name].toFixed(2)} ${names[name]}, ${most} is allowed`);
    failed = true;
  }
}
process.exit(failed ? 1 : 0);
