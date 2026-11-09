//! One handle with one call, `invoke`, so a new facade call needs no change here. The
//! generated `CoreClient` in TypeScript gives each call its own typed method.
//!
//! **Where the sync state lives (CORE-118).** `CoreHandle.start` keeps it in memory, as before.
//! `CoreHandle.open` keeps it in the browser's IndexedDB, so a reload keeps the unsent queue,
//! the pull cursor, the device number with its clock, and the server they belong to. The rules
//! are in `core/docs/sync-rules.md` section 15:
//!
//! - **One tab writes.** The tab that opens the store holds the Web Lock
//!   `mp-core-store:<name>` until it closes. Another tab of the same app runs in memory and
//!   says so (`CORE.STORE_FAILED`), so two tabs never write over each other. A browser without
//!   Web Locks (they need https or localhost) runs in memory too, for the same reason.
//! - **A damaged store** is set aside under `unreadable-<ms>/` and a fresh one started, which
//!   shows `CORE.STORE_RESET`. Storage the browser refuses runs in memory with
//!   `CORE.STORE_FAILED`. The app starts either way.
//! - **Each call's changes are written in one transaction before its promise resolves**, in
//!   order. A write that fails is kept and tried again after the next call.
//! - **A shared-computer sign-in** opens with `{"storage": "memory"}`: nothing is written to
//!   the browser at all.
//!
//! **Secure storage (CORE-024).** `CoreHandle.useSecureStore(store)` takes an object with
//! `get(key)`, `set(key, value)` and `delete(key)`, called synchronously. The core keeps its one
//! entry there, the refresh token, and never in IndexedDB's `kv` store. In a browser the server
//! keeps the refresh token in its `refresh_cookie`, which no script can read, so a browser host
//! usually has nothing to keep; a packaged TV web app keeps it in its own encrypted store
//! (core/05 section 3.5).

use core_api::router;
use core_api::{Core, KvStart, KvStore, KvWrites, SET_ASIDE_PREFIX, TimeSource, set_aside_key};
use js_sys::{Array, Function, Object, Promise, Reflect};
use serde::Deserialize;
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, future_to_promise};
use web_sys::{IdbDatabase, IdbFactory, IdbObjectStore, IdbRequest, IdbTransactionMode};

struct JsClock;

impl TimeSource for JsClock {
    fn now_ms(&self) -> u64 {
        js_sys::Date::now() as u64
    }
}

/// The object store every entry goes in, in a database of the host's choosing.
const OBJECT_STORE: &str = "kv";
/// The database, and the lock's name after `mp-core-store:`, when the host names none.
const DEFAULT_NAME: &str = "mp-core";

/// `CoreHandle.open`'s options, as JSON. Both are optional.
#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct OpenOptions {
    /// `"browser"` (the default) keeps the state in IndexedDB; `"memory"` keeps nothing, for a
    /// shared-computer sign-in.
    storage: Option<String>,
    /// The IndexedDB database. One per app; tests use their own.
    name: Option<String>,
}

/// The store this tab holds: the database, and how to let go of the lock.
struct Held {
    db: IdbDatabase,
    release: Function,
}

impl Held {
    fn let_go(self) {
        self.db.close();
        let _ = self.release.call0(&JsValue::NULL);
    }
}

struct Shared {
    core: Core,
    listeners: RefCell<Vec<Function>>,
    held: RefCell<Option<Held>>,
    /// The last write. Each waits for the one before, so a write that failed is tried again
    /// before anything newer is written over it.
    writes: RefCell<Promise>,
}

impl Shared {
    fn notify(&self) {
        let changes = self.core.take_changes();
        if changes.is_empty() {
            return;
        }
        let json = JsValue::from_str(&router::changes_json(&changes));
        for l in self.listeners.borrow().iter() {
            // A listener that throws must not take the core down with it.
            let _ = l.call1(&JsValue::NULL, &json);
        }
    }

    /// Writes what the core changed, after every write before it. Never fails: a failure is
    /// handed back to the core, which shows it and keeps the writes for the next try.
    fn write_changes(self: &Rc<Shared>) -> Promise {
        let before = self.writes.borrow().clone();
        let shared = self.clone();
        let next = future_to_promise(async move {
            let _ = JsFuture::from(before).await;
            let writes = shared.core.take_kv_writes();
            if writes.is_empty() {
                return Ok(JsValue::UNDEFINED);
            }
            let db = shared.held.borrow().as_ref().map(|h| h.db.clone());
            // Closed: this tab no longer writes. What it changed lasts until it is dropped.
            let Some(db) = db else {
                return Ok(JsValue::UNDEFINED);
            };
            if let Err(why) = write(&db, &writes).await {
                shared.core.kv_writes_failed(writes, &why);
            }
            Ok(JsValue::UNDEFINED)
        });
        *self.writes.borrow_mut() = next.clone();
        next
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        if let Some(held) = self.held.get_mut().take() {
            held.let_go();
        }
    }
}

#[wasm_bindgen]
pub struct CoreHandle {
    shared: Rc<Shared>,
}

fn handle(core: Core, held: Option<Held>) -> CoreHandle {
    CoreHandle {
        shared: Rc::new(Shared {
            core,
            listeners: RefCell::new(Vec::new()),
            held: RefCell::new(held),
            writes: RefCell::new(Promise::resolve(&JsValue::UNDEFINED)),
        }),
    }
}

#[wasm_bindgen]
impl CoreHandle {
    /// `configJson` is a `CoreConfig` as JSON. The sync state is kept in memory only.
    pub fn start(config_json: &str) -> Result<CoreHandle, JsValue> {
        let fail = |e: core_api::CoreError| JsValue::from_str(&e.to_string());
        let config = router::parse_config(config_json).map_err(fail)?;
        let core = Core::start(config, Box::new(JsClock)).map_err(fail)?;
        Ok(handle(core, None))
    }

    /// As `start`, but the sync state is kept in the browser's IndexedDB across reloads
    /// (CORE-118). `optionsJson` is `{"storage": "browser" | "memory", "name": string}`, both
    /// optional, or empty. A store that can't be used never stops the core: `SyncStatus` says
    /// why. Resolves to the handle once the saved state is read.
    pub async fn open(config_json: String, options_json: String) -> Result<CoreHandle, JsValue> {
        let fail = |e: core_api::CoreError| JsValue::from_str(&e.to_string());
        let config = router::parse_config(&config_json).map_err(fail)?;
        let options: OpenOptions = if options_json.trim().is_empty() {
            OpenOptions::default()
        } else {
            serde_json::from_str(&options_json)
                .map_err(|e| JsValue::from_str(&format!("bad options for CoreHandle.open: {e}")))?
        };
        match options.storage.as_deref() {
            None | Some("browser") => {}
            Some("memory") => {
                let core = Core::start(config, Box::new(JsClock)).map_err(fail)?;
                return Ok(handle(core, None));
            }
            Some(other) => {
                return Err(JsValue::from_str(&format!(
                    "bad options for CoreHandle.open: unknown storage {other}"
                )));
            }
        }
        let name = options.name.unwrap_or_else(|| DEFAULT_NAME.to_owned());
        let (start, held) = open_store(&name).await;
        let core = Core::start_on_kv(config, Box::new(JsClock), start);
        let core = match core {
            Ok(core) => core,
            Err(e) => {
                if let Some(held) = held {
                    held.let_go();
                }
                return Err(fail(e));
            }
        };
        let handle = handle(core, held);
        let _ = JsFuture::from(handle.shared.write_changes()).await;
        Ok(handle)
    }

    /// Run one facade call. Resolves to `{"ok": value}` or `{"err": CoreError}` as JSON, after
    /// what the call changed is written to the browser's store, if there is one.
    pub fn invoke(&self, method: String, args_json: String) -> Promise {
        let shared = self.shared.clone();
        future_to_promise(async move {
            let reply = router::invoke(&shared.core, &method, &args_json).await;
            let _ = JsFuture::from(shared.write_changes()).await;
            shared.notify();
            Ok(JsValue::from_str(&reply))
        })
    }

    /// The host's secure storage, where the core keeps the refresh token from now on: an object
    /// with `get(key): string | null`, `set(key, value): boolean` and `delete(key)`, each
    /// synchronous (CORE-024). Fails if one of the three isn't a function.
    #[wasm_bindgen(js_name = useSecureStore)]
    pub fn use_secure_store(&self, store: JsValue) -> Result<(), JsValue> {
        let call = |name: &str| -> Result<Function, JsValue> {
            Reflect::get(&store, &JsValue::from_str(name))?
                .dyn_into::<Function>()
                .map_err(|_| JsValue::from_str(&format!("useSecureStore: {name} isn't a function")))
        };
        let js = JsSecureStore {
            get: call("get")?,
            set: call("set")?,
            delete: call("delete")?,
            target: store,
        };
        self.shared.core.use_secure_store(std::sync::Arc::new(js));
        Ok(())
    }

    /// Signing in with a code (CORE-023) isn't in the WebAssembly build yet: it has no threads
    /// to poll from and no network of its own. This shows that on the `DeviceSignIn` screen, as
    /// `failed` with `CORE.DEVICE_SIGN_IN_UNAVAILABLE`, so an app reading that screen shows
    /// something true. The arguments are those of the native call.
    #[wasm_bindgen(js_name = startDeviceSignIn)]
    pub fn start_device_sign_in(&self, _server_url: String, _device_name: String) {
        self.shared.core.device_sign_in_unavailable();
        self.shared.notify();
    }

    /// Stops a sign-in by code, if one runs. Here none ever does; it is here so the call is the
    /// same on every host.
    #[wasm_bindgen(js_name = cancelDeviceSignIn)]
    pub fn cancel_device_sign_in(&self) {
        self.shared.core.cancel_device_sign_in();
        self.shared.notify();
    }

    /// `onChanges` receives a `ScreenChange[]` as JSON.
    pub fn listen(&self, on_changes: Function) {
        self.shared.listeners.borrow_mut().push(on_changes);
    }

    /// Writes what is left, then lets go of the browser's store and its lock, so another tab
    /// can open it. The core still answers, in memory. Dropping the handle (`free`) or closing
    /// the tab lets go too, without the last write.
    pub async fn close(&self) {
        let _ = JsFuture::from(self.shared.write_changes()).await;
        if let Some(held) = self.shared.held.borrow_mut().take() {
            held.let_go();
        }
    }
}

/// The host's secure storage, as the core's own trait.
struct JsSecureStore {
    target: JsValue,
    get: Function,
    set: Function,
    delete: Function,
}

// SAFETY: the core's trait needs `Send + Sync` for native threads. This crate builds for
// wasm32-unknown-unknown without the `atomics` feature, where there is one thread, and the core
// starts none there (live progress reports are native only), so these JavaScript values are
// only ever touched on the thread that made them.
unsafe impl Send for JsSecureStore {}
// SAFETY: as for `Send`.
unsafe impl Sync for JsSecureStore {}

impl core_api::SecureStore for JsSecureStore {
    fn get(&self, key: String) -> Option<String> {
        self.get
            .call1(&self.target, &JsValue::from_str(&key))
            .ok()?
            .as_string()
    }

    fn set(&self, key: String, value: String) -> bool {
        // Anything but `false` or a throw counts as kept.
        self.set
            .call2(
                &self.target,
                &JsValue::from_str(&key),
                &JsValue::from_str(&value),
            )
            .is_ok_and(|kept| kept.as_bool() != Some(false))
    }

    fn delete(&self, key: String) {
        let _ = self.delete.call1(&self.target, &JsValue::from_str(&key));
    }
}

/// What went wrong, in words, from whatever JavaScript threw.
fn describe(e: JsValue) -> String {
    if let Some(s) = e.as_string() {
        return s;
    }
    let field = |name: &str| Reflect::get(&e, &JsValue::from_str(name)).ok()?.as_string();
    match (field("name"), field("message")) {
        (Some(name), Some(message)) if !message.is_empty() => format!("{name}: {message}"),
        (Some(name), _) => name,
        _ => "the browser refused".to_owned(),
    }
}

/// The store's database and lock, or why the core must run in memory.
async fn open_store(name: &str) -> (KvStart, Option<Held>) {
    let memory = |why: String| (KvStart::MemoryOnly { why }, None);
    let release = match take_lock(&format!("mp-core-store:{name}")).await {
        Ok(Some(release)) => release,
        Ok(None) => {
            return memory(
                "this app is open in another tab of this browser, which keeps the changes"
                    .to_owned(),
            );
        }
        Err(why) => return memory(why),
    };
    let db = match open_db(name).await {
        Ok(db) => db,
        Err(why) => {
            let _ = release.call0(&JsValue::NULL);
            return memory(format!("the browser's storage can't be used: {why}"));
        }
    };
    let held = Held { db, release };
    match read_all(&held.db).await {
        Ok(entries) => {
            // Copies set aside before hold whatever was there, text or not: never read them.
            let set_aside_before = |k: &JsValue| {
                k.as_string()
                    .is_some_and(|k| k.starts_with(SET_ASIDE_PREFIX))
            };
            let text: Result<Vec<(String, String)>, String> = entries
                .iter()
                .filter(|(k, _)| !set_aside_before(k))
                .map(|(k, v)| match (k.as_string(), v.as_string()) {
                    (Some(k), Some(v)) => Ok((k, v)),
                    _ => Err("an entry that isn't text".to_owned()),
                })
                .collect();
            match text.and_then(|t| KvStore::load(t).map_err(|e| e.detail)) {
                Ok(store) => (KvStart::Saved(store), Some(held)),
                Err(why) => match set_aside(&held.db, &entries).await {
                    Ok(()) => (KvStart::StartedFresh { why }, Some(held)),
                    Err(e) => {
                        held.let_go();
                        memory(format!("{why}, and it couldn't be set aside: {e}"))
                    }
                },
            }
        }
        Err(why) => {
            held.let_go();
            memory(format!("the saved state can't be read: {why}"))
        }
    }
}

/// Takes this store's Web Lock if no other tab holds it. `Ok(None)`: another tab does.
/// `Ok(Some(release))`: held until `release` is called, or the tab closes.
async fn take_lock(name: &str) -> Result<Option<Function>, String> {
    let no_locks = || {
        "this browser can't keep two tabs from writing at once (Web Locks need https or \
         localhost)"
            .to_owned()
    };
    let global = js_sys::global();
    let navigator = Reflect::get(&global, &JsValue::from_str("navigator")).map_err(describe)?;
    if navigator.is_undefined() || navigator.is_null() {
        return Err(no_locks());
    }
    let locks = Reflect::get(&navigator, &JsValue::from_str("locks")).map_err(describe)?;
    if locks.is_undefined() || locks.is_null() {
        return Err(no_locks());
    }
    let request: Function = Reflect::get(&locks, &JsValue::from_str("request"))
        .map_err(describe)?
        .dyn_into()
        .map_err(|_| no_locks())?;

    // `granted` settles when the browser has decided; the lock is held until `release`.
    let slots: Rc<RefCell<(Option<Function>, Option<Function>)>> = Rc::default();
    let decided = {
        let slots = slots.clone();
        Promise::new(&mut |resolve, reject| *slots.borrow_mut() = (Some(resolve), Some(reject)))
    };
    let release_slot: Rc<RefCell<Option<Function>>> = Rc::default();
    let callback = {
        let slots = slots.clone();
        let release_slot = release_slot.clone();
        Closure::once_into_js(move |lock: JsValue| -> JsValue {
            let resolve = slots.borrow().0.clone();
            let Some(resolve) = resolve else {
                return JsValue::UNDEFINED;
            };
            if lock.is_null() || lock.is_undefined() {
                let _ = resolve.call1(&JsValue::NULL, &JsValue::FALSE);
                return JsValue::UNDEFINED;
            }
            let held = Promise::new(&mut |release, _| *release_slot.borrow_mut() = Some(release));
            let _ = resolve.call1(&JsValue::NULL, &JsValue::TRUE);
            held.into()
        })
    };
    let options = Object::new();
    Reflect::set(&options, &JsValue::from_str("ifAvailable"), &JsValue::TRUE).map_err(describe)?;
    let asked = request
        .call3(&locks, &JsValue::from_str(name), &options, &callback)
        .map_err(describe)?;
    if let Ok(asked) = asked.dyn_into::<Promise>() {
        let reject = slots.borrow().1.clone();
        if let Some(reject) = reject {
            let on_error = Closure::once(move |e: JsValue| {
                let _ = reject.call1(&JsValue::NULL, &e);
            });
            let _ = asked.catch(&on_error);
            // Called at most once, when the tab is long past this function.
            on_error.forget();
        }
    }
    let granted = JsFuture::from(decided).await.map_err(describe)?;
    if granted.as_bool() != Some(true) {
        return Ok(None);
    }
    let release = release_slot.borrow_mut().take();
    Ok(release)
}

fn idb_factory() -> Result<IdbFactory, String> {
    let factory =
        Reflect::get(&js_sys::global(), &JsValue::from_str("indexedDB")).map_err(describe)?;
    if factory.is_undefined() || factory.is_null() {
        return Err("this browser has no IndexedDB".to_owned());
    }
    factory
        .dyn_into()
        .map_err(|_| "this browser has no IndexedDB".to_owned())
}

/// Waits for one request, and gives its result.
async fn done(request: &IdbRequest) -> Result<JsValue, String> {
    let settled = Promise::new(&mut |resolve, reject| {
        request.set_onsuccess(Some(&resolve));
        request.set_onerror(Some(&reject));
    });
    let outcome = JsFuture::from(settled).await;
    request.set_onsuccess(None);
    request.set_onerror(None);
    match outcome {
        Ok(_) => request.result().map_err(describe),
        Err(_) => Err(request
            .error()
            .ok()
            .flatten()
            .map(|e| describe(e.into()))
            .unwrap_or_else(|| "the request failed".to_owned())),
    }
}

async fn open_db(name: &str) -> Result<IdbDatabase, String> {
    let request = idb_factory()?.open_with_u32(name, 1).map_err(describe)?;
    let upgrade = {
        let request = request.clone();
        Closure::<dyn FnMut()>::new(move || {
            if let Ok(db) = request.result().and_then(|r| r.dyn_into::<IdbDatabase>())
                && !db.object_store_names().contains(OBJECT_STORE)
            {
                let _ = db.create_object_store(OBJECT_STORE);
            }
        })
    };
    request.set_onupgradeneeded(Some(upgrade.as_ref().unchecked_ref()));
    let db = done(&request).await;
    request.set_onupgradeneeded(None);
    let db: IdbDatabase = db?.dyn_into().map_err(|_| "not a database".to_owned())?;
    if !db.object_store_names().contains(OBJECT_STORE) {
        db.close();
        return Err(format!("the database has no {OBJECT_STORE} store"));
    }
    Ok(db)
}

fn object_store(db: &IdbDatabase, mode: IdbTransactionMode) -> Result<IdbObjectStore, String> {
    db.transaction_with_str_and_mode(OBJECT_STORE, mode)
        .and_then(|tx| tx.object_store(OBJECT_STORE))
        .map_err(describe)
}

/// Every entry, keys and values as the browser holds them, in key order.
async fn read_all(db: &IdbDatabase) -> Result<Vec<(JsValue, JsValue)>, String> {
    let store = object_store(db, IdbTransactionMode::Readonly)?;
    let keys = store.get_all_keys().map_err(describe)?;
    let values = store.get_all().map_err(describe)?;
    let keys: Array = done(&keys)
        .await?
        .dyn_into()
        .map_err(|_| "no keys".to_owned())?;
    let values: Array = done(&values)
        .await?
        .dyn_into()
        .map_err(|_| "no values".to_owned())?;
    if keys.length() != values.length() {
        return Err("the store changed while it was read".to_owned());
    }
    Ok(keys.iter().zip(values.iter()).collect())
}

/// Waits for a write transaction to commit.
async fn committed(store: &IdbObjectStore) -> Result<(), String> {
    let tx = store.transaction();
    let settled = Promise::new(&mut |resolve, reject| {
        tx.set_oncomplete(Some(&resolve));
        tx.set_onerror(Some(&reject));
        tx.set_onabort(Some(&reject));
    });
    let outcome = JsFuture::from(settled).await;
    match outcome {
        Ok(_) => Ok(()),
        Err(_) => Err(tx
            .error()
            .map(|e| describe(e.into()))
            .unwrap_or_else(|| "the write was cancelled".to_owned())),
    }
}

/// Moves every live entry under `unreadable-<ms>/`, in one transaction. Nothing is deleted
/// until a sign-out clears it all.
async fn set_aside(db: &IdbDatabase, entries: &[(JsValue, JsValue)]) -> Result<(), String> {
    let store = object_store(db, IdbTransactionMode::Readwrite)?;
    let now = js_sys::Date::now() as u64;
    for (key, value) in entries {
        let text = key.as_string().unwrap_or_else(|| format!("{key:?}"));
        if text.starts_with(SET_ASIDE_PREFIX) {
            continue;
        }
        store
            .put_with_key(value, &JsValue::from_str(&set_aside_key(now, &text)))
            .map_err(describe)?;
        store.delete(key).map_err(describe)?;
    }
    committed(&store).await
}

/// Writes one set of changes in one transaction: all of it, or none.
async fn write(db: &IdbDatabase, writes: &KvWrites) -> Result<(), String> {
    let store = object_store(db, IdbTransactionMode::Readwrite)?;
    if writes.clear_first {
        store.clear().map_err(describe)?;
    }
    for (key, value) in &writes.entries {
        let key = JsValue::from_str(key);
        match value {
            Some(v) => store.put_with_key(&JsValue::from_str(v), &key),
            None => store.delete(&key),
        }
        .map_err(describe)?;
    }
    committed(&store).await
}
