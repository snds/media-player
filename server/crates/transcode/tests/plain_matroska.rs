//! SRV-283: a film whose picture needs nothing done, as one live Matroska stream, with its TrueHD copied.
//!
//! The same checks as SRV-264's `dv_matroska.rs`, with nothing converted: every picture packet and every
//! TrueHD packet arrives byte for byte with the source's times, from the start and after seeks; the
//! header keeps the colour tags, HDR10's static metadata and a profile 8 record; a seek opens on the
//! right keyframe; `Range` and `HEAD` do what `http.rs` says; and a failure cuts the body.
//!
//! The clips are synthetic. HEVC is `mp_dovi::synth`'s base clip, with B-frames and RASL frames, with
//! colour tags written into its header, and for profile 8 a `dvvC` record and upstream's profile 8 RPU
//! sample in each frame. H.264 with B-frames is `fixtures/h264-bframes.mp4`. TrueHD is the synthetic
//! tone in `mp_dovi`'s fixtures, so no TrueHD encoder is needed, and the LGPL build has none. MP4 sources
//! are made from those by FFmpeg, with `-c copy`. Nothing here decodes TrueHD or Dolby Vision, shows a
//! picture, or uses any player but FFmpeg reading the stream.
//!
//! Streams are read back with `support/mkv_read.rs`, which shares nothing with `mp_dovi` or FFmpeg, and
//! with ffprobe. The source is read directly, not through FFmpeg.
//!
//! These need an LGPL FFmpeg. With none, each prints SKIPPED and passes, and `MP_REQUIRE_TRANSCODE=1`
//! turns the skip into a failure.

mod support;

use std::io::Cursor;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use core_capabilities::{CAPS_SCHEMA_VERSION, DeviceCaps, DeviceModel};
use core_decision::{
    AudioAction, Delivery, FailedRoute, Network, Picture, PlanStatus, Policy, ReasonCode, Request,
    Route, UserChoice, Version, VideoAction, decide,
};
use core_mediainfo::{AudioCodec, Container, VideoCodec};
use mp_dovi::index::{Keyframe, KeyframeIndex};
use mp_dovi::synth::{Colour, SoundBlock, plain_hevc_clip_with_sound, truehd_blocks};
use mp_dovi::{Mutant, Options, StartGate, StreamRewriter};
use mp_transcode::dv_index::load_remux_index;
use mp_transcode::dv_matroska::{MatroskaConfig, MatroskaSession};
use mp_transcode::ffmpeg::capture_for;
use mp_transcode::pipeline::{AudioStep, PlanError, probe_source};
use mp_transcode::plain_matroska::{PlainMatroskaJob, self_test_with};
use mp_transcode::session::{ActiveSession, PlanRoute, SessionConfig, SessionManager};
use mp_transcode::{BuildInfo, FfmpegTools, Licence, SelfTest, SessionError};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use support::mkv_read::{
    Comparison, HttpStream, Layout, MkvReader, Opening, SourceStream, Track, compare_stream,
    copy_layout_faults,
};

const H264_BFRAMES: &str = "tests/fixtures/h264-bframes.mp4";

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

/// A source, and the Matroska file its packets are held to. For a Matroska source they're the same file.
struct Clip {
    /// What the stream is read from.
    path: PathBuf,
    /// A Matroska file with the same packets, read directly for the comparison.
    reference: Vec<u8>,
    codec: VideoCodec,
    sound: Vec<SoundBlock>,
    dir: tempfile::TempDir,
}

fn hevc_clip(colour: Option<Colour>, profile_8: bool, times: usize) -> Clip {
    let dir = tempfile::tempdir().unwrap();
    let sound = truehd_blocks(1, times);
    let reference = plain_hevc_clip_with_sound(colour, profile_8, times, &sound).unwrap();
    let path = dir.path().join("film.mkv");
    std::fs::write(&path, &reference).unwrap();
    Clip {
        path,
        reference,
        codec: VideoCodec::Hevc,
        sound,
        dir,
    }
}

/// The checked-in H.264 clip with the synthetic TrueHD tone, made into Matroska by FFmpeg.
async fn h264_clip(tools: &FfmpegTools) -> Clip {
    let dir = tempfile::tempdir().unwrap();
    let tone = dir.path().join("tone.thd");
    std::fs::write(&tone, mp_dovi::synth::TRUEHD_TONE).unwrap();
    let path = dir.path().join("film.mkv");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join(H264_BFRAMES);
    remux(
        tools,
        &[
            "-i",
            fixture.to_str().unwrap(),
            "-f",
            "truehd",
            "-i",
            tone.to_str().unwrap(),
            "-map",
            "0:v",
            "-map",
            "1:a",
            "-c",
            "copy",
        ],
        &path,
    )
    .await;
    let reference = std::fs::read(&path).unwrap();
    let sound = mp_dovi::read_track_blocks(&reference, 2).unwrap();
    Clip {
        path,
        reference,
        codec: VideoCodec::H264,
        sound,
        dir,
    }
}

/// The same clip's packets in MP4, made by FFmpeg. TrueHD in MP4 is "experimental" to FFmpeg's writer,
/// hence `-strict -2`. Real films with TrueHD in MP4 exist.
///
/// MP4 times TrueHD by its samples, 40 a packet at 48 kHz, where the Matroska clip has each packet's time
/// rounded down to the millisecond. So the MP4's own times are a little different, and right, and a
/// stream from it should carry those. What it's held to is the MP4's packets as FFmpeg's `-c copy` puts
/// them in a Matroska file, and that file is held to the original here: every byte the same, the
/// picture's times the same, and the sound's within the millisecond.
async fn as_mp4(tools: &FfmpegTools, clip: Clip) -> Clip {
    let path = clip.dir.path().join("film.mp4");
    let mut args = vec![
        "-i",
        clip.path.to_str().unwrap(),
        "-c",
        "copy",
        "-strict",
        "-2",
    ];
    if clip.codec == VideoCodec::Hevc {
        args.extend(["-tag:v", "hvc1"]);
    }
    remux(tools, &args, &path).await;
    let back = clip.dir.path().join("from-mp4.mkv");
    remux(tools, &["-i", path.to_str().unwrap(), "-c", "copy"], &back).await;
    let reference = std::fs::read(&back).unwrap();
    let blocks = |file: &[u8], track| mp_dovi::read_track_blocks(file, track).unwrap();
    let (was, now) = (blocks(&clip.reference, 1), blocks(&reference, 1));
    assert_eq!(was.len(), now.len());
    for (n, (a, b)) in was.iter().zip(&now).enumerate() {
        assert_eq!((a.0, &a.2), (b.0, &b.2), "frame {n} through MP4");
    }
    let (was, now) = (blocks(&clip.reference, 2), blocks(&reference, 2));
    assert_eq!(was.len(), now.len());
    for (n, (a, b)) in was.iter().zip(&now).enumerate() {
        assert_eq!(a.2, b.2, "sound packet {n} through MP4");
        assert!(
            (b.0 - a.0).abs() <= 1,
            "sound packet {n}: {} and {}",
            a.0,
            b.0
        );
    }
    let sound = blocks(&reference, 2);
    Clip {
        path,
        reference,
        sound,
        ..clip
    }
}

async fn remux(tools: &FfmpegTools, args: &[&str], out: &Path) {
    let mut all = vec!["-hide_banner", "-nostdin", "-v", "error", "-y"];
    all.extend_from_slice(args);
    all.push(out.to_str().unwrap());
    let run = capture_for(&tools.ffmpeg, all, Duration::from_secs(60))
        .await
        .unwrap();
    assert!(run.success, "{}", run.stderr);
}

fn job(clip: &Clip, options: Options) -> PlainMatroskaJob {
    PlainMatroskaJob {
        source: clip.path.clone(),
        video_stream: 0,
        codec: clip.codec,
        audio: AudioStep::Copy { stream: 1 },
        options,
    }
}

/// A server with this manager, over a real socket.
async fn serve(manager: Arc<SessionManager>) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let app = mp_transcode::http::router(manager);
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    addr
}

struct Served {
    addr: SocketAddr,
    manager: Arc<SessionManager>,
    session: Arc<MatroskaSession>,
    root: tempfile::TempDir,
    base: String,
}

async fn start(tools: &FfmpegTools, job: PlainMatroskaJob) -> Served {
    let root = tempfile::tempdir().unwrap();
    let manager = Arc::new(SessionManager::new(
        tools.clone(),
        root.path().to_owned(),
        SessionConfig::default(),
    ));
    let session = manager.start_plain_matroska(job, 0).await.unwrap();
    let base = format!("/{}", session.id());
    let addr = serve(manager.clone()).await;
    Served {
        addr,
        manager,
        session,
        root,
        base,
    }
}

/// One request, read to its end, off the async workers.
async fn get(addr: SocketAddr, path: &str, extra: &[&str]) -> (Vec<u8>, HttpStream) {
    let path = path.to_owned();
    let extra: Vec<String> = extra.iter().map(|s| (*s).to_owned()).collect();
    tokio::task::spawn_blocking(move || {
        let refs: Vec<&str> = extra.iter().map(String::as_str).collect();
        HttpStream::request(addr, "GET", &path, &refs)
            .unwrap()
            .body()
    })
    .await
    .unwrap()
}

/// The stream's bytes held to the source, frame by frame as the source has them.
fn compare(bytes: &[u8], clip: &Clip, opening: Opening) -> (Comparison, Layout) {
    let width = match clip.codec {
        VideoCodec::Hevc => {
            mp_dovi::read_video_packets(&clip.reference)
                .unwrap()
                .length_size
        }
        _ => 4,
    };
    let mut out = MkvReader::new(Cursor::new(bytes));
    let mut source = SourceStream::copying(
        MkvReader::new(Cursor::new(&clip.reference)),
        1,
        Some(2),
        width,
        opening,
        clip.codec == VideoCodec::H264,
    );
    let c = compare_stream(&mut out, &mut source, None, |_| {});
    (c, out.layout.clone())
}

/// The source's own video track header, by the independent reader.
fn source_track(reference: &[u8]) -> Track {
    let mut reader = MkvReader::new(Cursor::new(reference));
    reader.next_block().unwrap();
    reader
        .layout
        .tracks
        .iter()
        .find(|t| t.kind == 1)
        .unwrap()
        .clone()
}

fn assert_header_kept(layout: &Layout, clip: &Clip) {
    let faults = copy_layout_faults(layout, &source_track(&clip.reference));
    assert!(faults.is_empty(), "{faults:?}");
}

async fn index_of(tools: &FfmpegTools, clip: &Clip) -> KeyframeIndex {
    load_remux_index(tools, &clip.path, 0, None)
        .await
        .unwrap()
        .0
        .keyframes
}

/// Where the stream must open for this keyframe. H.264's leading frames all go, so its first picture is
/// the keyframe's own.
fn opening_at(key: &Keyframe, codec: VideoCodec) -> Opening {
    Opening::Keyframe {
        key_ms: key.pts_ms,
        sound_from_ms: first_picture(key, codec),
    }
}

fn first_picture(key: &Keyframe, codec: VideoCodec) -> i64 {
    match codec {
        VideoCodec::H264 => key.pts_ms,
        _ => key.earliest_decodable_ms,
    }
}

/// Every packet of a file, as ffprobe's own reader sees it: stream, time, and a hash of its bytes.
async fn ffprobe_packets(tools: &FfmpegTools, file: &Path) -> Vec<(u32, i64, String)> {
    let path = file.to_string_lossy().into_owned();
    let run = capture_for(
        &tools.ffprobe,
        [
            "-v",
            "error",
            "-show_data_hash",
            "sha256",
            "-show_entries",
            "packet=stream_index,pts_time,data_hash",
            "-of",
            "csv=p=0",
            &path,
        ],
        Duration::from_secs(60),
    )
    .await
    .unwrap();
    assert!(run.success, "{}", run.stderr);
    run.stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let mut parts = line.split(',');
            let stream = parts.next().unwrap().parse().unwrap();
            let seconds: f64 = parts.next().unwrap().parse().unwrap();
            let hash = parts
                .next()
                .unwrap()
                .trim_start_matches("SHA256:")
                .to_owned();
            (stream, (seconds * 1000.0).round() as i64, hash)
        })
        .collect()
}

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What ffprobe says of a stream's picture: colour tags, side data, and the Dolby Vision record.
async fn ffprobe_picture(tools: &FfmpegTools, file: &Path) -> Value {
    let run = capture_for(
        &tools.ffprobe,
        [
            "-v",
            "error",
            "-show_entries",
            "stream=codec_name,channels,color_transfer,color_primaries,color_space:stream_side_data",
            "-of",
            "json",
            &file.to_string_lossy(),
        ],
        Duration::from_secs(30),
    )
    .await
    .unwrap();
    assert!(run.success, "{}", run.stderr);
    serde_json::from_str(&run.stdout).unwrap()
}

fn side_data<'a>(stream: &'a Value, kind: &str) -> Option<&'a Value> {
    stream["side_data_list"]
        .as_array()?
        .iter()
        .find(|s| s["side_data_type"].as_str() == Some(kind))
}

/// An HDR10 film with a profile 8 record and TrueHD, whole, live over a socket: every frame and sound
/// packet byte for byte at its own time, by our reader and by ffprobe, and the header as the source says.
#[tokio::test]
async fn an_hdr10_profile_8_film_arrives_untouched_over_a_live_stream() {
    let Some(tools) = tools() else { return };
    let clip = hevc_clip(Some(Colour::hdr10()), true, 1);
    let served = start(&tools, job(&clip, Options::default())).await;
    let (bytes, response) = get(served.addr, &format!("{}/stream.mkv", served.base), &[]).await;
    assert_eq!(response.status, 200);
    assert!(response.ended_whole, "no final chunk");
    assert!(!response.cut_short);
    assert_eq!(response.header("content-type"), Some("video/x-matroska"));
    assert_eq!(response.header("accept-ranges"), Some("none"));
    assert_eq!(response.header("content-length"), None);

    let (c, layout) = compare(&bytes, &clip, Opening::FilmStart);
    assert!(c.faults.is_empty(), "{:#?}", c.faults);
    let source_frames = mp_dovi::read_video_packets(&clip.reference)
        .unwrap()
        .packets;
    assert_eq!(c.sound.compared, clip.sound.len() as u64);
    assert_eq!(c.sound.differing, 0);
    assert!(c.video.compared > 200);
    assert!(c.video.compared <= source_frames.len() as u64);
    assert_eq!(c.video.differing, 0);
    assert_eq!(c.out_one_unit, clip.sound.len() as u64);
    assert_header_kept(&layout, &clip);
    let video = layout.tracks.iter().find(|t| t.kind == 1).unwrap();
    assert_eq!(video.mappings, ["dvvC"]);
    assert!(video.colour.len() >= 15, "{:?}", video.colour);

    // The same, through a reader that isn't ours.
    let file = served.root.path().join("stream.mkv");
    std::fs::write(&file, &bytes).unwrap();
    let packets = ffprobe_packets(&tools, &file).await;
    let sound: Vec<_> = packets.iter().filter(|p| p.0 == 1).collect();
    assert_eq!(sound.len(), clip.sound.len());
    for (n, (want, got)) in clip.sound.iter().zip(&sound).enumerate() {
        assert_eq!(sha(&want.2), got.2, "sound packet {n}, by ffprobe");
        assert_eq!(want.0, got.1, "sound packet {n}'s time, by ffprobe");
    }
    let got_video = mp_dovi::read_video_packets(&bytes).unwrap();
    let video: Vec<_> = packets.iter().filter(|p| p.0 == 0).collect();
    assert_eq!(video.len(), got_video.packets.len());
    let rpu = mp_dovi::synth::rpu_nal(mp_dovi::synth::PROFILE_8);
    for (n, ((time, _, frame), got)) in got_video.packets.iter().zip(&video).enumerate() {
        assert_eq!(sha(frame), got.2, "frame {n}, by ffprobe");
        assert_eq!(*time, got.1, "frame {n}'s time, by ffprobe");
        // Upstream's profile 8 RPU, which nothing of ours made, still in every frame.
        assert!(
            mp_dovi::nal_units(frame, got_video.length_size)
                .map(Result::unwrap)
                .any(|nal| nal == rpu.as_slice()),
            "frame {n}'s RPU"
        );
    }
    let json = ffprobe_picture(&tools, &file).await;
    let picture = &json["streams"][0];
    assert_eq!(picture["codec_name"], "hevc");
    assert_eq!(json["streams"][1]["codec_name"], "truehd");
    assert_eq!(json["streams"][1]["channels"], 2);
    assert_eq!(picture["color_transfer"], "smpte2084");
    assert_eq!(picture["color_primaries"], "bt2020");
    assert_eq!(picture["color_space"], "bt2020nc");
    let light = side_data(picture, "Content light level metadata").unwrap();
    assert_eq!(light["max_content"], 1000);
    assert_eq!(light["max_average"], 400);
    let mastering = side_data(picture, "Mastering display metadata").unwrap();
    assert_eq!(mastering["max_luminance"], "1000/1", "{mastering}");
    let dolby = side_data(picture, "DOVI configuration record").unwrap();
    assert_eq!(dolby["dv_profile"], 8);
    assert_eq!(dolby["dv_bl_signal_compatibility_id"], 1);
    assert_eq!(dolby["el_present_flag"], 0);
    assert_eq!(dolby["rpu_present_flag"], 1);
    let status = served.session.status();
    assert!(status.ended_whole);
    assert_eq!(status.failure, None);
    assert_eq!(status.rasl_left_out, 0);
    assert_eq!(served.session.active_runs(), 0);
}

/// HLG, and SDR with no colour tags at all: what the source says is what the stream says, and nothing
/// claims Dolby Vision.
#[tokio::test]
async fn hlg_and_sdr_keep_their_header() {
    let Some(tools) = tools() else { return };
    for (colour, transfer) in [(Some(Colour::hlg()), Some("arib-std-b67")), (None, None)] {
        let clip = hevc_clip(colour, false, 1);
        let served = start(&tools, job(&clip, Options::default())).await;
        let (bytes, response) = get(served.addr, &format!("{}/stream.mkv", served.base), &[]).await;
        assert!(response.ended_whole, "{transfer:?}");
        let (c, layout) = compare(&bytes, &clip, Opening::FilmStart);
        assert!(c.faults.is_empty(), "{transfer:?}: {:#?}", c.faults);
        assert_header_kept(&layout, &clip);
        let video = layout.tracks.iter().find(|t| t.kind == 1).unwrap();
        assert!(video.mappings.is_empty(), "{:?}", video.mappings);
        let file = served.root.path().join("stream.mkv");
        std::fs::write(&file, &bytes).unwrap();
        let json = ffprobe_picture(&tools, &file).await;
        assert_eq!(
            json["streams"][0]["color_transfer"].as_str(),
            transfer,
            "{json}"
        );
        assert!(side_data(&json["streams"][0], "DOVI configuration record").is_none());
    }
}

/// A seek to every keyframe, and between them: it opens on the right keyframe, with its RASL frames gone,
/// the sound from the same moment, and every packet after that byte for byte with its right time.
async fn seeks_open_on_the_right_keyframe(tools: &FfmpegTools, clip: &Clip) -> usize {
    let index = index_of(tools, clip).await;
    assert!(index.keyframes.len() > 3);
    let served = start(tools, job(clip, Options::default())).await;
    let keys = index.keyframes.clone();
    let mut left_out = 0;
    for key in keys.iter().skip(1) {
        // A little after the keyframe, so it's clear which is meant. The next keyframe is further on.
        let (bytes, response) = get(
            served.addr,
            &format!("{}/stream.mkv?start_ms={}", served.base, key.pts_ms + 10),
            &[],
        )
        .await;
        assert_eq!(response.status, 200);
        assert!(response.ended_whole, "seek to {}", key.pts_ms);
        let picture = first_picture(key, clip.codec);
        assert_eq!(
            response.header("x-stream-start-ms"),
            Some(picture.to_string().as_str())
        );
        let (c, layout) = compare(&bytes, clip, opening_at(key, clip.codec));
        assert!(
            c.faults.is_empty(),
            "seek to {}: {:#?}",
            key.pts_ms,
            c.faults
        );
        assert_eq!(c.first_video_ms, Some(key.pts_ms));
        assert_header_kept(&layout, clip);
        // The first sound packet is at the first picture, to the millisecond it can be.
        let gap = c.first_sound_ms.unwrap() - picture;
        assert!((0..=1).contains(&gap), "sound {gap} ms from the picture");
        left_out += served.session.status().rasl_left_out as usize;
    }
    assert_eq!(served.session.runs_started(), keys.len() as u32 - 1);
    left_out
}

#[tokio::test]
async fn a_seek_in_hevc_opens_on_the_right_keyframe_with_its_rasl_frames_gone() {
    let Some(tools) = tools() else { return };
    let clip = hevc_clip(Some(Colour::hdr10()), true, 3);
    let index = index_of(&tools, &clip).await;
    assert!(
        index.keyframes.iter().any(|k| k.rasl > 0),
        "nothing to test"
    );
    let left_out = seeks_open_on_the_right_keyframe(&tools, &clip).await;
    assert!(left_out > 0, "no RASL frame was left out");
}

/// H.264, from Matroska and from MP4, whole and after every seek. This clip's keyframes are all IDR, so
/// nothing shows before one and nothing is left out: the rule for frames that do is checked below on its
/// own.
#[tokio::test]
async fn h264_from_matroska_and_mp4_arrives_untouched_whole_and_after_seeks() {
    let Some(tools) = tools() else { return };
    let clip = h264_clip(&tools).await;
    let mp4 = as_mp4(&tools, h264_clip(&tools).await).await;
    for clip in [&clip, &mp4] {
        let served = start(&tools, job(clip, Options::default())).await;
        let (bytes, response) = get(served.addr, &format!("{}/stream.mkv", served.base), &[]).await;
        assert!(response.ended_whole, "{:?}", clip.path.extension());
        let (c, layout) = compare(&bytes, clip, Opening::FilmStart);
        assert!(c.faults.is_empty(), "{:#?}", c.faults);
        assert!(c.video.compared >= 140, "{}", c.video.compared);
        assert_eq!(c.sound.compared, clip.sound.len() as u64);
        assert_header_kept(&layout, clip);
        assert_eq!(seeks_open_on_the_right_keyframe(&tools, clip).await, 0);
    }
}

/// HEVC with HDR10 and a profile 8 record from MP4: the header comes from MP4's own boxes, through
/// FFmpeg's reader, and still says what the Matroska source says.
#[tokio::test]
async fn hevc_from_mp4_keeps_its_picture_colour_and_record() {
    let Some(tools) = tools() else { return };
    let clip = as_mp4(&tools, hevc_clip(Some(Colour::hdr10()), true, 1)).await;
    let served = start(&tools, job(&clip, Options::default())).await;
    let (bytes, response) = get(served.addr, &format!("{}/stream.mkv", served.base), &[]).await;
    assert!(response.ended_whole);
    let (c, layout) = compare(&bytes, &clip, Opening::FilmStart);
    assert!(c.faults.is_empty(), "{:#?}", c.faults);
    assert_eq!(c.sound.compared, clip.sound.len() as u64);
    assert_header_kept(&layout, &clip);
    let index = index_of(&tools, &clip).await;
    let key = index.keyframes[index.keyframes.len() / 2];
    let (bytes, _) = get(
        served.addr,
        &format!("{}/stream.mkv?start_ms={}", served.base, key.pts_ms),
        &[],
    )
    .await;
    let (c, _) = compare(&bytes, &clip, opening_at(&key, clip.codec));
    assert!(c.faults.is_empty(), "{:#?}", c.faults);
    assert_eq!(c.first_video_ms, Some(key.pts_ms));
    // The packet list can't tell RASL frames from RADL ones, so it counts every leading frame as one that
    // may show: the sound and `X-Stream-Start-Ms` start at the earliest of them, a little before the
    // first picture that does. That's the index's view, and the stream keeps to it.
    assert!(key.earliest_decodable_ms <= key.pts_ms);
}

/// H.264's rule at a run's start, on its own: opened at a keyframe that frames after it show before, all
/// of those go, and every other byte is as it came. And the same through a gate, which finds the keyframe
/// by its flag alone.
#[test]
fn h264_frames_showing_before_the_opening_keyframe_go() {
    let base = mp_dovi::read_video_packets(mp_dovi::synth::BASE_CLIP).unwrap();
    let at = (1..base.packets.len() - 1)
        .find(|n| base.packets[*n].1 && base.packets[*n + 1].0 < base.packets[*n].0)
        .expect("no keyframe here has frames showing before it");
    let key = base.packets[at].0;
    let sound: Vec<SoundBlock> = truehd_blocks(1, 1)
        .into_iter()
        .filter(|b| b.0 >= key)
        .collect();
    let clip = mp_dovi::synth::h264_labelled_clip_from_frame(at, &sound).unwrap();
    let mut rewriter = StreamRewriter::copying(Options::default());
    let mut out = vec![];
    rewriter.push(&clip, &mut out).unwrap();
    let stats = rewriter.finish().unwrap();
    assert!(stats.undecodable_leading_dropped > 0);
    let frames = mp_dovi::read_track_blocks(&out, 1).unwrap();
    assert_eq!(frames[0].0, key);
    assert!(frames.iter().all(|f| f.0 >= key), "a leading frame stayed");
    let source = mp_dovi::read_track_blocks(&clip, 1).unwrap();
    let wanted: Vec<_> = source
        .iter()
        .enumerate()
        .filter(|(n, f)| *n == 0 || f.0 >= key)
        .map(|(_, f)| f.clone())
        .collect();
    assert_eq!(frames, wanted);
    assert_eq!(mp_dovi::read_track_blocks(&out, 2).unwrap(), sound);
    // The header goes out as it came: the H.264 label and its configuration are still there.
    assert!(out.windows(15).any(|w| w == b"V_MPEG4/ISO/AVC"));

    // Through a gate on the whole clip, from a run that started earlier.
    let whole = mp_dovi::synth::h264_labelled_clip_from_frame(0, &truehd_blocks(1, 1)).unwrap();
    let mut gated = StreamRewriter::copying_from_keyframe(
        Options::default(),
        StartGate {
            key_ms: key,
            sound_from_ms: key,
        },
    );
    let mut out = vec![];
    gated.push(&whole, &mut out).unwrap();
    let stats = gated.finish().unwrap();
    assert!(stats.frames_before_start > 0);
    assert!(stats.undecodable_leading_dropped > 0);
    let frames = mp_dovi::read_track_blocks(&out, 1).unwrap();
    assert_eq!(frames[0].0, key);
    assert!(frames.iter().all(|f| f.0 >= key));
    assert!(
        mp_dovi::read_track_blocks(&out, 2)
            .unwrap()
            .iter()
            .all(|b| b.0 >= key)
    );
}

/// A copy keeps a track's header byte for byte, Dolby Vision NAL units in its configuration and all, and
/// refuses a codec it doesn't know how to find keyframes in.
#[test]
fn a_copy_keeps_the_track_header_and_refuses_other_codecs() {
    let clip = plain_hevc_clip_with_sound(Some(Colour::hdr10()), true, 1, &[]).unwrap();
    let mut copier = StreamRewriter::copying(Options::default());
    let mut out = vec![];
    copier.push(&clip, &mut out).unwrap();
    copier.finish().unwrap();
    let source = mp_dovi::read_video_packets(&clip).unwrap();
    let copied = mp_dovi::read_video_packets(&out).unwrap();
    assert_eq!(copied.track_entry, source.track_entry);
    // The rewrite would refuse it: a copy has nothing to convert.
    let mut rewriter = StreamRewriter::new(Options::default());
    assert!(rewriter.push(&clip, &mut vec![]).is_err());

    let vp9 = clip
        .windows(16)
        .position(|w| w == b"V_MPEGH/ISO/HEVC")
        .unwrap();
    let mut other = clip.clone();
    other[vp9..vp9 + 16].copy_from_slice(b"V_VP9\0\0\0\0\0\0\0\0\0\0\0");
    let err = StreamRewriter::copying(Options::default())
        .push(&other, &mut vec![])
        .unwrap_err();
    assert!(matches!(err, mp_dovi::ConvertError::NotCopied(_)), "{err}");
}

/// What a deliberate fault must trip, and nothing else.
struct Control {
    name: &'static str,
    mutant: Mutant,
    /// The check that must catch it.
    check: &'static str,
    /// Words its first fault must hold, which pins it to the right packet.
    first_fault: String,
    /// A check that must stay quiet, so it's known this fault is what was caught.
    quiet: &'static str,
}

/// Each fault makes the check fail, at the packet worked out beforehand, for the stated reason. A copy
/// changes nothing, so these are what show the checks would see it if it did.
#[tokio::test]
async fn negative_controls_each_fault_is_caught_for_its_own_reason() {
    let Some(tools) = tools() else { return };
    let clip = hevc_clip(Some(Colour::hdr10()), true, 1);
    let sound_ms = 2000;
    let sound_at = clip.sound.iter().position(|b| b.0 == sound_ms).unwrap();
    let controls = [
        Control {
            name: "one bit of one frame's picture",
            mutant: Mutant::FlipPictureBit,
            check: "video",
            first_fault: "video: frame 5 ".into(),
            quiet: "sound",
        },
        Control {
            name: "one bit of the sound",
            mutant: Mutant::FlipOtherTrackBitAt { ms: sound_ms },
            check: "sound",
            first_fault: format!("sound: packet {sound_at} at {sound_ms} ms differs"),
            quiet: "video",
        },
        Control {
            name: "a frame dropped",
            mutant: Mutant::DropFrame,
            check: "video",
            first_fault: "frame 5 ".into(),
            quiet: "sound",
        },
        Control {
            name: "a sound packet dropped",
            mutant: Mutant::DropOtherTrackBlockAt { ms: sound_ms },
            check: "sound",
            first_fault: format!("sound: packet {sound_at} at {sound_ms} ms differs"),
            quiet: "video",
        },
        Control {
            name: "the picture's times shifted",
            mutant: Mutant::ShiftTimestamps,
            check: "timestamps",
            first_fault: "timestamps: frame 0 ".into(),
            quiet: "video",
        },
        Control {
            name: "the sound's times shifted",
            mutant: Mutant::ShiftOtherTrackTimestamps,
            check: "timestamps",
            first_fault: "timestamps: sound packet 0 ".into(),
            quiet: "sound",
        },
    ];
    for control in controls {
        let served = start(
            &tools,
            job(&clip, Options::default().with_mutant(control.mutant)),
        )
        .await;
        let (bytes, response) = get(served.addr, &format!("{}/stream.mkv", served.base), &[]).await;
        assert!(response.ended_whole, "{}", control.name);
        let (c, _) = compare(&bytes, &clip, Opening::FilmStart);
        eprintln!(
            "  {}: {} faults, first {:?}",
            control.name,
            c.faults.len(),
            c.faults.first()
        );
        assert!(c.has(control.check), "{}: {:?}", control.name, c.faults);
        assert!(!c.has(control.quiet), "{}: {:?}", control.name, c.faults);
        let first = c.faults.first().unwrap();
        assert!(
            first.contains(&control.first_fault),
            "{}: {first}",
            control.name
        );
    }
}

/// A header that lost what the source said is caught too, each way it could.
#[test]
fn negative_controls_a_header_that_changed_is_caught() {
    let clip = plain_hevc_clip_with_sound(Some(Colour::hdr10()), true, 1, &[]).unwrap();
    let source = source_track(&clip);
    let mut reader = MkvReader::new(Cursor::new(&clip));
    while reader.next_block().unwrap().is_some() {}
    let mut good = reader.layout.clone();
    // A file says how long its Segment is. A stream doesn't, and these are a stream's checks.
    good.segment_size_known = false;
    assert!(
        copy_layout_faults(&good, &source).is_empty(),
        "{:?}",
        copy_layout_faults(&good, &source)
    );
    let says = |change: fn(&mut Track), words: &str| {
        let mut bad = good.clone();
        change(bad.tracks.iter_mut().find(|t| t.kind == 1).unwrap());
        let faults = copy_layout_faults(&bad, &source);
        assert!(
            faults.iter().any(|f| f.contains(words)),
            "{words}: {faults:?}"
        );
    };
    says(|t| t.mappings.clear(), "block mappings");
    says(|t| t.dolby_record.as_mut().unwrap()[2] ^= 2, "record");
    says(
        |t| t.colour.retain(|c| c.0 != 0x55BA),
        "colour element 55ba",
    );
    says(
        |t| t.colour.retain(|c| c.0 != 0x55BC),
        "colour element 55bc",
    );
    says(
        |t| t.colour.retain(|c| c.0 != 0x55D9),
        "colour element 55d9",
    );
    says(|t| t.private[5] ^= 1, "configuration");
    says(|t| t.codec = "V_MPEG4/ISO/AVC".into(), "codec");
}

/// `Range` and `HEAD` do what `http.rs` says they do, and neither starts anything it shouldn't. The HLS
/// routes aren't there for a stream.
#[tokio::test]
async fn range_and_head_behave_as_written() {
    let Some(tools) = tools() else { return };
    let clip = hevc_clip(None, false, 1);
    let served = start(&tools, job(&clip, Options::default())).await;
    let path = format!("{}/stream.mkv", served.base);
    let addr = served.addr;
    let head = {
        let path = path.clone();
        tokio::task::spawn_blocking(move || HttpStream::request(addr, "HEAD", &path, &[]).unwrap())
            .await
            .unwrap()
    };
    assert_eq!(head.status, 200);
    assert_eq!(head.header("content-type"), Some("video/x-matroska"));
    assert_eq!(head.header("accept-ranges"), Some("none"));
    assert_eq!(served.session.runs_started(), 0, "HEAD started a run");

    let (from_zero, response) = get(addr, &path, &["Range: bytes=0-"]).await;
    assert_eq!(response.status, 200);
    assert_eq!(response.header("content-range"), None);
    assert!(response.ended_whole);
    let (plain, _) = get(addr, &path, &[]).await;
    for track in [1, 2] {
        assert_eq!(
            mp_dovi::read_track_blocks(&from_zero, track).unwrap(),
            mp_dovi::read_track_blocks(&plain, track).unwrap(),
            "track {track}"
        );
    }
    let runs = served.session.runs_started();
    for range in ["bytes=100-", "bytes=0-99", "bytes=-100", "bytes=0-,5-"] {
        let line = format!("Range: {range}");
        let (_, response) = get(addr, &path, &[line.as_str()]).await;
        assert_eq!(response.status, 416, "{range}");
        assert_eq!(response.header("accept-ranges"), Some("none"));
    }
    assert_eq!(served.session.runs_started(), runs, "a refused range ran");
    let old = {
        let path = path.clone();
        tokio::task::spawn_blocking(move || {
            HttpStream::request_as(addr, "GET", &path, &[], "HTTP/1.0").unwrap()
        })
        .await
        .unwrap()
    };
    assert_eq!(old.status, 505);
    assert_eq!(served.session.runs_started(), runs);
    for route in ["master.m3u8", "media.m3u8", "init.mp4", "seg/00000.m4s"] {
        let (_, response) = get(addr, &format!("{}/{route}", served.base), &[]).await;
        assert_eq!(response.status, 404, "{route}");
    }
}

/// Reads a stream that's meant to fail. Everything that arrived must be good, right up to the cut.
fn assert_good_up_to_the_cut(bytes: &[u8], clip: &Clip) -> Comparison {
    let width = mp_dovi::read_video_packets(&clip.reference)
        .unwrap()
        .length_size;
    let frames = {
        let mut counter = MkvReader::new(Cursor::new(bytes));
        let mut tracks = vec![];
        while let Ok(Some(block)) = counter.next_block() {
            tracks.push(block.track);
        }
        let video = counter.track_with_codec("V_MPEGH/ISO/HEVC");
        tracks.iter().filter(|t| Some(**t) == video).count() as u64
    };
    let mut out = MkvReader::new(Cursor::new(bytes));
    let mut source = SourceStream::copying(
        MkvReader::new(Cursor::new(&clip.reference)),
        1,
        Some(2),
        width,
        Opening::FilmStart,
        false,
    );
    let c = compare_stream(&mut out, &mut source, Some(frames), |_| {});
    assert!(c.faults.is_empty(), "before the cut: {:#?}", c.faults);
    c
}

/// A source that ends partway, after the index has seen all of it, doesn't end the stream cleanly, and
/// says which route to report.
#[tokio::test]
async fn a_source_that_ends_midway_ends_the_stream_with_a_route() {
    let Some(tools) = tools() else { return };
    let clip = hevc_clip(Some(Colour::hdr10()), true, 1);
    let served = start(&tools, job(&clip, Options::default())).await;
    std::fs::write(&clip.path, &clip.reference[..clip.reference.len() / 2]).unwrap();
    let (bytes, response) = get(served.addr, &format!("{}/stream.mkv", served.base), &[]).await;
    assert_eq!(response.status, 200, "the first frame is there");
    assert!(response.cut_short, "it ended looking complete");
    assert!(!response.ended_whole);
    let c = assert_good_up_to_the_cut(&bytes, &clip);
    assert!(c.video.compared > 0);
    let status = served.session.status();
    let failure = status.failure.expect("no failure recorded");
    assert_eq!(
        failure.route,
        FailedRoute::Repackage {
            container: Container::Matroska
        }
    );
    assert!(failure.why.contains("ended early"), "{}", failure.why);
    assert!(!failure.why.contains(&*clip.path.to_string_lossy()));
    let (body, response) = get(served.addr, &format!("{}/stream/status", served.base), &[]).await;
    assert_eq!(response.status, 200);
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        json["failure"]["route"]["Repackage"]["container"],
        "Matroska"
    );
    assert_eq!(json["failure"].get("why"), None);
    assert_eq!(json["ended_whole"], false);
}

/// A reader that dies partway stops the stream too, with the route. It kills the process with `kill`, so
/// it only runs where that is.
#[cfg(unix)]
#[tokio::test]
async fn a_reader_that_dies_stops_the_stream() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("long.mkv");
    // Far past what a socket, a pipe and the buffer hold, so it can't have finished.
    let long = plain_hevc_clip_with_sound(None, false, 2500, &[]).unwrap();
    assert!(long.len() > 20_000_000, "{}", long.len());
    std::fs::write(&path, &long).unwrap();
    let plain = PlainMatroskaJob {
        source: path.clone(),
        video_stream: 0,
        codec: VideoCodec::Hevc,
        audio: AudioStep::None,
        options: Options::default(),
    };
    let served = start(&tools, plain).await;
    let addr = served.addr;
    let url = format!("{}/stream.mkv", served.base);
    let stream =
        tokio::task::spawn_blocking(move || HttpStream::request(addr, "GET", &url, &[]).unwrap())
            .await
            .unwrap();
    assert_eq!(stream.status, 200);
    let pid = served.session.reader_pid().unwrap();
    let killed = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status()
        .unwrap();
    assert!(killed.success());
    let (_, stream) = tokio::task::spawn_blocking(move || stream.body())
        .await
        .unwrap();
    assert!(stream.cut_short);
    let failure = served.session.failure().expect("no failure recorded");
    assert_eq!(
        failure.route,
        FailedRoute::Repackage {
            container: Container::Matroska
        }
    );
    assert!(!failure.why.contains(&*path.to_string_lossy()));
    let deadline = Instant::now() + Duration::from_secs(5);
    while served.session.active_runs() > 0 {
        assert!(Instant::now() < deadline, "the run outlived its reader");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // Hanging up a second stream partway leaves nothing behind but the index's cache.
    let url = format!("{}/stream.mkv", served.base);
    let stream =
        tokio::task::spawn_blocking(move || HttpStream::request(addr, "GET", &url, &[]).unwrap())
            .await
            .unwrap();
    drop(stream);
    let deadline = Instant::now() + Duration::from_secs(5);
    while served.session.active_runs() > 0 {
        assert!(Instant::now() < deadline, "the run outlived its client");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(served.session.failure(), None, "hanging up isn't a failure");
    served.manager.stop_all().await;
}

/// Failing before the first frame is an honest HTTP error with the route, and not a stream that stops: a
/// picture the copy can't find keyframes in.
#[tokio::test]
async fn failing_before_the_first_frame_is_a_500_with_the_route() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ffv1.mkv");
    remux(
        &tools,
        &[
            "-filter_complex",
            "testsrc2=s=64x64:r=24:d=2,format=yuv420p[v]",
            "-map",
            "[v]",
            "-c:v",
            "ffv1",
            "-g",
            "12",
        ],
        &path,
    )
    .await;
    let ffv1 = PlainMatroskaJob {
        source: path,
        video_stream: 0,
        codec: VideoCodec::Hevc,
        audio: AudioStep::None,
        options: Options::default(),
    };
    let served = start(&tools, ffv1).await;
    let (body, response) = get(served.addr, &format!("{}/stream.mkv", served.base), &[]).await;
    assert_eq!(response.status, 500);
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        json["failure"]["route"]["Repackage"]["container"],
        "Matroska"
    );
    assert_eq!(json["failure"].get("why"), None);
    let failure = served.session.failure().expect("no failure recorded");
    assert!(
        failure.why.contains("only H.264 and HEVC"),
        "{}",
        failure.why
    );
    assert_eq!(served.session.active_runs(), 0);
}

/// An index that disagrees with the film: a seek stops with the route, and a cached copy goes.
#[tokio::test]
async fn negative_control_an_index_that_doesnt_match_stops_the_seek_and_loses_its_cache() {
    let Some(tools) = tools() else { return };
    let clip = hevc_clip(None, false, 3);
    let mut index = index_of(&tools, &clip).await;
    let (a, b) = (index.keyframes[6], index.keyframes[7]);
    let invented = Keyframe {
        pts_ms: (a.pts_ms + b.pts_ms) / 2,
        earliest_decodable_ms: (a.pts_ms + b.pts_ms) / 2,
        earliest_ms: (a.pts_ms + b.pts_ms) / 2,
        ..a
    };
    index.keyframes.insert(7, invented);
    let cached = clip.dir.path().join("cached.json");
    std::fs::write(&cached, b"{}").unwrap();
    let session = MatroskaSession::new_plain(
        tools.clone(),
        job(&clip, Options::default()),
        MatroskaConfig::default(),
        index,
        Some(cached.clone()),
        0,
    );
    let refused = session.stream(invented.pts_ms as u64).await;
    let Err(SessionError::Stream(failure)) = refused else {
        panic!("it should have stopped");
    };
    assert_eq!(
        failure.route,
        FailedRoute::Repackage {
            container: Container::Matroska
        }
    );
    assert!(
        failure.why.contains("should open on the keyframe"),
        "{}",
        failure.why
    );
    assert!(!cached.exists());
}

fn fact(v: Value) -> Value {
    json!({"value": v, "state": "Yes", "source": "Probe"})
}
fn no() -> Value {
    json!({"value": false, "state": "No", "source": "Default"})
}
fn unknown() -> Value {
    json!({"value": false, "state": "Unknown", "source": "Default"})
}

/// A device like a Shield is said to be, that reads Matroska and HLS but not MP4 files: profile 8.1 and
/// TrueHD passthrough, and nobody has tried a live Matroska stream on it.
fn reads_no_mp4() -> DeviceCaps {
    let mode = json!({"width": 3840, "height": 2160, "refresh": {"num": 60, "den": 1}, "dynamic_range": "Sdr"});
    let hdr = json!([fact(json!("Hdr10")), fact(json!("DolbyVision"))]);
    serde_json::from_value(json!({
        "schema_version": CAPS_SCHEMA_VERSION,
        "surface": "test",
        "device_class": "App",
        "model": serde_json::to_value(DeviceModel::default()).unwrap(),
        "engines": [{
            "engine": "media3",
            "containers": [fact(json!("FragmentedMp4Hls")), fact(json!("Matroska"))],
            "matroska_stream": {"reads": unknown(), "dolby_vision": unknown(), "truehd": unknown()},
            "refused_pairs": [],
            "video": [{"codec": "Hevc", "max_bit_depth": 10, "max_width": 3840, "max_height": 2160, "max_fps": 60,
                       "max_level": null, "path": "Hardware", "state": "Yes", "source": "Probe"}],
            "hdr_decode": hdr,
            "dv_profiles": [fact(json!("P8_1"))],
            "dv_containers": [],
            "can_signal_dv": fact(json!(true)),
            "client_tone_map": [],
            "client_hlg_to_pq": no(),
            "client_primaries_to_709": no(),
            "audio_decode": [fact(json!("Aac"))],
            "can_emit_mat": no(),
            "subtitle_render": [],
            "max_bitrate_kbps": null
        }],
        "display": {"hdr_accepted": hdr, "converts_hdr_for_sdr": {"value": false, "state": "Unknown", "source": "Default"},
                    "current": mode, "modes": [mode], "switching": "Allowed", "peak_nits": null, "source": "HdmiEdid"},
        "audio_out": {"route": "HdmiDirect", "passthrough": [fact(json!("TrueHd"))], "pcm_max_channels": fact(json!(2)), "spatial": no(), "mat_available": no(), "latency_ms": null},
        "quirks_applied": [],
        "probed_at_ms": 0,
        "caps_version": 1
    }))
    .expect("caps JSON should match DeviceCaps")
}

fn report(plain_matroska: Result<(), String>) -> SelfTest {
    SelfTest {
        build: BuildInfo {
            version: "9.0.2".into(),
            licence: Licence::Lgpl,
            configuration: String::new(),
            encoders: Default::default(),
            filters: Default::default(),
            muxers: Default::default(),
        },
        encoders: vec![],
        tone_map: Ok(()),
        audio: vec![AudioCodec::Aac, AudioCodec::Eac3],
        can_package: true,
        plain_remux: Ok(()),
        dv_rewrite: Ok(()),
        matroska_stream: Ok(()),
        plain_matroska,
    }
}

fn request_for(media: core_mediainfo::MediaInfo, report: &SelfTest) -> Request {
    Request {
        versions: vec![Version {
            id: "main".into(),
            media,
        }],
        caps: reads_no_mp4(),
        policy: Policy::default(),
        network: Network {
            route: Route::Lan,
            measured_kbps: None,
        },
        server: report.abilities(),
        choice: UserChoice::default(),
        subtitle_settings: Default::default(),
    }
}

/// What the engine itself plans for this film and device is startable: that's the point. Profile 8 with
/// TrueHD in an MP4, on a device that can't read MP4: a plain Matroska stream, with Atmos kept. And when
/// this route's self-test failed, it's refused by name, and the engine then plans something else.
#[tokio::test]
async fn the_engines_own_plan_starts_this_route_and_only_when_its_self_test_passed() {
    let Some(tools) = tools() else { return };
    let clip = as_mp4(&tools, hevc_clip(Some(Colour::hdr10()), true, 1)).await;
    let (media, _) = probe_source(&tools, &clip.path).await.unwrap();
    assert!(media.audio.iter().any(|a| a.codec == AudioCodec::TrueHd));
    assert!(media.video[0].hdr.dolby_vision.is_some(), "{media:?}");
    let passed = report(Ok(()));
    let plan = decide(&request_for(media.clone(), &passed));
    assert_eq!(plan.status, PlanStatus::Ready, "{plan:#?}");
    assert_eq!(
        plan.delivery,
        Delivery::DirectStream {
            container: Container::Matroska
        },
        "{plan:#?}"
    );
    assert_eq!(plan.video, VideoAction::Copy, "{plan:#?}");
    assert!(
        matches!(plan.audio, AudioAction::Passthrough { .. }),
        "{plan:#?}"
    );
    assert_eq!(plan.expected.picture, Picture::DolbyVision);
    assert!(
        plan.reasons
            .iter()
            .all(|r| r.code != ReasonCode::AudioAtmosLost),
        "{plan:#?}"
    );
    assert_eq!(PlanRoute::of(&plan), PlanRoute::PlainMatroska);

    let root = tempfile::tempdir().unwrap();
    let manager = Arc::new(SessionManager::new(
        tools.clone(),
        root.path().to_owned(),
        SessionConfig::default(),
    ));
    let session = manager
        .start_from_plan(&plan, &media, &passed, &clip.path, None, root.path(), 0)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let ActiveSession::PlainMatroska(session) = session else {
        panic!("the wrong route");
    };
    assert_eq!(session.runs_started(), 0, "it starts nothing until asked");
    let addr = serve(manager.clone()).await;
    let (bytes, response) = get(addr, &format!("/{}/stream.mkv", session.id()), &[]).await;
    assert!(response.ended_whole);
    let (c, layout) = compare(&bytes, &clip, Opening::FilmStart);
    assert!(c.faults.is_empty(), "{:#?}", c.faults);
    assert_header_kept(&layout, &clip);

    // This route's self-test failed: the plan is refused with the route, before anything starts.
    let failed = report(Err("no".into()));
    assert!(failed.abilities().matroska_stream, "the other route passed");
    let refused = manager
        .start_from_plan(&plan, &media, &failed, &clip.path, None, root.path(), 0)
        .await;
    let Err(error) = refused else {
        panic!("a failed self-test should refuse this")
    };
    assert!(matches!(
        error,
        SessionError::Plan(PlanError::PlainMatroskaBroken(_))
    ));
    let route = FailedRoute::Repackage {
        container: Container::Matroska,
    };
    assert_eq!(error.failed_route(), Some(route));
    // Once that's reported, the engine looks elsewhere, and the sound is converted.
    let mut told = request_for(media.clone(), &failed);
    told.choice.excluded_routes = vec![route];
    let other = decide(&told);
    assert_ne!(other.delivery, plan.delivery, "{other:#?}");
    // With neither Matroska route working, the server doesn't claim it at all.
    let mut neither = report(Err("no".into()));
    neither.matroska_stream = Err("no".into());
    assert!(!neither.abilities().matroska_stream);
    assert_ne!(
        decide(&request_for(media, &neither)).delivery,
        plan.delivery
    );
}

fn plain_plan(audio: AudioAction) -> core_decision::PlaybackPlan {
    core_decision::PlaybackPlan {
        status: PlanStatus::Ready,
        engine: Some("e".into()),
        version: Some("main".into()),
        delivery: Delivery::DirectStream {
            container: Container::Matroska,
        },
        video: VideoAction::Copy,
        audio,
        subtitles: core_decision::SubAction::Off,
        subtitle_error: None,
        display_request: None,
        expected: core_decision::ExpectedOutput {
            picture: Picture::Hdr10,
            atmos: true,
            channels: 2,
        },
        ladder_step: 3,
        reasons: vec![],
        alternatives: vec![],
        decision_rules_version: 1,
    }
}

/// Plans this route can't do are refused by name, and never lose the sound quietly.
#[tokio::test]
async fn plans_this_route_cant_do_are_refused() {
    let Some(tools) = tools() else { return };
    let clip = hevc_clip(Some(Colour::hdr10()), true, 1);
    let (media, _) = probe_source(&tools, &clip.path).await.unwrap();
    let ok = report(Ok(()));
    let source = clip.path.as_path();
    let from = |plan: &core_decision::PlaybackPlan, media: &core_mediainfo::MediaInfo| {
        PlainMatroskaJob::from_plan(plan, media, &ok, source)
    };
    for copying in [
        AudioAction::Copy { track: 1 },
        AudioAction::Passthrough {
            track: 1,
            bitstream: core_capabilities::Bitstream::TrueHd,
        },
        AudioAction::ClientDecodeToPcm {
            track: 1,
            channels: 8,
        },
    ] {
        let job = from(&plain_plan(copying), &media).unwrap();
        assert_eq!(job.audio, AudioStep::Copy { stream: 1 });
        assert_eq!(job.codec, VideoCodec::Hevc);
    }
    // The engine does these to the picture, not the server.
    for video in [
        VideoAction::ClientConvertPrimaries,
        VideoAction::ClientToneMap {
            to: core_decision::ToneMapTarget::Sdr,
        },
    ] {
        let mut plan = plain_plan(AudioAction::Copy { track: 1 });
        plan.video = video;
        assert!(from(&plan, &media).is_ok(), "{video:?}");
    }
    let refused = |plan: &core_decision::PlaybackPlan, media: &core_mediainfo::MediaInfo| {
        let e = from(plan, media).unwrap_err();
        (e.failed_route(), e)
    };
    let matroska = Some(FailedRoute::Repackage {
        container: Container::Matroska,
    });
    let plan = plain_plan(AudioAction::Copy { track: 9 });
    assert!(matches!(refused(&plan, &media).1, PlanError::BadMedia(_)));
    let plan = plain_plan(AudioAction::Transcode {
        track: 1,
        codec: AudioCodec::Eac3,
        channels: 6,
    });
    assert!(matches!(refused(&plan, &media).1, PlanError::NotBuilt(_)));
    let mut wrong_sound = media.clone();
    wrong_sound.audio[0].codec = AudioCodec::Ac3;
    let plan = plain_plan(AudioAction::Copy { track: 1 });
    assert!(matches!(
        refused(&plan, &wrong_sound).1,
        PlanError::NotBuilt(_)
    ));
    for codec in [VideoCodec::Av1, VideoCodec::Vp9] {
        let mut other = media.clone();
        other.video[0].codec = codec;
        let (route, e) = refused(&plan, &other);
        assert_eq!(route, matroska, "{codec:?}");
        assert!(matches!(e, PlanError::PlainMatroskaNotBuilt(_)), "{e}");
    }
    let mut two_layers = media.clone();
    two_layers.video.push(two_layers.video[0].clone());
    assert_eq!(refused(&plan, &two_layers).0, matroska);
    let mut no_picture = plain_plan(AudioAction::Copy { track: 1 });
    no_picture.video = VideoAction::None;
    assert_eq!(refused(&no_picture, &media).0, matroska);
    let mut rewrite = plan.clone();
    rewrite.video = VideoAction::DvRewrite {
        to: core_capabilities::DvProfileCap::P8_1,
    };
    assert!(matches!(
        refused(&rewrite, &media).1,
        PlanError::BadMedia(_)
    ));
    let mut hls = plan.clone();
    hls.delivery = Delivery::DirectStream {
        container: Container::FragmentedMp4Hls,
    };
    assert!(matches!(refused(&hls, &media).1, PlanError::BadMedia(_)));
    // And the rewrite's route refuses a plain plan, so neither takes the other's.
    assert!(matches!(
        mp_transcode::DvJob::from_matroska_plan(&plan, &media, &ok, source),
        Err(PlanError::MatroskaWithoutRewrite)
    ));
}

/// The self-test passes on a good build, and fails on a copy made wrong in each way a stream can be
/// wrong. So it's the run that says the route works, and not a flag.
#[tokio::test]
async fn the_self_test_passes_and_fails_for_the_right_reasons() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let started = Instant::now();
    self_test_with(&tools, dir.path(), Options::default())
        .await
        .unwrap();
    eprintln!("  self-test took {} ms", started.elapsed().as_millis());
    assert!(!dir.path().join("plain-matroska-selftest").exists());
    for (mutant, words) in [
        (Mutant::FlipPictureBit, "frame 5 isn't"),
        (Mutant::DropFrame, "frames came back"),
        (Mutant::ShiftTimestamps, "shows at"),
        (Mutant::FlipOtherTrackBitAt { ms: 3000 }, "sound packet"),
        (
            Mutant::DropOtherTrackBlockAt { ms: 3000 },
            "sound packets came back",
        ),
        (Mutant::ShiftOtherTrackTimestamps, "sound packet"),
    ] {
        let wrong = Options::default().with_mutant(mutant);
        let err = self_test_with(&tools, dir.path(), wrong).await.unwrap_err();
        assert!(err.contains(words), "{mutant:?}: {err}");
    }
}
