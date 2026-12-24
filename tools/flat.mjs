// The live view's page for the earlier flat version: only its picture, the
// lamp, and feeding the fish.

import { createServer } from "node:http";

import { createEngine } from "../app/engine.mjs";

const page = `<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<title>Terrarium live view</title>
<style>
  html, body { margin: 0; height: 100%; background: #1f2e2a; color: #eef1e8; font: 14px/1.5 system-ui, sans-serif; }
  body { display: grid; grid-template-rows: 1fr auto; }
  main { min-height: 0; display: grid; place-items: center; container-type: size; }
  img { aspect-ratio: 16 / 9; width: min(100cqw, 100cqh * 16 / 9); display: block; cursor: pointer; }
  footer { display: flex; flex-wrap: wrap; gap: 4px 20px; align-items: center; padding: 10px 16px; }
  button { font: inherit; color: inherit; background: #33463f; border: 0; border-radius: 6px; padding: 5px 12px; cursor: pointer; }
  :focus-visible { outline: 2px solid #ffe6c4; outline-offset: 2px; }
  pre { flex-basis: 100%; margin: 4px 0 0; max-height: 30vh; overflow: auto; white-space: pre-wrap; color: #f5b5a8; }
  pre:empty { display: none; }
</style>
<main><img id="view" src="/stream" draggable="false" alt="Live picture of the terrarium"></main>
<footer>
  <strong id="status" role="status">Connecting</strong>
  <button id="lamp">Lamp on or off</button>
  <span>Click the water to feed the fish.</span>
  <pre id="detail"></pre>
</footer>
<script>
  const view = document.getElementById("view");
  const status = document.getElementById("status");
  const send = (command) => fetch("/input", { method: "POST", body: command });
  const names = { starting: "Starting", building: "Building the latest change", waiting: "The engine file is in use", running: "Live", failed: "Build problem" };
  view.onclick = (event) => {
    const box = view.getBoundingClientRect();
    send("click " + (event.clientX - box.left) / box.width + " " + (event.clientY - box.top) / box.height);
  };
  document.getElementById("lamp").onclick = () => send("key l");
  const events = new EventSource("/events");
  let lost = false;
  events.onmessage = (event) => {
    if (lost) location.reload();
    const { status: now, detail } = JSON.parse(event.data);
    status.textContent = names[now];
    document.getElementById("detail").textContent = detail;
  };
  events.onerror = () => { lost = true; status.textContent = "Live view stopped"; };
</script>
</html>`;

export function createFlat({ root, port }) {
  const viewers = new Set();
  const listeners = new Set();
  let state = { status: "starting", detail: "" };
  let last = null;

  const news = () => `data: ${JSON.stringify(state)}\n\n`;
  function report(status, detail = "") {
    state = { status, detail };
    for (const listener of listeners) listener.write(news());
  }
  const engine = createEngine({
    root,
    options: () => ["--preview"],
    report,
    note: () => {},
    usage: () => {},
    picture(jpeg) {
      const head = `--frame\r\nContent-Type: image/jpeg\r\nContent-Length: ${jpeg.length}\r\n\r\n`;
      last = Buffer.concat([Buffer.from(head), jpeg, Buffer.from("\r\n")]);
      for (const viewer of viewers) if (!viewer.writableNeedDrain) viewer.write(last);
    },
  });
  const watched = () => engine.watch(viewers.size > 0 || !last);

  const server = createServer((request, response) => {
    const origin = request.headers.origin?.replace(/^https?:\/\//, "");
    const host = request.headers.host ?? "";
    if (!/^(localhost|127\.0\.0\.1)(:\d+)?$/.test(host) || (origin && origin !== host)) return response.writeHead(403).end();
    if (request.url === "/") {
      response.writeHead(200, { "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-store" }).end(page);
    } else if (request.url === "/stream") {
      response.writeHead(200, { "Content-Type": "multipart/x-mixed-replace; boundary=frame", "Cache-Control": "no-store" });
      viewers.add(response);
      if (last) response.write(last);
      response.on("close", () => {
        viewers.delete(response);
        watched();
      });
      watched();
    } else if (request.url === "/events") {
      response.writeHead(200, { "Content-Type": "text/event-stream", "Cache-Control": "no-store" });
      response.write(news());
      listeners.add(response);
      response.on("close", () => listeners.delete(response));
    } else if (request.url === "/input" && request.method === "POST") {
      let command = "";
      request.on("data", (data) => (command = (command + data).slice(0, 200)));
      request.on("end", () => {
        engine.command(command.replace(/[\r\n]/g, " "));
        response.writeHead(204).end();
      });
    } else {
      response.writeHead(404).end();
    }
  });
  return new Promise((resolve, reject) => {
    server.on("error", reject);
    server.listen(port, "127.0.0.1", () => resolve({ start: engine.start, report, url: `http://localhost:${port}` }));
  });
}
