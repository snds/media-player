//! Scripted scenarios: what the fake server knows and how it answers.
//!
//! Every answer starts from an example in the spec, changes only what the scenario needs,
//! and is checked against the spec before it goes out. An answer that doesn't fit is still
//! sent, so a test sees what the client does with it, but it's written down in
//! [`FakeApi::violations`], and the tests fail on any.

use crate::events::{Authed, EventHub};
use crate::http::{Reply, Seen, Upgrade};
use crate::spec::{Spec, SpecOp};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The operations the fake answers: the same ones `core-api-client` covers. A drift test in
/// that crate fails if the two lists differ.
pub const COVERED: &[&str] = &[
    "get_server_discovery",
    "sign_in_with_password",
    "refresh_tokens",
    "get_session",
    "sign_out",
    "list_libraries",
    "get_library",
    "list_library_files",
    "start_playback_session",
    "stop_playback_session",
    "report_playback_progress",
    "create_event_ticket",
    "open_event_channel",
    "pull_sync_events",
    "push_sync_events",
    "create_sync_device_id",
];

/// How long a ticket from the fake works, like the server's.
pub const TICKET_LIFE: Duration = Duration::from_secs(30);

/// The password that the fake turns down. Any other signs in.
pub const WRONG_PASSWORD: &str = "wrong password";

/// The state of the server the app talks to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scenario {
    /// One library with one film. The kept tokens work.
    SignedIn,
    /// The kept access token has run out. The kept refresh token gets a new pair, and signing
    /// in again works.
    TokenExpired,
    /// This device was signed out on the server. Both kept tokens are refused; only signing in
    /// again works.
    TokenRevoked,
    /// The server has no libraries yet.
    EmptyServer,
    /// One library, with nothing in it yet.
    EmptyLibrary,
    /// The first `times` playback starts are turned away as busy, with `Retry-After`.
    ServerBusy { retry_after_secs: u32, times: u32 },
    /// Starting playback answers `200`: nothing on this device can play the film, and nothing
    /// was started.
    Unplayable,
}

impl Scenario {
    /// Every scenario, with the busy one at 2 seconds, twice.
    pub const ALL: &[Scenario] = &[
        Scenario::SignedIn,
        Scenario::TokenExpired,
        Scenario::TokenRevoked,
        Scenario::EmptyServer,
        Scenario::EmptyLibrary,
        Scenario::ServerBusy {
            retry_after_secs: 2,
            times: 2,
        },
        Scenario::Unplayable,
    ];

    /// The name used on the command line, such as `token-expired`.
    pub fn name(self) -> &'static str {
        match self {
            Scenario::SignedIn => "signed-in",
            Scenario::TokenExpired => "token-expired",
            Scenario::TokenRevoked => "token-revoked",
            Scenario::EmptyServer => "empty-server",
            Scenario::EmptyLibrary => "empty-library",
            Scenario::ServerBusy { .. } => "server-busy",
            Scenario::Unplayable => "unplayable",
        }
    }

    pub fn from_name(name: &str) -> Option<Scenario> {
        Scenario::ALL.iter().copied().find(|s| s.name() == name)
    }
}

/// One answer, before it becomes bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<Value>,
    /// Sent instead of the above: a WebSocket upgrade, or a hang-up.
    pub reply: Option<Box<Reply>>,
}

impl Answer {
    fn ok(status: u16, body: Value) -> Answer {
        Answer {
            status,
            headers: vec![],
            body: Some(body),
            reply: None,
        }
    }

    fn empty(status: u16) -> Answer {
        Answer {
            status,
            headers: vec![],
            body: None,
            reply: None,
        }
    }

    fn instead(status: u16, reply: Reply) -> Answer {
        Answer {
            status,
            headers: vec![],
            body: None,
            reply: Some(Box::new(reply)),
        }
    }

    pub fn into_reply(self) -> Reply {
        if let Some(reply) = self.reply {
            return *reply;
        }
        let body = self.body.map(|b| b.to_string()).unwrap_or_default();
        Reply::Answer(self.status, self.headers, body)
    }
}

#[derive(Debug, Default)]
struct Tokens {
    access_ok: BTreeSet<String>,
    access_expired: BTreeSet<String>,
    access_revoked: BTreeSet<String>,
    refresh_ok: BTreeSet<String>,
    refresh_revoked: BTreeSet<String>,
}

#[derive(Debug)]
struct State {
    tokens: Tokens,
    issued: u32,
    busy_left: u32,
    /// Playback sessions running now, by id.
    sessions: BTreeMap<String, SimSession>,
    answered: u32,
    /// Event channel tickets not used yet, and when each runs out.
    tickets: BTreeMap<String, Instant>,
    /// Who each access token is, for sync: its device numbers and its profile's number.
    sync_who: BTreeMap<String, SyncWho>,
    next_sync_device: u64,
    /// Every pushed event, in arrival order. A pull cursor is a place in this list.
    sync_log: Vec<Value>,
    /// The access token issued with each refresh token, so a refresh keeps the device's sync
    /// numbers, as the server does.
    pairs: BTreeMap<String, String>,
}

/// One device, as sync sees it.
#[derive(Clone, Debug)]
struct SyncWho {
    devices: Vec<u64>,
    profile: u64,
}

/// One playback session on the fake. It belongs to the profile of the token that started it:
/// the fake has one account, so the profile stands for account and profile.
#[derive(Clone, Debug)]
struct SimSession {
    owner: u64,
    /// The latest report, if its player has sent one.
    progress: Option<SimProgress>,
}

/// What a session's player last said, through `PUT .../progress`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SimProgress {
    /// After clamping to the film's length.
    pub position_ms: u64,
    /// `playing`, `paused` or `buffering`.
    pub state: String,
}

/// The film's length, from the spec's example `MediaFile`. A report past it counts as the end,
/// like the server.
fn film_length_ms() -> u64 {
    example("MediaFile")["duration_ms"]
        .as_u64()
        .unwrap_or(60_000)
}

/// The server's sanity limit on event times (`core/docs/sync-rules.md` section 7).
const RETIME_AHEAD_MS: u64 = 3_600_000;

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// The kept tokens' sync identity: the spec's example `TokenSet`.
fn kept_who() -> SyncWho {
    let t = example("TokenSet");
    SyncWho {
        devices: vec![t["sync_device_id"].as_u64().unwrap_or(3)],
        profile: t["profile_sync_id"].as_u64().unwrap_or(1),
    }
}

/// The fake server's logic, apart from the network.
#[derive(Debug)]
pub struct FakeApi {
    scenario: Scenario,
    spec: &'static Spec,
    state: Mutex<State>,
    violations: Mutex<Vec<String>>,
    events: Arc<EventHub>,
}

/// The tokens an app would have kept from an earlier sign-in: the spec's own example pair.
pub fn kept_tokens() -> (String, String) {
    let t = Spec::embedded()
        .example("TokenSet")
        .expect("the spec has a TokenSet example");
    (
        t["access_token"].as_str().unwrap_or_default().to_owned(),
        t["refresh_token"].as_str().unwrap_or_default().to_owned(),
    )
}

fn example(name: &str) -> Value {
    Spec::embedded()
        .example(name)
        .unwrap_or_else(|| json!({ "missing_example": name }))
}

fn id_of(schema: &str) -> String {
    example(schema)["id"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn problem(
    n: u32,
    status: u16,
    code: &str,
    title: &str,
    retryable: bool,
    fix: Option<&str>,
) -> Value {
    let mut p = example("Problem");
    let slug = code.to_ascii_lowercase().replace(['.', '_'], "-");
    p["type"] = json!(format!("urn:mp-server:error:{slug}"));
    p["title"] = json!(title);
    p["status"] = json!(status);
    p["code"] = json!(code);
    p["retryable"] = json!(retryable);
    p["correlation_id"] = json!(format!("req_sim_{n:06}"));
    if let Some(fix) = fix {
        p["fix"] = json!(fix);
    }
    p
}

impl FakeApi {
    pub fn new(scenario: Scenario) -> FakeApi {
        FakeApi::with_spec(scenario, Spec::embedded())
    }

    /// The same, but checking answers against another spec, such as a changed one in a test.
    /// The answers still start from the committed spec's examples.
    pub fn with_spec(scenario: Scenario, spec: &'static Spec) -> FakeApi {
        let (access, refresh) = kept_tokens();
        let mut tokens = Tokens::default();
        match scenario {
            Scenario::TokenExpired => {
                tokens.access_expired.insert(access);
                tokens.refresh_ok.insert(refresh);
            }
            Scenario::TokenRevoked => {
                tokens.access_revoked.insert(access);
                tokens.refresh_revoked.insert(refresh);
            }
            _ => {
                tokens.access_ok.insert(access);
                tokens.refresh_ok.insert(refresh);
            }
        }
        let busy_left = match scenario {
            Scenario::ServerBusy { times, .. } => times,
            _ => 0,
        };
        FakeApi {
            scenario,
            spec,
            state: Mutex::new(State {
                tokens,
                issued: 0,
                busy_left,
                sessions: BTreeMap::new(),
                answered: 0,
                tickets: BTreeMap::new(),
                sync_who: BTreeMap::from([(kept_tokens().0, kept_who())]),
                next_sync_device: kept_who().devices[0] + 1,
                sync_log: Vec::new(),
                pairs: BTreeMap::from([(kept_tokens().1, kept_tokens().0)]),
            }),
            violations: Mutex::new(Vec::new()),
            events: Arc::new(EventHub::new(spec)),
        }
    }

    pub fn scenario(&self) -> Scenario {
        self.scenario
    }

    /// The event channel's connections, for tests to drive.
    pub fn events(&self) -> &Arc<EventHub> {
        &self.events
    }

    /// Every answer so far that the spec doesn't allow, and every event channel fault. Tests
    /// expect none.
    pub fn violations(&self) -> Vec<String> {
        let mut v = self
            .violations
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        v.extend(self.events.violations());
        v
    }

    /// Answers one request, and checks the answer against the spec.
    pub fn answer(&self, seen: &Seen) -> Answer {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.answered += 1;
        let n = state.answered;
        let Some((op, params)) = self.spec.route(&seen.method, &seen.target, COVERED) else {
            let body = problem(
                n,
                404,
                "REQUEST.NOT_FOUND",
                "That doesn't exist.",
                false,
                None,
            );
            return Answer::ok(404, body);
        };
        let answer = self.answer_op(&mut state, n, &op, &params, seen);
        drop(state);
        // An upgrade has no body to check; each event it sends is checked instead.
        if answer.reply.is_some() {
            return answer;
        }
        if let Err(why) = self
            .spec
            .check_answer(&op, answer.status, answer.body.as_ref())
        {
            self.violations
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(why);
        }
        answer
    }

    fn answer_op(
        &self,
        state: &mut State,
        n: u32,
        op: &SpecOp,
        params: &[(String, String)],
        seen: &Seen,
    ) -> Answer {
        // The channel takes a ticket instead of the token, so it checks for itself.
        if op.id == "open_event_channel" {
            return self.open_event_channel(state, n, seen);
        }
        if op.needs_token
            && let Err(refused) = check_token(&state.tokens, n, seen)
        {
            return refused;
        }
        let param = |name: &str| {
            params
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str())
                .unwrap_or_default()
        };
        let has_library = self.scenario != Scenario::EmptyServer;
        match op.id.as_str() {
            "get_server_discovery" => {
                let mut d = example("ServerDiscovery");
                d["spec_version"] = json!(self.spec.version());
                Answer::ok(200, d)
            }
            "sign_in_with_password" => {
                let body: Value = serde_json::from_slice(&seen.body).unwrap_or(Value::Null);
                let (Some(user), Some(password)) =
                    (body["username"].as_str(), body["password"].as_str())
                else {
                    let p = problem(
                        n,
                        400,
                        "REQUEST.INVALID_BODY",
                        "The request isn't right.",
                        false,
                        None,
                    );
                    return Answer::ok(400, p);
                };
                if user.is_empty() || password == WRONG_PASSWORD {
                    let p = problem(
                        n,
                        401,
                        "AUTH.BAD_CREDENTIALS",
                        "That username and password don't match.",
                        false,
                        None,
                    );
                    return Answer::ok(401, p);
                }
                Answer::ok(200, issue(state))
            }
            "refresh_tokens" => {
                let body: Value = serde_json::from_slice(&seen.body).unwrap_or(Value::Null);
                let token = body["refresh_token"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
                if state.tokens.refresh_ok.remove(&token) {
                    // Rotated: the old one can't be used twice. The device stays the same.
                    let who = state
                        .pairs
                        .get(&token)
                        .and_then(|access| state.sync_who.get(access))
                        .cloned();
                    state.tokens.refresh_revoked.insert(token);
                    Answer::ok(200, issue_as(state, who))
                } else if state.tokens.refresh_revoked.contains(&token) {
                    Answer::ok(401, revoked(n))
                } else {
                    Answer::ok(401, invalid(n))
                }
            }
            "get_session" => {
                let who = sync_who(state, seen);
                let mut s = example("Session");
                s["sync_device_ids"] = json!(who.devices);
                s["profile"]["sync_id"] = json!(who.profile);
                Answer::ok(200, s)
            }
            "push_sync_events" => self.push_sync(state, n, seen),
            "create_sync_device_id" => {
                let device = state.next_sync_device;
                state.next_sync_device += 1;
                let who = sync_who(state, seen);
                if let Some(token) = bearer(seen) {
                    let entry = state.sync_who.entry(token.to_owned()).or_insert(who);
                    entry.devices.push(device);
                }
                Answer::ok(201, json!({ "sync_device_id": device }))
            }
            "sign_out" => {
                if let Some(token) = bearer(seen) {
                    state.tokens.access_ok.remove(token);
                    state.tokens.access_revoked.insert(token.to_owned());
                    // Like the server: the device's refresh token stops working too.
                    let paired: Vec<String> = state
                        .pairs
                        .iter()
                        .filter(|(_, access)| *access == token)
                        .map(|(refresh, _)| refresh.clone())
                        .collect();
                    for refresh in paired {
                        state.tokens.refresh_ok.remove(&refresh);
                        state.tokens.refresh_revoked.insert(refresh);
                    }
                }
                // Like the server: signing out closes the device's event channel.
                self.events.close(4001, "signed_out", Some("signed_out"));
                Answer::empty(204)
            }
            "create_event_ticket" => {
                state.issued += 1;
                let ticket = format!("mpe_sim{:040}", state.issued);
                state
                    .tickets
                    .insert(ticket.clone(), Instant::now() + TICKET_LIFE);
                let mut t = example("EventTicket");
                let expires = t["expires_at_ms"].as_i64().unwrap_or_default();
                t["expires_at_ms"] = json!(expires + i64::from(state.issued));
                t["url"] = json!(format!("/api/v1/events?ticket={ticket}"));
                t["ticket"] = json!(ticket);
                Answer::ok(201, t)
            }
            "pull_sync_events" => pull_sync(state, n, seen),
            "list_libraries" => {
                let items = if has_library {
                    vec![example("Library")]
                } else {
                    vec![]
                };
                Answer::ok(200, json!({ "items": items }))
            }
            "get_library" if has_library && param("library_id") == id_of("Library") => {
                Answer::ok(200, example("Library"))
            }
            "list_library_files" if has_library && param("library_id") == id_of("Library") => {
                let items = if self.scenario == Scenario::EmptyLibrary {
                    vec![]
                } else {
                    vec![example("MediaFile")]
                };
                Answer::ok(200, json!({ "items": items }))
            }
            "get_library" | "list_library_files" => Answer::ok(
                404,
                problem(
                    n,
                    404,
                    "LIBRARY.NOT_FOUND",
                    "That library doesn't exist.",
                    false,
                    None,
                ),
            ),
            "start_playback_session" => self.start_playback(state, n, seen),
            "report_playback_progress" => self.report_progress(state, n, param("session_id"), seen),
            "stop_playback_session" => {
                if state.sessions.remove(param("session_id")).is_some() {
                    Answer::empty(204)
                } else {
                    Answer::ok(
                        404,
                        problem(
                            n,
                            404,
                            "PLAYBACK.SESSION_NOT_FOUND",
                            "That playback has already stopped.",
                            false,
                            None,
                        ),
                    )
                }
            }
            other => Answer::ok(
                404,
                problem(
                    n,
                    404,
                    "REQUEST.NOT_FOUND",
                    &format!("The fake doesn't answer {other}."),
                    false,
                    None,
                ),
            ),
        }
    }

    /// `GET /api/v1/events`: a ticket from the query wins over the bearer token, like the
    /// server. A ticket works once and runs out after [`TICKET_LIFE`].
    fn open_event_channel(&self, state: &mut State, n: u32, seen: &Seen) -> Answer {
        let ticket = seen
            .target
            .split_once('?')
            .and_then(|(_, q)| q.split('&').find_map(|p| p.strip_prefix("ticket=")))
            .map(str::to_owned);
        let how = match ticket {
            Some(ticket) => match state.tickets.remove(&ticket) {
                Some(until) if Instant::now() < until => Authed::Ticket,
                _ => return Answer::ok(401, invalid(n)),
            },
            None => {
                if let Err(refused) = check_token(&state.tokens, n, seen) {
                    return refused;
                }
                Authed::Bearer
            }
        };
        let key = seen.header("sec-websocket-key").unwrap_or_default();
        let upgrade = seen
            .header("upgrade")
            .is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
        if !upgrade || key.is_empty() || seen.header("sec-websocket-version") != Some("13") {
            let p = problem(
                n,
                400,
                "REQUEST.INVALID",
                "That isn't a WebSocket upgrade.",
                false,
                None,
            );
            return Answer::ok(400, p);
        }
        if self.events.take_hang_up() {
            return Answer::instead(101, Reply::HangUp);
        }
        let accept = core_websocket::accept_key(key);
        Answer::instead(
            101,
            Reply::Upgrade(Upgrade::new(accept, self.events.session(how))),
        )
    }

    fn start_playback(&self, state: &mut State, n: u32, seen: &Seen) -> Answer {
        let body: Value = serde_json::from_slice(&seen.body).unwrap_or(Value::Null);
        let (Some(file_id), true) = (body["file_id"].as_str(), body["capabilities"].is_object())
        else {
            let p = problem(
                n,
                400,
                "REQUEST.INVALID_BODY",
                "The request isn't right.",
                false,
                None,
            );
            return Answer::ok(400, p);
        };
        if self.scenario == Scenario::EmptyServer
            || self.scenario == Scenario::EmptyLibrary
            || file_id != id_of("MediaFile")
        {
            let p = problem(
                n,
                404,
                "PLAYBACK.FILE_NOT_FOUND",
                "That file isn't there.",
                false,
                None,
            );
            return Answer::ok(404, p);
        }
        if let Scenario::ServerBusy {
            retry_after_secs, ..
        } = self.scenario
            && state.busy_left > 0
        {
            state.busy_left -= 1;
            let p = problem(
                n,
                429,
                "PLAYBACK.SERVER_BUSY",
                "The server is busy. Try again in a moment.",
                true,
                None,
            );
            return Answer {
                status: 429,
                headers: vec![("retry-after", retry_after_secs.to_string())],
                body: Some(p),
                reply: None,
            };
        }
        let mut answer = example("PlaybackAnswer");
        if self.scenario == Scenario::Unplayable {
            let obj = answer.as_object_mut().expect("PlaybackAnswer is an object");
            for gone in ["mode", "session_id", "urls"] {
                obj.remove(gone);
            }
            answer["status"] = json!("unplayable");
            answer["plan"]["ladder_step"] = json!(0);
            let mut reason = example("PlaybackReason");
            reason["code"] = json!("PLAN.NO_PLAYABLE_PATH");
            reason["message"] = json!("Nothing on this device can play this film.");
            reason["severity"] = json!("blocking");
            answer["reasons"] = json!([reason]);
            return Answer::ok(200, answer);
        }
        let session = answer["session_id"].as_str().unwrap_or_default().to_owned();
        let stop = answer["urls"]["stop"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        // Starting again on the same device replaces the old session, like the server; here
        // every start has the example's id, so the new one takes its place.
        let owner = sync_who(state, seen).profile;
        state.sessions.insert(
            session,
            SimSession {
                owner,
                progress: None,
            },
        );
        Answer {
            status: 201,
            headers: vec![("location", stop)],
            body: Some(answer),
            reply: None,
        }
    }

    /// `PUT /api/v1/playback/sessions/{id}/progress`, like the server (SRV-292): only the
    /// profile that started the session may report, and to anyone else it answers just as a
    /// missing session, `404`. A position past the film's end counts as the end. A bad body,
    /// or a state the server doesn't take, is `400`.
    fn report_progress(&self, state: &mut State, n: u32, id: &str, seen: &Seen) -> Answer {
        let who = sync_who(state, seen).profile;
        let missing = || {
            Answer::ok(
                404,
                problem(
                    n,
                    404,
                    "PLAYBACK.SESSION_NOT_FOUND",
                    "That playback has already stopped.",
                    false,
                    None,
                ),
            )
        };
        let Some(session) = state.sessions.get_mut(id).filter(|s| s.owner == who) else {
            return missing();
        };
        let body: Value = serde_json::from_slice(&seen.body).unwrap_or(Value::Null);
        let (Some(position_ms), Some(play_state)) =
            (body["position_ms"].as_u64(), body["state"].as_str())
        else {
            return sync_problem(n, 400, "REQUEST.INVALID_BODY", "The request isn't right.");
        };
        if !["playing", "paused", "buffering"].contains(&play_state) {
            return sync_problem(n, 400, "REQUEST.INVALID_BODY", "The request isn't right.");
        }
        session.progress = Some(SimProgress {
            position_ms: position_ms.min(film_length_ms()),
            state: play_state.to_owned(),
        });
        Answer::empty(204)
    }

    /// What a session's player last reported, or `None` if it hasn't, or the session isn't
    /// running.
    pub fn progress(&self, session_id: &str) -> Option<SimProgress> {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .sessions
            .get(session_id)
            .and_then(|s| s.progress.clone())
    }

    /// Every access token issued so far runs out now: the next call with one gets
    /// `401 AUTH.TOKEN_EXPIRED`, and its refresh token still works (CORE-024).
    pub fn expire_access_tokens(&self) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let tokens = &mut state.tokens;
        tokens
            .access_expired
            .extend(std::mem::take(&mut tokens.access_ok));
    }

    /// Every refresh token issued so far stops working, as when an admin signs the device out:
    /// refreshing with one gets `401 AUTH.TOKEN_REVOKED`.
    pub fn revoke_refresh_tokens(&self) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let tokens = &mut state.tokens;
        tokens
            .refresh_revoked
            .extend(std::mem::take(&mut tokens.refresh_ok));
    }

    /// A fresh access token for another profile on the same server, for checking that one
    /// profile can't touch another's session.
    pub fn other_profile_token(&self) -> String {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.issued += 1;
        let token = format!("mpa_sim_other{:034}", state.issued);
        state.tokens.access_ok.insert(token.clone());
        let device = state.next_sync_device;
        state.next_sync_device += 1;
        state.sync_who.insert(
            token.clone(),
            SyncWho {
                devices: vec![device],
                profile: kept_who().profile + 1,
            },
        );
        token
    }
}

/// Who the caller is. A token the fake didn't issue for sync gets the kept identity.
fn sync_who(state: &State, seen: &Seen) -> SyncWho {
    bearer(seen)
        .and_then(|t| state.sync_who.get(t))
        .cloned()
        .unwrap_or_else(kept_who)
}

fn sync_problem(n: u32, status: u16, code: &str, title: &str) -> Answer {
    Answer::ok(status, problem(n, status, code, title, false, None))
}

impl FakeApi {
    /// `POST /api/v1/sync/events`: stores each new event once, like the server. A repeated
    /// event ID is acknowledged again with the time stored the first time, and a time over an
    /// hour ahead of the fake's clock is replaced by its clock. A batch with another profile's
    /// event, or a device number this token wasn't given, is refused whole. The profile's
    /// devices then hear of it on the event channel, as `watch_state.changed`.
    fn push_sync(&self, state: &mut State, n: u32, seen: &Seen) -> Answer {
        let who = sync_who(state, seen);
        let body: Value = serde_json::from_slice(&seen.body).unwrap_or(Value::Null);
        let Some(events) = body["events"].as_array() else {
            return sync_problem(n, 400, "REQUEST.INVALID_BODY", "The request isn't right.");
        };
        for (i, e) in events.iter().enumerate() {
            let (Some(device), Some(_), Some(profile), Some(_), Some(_)) = (
                e["device_id"].as_u64(),
                e["seq"].as_u64(),
                e["profile_sync_id"].as_u64(),
                e["time"]["wall_ms"].as_u64(),
                e["kind"].as_str(),
            ) else {
                let title = format!("Event {i} isn't a sync event.");
                return sync_problem(n, 400, "SYNC.EVENT_INVALID", &title);
            };
            if profile != who.profile {
                return sync_problem(n, 403, "SYNC.WRONG_PROFILE", "Another profile's events.");
            }
            if !who.devices.contains(&device) {
                return sync_problem(n, 403, "SYNC.WRONG_DEVICE", "Another device's number.");
            }
        }
        let now = now_ms();
        let mut acknowledged = Vec::with_capacity(events.len());
        for e in events {
            let key = (&e["device_id"], &e["seq"]);
            let known = state
                .sync_log
                .iter()
                .find(|old| (&old["device_id"], &old["seq"]) == key);
            let stored = match known {
                Some(old) => old["time"].clone(),
                None => {
                    let mut e = e.clone();
                    let wall_ms = e["time"]["wall_ms"].as_u64().unwrap_or_default();
                    if wall_ms > now.saturating_add(RETIME_AHEAD_MS) {
                        e["time"] = json!({"wall_ms": now, "counter": 0});
                    }
                    let time = e["time"].clone();
                    state.sync_log.push(e);
                    time
                }
            };
            acknowledged
                .push(json!({"device_id": e["device_id"], "seq": e["seq"], "time": stored}));
        }
        if !events.is_empty() {
            let t = example("TokenSet");
            self.events.send(
                "watch_state.changed",
                "watch_state",
                json!({"profile_id": t["profile_id"], "by_device_id": t["device_id"]}),
            );
        }
        Answer::ok(
            200,
            json!({"acknowledged": acknowledged, "server_now_ms": now}),
        )
    }

    /// Every event pushed so far, in arrival order, as stored.
    pub fn sync_log(&self) -> Vec<Value> {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .sync_log
            .clone()
    }
}

/// `GET /api/v1/sync/events`: the caller's profile's events after `cursor`, a place in arrival
/// order, `limit` at most (default 50, at most 200). An empty page means caught up.
fn pull_sync(state: &State, n: u32, seen: &Seen) -> Answer {
    let who = sync_who(state, seen);
    let query = seen.target.split_once('?').map_or("", |(_, q)| q);
    let param = |name: &str| {
        query
            .split('&')
            .find_map(|p| p.strip_prefix(name)?.strip_prefix('='))
    };
    let Ok(cursor) = param("cursor").map_or(Ok(0), str::parse::<usize>) else {
        return sync_problem(
            n,
            400,
            "PAGE.CURSOR_INVALID",
            "That sync position isn't valid.",
        );
    };
    let limit = match param("limit").map_or(Ok(50), str::parse::<usize>) {
        Ok(l) if (1..=200).contains(&l) => l,
        _ => return sync_problem(n, 400, "REQUEST.OUT_OF_RANGE", "`limit` is 1 to 200."),
    };
    let mut events = Vec::new();
    let mut next = cursor;
    for (i, e) in state.sync_log.iter().enumerate().skip(cursor) {
        if events.len() == limit {
            break;
        }
        next = i + 1;
        if e["profile_sync_id"].as_u64() == Some(who.profile) {
            events.push(e.clone());
        }
    }
    Answer::ok(
        200,
        json!({"events": events, "next_cursor": next.to_string(), "server_now_ms": now_ms()}),
    )
}

fn bearer(seen: &Seen) -> Option<&str> {
    seen.header("authorization")?.strip_prefix("Bearer ")
}

fn invalid(n: u32) -> Value {
    problem(
        n,
        401,
        "AUTH.TOKEN_INVALID",
        "You need to sign in.",
        false,
        Some("sign_in"),
    )
}

fn revoked(n: u32) -> Value {
    problem(
        n,
        401,
        "AUTH.TOKEN_REVOKED",
        "This device was signed out.",
        false,
        Some("sign_in"),
    )
}

fn check_token(tokens: &Tokens, n: u32, seen: &Seen) -> Result<(), Answer> {
    let token = bearer(seen).unwrap_or_default();
    if tokens.access_ok.contains(token) {
        Ok(())
    } else if tokens.access_expired.contains(token) {
        let p = problem(
            n,
            401,
            "AUTH.TOKEN_EXPIRED",
            "This sign-in has run out. Refresh it.",
            false,
            Some("refresh"),
        );
        Err(Answer::ok(401, p))
    } else if tokens.access_revoked.contains(token) {
        Err(Answer::ok(401, revoked(n)))
    } else {
        Err(Answer::ok(401, invalid(n)))
    }
}

/// A fresh token pair for a new device, from the example with new token values.
fn issue(state: &mut State) -> Value {
    issue_as(state, None)
}

/// A fresh token pair for the device `who`, or a new device.
fn issue_as(state: &mut State, who: Option<SyncWho>) -> Value {
    state.issued += 1;
    let n = state.issued;
    let mut t = example("TokenSet");
    let access = format!("mpa_sim{n:040}");
    let refresh = format!("mpr_sim{n:040}");
    state.tokens.access_ok.insert(access.clone());
    state.tokens.refresh_ok.insert(refresh.clone());
    t["access_token"] = json!(access);
    t["refresh_token"] = json!(refresh);
    state.pairs.insert(refresh, access.clone());
    // A sign-in is a new device here, with its own sync number; a refresh keeps its device.
    let who = who.unwrap_or_else(|| {
        let device = state.next_sync_device;
        state.next_sync_device += 1;
        SyncWho {
            devices: vec![device],
            profile: kept_who().profile,
        }
    });
    t["sync_device_id"] = json!(who.devices[0]);
    t["profile_sync_id"] = json!(who.profile);
    state.sync_who.insert(access, who);
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(method: &str, target: &str, token: Option<&str>, body: Value) -> Seen {
        let mut headers = vec![];
        if let Some(t) = token {
            headers.push(("authorization".to_owned(), format!("Bearer {t}")));
        }
        Seen {
            method: method.to_owned(),
            target: target.to_owned(),
            headers,
            body: if body.is_null() {
                vec![]
            } else {
                body.to_string().into_bytes()
            },
        }
    }

    /// Every covered call, once, with the kept token, in a sensible order.
    fn every_call(api: &FakeApi) -> Vec<(String, Answer)> {
        let (access, refresh) = kept_tokens();
        let lib = id_of("Library");
        let file = id_of("MediaFile");
        let session = example("PlaybackAnswer")["session_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let t = Some(access.as_str());
        let start = json!({"file_id": file, "capabilities": {}});
        let calls = vec![
            req("GET", "/.well-known/server", None, Value::Null),
            req(
                "POST",
                "/api/v1/auth/password",
                None,
                json!({"username": "sam", "password": "pw", "device_name": "d", "platform": "p"}),
            ),
            req(
                "POST",
                "/api/v1/auth/password",
                None,
                json!({"username": "sam", "password": WRONG_PASSWORD}),
            ),
            req("POST", "/api/v1/auth/password", None, json!({})),
            req("GET", "/api/v1/auth/session", t, Value::Null),
            req("GET", "/api/v1/auth/session", None, Value::Null),
            req("GET", "/api/v1/libraries?limit=5", t, Value::Null),
            req("GET", &format!("/api/v1/libraries/{lib}"), t, Value::Null),
            req("GET", "/api/v1/libraries/lib_nope", t, Value::Null),
            req(
                "GET",
                &format!("/api/v1/libraries/{lib}/files"),
                t,
                Value::Null,
            ),
            req(
                "POST",
                "/api/v1/playback/sessions",
                t,
                json!({"file_id": "file_nope", "capabilities": {}}),
            ),
            req(
                "POST",
                "/api/v1/playback/sessions",
                t,
                json!({"nope": true}),
            ),
            req("POST", "/api/v1/playback/sessions", t, start.clone()),
            req("POST", "/api/v1/playback/sessions", t, start.clone()),
            req("POST", "/api/v1/playback/sessions", t, start),
            req(
                "DELETE",
                &format!("/api/v1/playback/sessions/{session}"),
                t,
                Value::Null,
            ),
            req(
                "DELETE",
                &format!("/api/v1/playback/sessions/{session}"),
                t,
                Value::Null,
            ),
            req(
                "POST",
                "/api/v1/auth/refresh",
                None,
                json!({"refresh_token": refresh}),
            ),
            req(
                "POST",
                "/api/v1/auth/refresh",
                None,
                json!({"refresh_token": refresh}),
            ),
            req(
                "POST",
                "/api/v1/auth/refresh",
                None,
                json!({"refresh_token": "mpr_unknown"}),
            ),
            req("POST", "/api/v1/auth/sign-out", t, Value::Null),
            req("GET", "/api/v1/nothing-here", t, Value::Null),
        ];
        calls
            .iter()
            .map(|c| (format!("{} {}", c.method, c.target), api.answer(c)))
            .collect()
    }

    #[test]
    fn every_scenario_answers_every_call_within_the_spec() {
        for scenario in Scenario::ALL {
            let api = FakeApi::new(*scenario);
            let answers = every_call(&api);
            assert!(answers.len() > 20);
            assert_eq!(api.violations(), Vec::<String>::new(), "{scenario:?}");
        }
    }

    #[test]
    fn a_wrong_answer_is_written_down() {
        // The guard behind the test above: an answer the spec doesn't allow is caught.
        let api = FakeApi::new(Scenario::SignedIn);
        let op = api.spec.operation("get_session").unwrap();
        let wrong = json!({"user_id": "usr_x"});
        assert!(api.spec.check_answer(&op, 200, Some(&wrong)).is_err());
        assert!(
            api.spec
                .check_answer(&op, 418, Some(&example("Session")))
                .is_err()
        );
    }

    #[test]
    fn a_changed_spec_shows_up_as_violations() {
        // The server starts requiring a field the fake doesn't send, and drops 404 from a
        // call. The fake still answers, but writes down both.
        let mut doc: Value = serde_json::from_str(crate::spec::SPEC_TEXT).unwrap();
        doc["components"]["schemas"]["Session"]["required"]
            .as_array_mut()
            .unwrap()
            .push(json!("home_server"));
        doc["paths"]["/api/v1/libraries/{library_id}"]["get"]["responses"]
            .as_object_mut()
            .unwrap()
            .remove("404");
        let changed: &'static Spec = Box::leak(Box::new(Spec::parse(&doc.to_string()).unwrap()));
        let api = FakeApi::with_spec(Scenario::SignedIn, changed);
        every_call(&api);
        let v = api.violations();
        assert_eq!(v.len(), 2, "{v:?}");
        assert!(v[0].contains("home_server"), "{v:?}");
        assert!(v[1].contains("get_library doesn't list 404"), "{v:?}");
    }

    #[test]
    fn scenarios_answer_as_named() {
        let status = |s: Scenario, i: usize| every_call(&FakeApi::new(s))[i].1.status;
        // Call 4 is the session with the kept token.
        assert_eq!(status(Scenario::SignedIn, 4), 200);
        assert_eq!(status(Scenario::TokenExpired, 4), 401);
        assert_eq!(status(Scenario::TokenRevoked, 4), 401);

        let expired = every_call(&FakeApi::new(Scenario::TokenExpired));
        assert_eq!(
            expired[4].1.body.as_ref().unwrap()["code"],
            "AUTH.TOKEN_EXPIRED"
        );
        assert_eq!(expired[17].1.status, 200, "the kept refresh token works");
        assert_eq!(expired[18].1.status, 401, "but only once");
        let revoked = every_call(&FakeApi::new(Scenario::TokenRevoked));
        assert_eq!(
            revoked[4].1.body.as_ref().unwrap()["code"],
            "AUTH.TOKEN_REVOKED"
        );
        assert_eq!(
            revoked[17].1.status, 401,
            "the refresh token is refused too"
        );
        assert_eq!(revoked[1].1.status, 200, "signing in again works");

        let items = |s: Scenario, i: usize| {
            every_call(&FakeApi::new(s))[i].1.body.clone().unwrap()["items"]
                .as_array()
                .unwrap()
                .len()
        };
        assert_eq!(items(Scenario::SignedIn, 6), 1);
        assert_eq!(items(Scenario::EmptyServer, 6), 0);
        assert_eq!(items(Scenario::EmptyLibrary, 6), 1);
        assert_eq!(items(Scenario::SignedIn, 9), 1);
        assert_eq!(items(Scenario::EmptyLibrary, 9), 0);
        assert_eq!(status(Scenario::EmptyServer, 7), 404);

        let busy = every_call(&FakeApi::new(Scenario::ServerBusy {
            retry_after_secs: 3,
            times: 2,
        }));
        let starts: Vec<u16> = busy[12..15].iter().map(|(_, a)| a.status).collect();
        assert_eq!(starts, [429, 429, 201]);
        assert_eq!(busy[12].1.headers, [("retry-after", "3".to_owned())]);

        let ok = every_call(&FakeApi::new(Scenario::SignedIn));
        let starts: Vec<u16> = ok[12..15].iter().map(|(_, a)| a.status).collect();
        assert_eq!(starts, [201, 201, 201]);
        assert_eq!(ok[15].1.status, 204, "stopping a started session");
        assert_eq!(ok[16].1.status, 404, "it's gone after that");
        assert_eq!(ok[21].1.status, 404, "an unknown path");

        let unplayable = every_call(&FakeApi::new(Scenario::Unplayable));
        let a = &unplayable[12].1;
        assert_eq!(a.status, 200);
        assert_eq!(a.body.as_ref().unwrap()["status"], "unplayable");
        assert!(a.body.as_ref().unwrap().get("session_id").is_none());
    }

    #[test]
    fn the_event_routes_answer_within_the_spec() {
        let api = FakeApi::new(Scenario::SignedIn);
        let (access, _) = kept_tokens();
        let t = Some(access.as_str());
        let ticket = api.answer(&req("POST", "/api/v1/events/tickets", t, Value::Null));
        assert_eq!(ticket.status, 201);
        let body = ticket.body.unwrap();
        let ticket = body["ticket"].as_str().unwrap().to_owned();
        assert_eq!(body["url"], format!("/api/v1/events?ticket={ticket}"));
        let pull = api.answer(&req("GET", "/api/v1/sync/events?limit=5", t, Value::Null));
        assert_eq!(pull.status, 200);

        let upgrade = |target: &str, token: Option<&str>, websocket: bool| {
            let mut seen = req("GET", target, token, Value::Null);
            if websocket {
                seen.headers.extend([
                    ("upgrade".to_owned(), "websocket".to_owned()),
                    (
                        "sec-websocket-key".to_owned(),
                        "dGhlIHNhbXBsZSBub25jZQ==".to_owned(),
                    ),
                    ("sec-websocket-version".to_owned(), "13".to_owned()),
                ]);
            }
            api.answer(&seen)
        };
        let by_ticket = format!("/api/v1/events?ticket={ticket}");
        let ok = upgrade(&by_ticket, None, true);
        assert_eq!(ok.status, 101);
        match ok.reply.map(|r| *r) {
            Some(Reply::Upgrade(u)) => assert_eq!(u.accept, "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="),
            other => panic!("{other:?}"),
        }
        assert_eq!(upgrade(&by_ticket, None, true).status, 401, "used once");
        assert_eq!(
            upgrade(&by_ticket, t, true).status,
            401,
            "a bad ticket wins over a token"
        );
        assert_eq!(upgrade("/api/v1/events", None, true).status, 401);
        assert_eq!(upgrade("/api/v1/events", t, false).status, 400);
        assert_eq!(upgrade("/api/v1/events", t, true).status, 101);
        api.events().hang_up_next(1);
        assert_eq!(
            upgrade("/api/v1/events", t, true).reply,
            Some(Box::new(Reply::HangUp))
        );
        assert_eq!(api.violations(), Vec::<String>::new());
    }

    #[test]
    fn progress_is_taken_only_from_the_sessions_own_profile_and_clamped() {
        for scenario in Scenario::ALL {
            let api = FakeApi::new(*scenario);
            let (access, _) = kept_tokens();
            let t = Some(access.as_str());
            let session = example("PlaybackAnswer")["session_id"]
                .as_str()
                .unwrap()
                .to_owned();
            let path = format!("/api/v1/playback/sessions/{session}/progress");
            let report =
                |token: Option<&str>, body: Value| api.answer(&req("PUT", &path, token, body));
            let at = |ms: u64, state: &str| json!({"position_ms": ms, "state": state});
            // No session yet: the same 404 as for a missing one (or 401 for a bad token).
            let before = report(t, at(754, "playing")).status;
            let start = json!({"file_id": id_of("MediaFile"), "capabilities": {}});
            let started = api.answer(&req("POST", "/api/v1/playback/sessions", t, start));
            if started.status != 201 {
                assert_eq!(api.violations(), Vec::<String>::new(), "{scenario:?}");
                continue;
            }
            assert_eq!(before, 404, "{scenario:?}");
            assert_eq!(report(t, at(754, "playing")).status, 204);
            assert_eq!(
                api.progress(&session),
                Some(SimProgress {
                    position_ms: 754,
                    state: "playing".to_owned()
                })
            );
            // Past the end counts as the end.
            assert_eq!(report(t, at(9_000_000, "paused")).status, 204);
            assert_eq!(
                api.progress(&session).unwrap().position_ms,
                film_length_ms()
            );
            // Another profile is told it doesn't exist, and changes nothing.
            let other = api.other_profile_token();
            let theirs = report(Some(&other), at(1, "playing"));
            assert_eq!(theirs.status, 404);
            assert_eq!(theirs.body.unwrap()["code"], "PLAYBACK.SESSION_NOT_FOUND");
            assert_eq!(api.progress(&session).unwrap().state, "paused");
            // A state the server doesn't take, a missing field, no token.
            assert_eq!(report(t, at(1, "stopped")).status, 400);
            assert_eq!(report(t, json!({"state": "playing"})).status, 400);
            assert_eq!(report(None, at(1, "playing")).status, 401);
            // Once stopped, the session is gone.
            let stop = format!("/api/v1/playback/sessions/{session}");
            assert_eq!(
                api.answer(&req("DELETE", &stop, t, Value::Null)).status,
                204
            );
            assert_eq!(report(t, at(1, "playing")).status, 404);
            assert_eq!(api.progress(&session), None);
            assert_eq!(api.violations(), Vec::<String>::new(), "{scenario:?}");
        }
    }

    #[test]
    fn names_round_trip() {
        for s in Scenario::ALL {
            assert_eq!(Scenario::from_name(s.name()), Some(*s));
        }
        assert_eq!(Scenario::from_name("nope"), None);
    }

    #[test]
    fn every_covered_operation_is_in_the_spec() {
        for id in COVERED {
            assert!(Spec::embedded().operation(id).is_some(), "{id}");
        }
    }

    fn sync_event(device: u64, seq: u64, profile: u64) -> Value {
        json!({"device_id": device, "seq": seq, "time": {"wall_ms": 1_000, "counter": 0},
               "profile_sync_id": profile, "kind": "progress", "item_id": "film",
               "position_secs": seq})
    }

    #[test]
    fn sync_stores_once_pages_by_cursor_and_refuses_numbers_it_didnt_give() {
        let api = FakeApi::new(Scenario::SignedIn);
        let (access, _) = kept_tokens();
        let t = Some(access.as_str());
        let who = kept_who();
        let (me, profile) = (who.devices[0], who.profile);
        let push = |events: Vec<Value>| {
            api.answer(&req(
                "POST",
                "/api/v1/sync/events",
                t,
                json!({ "events": events }),
            ))
        };
        let pushed = push((0..3).map(|s| sync_event(me, s, profile)).collect());
        assert_eq!(pushed.status, 200);
        assert_eq!(
            pushed.body.unwrap()["acknowledged"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        // A retry is acknowledged and stored once; a far-future time is re-timed.
        let mut ahead = sync_event(me, 3, profile);
        ahead["time"]["wall_ms"] = json!(u64::MAX >> 12);
        let again = push(vec![sync_event(me, 0, profile), ahead]);
        let acks = again.body.unwrap()["acknowledged"].clone();
        assert_eq!(acks[0]["time"]["wall_ms"], 1_000);
        assert!(acks[1]["time"]["wall_ms"].as_u64().unwrap() <= now_ms());
        assert_eq!(api.sync_log().len(), 4);

        let refused = push(vec![sync_event(me + 50, 0, profile)]);
        assert_eq!(refused.status, 403);
        assert_eq!(refused.body.unwrap()["code"], "SYNC.WRONG_DEVICE");
        let refused = push(vec![sync_event(me, 9, profile + 1)]);
        assert_eq!(refused.body.unwrap()["code"], "SYNC.WRONG_PROFILE");
        assert_eq!(api.sync_log().len(), 4, "a refused batch stores nothing");

        // A new number is this token's from then on, and the session lists it.
        let fresh = api.answer(&req("POST", "/api/v1/sync/device-ids", t, Value::Null));
        assert_eq!(fresh.status, 201);
        let fresh = fresh.body.unwrap()["sync_device_id"].as_u64().unwrap();
        assert_eq!(push(vec![sync_event(fresh, 0, profile)]).status, 200);
        let session = api.answer(&req("GET", "/api/v1/auth/session", t, Value::Null));
        assert_eq!(session.body.unwrap()["sync_device_ids"], json!([me, fresh]));

        let pull = |query: &str| {
            let a = api.answer(&req(
                "GET",
                &format!("/api/v1/sync/events{query}"),
                t,
                Value::Null,
            ));
            (a.status, a.body.unwrap())
        };
        let (_, first) = pull("?limit=2");
        assert_eq!(first["events"].as_array().unwrap().len(), 2);
        assert_eq!(first["next_cursor"], "2");
        let (_, rest) = pull("?cursor=2&limit=200");
        assert_eq!(rest["events"].as_array().unwrap().len(), 3);
        assert_eq!(rest["next_cursor"], "5");
        let (_, done) = pull("?cursor=5");
        assert!(done["events"].as_array().unwrap().is_empty());
        assert_eq!(done["next_cursor"], "5");
        assert_eq!(pull("?limit=0").0, 400);
        assert_eq!(pull("?cursor=abc").0, 400);
        assert_eq!(api.violations(), Vec::<String>::new());
    }
}
