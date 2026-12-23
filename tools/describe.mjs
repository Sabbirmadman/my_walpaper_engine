// Turns a person's words into a scene file, using the Claude or ChatGPT program
// they are already signed in to. The AI only answers with text: it is given no
// tools, and what it writes is checked by the engine before it is used.

import { execFile, spawn } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import path from "node:path";

const windows = process.platform === "win32";
const LONGEST_ANSWER = 6 * 60_000;

const CHANGES = `Answer with one JSON object that holds only what changes:
{
  "sky": {...}, "camera": {...}      only the fields that change
  "lights": [...]                    the whole list, if any light changes
  "materials": {"name": {...}}       each new or changed material in full, or null to remove it
  "objects": {"name": {...}}         each new or changed object in full, or null to remove it
  "description": "..."               if the old one is no longer true
  "note": "..."                      one short, plain sentence to the person about what you did
}
Leave out everything that stays the same. If something they want can't be made, do what comes closest and say so in the note.`;

const WHOLE = `Answer with the whole scene file as one JSON object, and nothing else. After "objects" you may add
"note": one short, plain sentence to the person, only if something they want can't be made.`;

/** The programs, if they are installed. */
export function findPrograms() {
  const { APPDATA = "", LOCALAPPDATA = "", USERPROFILE = "", HOME = "", PATH = "" } = process.env;
  const first = (files) => files.find((file) => existsSync(file));
  // An app that was opened by a click doesn't know the folders a terminal does.
  const folders = [...PATH.split(path.delimiter), ...(windows ? [] : ["/opt/homebrew/bin", "/usr/local/bin"])];
  const onPath = (name) => folders.map((folder) => path.join(folder, windows ? `${name}.exe` : name));

  const claude = first([
    path.join(APPDATA, "npm/node_modules/@anthropic-ai/claude-code/bin/claude.exe"),
    path.join(USERPROFILE || HOME, ".local/bin", windows ? "claude.exe" : "claude"),
    ...onPath("claude"),
  ]);
  // The desktop app's own copy is the one that knows the newest models.
  const versions = path.join(LOCALAPPDATA, "OpenAI/Codex/bin");
  const inApp = existsSync(versions)
    ? readdirSync(versions)
        .map((folder) => path.join(versions, folder, "codex.exe"))
        .filter((file) => existsSync(file))
        .sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs)
    : [];
  const onMac = ["/Applications/ChatGPT.app", "/Applications/Codex.app"].flatMap((app) =>
    ["codex-cli/bin/codex", "codex"].map((name) => path.join(app, "Contents/Resources", name)),
  );
  const chatgpt = first([...inApp, ...onPath("codex"), ...(process.platform === "darwin" ? onMac : [])]);
  return { claude, chatgpt };
}

/**
 * `engine()` is the program that checks and draws scenes, `show(file)` puts a
 * file on screen, `current()` is the open scene file, `view()` its latest
 * picture, and `tell(work)` reports progress. `made(file, ai, words)` hears of
 * a new scene, `history` keeps earlier versions, and `hidden()` names what the
 * person has switched off.
 */
export function createDescriber({ root, engine, show, current, view, tell, made, history = inMemory(), hidden }) {
  let programs = {};
  // "ready", "found" (not known whether it is signed in), "signed out" or "missing".
  let connections = {};
  const folder = path.join(root, "target", "live");
  const scenes = path.join(root, "scenes");
  let job = null;
  let work = { busy: false, step: "", note: "", error: "" };

  const report = (change) => {
    work = { ...work, ...change };
    tell();
  };
  const state = () => ({
    ...work,
    ...connections,
    undo: history.has(current()),
  });

  /** Looks again which programs are there. Claude's has no quick way to ask if it is signed in. */
  function connect() {
    programs = findPrograms();
    const known = (name) => (programs[name] ? "found" : "missing");
    connections = { claude: known("claude"), chatgpt: known("chatgpt") };
    if (programs.chatgpt) {
      execFile(programs.chatgpt, ["login", "status"], { timeout: 15_000, windowsHide: true }, (error) => {
        connections = { ...connections, chatgpt: error ? "signed out" : "ready" };
        tell();
      });
    }
  }
  connect();

  async function run({ ai, fresh, words }) {
    if (job) throw new Error("It is still working on the last one.");
    if (!programs[ai]) throw new Error(`${ai === "claude" ? "Claude Code" : "Codex"} is not installed.`);
    job = { ai, stopped: false, child: null };
    const who = ai === "claude" ? "Claude" : "ChatGPT";
    report({ busy: true, step: `${who} is thinking`, note: "", error: "" });
    mkdirSync(folder, { recursive: true });
    try {
      const note = fresh ? await create(who, words) : await change(who, words);
      report({ busy: false, step: "", note: note || "Done." });
    } catch (error) {
      if (fresh) show(current());
      report({ busy: false, step: "", error: job.stopped ? "Stopped." : error.message });
    } finally {
      job = null;
    }
  }

  async function create(who, words) {
    const draft = path.join(folder, "draft.json");
    let shown = 0;
    let checking = false;
    // Shows the scene growing while it is still being written.
    const grow = async (text) => {
      const [scene, count] = unfinished(text);
      if (!scene || count <= shown || checking) return;
      checking = true;
      const trial = path.join(folder, "trial.json");
      writeFileSync(trial, JSON.stringify(scene));
      if (!(await check(trial)) && job && !job.stopped) {
        writeFileSync(draft, JSON.stringify(scene));
        if (shown === 0) show(draft);
        shown = count;
        report({ step: `${who} is building: ${scene.objects.at(-1).name ?? "something new"}` });
      }
      checking = false;
    };

    const request = `Make a new terrarium from this description:\n\n${words}\n\n${WHOLE}`;
    const [scene, note] = await untilRight(request, null, null, grow);
    const file = path.join(scenes, `${freeName(scene.name)}.json`);
    writeFileSync(file, pretty(scene));
    made?.(file, job.ai, words);
    show(file);

    // It can't see what it made until now.
    report({ step: `${who} is looking at the result` });
    const { picture, problem } = await photograph(file);
    if (!picture) return note;
    const review = `You made this scene from the description below. The picture shows how it came out.
${problem ? `The engine also reports: ${problem}\n` : ""}
Look hard at it, as someone who wanted this terrarium would. Fix what is clearly wrong, such as things that float, are
buried, stick through the glass, hide the subject or are missing, and light that is too dark, too bright or flat. Also
fix what looks artificial or empty. Keep what is good. If nothing needs fixing, answer {}.

Description: ${words}

The scene file:
${pretty(scene)}

${CHANGES}`;
    try {
      const [better, said] = await untilRight(review, scene, picture);
      writeFileSync(file, pretty(better));
      return note || said;
    } catch (error) {
      if (job.stopped) throw new Error("Stopped.");
      return note; // The first version stands.
    }
  }

  async function change(who, words) {
    const file = current();
    const scene = named(JSON.parse(readFileSync(file, "utf8")));
    const off = hidden?.() ?? [];
    const request = `Change this scene. The picture shows it as the person sees it now; they may have turned the camera.
${off.length ? `They have hidden these for now, so the picture lacks them: ${off.join(", ")}. Keep them in the file.\n` : ""}
What they want: ${words}

The scene file:
${pretty(scene)}

${CHANGES}`;
    report({ step: `${who} is working on the change` });
    const [, note, changes] = await untilRight(request, scene, view());
    // The file may have been edited by hand in the meantime.
    const before = readFileSync(file, "utf8");
    const after = pretty(applied(named(JSON.parse(before)), changes));
    history.push(file, before, words, job.ai);
    writeFileSync(file, after);
    return note;
  }

  /** Asks, checks the answer, and sends mistakes back, up to three times. */
  async function untilRight(request, scene, picture, grow) {
    let question = request;
    let mistake;
    for (let attempt = 0; attempt < 3; attempt++) {
      const text = await ask(question, picture, attempt ? undefined : grow);
      try {
        const answer = readAnswer(text);
        const { note = "", ...rest } = answer;
        const result = scene ? applied(scene, rest) : named(rest);
        const trial = path.join(folder, "trial.json");
        writeFileSync(trial, JSON.stringify(result));
        mistake = await check(trial);
        if (!mistake) return [result, String(note), rest];
      } catch (error) {
        mistake = error.message;
      }
      report({ step: "Fixing a mistake in the scene file" });
      question = `${request}\n\nYour last answer was:\n${text}\n\nIt has a mistake: ${mistake}\nAnswer again, in full and corrected.`;
    }
    throw new Error(`The scene still has a mistake: ${mistake}`);
  }

  function ask(question, picture, grow) {
    if (job.stopped) throw new Error("Stopped.");
    const guide = instructions();
    return job.ai === "claude" ? askClaude(guide, question, picture, grow) : askChatGpt(guide, question, picture);
  }

  function instructions() {
    const models = path.join(root, "assets", "models.json");
    return `You design realistic 3D terrariums by writing scene files for a small engine. You answer with JSON only: no
explanation, no code fence, no comments in it. You have no tools and need none.

${readFileSync(path.join(root, "SCENES.md"), "utf8")}
## Models you can use

${existsSync(models) ? readFileSync(models, "utf8") : "There are none yet."}
No other model files exist. Build everything else from the shapes.

## An example, for the format and level of detail. Don't copy its design.

${readFileSync(path.join(scenes, "forest-pool.json"), "utf8")}`;
  }

  function askClaude(guide, question, picture, grow) {
    const guideFile = path.join(folder, "guide.md");
    writeFileSync(guideFile, guide);
    const content = [{ type: "text", text: question }];
    if (picture) {
      const source = { type: "base64", media_type: "image/jpeg", data: picture.toString("base64") };
      content.unshift({ type: "image", source });
    }
    // prettier-ignore
    const options = [
      "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-partial-messages",
      "--tools", "", "--strict-mcp-config", "--setting-sources", "", "--disable-slash-commands", "--no-session-persistence",
      "--effort", "medium", "--system-prompt-file", guideFile,
    ];
    const env = { ...process.env };
    // Started from inside Claude Code, it would take itself for a part of that session.
    if (env.CLAUDECODE) {
      for (const name of Object.keys(env)) if (/^CLAUDE/.test(name) && name !== "CLAUDE_CONFIG_DIR") delete env[name];
    }
    let growing = "";
    let answer = "";
    return talk(programs.claude, options, env, JSON.stringify({ type: "user", message: { role: "user", content } }) + "\n", (event) => {
      if (event.type === "stream_event" && event.event.delta?.type === "text_delta") {
        growing += event.event.delta.text;
        grow?.(growing);
      } else if (event.type === "result") {
        if (event.is_error) throw new Error(String(event.result || "Claude could not answer."));
        answer = event.result;
      }
      return answer;
    });
  }

  function askChatGpt(guide, question, picture) {
    // prettier-ignore
    const options = [
      "exec", "-s", "read-only", "--skip-git-repo-check", "--ephemeral", "-C", folder,
      "-c", 'model_reasoning_effort="medium"', "--json",
    ];
    if (picture) {
      const file = path.join(folder, "view.jpg");
      writeFileSync(file, picture);
      options.push("-i", file);
    }
    let answer = "";
    return talk(programs.chatgpt, [...options, "-"], process.env, `${guide}\n\n# Your task\n\n${question}`, (event) => {
      if (event.type === "item.completed" && event.item.type === "agent_message") answer = event.item.text;
      if (event.type === "turn.failed") throw new Error(plainError(event.error?.message));
      return answer;
    });
  }

  /** Runs a program that prints one JSON event per line. */
  function talk(program, options, env, input, read) {
    return new Promise((resolve, reject) => {
      const child = spawn(program, options, { cwd: folder, env, windowsHide: true });
      job.child = child;
      let rest = "";
      let answer = "";
      let failure = null;
      let errors = "";
      const timer = setTimeout(() => {
        failure = new Error("It took too long to answer.");
        end(child);
      }, LONGEST_ANSWER);
      child.stdout.setEncoding("utf8").on("data", (data) => {
        const lines = (rest + data).split("\n");
        rest = lines.pop();
        for (const line of lines) {
          if (!line.startsWith("{")) continue;
          try {
            answer = read(JSON.parse(line)) || answer;
          } catch (error) {
            if (!(error instanceof SyntaxError)) failure ??= error;
          }
        }
      });
      child.stderr.setEncoding("utf8").on("data", (data) => (errors = (errors + data).slice(-600)));
      child.on("error", (error) => (failure ??= error));
      child.on("close", () => {
        clearTimeout(timer);
        if (failure || !answer) reject(failure ?? new Error(errors.trim() || "There was no answer."));
        else resolve(answer);
      });
      child.stdin.on("error", () => {});
      child.stdin.end(input);
    });
  }

  /** What is wrong with a scene file, or nothing. */
  function check(file) {
    return new Promise((resolve) => {
      execFile(engine(), ["--check", file], { cwd: root, windowsHide: true }, (error, _, errors) =>
        resolve(error ? errors.trim() || error.message : ""),
      );
    });
  }

  /** Draws a scene from its own camera, apart from the live view. */
  function photograph(file) {
    return new Promise((resolve) => {
      const child = spawn(engine(), ["--preview", file], { cwd: root, windowsHide: true });
      job.child = child;
      let bytes = Buffer.alloc(0);
      let frames = 0;
      let picture = null;
      let problem = "";
      const timer = setTimeout(() => end(child), 40_000);
      child.stderr.setEncoding("utf8").on("data", (data) => (problem ||= data.match(/@problem (.*)/)?.[1] ?? ""));
      child.stdout.on("data", (data) => {
        bytes = Buffer.concat([bytes, data]);
        while (!picture && bytes.length >= 4 && bytes.length >= 4 + bytes.readUInt32LE(0)) {
          const size = 4 + bytes.readUInt32LE(0);
          // The picture sharpens, and models finish loading, over the first second or two.
          if (++frames === 60) {
            picture = bytes.subarray(4, size);
            child.stdin.end();
          }
          bytes = bytes.subarray(size);
        }
      });
      child.stdin.on("error", () => {});
      child.on("error", () => {});
      child.on("close", () => {
        clearTimeout(timer);
        resolve({ picture, problem });
      });
    });
  }

  function freeName(name) {
    const plain = String(name ?? "").toLowerCase().normalize("NFKD").replace(/[^a-z0-9]+/g, "-");
    const base = plain.replace(/^-|-$/g, "").slice(0, 40) || "terrarium";
    let free = base;
    for (let i = 2; existsSync(path.join(scenes, `${free}.json`)); i++) free = `${base}-${i}`;
    return free;
  }

  function stop() {
    if (!job) return;
    job.stopped = true;
    if (job.child) end(job.child);
  }

  function undo() {
    if (job) return;
    const file = current();
    const before = history.pop(file);
    if (before === undefined) return;
    writeFileSync(file, before);
    report({ note: "The last change is undone.", error: "" });
  }

  return { run, stop, undo, connect, state };
}

function inMemory() {
  const earlier = new Map();
  return {
    has: (file) => Boolean(earlier.get(file)?.length),
    push: (file, scene) => earlier.set(file, [...(earlier.get(file) ?? []), scene]),
    pop: (file) => earlier.get(file)?.pop(),
  };
}

/** Ends a program that was started here, with everything it started. */
function end(child) {
  if (windows) execFile("taskkill", ["/pid", String(child.pid), "/T", "/F"], () => {});
  else child.kill();
}

function plainError(text) {
  try {
    return JSON.parse(text).error.message;
  } catch {
    return text || "ChatGPT could not answer.";
  }
}

export function readAnswer(text) {
  const start = text.indexOf("{");
  const stop = text.lastIndexOf("}");
  if (start < 0 || stop < start) throw new Error("the answer holds no JSON object");
  return JSON.parse(text.slice(start, stop + 1));
}

/**
 * The scene so far, from text that is still being written: everything up to the
 * last complete object. Also how many objects that is.
 */
export function unfinished(text) {
  const start = text.indexOf("{");
  let depth = 0;
  let quoted = false;
  let key = "";
  let word = "";
  let inObjects = false;
  let count = 0;
  let good = -1;
  for (let i = start; i >= 0 && i < text.length; i++) {
    const letter = text[i];
    if (quoted) {
      if (letter === "\\") i++;
      else if (letter === '"') quoted = false;
      else word += letter;
    } else if (letter === '"') {
      quoted = true;
      word = "";
    } else if (letter === ":" && depth === 1) {
      key = word;
    } else if (letter === "{" || letter === "[") {
      depth++;
      if (depth === 2) inObjects = letter === "[" && key === "objects";
    } else if (letter === "}" || letter === "]") {
      depth--;
      if (inObjects && depth === 2 && letter === "}") {
        good = i + 1;
        count++;
      }
      if (depth === 1) inObjects = false;
    }
  }
  if (good < 0) return [null, 0];
  try {
    return [named(JSON.parse(`${text.slice(start, good)}]}`)), count];
  } catch {
    return [null, 0];
  }
}

/** Gives every object a name of its own, so that changes can refer to it. */
export function named(scene) {
  if (!Array.isArray(scene.objects)) throw new Error('"objects" must be a list');
  const used = new Set();
  const objects = scene.objects.map((object) => {
    const base = object.name || object.shape?.type || "object";
    let name = base;
    for (let i = 2; used.has(name); i++) name = `${base} ${i}`;
    used.add(name);
    return { ...object, name };
  });
  return { ...scene, objects };
}

/** A copy of the scene with an answer's changes made. */
export function applied(scene, changes) {
  const result = structuredClone(scene);
  for (const [part, value] of Object.entries(changes)) {
    if (part === "sky" || part === "camera") {
      result[part] = { ...result[part], ...value };
    } else if (part === "lights" || part === "description" || part === "name") {
      result[part] = value;
    } else if (part === "materials") {
      result.materials = { ...result.materials, ...value };
      for (const [name, material] of Object.entries(value)) if (material === null) delete result.materials[name];
    } else if (part === "objects") {
      const edits = Array.isArray(value) ? value.map((object) => [object.name, object]) : Object.entries(value);
      for (const [name, object] of edits) {
        const at = result.objects.findIndex((old) => old.name === name);
        if (object === null) {
          if (at >= 0) result.objects.splice(at, 1);
        } else if (at >= 0) {
          result.objects[at] = { ...object, name };
        } else {
          result.objects.push({ ...object, name });
        }
      }
    } else {
      throw new Error(`"${part}" is not a part of a scene`);
    }
  }
  return result;
}

/** JSON with short things on one line, so that people can read and edit it. */
export function pretty(value) {
  const line = (item) => {
    if (Array.isArray(item)) return `[${item.map(line).join(", ")}]`;
    if (item === null || typeof item !== "object") return JSON.stringify(item);
    const parts = Object.entries(item).map(([key, inner]) => `${JSON.stringify(key)}: ${line(inner)}`);
    return parts.length ? `{ ${parts.join(", ")} }` : "{}";
  };
  const write = (item, indent, open) => {
    const flat = line(item);
    if (item === null || typeof item !== "object" || (!open && flat.length + indent.length <= 130)) return flat;
    const inner = `${indent}  `;
    const [first, last] = Array.isArray(item) ? "[]" : "{}";
    const parts = Array.isArray(item)
      ? item.map((part) => inner + write(part, inner))
      : Object.entries(item).map(([key, part]) => `${inner}${JSON.stringify(key)}: ${write(part, inner, open && key === "objects")}`);
    return parts.length ? `${first}\n${parts.join(",\n")}\n${indent}${last}` : flat;
  };
  return `${write(value, "", true)}\n`;
}
