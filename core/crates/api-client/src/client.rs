//! The calls apps make, on top of the generated types and operations.

use crate::error::ApiError;
use crate::generated::{self as api, Operation};
use crate::retry::{ClockJitter, Jitter, Next, RetryPolicy, Sleeper, ThreadSleeper};
use crate::transport::{HttpRequest, HttpResponse, Transport};
use core_capabilities::DeviceCaps;
use core_decision::UserChoice;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::fmt;
use std::sync::{Arc, Mutex};

/// What to play, for [`ApiClient::start_playback`].
#[derive(Clone, Copy, Debug)]
pub struct PlaybackStart<'a> {
    pub file_id: &'a str,
    /// What this device can play, as it just measured it.
    pub caps: &'a DeviceCaps,
    /// What the person picked, such as an alternative from an earlier answer.
    pub choice: Option<&'a UserChoice>,
    /// Where to start, on the film's own clock.
    pub start_ms: u64,
    pub measured_kbps: Option<u32>,
}

/// The server's answer to a start.
#[derive(Clone, Debug, PartialEq)]
pub struct StartedPlayback {
    pub answer: api::PlaybackAnswer,
    /// `true` for `201`: a session is ready. `false` for `200`: nothing can play and nothing
    /// was started; `answer` says why.
    pub created: bool,
    /// The session's address, for stopping it, when one was made.
    pub location: Option<String>,
}

/// A typed client for one server.
pub struct ApiClient<T: Transport> {
    base_url: String,
    transport: T,
    policy: RetryPolicy,
    jitter: Box<dyn Jitter>,
    sleeper: Box<dyn Sleeper>,
    access_token: Mutex<Option<String>>,
    /// Gets a new access token when the server says this one has run out (CORE-024).
    refresher: Mutex<Option<Arc<dyn Refresher>>>,
}

/// Gets a fresh access token, so a call that met an expired one can be tried again
/// (CORE-024). [`crate::refresh::TokenRefresher`] is the one the core uses.
pub trait Refresher: Send + Sync {
    /// `stale` is the access token the server refused as expired, or `None` when the client
    /// had none. Returns the access token to try again with. An error ends the call with it;
    /// [`ApiError::NotSignedIn`] means there was nothing to refresh with, and the call then
    /// ends with the answer it already had.
    fn fresh_token(&self, stale: Option<&str>) -> Result<String, ApiError>;
}

/// The server's answer for an access token that has run out.
fn is_expired(error: &ApiError) -> bool {
    matches!(error, ApiError::Problem { status: 401, problem, .. } if problem.code == "AUTH.TOKEN_EXPIRED")
}

impl<T: Transport> fmt::Debug for ApiClient<T> {
    // Never prints the token.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ApiClient")
            .field("base_url", &self.base_url)
            .field("policy", &self.policy)
            .field("signed_in", &self.access_token().is_some())
            .finish_non_exhaustive()
    }
}

/// Percent-encodes everything but RFC 3986's unreserved characters.
pub(crate) fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Overwrites a secret's bytes with zeros, then frees it, so the freed memory no longer holds
/// it. Copies made elsewhere, such as a request's header while it was being sent, are freed
/// without this.
pub fn wipe_secret(secret: String) {
    let mut bytes = secret.into_bytes();
    bytes.fill(0);
    // Keeps the writes from being dropped as unused before the memory is freed.
    std::hint::black_box(&bytes);
}

impl<T: Transport> ApiClient<T> {
    /// `base_url` is the server's address, such as `http://192.168.1.20:8096`.
    pub fn new(base_url: &str, transport: T) -> ApiClient<T> {
        ApiClient {
            base_url: base_url.trim_end_matches('/').to_owned(),
            transport,
            policy: RetryPolicy::default(),
            jitter: Box::new(ClockJitter::default()),
            sleeper: Box::new(ThreadSleeper),
            access_token: Mutex::new(None),
            refresher: Mutex::new(None),
        }
    }

    /// Refreshes by itself from now on: a call the server answers with `AUTH.TOKEN_EXPIRED`,
    /// or one made with no access token, gets a fresh one from `refresher` and is sent once
    /// more (CORE-024). `None` stops that.
    pub fn set_refresher(&self, refresher: Option<Arc<dyn Refresher>>) {
        *self.refresher.lock().unwrap_or_else(|e| e.into_inner()) = refresher;
    }

    fn refresher(&self) -> Option<Arc<dyn Refresher>> {
        self.refresher
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// A fresh access token in place of `stale`, from the refresher, which this client then
    /// uses. For a caller that sends the token itself, such as the event channel's upgrade.
    /// [`ApiError::NotSignedIn`] if there is no refresher.
    pub fn renew_token(&self, stale: Option<&str>) -> Result<String, ApiError> {
        let refresher = self.refresher().ok_or(ApiError::NotSignedIn)?;
        let fresh = refresher.fresh_token(stale)?;
        let mut held = self.access_token.lock().unwrap_or_else(|e| e.into_inner());
        if held.as_deref() != Some(fresh.as_str()) {
            let old = held.replace(fresh.clone());
            if let Some(old) = old {
                wipe_secret(old);
            }
        }
        Ok(fresh)
    }

    pub fn with_policy(mut self, policy: RetryPolicy) -> ApiClient<T> {
        self.policy = policy;
        self
    }

    /// Replaces how waits are timed and taken. Tests use this so nothing really sleeps.
    pub fn with_timing(mut self, jitter: Box<dyn Jitter>, sleeper: Box<dyn Sleeper>) -> Self {
        self.jitter = jitter;
        self.sleeper = sleeper;
        self
    }

    /// The server's address, as given to [`ApiClient::new`] without a trailing `/`.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn policy(&self) -> &RetryPolicy {
        &self.policy
    }

    /// Uses a token the app kept from an earlier sign-in, or forgets it with `None`. The token
    /// it replaces is overwritten with zeros before its memory is freed.
    pub fn set_access_token(&self, token: Option<String>) {
        let old = std::mem::replace(
            &mut *self.access_token.lock().unwrap_or_else(|e| e.into_inner()),
            token,
        );
        if let Some(old) = old {
            wipe_secret(old);
        }
    }

    pub fn access_token(&self) -> Option<String> {
        self.access_token
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// What anyone may learn about the server before signing in.
    pub fn discovery(&self) -> Result<api::ServerDiscovery, ApiError> {
        let r = self.call(&api::GET_SERVER_DISCOVERY, &[], &[], None)?;
        decode(&r)
    }

    /// Signs in, and uses the new access token for later calls. The app keeps the refresh
    /// token in secure storage (CORE-024).
    pub fn sign_in_with_password(
        &self,
        request: &api::PasswordSignIn,
    ) -> Result<api::TokenSet, ApiError> {
        let r = self.call(&api::SIGN_IN_WITH_PASSWORD, &[], &[], Some(body(request)?))?;
        let tokens: api::TokenSet = decode(&r)?;
        self.set_access_token(Some(tokens.access_token.clone()));
        Ok(tokens)
    }

    /// Swaps a refresh token for a new pair, and uses the new access token.
    pub fn refresh(&self, refresh_token: &str) -> Result<api::TokenSet, ApiError> {
        let request = api::RefreshRequest {
            refresh_token: refresh_token.to_owned(),
        };
        let r = self.call(&api::REFRESH_TOKENS, &[], &[], Some(body(&request)?))?;
        let tokens: api::TokenSet = decode(&r)?;
        self.set_access_token(Some(tokens.access_token.clone()));
        Ok(tokens)
    }

    /// Starts signing in with a code (RFC 8628, CORE-023): the server gives the short code to
    /// show, the address to show it with, and the secret `device_code` to poll with, which
    /// must never be shown or written down. Needs no token.
    pub fn start_device_code(
        &self,
        request: &api::StartDeviceCodeRequest,
    ) -> Result<api::StartedDeviceCode, ApiError> {
        let r = self.call(&api::START_DEVICE_CODE, &[], &[], Some(body(request)?))?;
        decode(&r)
    }

    /// Asks once whether someone approved this device. Approval gives the token pair, once;
    /// this client does not start using it, because the caller hands it on. Waiting, too fast,
    /// denied and expired come back as `ApiError::Problem` with `400` and the codes
    /// `DEVICE.AUTHORIZATION_PENDING`, `DEVICE.SLOW_DOWN`, `DEVICE.ACCESS_DENIED` and
    /// `DEVICE.CODE_EXPIRED`. The caller decides when to ask again, so give this client a
    /// policy of one try.
    pub fn poll_device_code(&self, device_code: &str) -> Result<api::TokenSet, ApiError> {
        let request = api::PollDeviceCodeRequest {
            device_code: device_code.to_owned(),
        };
        let r = self.call(&api::POLL_DEVICE_CODE, &[], &[], Some(body(&request)?))?;
        decode(&r)
    }

    /// Who the caller is and what they may do.
    pub fn session(&self) -> Result<api::Session, ApiError> {
        let r = self.call(&api::GET_SESSION, &[], &[], None)?;
        decode(&r)
    }

    /// Signs this device out and forgets the token.
    pub fn sign_out(&self) -> Result<(), ApiError> {
        self.call(&api::SIGN_OUT, &[], &[], None)?;
        self.set_access_token(None);
        Ok(())
    }

    pub fn list_libraries(
        &self,
        limit: Option<u32>,
        cursor: Option<&str>,
    ) -> Result<api::LibraryList, ApiError> {
        let query = [
            ("limit", limit.map(|l| l.to_string())),
            ("cursor", cursor.map(str::to_owned)),
        ];
        let r = self.call(&api::LIST_LIBRARIES, &[], &query, None)?;
        decode(&r)
    }

    pub fn library(&self, library_id: &str) -> Result<api::Library, ApiError> {
        let r = self.call(&api::GET_LIBRARY, &[("library_id", library_id)], &[], None)?;
        decode(&r)
    }

    /// One page of a library's files. There's no item model on the server yet.
    pub fn list_library_files(
        &self,
        library_id: &str,
        limit: Option<u32>,
        cursor: Option<&str>,
    ) -> Result<api::MediaFileList, ApiError> {
        let query = [
            ("limit", limit.map(|l| l.to_string())),
            ("cursor", cursor.map(str::to_owned)),
        ];
        let path = [("library_id", library_id)];
        let r = self.call(&api::LIST_LIBRARY_FILES, &path, &query, None)?;
        decode(&r)
    }

    /// One page of libraries, as the server's JSON (CORE-031): keys sorted, no spaces, so the
    /// same content always reads the same and the cache can tell a real change.
    pub fn libraries_json(&self, limit: Option<u32>) -> Result<String, ApiError> {
        let query = [("limit", limit.map(|l| l.to_string())), ("cursor", None)];
        let r = self.call(&api::LIST_LIBRARIES, &[], &query, None)?;
        catalogue_json::<api::LibraryList>(&r)
    }

    /// The first page of a library's films and shows, or of a show's or season's children
    /// with `parent_id`, as the server's JSON (CORE-031).
    pub fn library_items_json(
        &self,
        library_id: &str,
        parent_id: Option<&str>,
        limit: Option<u32>,
    ) -> Result<String, ApiError> {
        let query = [
            ("limit", limit.map(|l| l.to_string())),
            ("cursor", None),
            ("parent_id", parent_id.map(str::to_owned)),
        ];
        let path = [("library_id", library_id)];
        let r = self.call(&api::LIST_LIBRARY_ITEMS, &path, &query, None)?;
        catalogue_json::<api::ItemList>(&r)
    }

    /// One item with its details and files, as the server's JSON (CORE-031).
    pub fn item_json(&self, item_id: &str) -> Result<String, ApiError> {
        let r = self.call(&api::GET_ITEM, &[("item_id", item_id)], &[], None)?;
        catalogue_json::<api::ItemDetail>(&r)
    }

    /// The home screen's rails for this device's profile, as the server's JSON (CORE-031).
    pub fn home_json(&self, per_rail: Option<u32>) -> Result<String, ApiError> {
        let query = [("per_rail", per_rail.map(|n| n.to_string()))];
        let r = self.call(&api::GET_HOME, &[], &query, None)?;
        catalogue_json::<api::Home>(&r)
    }

    /// The first page of every group of results for `text`, as the server's JSON (CORE-031).
    pub fn search_json(&self, text: &str, limit: Option<u32>) -> Result<String, ApiError> {
        let query = [
            ("q", Some(text.to_owned())),
            ("kind", None),
            ("limit", limit.map(|l| l.to_string())),
            ("cursor", None),
        ];
        let r = self.call(&api::SEARCH_ITEMS, &[], &query, None)?;
        catalogue_json::<api::SearchResults>(&r)
    }

    /// Moves this device's session to another profile of the account, with that profile's PIN
    /// when it needs one. The access token stays the same; what it may reach changes.
    pub fn switch_profile(
        &self,
        profile_id: &str,
        pin: Option<&str>,
    ) -> Result<api::Session, ApiError> {
        let request = api::SwitchProfileRequest {
            profile_id: profile_id.to_owned(),
            pin: pin.map(str::to_owned),
        };
        let r = self.call(&api::SWITCH_PROFILE, &[], &[], Some(body(&request)?))?;
        decode(&r)
    }

    /// Asks the server to play a file on this device, sending the device's capability report.
    pub fn start_playback(&self, start: &PlaybackStart<'_>) -> Result<StartedPlayback, ApiError> {
        let request = api::StartPlaybackRequest {
            capabilities: to_json(start.caps)?,
            choice: start.choice.map(to_json).transpose()?,
            file_id: start.file_id.to_owned(),
            measured_kbps: start.measured_kbps,
            start_ms: Some(start.start_ms),
        };
        let r = self.call(
            &api::START_PLAYBACK_SESSION,
            &[],
            &[],
            Some(body(&request)?),
        )?;
        Ok(StartedPlayback {
            answer: decode(&r)?,
            created: r.status == 201,
            location: r.header("location").map(str::to_owned),
        })
    }

    pub fn stop_playback(&self, session_id: &str) -> Result<(), ApiError> {
        let path = [("session_id", session_id)];
        self.call(&api::STOP_PLAYBACK_SESSION, &path, &[], None)?;
        Ok(())
    }

    /// Says where a session's player is and what it's doing, for the admin view (SRV-292).
    /// Only the session's own account and profile may; to anyone else, and once the session
    /// has ended, the server answers `404` as for a missing session. A position past the end
    /// counts as the end.
    pub fn report_playback_progress(
        &self,
        session_id: &str,
        progress: &api::PlaybackProgress,
    ) -> Result<(), ApiError> {
        let path = [("session_id", session_id)];
        let body = Some(body(progress)?);
        self.call(&api::REPORT_PLAYBACK_PROGRESS, &path, &[], body)?;
        Ok(())
    }

    /// A one-time ticket for the event channel (CORE-022): it works once, for this device,
    /// for about 30 seconds. A browser needs one because it can't set headers on a WebSocket.
    pub fn create_event_ticket(&self) -> Result<api::EventTicket, ApiError> {
        let r = self.call(&api::CREATE_EVENT_TICKET, &[], &[], None)?;
        decode(&r)
    }

    /// One page of sync events for this device's profile, after `cursor`. The facade's
    /// `SyncNow` applies them to the sync engine (CORE-159), through [`crate::sync`].
    pub fn pull_sync_events(
        &self,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<api::PullReply, ApiError> {
        let query = [
            ("cursor", cursor.map(str::to_owned)),
            ("limit", limit.map(|l| l.to_string())),
        ];
        let r = self.call(&api::PULL_SYNC_EVENTS, &[], &query, None)?;
        decode(&r)
    }

    /// Sends this device's queued sync events. Safe to repeat: the server drops an event ID it
    /// already has, and acknowledges it again with the time it stored.
    pub fn push_sync_events(
        &self,
        events: Vec<api::SyncEvent>,
    ) -> Result<api::PushReply, ApiError> {
        let request = api::PushRequest { events };
        let r = self.call(&api::PUSH_SYNC_EVENTS, &[], &[], Some(body(&request)?))?;
        decode(&r)
    }

    /// A new number for this device to write sync events under. A device that lost its saved
    /// clock state takes one, so its restarted sequence numbers never repeat an old event ID.
    pub fn create_sync_device_id(&self) -> Result<api::NewSyncDeviceId, ApiError> {
        let r = self.call(&api::CREATE_SYNC_DEVICE_ID, &[], &[], None)?;
        decode(&r)
    }

    fn url(
        &self,
        op: &Operation,
        path_values: &[(&str, &str)],
        query: &[(&str, Option<String>)],
    ) -> Result<String, ApiError> {
        let mut path = op.path.to_owned();
        for name in op.path_params {
            let value = path_values
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| *v)
                .filter(|v| !v.is_empty())
                .ok_or_else(|| ApiError::BadInput(format!("{} needs {name}", op.id)))?;
            path = path.replace(&format!("{{{name}}}"), &encode(value));
        }
        for (name, _) in path_values {
            if !op.path_params.contains(name) {
                return Err(ApiError::BadInput(format!("{} has no {name}", op.id)));
            }
        }
        let mut sep = '?';
        for (name, value) in query {
            if !op.query_params.contains(name) {
                return Err(ApiError::BadInput(format!("{} has no query {name}", op.id)));
            }
            if let Some(value) = value {
                path.push(sep);
                path.push_str(&format!("{name}={}", encode(value)));
                sep = '&';
            }
        }
        Ok(format!("{}{path}", self.base_url))
    }

    /// Sends one operation, retrying as the policy says, and returns a success answer. With a
    /// refresher, an expired access token is refreshed once and the call sent once more
    /// (CORE-024); a missing one is fetched the same way before the first try.
    fn call(
        &self,
        op: &Operation,
        path_values: &[(&str, &str)],
        query: &[(&str, Option<String>)],
        body: Option<Vec<u8>>,
    ) -> Result<HttpResponse, ApiError> {
        let url = self.url(op, path_values, query)?;
        if !op.needs_token {
            return self.send(op, url, None, body);
        }
        let token = match self.access_token() {
            Some(token) => token,
            // With no refresher, or nothing to refresh with, this is `NotSignedIn`.
            None => self.renew_token(None)?,
        };
        match self.send(op, url.clone(), Some(&token), body.clone()) {
            Err(e) if is_expired(&e) && self.refresher().is_some() => {
                match self.renew_token(Some(&token)) {
                    Ok(fresh) => self.send(op, url, Some(&fresh), body),
                    // Nothing to refresh with: the answer the server gave stands.
                    Err(ApiError::NotSignedIn) => Err(e),
                    Err(refused) => Err(refused),
                }
            }
            other => other,
        }
    }

    /// One operation with this token, tried as often as the policy allows.
    fn send(
        &self,
        op: &Operation,
        url: String,
        token: Option<&str>,
        body: Option<Vec<u8>>,
    ) -> Result<HttpResponse, ApiError> {
        let mut headers = vec![("accept".to_owned(), "application/json".to_owned())];
        if let Some(token) = token {
            headers.push(("authorization".to_owned(), format!("Bearer {token}")));
        }
        if body.is_some() {
            headers.push(("content-type".to_owned(), "application/json".to_owned()));
        }
        let request = HttpRequest {
            method: op.method,
            url,
            headers,
            body,
            timeout: self.policy.request_timeout,
        };
        let mut attempt = 1;
        loop {
            let (next, outcome) = match self.transport.send(&request) {
                Err(e) => (
                    self.policy
                        .after_error(op.method, attempt, &e, self.jitter.as_ref()),
                    Err(ApiError::Transport(e)),
                ),
                Ok(r) if op.success.contains(&r.status) => return Ok(r),
                Ok(r) => {
                    let error = classify(op, &r);
                    let retryable = match &error {
                        ApiError::Problem { problem, .. } => Some(problem.retryable),
                        _ => None,
                    };
                    let next = self.policy.after_response(
                        op.method,
                        attempt,
                        &r,
                        retryable,
                        self.jitter.as_ref(),
                    );
                    (next, Err(error))
                }
            };
            match next {
                Next::RetryAfter(wait) => {
                    self.sleeper.sleep(wait);
                    attempt += 1;
                }
                Next::Stop | Next::WaitTooLong(_) => return outcome,
            }
        }
    }
}

/// Turns an answer that isn't one of the operation's successes into an error.
fn classify(op: &Operation, r: &HttpResponse) -> ApiError {
    if (200..300).contains(&r.status) {
        return ApiError::Unexpected {
            status: r.status,
            detail: format!("{} doesn't list {} as an answer", op.id, r.status),
        };
    }
    match serde_json::from_slice::<api::Problem>(&r.body) {
        Ok(problem) => ApiError::Problem {
            status: r.status,
            problem: Box::new(problem),
            retry_after: crate::retry::retry_after(r),
        },
        Err(_) => ApiError::Status { status: r.status },
    }
}

fn body(value: &impl Serialize) -> Result<Vec<u8>, ApiError> {
    serde_json::to_vec(value).map_err(|e| ApiError::BadInput(e.to_string()))
}

fn decode<R: DeserializeOwned>(r: &HttpResponse) -> Result<R, ApiError> {
    serde_json::from_slice(&r.body).map_err(|e| ApiError::Unexpected {
        status: r.status,
        detail: format!("the body doesn't match the spec: {e}"),
    })
}

/// A catalogue answer as JSON text, for the metadata cache (CORE-031). It must read as the spec's
/// type `R`, so a broken body is refused like any other. The text is the server's own JSON in
/// one fixed form: keys sorted, no spaces. So two answers with the same content compare equal
/// whatever order the server wrote their keys in, and the cache can tell a real change.
pub(crate) fn catalogue_json<R: DeserializeOwned>(r: &HttpResponse) -> Result<String, ApiError> {
    decode::<R>(r)?;
    let value: serde_json::Value = decode(r)?;
    Ok(value.to_string())
}

fn to_json<S: Serialize>(value: &S) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(value).map_err(|e| ApiError::BadInput(e.to_string()))
}
