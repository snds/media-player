//! Starts the real binary on 127.0.0.1 and drives it over a real socket. Nothing else listens,
//! and the child is killed when the guard drops.
//!
//! The password holds the sentinel word on purpose. The log test searches for it.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use core_sync::{
    Ack, Change, Cursor, DeviceId, EngineConfig, Event, EventId, Hlc, ItemId, MemoryStore, Payload,
    ProfileId, PullPage, SyncEngine, UserAction,
};
use serde_json::{Value, json};

const OWNER: &str = "owner";
const OWNER_PASSWORD: &str = "SENTINELPASSWORD long enough";

struct Server {
    child: Child,
    address: String,
    /// The owner's access token.
    token: String,
    stderr: Arc<Mutex<String>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_mp-server")
}

fn start(data_dir: &Path, extra_env: &[(&str, String)]) -> Server {
    let mut command = Command::new(binary());
    command
        .env("MP_SERVER_SERVER__BIND", "127.0.0.1:0")
        .env("MP_SERVER_SERVER__DATA_DIR", data_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in extra_env {
        command.env(key, value);
    }
    let mut child = command.spawn().unwrap();
    let stderr_text = Arc::new(Mutex::new(String::new()));
    let mut stderr = child.stderr.take().unwrap();
    let sink = stderr_text.clone();
    std::thread::spawn(move || {
        let mut buffer = [0u8; 4096];
        while let Ok(n) = stderr.read(&mut buffer) {
            if n == 0 {
                break;
            }
            sink.lock()
                .unwrap()
                .push_str(&String::from_utf8_lossy(&buffer[..n]));
        }
    });
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    stdout.read_line(&mut line).unwrap();
    let address = line
        .trim()
        .strip_prefix("Listening on http://")
        .unwrap_or_else(|| {
            panic!(
                "unexpected first line {line:?}, stderr: {}",
                stderr_text.lock().unwrap()
            )
        })
        .to_string();
    assert!(address.starts_with("127.0.0.1:"), "{address}");
    line.clear();
    stdout.read_line(&mut line).unwrap();
    let setup_line = line.trim().to_string();
    let mut server = Server {
        child,
        address,
        token: String::new(),
        stderr: stderr_text,
    };
    server.token = match setup_line.strip_prefix("Setup code file: ") {
        Some(path) => server.claim(Path::new(path)),
        None => {
            assert_eq!(setup_line, "Setup: done");
            assert!(!data_dir.join("setup-code").exists());
            server.sign_in(OWNER, OWNER_PASSWORD)
        }
    };
    server
}

impl Server {
    fn request(
        &self,
        method: &str,
        target: &str,
        body: Option<&Value>,
        token: Option<&str>,
    ) -> (u16, Value) {
        let mut stream = TcpStream::connect(&self.address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        let body_text = body.map(Value::to_string).unwrap_or_default();
        let mut head = format!(
            "{method} {target} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n",
            self.address
        );
        if let Some(token) = token {
            head.push_str(&format!("Authorization: Bearer {token}\r\n"));
        }
        if body.is_some() {
            head.push_str(&format!(
                "Content-Type: application/json\r\nContent-Length: {}\r\n",
                body_text.len()
            ));
        }
        head.push_str("\r\n");
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(body_text.as_bytes()).unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        let (headers, payload) = response.split_once("\r\n\r\n").unwrap();
        let status = headers.split(' ').nth(1).unwrap().parse().unwrap();
        (status, serde_json::from_str(payload).unwrap_or(Value::Null))
    }

    /// Reads the setup code from its private file, and makes the owner.
    fn claim(&self, code_file: &Path) -> String {
        let code = std::fs::read_to_string(code_file).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(code_file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "the setup code file must be private");
        }
        let (status, tokens) = self.request(
            "POST",
            "/api/v1/setup/owner",
            Some(&json!({
                "setup_code": code,
                "username": OWNER,
                "password": OWNER_PASSWORD,
                "device_name": "Laptop",
                "platform": "macos",
            })),
            None,
        );
        assert_eq!(status, 201, "{tokens}");
        assert!(
            !code_file.exists(),
            "the code file goes when setup finishes"
        );
        tokens["access_token"].as_str().unwrap().to_string()
    }

    fn sign_in(&self, username: &str, password: &str) -> String {
        let (status, tokens) = self.sign_in_full(username, password);
        assert_eq!(status, 200, "{tokens}");
        tokens["access_token"].as_str().unwrap().to_string()
    }

    fn sign_in_full(&self, username: &str, password: &str) -> (u16, Value) {
        self.request(
            "POST",
            "/api/v1/auth/password",
            Some(&json!({
                "username": username,
                "password": password,
                "device_name": "Laptop",
                "platform": "macos",
            })),
            None,
        )
    }

    fn admin(&self, method: &str, target: &str, body: Option<&Value>) -> (u16, Value) {
        let token = self.token.clone();
        self.request(method, target, body, Some(&token))
    }

    fn wait_for_job(&self, id: &str, state: &str) -> Value {
        let start = Instant::now();
        loop {
            let (_, job) = self.admin("GET", &format!("/api/v1/jobs/{id}"), None);
            if job["state"] == state {
                return job;
            }
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "job stuck: {job}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn logs(&self) -> String {
        self.stderr.lock().unwrap().clone()
    }
}

#[cfg(unix)]
fn fake_ffprobe(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("fake-ffprobe");
    std::fs::write(
        &path,
        "#!/bin/sh\necho '{\"format\":{\"format_name\":\"matroska\",\"duration\":\"1.5\"},\"streams\":[{\"index\":0,\"codec_type\":\"video\",\"codec_name\":\"hevc\"}]}'\n",
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn discovery_and_openapi_respond_without_a_token_and_admin_routes_do_not() {
    let dir = tempfile::tempdir().unwrap();
    let server = start(&dir.path().join("data"), &[]);
    let (status, discovery) = server.request("GET", "/.well-known/server", None, None);
    assert_eq!(status, 200);
    assert!(discovery["server_id"].as_str().unwrap().starts_with("srv_"));
    let (status, spec) = server.request("GET", "/api/v1/openapi.json", None, None);
    assert_eq!(status, 200);
    assert_eq!(spec["openapi"], "3.1.0");
    assert_eq!(
        server.request("GET", "/api/v1/libraries", None, None).0,
        401
    );
    assert_eq!(server.admin("GET", "/api/v1/libraries", None).0, 200);
}

#[test]
fn server_id_settings_and_sign_ins_survive_a_restart_and_the_old_admin_token_file_goes() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let first = start(&data, &[]);
    let (_, discovery) = first.request("GET", "/.well-known/server", None, None);
    let old_token = first.token.clone();
    std::fs::write(data.join("admin-token"), "left by an old build").unwrap();
    let (status, _) = first.admin(
        "PATCH",
        "/api/v1/admin/config",
        Some(&json!({"settings": {"server.name": "Den"}})),
    );
    assert_eq!(status, 200);
    drop(first);

    let second = start(&data, &[]);
    let (_, after) = second.request("GET", "/.well-known/server", None, None);
    assert_eq!(after["server_id"], discovery["server_id"]);
    assert_eq!(after["name"], "Den");
    assert_eq!(
        second
            .request("GET", "/api/v1/libraries", None, Some(&old_token))
            .0,
        200,
        "tokens live in the database, so a restart keeps people signed in"
    );
    assert!(!data.join("admin-token").exists());
}

#[test]
fn a_second_server_on_the_same_data_folder_refuses_to_start() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let _first = start(&data, &[]);
    let output = Command::new(binary())
        .env("MP_SERVER_SERVER__BIND", "127.0.0.1:0")
        .env("MP_SERVER_SERVER__DATA_DIR", &data)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("already using this data folder"));
}

#[test]
fn invalid_config_stops_startup_with_a_plain_message_naming_the_setting() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        ("MP_SERVER_SCAN__PROBE_WORKERS", "0", "`scan.probe_workers`"),
        (
            "MP_SERVER_SERVER__BIND",
            "0.0.0.0:8096",
            "only listens on this computer",
        ),
        ("MP_SERVER_LOGGING__LEVEL", "loud", "`logging.level`"),
    ];
    for (key, value, expected) in cases {
        let output = Command::new(binary())
            .env("MP_SERVER_SERVER__DATA_DIR", dir.path())
            .env(key, value)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{key}");
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(message.contains(expected), "{key}: {message}");
    }
    let file = dir.path().join("config.toml");
    std::fs::write(&file, "[scan]\nprobe_worker = 3\n").unwrap();
    let output = Command::new(binary())
        .args(["--config", file.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&output.stderr).contains("Did you mean `scan.probe_workers`?"));
}

#[test]
fn the_openapi_subcommand_prints_the_saved_document() {
    let output = Command::new(binary()).arg("openapi").output().unwrap();
    assert!(output.status.success());
    let saved =
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../openapi/openapi.json"))
            .unwrap();
    assert!(output.stdout == saved, "the saved document is stale");
}

/// SRV-014 from outside the process, at the noisiest level: drive real requests and a real scan
/// with sentinel values in paths, query strings and headers, then search everything written to
/// stderr.
/// What a server with no FFmpeg says about playback, which is the same whatever the reason.
fn no_sessions_here(server: &Server) {
    let (status, body) = server.request("GET", "/media/sessions/any/stream/status", None, None);
    assert_eq!(status, 401, "{body}");
    let (status, body) = server.admin("GET", "/media/sessions/any/stream/status", None);
    assert_eq!(status, 404, "{body}");
    let (status, body) = server.admin("DELETE", "/api/v1/playback/sessions/any", None);
    assert_eq!(status, 404, "{body}");
    assert_eq!(body["code"], "PLAYBACK.SESSION_NOT_FOUND");
    // The route that starts one is there, behind sign-in. It's tested fully in `mp-api`.
    let (status, body) = server.request(
        "POST",
        "/api/v1/playback/sessions",
        Some(&json!({"file_id": "file_x"})),
        None,
    );
    assert_eq!(status, 401, "{body}");
    let (status, body) = server.admin(
        "POST",
        "/api/v1/playback/sessions",
        Some(&json!({"file_id": "file_x"})),
    );
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["code"], "REQUEST.INVALID_BODY");
    let (status, body) = server.admin("GET", "/api/v1/libraries", None);
    assert_eq!(status, 200, "{body}");
}

#[test]
fn a_server_with_no_ffmpeg_starts_and_has_no_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let server = start(&data, &[]);
    no_sessions_here(&server);
    assert!(
        server.logs().contains("nothing can be planned"),
        "{}",
        server.logs()
    );
    assert!(!data.join("playback-sessions").exists());
}

/// The ffprobe here is real as far as the config can tell, and there's no ffmpeg beside it.
#[cfg(unix)]
#[test]
fn a_server_with_ffprobe_alone_starts_and_has_no_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let ffprobe = fake_ffprobe(dir.path());
    let server = start(
        &dir.path().join("data"),
        &[(
            "MP_SERVER_SCAN__FFPROBE_PATH",
            ffprobe.display().to_string(),
        )],
    );
    no_sessions_here(&server);
    let logs = server.logs();
    assert!(logs.contains("there's only direct play"), "{logs}");
    assert!(
        !logs.contains(&dir.path().display().to_string()),
        "a local path leaked:\n{logs}"
    );
}

/// A stand-in that answers the questions `FfmpegTools::identify` asks and can't do anything else.
#[cfg(unix)]
fn fake_ffmpeg_beside(ffprobe: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let path = ffprobe.with_file_name("ffmpeg");
    std::fs::write(
        &path,
        "#!/bin/sh\ncase \"$2\" in -version) echo 'ffmpeg version 9.0.2 Copyright'; echo 'configuration: --enable-static';; esac\n",
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// With an FFmpeg, its working folder is under the data folder and private, what a crash left there
/// goes, and the keyframe cache stays. Nothing here starts a session, so there are still none.
#[cfg(unix)]
#[test]
fn a_server_with_ffmpeg_makes_its_working_folder_and_clears_leftovers() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let ffprobe = dir.path().join("ffprobe");
    std::fs::copy(fake_ffprobe(dir.path()), &ffprobe).unwrap();
    fake_ffmpeg_beside(&ffprobe);
    let data = dir.path().join("data");
    let env = [(
        "MP_SERVER_SCAN__FFPROBE_PATH",
        ffprobe.display().to_string(),
    )];
    let folder = data.join("playback-sessions");
    {
        let server = start(&data, &env);
        no_sessions_here(&server);
        assert!(
            server.logs().contains("FFmpeg is ready"),
            "{}",
            server.logs()
        );
        let mode = std::fs::metadata(&folder).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "the working folder must be private");
    }
    let leftover = folder.join("01KA0000000000000000000000");
    std::fs::create_dir(&leftover).unwrap();
    std::fs::write(leftover.join("seg00000.m4s"), "x").unwrap();
    let keyframes = folder.join("keyframes");
    std::fs::create_dir(&keyframes).unwrap();
    let server = start(&data, &env);
    no_sessions_here(&server);
    assert!(!leftover.exists());
    assert!(keyframes.exists());
}

/// Asks the server to stop as a service manager would, and says how long it took.
#[cfg(unix)]
fn stop_with_sigterm(server: &mut Server, limit: Duration) -> Duration {
    let started = Instant::now();
    let sent = Command::new("kill")
        .args(["-TERM", &server.child.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
    loop {
        if let Some(status) = server.child.try_wait().unwrap() {
            assert!(status.success(), "{status}, {}", server.logs());
            return started.elapsed();
        }
        assert!(
            started.elapsed() < limit,
            "still running: {}",
            server.logs()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Stopping waits for running requests, but not for ever. A client that asks for far more than the
/// socket holds and doesn't read any of it stands in here for one that has stopped reading a stream,
/// which can't be set up in the real binary until SRV-060.
#[cfg(unix)]
#[test]
fn a_stopping_server_doesnt_wait_for_ever_for_a_client_that_wont_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut server = start(&dir.path().join("data"), &[]);
    let mut stuck = TcpStream::connect(&server.address).unwrap();
    let one = format!(
        "GET /api/v1/openapi.json HTTP/1.1\r\nHost: {}\r\n\r\n",
        server.address
    );
    stuck.write_all(one.repeat(500).as_bytes()).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let took = stop_with_sigterm(&mut server, Duration::from_secs(25));
    assert!(
        server
            .logs()
            .contains("stopped with connections still open"),
        "it stopped in {} ms some other way: {}",
        took.as_millis(),
        server.logs()
    );
    eprintln!("  stopped in {} ms", took.as_millis());
}

#[cfg(unix)]
#[test]
fn media_paths_and_tokens_never_reach_the_real_logs() {
    let dir = tempfile::tempdir().unwrap();
    let media = dir.path().join("SENTINELFOLDER Films");
    let film = media.join("SENTINELTITLE (2019)");
    std::fs::create_dir_all(&film).unwrap();
    std::fs::write(film.join("SENTINELTITLE (2019).mkv"), "x").unwrap();
    std::fs::write(film.join("broken SENTINELTITLE.mp4"), "x").unwrap();
    let ffprobe = fake_ffprobe(dir.path());
    let server = start(
        &dir.path().join("data"),
        &[
            (
                "MP_SERVER_SCAN__FFPROBE_PATH",
                ffprobe.display().to_string(),
            ),
            ("MP_SERVER_LOGGING__LEVEL", "trace".to_string()),
        ],
    );
    let (status, library) = server.admin(
        "POST",
        "/api/v1/libraries",
        Some(&json!({"name": "SENTINELNAME", "folders": [media]})),
    );
    assert_eq!(status, 201, "{library}");
    let id = library["id"].as_str().unwrap();
    assert_eq!(library["folders"][0]["detected_content_type"], "movies");

    let (status, job) = server.admin("POST", &format!("/api/v1/libraries/{id}/scan"), None);
    assert_eq!(status, 202);
    let job = server.wait_for_job(job["id"].as_str().unwrap(), "succeeded");
    assert_eq!(job["result"]["probed"], 2, "{job}");

    let (status, files) = server.admin("GET", &format!("/api/v1/libraries/{id}/files"), None);
    assert_eq!(status, 200);
    assert_eq!(files["items"].as_array().unwrap().len(), 2);
    assert_eq!(files["items"][0]["streams"][0]["codec"], "hevc");

    // Sign-in, with right and wrong passwords.
    server.sign_in(OWNER, OWNER_PASSWORD);
    server.sign_in_full(OWNER, "SENTINELWRONG password here");
    server.sign_in_full("SENTINELUSER", OWNER_PASSWORD);

    // Credentials in every place a client might put one, right and wrong.
    server.request(
        "GET",
        "/api/v1/libraries?token=SENTINELQUERY&password=SENTINELQUERY",
        None,
        Some("SENTINELBEARER"),
    );
    server.request(
        "GET",
        "/no/such/SENTINELPATHROUTE.mkv?api_key=SENTINELQUERY",
        None,
        Some("SENTINELBEARER"),
    );
    server.request(
        "GET",
        "/media/sessions/SENTINELSESSION/seg/SENTINELFILE.m4s?start_ms=1&token=SENTINELQUERY",
        None,
        Some("SENTINELBEARER"),
    );
    server.admin(
        "GET",
        "/media/sessions/SENTINELSESSION/stream.mkv?start_ms=1&token=SENTINELQUERY",
        None,
    );
    server.admin(
        "POST",
        "/api/v1/libraries",
        Some(&json!({"name": "x", "folders": ["/no/SENTINELFOLDER"]})),
    );
    server.admin(
        "PATCH",
        "/api/v1/admin/config",
        Some(&json!({"settings": {"server.name": "SENTINELNAME"}})),
    );

    let logs = server.logs();
    assert!(
        logs.contains("scan finished"),
        "the scan should have logged, got: {logs}"
    );
    assert!(logs.contains("request handled"), "{logs}");
    assert!(
        logs.contains("TRACE") || logs.contains("DEBUG"),
        "the level should be noisy: {logs}"
    );
    assert!(!logs.contains("SENTINEL"), "leaked into logs:\n{logs}");
    assert!(!logs.contains(&server.token), "the access token leaked");
    assert!(!logs.contains("mpa_"), "an access token leaked");
    assert!(!logs.contains("mpr_"), "a refresh token leaked");
    assert!(
        !logs.contains(&dir.path().display().to_string()),
        "a local path leaked:\n{logs}"
    );
    for line in logs.lines() {
        let parsed: Result<Value, _> = serde_json::from_str(line);
        assert!(parsed.is_ok(), "not a JSON line: {line}");
    }
}

#[cfg(unix)]
#[test]
fn a_job_left_running_by_a_killed_server_finishes_after_restart() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let media = dir.path().join("media");
    std::fs::create_dir_all(&media).unwrap();
    for i in 0..4 {
        std::fs::write(media.join(format!("film{i}.mkv")), "x").unwrap();
    }
    // Slow enough that the kill lands mid-scan.
    let ffprobe = dir.path().join("slow-ffprobe");
    std::fs::write(
        &ffprobe,
        "#!/bin/sh\nsleep 2\necho '{\"format\":{},\"streams\":[]}'\n",
    )
    .unwrap();
    std::fs::set_permissions(&ffprobe, std::fs::Permissions::from_mode(0o755)).unwrap();
    let env = [
        (
            "MP_SERVER_SCAN__FFPROBE_PATH",
            ffprobe.display().to_string(),
        ),
        ("MP_SERVER_SCAN__PROBE_WORKERS", "1".to_string()),
    ];
    let data = dir.path().join("data");
    let first = start(&data, &env);
    let (_, library) = first.admin(
        "POST",
        "/api/v1/libraries",
        Some(&json!({"name": "x", "folders": [media]})),
    );
    let id = library["id"].as_str().unwrap().to_string();
    let (_, job) = first.admin("POST", &format!("/api/v1/libraries/{id}/scan"), None);
    let job_id = job["id"].as_str().unwrap().to_string();
    first.wait_for_job(&job_id, "running");
    drop(first); // SIGKILL, with the job mid-run.

    let second = start(&data, &env);
    let job = second.wait_for_job(&job_id, "succeeded");
    assert_eq!(job["attempts"], 2, "{job}");
    assert_eq!(job["result"]["files_seen"], 4, "{job}");
    assert!(
        second.logs().contains("recovered jobs"),
        "{}",
        second.logs()
    );
}

// --- The whole path: owner, sign-in, pairing, sync with skewed clocks, revocation. ---

/// A fake device: `core_sync`'s real engine, over real HTTP, with its own wrong clock.
struct FakeDevice<'a> {
    server: &'a Server,
    token: String,
    engine: SyncEngine<MemoryStore>,
    skew_ms: i64,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

impl<'a> FakeDevice<'a> {
    fn new(server: &'a Server, tokens: &Value, skew_ms: i64) -> Self {
        let device = DeviceId(tokens["sync_device_id"].as_u64().unwrap());
        let profile = ProfileId(tokens["profile_sync_id"].as_u64().unwrap());
        Self {
            server,
            token: tokens["access_token"].as_str().unwrap().to_string(),
            engine: SyncEngine::open(MemoryStore::new(), EngineConfig::new(profile), || device)
                .unwrap(),
            skew_ms,
        }
    }

    fn clock(&self) -> u64 {
        (now_ms() + self.skew_ms) as u64
    }

    fn act(&mut self, item: &str, action: UserAction) {
        let now = self.clock();
        self.engine.act(&ItemId::from(item), action, now).unwrap();
    }

    fn wire(event: &Event) -> Value {
        let mut out = json!({
            "device_id": event.id.device.0,
            "seq": event.id.seq,
            "time": {"wall_ms": event.hlc.wall_ms, "counter": event.hlc.counter},
            "profile_sync_id": event.profile.0,
        });
        let Payload::Item { item, change } = &event.payload else {
            panic!("this test doesn't use playlists");
        };
        out["item_id"] = json!(item.0);
        match change {
            Change::Progress { position_secs } => {
                out["kind"] = json!("progress");
                out["position_secs"] = json!(position_secs);
            }
            Change::Reset { seen } => {
                out["kind"] = json!("reset");
                out["seen"] = seen
                    .iter()
                    .map(|(d, s)| json!({"device_id": d.0, "seq": s}))
                    .collect();
            }
            Change::Rating(value) => {
                out["kind"] = json!("rating");
                out["rating"] = json!(value);
            }
            other => panic!("this test doesn't send {other:?}"),
        }
        out
    }

    fn parse(value: &Value) -> Event {
        let number = |v: &Value| v.as_u64().unwrap();
        let change = match value["kind"].as_str().unwrap() {
            "progress" => Change::Progress {
                position_secs: number(&value["position_secs"]) as u32,
            },
            "reset" => Change::Reset {
                seen: value["seen"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|m| (DeviceId(number(&m["device_id"])), number(&m["seq"])))
                    .collect(),
            },
            "rating" => Change::Rating(number(&value["rating"]) as u8),
            other => panic!("unexpected {other}"),
        };
        Event {
            id: EventId {
                device: DeviceId(number(&value["device_id"])),
                seq: number(&value["seq"]),
            },
            hlc: Hlc {
                wall_ms: number(&value["time"]["wall_ms"]),
                counter: number(&value["time"]["counter"]) as u32,
            },
            profile: ProfileId(number(&value["profile_sync_id"])),
            payload: Payload::Item {
                item: ItemId(value["item_id"].as_str().unwrap().to_string()),
                change,
            },
        }
    }

    /// Push, then pull everything: the order on reconnect. Returns the stored push times.
    fn sync(&mut self) -> Vec<u64> {
        let events: Vec<Value> = self
            .engine
            .next_push()
            .unwrap()
            .iter()
            .map(Self::wire)
            .collect();
        let (status, reply) = self.server.request(
            "POST",
            "/api/v1/sync/events",
            Some(&json!({"events": events})),
            Some(&self.token),
        );
        assert_eq!(status, 200, "{reply}");
        let acks: Vec<Ack> = reply["acknowledged"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| Ack {
                id: EventId {
                    device: DeviceId(a["device_id"].as_u64().unwrap()),
                    seq: a["seq"].as_u64().unwrap(),
                },
                hlc: Hlc {
                    wall_ms: a["time"]["wall_ms"].as_u64().unwrap(),
                    counter: a["time"]["counter"].as_u64().unwrap() as u32,
                },
            })
            .collect();
        self.engine.acknowledge(&acks).unwrap();
        loop {
            let cursor = self.engine.cursor().unwrap().0;
            let (status, body) = self.server.request(
                "GET",
                &format!("/api/v1/sync/events?cursor={cursor}&limit=100"),
                None,
                Some(&self.token),
            );
            assert_eq!(status, 200, "{body}");
            let page = PullPage {
                events: body["events"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(Self::parse)
                    .collect(),
                next_cursor: Cursor(body["next_cursor"].as_str().unwrap().parse().unwrap()),
                server_now_ms: body["server_now_ms"].as_u64().unwrap(),
            };
            let done = page.events.is_empty();
            let now = self.clock();
            self.engine.apply_pull(&page, now).unwrap();
            if done {
                return acks.iter().map(|a| a.hlc.wall_ms).collect();
            }
        }
    }
}

#[test]
fn owner_sign_in_pairing_sync_with_skewed_clocks_and_revocation() {
    let dir = tempfile::tempdir().unwrap();
    // `start` creates the owner, using the code from the private file.
    let server = start(&dir.path().join("data"), &[]);
    let (_, setup) = server.request("GET", "/api/v1/setup/status", None, None);
    assert_eq!(setup["is_setup_required"], false);

    // Sign in on a phone, with the password.
    let (status, phone_tokens) = server.sign_in_full(OWNER, OWNER_PASSWORD);
    assert_eq!(status, 200, "{phone_tokens}");
    let phone_token = phone_tokens["access_token"].as_str().unwrap();

    // A TV asks to pair and shows its code. Nobody has answered yet.
    let started_at = Instant::now();
    let (status, code) = server.request(
        "POST",
        "/api/v1/device-codes",
        Some(&json!({"device_name": "Living Room TV", "platform": "tvos"})),
        None,
    );
    assert_eq!(status, 201, "{code}");
    let poll = json!({"device_code": code["device_code"]});
    let (status, pending) = server.request("POST", "/api/v1/device-codes/token", Some(&poll), None);
    assert_eq!(status, 400);
    assert_eq!(pending["code"], "DEVICE.AUTHORIZATION_PENDING");

    // The phone looks the code up, and approves it onto its own profile.
    let user_code = json!({"user_code": code["user_code"]});
    let (status, details) = server.request(
        "POST",
        "/api/v1/device-codes/lookup",
        Some(&user_code),
        Some(phone_token),
    );
    assert_eq!(status, 200, "{details}");
    assert_eq!(details["device_name"], "Living Room TV");
    let (status, _) = server.request(
        "POST",
        "/api/v1/device-codes/approve",
        Some(&json!({
            "user_code": code["user_code"],
            "profile_id": phone_tokens["profile_id"],
        })),
        Some(phone_token),
    );
    assert_eq!(status, 204);

    // The TV waits out its polling interval, as RFC 8628 requires, and gets its tokens.
    std::thread::sleep(Duration::from_secs(
        code["interval_secs"].as_u64().unwrap() + 1,
    ));
    let (status, tv_tokens) =
        server.request("POST", "/api/v1/device-codes/token", Some(&poll), None);
    assert_eq!(status, 200, "{tv_tokens}");
    assert!(started_at.elapsed() < Duration::from_secs(60));
    assert_eq!(
        tv_tokens["profile_sync_id"],
        phone_tokens["profile_sync_id"]
    );
    let tv_token = tv_tokens["access_token"].as_str().unwrap();

    // The TV is on the same profile, with no admin rights, though the owner approved it.
    let (status, _) = server.request("GET", "/api/v1/users", None, Some(tv_token));
    assert_eq!(status, 403);

    // The phone's clock is 40 minutes slow. The TV's is a year fast.
    let year = 365 * 24 * 3_600_000i64;
    let mut phone = FakeDevice::new(&server, &phone_tokens, -40 * 60_000);
    let mut tv = FakeDevice::new(&server, &tv_tokens, year);
    let film = ItemId::from("film");
    phone.act(
        "film",
        UserAction::ReportProgress {
            position_secs: 1_000,
        },
    );
    phone.act("film", UserAction::SetRating(2));
    tv.act("film", UserAction::ReportProgress { position_secs: 400 });
    tv.act("film", UserAction::SetRating(5));
    phone.sync();
    let before = now_ms() as u64;
    let stored = tv.sync();
    assert_eq!(stored.len(), 2);
    for wall_ms in stored {
        assert!(
            wall_ms <= before + 60_000,
            "the server stored its own time, not a year on: {wall_ms}"
        );
    }
    phone.sync();
    assert_eq!(phone.engine.position(&film), 1_000, "highest position wins");
    assert_eq!(tv.engine.position(&film), 1_000);
    assert_eq!(phone.engine.view(), tv.engine.view(), "they agree");

    // After a start over, they still agree.
    phone.act("film", UserAction::StartOver);
    phone.sync();
    tv.sync();
    phone.sync();
    assert_eq!(phone.engine.position(&film), tv.engine.position(&film));
    assert_eq!(phone.engine.view(), tv.engine.view());

    // The owner revokes the TV. Its next requests fail, and the phone carries on.
    let (status, _) = server.request(
        "POST",
        &format!(
            "/api/v1/devices/{}/revoke",
            tv_tokens["device_id"].as_str().unwrap()
        ),
        None,
        Some(phone_token),
    );
    assert_eq!(status, 204);
    for (method, target, body) in [
        ("GET", "/api/v1/sync/events", None),
        ("GET", "/api/v1/auth/session", None),
        ("POST", "/api/v1/sync/events", Some(json!({"events": []}))),
    ] {
        let (status, problem) = server.request(method, target, body.as_ref(), Some(tv_token));
        assert_eq!(status, 401, "{target}");
        assert_eq!(problem["code"], "AUTH.TOKEN_REVOKED");
    }
    let (status, problem) = server.request(
        "POST",
        "/api/v1/auth/refresh",
        Some(&json!({"refresh_token": tv_tokens["refresh_token"]})),
        None,
    );
    assert_eq!(status, 401);
    assert_eq!(problem["code"], "AUTH.TOKEN_REVOKED");
    phone.act("film", UserAction::ReportProgress { position_secs: 5 });
    phone.sync();

    // The real compaction job runs on the real log, and the answer stays.
    let (status, job) = server.request(
        "POST",
        "/api/v1/admin/sync/compaction",
        None,
        Some(&server.token),
    );
    assert_eq!(status, 202, "{job}");
    let done = server.wait_for_job(job["id"].as_str().unwrap(), "succeeded");
    assert_eq!(
        done["result"]["events_removed"], 0,
        "too recent to go: {done}"
    );
    let mut late = FakeDevice::new(&server, &phone_tokens, 0);
    late.sync();
    assert_eq!(late.engine.view(), phone.engine.view());

    // Nothing that passed through the server reached its logs.
    let logs = server.logs();
    assert!(!logs.contains("SENTINEL"), "{logs}");
    assert!(!logs.contains("mpa_"), "{logs}");
    assert!(!logs.contains("mpr_"), "{logs}");
    assert!(!logs.contains("mpd_"), "{logs}");
}

#[test]
fn an_unclaimed_server_refuses_sign_in_and_its_code_file_is_private() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let mut child = Command::new(binary())
        .env("MP_SERVER_SERVER__BIND", "127.0.0.1:0")
        .env("MP_SERVER_SERVER__DATA_DIR", &data)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    stdout.read_line(&mut line).unwrap();
    let address = line
        .trim()
        .strip_prefix("Listening on http://")
        .unwrap()
        .to_string();
    line.clear();
    stdout.read_line(&mut line).unwrap();
    assert!(line.starts_with("Setup code file: "), "{line}");
    let server = Server {
        child,
        address,
        token: String::new(),
        stderr: Default::default(),
    };
    let (status, problem) = server.sign_in_full("anyone", "anything at all");
    assert_eq!(status, 403);
    assert_eq!(problem["code"], "SETUP.REQUIRED");
    let (status, _) = server.request(
        "POST",
        "/api/v1/setup/owner",
        Some(&json!({
            "setup_code": "WRONG",
            "username": "attacker",
            "password": "attacker passphrase",
            "device_name": "x",
            "platform": "x",
        })),
        None,
    );
    assert_eq!(status, 403);
    let (_, setup) = server.request("GET", "/api/v1/setup/status", None, None);
    assert_eq!(setup["is_setup_required"], true);
}

fn recover(data: &Path, password: &str) -> std::process::Output {
    let mut child = Command::new(binary())
        .arg("recover-owner")
        .env("MP_SERVER_SERVER__DATA_DIR", data)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "{password}").unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn local_recovery_works_only_with_the_server_stopped_and_ends_old_sign_ins() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let new_password = "a recovered long passphrase";

    // No owner, nothing to recover.
    std::fs::create_dir_all(&data).unwrap();
    let output = recover(&data, new_password);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("no owner yet"));

    let first = start(&data, &[]);
    let old_token = first.token.clone();

    // While the server runs, recovery is refused. There is no way to reach it over the network.
    let output = recover(&data, new_password);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("already using this data folder"));

    // Lock the owner out from this address.
    for _ in 0..10 {
        first.sign_in_full(OWNER, "the wrong password here");
    }
    let (status, problem) = first.sign_in_full(OWNER, OWNER_PASSWORD);
    assert_eq!(status, 429, "{problem}");
    drop(first);

    // A short password is refused, and changes nothing.
    let output = recover(&data, "short");
    assert_eq!(output.status.code(), Some(2));

    let output = recover(&data, new_password);
    assert!(output.status.success(), "{output:?}");
    let shown = String::from_utf8_lossy(&output.stdout);
    assert!(shown.contains(OWNER), "{shown}");
    assert!(
        !shown.contains(new_password),
        "the password is never echoed"
    );

    // `start` can't sign in with the old password, so drive this one by hand.
    let mut child = Command::new(binary())
        .env("MP_SERVER_SERVER__BIND", "127.0.0.1:0")
        .env("MP_SERVER_SERVER__DATA_DIR", &data)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    stdout.read_line(&mut line).unwrap();
    let address = line
        .trim()
        .strip_prefix("Listening on http://")
        .unwrap()
        .to_string();
    let server = Server {
        child,
        address,
        token: String::new(),
        stderr: Default::default(),
    };
    assert_eq!(
        server
            .request("GET", "/api/v1/libraries", None, Some(&old_token))
            .0,
        401,
        "old sign-ins ended"
    );
    assert_eq!(server.sign_in_full(OWNER, OWNER_PASSWORD).0, 401);
    let token = server.sign_in(OWNER, new_password);
    let (_, audit) = server.request("GET", "/api/v1/admin/audit-events", None, Some(&token));
    assert!(audit["items"].to_string().contains("auth.owner_recovered"));
}
