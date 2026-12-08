// SPDX-License-Identifier: GPL-3.0-or-later

// Reads the WebView's console through the DevTools protocol. WebView2 only
// exposes it when it is started with --remote-debugging-port, which the wrapper
// script sets. Node 22+ has a global WebSocket, so there is no dependency.

const port = process.env.CDP_PORT ?? "9222";
const seconds = Number(process.env.CDP_SECONDS ?? "12");
const expression = process.env.CDP_EVAL ?? "";

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function pages() {
  for (let attempt = 0; attempt < 60; attempt += 1) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json`);
      const list = await response.json();
      const wanted = process.env.CDP_MATCH ?? "";
      const exact = process.env.CDP_EXACT === "1";
      const page = list.find(
        (entry) =>
          entry.type === "page" &&
          (exact ? entry.url === wanted : entry.url.includes(wanted)),
      );
      if (page) return page;
    } catch {
      // The app is still starting.
    }
    await sleep(500);
  }
  throw new Error("no debuggable page appeared");
}

const page = await pages();
console.log(`# page: ${page.title} ${page.url}`);

const socket = new WebSocket(page.webSocketDebuggerUrl);
let nextId = 0;
const pending = new Map();

const send = (method, params = {}) =>
  new Promise((resolve) => {
    const id = (nextId += 1);
    pending.set(id, resolve);
    socket.send(JSON.stringify({ id, method, params }));
  });

const format = (value) =>
  typeof value === "string" ? value : JSON.stringify(value);

socket.addEventListener("message", (event) => {
  const message = JSON.parse(event.data);
  if (message.id && pending.has(message.id)) {
    pending.get(message.id)(message.result);
    pending.delete(message.id);
    return;
  }
  if (message.method === "Runtime.consoleAPICalled") {
    const text = message.params.args.map((a) => format(a.value ?? a.description)).join(" ");
    console.log(`[${message.params.type}] ${text}`);
  }
  if (message.method === "Runtime.exceptionThrown") {
    const details = message.params.exceptionDetails;
    console.log(`[exception] ${details.text} ${details.exception?.description ?? ""}`);
  }
  if (message.method === "Log.entryAdded") {
    console.log(`[log:${message.params.entry.level}] ${message.params.entry.text}`);
  }
});

await new Promise((resolve) => socket.addEventListener("open", resolve));
await send("Runtime.enable");
await send("Log.enable");
await send("Page.enable");
if (process.env.CDP_NO_RELOAD !== "1") await send("Page.reload", { ignoreCache: true });

if (expression) {
  await sleep(Number(process.env.CDP_EVAL_DELAY ?? "1000"));
  const result = await send("Runtime.evaluate", {
    expression,
    awaitPromise: true,
    returnByValue: true,
  });
  console.log(`# eval: ${JSON.stringify(result.result?.value ?? result)}`);
}

await sleep(seconds * 1000);

const shot = process.env.CDP_SHOT;
if (shot) {
  const { writeFileSync } = await import("node:fs");
  const capture = await send("Page.captureScreenshot", { format: "png" });
  writeFileSync(shot, Buffer.from(capture.data, "base64"));
  console.log(`# shot: ${shot}`);
}

socket.close();
