//! Live progress against the real server binary (SRV-292): the host starts a playback session,
//! names it to the core with `Action::ServerSession`, and the player's state and position show
//! in the admins' list of sessions, read back as the owner.
//!
//! It runs when `MP_SERVER_BIN` names a server build and `MP_TEST_FFMPEG` names an FFmpeg with
//! its ffprobe beside it (the server reads the film with ffprobe, and FFmpeg makes the film):
//!
//! ```text
//! (cd server && cargo build --locked --bin mp-server)
//! MP_SERVER_BIN=$PWD/server/target/debug/mp-server \
//!   MP_TEST_FFMPEG=$PWD/server/target/ffmpeg-lgpl/bin/ffmpeg \
//!   cargo test -p core-api --test progress_real_server
//! ```
//!
//! Without them the test says it was skipped and passes, because the core's CI doesn't build the
//! server. `progress_reports.rs` runs the same rules against the fake server on every run.

mod common;

use common::wait_until;
use core_api::{Action, Core, CoreConfig, PlayerEvent, TimeSource};
use core_api_client::{HttpRequest, PlainHttp, Transport};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Synthetic test owner. Not a real account anywhere.
const OWNER: (&str, &str) = ("owner", "core progress test passphrase");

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

fn start(bin: &Path, ffprobe: &Path) -> RealServer {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("core-progress-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(root.join("media/films")).unwrap();
    let mut command = Command::new(bin);
    // Only this run's settings: none of the caller's MP_SERVER_ variables get through.
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("MP_SERVER_") {
            command.env_remove(name);
        }
    }
    let mut child = command
        .env("MP_SERVER_SERVER__BIND", "127.0.0.1:0")
        .env("MP_SERVER_SERVER__DATA_DIR", root.join("data"))
        .env("MP_SERVER_SCAN__FFPROBE_PATH", ffprobe)
        .env("MP_SERVER_LOGGING__LEVEL", "warn")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|e| panic!("can't start {}: {e}", bin.display()));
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
    RealServer { child, url, root }
}

/// One request to the server, as JSON.
fn call(
    server: &RealServer,
    method: &'static str,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (u16, Value) {
    let mut headers = vec![];
    if let Some(token) = token {
        headers.push(("authorization".to_owned(), format!("Bearer {token}")));
    }
    if body.is_some() {
        headers.push(("content-type".to_owned(), "application/json".to_owned()));
    }
    let reply = PlainHttp::default()
        .send(&HttpRequest {
            method,
            url: format!("{}{path}", server.url),
            headers,
            body: body.map(|b| b.to_string().into_bytes()),
            timeout: Duration::from_secs(30),
        })
        .unwrap();
    let json = serde_json::from_slice(&reply.body).unwrap_or(Value::Null);
    (reply.status, json)
}

/// Claims the server with its setup code, and returns the owner's access token.
fn claim(server: &RealServer) -> String {
    let code = std::fs::read_to_string(server.root.join("data/setup-code")).unwrap();
    let body = json!({
        "setup_code": code.trim(),
        "username": OWNER.0,
        "password": OWNER.1,
        "device_name": "core progress test",
        "platform": "test",
    });
    let (status, tokens) = call(server, "POST", "/api/v1/setup/owner", None, Some(body));
    assert_eq!(status, 201, "{tokens}");
    tokens["access_token"].as_str().unwrap().to_owned()
}

/// Six seconds of FFmpeg's own moving test pattern, H.264 in Matroska, with no sound.
fn make_film(ffmpeg: &Path, out: &Path) {
    let made = Command::new(ffmpeg)
        .args(["-hide_banner", "-nostdin", "-v", "error", "-y"])
        .args([
            "-filter_complex",
            "testsrc2=s=320x180:r=24:d=6,format=yuv420p[v]",
        ])
        .args([
            "-map",
            "[v]",
            "-c:v",
            "libopenh264",
            "-b:v",
            "400k",
            "-g",
            "24",
        ])
        .arg(out)
        .status()
        .unwrap();
    assert!(made.success(), "FFmpeg made the film");
}

/// Adds a library on the films folder, scans it, and returns the one file's id.
fn add_library(server: &RealServer, token: &str) -> String {
    let folder = server.root.join("media/films");
    let body = json!({"name": "Films", "folders": [folder.to_string_lossy()]});
    let (status, library) = call(server, "POST", "/api/v1/libraries", Some(token), Some(body));
    assert_eq!(status, 201, "{library}");
    let id = library["id"].as_str().unwrap();
    let (status, job) = call(
        server,
        "POST",
        &format!("/api/v1/libraries/{id}/scan"),
        Some(token),
        None,
    );
    assert!((200..300).contains(&status), "{job}");
    let job = job["id"].as_str().unwrap().to_owned();
    let done = wait_until(|| {
        let (_, j) = call(
            server,
            "GET",
            &format!("/api/v1/jobs/{job}"),
            Some(token),
            None,
        );
        j["state"] == "succeeded"
    });
    assert!(done, "the scan finished");
    let (_, files) = call(
        server,
        "GET",
        &format!("/api/v1/libraries/{id}/files"),
        Some(token),
        None,
    );
    files["items"][0]["id"].as_str().unwrap().to_owned()
}

/// A clock the test moves, so the 10 s steps take no real time.
#[derive(Clone)]
struct HandClock(Arc<AtomicU64>);

impl TimeSource for HandClock {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// The session as the admins' list shows it: `(position_ms, play_state)`.
fn listed(server: &RealServer, token: &str, session: &str) -> Option<(u64, String)> {
    let (status, list) = call(
        server,
        "GET",
        "/api/v1/admin/playback-sessions",
        Some(token),
        None,
    );
    assert_eq!(status, 200, "{list}");
    list["items"]
        .as_array()?
        .iter()
        .find(|s| s["id"] == session)
        .map(|s| {
            (
                s["position_ms"].as_u64().unwrap_or(u64::MAX),
                s["play_state"].as_str().unwrap_or_default().to_owned(),
            )
        })
}

#[test]
fn the_admin_list_shows_where_the_cores_player_is() {
    let (Some(bin), Some(ffmpeg)) = (
        std::env::var_os("MP_SERVER_BIN"),
        std::env::var_os("MP_TEST_FFMPEG"),
    ) else {
        eprintln!("skipped: set MP_SERVER_BIN and MP_TEST_FFMPEG to run this test");
        return;
    };
    let ffmpeg = PathBuf::from(ffmpeg);
    let ffprobe = ffmpeg.with_file_name("ffprobe");
    let server = start(Path::new(&bin), &ffprobe);
    let token = claim(&server);
    make_film(&ffmpeg, &server.root.join("media/films/clip.mkv"));
    let file = add_library(&server, &token);

    // The host starts the session, as an app does, with a device report a browser could send.
    let request: Value =
        serde_json::from_str(include_str!("../../../scripts/smoke/plan-request.json")).unwrap();
    let start = json!({"file_id": file, "capabilities": request["caps"], "start_ms": 0});
    // Just after it starts, the server is still testing what it can do, and answers 503.
    let started = std::cell::RefCell::new((0, Value::Null));
    let ready = wait_until(|| {
        let answer = call(
            &server,
            "POST",
            "/api/v1/playback/sessions",
            Some(&token),
            Some(start.clone()),
        );
        let done = answer.0 != 503;
        *started.borrow_mut() = answer;
        done
    });
    let (status, answer) = started.into_inner();
    assert!(ready && status == 201, "{status} {answer}");
    let session = answer["session_id"].as_str().unwrap().to_owned();
    assert_eq!(
        listed(&server, &token, &session),
        Some((0, "not_reported".to_owned()))
    );

    let clock = HandClock(Arc::new(AtomicU64::new(1_800_000_000_000)));
    let config = CoreConfig {
        install_id: "tv".to_owned(),
        profile_id: "profile".to_owned(),
        app_version: "0.0.1".to_owned(),
        surface: "test".to_owned(),
    };
    let core = Core::start(config, Box::new(clock.clone())).unwrap();
    core.dispatch(Action::UseServer {
        server_url: server.url.clone(),
        access_token: token.clone(),
    });
    let player = |position_secs: u32, event: PlayerEvent| {
        core.dispatch(Action::Player {
            item: file.clone(),
            position_secs,
            event,
        });
    };
    core.dispatch(Action::ServerSession {
        item: file.clone(),
        session_id: session.clone(),
    });
    let shows = |position_ms: u64, state: &str| {
        wait_until(|| listed(&server, &token, &session) == Some((position_ms, state.to_owned())))
    };

    player(1, PlayerEvent::Started);
    assert!(
        shows(1000, "playing"),
        "{:?}",
        listed(&server, &token, &session)
    );
    clock.0.fetch_add(2000, Ordering::SeqCst);
    player(3, PlayerEvent::Paused);
    assert!(
        shows(3000, "paused"),
        "{:?}",
        listed(&server, &token, &session)
    );
    clock.0.fetch_add(1000, Ordering::SeqCst);
    player(3, PlayerEvent::Stalled);
    assert!(shows(3000, "buffering"));
    // Past the end of a six-second film: the server counts it as the end.
    clock.0.fetch_add(1000, Ordering::SeqCst);
    player(90, PlayerEvent::StallEnded);
    assert!(
        wait_until(|| listed(&server, &token, &session)
            .is_some_and(|(ms, state)| (5_000..=6_500).contains(&ms) && state == "playing")),
        "{:?}",
        listed(&server, &token, &session)
    );

    // The host ends the session; the core's last report then gets 404, and nothing breaks.
    let (status, _) = call(
        &server,
        "DELETE",
        &format!("/api/v1/playback/sessions/{session}"),
        Some(&token),
        None,
    );
    assert_eq!(status, 204);
    player(90, PlayerEvent::Stopped);
    assert!(wait_until(|| listed(&server, &token, &session).is_none()));
}
