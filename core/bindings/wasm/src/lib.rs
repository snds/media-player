//! One handle with one call, `invoke`, so a new facade call needs no change here. The
//! generated `CoreClient` in TypeScript gives each call its own typed method.

use core_api::router;
use core_api::{Core, TimeSource};
use js_sys::{Function, Promise};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::future_to_promise;

struct JsClock;

impl TimeSource for JsClock {
    fn now_ms(&self) -> u64 {
        js_sys::Date::now() as u64
    }
}

struct Shared {
    core: Core,
    listeners: RefCell<Vec<Function>>,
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
}

#[wasm_bindgen]
pub struct CoreHandle {
    shared: Rc<Shared>,
}

#[wasm_bindgen]
impl CoreHandle {
    /// `configJson` is a `CoreConfig` as JSON.
    pub fn start(config_json: &str) -> Result<CoreHandle, JsValue> {
        let fail = |e: core_api::CoreError| JsValue::from_str(&e.to_string());
        let config = router::parse_config(config_json).map_err(fail)?;
        let core = Core::start(config, Box::new(JsClock)).map_err(fail)?;
        Ok(CoreHandle {
            shared: Rc::new(Shared {
                core,
                listeners: RefCell::new(Vec::new()),
            }),
        })
    }

    /// Run one facade call. Resolves to `{"ok": value}` or `{"err": CoreError}` as JSON.
    pub fn invoke(&self, method: String, args_json: String) -> Promise {
        let shared = self.shared.clone();
        future_to_promise(async move {
            let reply = router::invoke(&shared.core, &method, &args_json).await;
            shared.notify();
            Ok(JsValue::from_str(&reply))
        })
    }

    /// `onChanges` receives a `ScreenChange[]` as JSON.
    pub fn listen(&self, on_changes: Function) {
        self.shared.listeners.borrow_mut().push(on_changes);
    }
}
