// CORE-118: the browser's store on real IndexedDB, in headless Chromium. Run it with
// core/scripts/browser-store-test.sh, which builds the WebAssembly and serves it.
//
//   BROWSER_STORE_ROOT=<served folder> PLAYWRIGHT_CORE=<playwright-core folder> node --test run.mjs
//
// E2E_CHROMIUM names a Chromium already on this computer; otherwise Playwright's own headless
// shell is used. The page is served from 127.0.0.1, a secure context, so Web Locks work there.
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { extname, join, normalize } from "node:path";
import { createRequire } from "node:module";
import { after, before, test } from "node:test";
import assert from "node:assert/strict";

const root = process.env.BROWSER_STORE_ROOT;
const playwrightDir = process.env.PLAYWRIGHT_CORE;
const { chromium } = createRequire(import.meta.url)(playwrightDir);

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm" };
let server;
let browser;
let base;

before(async () => {
  server = createServer(async (req, res) => {
    const path = normalize(new URL(req.url, "http://x").pathname).replace(/^\/+/, "") || "index.html";
    try {
      const body = await readFile(join(root, path));
      res.writeHead(200, { "content-type": TYPES[extname(path)] ?? "application/octet-stream" });
      res.end(body);
    } catch {
      res.writeHead(404).end();
    }
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  base = `http://127.0.0.1:${server.address().port}/`;
  browser = await chromium.launch({ executablePath: process.env.E2E_CHROMIUM || undefined });
});

after(async () => {
  await browser?.close();
  server?.close();
});

/** A page of the app, loaded and ready. Every test gets its own context, so its own storage. */
async function page(context) {
  const p = await context.newPage();
  p.on("pageerror", (e) => console.error("page error:", e));
  await p.goto(base);
  await p.waitForFunction(() => window.ready === true);
  return p;
}

async function reload(p) {
  await p.reload();
  await p.waitForFunction(() => window.ready === true);
}

const t = (p, name, ...args) => p.evaluate(([name, args]) => window.t[name](...args), [name, args]);

const clockOf = (entries) => JSON.parse(entries.find(([k]) => k === "clock")[1]);
const queued = (entries) => entries.filter(([k]) => k.startsWith("queue/")).map(([, v]) => JSON.parse(v));

test("the queue, the device number and its clock survive a reload", async () => {
  const context = await browser.newContext();
  const p = await page(context);
  await t(p, "open", { name: "reload" });
  await t(p, "progress", "film", 1200);
  const first = clockOf(await t(p, "entries", "reload"));

  await reload(p);
  await t(p, "open", { name: "reload" });
  assert.equal(await t(p, "position", "film"), 1200);
  assert.deepEqual(await t(p, "status"), { queued: 1, problem: null });
  await t(p, "progress", "film", 1500);
  const entries = await t(p, "entries", "reload");
  const clock = clockOf(entries);
  assert.equal(clock.device, first.device, "the same device number");
  const ids = queued(entries).map((e) => `${e.id.device}/${e.id.seq}`);
  assert.equal(ids.length, 2);
  assert.notEqual(ids[0], ids[1], "an event number is never used twice across a reload");
  assert.ok(clock.next_seq >= 2, JSON.stringify(clock));
  await context.close();
});

test("a damaged store starts fresh, says CORE.STORE_RESET, and keeps the old entries aside", async () => {
  const context = await browser.newContext();
  const p = await page(context);
  await t(p, "open", { name: "damaged" });
  await t(p, "progress", "film", 600);
  await reload(p);
  await t(p, "put", "damaged", "clock", "not json");

  await reload(p);
  await t(p, "open", { name: "damaged" });
  const { queued: count, problem } = await t(p, "status");
  assert.equal(count, 0);
  assert.match(problem, /STORE_RESET|storeReset/);
  assert.equal(await t(p, "position", "film"), 0, "nothing of the damaged store is used");
  const keys = (await t(p, "entries", "damaged")).map(([k]) => k);
  assert.ok(keys.some((k) => /^unreadable-\d+\/clock$/.test(k)), keys.join(" "));
  assert.ok(!keys.some((k) => k.startsWith("queue/")), keys.join(" "));

  // A value that isn't text is damage too.
  await reload(p);
  await t(p, "put", "damaged", "cursor", { not: "text" });
  await reload(p);
  await t(p, "open", { name: "damaged" });
  assert.match((await t(p, "status")).problem, /STORE_RESET|storeReset/);

  // The fresh store is a good one.
  await t(p, "progress", "show", 60);
  await reload(p);
  await t(p, "open", { name: "damaged" });
  assert.deepEqual(await t(p, "status"), { queued: 1, problem: null });
  await context.close();
});

test("signing out erases every entry, set-aside copies too", async () => {
  const context = await browser.newContext();
  const p = await page(context);
  await t(p, "put", "signout", "unreadable-1/clock", "an old copy");
  await t(p, "open", { name: "signout" });
  await t(p, "progress", "a-secret-film", 300);
  await t(p, "dispatch", { type: "signOut", forgetUnsent: true });
  const entries = await t(p, "entries", "signout");
  assert.deepEqual(entries.map(([k]) => k), ["clock", "format"], "only this install's fresh clock");
  assert.ok(!JSON.stringify(entries).includes("a-secret-film"));

  await reload(p);
  await t(p, "open", { name: "signout" });
  assert.equal(await t(p, "position", "a-secret-film"), 0);
  assert.deepEqual(await t(p, "status"), { queued: 0, problem: null });
  await context.close();
});

test("the refresh token goes to the host's secure store, never IndexedDB, and sign-out deletes it", async () => {
  const context = await browser.newContext();
  const p = await page(context);
  await t(p, "open", { name: "tokens" });
  await t(p, "useSecureStore");
  const access = "plain-access-token-71c0";
  const refresh = "plain-refresh-token-5e9a";
  await t(p, "dispatch", { type: "signedIn", serverUrl: "http://127.0.0.1:9", accessToken: access, refreshToken: refresh });
  await t(p, "progress", "film", 300);
  const kept = await t(p, "secure");
  assert.deepEqual(kept.entries, { "mp.core.refresh-token": refresh });
  const entries = JSON.stringify(await t(p, "entries", "tokens"));
  assert.ok(!entries.includes(access) && !entries.includes(refresh), entries);

  await t(p, "dispatch", { type: "signOut", forgetUnsent: true });
  const after = await t(p, "secure");
  assert.deepEqual(after.entries, {}, "deleted at sign-out");
  assert.ok(after.calls.includes("delete mp.core.refresh-token"), after.calls.join(", "));
  await context.close();
});

test("a shared-computer sign-in keeps nothing in the browser", async () => {
  const context = await browser.newContext();
  const p = await page(context);
  await t(p, "open", { storage: "memory", name: "shared" });
  await t(p, "progress", "film", 300);
  assert.equal(await t(p, "position", "film"), 300);
  assert.deepEqual(await t(p, "status"), { queued: 1, problem: null }, "memory by choice is no problem");
  assert.ok(!(await t(p, "databases")).includes("shared"), "no database was made");

  await reload(p);
  await t(p, "open", { storage: "memory", name: "shared" });
  assert.equal(await t(p, "position", "film"), 0, "gone after a reload");
  await context.close();
});

test("a second tab runs in memory, says so, and never writes over the first", async () => {
  const context = await browser.newContext();
  const first = await page(context);
  await t(first, "open", { name: "tabs" });
  await t(first, "progress", "film", 100);

  const second = await page(context);
  await t(second, "open", { name: "tabs" });
  const { problem } = await t(second, "status");
  assert.match(problem, /STORE_FAILED|storeFailed/);
  assert.match(problem, /another tab/);
  await t(second, "progress", "film", 999);
  assert.equal(await t(second, "position", "film"), 999, "the second tab still works, in memory");

  await t(first, "progress", "film", 200);
  const saved = JSON.stringify(await t(first, "entries", "tabs"));
  assert.ok(!saved.includes("999"), "nothing from the second tab");
  assert.ok(saved.includes("200"), "the first tab still writes");

  // Once the first tab is gone, a new one takes the store over.
  await first.close();
  await second.close();
  const third = await page(context);
  await t(third, "open", { name: "tabs" });
  assert.deepEqual(await t(third, "status"), { queued: 2, problem: null });
  assert.equal(await t(third, "position", "film"), 200);
  await context.close();
});

test("closing the handle lets another tab take the store", async () => {
  const context = await browser.newContext();
  const first = await page(context);
  await t(first, "open", { name: "handover" });
  await t(first, "progress", "film", 50);
  await t(first, "close");
  const second = await page(context);
  await t(second, "open", { name: "handover" });
  assert.deepEqual(await t(second, "status"), { queued: 1, problem: null });
  await context.close();
});

test("storage the browser refuses runs in memory and says so", async () => {
  const context = await browser.newContext();
  await context.addInitScript(() => {
    IDBFactory.prototype.open = () => {
      throw new DOMException("storage is off", "SecurityError");
    };
  });
  const p = await page(context);
  await t(p, "open", { name: "refused" });
  const { problem } = await t(p, "status");
  assert.match(problem, /STORE_FAILED|storeFailed/);
  assert.match(problem, /SecurityError/);
  await t(p, "progress", "film", 300);
  assert.equal(await t(p, "position", "film"), 300);
  await context.close();
});

test("a browser without Web Locks runs in memory rather than risk two writers", async () => {
  const context = await browser.newContext();
  await context.addInitScript(() => {
    Object.defineProperty(Navigator.prototype, "locks", { get: () => undefined });
  });
  const p = await page(context);
  await t(p, "open", { name: "nolocks" });
  const { problem } = await t(p, "status");
  assert.match(problem, /STORE_FAILED|storeFailed/);
  assert.match(problem, /Web Locks/);
  await t(p, "progress", "film", 300);
  assert.ok(!(await t(p, "databases")).includes("nolocks"), "nothing was written");
  await context.close();
});

test("signing in with a code says it isn't in this build yet", async () => {
  const context = await browser.newContext();
  const p = await page(context);
  await t(p, "open", { storage: "memory" });
  const screen = await t(p, "deviceSignIn");
  assert.equal(screen.type, "deviceSignIn");
  assert.equal(screen.state, "failed");
  assert.equal(screen.problem.code, "deviceSignInUnavailable");
  assert.equal(screen.userCode, null);
  await context.close();
});
