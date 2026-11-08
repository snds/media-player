//! The facade against the real server binary (CORE-159): two devices sync watch state through a
//! running `mp-server`, with `Action::SyncNow` and with the core's own event channel. The phone
//! keeps its state in a data folder and restarts part way (CORE-161): its offline change is
//! pushed after the restart, under the same device number.
//!
//! It runs when `MP_SERVER_BIN` names a server build, as the web app's end-to-end tests do:
//!
//! ```text
//! (cd server && cargo build -p mp-server --locked)
//! MP_SERVER_BIN=$PWD/server/target/debug/mp-server cargo test -p core-api --test sync_real_server
//! ```
//!
//! Without it the test says it was skipped and passes, because the core's CI doesn't build the
//! server. `sync_now.rs` runs the same steps against the fake server on every run.
//!
//! The server is started on a temporary data folder and a port the system picks, claimed with
//! the setup code from that folder, as a person setting it up would. Nothing here changes it.

mod common;

use common::*;
use core_api::{
    Action, ChannelSettings, EventChannelState, ScreenId, ViewState, open_event_channel,
};
use core_api_client::generated::PasswordSignIn;
use core_api_client::{ApiClient, HttpRequest, PlainHttp, Transport};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Synthetic test owner. Not a real account anywhere.
const OWNER: (&str, &str) = ("owner", "core sync test passphrase");

struct RealServer {
    child: Child,
    url: String,
    root: PathBuf,
}

impl Drop for RealServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn start() -> Option<RealServer> {
    let Some(bin) = std::env::var_os("MP_SERVER_BIN") else {
        eprintln!("skipped: set MP_SERVER_BIN to an mp-server build to run this test");
        return None;
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("core-sync-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut command = Command::new(&bin);
    // Only this run's settings: none of the caller's MP_SERVER_ variables get through.
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("MP_SERVER_") {
            command.env_remove(name);
        }
    }
    let mut child = command
        .env("MP_SERVER_SERVER__BIND", "127.0.0.1:0")
        .env("MP_SERVER_SERVER__DATA_DIR", root.join("data"))
        .env("MP_SERVER_LOGGING__LEVEL", "warn")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|e| panic!("can't start {}: {e}", bin.to_string_lossy()));
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut url = None;
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(found) = line.strip_prefix("Listening on ") {
                url = Some(found.trim().to_owned());
            }
            if line.starts_with("Setup") {
                let _ = tx.send(url.clone());
            }
        }
    });
    let url = rx
        .recv_timeout(Duration::from_secs(60))
        .ok()
        .flatten()
        .expect("the server printed where it listens within 60 s");
    Some(RealServer { child, url, root })
}

/// Claims the server with its setup code, and returns the owner's access token.
fn claim(server: &RealServer) -> String {
    let code = std::fs::read_to_string(server.root.join("data/setup-code")).unwrap();
    let body = json!({
        "setup_code": code.trim(),
        "username": OWNER.0,
        "password": OWNER.1,
        "device_name": "core sync test",
        "platform": "test",
    });
    let reply = PlainHttp::default()
        .send(&HttpRequest {
            method: "POST",
            url: format!("{}/api/v1/setup/owner", server.url),
            headers: vec![("content-type".to_owned(), "application/json".to_owned())],
            body: Some(body.to_string().into_bytes()),
            timeout: Duration::from_secs(30),
        })
        .unwrap();
    assert_eq!(
        reply.status,
        201,
        "{}",
        String::from_utf8_lossy(&reply.body)
    );
    let tokens: Value = serde_json::from_slice(&reply.body).unwrap();
    tokens["access_token"].as_str().unwrap().to_owned()
}

/// Another device of the same person, signed in with the password.
fn sign_in(server: &RealServer, name: &str) -> String {
    ApiClient::new(&server.url, PlainHttp::default())
        .sign_in_with_password(&PasswordSignIn {
            username: OWNER.0.to_owned(),
            password: OWNER.1.to_owned(),
            device_name: name.to_owned(),
            platform: "test".to_owned(),
            profile_id: None,
        })
        .unwrap()
        .access_token
}

/// The same, keeping the refresh token as an app does.
fn sign_in_keeping_refresh(server: &RealServer, name: &str) -> (String, String) {
    let tokens = ApiClient::new(&server.url, PlainHttp::default())
        .sign_in_with_password(&PasswordSignIn {
            username: OWNER.0.to_owned(),
            password: OWNER.1.to_owned(),
            device_name: name.to_owned(),
            platform: "test".to_owned(),
            profile_id: None,
        })
        .unwrap();
    (
        tokens.access_token,
        tokens.refresh_token.expect("a device gets a refresh token"),
    )
}

/// Sign-out against the real server (CORE-169): unsent changes go first, the server signs the
/// device out so its refresh token stops working, nothing of it stays in the store's files, and
/// another server is accepted afterwards. `sign_out.rs` runs the rest against the fake.
#[test]
fn sign_out_revokes_the_refresh_token_and_frees_the_core_for_another_server() {
    let Some(server) = start() else {
        return;
    };
    let dir = TempDir::new("real-sign-out");
    let phone = device_in("phone", &dir.0);
    claim(&server);
    let (access, refresh) = sign_in_keeping_refresh(&server, "phone");
    use_server(&phone, &server.url, &access);
    progress(&phone, "film", 300);
    phone.dispatch(Action::SyncNow);
    progress(&phone, "film", 450);
    assert_eq!(status(&phone).0, 1, "one change not sent yet");

    phone.dispatch(Action::SignOut {
        forget_unsent: false,
    });
    assert_eq!(status(&phone), (0, None), "signed out");
    assert_eq!(play(&phone, "film").position_secs, 0, "nothing kept here");

    // The change went first: another device of the same person sees it.
    let tv = device("tv");
    use_server(&tv, &server.url, &sign_in(&server, "tv"));
    tv.dispatch(Action::SyncNow);
    assert_eq!(play(&tv, "film").position_secs, 450);

    // The phone's tokens no longer work.
    let client = ApiClient::new(&server.url, PlainHttp::default());
    let refused = client.refresh(&refresh);
    assert!(
        matches!(
            refused,
            Err(core_api_client::ApiError::Problem { status: 401, .. })
        ),
        "the old refresh token is refused: {refused:?}"
    );
    client.set_access_token(Some(access.clone()));
    assert!(client.session().is_err(), "and so is the access token");

    // No token bytes in any file the core keeps.
    for entry in std::fs::read_dir(&dir.0).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap_or_default();
        for secret in [&access, &refresh] {
            assert!(
                !bytes.windows(secret.len()).any(|w| w == secret.as_bytes()),
                "a token is in the files"
            );
        }
    }

    // Another server is accepted.
    let Some(other) = start() else {
        return;
    };
    let other_token = claim(&other);
    use_server(&phone, &other.url, &other_token);
    progress(&phone, "show", 60);
    phone.dispatch(Action::SyncNow);
    assert_eq!(status(&phone), (0, None), "not refused as another server");
    assert_eq!(
        numbers(&other, &other_token).len(),
        2,
        "a fresh number there"
    );
}

/// The sync device numbers the server has given this sign-in, its own first.
fn numbers(server: &RealServer, token: &str) -> Vec<i64> {
    let client = ApiClient::new(&server.url, PlainHttp::default());
    client.set_access_token(Some(token.to_owned()));
    client.session().unwrap().sync_device_ids
}

#[test]
fn two_devices_sync_through_the_real_server() {
    let Some(server) = start() else {
        return;
    };
    // The phone keeps its state in a data folder (CORE-161), and restarts part way.
    let phone_dir = TempDir::new("real-phone");
    let phone = device_in("phone", &phone_dir.0);
    let tv = Arc::new(device("tv"));
    // Written offline, before the phone knows any server.
    progress(&phone, "film", 600);
    phone.dispatch(Action::StartOver {
        item: "film".to_owned(),
    });
    let phone_token = claim(&server);
    use_server(&phone, &server.url, &phone_token);
    use_server(&tv, &server.url, &sign_in(&server, "tv"));

    progress(&phone, "show", 1200);
    phone.dispatch(Action::SetRating {
        item: "show".to_owned(),
        rating: 4,
    });
    phone.dispatch(Action::SyncNow);
    assert_eq!(status(&phone), (0, None), "the server took all four");

    tv.dispatch(Action::SyncNow);
    assert_eq!(status(&tv), (0, None));
    assert_eq!(
        play(&tv, "show"),
        Play {
            position_secs: 1200,
            watched: None,
            rating: Some(4)
        }
    );
    assert_eq!(play(&tv, "film").position_secs, 0, "Start over still holds");
    let taken = numbers(&server, &phone_token);
    assert_eq!(
        taken.len(),
        2,
        "its sign-in's own, and the one it syncs under"
    );

    // The phone watches more offline, and the app closes. After the restart the change is
    // still queued, and it syncs under the same number: no new one is taken.
    progress(&phone, "show", 1300);
    drop(phone);
    let phone = device_in("phone", &phone_dir.0);
    assert_eq!(status(&phone).0, 1, "still queued after the restart");
    assert_eq!(play(&phone, "show").position_secs, 1300);
    use_server(&phone, &server.url, &phone_token);
    phone.dispatch(Action::SyncNow);
    assert_eq!(status(&phone), (0, None));
    assert_eq!(numbers(&server, &phone_token), taken, "no new number");
    tv.dispatch(Action::SyncNow);
    assert_eq!(play(&tv, "show").position_secs, 1300);

    // The TV's own channel: when the phone pushes, the server says so, and the TV pulls.
    let settings = ChannelSettings {
        poll: Duration::from_millis(20),
        ..ChannelSettings::default()
    };
    let channel = open_event_channel(Arc::clone(&tv), settings, Arc::new(|| {})).unwrap();
    let connected = || {
        matches!(
            tv.snapshot(ScreenId::LiveEvents),
            ViewState::LiveEvents {
                channel: EventChannelState::Connected,
                ..
            }
        )
    };
    assert!(wait_until(connected), "the channel opened");
    progress(&phone, "show", 1500);
    phone.dispatch(Action::SyncNow);
    assert!(
        wait_until(|| play(&tv, "show").position_secs == 1500),
        "the TV pulled by itself"
    );

    // And the other way, by hand.
    tv.dispatch(Action::MarkWatched {
        item: "film".to_owned(),
    });
    tv.dispatch(Action::SyncNow);
    phone.dispatch(Action::SyncNow);
    assert_eq!(play(&phone, "film").watched, Some(true));
    assert_eq!(play(&phone, "show").position_secs, 1500);
    channel.close();
}
