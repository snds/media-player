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
use std::sync::Mutex;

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
        }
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

    /// Sends one operation, retrying as the policy says, and returns a success answer.
    fn call(
        &self,
        op: &Operation,
        path_values: &[(&str, &str)],
        query: &[(&str, Option<String>)],
        body: Option<Vec<u8>>,
    ) -> Result<HttpResponse, ApiError> {
        let mut headers = vec![("accept".to_owned(), "application/json".to_owned())];
        if op.needs_token {
            let token = self.access_token().ok_or(ApiError::NotSignedIn)?;
            headers.push(("authorization".to_owned(), format!("Bearer {token}")));
        }
        if body.is_some() {
            headers.push(("content-type".to_owned(), "application/json".to_owned()));
        }
        let request = HttpRequest {
            method: op.method,
            url: self.url(op, path_values, query)?,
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

fn to_json<S: Serialize>(value: &S) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(value).map_err(|e| ApiError::BadInput(e.to_string()))
}
