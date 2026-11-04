//! Expands the facade list for Swift and Kotlin. There is nothing to write per call: add
//! a call to `core_facade!` in core/bindings/api and it appears here.
//!
//! Swift task cancel does not reach Rust yet (CORE-146), and the panic hook is CORE-147.

use core_api::core_facade;
use core_api::{
    Action, Core, CoreConfig, CoreError, DirectCall, DirectReply, ScreenChange, ScreenId,
    TimeSource, ViewState,
};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

uniffi::setup_scaffolding!("core_uniffi");

/// Told which screens changed. Small notices, so a callback is fine (core/07 section 3).
#[uniffi::export(with_foreign)]
pub trait ChangeListener: Send + Sync {
    fn on_change(&self, changes: Vec<ScreenChange>);
}

struct SystemClock;

impl TimeSource for SystemClock {
    fn now_ms(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64)
    }
}

#[derive(uniffi::Object)]
pub struct CoreHandle {
    core: Core,
    listeners: Mutex<Vec<Arc<dyn ChangeListener>>>,
}

impl CoreHandle {
    fn notify(&self) {
        let changes = self.core.take_changes();
        if changes.is_empty() {
            return;
        }
        let listeners = self
            .listeners
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        for l in listeners {
            l.on_change(changes.clone());
        }
    }
}

#[uniffi::export]
impl CoreHandle {
    #[uniffi::constructor]
    pub fn start(config: CoreConfig) -> Result<Arc<CoreHandle>, CoreError> {
        Ok(Arc::new(CoreHandle {
            core: Core::start(config, Box::new(SystemClock))?,
            listeners: Mutex::new(Vec::new()),
        }))
    }

    pub fn subscribe(&self, listener: Arc<dyn ChangeListener>) {
        self.listeners
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(listener);
    }
}

macro_rules! export_facade {
    (
        plain { $( $(#[$pm:meta])* fn $p:ident ( $($pa:ident : $pt:tt),* ) -> $pr:tt ; )* }
        async_fallible { $( $(#[$am:meta])* fn $a:ident ( $($aa:ident : $at:tt),* ) -> $ar:tt ; )* }
    ) => {
        #[uniffi::export]
        impl CoreHandle {
            $( $(#[$pm])* pub fn $p(&self, $($pa: $pt),*) -> $pr {
                let reply = self.core.$p($($pa),*);
                self.notify();
                reply
            } )*
            $( $(#[$am])* pub async fn $a(&self, $($aa: $at),*) -> Result<$ar, CoreError> {
                self.core.$a($($aa),*).await
            } )*
        }
    };
}

core_facade!(export_facade);
