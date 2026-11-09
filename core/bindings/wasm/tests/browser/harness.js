// CORE-118: what the browser tests call in the page. Loaded by index.html next to the
// wasm-bindgen output in ./pkg. Everything is on `window.t`, for page.evaluate.
import init, { CoreHandle } from "./pkg/core_wasm.js";

await init();

const config = JSON.stringify({ installId: "browser", profileId: "p", appVersion: "0", surface: "test" });
const OBJECT_STORE = "kv";

async function call(core, method, args) {
  const reply = JSON.parse(await core.invoke(method, JSON.stringify(args)));
  if ("err" in reply) throw new Error(JSON.stringify(reply.err));
  return reply.ok;
}

function request(req) {
  return new Promise((resolve, reject) => {
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

/** The raw database, as another script of the same site sees it. */
async function database(name) {
  const req = indexedDB.open(name);
  req.onupgradeneeded = () => req.result.createObjectStore(OBJECT_STORE);
  return request(req);
}

window.t = {
  /** The core, opened as an app would. `options` is CoreHandle.open's. */
  async open(options) {
    window.core = await CoreHandle.open(config, JSON.stringify(options));
    return true;
  },
  async close() {
    await window.core.close();
    return true;
  },
  progress: (item, positionSecs) => call(window.core, "dispatch", [{ type: "reportProgress", item, positionSecs }]),
  dispatch: (action) => call(window.core, "dispatch", [action]),
  position: async (item) => (await call(window.core, "snapshot", [{ type: "playState", item }])).positionSecs,
  status: async () => {
    const s = await call(window.core, "snapshot", [{ type: "syncStatus" }]);
    return { queued: s.queuedEvents, problem: s.problem ? JSON.stringify(s.problem) : null };
  },
  /** Every entry of the store, keys and values as text. */
  async entries(name) {
    const db = await database(name);
    const store = db.transaction(OBJECT_STORE).objectStore(OBJECT_STORE);
    const [keys, values] = await Promise.all([request(store.getAllKeys()), request(store.getAll())]);
    db.close();
    return keys.map((k, i) => [String(k), typeof values[i] === "string" ? values[i] : JSON.stringify(values[i])]);
  },
  /** Writes one raw entry, as damage would. */
  async put(name, key, value) {
    const db = await database(name);
    const tx = db.transaction(OBJECT_STORE, "readwrite");
    tx.objectStore(OBJECT_STORE).put(value, key);
    await new Promise((resolve, reject) => {
      tx.oncomplete = resolve;
      tx.onerror = () => reject(tx.error);
    });
    db.close();
    return true;
  },
  /** Gives the core a secure store kept in a plain object, and writes down every call (CORE-024). */
  useSecureStore() {
    window.secure = { entries: {}, calls: [] };
    window.core.useSecureStore({
      get(key) {
        window.secure.calls.push(`get ${key}`);
        return window.secure.entries[key] ?? null;
      },
      set(key, value) {
        window.secure.calls.push(`set ${key}`);
        window.secure.entries[key] = value;
        return true;
      },
      delete(key) {
        window.secure.calls.push(`delete ${key}`);
        delete window.secure.entries[key];
      },
    });
    return true;
  },
  secure: () => window.secure,
  /** Starts signing in with a code, and reads the screen it shows (CORE-023). */
  async deviceSignIn() {
    window.core.startDeviceSignIn("http://127.0.0.1:9", "Browser test");
    return call(window.core, "snapshot", [{ type: "deviceSignIn" }]);
  },
  /** The names of this site's databases. */
  async databases() {
    return (await indexedDB.databases()).map((d) => d.name);
  },
};
window.ready = true;
