//! Expands the facade list for Swift and Kotlin. There is nothing to write per call: add
//! a call to `core_facade!` in core/bindings/api and it appears here.
//!
//! Swift task cancel does not reach Rust yet (CORE-146), and the panic hook is CORE-147.

use core_api::core_facade;
use core_api::{
    Action, ChannelSettings, Core, CoreConfig, CoreError, DeviceSignInSettings, DirectCall,
    DirectReply, EventChannel, ScreenChange, ScreenId, TimeSource, ViewState, open_event_channel,
    start_device_sign_in,
};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

uniffi::setup_scaffolding!("core_uniffi");

/// Told which screens changed. Small notices, so a callback is fine (core/07 section 3).
#[uniffi::export(with_foreign)]
pub trait ChangeListener: Send + Sync {
    fn on_change(&self, changes: Vec<ScreenChange>);
}

/// The platform's secure storage, which the app implements (CORE-024, core/05 section 3.5): the
/// Keychain on Apple (not synced to iCloud), Keystore-backed encrypted storage on Android. The
/// core keeps one entry there, the refresh token, and never writes a token anywhere else. Each
/// call must return quickly; the core may call from any thread.
#[uniffi::export(with_foreign)]
pub trait SecureStore: Send + Sync {
    /// The value kept under `key`, or nothing.
    fn get(&self, key: String) -> Option<String>;
    /// Keep `value` under `key`, in place of what was there. `false` if it couldn't be kept.
    fn set(&self, key: String, value: String) -> bool;
    /// Forget what is kept under `key`, if anything.
    fn delete(&self, key: String);
}

/// The app's secure storage, as the core's own trait.
struct HostStore(Arc<dyn SecureStore>);

impl core_api::SecureStore for HostStore {
    fn get(&self, key: String) -> Option<String> {
        self.0.get(key)
    }

    fn set(&self, key: String, value: String) -> bool {
        self.0.set(key, value)
    }

    fn delete(&self, key: String) {
        self.0.delete(key);
    }
}

struct SystemClock;

impl TimeSource for SystemClock {
    fn now_ms(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64)
    }
}

type Listeners = Arc<Mutex<Vec<Arc<dyn ChangeListener>>>>;

#[derive(uniffi::Object)]
pub struct CoreHandle {
    core: Arc<Core>,
    listeners: Listeners,
    /// The core's own event channel, while it runs (CORE-022, CORE-159).
    channel: Mutex<Option<EventChannel>>,
}

/// Tells every listener which screens changed. A free function, so the event channel's thread
/// can call it while holding only the core and the listeners, never the handle.
fn notify(core: &Core, listeners: &Listeners) {
    let changes = core.take_changes();
    if changes.is_empty() {
        return;
    }
    let listeners = listeners.lock().unwrap_or_else(|p| p.into_inner()).clone();
    for l in listeners {
        l.on_change(changes.clone());
    }
}

impl CoreHandle {
    fn notify(&self) {
        notify(&self.core, &self.listeners);
    }
}

#[uniffi::export]
impl CoreHandle {
    #[uniffi::constructor]
    pub fn start(config: CoreConfig) -> Result<Arc<CoreHandle>, CoreError> {
        Ok(Arc::new(CoreHandle {
            core: Arc::new(Core::start(config, Box::new(SystemClock))?),
            listeners: Arc::new(Mutex::new(Vec::new())),
            channel: Mutex::new(None),
        }))
    }

    /// As `start`, with the core's sync state kept in `data_dir`, a folder the app owns, such as
    /// Application Support on Apple or `filesDir` on Android (CORE-161). Changes not yet synced,
    /// the pull cursor and the sync device number then survive a restart. The folder is made if
    /// missing. A saved file that can't be read is moved aside and a fresh one started; that
    /// shows as the `SyncStatus` problem, and the core still starts.
    #[uniffi::constructor]
    pub fn start_with_data_dir(
        config: CoreConfig,
        data_dir: String,
    ) -> Result<Arc<CoreHandle>, CoreError> {
        Ok(Arc::new(CoreHandle {
            core: Arc::new(Core::start_in(
                config,
                Box::new(SystemClock),
                std::path::Path::new(&data_dir),
            )?),
            listeners: Arc::new(Mutex::new(Vec::new())),
            channel: Mutex::new(None),
        }))
    }

    /// The app's secure storage, where the core keeps the refresh token from now on (CORE-024).
    /// Give it right after starting, before `Action.signedIn` or `Action.resumeSignIn`.
    pub fn use_secure_store(&self, store: Arc<dyn SecureStore>) {
        self.core.use_secure_store(Arc::new(HostStore(store)));
    }

    pub fn subscribe(&self, listener: Arc<dyn ChangeListener>) {
        self.listeners
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(listener);
    }

    /// Opens the core's own event channel to the server `Action.useServer` named, on its own
    /// thread, signed in with the access token (CORE-022). Listeners hear of every screen it
    /// changes, from that thread. When another device changes watch state, and after a
    /// reconnect, it syncs by itself, as `Action.syncNow` does (CORE-159). A channel already
    /// running is closed first. Fails if no server was named.
    pub fn start_event_channel(&self) -> Result<(), CoreError> {
        let mut channel = self.channel.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(old) = channel.take() {
            old.close();
        }
        let core = Arc::clone(&self.core);
        let listeners = Arc::clone(&self.listeners);
        let after = Arc::new(move || notify(&core, &listeners));
        *channel = Some(open_event_channel(
            Arc::clone(&self.core),
            ChannelSettings::default(),
            after,
        )?);
        Ok(())
    }

    /// Starts signing in with a code to `server_url` (CORE-023, RFC 8628), as the device
    /// `device_name`, which the person approving sees. It returns at once. The `DeviceSignIn`
    /// screen then shows the code to put on screen and where it stands, and listeners hear of
    /// each change, from the core's own thread. On approval the core is signed in as after
    /// `Action.signedIn`, with the refresh token in the secure store (`useSecureStore`). A
    /// sign-in by code already running is stopped first.
    pub fn start_device_sign_in(&self, server_url: String, device_name: String) {
        let core = Arc::downgrade(&self.core);
        let listeners = Arc::clone(&self.listeners);
        // Weak, so a sign-in still waiting never keeps the core alive.
        let after = Arc::new(move || {
            if let Some(core) = core.upgrade() {
                notify(&core, &listeners);
            }
        });
        start_device_sign_in(
            &self.core,
            server_url,
            device_name,
            DeviceSignInSettings::default(),
            after,
        );
    }

    /// Stops the sign-in by code that is running, if any: the `DeviceSignIn` screen shows
    /// `cancelled`, and nothing more goes to the server for it.
    pub fn cancel_device_sign_in(&self) {
        self.core.cancel_device_sign_in();
        self.notify();
    }

    /// Closes the event channel, if one runs, and waits for its thread to end.
    pub fn stop_event_channel(&self) {
        let channel = self
            .channel
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        if let Some(channel) = channel {
            channel.close();
        }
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
