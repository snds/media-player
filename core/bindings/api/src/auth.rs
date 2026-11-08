//! Tokens and the host's secure storage (CORE-024).
//!
//! Rules (the full text is `core/docs/sync-rules.md` section 16):
//!
//! - **The refresh token lives only in the host's [`SecureStore`]**: the Keychain on Apple,
//!   Keystore-backed storage on Android, the browser host's own store on the web. The core never
//!   writes it to a file, its SQLite store, the browser's key-value store or its log. With no
//!   secure store given, it is kept in memory only, so a restart needs a new sign-in.
//! - **The access token lives in memory only**, as since CORE-159.
//! - **The core refreshes by itself** through `core_api_client::TokenRefresher`: a call that
//!   gets `AUTH.TOKEN_EXPIRED` refreshes once and is sent once more, and many calls at once
//!   cause one refresh.
//! - **A refused refresh ends the sign-in.** The facade then signs the device out as
//!   `Action::ForgetServer` does, with no network (the server has already ended it), deletes the
//!   refresh token from secure storage, and `SyncStatus` shows `CORE.SIGN_IN_ENDED`.
//! - **Every token is blanked** from the core's log and problem texts, the refresh tokens too.

use core_api_client::{ApiError, TokenKeeper, wipe_secret};
use std::sync::{Arc, Mutex, MutexGuard};

/// Where the host keeps secrets: the Keychain on Apple, Keystore-backed storage on Android, the
/// browser host's own store on the web (core/05 section 3.5). The core keeps one entry, the
/// refresh token, under [`REFRESH_TOKEN_KEY`]. Each call must be quick: the core calls it while
/// a refresh waits.
pub trait SecureStore: Send + Sync {
    /// The value kept under `key`, or `None`.
    fn get(&self, key: String) -> Option<String>;
    /// Keep `value` under `key`, in place of what was there. `false` if it couldn't be kept.
    fn set(&self, key: String, value: String) -> bool;
    /// Forget what is kept under `key`, if anything.
    fn delete(&self, key: String);
}

/// The one key the core keeps in the host's secure storage.
pub const REFRESH_TOKEN_KEY: &str = "mp.core.refresh-token";

/// Every secret the host has given or a refresh made, newest last. Blanked from every log line
/// and problem text the core makes. Wiped at sign-out.
#[derive(Default)]
pub(crate) struct Secrets(Mutex<Vec<String>>);

/// How many past tokens stay blanked. A refresh every few minutes for a long session still
/// fits; a token older than this has long expired.
const SECRETS_KEPT: usize = 16;

impl Secrets {
    pub fn lock(&self) -> MutexGuard<'_, Vec<String>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Remembers a secret, so nothing the core writes can show it.
    pub fn keep(&self, secret: &str) {
        let mut secrets = self.lock();
        secrets.retain(|s| s != secret);
        secrets.push(secret.to_owned());
        if secrets.len() > SECRETS_KEPT {
            secrets.remove(0);
        }
    }
}

/// The core's side of the tokens: the host's secure storage, and what a refresh reported.
#[derive(Default)]
pub(crate) struct HostTokens {
    store: Mutex<Option<Arc<dyn SecureStore>>>,
    /// The refresh token, when there is no secure store to keep it in.
    memory: Mutex<Option<String>>,
    secrets: Arc<Secrets>,
    /// The server's answer to a refused refresh, until the facade ends the sign-in.
    refused: Mutex<Option<ApiError>>,
    /// Why a refresh token couldn't be kept, until the facade shows it.
    keep_failed: Mutex<Option<String>>,
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl HostTokens {
    pub fn new(secrets: Arc<Secrets>) -> HostTokens {
        HostTokens {
            secrets,
            ..HostTokens::default()
        }
    }

    fn store(&self) -> Option<Arc<dyn SecureStore>> {
        locked(&self.store).clone()
    }

    /// The host's secure storage, from now on. A refresh token kept in memory before moves there.
    pub fn use_store(&self, store: Arc<dyn SecureStore>) {
        *locked(&self.store) = Some(Arc::clone(&store));
        let waiting = locked(&self.memory).take();
        if let Some(token) = waiting
            && let Err(why) = self.keep(&token)
        {
            *locked(&self.keep_failed) = Some(why);
        }
    }

    /// Keeps a refresh token in the secure store, or in memory if there is none or it fails.
    pub fn keep(&self, refresh_token: &str) -> Result<(), String> {
        self.secrets.keep(refresh_token);
        let stored = self
            .store()
            .map(|store| store.set(REFRESH_TOKEN_KEY.to_owned(), refresh_token.to_owned()));
        // Held in the store: no copy in memory. Otherwise memory holds it until the app ends.
        let copy = (stored != Some(true)).then(|| refresh_token.to_owned());
        let old = std::mem::replace(&mut *locked(&self.memory), copy);
        if let Some(old) = old {
            wipe_secret(old);
        }
        match stored {
            // No secure storage given: memory only, by the app's choice.
            None | Some(true) => Ok(()),
            Some(false) => Err("the device's secure storage didn't keep it".to_owned()),
        }
    }

    /// The refresh token: from memory if it couldn't be kept, otherwise the secure store.
    pub fn refresh_token(&self) -> Option<String> {
        if let Some(token) = locked(&self.memory).clone() {
            return Some(token);
        }
        let token = self.store()?.get(REFRESH_TOKEN_KEY.to_owned())?;
        self.secrets.keep(&token);
        Some(token)
    }

    /// Deletes the refresh token everywhere, and forgets any refusal: the sign-in is over.
    pub fn forget(&self) {
        if let Some(store) = self.store() {
            store.delete(REFRESH_TOKEN_KEY.to_owned());
        }
        if let Some(token) = locked(&self.memory).take() {
            wipe_secret(token);
        }
        *locked(&self.refused) = None;
        *locked(&self.keep_failed) = None;
    }

    /// A refused refresh, once.
    pub fn take_refused(&self) -> Option<ApiError> {
        locked(&self.refused).take()
    }

    /// Forgets a refusal from an earlier sign-in, at a new one.
    pub fn clear_refused(&self) {
        *locked(&self.refused) = None;
    }

    /// Why a refresh token couldn't be kept in the secure store, once.
    pub fn take_keep_failure(&self) -> Option<String> {
        locked(&self.keep_failed).take()
    }
}

/// What a server link's refresher talks to.
pub(crate) struct Keeper(pub Arc<HostTokens>);

impl TokenKeeper for Keeper {
    fn refresh_token(&self) -> Option<String> {
        self.0.refresh_token()
    }

    fn refreshed(&self, access_token: &str, refresh_token: &str) -> Result<(), String> {
        self.0.secrets.keep(access_token);
        let kept = self.0.keep(refresh_token);
        if let Err(why) = &kept {
            *locked(&self.0.keep_failed) = Some(why.clone());
        }
        kept
    }

    fn refused(&self, error: &ApiError) {
        *locked(&self.0.refused) = Some(error.clone());
    }
}
