// The way in for Claude, ChatGPT and any other assistant that speaks MCP. The
// assistant starts this program and talks to it over its input and output, one
// JSON message on each line. It passes every tool on to the app that is open.
//
//   node connect.mjs [FOLDER]     FOLDER is only needed to work on another copy

import { execFile } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { createInterface } from "node:readline";

import { addressFile, homeFolder } from "./home.mjs";
import { listSkills } from "./skills.mjs";
import { INSTRUCTIONS, TOOLS } from "./tools.mjs";

const VERSIONS = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const inApp = import.meta.dirname.match(/^(.*\.app)\/Contents\//)?.[1];
const beside = path.resolve(import.meta.dirname, "../engine");
const root = path.resolve(process.argv[2] ?? (existsSync(beside) ? beside : homeFolder()));
let client = "";

const send = (message) => process.stdout.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
const sleep = (time) => new Promise((resolve) => setTimeout(resolve, time));

function address() {
  try {
    const about = JSON.parse(readFileSync(addressFile(root), "utf8"));
    process.kill(about.pid, 0); // Only asks whether it is there.
    return about;
  } catch {
    return null;
  }
}

/** Where the app is. The finished app is opened if it isn't yet. */
async function find() {
  let there = address();
  if (!there && inApp) {
    execFile("open", ["-g", inApp], () => {});
    for (let i = 0; i < 60 && !there; i++) {
      await sleep(500);
      there = address();
    }
  }
  if (!there) throw new Error(inApp ? "Terrarium did not open. Ask the person to open it." : "Terrarium is not open. Start it with: node tools/live.mjs");
  return there;
}

const headers = (token) => ({ "Content-Type": "application/json", Authorization: `Bearer ${token}`, "X-Assistant": encodeURIComponent(client) });

async function call({ name, arguments: about }) {
  try {
    const { url, token } = await find();
    const reply = await fetch(`${url}/tool`, { method: "POST", headers: headers(token), body: JSON.stringify({ name, about }) });
    if (!reply.ok) throw new Error(await reply.text());
    return await reply.json();
  } catch (error) {
    // The assistant is to read what went wrong, so it is an answer and not a failure.
    const text = error.cause?.code === "ECONNREFUSED" ? "Terrarium has just closed." : error.message;
    return { content: [{ type: "text", text }], isError: true };
  }
}

/** As long as this lasts, the app says that the assistant is connected. */
async function stayConnected() {
  for (;;) {
    const there = address();
    if (there) {
      try {
        const reply = await fetch(`${there.url}/connected`, { headers: headers(there.token) });
        for await (const _ of reply.body);
      } catch {
        // The app was closed. It may come back.
      }
    }
    await sleep(2000);
  }
}

const ANSWERS = {
  initialize({ protocolVersion, clientInfo }) {
    client = clientInfo?.title ?? clientInfo?.name ?? "";
    stayConnected();
    const skills = listSkills(root).map(({ name, description }) => `- ${name}: ${description}`);
    return {
      protocolVersion: VERSIONS.includes(protocolVersion) ? protocolVersion : VERSIONS[0],
      capabilities: { tools: {} },
      serverInfo: { name: "terrarium", title: "Terrarium", version: "0.1.0" },
      instructions: skills.length ? `${INSTRUCTIONS}\n\nSkills:\n${skills.join("\n")}` : INSTRUCTIONS,
    };
  },
  ping: () => ({}),
  "tools/list": () => ({ tools: TOOLS }),
  "tools/call": call,
};

async function answer(line) {
  let message;
  try {
    message = JSON.parse(line);
  } catch {
    return send({ id: null, error: { code: -32700, message: "That is not JSON." } });
  }
  const { id, method, params } = message ?? {};
  if (id === undefined || !method) return; // A note, or an answer to something that was never asked.
  if (!Object.hasOwn(ANSWERS, method)) return send({ id, error: { code: -32601, message: `Unknown method: ${method}` } });
  try {
    send({ id, result: await ANSWERS[method](params ?? {}) });
  } catch (error) {
    send({ id, error: { code: -32603, message: error.message } });
  }
}

const waiting = new Set();
createInterface({ input: process.stdin })
  .on("line", (line) => {
    if (!line.trim()) return;
    const one = answer(line).finally(() => waiting.delete(one));
    waiting.add(one);
  })
  .on("close", async () => {
    await Promise.allSettled(waiting);
    process.exit();
  });
