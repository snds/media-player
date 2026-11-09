//! SRV-060: starting a session with real FFmpeg, over a real socket, and following the answer to real bytes.
//!
//! These need an LGPL FFmpeg. With none, each prints SKIPPED and passes, and `MP_REQUIRE_TRANSCODE=1` turns
//! the skip into a failure. The CI job `transcode-linux` runs them with FFmpeg required, and
//! `scripts/check-transcode-log.py` fails it if this file didn't run. OpenH264 is the only encoder there.
//!
//! The clips are synthetic. No real player is used, and nothing here checks that a player would be happy.

mod common;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::playback::{
    add_file, dv_profile8_device, folder_of, hdr10_tv, library, passthrough_receiver, sdr_browser,
    start_body, store_row,
};
use common::{App, token};
use core_capabilities::{Fact, Provenance, Tri, VideoDecodeFact};
use core_mediainfo::{Container, VideoCodec};
use mp_api::{KnownAbilities, Playback};
use mp_config::Layers;
use mp_dovi::synth::{
    Colour, Layer, p7_clip, p7_clip_repeated, p7_clip_with_sound, plain_hevc_clip_with_sound,
    truehd_blocks,
};
use mp_transcode::session::{SessionConfig, SessionManager};
use mp_transcode::{EncoderStatus, FfmpegTools, MatroskaConfig, SelfTest};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpSocket, TcpStream};
use tokio::sync::OnceCell;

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

/// The real self-test, once for this whole file, because it takes many seconds. Its files stay in a folder
/// for as long as the test binary runs.
async fn real_report(tools: &FfmpegTools) -> SelfTest {
    static REPORT: OnceCell<SelfTest> = OnceCell::const_new();
    REPORT
        .get_or_init(|| async {
            let dir = std::env::temp_dir().join(format!("mp-self-test-{}", std::process::id()));
            let started = Instant::now();
            let report = SelfTest::run(tools, &dir).await.unwrap();
            let _ = std::fs::remove_dir_all(&dir);
            let working: Vec<&str> = report
                .encoders
                .iter()
                .filter(|e| matches!(e.status, EncoderStatus::Working { .. }))
                .map(|e| e.info.name)
                .collect();
            eprintln!(
                "  self-test took {} ms. Working: {working:?}",
                started.elapsed().as_millis()
            );
            report
        })
        .await
        .clone()
}

struct Served {
    app: App,
    addr: SocketAddr,
    manager: Arc<SessionManager>,
    library: Value,
    _folder: tempfile::TempDir,
}

async fn serve(tools: &FfmpegTools) -> Served {
    let folder = tempfile::tempdir().unwrap();
    let manager = Arc::new(
        SessionManager::new(
            tools.clone(),
            folder.path().join("sessions"),
            SessionConfig::default(),
        )
        .with_matroska_config(MatroskaConfig {
            buffer_bytes: 64 * 1024,
            ..MatroskaConfig::default()
        }),
    );
    let known = KnownAbilities::from_report(real_report(tools).await);
    let playback = Playback::new(manager.clone()).with_abilities(known);
    let app = common::claimed_with(Layers::default(), playback).await;
    let socket = TcpSocket::new_v4().unwrap();
    socket.set_send_buffer_size(32 * 1024).unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let listener = socket.listen(16).unwrap();
    let addr = listener.local_addr().unwrap();
    let router = app.router.clone();
    tokio::spawn(async move {
        let _ = axum::serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await;
    });
    let library = library(&app, "films").await;
    Served {
        app,
        addr,
        manager,
        library,
        _folder: folder,
    }
}

struct Answer {
    status: u16,
    head: String,
    socket: BufReader<TcpStream>,
}

async fn open(
    addr: SocketAddr,
    method: &str,
    path: &str,
    bearer: &str,
    body: Option<&Value>,
) -> Answer {
    let socket = TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(32 * 1024).unwrap();
    let mut stream = socket.connect(addr).await.unwrap();
    let body = body.map(Value::to_string).unwrap_or_default();
    // No token at all, as a receiver sends it, when there's none to send.
    let authorization = if bearer.is_empty() {
        String::new()
    } else {
        format!("Authorization: Bearer {bearer}\r\n")
    };
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n{authorization}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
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
    Answer {
        status,
        head,
        socket,
    }
}

impl Answer {
    fn chunked(&self) -> bool {
        self.head
            .to_ascii_lowercase()
            .contains("transfer-encoding: chunked")
    }

    async fn bytes(mut self) -> Vec<u8> {
        let mut raw = Vec::new();
        self.socket.read_to_end(&mut raw).await.unwrap();
        if !self.chunked() {
            return raw;
        }
        let (mut out, mut rest) = (Vec::new(), &raw[..]);
        loop {
            let end = rest.windows(2).position(|w| w == b"\r\n").expect("a chunk");
            let size =
                usize::from_str_radix(std::str::from_utf8(&rest[..end]).unwrap(), 16).unwrap();
            if size == 0 {
                return out;
            }
            out.extend_from_slice(&rest[end + 2..end + 2 + size]);
            rest = &rest[end + 2 + size + 2..];
        }
    }
}

async fn fetch(addr: SocketAddr, path: &str, bearer: &str) -> (u16, Vec<u8>) {
    let answer = open(addr, "GET", path, bearer, None).await;
    let status = answer.status;
    (status, answer.bytes().await)
}

async fn start(served: &Served, bearer: &str, body: &Value) -> (u16, Value) {
    let answer = open(
        served.addr,
        "POST",
        "/api/v1/playback/sessions",
        bearer,
        Some(body),
    )
    .await;
    let status = answer.status;
    let bytes = answer.bytes().await;
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn codes(answer: &Value) -> Vec<String> {
    answer["reasons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["code"].as_str().unwrap().to_owned())
        .collect()
}

/// Five seconds of video in a codec no device here plays, so it has to be encoded, with a sound track, and with a
/// title and comment that mustn't get out. FFV1 and AAC, because every build here has them.
async fn clip_needing_an_encode(tools: &FfmpegTools, out: &Path) {
    let run = mp_transcode::ffmpeg::capture_for(
        &tools.ffmpeg,
        [
            "-hide_banner",
            "-v",
            "error",
            "-y",
            "-filter_complex",
            "testsrc2=s=640x360:r=24:d=5,format=yuv420p[v];sine=frequency=440:duration=5[a]",
            "-map",
            "[v]",
            "-map",
            "[a]",
            "-c:v",
            "ffv1",
            "-c:a",
            "aac",
            "-metadata",
            "title=SECRETTITLE of the film",
            "-metadata",
            "comment=SECRETCOMMENT",
            "-metadata:s:a:0",
            "title=SECRETTRACK",
            out.to_str().unwrap(),
        ],
        Duration::from_secs(60),
    )
    .await
    .unwrap();
    assert!(run.success, "{}", run.stderr);
}

fn contains(haystack: &[u8], word: &str) -> bool {
    haystack.windows(word.len()).any(|w| w == word.as_bytes())
}

/// A device that reads only HLS and decodes only H.264, so anything else has to become H.264.
fn hls_h264_device() -> core_capabilities::DeviceCaps {
    let mut caps = sdr_browser();
    caps.engines[0].containers = vec![Fact::new(
        Container::FragmentedMp4Hls,
        Tri::Yes,
        Provenance::Probe,
    )];
    caps.engines[0]
        .video
        .retain(|f: &VideoDecodeFact| f.codec == VideoCodec::H264);
    caps
}

/// The whole of it: POST, then the URLs it gave, down to a real segment, then DELETE, with FFmpeg gone at
/// the end. And the title in the source doesn't reach anything the player fetches, or the answer.
#[tokio::test]
async fn an_encoded_session_goes_from_post_to_real_bytes_and_stops() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let bearer = token(&viewer);
    let path = folder_of(&served.library).join("SECRETFILE.mkv");
    clip_needing_an_encode(&tools, &path).await;
    let file = store_row(
        &served.app,
        &served.library,
        "SECRETFILE.mkv",
        "matroska,webm",
    )
    .await;

    let body = start_body(&file, &hls_h264_device());
    let started = Instant::now();
    let (status, answer) = start(&served, bearer, &body).await;
    eprintln!(
        "  POST with a first probe took {} ms",
        started.elapsed().as_millis()
    );
    assert_eq!(status, 201, "{answer}");
    assert_eq!(answer["mode"], "transcode");
    assert_eq!(answer["urls"]["kind"], "hls");
    assert!(!answer.to_string().contains("SECRET"), "{answer}");
    let id = answer["session_id"].as_str().unwrap();
    let session_dir = served.manager.root().join(id);
    assert!(session_dir.exists());

    let master_path = answer["urls"]["play"].as_str().unwrap();
    assert_eq!(master_path, format!("/media/sessions/{id}/master.m3u8"));
    let (status, master) = fetch(served.addr, master_path, bearer).await;
    assert_eq!(status, 200);
    let master = String::from_utf8(master).unwrap();
    assert!(master.contains("media.m3u8"), "{master}");
    let base = format!("/media/sessions/{id}");
    let (status, media) = fetch(served.addr, &format!("{base}/media.m3u8"), bearer).await;
    assert_eq!(status, 200);
    let media = String::from_utf8(media).unwrap();
    let (status, init) = fetch(served.addr, &format!("{base}/init.mp4"), bearer).await;
    assert_eq!(status, 200);
    assert!(contains(&init, "ftyp"), "that isn't an MP4");
    let segment_uri = media.lines().find(|l| l.ends_with(".m4s")).unwrap();
    let (status, segment) = fetch(served.addr, &format!("{base}/{segment_uri}"), bearer).await;
    assert_eq!(status, 200);
    assert!(contains(&segment, "moof"), "that isn't a segment");

    // SRV-273 left this open: can an encoded session's output carry the source's title? Nothing the player
    // fetches may hold it.
    for (what, bytes) in [
        ("the master playlist", master.as_bytes()),
        ("the media playlist", media.as_bytes()),
        ("the init segment", &init[..]),
        ("a segment", &segment[..]),
    ] {
        for word in ["SECRETTITLE", "SECRETCOMMENT", "SECRETTRACK", "SECRETFILE"] {
            assert!(!contains(bytes, word), "{what} holds {word}");
        }
    }

    let stop = answer["urls"]["stop"].as_str().unwrap();
    let stopped = open(served.addr, "DELETE", stop, bearer, None).await;
    assert_eq!(stopped.status, 204);
    assert!(served.manager.get(id).is_none());
    assert!(!session_dir.exists(), "stopping left its folder");
    assert_eq!(fetch(served.addr, master_path, bearer).await.0, 404);
    assert_eq!(served.app.playback.session_count(), 0);
}

/// SRV-292: how a session converts, as the owner's admin list shows it.
async fn conversion_seen(served: &Served, id: &str) -> (Value, Value) {
    let owner = served.app.owner.clone().unwrap();
    let (status, _, body) = served
        .app
        .send(
            "GET",
            "/api/v1/admin/playback-sessions",
            None,
            Some(token(&owner)),
        )
        .await;
    assert_eq!(status, axum::http::StatusCode::OK, "{body}");
    let session = body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("{id} isn't listed: {body}"));
    (session["conversion"].clone(), body["resources"].clone())
}

/// Two minutes of 720p H.264 and AAC, long enough to keep FFmpeg busy while it reports how fast it goes.
async fn long_h264_film(tools: &FfmpegTools, out: &Path) {
    let encoder = real_report(tools)
        .await
        .choose(VideoCodec::H264, 8)
        .expect("every supported build has an H.264 encoder")
        .info;
    let run = mp_transcode::ffmpeg::capture_for(
        &tools.ffmpeg,
        [
            "-hide_banner",
            "-v",
            "error",
            "-y",
            "-filter_complex",
            "testsrc2=s=1280x720:r=24:d=120,format=yuv420p[v];sine=frequency=440:duration=120[a]",
            "-map",
            "[v]",
            "-map",
            "[a]",
            "-c:v",
            encoder.name,
            "-b:v",
            "2M",
            "-g",
            "48",
            "-c:a",
            "aac",
            out.to_str().unwrap(),
        ],
        Duration::from_secs(300),
    )
    .await
    .unwrap();
    assert!(run.success, "{}", run.stderr);
}

/// SRV-292 and SRV-293 with real FFmpeg: an admin sees that the picture is encoded, from what to what,
/// by which encoder and whether that's hardware, that the sound is copied, and how fast FFmpeg goes
/// while it runs. The machine's figures count FFmpeg while it does.
#[tokio::test]
async fn an_admin_sees_how_an_encoded_session_converts_and_how_fast() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let bearer = token(&viewer);
    let path = folder_of(&served.library).join("film.mkv");
    long_h264_film(&tools, &path).await;
    let file = store_row(&served.app, &served.library, "film.mkv", "matroska,webm").await;
    // The device could play the picture as it is, so the person asks for it converted.
    let mut body = start_body(&file, &hls_h264_device());
    let choice = core_decision::UserChoice {
        convert_video: true,
        ..Default::default()
    };
    body["choice"] = serde_json::to_value(choice).unwrap();
    let (status, answer) = start(&served, bearer, &body).await;
    assert_eq!(status, 201, "{answer}");
    assert_eq!(answer["mode"], "transcode", "{answer}");
    let id = answer["session_id"].as_str().unwrap();
    let base = format!("/media/sessions/{id}");
    let (status, _) = fetch(served.addr, &format!("{base}/master.m3u8"), bearer).await;
    assert_eq!(status, 200);

    let chosen = real_report(&tools)
        .await
        .choose(VideoCodec::H264, 8)
        .unwrap()
        .info;
    let deadline = Instant::now() + Duration::from_secs(30);
    let (conversion, resources) = loop {
        let (conversion, resources) = conversion_seen(&served, id).await;
        if conversion.get("speed").is_some() {
            break (conversion, resources);
        }
        assert!(
            Instant::now() < deadline,
            "no speed while FFmpeg ran: {conversion}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    eprintln!("  an encode as an admin sees it: {conversion}");
    eprintln!("  the machine meanwhile: {resources}");
    assert_eq!(conversion["container"], "hls");
    assert_eq!(conversion["video"]["work"], "encode");
    assert_eq!(conversion["video"]["source_codec"], "h264");
    assert_eq!(conversion["video"]["target_codec"], "h264");
    assert!(
        conversion["video"]["width"].as_u64().unwrap() > 0,
        "{conversion}"
    );
    assert!(
        conversion["video"]["height"].as_u64().unwrap() > 0,
        "{conversion}"
    );
    assert_eq!(conversion["audio"]["work"], "copy");
    assert_eq!(conversion["audio"]["source_codec"], "aac");
    assert_eq!(conversion["audio"]["target_codec"], "aac");
    assert_eq!(conversion["encoder"]["name"], chosen.name);
    assert_eq!(
        conversion["encoder"]["hardware"],
        chosen.backend != mp_transcode::Backend::Software
    );
    let speed = conversion["speed"].as_f64().unwrap();
    assert!(speed > 0.0 && speed < 10_000.0, "{conversion}");
    assert!(conversion["frames_per_second"].as_f64().unwrap() >= 0.0);
    assert!(
        resources["ffmpeg_processes"].as_u64().unwrap() >= 1,
        "{resources}"
    );
    served.app.playback.stop_all().await;
}

/// Where a URI in a playlist leads, from the playlist's own path: the same folder, and its own query.
fn resolve(playlist: &str, uri: &str) -> String {
    let path = playlist.split('?').next().unwrap();
    let folder = &path[..=path.rfind('/').unwrap()];
    format!("{folder}{uri}")
}

/// Every URI a playlist lists: its plain lines and each `URI="..."` in a tag.
fn uris_in(playlist: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in playlist.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if line.starts_with('#') {
            for part in line.split("URI=\"").skip(1) {
                out.push(part.split('"').next().unwrap().to_owned());
            }
        } else {
            out.push(line.to_owned());
        }
    }
    out
}

/// SRV-223: a receiver given only the signed master playlist's URL, and no header ever, plays the whole
/// session down to its last segment. Then the device that started it signs out, and the next fetch fails.
#[tokio::test]
async fn a_receiver_plays_a_signed_session_with_no_header_until_its_device_signs_out() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let bearer = token(&viewer);
    let path = folder_of(&served.library).join("film.mkv");
    clip_needing_an_encode(&tools, &path).await;
    let file = store_row(&served.app, &served.library, "film.mkv", "matroska,webm").await;
    let (status, answer) = start(&served, bearer, &start_body(&file, &hls_h264_device())).await;
    assert_eq!(status, 201, "{answer}");
    assert_eq!(answer["urls"]["kind"], "hls");
    let signed = answer["urls"]["signed_play"].as_str().unwrap();
    let link = signed.split_once("?sig=").unwrap().1;

    let (status, master) = fetch(served.addr, signed, "").await;
    assert_eq!(status, 200);
    let master = String::from_utf8(master).unwrap();
    let media_uris = uris_in(&master);
    assert_eq!(media_uris, [format!("media.m3u8?sig={link}")], "{master}");
    let media_path = resolve(signed, &media_uris[0]);
    let (status, media) = fetch(served.addr, &media_path, "").await;
    assert_eq!(status, 200);
    let media = String::from_utf8(media).unwrap();
    let listed = uris_in(&media);
    assert!(listed.len() >= 2, "{media}");
    assert!(
        listed
            .iter()
            .all(|uri| uri.ends_with(&format!("?sig={link}"))),
        "{media}"
    );
    let mut fetched = 0;
    for uri in &listed {
        let (status, bytes) = fetch(served.addr, &resolve(&media_path, uri), "").await;
        assert_eq!(status, 200, "{uri}");
        let box_name = if uri.starts_with("init.mp4") {
            "ftyp"
        } else {
            "moof"
        };
        assert!(contains(&bytes, box_name), "{uri} isn't what it says");
        fetched += 1;
    }
    eprintln!("  fetched {fetched} signed URIs with no header");
    // The bearer URLs still need the header.
    let (status, _) = fetch(served.addr, answer["urls"]["play"].as_str().unwrap(), "").await;
    assert_eq!(status, 401);

    let revoke = format!(
        "/api/v1/devices/{}/revoke",
        viewer["device_id"].as_str().unwrap()
    );
    let (status, _, _) = served.app.call("POST", &revoke, None, true).await;
    assert_eq!(status, 204);
    let last = resolve(&media_path, listed.last().unwrap());
    assert_eq!(fetch(served.addr, &last, "").await.0, 401);
    assert_eq!(fetch(served.addr, signed, "").await.0, 401);
    served.app.playback.stop_all().await;
}

/// Four seconds of H.264, made by whichever encoder passed, in Matroska, with a sine wave in `sound`, and a
/// title that mustn't get out.
async fn h264_film(tools: &FfmpegTools, out: &Path, sound: &str) {
    let report = real_report(tools).await;
    let Some(encoder) = report.choose(VideoCodec::H264, 8) else {
        panic!("no H.264 encoder passed, and every supported build has one");
    };
    let run = mp_transcode::ffmpeg::capture_for(
        &tools.ffmpeg,
        [
            "-hide_banner",
            "-v",
            "error",
            "-y",
            "-filter_complex",
            "testsrc2=s=640x360:r=24:d=4,format=yuv420p[v];sine=frequency=440:duration=4[a]",
            "-map",
            "[v]",
            "-map",
            "[a]",
            "-c:v",
            encoder.info.name,
            "-b:v",
            "2M",
            "-g",
            "24",
            "-c:a",
            sound,
            "-metadata",
            "title=SECRETTITLE of the film",
            out.to_str().unwrap(),
        ],
        Duration::from_secs(60),
    )
    .await
    .unwrap();
    assert!(run.success, "{}", run.stderr);
}

/// Each packet of one stream, in decode order: its size and its bytes' MD5, from FFmpeg's `framemd5` with
/// `-c copy`, so nothing is decoded.
async fn packet_hashes(tools: &FfmpegTools, file: &Path, stream: &str) -> Vec<String> {
    let run = mp_transcode::ffmpeg::capture_for(
        &tools.ffmpeg,
        [
            "-hide_banner",
            "-nostdin",
            "-v",
            "error",
            "-i",
            file.to_str().unwrap(),
            "-map",
            stream,
            "-c",
            "copy",
            "-f",
            "framemd5",
            "-",
        ],
        Duration::from_secs(60),
    )
    .await
    .unwrap();
    assert!(run.success, "{}", run.stderr);
    run.stdout
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| {
            let f: Vec<&str> = l.split(',').map(str::trim).collect();
            format!("{} {}", f[4], f[5])
        })
        .collect()
}

/// What a player fetches from an HLS answer: the master playlist, the media playlist, the init segment
/// and every segment, joined into one file as it would play them.
async fn fetch_all_of(
    served: &Served,
    answer: &Value,
    bearer: &str,
    into: &Path,
) -> (String, String) {
    let master_path = answer["urls"]["play"].as_str().unwrap();
    let (status, master) = fetch(served.addr, master_path, bearer).await;
    assert_eq!(status, 200);
    let master = String::from_utf8(master).unwrap();
    let base = master_path.trim_end_matches("master.m3u8");
    let (status, media) = fetch(served.addr, &format!("{base}media.m3u8"), bearer).await;
    assert_eq!(status, 200);
    let media = String::from_utf8(media).unwrap();
    let (status, mut all) = fetch(served.addr, &format!("{base}init.mp4"), bearer).await;
    assert_eq!(status, 200);
    for uri in media.lines().filter(|l| l.ends_with(".m4s")) {
        let (status, segment) = fetch(served.addr, &format!("{base}{uri}"), bearer).await;
        assert_eq!(status, 200, "{uri}");
        all.extend(segment);
    }
    for (what, bytes) in [
        ("the playlists", format!("{master}{media}").into_bytes()),
        ("the media", all.clone()),
    ] {
        for word in ["SECRETTITLE", "SECRETFILE"] {
            assert!(!contains(&bytes, word), "{what} hold {word}");
        }
    }
    std::fs::write(into, all).unwrap();
    (master, media)
}

/// SRV-074: a film that only needs a new container gets one. POST, then everything a player fetches, and
/// every picture packet is the source's own, byte for byte, so nothing was re-encoded. The sound is copied
/// too.
#[tokio::test]
async fn a_film_that_only_needs_a_remux_is_remuxed_and_its_picture_untouched() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let bearer = token(&viewer);
    let path = folder_of(&served.library).join("SECRETFILE.mkv");
    h264_film(&tools, &path, "aac").await;
    let file = store_row(
        &served.app,
        &served.library,
        "SECRETFILE.mkv",
        "matroska,webm",
    )
    .await;
    let (status, answer) = start(&served, bearer, &start_body(&file, &hls_h264_device())).await;
    assert_eq!(status, 201, "{answer}");
    assert_eq!(answer["mode"], "direct_stream", "{answer}");
    assert_eq!(answer["plan"]["video"], "Copy", "{answer}");
    assert_eq!(answer["plan"]["audio"]["Copy"]["track"], 1, "{answer}");
    assert_eq!(answer["urls"]["kind"], "hls");
    let codes = codes(&answer);
    assert!(
        !codes.contains(&"ROUTE.CONVERTED_INSTEAD".to_owned()),
        "{codes:?}"
    );
    assert!(!codes.contains(&"ROUTE.NOT_BUILT".to_owned()), "{codes:?}");
    assert!(!answer.to_string().contains("SECRET"), "{answer}");
    let id = answer["session_id"].as_str().unwrap();
    assert!(matches!(
        served.manager.get(id),
        Some(mp_transcode::ActiveSession::Remux(_))
    ));
    // SRV-292: the picture and sound are copied, and nothing is encoded, so there's no encoder or speed.
    let (conversion, _) = conversion_seen(&served, id).await;
    assert_eq!(conversion["container"], "hls", "{conversion}");
    assert_eq!(conversion["video"]["work"], "copy", "{conversion}");
    assert_eq!(conversion["video"]["source_codec"], "h264", "{conversion}");
    assert_eq!(conversion["video"]["target_codec"], "h264", "{conversion}");
    assert_eq!(conversion["audio"]["work"], "copy", "{conversion}");
    for absent in ["encoder", "speed", "frames_per_second"] {
        assert!(conversion.get(absent).is_none(), "{absent}: {conversion}");
    }
    let scratch = tempfile::tempdir().unwrap();
    let whole = scratch.path().join("played.mp4");
    let (master, _) = fetch_all_of(&served, &answer, bearer, &whole).await;
    assert!(master.contains("CODECS=\"avc1."), "{master}");
    assert!(master.contains(",mp4a.40.2\""), "{master}");
    assert!(master.contains("VIDEO-RANGE=SDR"), "{master}");
    let source = packet_hashes(&tools, &path, "0:v:0").await;
    assert!(source.len() >= 90, "{} pictures", source.len());
    assert_eq!(
        packet_hashes(&tools, &whole, "0:v:0").await,
        source,
        "the picture changed"
    );
    assert_eq!(
        packet_hashes(&tools, &whole, "0:a:0").await,
        packet_hashes(&tools, &path, "0:a:0").await,
        "the sound changed"
    );
    let stopped = open(
        served.addr,
        "DELETE",
        answer["urls"]["stop"].as_str().unwrap(),
        bearer,
        None,
    )
    .await;
    assert_eq!(stopped.status, 204);
    assert!(served.manager.get(id).is_none());
    assert_eq!(served.app.playback.session_count(), 0);
}

/// SRV-079: sound the device can't play is converted, and the picture is still the source's own packets.
#[tokio::test]
async fn sound_only_is_converted_and_the_picture_untouched() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let bearer = token(&viewer);
    let path = folder_of(&served.library).join("film.mkv");
    h264_film(&tools, &path, "ac3").await;
    let file = store_row(&served.app, &served.library, "film.mkv", "matroska,webm").await;
    let (status, answer) = start(&served, bearer, &start_body(&file, &hls_h264_device())).await;
    assert_eq!(status, 201, "{answer}");
    assert_eq!(answer["mode"], "direct_stream", "{answer}");
    assert_eq!(answer["plan"]["video"], "Copy", "{answer}");
    assert_eq!(
        answer["plan"]["audio"]["Transcode"]["codec"], "Aac",
        "{answer}"
    );
    let codes = codes(&answer);
    assert!(
        !codes.contains(&"ROUTE.CONVERTED_INSTEAD".to_owned()),
        "{codes:?}"
    );
    // SRV-292: an admin sees the picture copied and the sound encoded from AC-3 to stereo AAC.
    let (conversion, _) = conversion_seen(&served, answer["session_id"].as_str().unwrap()).await;
    assert_eq!(conversion["video"]["work"], "copy", "{conversion}");
    assert_eq!(conversion["audio"]["work"], "encode", "{conversion}");
    assert_eq!(conversion["audio"]["source_codec"], "ac3", "{conversion}");
    assert_eq!(conversion["audio"]["target_codec"], "aac", "{conversion}");
    // The clip's sound is one channel, and converting keeps it at one.
    assert_eq!(conversion["audio"]["channels"], 1, "{conversion}");
    assert!(conversion.get("encoder").is_none(), "{conversion}");
    let scratch = tempfile::tempdir().unwrap();
    let whole = scratch.path().join("played.mp4");
    let (master, _) = fetch_all_of(&served, &answer, bearer, &whole).await;
    assert!(master.contains(",mp4a.40.2\""), "{master}");
    assert_eq!(
        packet_hashes(&tools, &whole, "0:v:0").await,
        packet_hashes(&tools, &path, "0:v:0").await,
        "the picture changed"
    );
    let probe = mp_transcode::ffmpeg::capture_for(
        &tools.ffprobe,
        [
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=codec_name",
            "-of",
            "csv=p=0",
            whole.to_str().unwrap(),
        ],
        Duration::from_secs(20),
    )
    .await
    .unwrap();
    assert_eq!(probe.stdout.trim(), "aac");
    served.app.playback.stop_all().await;
}

/// The Dolby Vision rewrite, from the real probe to a real segment.
#[tokio::test]
async fn a_dolby_vision_film_is_rewritten_and_plays_as_hls() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let bearer = token(&viewer);
    let clip = p7_clip(Layer::Mel, &[]).unwrap();
    let file = add_file(&served.app, &served.library, "film.mkv", &clip).await;
    let (status, answer) = start(&served, bearer, &start_body(&file, &dv_profile8_device())).await;
    assert_eq!(status, 201, "{answer}");
    assert_eq!(answer["mode"], "direct_stream");
    assert_eq!(
        answer["plan"]["video"]["DvRewrite"]["to"], "P8_1",
        "{answer}"
    );
    let codes = codes(&answer);
    assert!(
        codes.contains(&"DV.PROFILE7_CONVERTED".to_owned()),
        "{codes:?}"
    );
    // A plain probe can't tell which kind of second layer this is, and that's never read as a yes.
    assert!(
        codes.contains(&"DV.ENHANCEMENT_LAYER_UNKNOWN".to_owned()),
        "{codes:?}"
    );
    let id = answer["session_id"].as_str().unwrap();
    let base = format!("/media/sessions/{id}");
    let (status, master) = fetch(served.addr, &format!("{base}/master.m3u8"), bearer).await;
    assert_eq!(status, 200);
    assert!(
        contains(&master, "VIDEO-RANGE"),
        "{}",
        String::from_utf8_lossy(&master)
    );
    let (status, init) = fetch(served.addr, &format!("{base}/init.mp4"), bearer).await;
    assert_eq!(status, 200);
    mp_transcode::dv_remux::check_init(&init).unwrap();
    let (status, segment) = fetch(served.addr, &format!("{base}/seg/00000.m4s"), bearer).await;
    assert_eq!(status, 200);
    assert!(contains(&segment, "moof"));
    let stopped = open(
        served.addr,
        "DELETE",
        answer["urls"]["stop"].as_str().unwrap(),
        bearer,
        None,
    )
    .await;
    assert_eq!(stopped.status, 204);
}

/// TrueHD and Dolby Vision go as one Matroska stream, read to its end, and then a new start on the same
/// device takes over from a running one and its FFmpeg goes.
#[tokio::test]
async fn a_matroska_stream_arrives_and_starting_again_stops_it() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let bearer = token(&viewer);
    let short = p7_clip_with_sound(Layer::Mel, &[], 1, &truehd_blocks(1, 1)).unwrap();
    let file = add_file(&served.app, &served.library, "film.mkv", &short).await;
    let body = start_body(&file, &passthrough_receiver());
    let (status, answer) = start(&served, bearer, &body).await;
    assert_eq!(status, 201, "{answer}");
    assert_eq!(answer["urls"]["kind"], "matroska", "{answer}");
    // SRV-292: an admin sees one Matroska stream, with the Dolby Vision rewritten and TrueHD copied.
    let (conversion, _) = conversion_seen(&served, answer["session_id"].as_str().unwrap()).await;
    assert_eq!(conversion["container"], "matroska", "{conversion}");
    assert_eq!(
        conversion["video"]["work"], "dolby_vision_rewrite",
        "{conversion}"
    );
    assert_eq!(conversion["video"]["source_codec"], "hevc", "{conversion}");
    assert_eq!(conversion["video"]["target_codec"], "hevc", "{conversion}");
    assert_eq!(
        conversion["audio"]["source_codec"], "truehd",
        "{conversion}"
    );
    assert_eq!(conversion["audio"]["work"], "copy", "{conversion}");
    let play = answer["urls"]["play"].as_str().unwrap();
    let whole = open(served.addr, "GET", play, bearer, None).await;
    assert_eq!(whole.status, 200);
    let bytes = whole.bytes().await;
    let frames = mp_dovi::read_video_packets(&bytes).unwrap().packets;
    assert!(!frames.is_empty());
    let status_path = answer["urls"]["stream_status"].as_str().unwrap();
    let (status, report) = fetch(served.addr, status_path, bearer).await;
    assert_eq!(status, 200);
    let report: Value = serde_json::from_slice(&report).unwrap();
    assert_eq!(report["ended_whole"], true, "{report}");

    // Now one that's still running when the next start comes. It's far bigger than every buffer between
    // the reader and this test, and nothing reads it, so it can't have finished.
    let long = p7_clip_with_sound(Layer::Mel, &[], 800, &truehd_blocks(1, 1)).unwrap();
    let long_file = add_file(&served.app, &served.library, "long.mkv", &long).await;
    let body = start_body(&long_file, &passthrough_receiver());
    let (status, again) = start(&served, bearer, &body).await;
    assert_eq!(status, 201, "{again}");
    let id = again["session_id"].as_str().unwrap();
    assert!(
        served
            .manager
            .get(answer["session_id"].as_str().unwrap())
            .is_none(),
        "the session before it is still there"
    );
    let running = open(
        served.addr,
        "GET",
        again["urls"]["play"].as_str().unwrap(),
        bearer,
        None,
    )
    .await;
    assert_eq!(running.status, 200);
    let Some(mp_transcode::ActiveSession::DolbyVisionMatroska(live)) = served.manager.get(id)
    else {
        panic!("that isn't a Matroska session");
    };
    let pid = live.reader_pid().expect("no reader running");
    assert_eq!(live.active_runs(), 1);

    // Back from a pause, at its position: the running one goes, and so does its FFmpeg.
    let mut resume = body.clone();
    resume["start_ms"] = 1000.into();
    let (status, third) = start(&served, bearer, &resume).await;
    assert_eq!(status, 201, "{third}");
    assert_ne!(third["session_id"], again["session_id"]);
    assert!(
        served.manager.get(id).is_none(),
        "the old one is still there"
    );
    assert_eq!(live.active_runs(), 0, "its FFmpeg is still running");
    assert!(process_is_gone(pid), "FFmpeg outlived the new start");
    assert_eq!(
        fetch(
            served.addr,
            again["urls"]["stream_status"].as_str().unwrap(),
            bearer
        )
        .await
        .0,
        404
    );
    drop(running);
    assert_eq!(served.app.playback.session_count(), 1);
    served.app.playback.stop_all().await;
}

/// SRV-283: an HDR10 film with a profile 8 record and TrueHD, in an MP4 the device can't read. It goes as
/// a plain Matroska stream: POST, then the stream to its end, and every picture packet and every TrueHD
/// packet is the source's own, byte for byte. Nothing converted it, the answer says nothing of routes
/// that aren't built, and the source's title reaches neither the answer nor the stream.
#[tokio::test]
async fn a_plain_film_with_truehd_streams_as_matroska_with_picture_and_sound_untouched() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let bearer = token(&viewer);
    let scratch = tempfile::tempdir().unwrap();
    let sound = truehd_blocks(1, 1);
    let clip = plain_hevc_clip_with_sound(Some(Colour::hdr10()), true, 1, &sound).unwrap();
    let mkv = scratch.path().join("film.mkv");
    std::fs::write(&mkv, &clip).unwrap();
    let path = folder_of(&served.library).join("SECRETFILE.mp4");
    let run = mp_transcode::ffmpeg::capture_for(
        &tools.ffmpeg,
        [
            "-hide_banner",
            "-v",
            "error",
            "-y",
            "-i",
            mkv.to_str().unwrap(),
            "-c",
            "copy",
            "-strict",
            "-2",
            "-tag:v",
            "hvc1",
            "-metadata",
            "title=SECRETTITLE of the film",
            "-metadata:s:a:0",
            "title=SECRETTRACK",
            path.to_str().unwrap(),
        ],
        Duration::from_secs(60),
    )
    .await
    .unwrap();
    assert!(run.success, "{}", run.stderr);
    let file = store_row(
        &served.app,
        &served.library,
        "SECRETFILE.mp4",
        "mov,mp4,m4a,3gp,3g2,mj2",
    )
    .await;
    // A receiver that takes TrueHD whole and profile 8.1, and reads Matroska but not MP4.
    let mut device = passthrough_receiver();
    device.engines[0]
        .containers
        .retain(|c| c.value != Container::Mp4);
    let (status, answer) = start(&served, bearer, &start_body(&file, &device)).await;
    assert_eq!(status, 201, "{answer}");
    assert_eq!(answer["mode"], "direct_stream", "{answer}");
    assert_eq!(answer["urls"]["kind"], "matroska", "{answer}");
    assert_eq!(answer["plan"]["video"], "Copy", "{answer}");
    assert_eq!(
        answer["plan"]["audio"]["Passthrough"]["bitstream"], "TrueHd",
        "{answer}"
    );
    assert_eq!(answer["plan"]["expected"]["picture"], "dolby_vision");
    assert_eq!(answer["plan"]["expected"]["has_atmos"], false);
    let codes = codes(&answer);
    for code in [
        "ROUTE.NOT_BUILT",
        "ROUTE.CONVERTED_INSTEAD",
        "AUDIO.ATMOS_LOST",
    ] {
        assert!(!codes.contains(&code.to_owned()), "{codes:?}");
    }
    assert!(!answer.to_string().contains("SECRET"), "{answer}");
    let id = answer["session_id"].as_str().unwrap();
    assert!(matches!(
        served.manager.get(id),
        Some(mp_transcode::ActiveSession::PlainMatroska(_))
    ));

    let play = answer["urls"]["play"].as_str().unwrap();
    assert_eq!(play, format!("/media/sessions/{id}/stream.mkv"));
    let whole = open(served.addr, "GET", play, bearer, None).await;
    assert_eq!(whole.status, 200);
    assert!(whole.chunked());
    let bytes = whole.bytes().await;
    for word in ["SECRETTITLE", "SECRETTRACK", "SECRETFILE"] {
        assert!(!contains(&bytes, word), "the stream holds {word}");
    }
    // The picture, by our own reader, against the clip the MP4 was made from: bytes and times.
    let source = mp_dovi::read_video_packets(&clip).unwrap().packets;
    let got = mp_dovi::read_video_packets(&bytes).unwrap();
    let source_times: Vec<i64> = source.iter().map(|f| f.0).collect();
    let got_times: Vec<i64> = got.packets.iter().map(|f| f.0).collect();
    assert_eq!(got_times, source_times, "the picture's times changed");
    assert!(
        got.packets.iter().zip(&source).all(|(a, b)| a.2 == b.2),
        "the picture changed"
    );
    assert!(got.track_entry.windows(4).any(|w| w == b"dvvC"));
    // The sound, every packet's bytes, against the clip's.
    let got_sound = mp_dovi::read_track_blocks(&bytes, 2).unwrap();
    assert_eq!(got_sound.len(), sound.len());
    assert!(
        got_sound.iter().zip(&sound).all(|(a, b)| a.2 == b.2),
        "the sound changed"
    );
    // And by FFmpeg's reading of both files, which shares nothing with ours.
    let streamed = scratch.path().join("streamed.mkv");
    std::fs::write(&streamed, &bytes).unwrap();
    for stream in ["0:v:0", "0:a:0"] {
        assert_eq!(
            packet_hashes(&tools, &streamed, stream).await,
            packet_hashes(&tools, &path, stream).await,
            "{stream} changed"
        );
    }
    let status_path = answer["urls"]["stream_status"].as_str().unwrap();
    let (status, report) = fetch(served.addr, status_path, bearer).await;
    assert_eq!(status, 200);
    let report: Value = serde_json::from_slice(&report).unwrap();
    assert_eq!(report["ended_whole"], true, "{report}");
    assert_eq!(report["failure"], Value::Null, "{report}");
    let stopped = open(
        served.addr,
        "DELETE",
        answer["urls"]["stop"].as_str().unwrap(),
        bearer,
        None,
    )
    .await;
    assert_eq!(stopped.status, 204);
    assert!(served.manager.get(id).is_none());
    assert_eq!(served.app.playback.session_count(), 0);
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

/// Direct play with the real probe: the file comes back as it is, and FFmpeg isn't started. What a probe adds
/// to a start shows up here, with `--nocapture`.
#[tokio::test]
async fn direct_play_with_the_real_probe_gives_the_file_back_and_says_what_it_cost() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let bearer = token(&viewer);
    let clip = p7_clip_repeated(Layer::Mel, 40).unwrap();
    let file = add_file(&served.app, &served.library, "film.mkv", &clip).await;
    let body = start_body(&file, &hdr10_tv());
    let first_started = Instant::now();
    let (status, answer) = start(&served, bearer, &body).await;
    let first = first_started.elapsed();
    assert_eq!(status, 201, "{answer}");
    assert_eq!(answer["mode"], "direct_play", "{answer}");
    let second_started = Instant::now();
    let (status, again) = start(&served, bearer, &body).await;
    let second = second_started.elapsed();
    assert_eq!(status, 201, "{again}");
    eprintln!(
        "  a start on a {} KiB clip: {} ms with the probe, {} ms with its answer remembered",
        clip.len() / 1024,
        first.as_millis(),
        second.as_millis()
    );
    // The second start on this device replaced the first, so only the second's file reads (SRV-290).
    let (status, _) = fetch(
        served.addr,
        answer["urls"]["play"].as_str().unwrap(),
        bearer,
    )
    .await;
    assert_eq!(status, 404);
    let (status, bytes) = fetch(served.addr, again["urls"]["play"].as_str().unwrap(), bearer).await;
    assert_eq!(status, 200);
    assert!(bytes == clip, "the bytes differ");
    assert!(
        served
            .manager
            .get(again["session_id"].as_str().unwrap())
            .is_none()
    );
    served.app.playback.stop_all().await;
}

/// What the probe reads off a real file reaches the plan. A real probe can't say Atmos, because this
/// file's TrueHD doesn't say so, and it must not guess.
#[tokio::test]
async fn a_real_probe_doesnt_guess_atmos() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let bearer = token(&viewer);
    let clip = p7_clip_with_sound(Layer::Mel, &[], 1, &truehd_blocks(1, 1)).unwrap();
    let file = add_file(&served.app, &served.library, "film.mkv", &clip).await;
    let (status, answer) =
        start(&served, bearer, &start_body(&file, &passthrough_receiver())).await;
    assert_eq!(status, 201, "{answer}");
    assert_eq!(answer["plan"]["expected"]["has_atmos"], false, "{answer}");
    served.app.playback.stop_all().await;
}

/// The server's own way of finding out what it can do, in the background: until it's done a start is told
/// to wait, and then it works.
#[tokio::test]
async fn the_self_test_runs_in_the_background_and_then_starts_work() {
    let Some(tools) = tools() else { return };
    let folder = tempfile::tempdir().unwrap();
    let manager = Arc::new(SessionManager::new(
        tools.clone(),
        folder.path().join("sessions"),
        SessionConfig::default(),
    ));
    let playback = Arc::new(Playback::new(manager));
    assert!(playback.learned_nothing_yet());
    let started = Instant::now();
    let learning = tokio::spawn(playback.clone().learn_abilities());
    // Handing it to the runtime took no time at all, which is the point.
    assert!(started.elapsed() < Duration::from_millis(100));
    learning.await.unwrap();
    assert!(!playback.learned_nothing_yet());
    eprintln!(
        "  the self-test took {} ms in the background",
        started.elapsed().as_millis()
    );
}

/// SRV-100: SubRip and SubStation Alpha tracks inside a film come out through the real FFmpeg, and are
/// served as WebVTT, the styling dropped. The subtitles are made up here and muxed into a synthetic film.
#[tokio::test]
async fn subtitle_tracks_inside_a_film_are_pulled_out_and_served_as_webvtt() {
    let Some(tools) = tools() else { return };
    let served = serve(&tools).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let bearer = token(&viewer);
    let work = tempfile::tempdir().unwrap();
    let base = work.path().join("base.mkv");
    h264_film(&tools, &base, "aac").await;
    let srt = work.path().join("en.srt");
    std::fs::write(
        &srt,
        "1\n00:00:01,000 --> 00:00:02,000\nHello & <b>welcome</b>\n\n2\n00:00:02,500 --> 00:00:03,250\nSecond\nline\n",
    )
    .unwrap();
    let ass = work.path().join("fr.ass");
    std::fs::write(
        &ass,
        "[Script Info]\nScriptType: v4.00+\n\n[V4+ Styles]\n\
         Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Default,Arial,20,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,0,2,10,10,10,1\n\n\
         [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n\
         Dialogue: 0,0:00:01.50,0:00:03.00,Default,,0,0,0,,{\\i1}Bonjour{\\i0}, le\\Nmonde\n",
    )
    .unwrap();
    let film = folder_of(&served.library).join("film.mkv");
    let paths = [&base, &srt, &ass, &film].map(|p| p.to_str().unwrap().to_owned());
    let run = mp_transcode::ffmpeg::capture_for(
        &tools.ffmpeg,
        [
            "-hide_banner",
            "-v",
            "error",
            "-y",
            "-i",
            &paths[0],
            "-i",
            &paths[1],
            "-i",
            &paths[2],
            "-map",
            "0",
            "-map",
            "1",
            "-map",
            "2",
            "-c",
            "copy",
            "-metadata:s:s:0",
            "language=eng",
            "-metadata:s:s:1",
            "language=fre",
            &paths[3],
        ],
        Duration::from_secs(60),
    )
    .await
    .unwrap();
    assert!(run.success, "{}", run.stderr);
    let file = store_row(&served.app, &served.library, "film.mkv", "matroska,webm").await;

    let (status, answer) = start(&served, bearer, &start_body(&file, &hdr10_tv())).await;
    assert_eq!(status, 201, "{answer}");
    let subtitles = answer["subtitles"].as_array().unwrap();
    let ids: Vec<u64> = subtitles
        .iter()
        .map(|s| s["id"].as_u64().unwrap())
        .collect();
    assert_eq!(ids, [2, 3], "{answer}");
    assert_eq!(subtitles[0]["format"], "srt");
    assert_eq!(subtitles[0]["language"], "eng");
    assert_eq!(subtitles[1]["format"], "ass");
    assert_eq!(subtitles[1]["in_play"], answer["mode"] == "direct_play");

    let (status, bytes) = fetch(served.addr, subtitles[0]["url"].as_str().unwrap(), bearer).await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&bytes));
    assert_eq!(
        String::from_utf8(bytes).unwrap(),
        "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello &amp; <b>welcome</b>\n\n\
         00:00:02.500 --> 00:00:03.250\nSecond\nline\n"
    );
    let (status, bytes) = fetch(served.addr, subtitles[1]["url"].as_str().unwrap(), bearer).await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&bytes));
    assert_eq!(
        String::from_utf8(bytes).unwrap(),
        "WEBVTT\n\n00:00:01.500 --> 00:00:03.000\nBonjour, le\nmonde\n"
    );
    served.app.playback.stop_all().await;
}
