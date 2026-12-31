// Drives the content script's download button in headless Chrome with real mouse
// input, because the close-button bugs depend on the browser's own hover events.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { after, before, test } from "node:test";
import { pathToFileURL } from "node:url";

const CHROME = [
  process.env.CHROME_BIN,
  "/usr/bin/google-chrome",
  "/usr/bin/chromium",
  "/usr/bin/chromium-browser",
].find((candidate) => candidate && existsSync(candidate));
const skip = CHROME ? false : "no Chrome or Chromium found (set CHROME_BIN)";
const script = (name) => pathToFileURL(path.resolve(import.meta.dirname, "../extensions", name)).href;
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

// A player that fills its frame, like an embedded video: no room above it, so the
// button has to sit on top of the video.
const PAGE = `<!doctype html><meta charset="utf-8">
<style>body{margin:0;height:360px}video{width:640px;height:360px;display:block}.o{position:absolute}</style>
<video></video>
<div class="o" style="left:0;top:0;width:640px;height:360px">
  <div class="o" style="left:0;top:0;width:640px;height:60px"></div>
  <div class="o" style="left:0;top:60px;width:640px;height:300px"></div>
</div>
<script>
window.__sent = [];
window.chrome = { runtime: {
  id: "test",
  sendMessage: (message, reply) => { __sent.push(message.dm); reply && setTimeout(() => reply({ ok: true }), 0); },
  onMessage: { addListener: (listener) => { window.__listener = listener; } },
} };
</script>
<script src="${script("media-resolver.js")}"></script>
<script src="${script("media-dom.js")}"></script>
<script src="${script("content.js")}"></script>`;

let directory, browser, socket, session, pageUrl;
let nextId = 0;
const waiting = new Map();

function send(method, params = {}, sessionId = session) {
  return new Promise((resolve, reject) => {
    const id = ++nextId;
    waiting.set(id, (message) => (message.error ? reject(new Error(message.error.message)) : resolve(message.result)));
    socket.send(JSON.stringify({ id, method, params, sessionId }));
  });
}

async function evaluate(expression) {
  return (await send("Runtime.evaluate", { expression, returnByValue: true })).result.value;
}

function mouse(type, x, y, button = "left") {
  return send("Input.dispatchMouseEvent", { type, x, y, button: type === "mouseMoved" ? "none" : button, clickCount: 1 });
}

async function move(x, y) {
  await mouse("mouseMoved", x, y);
  await sleep(150);
}

async function click(x, y, button = "left") {
  await move(x, y);
  await mouse("mousePressed", x, y, button);
  await mouse("mouseReleased", x, y, button);
  await sleep(100);
}

const PARTS = `const root = [...document.body.children].find((e) => e.style.position === "fixed");
const close = root && [...root.querySelectorAll("span")].find((e) => e.textContent === "\u2715");`;
const shown = () => evaluate(`(() => { ${PARTS} return !!root && root.style.display !== "none"; })()`);
const boxes = () => evaluate(`(() => { ${PARTS}
  const box = (e) => { const r = e.getBoundingClientRect(); return { left: r.left, top: r.top, right: r.right, bottom: r.bottom }; };
  return { button: box(root), close: box(close), label: box(root.querySelector(".dm-lbl")) }; })()`);
const downloads = () => evaluate(`__sent.filter((kind) => kind === "media-intent").length`);
const middle = (box) => [(box.left + box.right) / 2, (box.top + box.bottom) / 2];

async function load() {
  await send("Page.navigate", { url: pageUrl });
  await sleep(1200);
  await move(300, 200);
  assert.equal(await shown(), true, "the button should appear over the video");
}

before(async () => {
  if (skip) return;
  directory = mkdtempSync(path.join(tmpdir(), "downman-button-"));
  writeFileSync(path.join(directory, "page.html"), PAGE);
  pageUrl = pathToFileURL(path.join(directory, "page.html")).href;
  browser = spawn(CHROME, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${directory}/profile`,
    "--allow-file-access-from-files", "--no-first-run", "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
  const endpoint = await new Promise((resolve, reject) => {
    browser.stderr.on("data", (data) => { const found = String(data).match(/ws:\/\/\S+/); if (found) resolve(found[0]); });
    browser.on("exit", () => reject(new Error("Chrome exited before it was ready")));
  });
  socket = new WebSocket(endpoint);
  await new Promise((resolve) => { socket.onopen = resolve; });
  socket.onmessage = (event) => { const message = JSON.parse(event.data); waiting.get(message.id)?.(message); };
  const { targetId } = await send("Target.createTarget", { url: "about:blank" }, undefined);
  session = (await send("Target.attachToTarget", { targetId, flatten: true }, undefined)).sessionId;
  await send("Emulation.setDeviceMetricsOverride", { width: 640, height: 360, deviceScaleFactor: 1, mobile: false });
});

after(async () => {
  if (skip) return;
  socket?.close();
  if (browser && browser.exitCode === null) {
    const exited = new Promise((resolve) => browser.once("exit", resolve));
    browser.kill();
    await exited;
  }
  rmSync(directory, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
});

test("a dismissed button stays dismissed until the page address changes", { skip }, async () => {
  await load();
  await click(...middle((await boxes()).close));
  assert.equal(await shown(), false, "closed by the click");
  for (const [x, y] of [[560, 20], [300, 200], [300, 30], [100, 300], [600, 25]]) {
    await move(x, y);
    assert.equal(await shown(), false, `stays closed with the pointer at ${x},${y}`);
  }
  await evaluate(`history.pushState(null, "", location.pathname + "?next")`);
  await move(300, 200);
  assert.equal(await shown(), true, "returns for the next video");
});

test("the whole close column closes and never starts a download", { skip }, async () => {
  await load();
  const { button, close } = await boxes();
  assert.ok(close.right - close.left >= 32, "close target is wide enough");
  assert.ok(close.bottom - close.top >= button.bottom - button.top - 1, "close target is full height");
  const x = middle(close)[0];
  for (const point of [[x, button.top + 2], [x, button.bottom - 2], [button.right - 3, middle(close)[1]], [close.left + 2, button.top + 2]]) {
    await load();
    await click(...point);
    assert.equal(await shown(), false, `closed by a click at ${point}`);
    assert.equal(await downloads(), 0, `no download from a click at ${point}`);
  }
});

test("only a real click on Download starts one", { skip }, async () => {
  await load();
  await evaluate(`(() => { ${PARTS} root.click(); for (const part of root.querySelectorAll("span")) part.click(); })()`);
  assert.equal(await downloads(), 0, "page scripts cannot press the button");
  assert.equal(await shown(), true, "or close it");
  await click(...middle((await boxes()).label));
  assert.equal(await downloads(), 1);
});

test("the right-click chooser still opens after the button was dismissed", { skip }, async () => {
  await load();
  await click(...middle((await boxes()).close));
  await click(300, 200, "right");
  await evaluate(`__listener({ dm: "media-chooser", result: { bundle: {}, choices: [{ index: 0, label: "Video" }] } }, null, () => {})`);
  assert.equal(await shown(), true);
});
