//! Silent refresh and the host's secure storage (CORE-024), through the facade, against the
//! shared fake server. An expired access token refreshes by itself, once for many calls; after
//! a restart the refresh token in secure storage signs the device in again; a refused refresh
//! signs the device out cleanly with `CORE.SIGN_IN_ENDED`; and no token reaches a file, the
//! browser's store or the core's log.

mod common;

use common::*;
use core_api::{
    Action, ChannelSettings, Core, CoreConfig, CoreError, EventChannelState, KvStart, KvStore,
    REFRESH_TOKEN_KEY, ScreenId, SecureStore, ViewState, open_event_channel,
};
use core_api_client::generated::{PasswordSignIn, TokenSet};
use core_api_client::{ApiClient, PlainHttp};
use core_sim_server::{Conditions, Scenario, SimServer};
use std::collections::BTreeMap;
use std::sync::{Arc, Barrier, Mutex};
use std::time::Duration;

/// The Keychain, as a map, writing down every call.
#[derive(Default)]
struct Keychain {
    entries: Mutex<BTreeMap<String, String>>,
    deleted: Mutex<Vec<String>>,
    /// When set, `set` fails, as a locked keychain does.
    locked: std::sync::atomic::AtomicBool,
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
        if self.locked.load(std::sync::atomic::Ordering::SeqCst) {
            return false;
        }
        self.entries.lock().unwrap().insert(key, value);
        true
    }

    fn delete(&self, key: String) {
        self.entries.lock().unwrap().remove(&key);
        self.deleted.lock().unwrap().push(key);
    }
}

/// A fresh sign-in's token pair: the fake gives each one its own device.
fn sign_in(sim: &SimServer) -> TokenSet {
    ApiClient::new(sim.url(), PlainHttp::default())
        .sign_in_with_password(&PasswordSignIn {
            username: "sam".to_owned(),
            password: "a long passphrase here".to_owned(),
            device_name: "test".to_owned(),
            platform: "test".to_owned(),
            profile_id: None,
        })
        .unwrap()
}

fn signed_in(core: &Core, sim: &SimServer, tokens: &TokenSet) {
    core.dispatch(Action::SignedIn {
        server_url: sim.url().to_owned(),
        access_token: tokens.access_token.clone(),
        refresh_token: tokens.refresh_token.clone().unwrap(),
    });
}

/// A device with the Keychain given, signed in to the fake.
fn phone(sim: &SimServer) -> (Core, Arc<Keychain>, TokenSet) {
    let core = device("phone");
    let keychain = Arc::new(Keychain::default());
    core.use_secure_store(Arc::clone(&keychain) as Arc<dyn SecureStore>);
    let tokens = sign_in(sim);
    signed_in(&core, sim, &tokens);
    (core, keychain, tokens)
}

fn requests(sim: &SimServer, method: &str, target: &str) -> usize {
    sim.seen()
        .iter()
        .filter(|s| s.method == method && s.target.starts_with(target))
        .count()
}

fn refreshes(sim: &SimServer) -> usize {
    requests(sim, "POST", "/api/v1/auth/refresh")
}

fn problem_text(core: &Core) -> String {
    match status(core).1 {
        Some(CoreError::Failed { user_text, .. }) => user_text,
        None => String::new(),
    }
}

#[test]
fn an_expired_token_refreshes_silently_and_the_new_refresh_token_goes_to_secure_storage() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let (phone, keychain, tokens) = phone(&sim);
    assert_eq!(keychain.refresh_token(), tokens.refresh_token);
    progress(&phone, "film", 30);
    phone.dispatch(Action::SyncNow);
    assert_eq!(status(&phone), (0, None));
    assert_eq!(refreshes(&sim), 0, "nothing to refresh yet");

    sim.api.expire_access_tokens();
    progress(&phone, "film", 60);
    phone.dispatch(Action::SyncNow);
    assert_eq!(status(&phone), (0, None), "{}", problem_text(&phone));
    assert_eq!(refreshes(&sim), 1);
    assert_eq!(
        sim.api.sync_log().len(),
        2,
        "both changes reached the server"
    );
    let kept = keychain.refresh_token().unwrap();
    assert_ne!(
        Some(kept),
        tokens.refresh_token,
        "the used one was replaced"
    );
    assert_eq!(
        requests(&sim, "POST", "/api/v1/sync/device-ids"),
        1,
        "the refresh kept the device's number"
    );
    // The next round needs no refresh.
    phone.dispatch(Action::SyncNow);
    assert_eq!(refreshes(&sim), 1);
    assert!(sim.violations().is_empty(), "{:?}", sim.violations());
}

#[test]
fn many_calls_at_the_same_moment_cause_one_refresh() {
    const CALLS: usize = 8;
    let sim = SimServer::start(
        Scenario::SignedIn,
        Conditions::none().with_latency(Duration::from_millis(20), Duration::ZERO),
    );
    let (phone, _, _) = phone(&sim);
    let phone = Arc::new(phone);
    progress(&phone, "film", 30);
    phone.dispatch(Action::SyncNow);
    sim.api.expire_access_tokens();

    // The event channel opens with the expired token on its own thread, while every caller
    // syncs at once.
    let settings = ChannelSettings {
        poll: Duration::from_millis(20),
        ..ChannelSettings::default()
    };
    let start = Arc::new(Barrier::new(CALLS + 1));
    let callers: Vec<_> = (0..CALLS)
        .map(|n| {
            let phone = Arc::clone(&phone);
            let start = Arc::clone(&start);
            std::thread::spawn(move || {
                start.wait();
                progress(&phone, &format!("film-{n}"), 10);
                phone.dispatch(Action::SyncNow);
            })
        })
        .collect();
    start.wait();
    let channel = open_event_channel(Arc::clone(&phone), settings, Arc::new(|| {})).unwrap();
    for caller in callers {
        caller.join().unwrap();
    }
    let live = || match phone.snapshot(ScreenId::LiveEvents) {
        ViewState::LiveEvents { channel, .. } => channel,
        other => panic!("wrong screen: {other:?}"),
    };
    assert!(
        wait_until(|| live() == EventChannelState::Connected),
        "the channel refreshed too: {:?}",
        live()
    );
    assert_eq!(status(&phone), (0, None), "{}", problem_text(&phone));
    assert_eq!(
        refreshes(&sim),
        1,
        "one refresh for every caller and the channel"
    );
    channel.close();
    assert!(sim.violations().is_empty(), "{:?}", sim.violations());
}

#[test]
fn after_a_restart_the_kept_refresh_token_signs_the_device_in_again() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let dir = TempDir::new("refresh-restart");
    let keychain = Arc::new(Keychain::default());
    let tokens = sign_in(&sim);
    {
        let phone = device_in("phone", &dir.0);
        phone.use_secure_store(Arc::clone(&keychain) as Arc<dyn SecureStore>);
        signed_in(&phone, &sim, &tokens);
        progress(&phone, "film", 30);
        phone.dispatch(Action::SyncNow);
        assert_eq!(status(&phone), (0, None));
    }
    // Restarted, a day later: the access token is gone with the app, and has run out anyway.
    sim.api.expire_access_tokens();
    let phone = device_in("phone", &dir.0);
    phone.use_secure_store(Arc::clone(&keychain) as Arc<dyn SecureStore>);
    phone.dispatch(Action::ResumeSignIn {
        server_url: sim.url().to_owned(),
    });
    progress(&phone, "film", 90);
    phone.dispatch(Action::SyncNow);
    assert_eq!(status(&phone), (0, None), "{}", problem_text(&phone));
    assert_eq!(refreshes(&sim), 1);
    assert_eq!(
        requests(&sim, "POST", "/api/v1/sync/device-ids"),
        1,
        "the same device, with its saved number"
    );
    assert_eq!(sim.api.sync_log().len(), 2);
}

#[test]
fn a_refused_refresh_signs_the_device_out_cleanly_with_a_catalogued_error() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let dir = TempDir::new("refresh-refused");
    let keychain = Arc::new(Keychain::default());
    let phone = device_in("phone", &dir.0);
    phone.use_secure_store(Arc::clone(&keychain) as Arc<dyn SecureStore>);
    let tokens = sign_in(&sim);
    signed_in(&phone, &sim, &tokens);
    progress(&phone, "film", 30);
    phone.dispatch(Action::SyncNow);

    // An admin signed the device out: the access token runs out and the refresh is refused.
    sim.api.expire_access_tokens();
    sim.api.revoke_refresh_tokens();
    progress(&phone, "film", 60);
    phone.dispatch(Action::SyncNow);

    assert_eq!(problem_code(&phone), Some("CORE.SIGN_IN_ENDED"));
    let Some(CoreError::Failed { fix, .. }) = status(&phone).1 else {
        panic!("a problem shows");
    };
    assert_eq!(fix, Some(core_api::FixAction::SignIn));
    let text = problem_text(&phone);
    assert!(text.contains("AUTH.TOKEN_REVOKED"), "{text}");
    assert!(text.contains("1 change"), "{text}");
    assert_eq!(
        refreshes(&sim),
        1,
        "a refused refresh token is never sent again"
    );
    // Signed out as `ForgetServer` does: the refresh token deleted, the server and its
    // history forgotten, and nothing more sent.
    assert_eq!(keychain.refresh_token(), None);
    assert_eq!(*keychain.deleted.lock().unwrap(), [REFRESH_TOKEN_KEY]);
    assert_eq!(status(&phone).0, 0);
    assert!(
        requests(&sim, "POST", "/api/v1/auth/sign-out") == 0,
        "the server has ended it already"
    );
    let before = sim.seen().len();
    phone.dispatch(Action::SyncNow);
    assert_eq!(sim.seen().len(), before, "no server named any more");
    assert_eq!(problem_code(&phone), Some("API.NOT_SIGNED_IN"));

    // Signing in again, to the same server, is accepted and syncs.
    let again = sign_in(&sim);
    signed_in(&phone, &sim, &again);
    progress(&phone, "film", 90);
    phone.dispatch(Action::SyncNow);
    assert_eq!(status(&phone), (0, None), "{}", problem_text(&phone));
    assert_eq!(keychain.refresh_token(), again.refresh_token);
}

#[test]
fn a_refresh_refused_on_the_event_channels_thread_signs_out_at_the_next_call() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let (phone, keychain, _) = phone(&sim);
    let phone = Arc::new(phone);
    sim.api.expire_access_tokens();
    sim.api.revoke_refresh_tokens();
    let settings = ChannelSettings {
        poll: Duration::from_millis(20),
        ..ChannelSettings::default()
    };
    let channel = open_event_channel(Arc::clone(&phone), settings, Arc::new(|| {})).unwrap();
    let live = || match phone.snapshot(ScreenId::LiveEvents) {
        ViewState::LiveEvents { channel, .. } => channel,
        other => panic!("wrong screen: {other:?}"),
    };
    assert!(wait_until(|| live() == EventChannelState::NotSignedIn));
    assert_eq!(refreshes(&sim), 1);
    progress(&phone, "film", 30);
    assert_eq!(problem_code(&phone), Some("CORE.SIGN_IN_ENDED"));
    assert_eq!(keychain.refresh_token(), None);
    channel.close();
}

#[test]
fn a_refresh_token_the_keychain_wont_keep_shows_and_the_sync_goes_on() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let (phone, keychain, tokens) = phone(&sim);
    keychain
        .locked
        .store(true, std::sync::atomic::Ordering::SeqCst);
    sim.api.expire_access_tokens();
    progress(&phone, "film", 30);
    phone.dispatch(Action::SyncNow);
    assert_eq!(problem_code(&phone), Some("CORE.STORE_FAILED"));
    assert!(
        problem_text(&phone).contains("sign in again"),
        "{}",
        problem_text(&phone)
    );
    assert_eq!(
        sim.api.sync_log().len(),
        1,
        "the change still reached the server"
    );
    // The used refresh token is never sent again: the new one is held in memory.
    assert_eq!(keychain.refresh_token(), tokens.refresh_token);
    // The keychain opens again: the next refresh uses the one from memory, and keeps its own.
    keychain
        .locked
        .store(false, std::sync::atomic::Ordering::SeqCst);
    sim.api.expire_access_tokens();
    phone.dispatch(Action::SyncNow);
    assert_eq!(refreshes(&sim), 2);
    assert_eq!(status(&phone), (0, None), "{}", problem_text(&phone));
    let kept = keychain.refresh_token();
    assert!(kept.is_some() && kept != tokens.refresh_token);
}

#[test]
fn signing_out_deletes_the_refresh_token_from_secure_storage() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let (phone, keychain, tokens) = phone(&sim);
    phone.dispatch(Action::SyncNow);
    phone.dispatch(Action::SignOut {
        forget_unsent: false,
    });
    assert_eq!(keychain.refresh_token(), None);
    assert_eq!(*keychain.deleted.lock().unwrap(), [REFRESH_TOKEN_KEY]);
    let refused = ApiClient::new(sim.url(), PlainHttp::default())
        .refresh(tokens.refresh_token.as_deref().unwrap());
    assert!(refused.is_err(), "and the server refuses it");
}

#[test]
fn a_secure_store_given_late_takes_the_refresh_token_from_memory() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let phone = device("phone");
    let tokens = sign_in(&sim);
    signed_in(&phone, &sim, &tokens);
    let keychain = Arc::new(Keychain::default());
    phone.use_secure_store(Arc::clone(&keychain) as Arc<dyn SecureStore>);
    assert_eq!(keychain.refresh_token(), tokens.refresh_token);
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
fn no_token_reaches_a_file_the_sqlite_store_or_the_log() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let dir = TempDir::new("refresh-no-files");
    let keychain = Arc::new(Keychain::default());
    let phone = device_in("phone", &dir.0);
    phone.use_secure_store(Arc::clone(&keychain) as Arc<dyn SecureStore>);
    // Tokens with no `mpa_` or `mpr_` prefix, so the log ring's own pattern can't be what
    // hides them: the facade must blank them by value.
    let access = "plain-access-token-4b2c9e".to_owned();
    let refresh = "plain-refresh-token-8d3f1a".to_owned();
    phone.dispatch(Action::SignedIn {
        server_url: sim.url().to_owned(),
        access_token: access.clone(),
        refresh_token: refresh.clone(),
    });
    // The fake doesn't know them: the round fails, and its problem goes to the log.
    progress(&phone, "film", 30);
    phone.dispatch(Action::SyncNow);
    // Then a real pair, expired and refreshed, so a new pair is made too.
    let tokens = sign_in(&sim);
    signed_in(&phone, &sim, &tokens);
    phone.dispatch(Action::SyncNow);
    sim.api.expire_access_tokens();
    progress(&phone, "film", 60);
    phone.dispatch(Action::SyncNow);
    assert_eq!(status(&phone), (0, None), "{}", problem_text(&phone));
    assert_eq!(refreshes(&sim), 1);
    let fresh_refresh = keychain.refresh_token().unwrap();
    let fresh_access = sim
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
    assert_ne!(fresh_access, tokens.access_token);

    let bytes = written(&phone, &dir.0);
    assert!(!bytes.is_empty());
    for token in [
        access.as_str(),
        refresh.as_str(),
        tokens.access_token.as_str(),
        tokens.refresh_token.as_deref().unwrap(),
        fresh_access.as_str(),
        fresh_refresh.as_str(),
    ] {
        assert!(!holds(&bytes, token), "{token} was written");
    }
    // And a log line the host restores that quotes a refresh token is blanked on the way out.
    let mut ring = core_diagnostics::LogRing::default();
    ring.push(core_diagnostics::LogEntry::new(
        core_api::TimeSource::now_ms(&SystemClock),
        core_diagnostics::Level::Warn,
        "host",
        &format!("an old line that quoted {refresh} and {fresh_refresh}"),
    ));
    phone.restore_logs(ring.to_json_lines());
    let log = phone.logs_json_lines();
    assert!(log.contains("an old line that quoted"), "{log}");
    assert!(!log.contains(&refresh), "{log}");
    assert!(!log.contains(&fresh_refresh), "{log}");
}

#[test]
fn no_token_reaches_the_browsers_store() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let config = CoreConfig {
        install_id: "browser".to_owned(),
        profile_id: "profile".to_owned(),
        app_version: "0.0.1".to_owned(),
        surface: "web".to_owned(),
    };
    let start = KvStart::Saved(KvStore::load(BTreeMap::new()).unwrap());
    let tab = Core::start_on_kv(config, Box::new(SystemClock), start).unwrap();
    let keychain = Arc::new(Keychain::default());
    tab.use_secure_store(Arc::clone(&keychain) as Arc<dyn SecureStore>);
    let mut written = BTreeMap::new();
    let mut take = |tab: &Core| {
        for (key, value) in tab.take_kv_writes().entries {
            written.insert(key, value.unwrap_or_default());
        }
    };
    let tokens = sign_in(&sim);
    signed_in(&tab, &sim, &tokens);
    take(&tab);
    progress(&tab, "film", 30);
    tab.dispatch(Action::SyncNow);
    take(&tab);
    sim.api.expire_access_tokens();
    progress(&tab, "film", 60);
    tab.dispatch(Action::SyncNow);
    take(&tab);
    assert_eq!(status(&tab), (0, None), "{}", problem_text(&tab));
    assert_eq!(refreshes(&sim), 1);
    assert!(!written.is_empty(), "the store was written");
    let all: String = written.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
    let fresh_refresh = keychain.refresh_token().unwrap();
    for token in [
        tokens.access_token.as_str(),
        tokens.refresh_token.as_deref().unwrap(),
        fresh_refresh.as_str(),
    ] {
        assert!(!all.contains(token), "{token} reached the browser's store");
    }
    // Nor the mark every token the fake makes carries.
    assert!(!all.contains("mpa_") && !all.contains("mpr_"), "{all}");
}
