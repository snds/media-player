//! Silent refresh (CORE-024): one [`TokenRefresher`] per signed-in server, shared by every
//! client that talks to it.
//!
//! Rules. The full text is in `core/docs/api-client.md`.
//!
//! 1. **A call refreshes once and is sent once more.** [`crate::ApiClient`] asks the refresher
//!    when the server answers `401 AUTH.TOKEN_EXPIRED`, or when it has no access token at all.
//!    If the second try fails too, that answer is the call's.
//! 2. **Many callers, one refresh.** A refresh holds the refresher's lock across the network.
//!    A caller that waited for it, and whose stale token is not the latest one, gets the
//!    latest one with no request of its own. This matters: a refresh token works once, and the
//!    server signs the device out when one comes back a second time (RFC 9700).
//! 3. **A refused refresh ends the sign-in.** When the server answers the refresh with `401` or
//!    `403`, the keeper hears it once ([`TokenKeeper::refused`]) and every caller after gets
//!    the same answer, with no more requests, until the app signs in again
//!    ([`TokenRefresher::use_token`]).
//! 4. **A refresh that fails for any other reason** (no network, a busy server) changes
//!    nothing: the call fails, and the next one tries again with the same refresh token.
//! 5. **The new refresh token goes to the keeper**, which holds it in the platform's secure
//!    storage, never a plain file. If the keeper can't keep it, the refresher holds it in
//!    memory and uses it next time, so the old one is never sent again.

use crate::client::{ApiClient, Refresher};
use crate::error::ApiError;
use crate::transport::Transport;
use crate::wipe_secret;
use std::fmt;
use std::sync::Mutex;

/// Where the refresh token lives, and who hears what a refresh did. The core's facade is one,
/// over the host's secure storage.
pub trait TokenKeeper: Send + Sync {
    /// The refresh token kept from the last sign-in or refresh, if any.
    fn refresh_token(&self) -> Option<String>;
    /// A refresh gave this pair. The old refresh token no longer works, so keep the new one in
    /// its place. `Err` says why it couldn't be kept.
    fn refreshed(&self, access_token: &str, refresh_token: &str) -> Result<(), String>;
    /// The server refused the refresh token: this sign-in is over. Called once per sign-in,
    /// with the server's answer.
    fn refused(&self, error: &ApiError);
}

struct State {
    /// The latest access token, from the app or a refresh.
    current: Option<String>,
    /// A refresh token the keeper couldn't keep. Used before the keeper's own.
    unsaved: Option<String>,
    /// The server's refusal, once a refresh was refused.
    ended: Option<ApiError>,
    /// Refreshes the server granted, for tests and the log.
    granted: u32,
}

/// Refreshes for every client of one server. See the module's rules.
pub struct TokenRefresher<T: Transport> {
    /// Sends `POST /api/v1/auth/refresh`. It has no refresher of its own.
    client: ApiClient<T>,
    keeper: Box<dyn TokenKeeper>,
    state: Mutex<State>,
}

impl<T: Transport> fmt::Debug for TokenRefresher<T> {
    // Never prints a token.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.state();
        f.debug_struct("TokenRefresher")
            .field("base_url", &self.client.base_url())
            .field("granted", &state.granted)
            .field("ended", &state.ended.is_some())
            .finish_non_exhaustive()
    }
}

/// Whether the server refused the refresh token itself, rather than failing to answer.
fn is_refusal(error: &ApiError) -> bool {
    matches!(
        error,
        ApiError::Problem {
            status: 401 | 403,
            ..
        } | ApiError::Status { status: 401 | 403 }
    )
}

impl<T: Transport> TokenRefresher<T> {
    /// `client` sends the refresh requests: a client for the same server, with no refresher.
    pub fn new(client: ApiClient<T>, keeper: Box<dyn TokenKeeper>) -> TokenRefresher<T> {
        TokenRefresher {
            client,
            keeper,
            state: Mutex::new(State {
                current: None,
                unsaved: None,
                ended: None,
                granted: 0,
            }),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The app signed in, or gave a token it had: this is the latest access token, and a
    /// refusal before it no longer counts.
    pub fn use_token(&self, access_token: &str) {
        let mut state = self.state();
        state.ended = None;
        if let Some(old) = state.current.replace(access_token.to_owned()) {
            wipe_secret(old);
        }
    }

    /// The sign-in is over, by sign-out: no more refreshes, and the tokens held are wiped.
    pub fn end(&self, why: ApiError) {
        let mut state = self.state();
        state.ended = Some(why);
        for token in [state.current.take(), state.unsaved.take()]
            .into_iter()
            .flatten()
        {
            wipe_secret(token);
        }
    }

    /// How many refreshes the server granted.
    pub fn granted(&self) -> u32 {
        self.state().granted
    }
}

impl<T: Transport> Refresher for TokenRefresher<T> {
    fn fresh_token(&self, stale: Option<&str>) -> Result<String, ApiError> {
        // Held across the network on purpose: rule 2.
        let mut state = self.state();
        if let Some(ended) = &state.ended {
            return Err(ended.clone());
        }
        if let Some(current) = &state.current
            && stale != Some(current.as_str())
        {
            return Ok(current.clone());
        }
        let refresh_token = match &state.unsaved {
            Some(token) => token.clone(),
            None => self.keeper.refresh_token().ok_or(ApiError::NotSignedIn)?,
        };
        let outcome = self.client.refresh(&refresh_token);
        wipe_secret(refresh_token);
        let tokens = match outcome {
            Ok(tokens) => tokens,
            Err(e) => {
                if is_refusal(&e) {
                    state.ended = Some(e.clone());
                    self.keeper.refused(&e);
                }
                return Err(e);
            }
        };
        // The refresh client keeps no token of its own.
        self.client.set_access_token(None);
        state.granted += 1;
        let access = tokens.access_token;
        // None when only a browser's cookie holds it: nothing to keep here.
        if let Some(refresh) = tokens.refresh_token {
            match self.keeper.refreshed(&access, &refresh) {
                Ok(()) => {
                    if let Some(old) = state.unsaved.take() {
                        wipe_secret(old);
                    }
                    wipe_secret(refresh);
                }
                Err(_) => {
                    if let Some(old) = state.unsaved.replace(refresh) {
                        wipe_secret(old);
                    }
                }
            }
        }
        if let Some(old) = state.current.replace(access.clone()) {
            wipe_secret(old);
        }
        Ok(access)
    }
}
