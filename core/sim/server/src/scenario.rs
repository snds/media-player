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
    "create_event_ticket",
    "open_event_channel",
    "pull_sync_events",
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
    sessions: BTreeSet<String>,
    answered: u32,
    /// Event channel tickets not used yet, and when each runs out.
    tickets: BTreeMap<String, Instant>,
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
                sessions: BTreeSet::new(),
                answered: 0,
                tickets: BTreeMap::new(),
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
                    // Rotated: the old one can't be used twice.
                    state.tokens.refresh_revoked.insert(token);
                    Answer::ok(200, issue(state))
                } else if state.tokens.refresh_revoked.contains(&token) {
                    Answer::ok(401, revoked(n))
                } else {
                    Answer::ok(401, invalid(n))
                }
            }
            "get_session" => Answer::ok(200, example("Session")),
            "sign_out" => {
                if let Some(token) = bearer(seen) {
                    state.tokens.access_ok.remove(token);
                    state.tokens.access_revoked.insert(token.to_owned());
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
            "pull_sync_events" => Answer::ok(200, example("PullReply")),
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
            "stop_playback_session" => {
                if state.sessions.remove(param("session_id")) {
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
        state.sessions.insert(session);
        Answer {
            status: 201,
            headers: vec![("location", stop)],
            body: Some(answer),
            reply: None,
        }
    }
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

/// A fresh token pair, from the example with new token values.
fn issue(state: &mut State) -> Value {
    state.issued += 1;
    let n = state.issued;
    let mut t = example("TokenSet");
    let access = format!("mpa_sim{n:040}");
    let refresh = format!("mpr_sim{n:040}");
    state.tokens.access_ok.insert(access.clone());
    state.tokens.refresh_ok.insert(refresh.clone());
    t["access_token"] = json!(access);
    t["refresh_token"] = json!(refresh);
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
}
