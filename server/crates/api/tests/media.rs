//! SRV-273: a session's media through the real API, over a real socket, with real sign-ins.
//!
//! The clips are synthetic (`mp_dovi::synth`), and the sessions are Dolby Vision ones, because those
//! need FFmpeg but no encoder. The routes for an encoded session are the same functions, and
//! `mp-transcode`'s `tests/hdr_to_sdr.rs` runs them on its own router. So what these prove is the way in:
//! who gets through, and that the player's view of HTTP survives the trip. No real player is used.
//!
//! These need an LGPL FFmpeg, as the transcode tests do. With none, each prints SKIPPED and passes, and
//! `MP_REQUIRE_TRANSCODE=1` turns the skip into a failure. The CI job `transcode-linux` runs them with
//! FFmpeg required, and `scripts/check-transcode-log.py` fails it if this file didn't run.
//!
//! The stream tests shrink the socket buffers and read at a set pace, so a stream is still being made
//! while the test acts on it. Each that expects a cut has a twin that expects none.

mod common;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{App, token};
use mp_api::connection::{Listener, OpenConnections, Peer};
use mp_config::Layers;
use mp_dovi::Options;
use mp_dovi::synth::{Fault, Layer, p7_clip, p7_clip_repeated};
use mp_transcode::dv_remux::{DvJob, check_init};
use mp_transcode::dv_session::DvSessionConfig;
use mp_transcode::fmp4::{Init, segment_frames};
use mp_transcode::pipeline::AudioStep;
use mp_transcode::session::{SessionConfig, SessionManager};
use mp_transcode::{DvMatroskaSession, FfmpegTools, MatroskaConfig};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpSocket, TcpStream};

fn tools() -> Option<FfmpegTools> {
    let explicit = std::env::var_os("MP_TEST_FFMPEG").map(PathBuf::from);
    if explicit.as_deref() == Some(Path::new("none")) {
        eprintln!("SKIPPED: MP_TEST_FFMPEG=none. Nothing was tested.");
        return None;
    }
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ffmpeg-lgpl/bin/ffmpeg");
    let found = explicit.or_else(|| built.exists().then_some(built));
    if found.is_none() {
        assert!(
            std::env::var_os("MP_REQUIRE_TRANSCODE").is_none(),
            "MP_REQUIRE_TRANSCODE is set and there's no LGPL FFmpeg"
        );
        eprintln!(
            "SKIPPED: no LGPL FFmpeg. Run server/scripts/build-ffmpeg-lgpl.sh. Nothing was tested."
        );
    }
    found.map(FfmpegTools::beside)
}

/// Far smaller than the clips here, so a stream can't finish into buffers while the test acts on it.
const SOCKET_BUFFER: u32 = 32 * 1024;
const STREAM_BUFFER: usize = 64 * 1024;
/// A generous allowance for a busy machine, on top of the interval between checks.
const SLACK: Duration = Duration::from_secs(3);

struct Served {
    app: App,
    addr: SocketAddr,
    manager: Arc<SessionManager>,
    folder: tempfile::TempDir,
    /// How many connections the server has open.
    open: OpenConnections,
}

/// The real router with a real manager, on a socket, checking streams every `recheck`. Served as
/// `mp-server` serves, so a cut stream closes its connection (SRV-287).
async fn serve(tools: &FfmpegTools, recheck: Duration) -> Served {
    let folder = tempfile::tempdir().unwrap();
    let manager = Arc::new(
        SessionManager::new(
            tools.clone(),
            folder.path().join("sessions"),
            SessionConfig::default(),
        )
        .with_matroska_config(MatroskaConfig {
            buffer_bytes: STREAM_BUFFER,
            ..MatroskaConfig::default()
        })
        .with_dv_config(DvSessionConfig {
            segment_secs: 2,
            ..DvSessionConfig::default()
        }),
    );
    let playback = mp_api::Playback::new(manager.clone()).with_stream_recheck(recheck);
    let app = common::claimed_with(Layers::default(), playback).await;
    let socket = TcpSocket::new_v4().unwrap();
    socket.set_send_buffer_size(SOCKET_BUFFER).unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let listener = Listener::new(socket.listen(16).unwrap());
    let addr = axum::serve::Listener::local_addr(&listener).unwrap();
    let open = listener.open_connections();
    let router = app.router.clone();
    tokio::spawn(async move {
        let _ = axum::serve(
            listener,
            router.into_make_service_with_connect_info::<Peer>(),
        )
        .await;
    });
    Served {
        app,
        addr,
        manager,
        folder,
        open,
    }
}

fn dv_job(source: &Path) -> DvJob {
    DvJob {
        source: source.to_owned(),
        video_stream: 0,
        audio: AudioStep::None,
        options: Options::default(),
    }
}

impl Served {
    fn write_clip(&self, bytes: &[u8]) -> PathBuf {
        let path = self.folder.path().join("SECRETTITLE (2026).mkv");
        std::fs::write(&path, bytes).unwrap();
        path
    }

    /// A Matroska session of this clip, belonging to whoever holds these tokens.
    async fn matroska_for(&self, tokens: &Value, clip: &[u8]) -> Arc<DvMatroskaSession> {
        let path = self.write_clip(clip);
        let session = self
            .manager
            .start_dv_matroska(dv_job(&path), 0)
            .await
            .unwrap();
        self.app
            .playback
            .register_session(session.id(), &self.app.principal(tokens).await)
            .unwrap();
        session
    }

    async fn revoke(&self, tokens: &Value) {
        let uri = format!(
            "/api/v1/devices/{}/revoke",
            tokens["device_id"].as_str().unwrap()
        );
        let (status, _, body) = self.app.call("POST", &uri, None, true).await;
        assert_eq!(status, 204, "{body}");
    }

    async fn disable(&self, user: &Value) {
        let uri = format!("/api/v1/users/{}", user["id"].as_str().unwrap());
        let body = json!({"is_disabled": true});
        let (status, _, body) = self.app.call("PATCH", &uri, Some(body), true).await;
        assert_eq!(status, 200, "{body}");
    }
}

/// A response whose head has been read and whose body may still be coming.
struct Open {
    status: u16,
    head: String,
    socket: BufReader<TcpStream>,
}

/// What came of a body.
#[derive(Debug)]
struct Body {
    bytes: Vec<u8>,
    /// It ended with the final chunk, or with all of its `Content-Length`.
    ended_whole: bool,
}

async fn open(addr: SocketAddr, line: &str, bearer: Option<&str>, extra: &[&str]) -> Open {
    let socket = TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(SOCKET_BUFFER).unwrap();
    let mut stream = socket.connect(addr).await.unwrap();
    let mut request = format!("{line}\r\nHost: {addr}\r\nConnection: close\r\n");
    if let Some(bearer) = bearer {
        request.push_str(&format!("Authorization: Bearer {bearer}\r\n"));
    }
    for header in extra {
        request.push_str(&format!("{header}\r\n"));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut socket = BufReader::with_capacity(4096, stream);
    let mut head = String::new();
    loop {
        let mut text = String::new();
        let read = socket.read_line(&mut text).await.unwrap();
        assert!(read > 0, "the response ended in its head: {head}");
        if text == "\r\n" {
            break;
        }
        head.push_str(&text);
    }
    let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    Open {
        status,
        head,
        socket,
    }
}

impl Open {
    fn header(&self, name: &str) -> Option<String> {
        self.head.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.eq_ignore_ascii_case(name)
                .then(|| value.trim().to_owned())
        })
    }

    /// One read of the chunked body: up to `most` bytes of the current chunk, or `None` at its end.
    /// `left` is what's left of the chunk being read.
    async fn read_some(&mut self, left: &mut usize, most: usize) -> Result<Vec<u8>, bool> {
        if *left == 0 {
            let mut line = String::new();
            match self.socket.read_line(&mut line).await {
                Ok(n) if n > 0 && line.ends_with("\r\n") => {}
                _ => return Err(false),
            }
            let size = usize::from_str_radix(line.trim(), 16).map_err(|_| false)?;
            if size == 0 {
                return Err(true);
            }
            *left = size;
        }
        let mut chunk = vec![0; most.min(*left)];
        let read = self.socket.read(&mut chunk).await.map_err(|_| false)?;
        if read == 0 {
            return Err(false);
        }
        chunk.truncate(read);
        *left -= read;
        if *left == 0 {
            let mut end = [0; 2];
            self.socket.read_exact(&mut end).await.map_err(|_| false)?;
        }
        Ok(chunk)
    }

    /// The rest of the body, at no more than this many bytes a second. The film doesn't need to run for
    /// hours for this: a stream only has to be still running when the test acts.
    async fn body_paced(mut self, per_second: Option<f64>) -> Body {
        if self.header("transfer-encoding").is_none() {
            let length: usize = self
                .header("content-length")
                .map_or(0, |n| n.parse().unwrap());
            let mut bytes = vec![0; length];
            let whole = self.socket.read_exact(&mut bytes).await.is_ok();
            return Body {
                bytes,
                ended_whole: whole,
            };
        }
        let started = tokio::time::Instant::now();
        let mut bytes = vec![];
        let mut left = 0;
        loop {
            match self.read_some(&mut left, 16 * 1024).await {
                Ok(chunk) => bytes.extend(chunk),
                Err(ended_whole) => return Body { bytes, ended_whole },
            }
            if let Some(per_second) = per_second {
                let due = Duration::from_secs_f64(bytes.len() as f64 / per_second);
                tokio::time::sleep_until(started + due).await;
            }
        }
    }

    async fn body(self) -> Body {
        self.body_paced(None).await
    }
}

async fn get(addr: SocketAddr, path: &str, bearer: &str) -> (u16, Vec<u8>) {
    let line = format!("GET {path} HTTP/1.1");
    let opened = open(addr, &line, Some(bearer), &[]).await;
    let status = opened.status;
    let body = opened.body().await;
    assert!(body.ended_whole, "{path} was cut short");
    (status, body.bytes)
}

/// A URI from a playlist, on top of the address the playlist came from. It's what a player does.
fn resolve(playlist_path: &str, uri: &str) -> String {
    assert!(!uri.starts_with('/') && !uri.contains("://"), "{uri}");
    let folder = playlist_path.rsplit_once('/').unwrap().0;
    format!("{folder}/{uri}")
}

fn uris(playlist: &str) -> Vec<String> {
    playlist
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// The full walk a player makes, from the master playlist down, by the URIs it's given. Then who else
/// can't, and stopping it.
#[tokio::test]
async fn hls_follows_its_relative_uris_under_the_new_prefix_and_stops() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools, Duration::from_secs(30)).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let (stranger, _) = served.app.user("stranger", "member").await;
    let clip = p7_clip(Layer::Mel, &[]).unwrap();
    let path = served.write_clip(&clip);
    let session = served
        .manager
        .start_dv(dv_job(&path), Some(24000.0 / 1001.0), 0)
        .await
        .unwrap();
    let id = session.id().to_owned();
    let folder = session.dir().to_owned();
    served
        .app
        .playback
        .register_session(&id, &served.app.principal(&viewer).await)
        .unwrap();
    let bearer = token(&viewer);
    let addr = served.addr;

    let master_path = format!("/media/sessions/{id}/master.m3u8");
    let (status, master) = get(addr, &master_path, bearer).await;
    assert_eq!(status, 200);
    let master = String::from_utf8(master).unwrap();
    let variants = uris(&master);
    assert_eq!(variants, ["media.m3u8"], "{master}");

    let media_path = resolve(&master_path, &variants[0]);
    assert_eq!(media_path, format!("/media/sessions/{id}/media.m3u8"));
    let (status, media) = get(addr, &media_path, bearer).await;
    assert_eq!(status, 200);
    let media = String::from_utf8(media).unwrap();
    let map = media
        .lines()
        .find_map(|l| l.strip_prefix("#EXT-X-MAP:URI=\""))
        .and_then(|l| l.strip_suffix('"'))
        .expect("the playlist has no init segment");
    let init_path = resolve(&media_path, map);
    let (status, init) = get(addr, &init_path, bearer).await;
    assert_eq!(status, 200);
    check_init(&init).unwrap();

    let segments = uris(&media);
    assert!(segments.len() >= 2, "{media}");
    let parsed = Init::parse(&init).unwrap();
    for uri in [&segments[0], segments.last().unwrap()] {
        let path = resolve(&media_path, uri);
        assert!(
            path.starts_with(&format!("/media/sessions/{id}/seg/")),
            "{path}"
        );
        let (status, segment) = get(addr, &path, bearer).await;
        assert_eq!(status, 200, "{path}");
        assert!(
            !segment_frames(&parsed, &segment).unwrap().is_empty(),
            "{path}"
        );
    }

    // `HEAD` gets through and carries no body, as `GET` does.
    let line = format!("HEAD {media_path} HTTP/1.1");
    let head = open(addr, &line, Some(bearer), &[]).await;
    assert_eq!(head.status, 200);
    assert_eq!(
        head.header("content-type").as_deref(),
        Some("application/vnd.apple.mpegurl")
    );

    // Past the film's end, and a name no playlist has.
    let (status, _) = get(addr, &format!("/media/sessions/{id}/seg/99999.m4s"), bearer).await;
    assert_eq!(status, 404);
    let (status, _) = get(addr, &format!("/media/sessions/{id}/seg/nope"), bearer).await;
    assert_eq!(status, 404);
    // An HLS session has no Matroska stream.
    let (status, _) = get(addr, &format!("/media/sessions/{id}/stream.mkv"), bearer).await;
    assert_eq!(status, 404);

    // Somebody else, on each route, with a session that really is making these.
    let other = token(&stranger);
    for path in [&master_path, &media_path, &init_path] {
        assert_eq!(get(addr, path, other).await.0, 404, "{path}");
    }
    let path = resolve(&media_path, &segments[0]);
    assert_eq!(get(addr, &path, other).await.0, 404);
    let line = format!("DELETE /api/v1/playback/sessions/{id} HTTP/1.1");
    let refused = open(addr, &line, Some(other), &[]).await;
    assert_eq!(refused.status, 404);
    assert!(folder.exists(), "someone else's DELETE stopped it");

    let stopped = open(addr, &line, Some(bearer), &[]).await;
    assert_eq!(stopped.status, 204);
    assert!(!folder.exists(), "stopping leaves its folder behind");
    assert!(
        session.run_state().await.is_none(),
        "FFmpeg is still set up"
    );
    assert_eq!(get(addr, &master_path, bearer).await.0, 404);
}

/// Everything `mp_transcode::http`'s header promises about the stream, through sign-in.
#[tokio::test]
async fn the_stream_keeps_its_http_rules_through_the_api() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools, Duration::from_secs(30)).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let clip = p7_clip(Layer::Mel, &[]).unwrap();
    let session = served.matroska_for(&viewer, &clip).await;
    let bearer = token(&viewer);
    let addr = served.addr;
    let path = format!("/media/sessions/{}/stream.mkv", session.id());
    let line = format!("GET {path} HTTP/1.1");

    // `HEAD` has the headers, and starts nothing.
    let head_line = format!("HEAD {path} HTTP/1.1");
    let head = open(addr, &head_line, Some(bearer), &[]).await;
    assert_eq!(head.status, 200);
    assert_eq!(
        head.header("content-type").as_deref(),
        Some("video/x-matroska")
    );
    assert_eq!(head.header("accept-ranges").as_deref(), Some("none"));
    assert_eq!(head.header("cache-control").as_deref(), Some("no-store"));
    assert_eq!(session.runs_started(), 0, "HEAD started a run");

    // A `Range` it can't honour is refused rather than ignored, and HEAD says so too.
    for start in [&line, &head_line] {
        for range in ["Range: bytes=5-", "Range: bytes=0-100", "Range: bytes=-5"] {
            let refused = open(addr, start, Some(bearer), &[range]).await;
            assert_eq!(refused.status, 416, "{start} {range}");
            assert_eq!(refused.header("accept-ranges").as_deref(), Some("none"));
        }
    }
    assert_eq!(session.runs_started(), 0, "a refused Range started a run");

    // HTTP/1.0 has no chunks. Sign-in still comes first.
    let old = format!("GET {path} HTTP/1.0");
    assert_eq!(open(addr, &old, Some(bearer), &[]).await.status, 505);
    assert_eq!(open(addr, &old, None, &[]).await.status, 401);
    assert_eq!(session.runs_started(), 0, "HTTP/1.0 started a run");

    // Delivers the film, ends with the final chunk, and says what it is.
    for extra in [&[][..], &["Range: bytes=0-"][..]] {
        let whole = open(addr, &line, Some(bearer), extra).await;
        assert_eq!(whole.status, 200, "{extra:?}");
        assert_eq!(
            whole.header("content-type").as_deref(),
            Some("video/x-matroska")
        );
        assert_eq!(whole.header("content-length"), None);
        assert_eq!(
            whole.header("transfer-encoding").as_deref(),
            Some("chunked")
        );
        assert!(whole.header("x-stream-start-ms").is_some());
        let body = whole.body().await;
        assert!(body.ended_whole, "{extra:?}");
        let frames = mp_dovi::read_video_packets(&body.bytes).unwrap().packets;
        let source = mp_dovi::read_video_packets(&clip).unwrap().packets;
        assert_eq!(
            frames.iter().map(|f| f.0).collect::<Vec<_>>(),
            source.iter().map(|f| f.0).collect::<Vec<_>>(),
            "{extra:?}"
        );
    }

    // A later start opens later.
    let keys = session.index().keyframes.clone();
    let key = keys.last().unwrap();
    let later = format!("GET {path}?start_ms={} HTTP/1.1", key.pts_ms);
    let opened = open(addr, &later, Some(bearer), &[]).await;
    assert_eq!(opened.status, 200);
    assert_eq!(
        opened.header("x-stream-start-ms"),
        Some(key.earliest_decodable_ms.to_string())
    );
    assert!(opened.body().await.ended_whole);
    assert_eq!(session.active_runs(), 0);

    // The status route's JSON is what OpenAPI says it is, and an HLS route on this session is nothing.
    let status_path = format!("/media/sessions/{}/stream/status", session.id());
    let (status, body) = get(addr, &status_path, bearer).await;
    assert_eq!(status, 200);
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["ended_whole"], true);
    let spec: Value = serde_json::from_str(&mp_api::openapi_json()).unwrap();
    let mut documented: Vec<&String> =
        spec["components"]["schemas"]["MediaStreamStatus"]["properties"]
            .as_object()
            .unwrap()
            .keys()
            .collect();
    let mut sent: Vec<&String> = body.as_object().unwrap().keys().collect();
    documented.sort();
    sent.sort();
    assert_eq!(documented, sent);
    let master = format!("/media/sessions/{}/master.m3u8", session.id());
    assert_eq!(get(addr, &master, bearer).await.0, 404);
}

/// A clip far bigger than every buffer between the reader and the test.
fn long_clip() -> Vec<u8> {
    let clip = p7_clip_repeated(Layer::Mel, 800).unwrap();
    assert!(
        clip.len() > 100 * (SOCKET_BUFFER as usize + STREAM_BUFFER),
        "only {} bytes",
        clip.len()
    );
    clip
}

const CHECK_EVERY: Duration = Duration::from_millis(200);
const WHOLE_STREAM_TAKES: Duration = Duration::from_secs(4);

struct Running {
    session: Arc<DvMatroskaSession>,
    reading: tokio::task::JoinHandle<(Body, Instant)>,
    pid: u32,
}

/// Starts a stream and reads it at a pace that would take [`WHOLE_STREAM_TAKES`].
async fn start_stream(served: &Served, tokens: &Value) -> Running {
    let clip = long_clip();
    let per_second = clip.len() as f64 / WHOLE_STREAM_TAKES.as_secs_f64();
    let session = served.matroska_for(tokens, &clip).await;
    let line = format!("GET /media/sessions/{}/stream.mkv HTTP/1.1", session.id());
    let opened = open(served.addr, &line, Some(token(tokens)), &[]).await;
    assert_eq!(opened.status, 200);
    let pid = session.reader_pid().expect("no reader running");
    let reading = tokio::spawn(async move {
        let body = opened.body_paced(Some(per_second)).await;
        (body, Instant::now())
    });
    Running {
        session,
        reading,
        pid,
    }
}

fn process_is_gone(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let output = std::process::Command::new("ps")
            .args(["-p", &pid.to_string(), "-o", "stat="])
            .output()
            .unwrap();
        let state = String::from_utf8_lossy(&output.stdout);
        let state = state.trim();
        state.is_empty() || state.starts_with('Z')
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        true
    }
}

/// The stream comes to an incomplete response, soon after `from`, and its reader goes with it.
async fn must_be_cut(running: Running, from: Instant, limit: Duration, what: &str) {
    let (body, ended) = tokio::time::timeout(Duration::from_secs(30), running.reading)
        .await
        .unwrap_or_else(|_| panic!("{what}: the stream was never cut"))
        .unwrap();
    assert!(!body.ended_whole, "{what}: it ended looking complete");
    assert!(
        !body.bytes.is_empty(),
        "{what}: nothing arrived before the cut"
    );
    let took = ended.duration_since(from);
    assert!(
        took <= limit,
        "{what}: cut after {} ms, and the limit is {} ms",
        took.as_millis(),
        limit.as_millis()
    );
    // The client hears of the cut as soon as it's made. The reader takes a moment more to go.
    let gone_by = Instant::now() + SLACK;
    while running.session.active_runs() > 0 {
        assert!(Instant::now() < gone_by, "{what}: a run was left");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(process_is_gone(running.pid), "{what}: FFmpeg was left");
    eprintln!(
        "  {what}: cut {} ms later, after {} bytes",
        took.as_millis(),
        body.bytes.len()
    );
}

/// The stream reaches the film's end, and took long enough for many checks to have had their say.
async fn must_finish_whole(running: Running, started: Instant, what: &str) {
    let (body, ended) = tokio::time::timeout(Duration::from_secs(60), running.reading)
        .await
        .unwrap_or_else(|_| panic!("{what}: the stream never ended"))
        .unwrap();
    assert!(
        body.ended_whole,
        "{what}: it was cut after {} bytes",
        body.bytes.len()
    );
    let took = ended.duration_since(started);
    assert!(
        took >= CHECK_EVERY * 5,
        "{what}: over in {} ms, so nothing was tested",
        took.as_millis()
    );
    assert_eq!(running.session.status().failure, None, "{what}");
    eprintln!("  {what}: whole, in {} ms", took.as_millis());
}

#[tokio::test]
async fn revoking_the_device_cuts_a_running_stream() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools, CHECK_EVERY).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let running = start_stream(&served, &viewer).await;
    tokio::time::sleep(CHECK_EVERY * 2).await;
    let revoked_at = Instant::now();
    served.revoke(&viewer).await;
    must_be_cut(running, revoked_at, CHECK_EVERY + SLACK, "revoked").await;
}

#[tokio::test]
async fn disabling_the_account_cuts_a_running_stream() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools, CHECK_EVERY).await;
    let (user, _) = served.app.create_user("viewer", "member").await;
    let viewer = served.app.sign_in("viewer").await;
    let running = start_stream(&served, &viewer).await;
    tokio::time::sleep(CHECK_EVERY * 2).await;
    let disabled_at = Instant::now();
    served.disable(&user).await;
    must_be_cut(running, disabled_at, CHECK_EVERY + SLACK, "disabled").await;
}

/// The negative control for the two above. The same stream at the same pace, with signing-outs and
/// disablings all around it that aren't its own, and it arrives whole.
#[tokio::test]
async fn someone_elses_sign_out_leaves_a_stream_alone() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools, CHECK_EVERY).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let other_device = served.app.sign_in("viewer").await;
    let (other_user, _) = served.app.create_user("other", "member").await;
    let other_user_device = served.app.sign_in("other").await;
    let started = Instant::now();
    let running = start_stream(&served, &viewer).await;
    tokio::time::sleep(CHECK_EVERY * 2).await;
    served.revoke(&other_device).await;
    served.revoke(&other_user_device).await;
    served.disable(&other_user).await;
    must_finish_whole(running, started, "someone else signed out").await;
}

/// The access token running out isn't a sign-out, because a running request can't refresh. New requests
/// on that token are refused, in the form that tells the app to refresh.
#[tokio::test]
async fn an_access_token_running_out_mid_stream_doesnt_cut_it() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools, CHECK_EVERY).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let started = Instant::now();
    let running = start_stream(&served, &viewer).await;
    sqlx::query("UPDATE device_tokens SET expires_at_ms = 1 WHERE kind = 'access'")
        .execute(served.app.db.pool())
        .await
        .unwrap();
    let status_uri = format!("/media/sessions/{}/stream/status", running.session.id());
    let (status, headers, body) = served
        .app
        .send("GET", &status_uri, None, Some(token(&viewer)))
        .await;
    assert_eq!(status, 401);
    common::assert_problem(&headers, &body, status, "AUTH.TOKEN_EXPIRED");
    assert_eq!(body["fix"], "refresh");
    must_finish_whole(running, started, "token ran out").await;
}

/// A database that can't answer can't say the device is still signed in, and SRV-035's 60 seconds hold.
/// One check is let go, so this takes two.
#[tokio::test]
async fn a_stream_is_cut_when_the_check_keeps_failing() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools, CHECK_EVERY).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let running = start_stream(&served, &viewer).await;
    let closed_at = Instant::now();
    served.app.db.close().await;
    must_be_cut(running, closed_at, CHECK_EVERY * 2 + SLACK, "no database").await;
}

/// A client that has stopped reading can't be told anything, and hyper doesn't look at the body while the
/// socket is full. Its reader still goes, within the check's time, and so does its connection, while it
/// still isn't reading (SRV-287). When it reads again it gets what the socket held, and then the end.
#[tokio::test]
async fn a_client_that_stopped_reading_loses_the_reader_and_its_connection() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools, CHECK_EVERY).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let clip = long_clip();
    let session = served.matroska_for(&viewer, &clip).await;
    let line = format!("GET /media/sessions/{}/stream.mkv HTTP/1.1", session.id());
    let opened = open(served.addr, &line, Some(token(&viewer)), &[]).await;
    assert_eq!(opened.status, 200);
    let pid = session.reader_pid().unwrap();
    // Give everything between here and the reader time to fill up.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(session.active_runs(), 1, "the clip wasn't long enough");
    assert_eq!(served.open.count(), 1);

    served.revoke(&viewer).await;
    let revoked_at = Instant::now();
    while session.active_runs() > 0 {
        assert!(
            revoked_at.elapsed() < CHECK_EVERY + SLACK,
            "the reader outlived the sign-out"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(process_is_gone(pid), "FFmpeg was left");
    while served.open.count() > 0 {
        assert!(
            revoked_at.elapsed() < CHECK_EVERY + SLACK,
            "the connection outlived the sign-out, unread"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    eprintln!(
        "  closed unread {} ms after the sign-out",
        revoked_at.elapsed().as_millis()
    );

    let body = opened.body().await;
    assert!(!body.ended_whole, "it ended looking complete");
    assert!(
        body.bytes.len() < clip.len() / 2,
        "{} bytes of {} got out after the sign-out",
        body.bytes.len(),
        clip.len()
    );
}

/// Stopping a session cuts a stream it's sending, and FFmpeg goes before the answer comes.
#[tokio::test]
async fn delete_stops_a_running_stream_and_ffmpeg_goes() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools, Duration::from_secs(30)).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let running = start_stream(&served, &viewer).await;
    let pid = running.pid;
    let stop = format!(
        "DELETE /api/v1/playback/sessions/{} HTTP/1.1",
        running.session.id()
    );
    let stopped_at = Instant::now();
    let answer = open(served.addr, &stop, Some(token(&viewer)), &[]).await;
    assert_eq!(answer.status, 204);
    assert_eq!(running.session.active_runs(), 0);
    assert!(process_is_gone(pid), "FFmpeg outlived the answer");
    must_be_cut(running, stopped_at, SLACK, "stopped").await;
}

/// Shutting down waits for running requests, so `stop_all` has to end the streams.
#[tokio::test]
async fn stopping_everything_lets_a_server_with_a_running_stream_shut_down() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools, Duration::from_secs(30)).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let running = start_stream(&served, &viewer).await;
    let stopped_at = Instant::now();
    served.app.playback.stop_all().await;
    assert!(served.manager.get(running.session.id()).is_none());
    must_be_cut(running, stopped_at, SLACK, "shut down").await;
}

/// A failure's text can hold FFmpeg's words, and so a path or a title. None of it reaches a client.
#[tokio::test]
async fn a_failed_stream_tells_a_client_the_route_and_nothing_private() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools, Duration::from_secs(30)).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let clip = p7_clip(Layer::Mel, &[Fault::NoRpu(0)]).unwrap();
    let session = served.matroska_for(&viewer, &clip).await;
    let bearer = token(&viewer);
    let stream = format!("/media/sessions/{}/stream.mkv", session.id());
    let (status, body) = get(served.addr, &stream, bearer).await;
    assert_eq!(status, 500);
    let status_path = format!("/media/sessions/{}/stream/status", session.id());
    let (status, later) = get(served.addr, &status_path, bearer).await;
    assert_eq!(status, 200);
    let recorded = session.failure().expect("no failure recorded");
    assert!(
        recorded.why.contains("no Dolby Vision metadata"),
        "{}",
        recorded.why
    );
    for (what, text) in [("the 500", &body), ("the status route", &later)] {
        let text = String::from_utf8_lossy(text);
        let json: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(json["failure"]["route"], "DvRewrite", "{what}");
        assert_eq!(json["failure"].get("why"), None, "{what}");
        for private in [recorded.why.as_str(), "SECRETTITLE", "ffmpeg", "sessions"] {
            assert!(!text.contains(private), "{what} holds {private:?}: {text}");
        }
    }
}

/// What FFmpeg says when it can't run names the file it was run as, and the session's reason holds that.
/// The client gets a status code. This one needs no FFmpeg, because it's the lack of one that's tested.
#[tokio::test]
async fn a_session_that_cant_run_ffmpeg_gives_a_status_with_no_words() {
    let folder = tempfile::tempdir().unwrap();
    let secret = folder.path().join("SECRETFOLDER");
    let manager = Arc::new(
        SessionManager::new(
            FfmpegTools::beside(secret.join("ffmpeg")),
            folder.path().join("sessions"),
            SessionConfig::default(),
        )
        .with_dv_config(DvSessionConfig {
            segment_secs: 2,
            ..DvSessionConfig::default()
        }),
    );
    let app = common::claimed_with(Layers::default(), mp_api::Playback::new(manager.clone())).await;
    let (viewer, _) = app.user("viewer", "member").await;
    let source = folder.path().join("SECRETTITLE.mkv");
    std::fs::write(&source, p7_clip(Layer::Mel, &[]).unwrap()).unwrap();
    let session = manager
        .start_dv(dv_job(&source), Some(24000.0 / 1001.0), 0)
        .await
        .unwrap();
    app.playback
        .register_session(session.id(), &app.principal(&viewer).await)
        .unwrap();
    let id = session.id().to_owned();
    for route in ["master.m3u8", "init.mp4", "seg/00000.m4s"] {
        let request = App::build(
            "GET",
            &format!("/media/sessions/{id}/{route}"),
            None,
            Some(token(&viewer)),
            None,
        );
        let response = tower::ServiceExt::oneshot(app.router.clone(), request)
            .await
            .unwrap();
        assert_eq!(response.status(), 500, "{route}");
        assert!(response.headers().get("content-type").is_none(), "{route}");
        let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
            .await
            .unwrap();
        assert!(
            bytes.is_empty(),
            "{route}: {}",
            String::from_utf8_lossy(&bytes)
        );
    }
    manager.stop_all().await;
}
