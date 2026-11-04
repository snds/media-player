//! Host for the browser: runs in a Web Worker on its one thread (core/01 §6).
//! Same `update`, same view-state; only the actor and the HTTP transport differ.
use crate::model::*;
use crate::update::{canonical_json, digest, update, AppState, Effect, Msg};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

struct Inner {
    state: AppState,
    version: u64,
    listener: Option<js_sys::Function>,
    config: CoreConfig,
}

#[wasm_bindgen]
pub struct WasmCore {
    inner: Rc<RefCell<Inner>>,
}

#[wasm_bindgen]
impl WasmCore {
    #[wasm_bindgen(constructor)]
    pub fn new(server_url: String, scenario: String) -> WasmCore {
        let inner = Inner {
            state: AppState::new(),
            version: 0,
            listener: None,
            config: CoreConfig { server_url, scenario },
        };
        WasmCore { inner: Rc::new(RefCell::new(inner)) }
    }

    /// `action` is the serde JSON of `Action`, for example `{"OpenDetails":{"item_id":"dune"}}`.
    pub fn dispatch(&self, action: &str) -> Result<(), JsError> {
        let action: Action = serde_json::from_str(action)?;
        step(&self.inner, Msg::User(action));
        Ok(())
    }

    pub fn subscribe(&self, listener: js_sys::Function) {
        self.inner.borrow_mut().listener = Some(listener);
    }

    pub fn version(&self) -> f64 {
        self.inner.borrow().version as f64
    }

    pub fn snapshot_json(&self) -> String {
        canonical_json(&self.inner.borrow().state.home)
    }

    pub fn snapshot_digest(&self) -> String {
        digest(&self.inner.borrow().state.home)
    }
}

fn step(inner: &Rc<RefCell<Inner>>, msg: Msg) {
    let (fxs, changed) = {
        let mut me = inner.borrow_mut();
        let before = me.state.home.clone();
        let (next, fxs) = update(msg, std::mem::take(&mut me.state));
        me.state = next;
        let changed = me.state.home != before;
        if changed {
            me.version += 1;
        }
        (fxs, changed)
    };
    for fx in fxs {
        let inner = inner.clone();
        spawn_local(async move {
            let cfg = inner.borrow().config.clone();
            let msg = run_effect(&cfg, fx).await;
            step(&inner, msg);
        });
    }
    if changed {
        let (f, v) = {
            let me = inner.borrow();
            (me.listener.clone(), me.version)
        };
        if let Some(f) = f {
            let _ = f.call1(&JsValue::NULL, &JsValue::from_f64(v as f64));
        }
    }
}

async fn run_effect(cfg: &CoreConfig, fx: Effect) -> Msg {
    match fx {
        Effect::FetchHome { generation } => {
            let result = fetch(&cfg.server_url, "GET", &crate::home_path(&cfg.scenario))
                .await
                .and_then(|b| serde_json::from_str::<WireHome>(&b).map_err(|e| e.to_string()));
            Msg::HomeFetched { generation, result }
        }
        Effect::PostRemove { item_id } => {
            let result = fetch(&cfg.server_url, "POST", &crate::remove_path(&item_id)).await.map(|_| ());
            Msg::RemoveDone { item_id, result }
        }
    }
}

/// On WASM the adapter supplies HTTP through the host's `fetch` (core/05 §3.7).
async fn fetch(base: &str, method: &str, path: &str) -> Result<String, String> {
    let err = |e: JsValue| format!("{e:?}");
    let scope: web_sys::WorkerGlobalScope = js_sys::global().unchecked_into();
    let init = web_sys::RequestInit::new();
    init.set_method(method);
    let url = format!("{base}{path}");
    let resp = JsFuture::from(scope.fetch_with_str_and_init(&url, &init)).await.map_err(err)?;
    let resp: web_sys::Response = resp.unchecked_into();
    if !resp.ok() {
        return Err(format!("status {}", resp.status()));
    }
    let text = JsFuture::from(resp.text().map_err(err)?).await.map_err(err)?;
    text.as_string().ok_or_else(|| "not text".to_string())
}
