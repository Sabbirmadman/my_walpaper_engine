// Lets a tank live for many minutes without drawing it, and says whether any
// kind of animal dies out. Several times at once, each with another start.
//
//   node tools/lives.mjs                        the forest and the valley
//   node tools/lives.mjs dinosaur-valley        only this one
//   node tools/lives.mjs forest-pool --minutes 80 --speed 20 --runs 4
//   node tools/lives.mjs forest-pool --count frogs=6 --count shrimps=1
//   node tools/lives.mjs few single             the forest with few, or one, of a kind
//   node tools/lives.mjs --engine FILE          another version of the engine
//
// Minutes are those of life: 120 take a few minutes at 5 times the speed.
// It fails (exit 1) if a kind has no living animal for more than a tenth of the
// time, or in the end and no egg either, if an egg never hatches, if nobody is
// born, or if nobody is eaten though someone hunts. "came" is how many had to
// come from outside.
// The rows are living animals over time, the young with the grown ones, without
// eggs. "far" is how often there are fewer than half or more than one and a half
// times as many as at the start; that alone is no failure.

import { spawn } from "node:child_process";
import { existsSync, readFileSync, unlinkSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), "..", "engine");
const words = process.argv.slice(2);
/// Tanks with other numbers than in their files, as people choose them on the page.
const CASES = {
  few: { scene: "forest-pool", counts: { frogs: 6, tetras: 4, shrimps: 1, butterflies: 2 } },
  // One of every kind.
  single: { scene: "forest-pool", all: 1 },
};
const option = (name, otherwise) => {
  const at = words.indexOf(name);
  return at < 0 ? otherwise : words.splice(at, 2)[1];
};
const counts = {};
for (let one; (one = option("--count")); ) counts[one.split("=")[0]] = Number(one.split("=")[1]);
const minutes = Number(option("--minutes", 120));
const speed = Number(option("--speed", 5));
const runs = Number(option("--runs", 3));
const program = `terrarium-engine${process.platform === "win32" ? ".exe" : ""}`;
const engine = path.resolve(option("--engine", path.join(root, "target", "release", program)));
const scenes = words.length ? words : ["forest-pool", "dinosaur-valley", "few", "single"];
if (!existsSync(engine)) {
  console.error(`Build the engine first (cargo build --release): there is no ${engine}`);
  process.exit(2);
}

const made = new Set();
const tidy = () => made.forEach((file) => existsSync(file) && unlinkSync(file));
process.on("exit", tidy);
for (const signal of ["SIGINT", "SIGTERM"]) process.on(signal, () => process.exit(2));

/// Another number of a kind, with as many places for each as before.
function choose(scene, kind, count) {
  const one = scene.objects.find((other) => other.name === kind && other.roam && other.scatter);
  if (!one) throw new Error(`There is no "${kind}" to change the number of`);
  const life = one.roam.life;
  if (life?.most) life.most = Math.max(count + 1, Math.round((life.most / one.scatter.count) * count));
  one.scatter.count = count;
}

/// One run: what the engine said on the way.
function live(name, run) {
  const { scene: from = name, counts: chosen, all } = CASES[name] ?? {};
  const scene = JSON.parse(readFileSync(path.join(root, "scenes", `${from}.json`), "utf8"));
  if (all) for (const { name: kind, roam, scatter } of scene.objects) if (roam?.life && scatter) choose(scene, kind, all);
  for (const [kind, count] of Object.entries({ ...chosen, ...counts })) choose(scene, kind, count);
  // Another number gives everyone another start.
  for (const { roam, scatter } of scene.objects) if (roam && scatter) scatter.seed = (scatter.seed ?? 0) + run * 131;
  const file = path.join(root, "scenes", `.lives-${name}-${process.pid}-${run}.json`);
  made.add(file);
  writeFileSync(file, JSON.stringify(scene));
  const days = (minutes * 60) / (scene.day ?? 3600);
  return new Promise((done) => {
    const env = { ...process.env, TERRARIUM_LIFE: String(speed) };
    const child = spawn(engine, ["--live", String(days), file], { cwd: root, env, stdio: ["ignore", "ignore", "pipe"] });
    let text = "";
    child.stderr.on("data", (data) => (text += data));
    child.on("close", (code) => {
      const said = text.split("\n").filter((line) => line.startsWith("@life ")).map((line) => JSON.parse(line.slice(6)));
      done({ scene, said, code, text });
    });
  });
}

/// The kind that the young of another object become.
const family = (scene, name) => scene.objects.find((one) => one.name === name)?.roam?.life?.becomes ?? name;

function judge({ scene, said, code, text }, run) {
  if (code || said.length < 2) return [`run ${run} broke off: ${text.trim().slice(-300)}`];
  const last = said.at(-1);
  const counts = new Map();
  said.forEach((one, i) => {
    for (const [name, { young, grown, old }] of Object.entries(one.animals)) {
      const kind = family(scene, name);
      if (!counts.has(kind)) counts.set(kind, said.map(() => 0));
      counts.get(kind)[i] += young + grown + old;
    }
  });
  const { laid, born, came, died, starved, eaten } = last;
  console.log(`\nrun ${run}: ${(last.seconds / 60).toFixed(0)} minutes; laid ${laid}, born ${born}, came ${came}, died ${died} (starved ${starved}), eaten ${eaten}, bodies ${Math.round(said.reduce((sum, one) => sum + one.bodies.length, 0) / said.length)}`);
  const wrong = [];
  for (const [kind, all] of counts) {
    // It takes two, also where a tank starts with one.
    const start = Math.max(all[0], 2);
    const far = all.filter((many) => many < start * 0.5 || many > start * 1.5).length;
    const row = all.filter((_, i) => i % 2 === 0).map((many) => String(many).padStart(2)).join(" ");
    console.log(`  ${kind.padEnd(18)} ${row}   ${Math.min(...all)} to ${Math.max(...all)}, far ${Math.round((far / all.length) * 100)} %`);
    const gone = all.filter((many) => !many).length;
    const waits = Object.entries(last.animals).some(([name, { egg }]) => egg && family(scene, name) === kind);
    if (gone > all.length / 10 || (!all.at(-1) && !waits)) wrong.push(`run ${run}: ${kind} died out, or was gone ${gone} of ${all.length} times`);
  }
  const late = (last.eggs ?? []).filter((egg) => egg.seconds < -120);
  for (const egg of late) wrong.push(`run ${run}: an egg of ${egg.name} at ${egg.at} never hatches`);
  if (!born) wrong.push(`run ${run}: nobody was born`);
  // Where there are only one or two of everything, nobody is hunted.
  const many = [...counts.values()].some((all) => all[0] > 2);
  if (!eaten && many && scene.objects.some(({ roam }) => roam?.chase || roam?.hunt)) wrong.push(`run ${run}: nobody was eaten`);
  return wrong;
}

const wrong = [];
for (const name of scenes) {
  console.log(`\n${name}, ${runs} runs of ${minutes} minutes at ${speed} times the speed`);
  const all = await Promise.all(Array.from({ length: runs }, (_, run) => live(name, run)));
  tidy();
  all.forEach((one, run) => wrong.push(...judge(one, run).map((what) => `${name}, ${what}`)));
}
console.log(wrong.length ? `\nWrong:\n  ${wrong.join("\n  ")}` : "\nEvery kind lives on.");
process.exitCode = wrong.length ? 1 : 0;
