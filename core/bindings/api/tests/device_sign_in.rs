//! Signing in with a code (CORE-023, RFC 8628), through the facade, against the shared fake
//! server: approval hands the pair to the CORE-024 path, so the refresh token goes only to
//! secure storage; denial, expiry, `DEVICE.SLOW_DOWN`, a cancel mid-poll and a dropped network
//! each end or carry on as the rules say; and no token or device code reaches a file or the log.
//!
//! The fake and the core both use a short "second", so a 5 s interval takes milliseconds.

mod common;

use common::*;
use core_api::{
    Action, Core, DeviceSignInSettings, DeviceSignInState, REFRESH_TOKEN_KEY, ScreenId,
    SecureStore, ViewState, start_device_sign_in,
};
use core_sim_server::{Conditions, Fault, PairingTiming, Scenario, SimServer};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// One of the server's seconds, in these tests.
const SECOND: Duration = Duration::from_millis(20);

#[derive(Default)]
struct Keychain {
    entries: Mutex<BTreeMap<String, String>>,
}

impl Keychain {
    fn refresh_token(&self) -> Option<String> {
        self.entries.lock().unwrap().get(REFRESH_TOKEN_KEY).cloned()
    }
}

impl SecureStore for Keychain {
    fn get(&self, key: String) -> Option<String> {
        self.entries.lock().unwrap().get(&key).cloned()
    }

    fn set(&self, key: String, value: String) -> bool {
        self.entries.lock().unwrap().insert(key, value);
        true
    }

    fn delete(&self, key: String) {
        self.entries.lock().unwrap().remove(&key);
    }
}

fn sim(conditions: Conditions, interval_secs: i64, expires_in_secs: i64) -> SimServer {
    let sim = SimServer::start(Scenario::SignedIn, conditions);
    sim.api.set_pairing_timing(PairingTiming {
        interval_secs,
        expires_in_secs,
        second: SECOND,
    });
    sim
}

fn settings() -> DeviceSignInSettings {
    DeviceSignInSettings {
        second: SECOND,
        max_backoff_secs: 8,
        request_timeout: Duration::from_secs(2),
    }
}

/// A TV with a keychain, and every state its `DeviceSignIn` screen showed, in order, as a
/// host listening for changes would read them.
struct Tv {
    core: Arc<Core>,
    keychain: Arc<Keychain>,
    seen: Arc<Mutex<Vec<DeviceSignInState>>>,
}

impl Tv {
    fn new() -> Tv {
        Tv::on(Arc::new(device("tv")))
    }

    fn on(core: Arc<Core>) -> Tv {
        let keychain = Arc::new(Keychain::default());
        core.use_secure_store(Arc::clone(&keychain) as Arc<dyn SecureStore>);
        Tv {
            core,
            keychain,
            seen: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn start(&self, sim: &SimServer) {
        self.start_with(sim.url(), settings());
    }

    fn start_with(&self, url: &str, settings: DeviceSignInSettings) {
        let core = Arc::downgrade(&self.core);
        let seen = Arc::clone(&self.seen);
        let after = Arc::new(move || {
            let Some(core) = core.upgrade() else { return };
            if core.take_changes().is_empty() {
                return;
            }
            let state = screen(&core).state;
            let mut seen = seen.lock().unwrap();
            if seen.last() != Some(&state) {
                seen.push(state);
            }
        });
        start_device_sign_in(
            &self.core,
            url.to_owned(),
            "Living Room TV".to_owned(),
            settings,
            after,
        );
    }

    fn screen(&self) -> Screen {
        screen(&self.core)
    }

    fn state(&self) -> DeviceSignInState {
        self.screen().state
    }

    fn wait_for(&self, state: DeviceSignInState) -> Screen {
        assert!(
            wait_until(|| self.state() == state),
            "never {state:?}: {:?}, seen {:?}",
            self.screen(),
            self.seen()
        );
        self.screen()
    }

    fn seen(&self) -> Vec<DeviceSignInState> {
        self.seen.lock().unwrap().clone()
    }
}

#[derive(Debug)]
struct Screen {
    state: DeviceSignInState,
    user_code: Option<String>,
    verification_uri: Option<String>,
    verification_uri_complete: Option<String>,
    expires_in_secs: u32,
    seconds_left: u32,
    poll_every_secs: u32,
    problem: Option<&'static str>,
}

fn screen(core: &Core) -> Screen {
    match core.snapshot(ScreenId::DeviceSignIn) {
        ViewState::DeviceSignIn {
            state,
            user_code,
            verification_uri,
            verification_uri_complete,
            expires_in_secs,
            seconds_left,
            poll_every_secs,
            problem,
        } => Screen {
            state,
            user_code,
            verification_uri,
            verification_uri_complete,
            expires_in_secs,
            seconds_left,
            poll_every_secs,
            problem: problem.map(|core_api::CoreError::Failed { code, .. }| {
                core_errors::ErrorCode::from(code).id()
            }),
        },
        other => panic!("wrong screen: {other:?}"),
    }
}

fn polls(sim: &SimServer) -> usize {
    sim.seen()
        .iter()
        .filter(|s| s.method == "POST" && s.target == "/api/v1/device-codes/token")
        .count()
}

fn requests(sim: &SimServer, target: &str) -> usize {
    sim.seen().iter().filter(|s| s.target == target).count()
}

/// The user code the TV shows, once it shows one.
fn shown_code(tv: &Tv) -> String {
    tv.wait_for(DeviceSignInState::Waiting).user_code.unwrap()
}

#[test]
fn an_approved_code_signs_the_tv_in_with_the_refresh_token_only_in_secure_storage() {
    let sim = sim(Conditions::none(), 1, 600);
    let tv = Tv::new();
    assert_eq!(tv.state(), DeviceSignInState::Idle);
    tv.start(&sim);
    let waiting = tv.wait_for(DeviceSignInState::Waiting);
    let code = waiting.user_code.clone().unwrap();
    assert_eq!(code.len(), 9, "{code}");
    assert_eq!(sim.api.user_codes(), std::slice::from_ref(&code));
    let uri = waiting.verification_uri.clone().unwrap();
    assert!(uri.ends_with("/link"), "{uri}");
    assert_eq!(
        waiting.verification_uri_complete.as_deref(),
        Some(format!("{uri}?code={code}").as_str())
    );
    assert_eq!(waiting.expires_in_secs, 600);
    assert!(
        waiting.seconds_left > 550 && waiting.seconds_left <= 600,
        "{waiting:?}"
    );
    assert_eq!(waiting.poll_every_secs, 1);
    let start = sim
        .seen()
        .into_iter()
        .find(|s| s.target == "/api/v1/device-codes")
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&start.body).unwrap();
    assert_eq!(body["device_name"], "Living Room TV");
    assert_eq!(body["platform"], "test", "the core's surface");

    // A few polls while nobody has answered.
    assert!(wait_until(|| polls(&sim) >= 3));
    assert_eq!(tv.state(), DeviceSignInState::Waiting);
    assert!(sim.api.approve_device_code(&code));
    let approved = tv.wait_for(DeviceSignInState::Approved);
    assert_eq!(approved.user_code, None, "the code no longer shows");
    assert_eq!(approved.problem, None);
    let polled = polls(&sim);

    // Signed in through the CORE-024 path: the refresh token in the keychain, and syncing works.
    let kept = tv
        .keychain
        .refresh_token()
        .expect("the refresh token was kept");
    assert!(kept.starts_with("mpr_sim"), "{kept}");
    progress(&tv.core, "film", 30);
    tv.core.dispatch(Action::SyncNow);
    assert_eq!(status(&tv.core), (0, None));
    assert_eq!(sim.api.sync_log().len(), 1);
    std::thread::sleep(SECOND * 5);
    assert_eq!(polls(&sim), polled, "nothing more is asked");
    assert_eq!(
        tv.seen(),
        [
            DeviceSignInState::Starting,
            DeviceSignInState::Waiting,
            DeviceSignInState::Approved
        ]
    );
    assert!(sim.violations().is_empty(), "{:?}", sim.violations());
}

#[test]
fn a_denied_code_ends_with_no_tokens() {
    let sim = sim(Conditions::none(), 1, 600);
    let tv = Tv::new();
    tv.start(&sim);
    let code = shown_code(&tv);
    assert!(sim.api.deny_device_code(&code));
    let denied = tv.wait_for(DeviceSignInState::Denied);
    assert_eq!(denied.problem, Some("DEVICE.ACCESS_DENIED"));
    assert_eq!(denied.user_code, None);
    assert_eq!(tv.keychain.refresh_token(), None);
    let polled = polls(&sim);
    std::thread::sleep(SECOND * 5);
    assert_eq!(polls(&sim), polled, "nothing more is asked");
    tv.core.dispatch(Action::SyncNow);
    assert_eq!(problem_code(&tv.core), Some("API.NOT_SIGNED_IN"));
}

#[test]
fn a_code_that_runs_out_ends_as_expired_by_the_servers_word_or_the_cores_own_count() {
    // The server says so.
    let sim1 = sim(Conditions::none(), 1, 600);
    let tv = Tv::new();
    tv.start(&sim1);
    shown_code(&tv);
    sim1.api.expire_device_codes();
    let expired = tv.wait_for(DeviceSignInState::Expired);
    assert_eq!(expired.problem, Some("DEVICE.CODE_EXPIRED"));
    assert_eq!(expired.seconds_left, 0);

    // The core's own count, with the server saying nothing at all: every poll is dropped.
    // 30 s of life (600 ms here), so a slow test machine still gets a poll in before the end:
    // with 8 s, a poll thread woken late on a busy CI runner saw the code run out before it
    // ever asked, so there was no NetworkTrouble to see.
    let sim2 = sim(
        (2..200).fold(Conditions::none(), |c, n| c.with_scripted(n, Fault::Drop)),
        1,
        30,
    );
    let tv = Tv::new();
    tv.start(&sim2);
    shown_code(&tv);
    // Waits for each state as it comes, not for a fixed time. `seen` is written as each change
    // happens, so the short NetworkTrouble spell can't be missed between two looks.
    assert!(
        wait_until(|| tv.seen().contains(&DeviceSignInState::NetworkTrouble)),
        "never NetworkTrouble: seen {:?}",
        tv.seen()
    );
    let expired = tv.wait_for(DeviceSignInState::Expired);
    assert_eq!(expired.problem, Some("DEVICE.CODE_EXPIRED"));
    let polled = polls(&sim2);
    // Tries 1 s in, then 2, 4, 8 and 8 apart (8 is the most): at 1, 3, 7, 15 and 23 s. The last
    // wait stops at the code's end, and waking a moment early can bring one more try. A slow
    // machine only asks later, so never more than 6.
    assert!(polled <= 6, "{polled} polls");
    std::thread::sleep(SECOND * 10);
    assert_eq!(polls(&sim2), polled, "nothing more is asked");
}

#[test]
fn slow_down_adds_five_seconds_for_the_rest_of_the_code() {
    let sim = sim(Conditions::none(), 1, 600);
    let tv = Tv::new();
    tv.start(&sim);
    let code = shown_code(&tv);
    assert!(wait_until(|| polls(&sim) >= 1));
    sim.api.slow_down_next(1);
    assert!(
        wait_until(|| tv.screen().poll_every_secs == 6),
        "{:?}",
        tv.screen()
    );
    // The fake answers `DEVICE.SLOW_DOWN` again to any poll sooner than 6 s, and the interval
    // would grow to 11. It stays at 6, so the core waits.
    let at = polls(&sim);
    assert!(wait_until(|| polls(&sim) >= at + 3));
    assert_eq!(tv.screen().poll_every_secs, 6, "{:?}", tv.screen());
    assert_eq!(tv.state(), DeviceSignInState::Waiting);
    // About one poll per 6 s now: 30 s gives 5 or so (fewer on a slow machine), where 1 s
    // would give 30.
    let before = polls(&sim);
    std::thread::sleep(SECOND * 30);
    let asked = polls(&sim) - before;
    assert!((1..=7).contains(&asked), "{asked} polls in 30 s");
    assert!(sim.api.approve_device_code(&code));
    tv.wait_for(DeviceSignInState::Approved);
    assert!(sim.violations().is_empty(), "{:?}", sim.violations());
}

#[test]
fn a_cancel_while_waiting_stops_at_once_and_sends_nothing_more() {
    let sim = sim(Conditions::none(), 1, 600);
    let tv = Tv::new();
    tv.start(&sim);
    shown_code(&tv);
    assert!(wait_until(|| polls(&sim) >= 2));
    tv.core.cancel_device_sign_in();
    let cancelled = tv.screen();
    assert_eq!(cancelled.state, DeviceSignInState::Cancelled, "at once");
    assert_eq!(cancelled.user_code, None);
    // A poll that had already left may still arrive; after that, nothing.
    std::thread::sleep(SECOND * 2);
    let polled = polls(&sim);
    std::thread::sleep(SECOND * 10);
    assert_eq!(polls(&sim), polled);
    assert_eq!(tv.state(), DeviceSignInState::Cancelled);
}

#[test]
fn tokens_that_arrive_after_a_cancel_are_never_used_and_are_signed_out_on_the_server() {
    // Each answer takes 200 ms, so a cancel lands while an approval is on its way.
    let sim = sim(
        Conditions::none().with_latency(Duration::from_millis(200), Duration::ZERO),
        1,
        600,
    );
    let tv = Tv::new();
    tv.start(&sim);
    let code = shown_code(&tv);
    assert!(sim.api.approve_device_code(&code));
    let at = polls(&sim);
    // The next poll reaches the fake after the approval, so its answer carries the tokens.
    assert!(wait_until(|| polls(&sim) > at));
    tv.core.cancel_device_sign_in();
    assert_eq!(tv.state(), DeviceSignInState::Cancelled);
    assert!(
        wait_until(|| requests(&sim, "/api/v1/auth/sign-out") == 1),
        "the unused pair was signed out on the server"
    );
    assert_eq!(tv.state(), DeviceSignInState::Cancelled);
    assert_eq!(tv.keychain.refresh_token(), None, "never kept");
    tv.core.dispatch(Action::SyncNow);
    assert_eq!(problem_code(&tv.core), Some("API.NOT_SIGNED_IN"));
}

#[test]
fn a_dropped_network_shows_trouble_retries_with_longer_waits_and_recovers() {
    // Request 0 starts; 1 is a poll; 2, 3 and 4 get no answer; 5 on are answered again.
    let conditions = Conditions::none()
        .with_scripted(2, Fault::Drop)
        .with_scripted(3, Fault::Drop)
        .with_scripted(4, Fault::Drop);
    let sim = sim(conditions, 1, 600);
    let tv = Tv::new();
    tv.start(&sim);
    let code = shown_code(&tv);
    let trouble = tv.wait_for(DeviceSignInState::NetworkTrouble);
    assert!(
        matches!(
            trouble.problem,
            Some("NET.CONNECTION_BROKEN" | "NET.SERVER_UNREACHABLE" | "NET.TIMED_OUT")
        ),
        "{trouble:?}"
    );
    assert_eq!(
        trouble.user_code.as_deref(),
        Some(code.as_str()),
        "the code still shows"
    );
    assert!(trouble.poll_every_secs >= 2, "the wait grows: {trouble:?}");
    let back = tv.wait_for(DeviceSignInState::Waiting);
    assert_eq!(back.poll_every_secs, 1, "back to the server's interval");
    assert_eq!(back.problem, None);
    assert!(sim.api.approve_device_code(&code));
    tv.wait_for(DeviceSignInState::Approved);
    assert_eq!(
        tv.seen(),
        [
            DeviceSignInState::Starting,
            DeviceSignInState::Waiting,
            DeviceSignInState::NetworkTrouble,
            DeviceSignInState::Waiting,
            DeviceSignInState::Approved,
        ]
    );
    assert!(tv.keychain.refresh_token().is_some());
}

#[test]
fn a_start_with_no_server_fails_and_says_why() {
    let tv = Tv::new();
    tv.start_with(&core_sim_server::closed_address(), settings());
    let failed = tv.wait_for(DeviceSignInState::Failed);
    assert_eq!(failed.problem, Some("NET.SERVER_UNREACHABLE"));
    assert_eq!(failed.user_code, None);
}

#[test]
fn starting_again_replaces_the_first_and_only_one_polls() {
    let sim = sim(Conditions::none(), 1, 600);
    let tv = Tv::new();
    tv.start(&sim);
    let first = shown_code(&tv);
    tv.start(&sim);
    assert!(wait_until(|| tv
        .screen()
        .user_code
        .as_deref()
        .is_some_and(|c| c != first)));
    let second = tv.screen().user_code.unwrap();
    // The first code is never asked about again.
    std::thread::sleep(SECOND * 3);
    let device_codes: Vec<String> = sim
        .seen()
        .iter()
        .filter(|s| s.target == "/api/v1/device-codes/token")
        .map(|s| String::from_utf8_lossy(&s.body).into_owned())
        .collect();
    let last_few = &device_codes[device_codes.len().saturating_sub(3)..];
    assert!(
        last_few.windows(2).all(|w| w[0] == w[1]),
        "only the second code is polled: {last_few:?}"
    );
    // Approving the first does nothing; approving the second signs in.
    assert!(sim.api.approve_device_code(&first));
    std::thread::sleep(SECOND * 3);
    assert_eq!(tv.state(), DeviceSignInState::Waiting);
    assert!(sim.api.approve_device_code(&second));
    tv.wait_for(DeviceSignInState::Approved);
}

#[test]
fn signing_out_cancels_a_sign_in_still_waiting() {
    let sim = sim(Conditions::none(), 1, 600);
    let tv = Tv::new();
    tv.start(&sim);
    shown_code(&tv);
    tv.core.dispatch(Action::ForgetServer);
    assert_eq!(tv.state(), DeviceSignInState::Cancelled);
}

#[test]
fn an_approval_for_another_server_than_the_one_the_tv_syncs_with_is_not_used() {
    let home = SimServer::start(Scenario::SignedIn, Conditions::none());
    let other = sim(Conditions::none(), 1, 600);
    let tv = Tv::new();
    // Already syncing with `home`.
    let (access, _) = core_sim_server::kept_tokens();
    use_server(&tv.core, home.url(), &access);
    progress(&tv.core, "film", 30);
    tv.core.dispatch(Action::SyncNow);
    assert_eq!(status(&tv.core), (0, None));

    tv.start(&other);
    let code = shown_code(&tv);
    assert!(other.api.approve_device_code(&code));
    let failed = tv.wait_for(DeviceSignInState::Failed);
    assert_eq!(failed.problem, Some("CORE.BAD_REQUEST"));
    assert!(
        wait_until(|| requests(&other, "/api/v1/auth/sign-out") == 1),
        "the unused pair was signed out on that server"
    );
    assert_eq!(tv.keychain.refresh_token(), None);
}

/// Everything a device wrote where a token must never go: every file in its data folder, and
/// its log as the host keeps it.
fn written(core: &Core, dir: &std::path::Path) -> Vec<u8> {
    let mut bytes = core.logs_json_lines().into_bytes();
    for entry in std::fs::read_dir(dir).unwrap() {
        bytes.extend(std::fs::read(entry.unwrap().path()).unwrap_or_default());
    }
    bytes
}

fn holds(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|w| w == needle.as_bytes())
}

#[test]
fn no_token_or_device_code_reaches_a_file_the_store_or_the_log() {
    let sim = sim(Conditions::none().with_scripted(2, Fault::Drop), 1, 600);
    // No `mpd_` mark, so the log ring's own pattern can't be what hides it.
    sim.api.use_plain_device_codes();
    let dir = TempDir::new("device-sign-in");
    let tv = Tv::on(Arc::new(device_in("tv", &dir.0)));
    tv.start(&sim);
    let code = shown_code(&tv);
    tv.wait_for(DeviceSignInState::NetworkTrouble);
    tv.wait_for(DeviceSignInState::Waiting);
    assert!(sim.api.approve_device_code(&code));
    tv.wait_for(DeviceSignInState::Approved);
    progress(&tv.core, "film", 30);
    tv.core.dispatch(Action::SyncNow);
    assert_eq!(status(&tv.core), (0, None));

    let device_code = sim
        .seen()
        .iter()
        .find(|s| s.target == "/api/v1/device-codes/token")
        .map(|s| {
            let body: serde_json::Value = serde_json::from_slice(&s.body).unwrap();
            body["device_code"].as_str().unwrap().to_owned()
        })
        .unwrap();
    let refresh = tv.keychain.refresh_token().unwrap();
    let access = sim
        .seen()
        .iter()
        .rev()
        .find_map(|s| {
            s.headers
                .iter()
                .find(|(n, _)| n == "authorization")
                .map(|(_, v)| v.trim_start_matches("Bearer ").to_owned())
        })
        .unwrap();
    let bytes = written(&tv.core, &dir.0);
    let log = tv.core.logs_json_lines();
    assert!(log.contains("Sign-in with a code: approved"), "{log}");
    for secret in [device_code.as_str(), refresh.as_str(), access.as_str()] {
        assert!(!holds(&bytes, secret), "{secret} was written");
    }
    // The keychain holds the refresh token and nothing else.
    assert_eq!(
        tv.keychain
            .entries
            .lock()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        [REFRESH_TOKEN_KEY]
    );
    // The device code is blanked by value too, not only by its `mpd_` shape: a line the host
    // restores that quotes it comes back without it.
    let mut ring = core_diagnostics::LogRing::default();
    ring.push(core_diagnostics::LogEntry::new(
        core_api::TimeSource::now_ms(&SystemClock),
        core_diagnostics::Level::Warn,
        "host",
        &format!("an old line that quoted {device_code}"),
    ));
    tv.core.restore_logs(ring.to_json_lines());
    let log = tv.core.logs_json_lines();
    assert!(log.contains("an old line that quoted"), "{log}");
    assert!(!log.contains(&device_code), "{log}");
}
