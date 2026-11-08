//! SRV-264: a profile 7 film as one live Matroska stream, with its TrueHD copied.
//!
//! The clips are synthetic: `mp_dovi::synth`'s picture, with its RPU sample, and a TrueHD track made from
//! a synthetic tone, stored the way a real film stores it. So these test the plumbing and the metadata. A
//! real film goes through `examples/dv_matroska_check.rs`. Nothing here shows Dolby Vision on a screen,
//! or any player but FFmpeg reading the stream.
//!
//! Streams are read back with `support/mkv_read.rs`, which shares nothing with the rewriter or FFmpeg, and
//! with ffprobe, which shares nothing with us. The source is read directly, not through FFmpeg.
//!
//! These need an LGPL FFmpeg, as `dv_rewrite.rs` does. With none, each prints SKIPPED and passes, and
//! `MP_REQUIRE_TRANSCODE=1` turns the skip into a failure.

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
use core_mediainfo::{AudioCodec, Container};
use mp_dovi::index::{Keyframe, KeyframeIndex};
use mp_dovi::synth::{
    Fault, Layer, SoundBlock, p7_clip_repeated, p7_clip_with_sound, truehd_blocks,
};
use mp_dovi::{Mutant, Options, StartGate, StreamRewriter};
use mp_transcode::dv_index::load_index;
use mp_transcode::dv_matroska::{DvMatroskaSession, MatroskaConfig, entry_for, self_test_with};
use mp_transcode::dv_remux::DvJob;
use mp_transcode::ffmpeg::capture_for;
use mp_transcode::pipeline::{AudioStep, PlanError, probe_source};
use mp_transcode::session::{ActiveSession, PlanRoute, SessionConfig, SessionManager};
use mp_transcode::{BuildInfo, FfmpegTools, Licence, SelfTest, SessionError};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use support::mkv_read::{
    Comparison, HttpStream, Layout, MkvReader, Opening, SourceStream, compare_stream, layout_faults,
};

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

struct Clip {
    bytes: Vec<u8>,
    path: PathBuf,
    sound: Vec<SoundBlock>,
    _dir: tempfile::TempDir,
}

fn clip_with(faults: &[Fault], times: usize, group: usize) -> Clip {
    let dir = tempfile::tempdir().unwrap();
    let sound = truehd_blocks(group, times);
    let bytes = p7_clip_with_sound(Layer::Fel, faults, times, &sound).unwrap();
    let path = dir.path().join("p7.mkv");
    std::fs::write(&path, &bytes).unwrap();
    Clip {
        bytes,
        path,
        sound,
        _dir: dir,
    }
}

fn clip() -> Clip {
    clip_with(&[], 1, 1)
}

fn job(source: &Path, options: Options) -> DvJob {
    DvJob {
        source: source.to_owned(),
        video_stream: 0,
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
    session: Arc<DvMatroskaSession>,
    root: tempfile::TempDir,
    base: String,
}

async fn start(tools: &FfmpegTools, job: DvJob) -> Served {
    start_with(tools, job, MatroskaConfig::default()).await
}

async fn start_with(tools: &FfmpegTools, job: DvJob, config: MatroskaConfig) -> Served {
    let root = tempfile::tempdir().unwrap();
    let manager = Arc::new(
        SessionManager::new(
            tools.clone(),
            root.path().to_owned(),
            SessionConfig::default(),
        )
        .with_matroska_config(config),
    );
    let session = manager.start_dv_matroska(job, 0).await.unwrap();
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

/// The stream's bytes held to the source, with the stream cut off or not as it was.
fn compare(bytes: &[u8], clip: &[u8], opening: Opening) -> (Comparison, Layout) {
    let width = mp_dovi::read_video_packets(clip).unwrap().length_size;
    let mut out = MkvReader::new(Cursor::new(bytes));
    let mut source = SourceStream::new(
        MkvReader::new(Cursor::new(clip)),
        1,
        Some(2),
        width,
        opening,
    );
    let c = compare_stream(&mut out, &mut source, None, |_| {});
    (c, out.layout.clone())
}

fn index_of(clip: &Clip) -> KeyframeIndex {
    load_index(&clip.path, 0, None).unwrap().0
}

fn opening_at(key: &Keyframe) -> Opening {
    Opening::Keyframe {
        key_ms: key.pts_ms,
        sound_from_ms: key.earliest_decodable_ms,
    }
}

/// Every packet of a file, as ffprobe's own reader sees it: stream, time, flags, and a hash of its bytes.
async fn ffprobe_packets(tools: &FfmpegTools, file: &Path) -> Vec<(u32, i64, String, String)> {
    let path = file.to_string_lossy().into_owned();
    let run = capture_for(
        &tools.ffprobe,
        [
            "-v",
            "error",
            "-show_data_hash",
            "sha256",
            "-show_entries",
            "packet=stream_index,pts_time,flags,data_hash",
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
            let flags = parts.next().unwrap().to_owned();
            let hash = parts
                .next()
                .unwrap()
                .trim_start_matches("SHA256:")
                .to_owned();
            (stream, (seconds * 1000.0).round() as i64, flags, hash)
        })
        .collect()
}

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The whole clip, live over a socket: every frame and sound packet byte for byte, and the same again
/// by ffprobe. The RPU is also held to upstream's known answer, which nothing of ours produced.
#[tokio::test]
async fn the_whole_clip_arrives_identical_over_a_live_stream() {
    let Some(tools) = tools() else { return };
    let clip = clip();
    let served = start(&tools, job(&clip.path, Options::default())).await;
    let (bytes, response) = get(served.addr, &format!("{}/stream.mkv", served.base), &[]).await;
    assert_eq!(response.status, 200);
    assert!(response.ended_whole, "no final chunk");
    assert!(!response.cut_short);
    assert_eq!(response.header("content-type"), Some("video/x-matroska"));
    assert_eq!(response.header("accept-ranges"), Some("none"));
    assert_eq!(response.header("content-length"), None);

    let (c, layout) = compare(&bytes, &clip.bytes, Opening::FilmStart);
    assert!(c.faults.is_empty(), "{:#?}", c.faults);
    let source_frames = mp_dovi::read_video_packets(&clip.bytes).unwrap().packets;
    assert_eq!(c.sound.compared, clip.sound.len() as u64);
    assert_eq!(c.sound.differing, 0);
    assert!(c.video.compared > 200);
    assert!(c.video.compared <= source_frames.len() as u64);
    assert_eq!(c.video.differing, 0);
    // One TrueHD access unit in each block, as the source has it.
    assert_eq!(c.out_one_unit, clip.sound.len() as u64);
    assert_eq!(c.out_other, 0);
    assert!(
        layout_faults(&layout).is_empty(),
        "{:?}",
        layout_faults(&layout)
    );

    // The same, through a reader that isn't ours.
    let file = served.root.path().join("stream.mkv");
    std::fs::write(&file, &bytes).unwrap();
    let packets = ffprobe_packets(&tools, &file).await;
    let sound: Vec<_> = packets.iter().filter(|p| p.0 == 1).collect();
    assert_eq!(sound.len(), clip.sound.len());
    for (n, (want, got)) in clip.sound.iter().zip(&sound).enumerate() {
        assert_eq!(sha(&want.2), got.3, "sound packet {n}, by ffprobe");
        assert_eq!(want.0, got.1, "sound packet {n}'s time, by ffprobe");
    }
    let got_video = mp_dovi::read_video_packets(&bytes).unwrap();
    let answer = mp_dovi::synth::rpu_nal(Layer::Fel.known_answer());
    let video: Vec<_> = packets.iter().filter(|p| p.0 == 0).collect();
    assert_eq!(video.len(), got_video.packets.len());
    for (n, ((time, _, frame), got)) in got_video.packets.iter().zip(&video).enumerate() {
        assert_eq!(sha(frame), got.3, "frame {n}, by ffprobe");
        assert_eq!(*time, got.1, "frame {n}'s time, by ffprobe");
        let rpus: Vec<_> = mp_dovi::nal_units(frame, got_video.length_size)
            .map(Result::unwrap)
            .filter(|nal| (nal[0] >> 1) & 0x3f == 62)
            .collect();
        assert_eq!(rpus, [answer.as_slice()], "frame {n}'s RPU");
        assert!(
            mp_dovi::nal_units(frame, got_video.length_size)
                .map(Result::unwrap)
                .all(|nal| (nal[0] >> 1) & 0x3f != 63),
            "frame {n} still has enhancement layer"
        );
    }
    let streams = capture_for(
        &tools.ffprobe,
        [
            "-v",
            "error",
            "-show_entries",
            "stream=codec_name,channels:stream_side_data=dv_profile,dv_bl_signal_compatibility_id,el_present_flag:format=duration",
            "-of",
            "json",
            &file.to_string_lossy(),
        ],
        Duration::from_secs(30),
    )
    .await
    .unwrap();
    let json: Value = serde_json::from_str(&streams.stdout).unwrap();
    assert_eq!(json["streams"][0]["codec_name"], "hevc");
    assert_eq!(json["streams"][1]["codec_name"], "truehd");
    assert_eq!(json["streams"][1]["channels"], 2);
    let side = &json["streams"][0]["side_data_list"];
    let dolby = side
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["dv_profile"].is_number())
        .unwrap();
    assert_eq!(dolby["dv_profile"], 8);
    assert_eq!(dolby["dv_bl_signal_compatibility_id"], 1);
    assert_eq!(dolby["el_present_flag"], 0);
    let status = served.session.status();
    assert!(status.ended_whole);
    assert_eq!(status.failure, None);
    assert_eq!(served.session.active_runs(), 0);
}

/// The source holds what's assumed: one access unit a block, a keyframe flag where a major sync is.
#[test]
fn the_synthetic_truehd_is_stored_as_the_real_film_stores_it() {
    let blocks = truehd_blocks(1, 1);
    assert!(blocks.len() > 10_000);
    for (time, key, bytes) in &blocks {
        assert!(support::mkv_read::is_one_unit(bytes), "{time}");
        assert_eq!(*key, support::mkv_read::has_major_sync(bytes), "{time}");
    }
    // Two units of the same millisecond, as a 1200 a second stream has.
    assert!(blocks.windows(2).any(|w| w[0].0 == w[1].0));
    assert!(blocks.iter().filter(|b| b.1).count() > 10);
}

/// A source storing several access units in a block. The bytes stay the same, in the same order, and
/// that's what's checked, because how FFmpeg's reader cuts them up isn't ours to promise.
#[tokio::test]
async fn sound_stored_in_groups_keeps_every_byte_in_order() {
    let Some(tools) = tools() else { return };
    let clip = clip_with(&[], 1, 4);
    let served = start(&tools, job(&clip.path, Options::default())).await;
    let (bytes, response) = get(served.addr, &format!("{}/stream.mkv", served.base), &[]).await;
    assert!(response.ended_whole);
    let out = mp_dovi::read_track_blocks(&bytes, 2).unwrap();
    let joined = |blocks: &[(i64, bool, Vec<u8>)]| -> Vec<u8> {
        blocks.iter().flat_map(|b| b.2.clone()).collect()
    };
    let source = joined(&clip.sound);
    assert_eq!(sha(&joined(&out)), sha(&source));
    eprintln!(
        "  {} source blocks of 4 units came out as {} blocks",
        clip.sound.len(),
        out.len()
    );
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

/// Each fault makes the check fail, at the packet worked out beforehand, for the stated reason.
#[tokio::test]
async fn negative_controls_each_fault_is_caught_for_its_own_reason() {
    let Some(tools) = tools() else { return };
    let clip = clip();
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
            job(&clip.path, Options::default().with_mutant(control.mutant)),
        )
        .await;
        let (bytes, response) = get(served.addr, &format!("{}/stream.mkv", served.base), &[]).await;
        assert!(response.ended_whole, "{}", control.name);
        let (c, _) = compare(&bytes, &clip.bytes, Opening::FilmStart);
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

/// A wrong stream's layout gets caught too: the checks above would pass a stream with a lying header.
#[test]
fn negative_controls_a_lying_header_is_caught() {
    use support::mkv_read::Track;
    let good = Layout {
        segment_size_known: false,
        top_level: vec![0x1549_A966, 0x1654_AE6B, 0x1F43_B675],
        tracks: vec![Track {
            number: 1,
            kind: 1,
            codec: "V_MPEGH/ISO/HEVC".into(),
            mappings: vec!["dvvC".into()],
            dolby_record: Some(vec![1, 0, 8 << 1, 0b101, 1 << 4]),
            name_of_mappings: vec![],
            private: vec![],
            colour: vec![],
        }],
        bytes_before_clusters: Some(100),
        ..Layout::default()
    };
    assert!(
        layout_faults(&good).is_empty(),
        "{:?}",
        layout_faults(&good)
    );
    let says = |change: fn(&mut Layout), words: &str| {
        let mut bad = good.clone();
        change(&mut bad);
        let faults = layout_faults(&bad);
        assert!(
            faults.iter().any(|f| f.contains(words)),
            "{words}: {faults:?}"
        );
    };
    says(|l| l.segment_size_known = true, "Segment");
    says(|l| l.info_has_duration = true, "Duration");
    says(|l| l.tags_say_duration = true, "DURATION");
    says(|l| l.top_level.push(0x1C53_BB6B), "cue list");
    says(|l| l.top_level.push(0x114D_9B74), "seek table");
    says(|l| l.tracks[0].mappings.push("hvcE".into()), "enhancement");
    says(|l| l.tracks[0].mappings = vec!["dvcC".into()], "dvcC");
    says(
        |l| l.tracks[0].dolby_record.as_mut().unwrap()[2] = 7 << 1,
        "profile 8",
    );
    says(
        |l| l.tracks[0].dolby_record.as_mut().unwrap()[3] = 0b111,
        "enhancement layer",
    );
}

/// A seek to every keyframe, and between them: it opens on the right keyframe, with its RASL frames gone,
/// the sound from the same moment, and every packet after that byte for byte with its right time.
#[tokio::test]
async fn a_seek_opens_on_the_right_keyframe_with_sound_lined_up() {
    let Some(tools) = tools() else { return };
    let clip = clip_with(&[], 3, 1);
    let index = index_of(&clip);
    assert!(index.keyframes.len() > 12);
    assert!(index.keyframes.iter().any(|k| k.rasl > 0));
    let served = start(&tools, job(&clip.path, Options::default())).await;
    let keys = index.keyframes.clone();
    let mut with_rasl = 0;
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
        assert_eq!(
            response.header("x-stream-start-ms"),
            Some(key.earliest_decodable_ms.to_string().as_str())
        );
        let (c, layout) = compare(&bytes, &clip.bytes, opening_at(key));
        assert!(
            c.faults.is_empty(),
            "seek to {}: {:#?}",
            key.pts_ms,
            c.faults
        );
        assert_eq!(c.first_video_ms, Some(key.pts_ms));
        assert!(
            layout_faults(&layout).is_empty(),
            "{:?}",
            layout_faults(&layout)
        );
        // The first sound packet is at the first picture, to the millisecond it can be.
        let first_sound = c.first_sound_ms.unwrap();
        let gap = first_sound - key.earliest_decodable_ms;
        assert!((0..=1).contains(&gap), "sound {gap} ms from the picture");
        // Decoding starts at a major sync, which in this clip comes every 16 packets.
        assert!(c.first_major_sync_ms.unwrap() - first_sound <= 14);
        if key.rasl > 0 {
            with_rasl += 1;
            let frames = mp_dovi::read_video_packets(&bytes).unwrap().packets;
            assert!(
                frames.iter().all(|f| f.0 >= key.pts_ms),
                "a frame shows before the keyframe at {}",
                key.pts_ms
            );
        }
    }
    assert!(with_rasl > 0, "no keyframe here had RASL frames to test");
    assert_eq!(served.session.runs_started(), keys.len() as u32 - 1);
}

/// Without the gate, a run that's been told where to seek opens somewhere else, with wrong times. This is
/// why the gate is there. It only says what FFmpeg does, and if a later FFmpeg stops doing this, it
/// fails, and the run-up can be looked at again.
#[tokio::test]
async fn without_the_gate_a_seek_opens_early() {
    let Some(tools) = tools() else { return };
    let clip = clip_with(&[], 3, 1);
    let index = index_of(&clip);
    let key = index.keyframes[index.keyframes.len() / 2];
    let dv = job(&clip.path, Options::default());
    let args = dv.reader_args_at(Some(key.pts_ms as u64));
    let run = tokio::process::Command::new(&tools.ffmpeg)
        .args(args)
        .output()
        .await
        .unwrap();
    assert!(run.status.success());
    let video = mp_dovi::read_track_blocks(&run.stdout, 1).unwrap();
    assert!(
        video[0].0 < key.pts_ms,
        "FFmpeg opened at {}, the keyframe itself is {}",
        video[0].0,
        key.pts_ms
    );
}

/// A frame's first slice's HEVC type, in this clip's layout.
fn kind_of(frame: &[u8], width: usize) -> u8 {
    support::mkv_read::first_slice_kind(frame, width).unwrap()
}

/// A keyframe partway through this clip that has RASL frames right after it, and its place in the frames.
fn key_with_rasl(frames: &[(i64, bool, Vec<u8>)], width: usize) -> usize {
    (1..frames.len() - 1)
        .find(|n| frames[*n].1 && matches!(kind_of(&frames[*n + 1].2, width), 8 | 9))
        .expect("no keyframe here has RASL frames")
}

/// After a gate, a keyframe's RASL frames go, and RADL frames, which need only the keyframe, stay.
#[test]
fn radl_frames_stay_and_rasl_frames_go_after_a_gate() {
    let plain =
        mp_dovi::read_video_packets(&mp_dovi::synth::p7_clip(Layer::Mel, &[]).unwrap()).unwrap();
    let width = plain.length_size;
    let at = key_with_rasl(&plain.packets, width);
    let key = plain.packets[at].0;
    let gate = StartGate {
        key_ms: key,
        sound_from_ms: key,
    };
    let run = |clip: Vec<u8>| {
        let mut rewriter = StreamRewriter::from_keyframe(Options::default(), gate);
        let mut out = vec![];
        rewriter.push(&clip, &mut out).unwrap();
        (
            mp_dovi::read_video_packets(&out).unwrap().packets,
            rewriter.finish().unwrap(),
        )
    };
    let (rasl_clip, stats) = run(mp_dovi::synth::p7_clip_from_frame(Layer::Mel, at).unwrap());
    assert_eq!(rasl_clip[0].0, key);
    assert!(stats.undecodable_leading_dropped > 0);
    assert!(rasl_clip.iter().all(|f| f.0 >= key), "a RASL frame stayed");

    let (radl_clip, stats) =
        run(mp_dovi::synth::p7_clip_from_frame_with_radl(Layer::Mel, at).unwrap());
    assert_eq!(radl_clip[0].0, key);
    assert_eq!(stats.undecodable_leading_dropped, 0);
    assert!(radl_clip.iter().any(|f| f.0 < key), "the RADL frames went");
}

/// In BlockGroups, which is how FFmpeg stores frames with HDR10+, a frame left out takes its whole group,
/// and the gate finds its keyframe with no keyframe flag to go on.
#[test]
fn a_gate_works_on_block_groups_and_leaves_no_empty_group() {
    let plain =
        mp_dovi::read_video_packets(&mp_dovi::synth::p7_clip(Layer::Mel, &[]).unwrap()).unwrap();
    let at = key_with_rasl(&plain.packets, plain.length_size);
    let key = plain.packets[at].0;
    let mut rewriter = StreamRewriter::from_keyframe(
        Options::default(),
        StartGate {
            key_ms: key,
            sound_from_ms: key,
        },
    );
    let mut out = vec![];
    rewriter
        .push(
            &mp_dovi::synth::p7_clip_in_block_groups(Layer::Mel).unwrap(),
            &mut out,
        )
        .unwrap();
    let stats = rewriter.finish().unwrap();
    assert!(stats.frames_before_start > 0);
    assert!(stats.undecodable_leading_dropped > 0);
    let mut reader = MkvReader::new(Cursor::new(&out));
    let first = reader.next_block().unwrap().unwrap();
    assert_eq!(first.time_ms, key);
    while reader.next_block().unwrap().is_some() {}
    assert_eq!(reader.layout.groups_without_a_block, 0);
}

/// A stream's header says nothing it can't know, and nothing about the layer that's gone, whatever came in.
#[tokio::test]
async fn the_header_drops_a_length_and_the_enhancement_layers_configuration() {
    let Some(tools) = tools() else { return };
    let clip = clip_with(&[Fault::EnhancementConfig, Fault::Duration], 1, 1);
    // What's in the source, so it's known this test has something to do.
    let mut source = MkvReader::new(Cursor::new(&clip.bytes));
    source.next_block().unwrap();
    assert!(source.layout.info_has_duration);
    assert!(source.layout.tracks[0].mappings.iter().any(|m| m == "hvcE"));
    // The rewriter alone: a reader may or may not pass these on.
    let mut rewriter = StreamRewriter::new(Options::default());
    let mut direct = vec![];
    rewriter.push(&clip.bytes, &mut direct).unwrap();
    let mut reader = MkvReader::new(Cursor::new(&direct));
    reader.next_block().unwrap();
    assert!(!reader.layout.info_has_duration);
    assert!(!reader.layout.tracks[0].mappings.iter().any(|m| m == "hvcE"));
    // And over the route.
    let served = start(&tools, job(&clip.path, Options::default())).await;
    let (bytes, response) = get(served.addr, &format!("{}/stream.mkv", served.base), &[]).await;
    assert_eq!(response.status, 200, "{}", String::from_utf8_lossy(&bytes));
    assert!(response.ended_whole);
    let (c, layout) = compare(&bytes, &clip.bytes, Opening::FilmStart);
    assert!(c.faults.is_empty(), "{:#?}", c.faults);
    assert!(
        layout_faults(&layout).is_empty(),
        "{:?}",
        layout_faults(&layout)
    );
}

/// The comparison can tell a stream that opened in the wrong place, in the picture or the sound.
#[tokio::test]
async fn negative_control_a_stream_opening_elsewhere_is_caught() {
    let Some(tools) = tools() else { return };
    let clip = clip_with(&[], 2, 1);
    let index = index_of(&clip);
    let served = start(&tools, job(&clip.path, Options::default())).await;
    let at = index.keyframes.len() / 2;
    let key = index.keyframes[at];
    let (bytes, _) = get(
        served.addr,
        &format!("{}/stream.mkv?start_ms={}", served.base, key.pts_ms),
        &[],
    )
    .await;
    let (good, _) = compare(&bytes, &clip.bytes, opening_at(&key));
    assert!(good.faults.is_empty(), "{:?}", good.faults);
    let next = index.keyframes[at + 1];
    let (other_key, _) = compare(&bytes, &clip.bytes, opening_at(&next));
    assert!(other_key.has("timestamps"), "{:?}", other_key.faults);
    let late_sound = Opening::Keyframe {
        key_ms: key.pts_ms,
        sound_from_ms: key.earliest_decodable_ms + 50,
    };
    let (late, _) = compare(&bytes, &clip.bytes, late_sound);
    assert!(
        late.has("timestamps") && !late.has("video"),
        "{:?}",
        late.faults
    );
}

/// A dropped frame that opened a cluster can't leave that cluster's time behind the one before, and every
/// block keeps its own time. This is how a film's opening looks, as FFmpeg's reader writes it.
#[test]
fn leaving_out_a_clusters_first_frame_keeps_cluster_times_in_order() {
    let plain =
        mp_dovi::read_video_packets(&mp_dovi::synth::p7_clip(Layer::Mel, &[]).unwrap()).unwrap();
    let at = key_with_rasl(&plain.packets, plain.length_size);
    let key = plain.packets[at].0;
    // Each frame in its own cluster, timed by the frame, so a RASL frame's cluster is behind the keyframe's.
    let mut clip = mp_dovi::synth::p7_clip_from_frame(Layer::Mel, at).unwrap();
    clip = one_cluster_a_frame(&clip);
    let mut before = MkvReader::new(Cursor::new(&clip));
    while before.next_block().unwrap().is_some() {}
    assert!(before.layout.cluster_times_backwards > 0, "nothing to test");
    let mut rewriter = StreamRewriter::new(Options::default());
    let mut out = vec![];
    rewriter.push(&clip, &mut out).unwrap();
    let stats = rewriter.finish().unwrap();
    assert!(stats.undecodable_leading_dropped > 0);
    let mut after = MkvReader::new(Cursor::new(&out));
    let mut times = vec![];
    while let Some(block) = after.next_block().unwrap() {
        times.push(block.time_ms);
    }
    let wanted: Vec<i64> = {
        let mut source = mp_dovi::read_video_packets(&clip)
            .unwrap()
            .packets
            .into_iter();
        let first = source.next().unwrap().0;
        assert_eq!(first, key);
        let rest: Vec<i64> = source
            .map(|f| f.0)
            .skip(stats.undecodable_leading_dropped as usize)
            .collect();
        std::iter::once(first).chain(rest).collect()
    };
    assert_eq!(times, wanted, "a block's own time changed");
    assert_eq!(after.layout.cluster_times_backwards, 0);
}

/// Rewrites a clip with one cluster per block, each timed by its block.
fn one_cluster_a_frame(clip: &[u8]) -> Vec<u8> {
    fn element(id: &[u8], payload: &[u8]) -> Vec<u8> {
        let mut out = id.to_vec();
        out.extend_from_slice(&(payload.len() as u64 | (1 << 56)).to_be_bytes());
        out.extend_from_slice(payload);
        out
    }
    let packets = mp_dovi::read_video_packets(clip).unwrap();
    let head_end = clip
        .windows(4)
        .position(|w| w == [0x1f, 0x43, 0xb6, 0x75])
        .unwrap();
    let segment_head = clip
        .windows(4)
        .position(|w| w == [0x18, 0x53, 0x80, 0x67])
        .unwrap();
    let mut body = clip[segment_head + 12..head_end].to_vec();
    for (time, key, data) in &packets.packets {
        let mut cluster = element(&[0xE7], &(*time as u64).to_be_bytes());
        let mut block = vec![0x81, 0, 0, u8::from(*key) << 7];
        block.extend_from_slice(data);
        cluster.extend(element(&[0xA3], &block));
        body.extend(element(&[0x1f, 0x43, 0xb6, 0x75], &cluster));
    }
    let mut out = clip[..segment_head].to_vec();
    out.extend(element(&[0x18, 0x53, 0x80, 0x67], &body));
    out
}

/// The one allowance on keyframe flags is exact. A frame the source doesn't flag may gain the flag if its
/// slices say it's random access. A flag on any other frame is a fault.
#[tokio::test]
async fn negative_control_only_a_random_access_frame_may_gain_a_keyframe_flag() {
    let Some(tools) = tools() else { return };
    let clip = clip();
    let served = start(&tools, job(&clip.path, Options::default())).await;
    let (bytes, _) = get(served.addr, &format!("{}/stream.mkv", served.base), &[]).await;
    let source = mp_dovi::read_video_packets(&clip.bytes).unwrap();
    let width = source.length_size;
    let flag_at =
        |file: &[u8], frame: &[u8]| file.windows(frame.len()).position(|w| w == frame).unwrap() - 1;
    // A source that forgets one keyframe's flag, as two of the real film's frames do.
    let key = source.packets.iter().skip(1).find(|f| f.1).unwrap();
    let mut forgetful = clip.bytes.clone();
    forgetful[flag_at(&clip.bytes, &key.2)] &= 0x7f;
    let (c, _) = compare(&bytes, &forgetful, Opening::FilmStart);
    assert!(c.faults.is_empty(), "{:?}", c.faults);
    assert_eq!(c.key_flags_added, 1);
    // A stream flagging a frame that isn't random access.
    let out = mp_dovi::read_video_packets(&bytes).unwrap();
    let plain = out
        .packets
        .iter()
        .find(|f| !f.1 && !(16..=23).contains(&kind_of(&f.2, width)))
        .unwrap();
    let mut wrong = bytes.clone();
    wrong[flag_at(&bytes, &plain.2)] |= 0x80;
    let (c, _) = compare(&wrong, &clip.bytes, Opening::FilmStart);
    assert!(c.has("flags"), "{:?}", c.faults);
    assert_eq!(c.key_flags_added, 0);
}

/// A session left paused for too long goes, with its reader.
#[tokio::test]
async fn an_idle_session_goes_with_its_reader() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("long.mkv");
    std::fs::write(&path, p7_clip_repeated(Layer::Mel, 2500).unwrap()).unwrap();
    let dv = DvJob {
        audio: AudioStep::None,
        ..job(&path, Options::default())
    };
    let served = start(&tools, dv).await;
    let addr = served.addr;
    let url = format!("{}/stream.mkv", served.base);
    let stream =
        tokio::task::spawn_blocking(move || HttpStream::request(addr, "GET", &url, &[]).unwrap())
            .await
            .unwrap();
    let pid = served.session.reader_pid().unwrap();
    // Nobody's reading, so it stops handing anything over, and it goes idle.
    wait_until("it never went idle", Duration::from_secs(10), || {
        served.session.idle() > Duration::from_millis(300)
    })
    .await;
    assert_eq!(
        served.manager.reap_idle(Duration::from_millis(300)).await,
        1
    );
    assert_eq!(served.session.active_runs(), 0);
    assert_process(pid, false, "the reader outlived its session");
    let (_, stream) = tokio::task::spawn_blocking(move || stream.body())
        .await
        .unwrap();
    assert!(stream.cut_short);
}

/// A gate the stream runs past stops it. Sending on from the wrong place would look right to a player.
#[test]
fn negative_control_a_stream_that_passes_its_keyframe_stops() {
    let clip = mp_dovi::synth::p7_clip(Layer::Mel, &[]).unwrap();
    let frames = mp_dovi::read_video_packets(&clip).unwrap().packets;
    let key = frames.iter().skip(1).find(|f| f.1).unwrap().0;
    let mut rewriter = StreamRewriter::from_keyframe(
        Options::default(),
        StartGate {
            key_ms: key - 1,
            sound_from_ms: key - 1,
        },
    );
    let mut out = vec![];
    let err = rewriter.push(&clip, &mut out).unwrap_err();
    assert!(
        matches!(err, mp_dovi::ConvertError::MissedStart { wanted_ms, reached_ms }
            if wanted_ms == key - 1 && reached_ms == key),
        "{err}"
    );
}

/// `Range` and `HEAD` do what `http.rs` says they do, and neither starts anything it shouldn't.
#[tokio::test]
async fn range_and_head_behave_as_written() {
    let Some(tools) = tools() else { return };
    let clip = clip();
    let served = start(&tools, job(&clip.path, Options::default())).await;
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
    // The same blocks either way. FFmpeg's writer picks new track IDs for each run, so not the same bytes.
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

    // HTTP/1.0 has no way to say a stream was cut short.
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
}

/// One small stream goes through the other routes as 404s, and the other way round.
#[tokio::test]
async fn hls_routes_arent_there_for_a_stream_session() {
    let Some(tools) = tools() else { return };
    let clip = clip();
    let served = start(&tools, job(&clip.path, Options::default())).await;
    for route in ["master.m3u8", "media.m3u8", "init.mp4", "seg/00000.m4s"] {
        let (_, response) = get(served.addr, &format!("{}/{route}", served.base), &[]).await;
        assert_eq!(response.status, 404, "{route}");
    }
    let (_, response) = get(served.addr, "/nobody/stream.mkv", &[]).await;
    assert_eq!(response.status, 404);
}

/// Says whether a process is there, by `ps`, which doesn't care what the code thinks. Windows has no `ps`,
/// so there the tests rest on `active_runs` and `reader_pid` alone, and nothing outside the code looks.
fn assert_process(pid: u32, there: bool, what: &str) {
    #[cfg(unix)]
    {
        let found = std::process::Command::new("ps")
            .args(["-p", &pid.to_string(), "-o", "stat="])
            .output()
            .map(|o| {
                let state = String::from_utf8_lossy(&o.stdout);
                let state = state.trim();
                !state.is_empty() && !state.starts_with('Z')
            })
            .unwrap_or(false);
        assert_eq!(found, there, "{what}");
    }
    #[cfg(not(unix))]
    let _ = (pid, there, what);
}

async fn wait_until(what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + limit;
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn files_under(root: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    let mut todo = vec![root.to_owned()];
    while let Some(dir) = todo.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                todo.push(path);
            } else {
                out.push(path);
            }
        }
    }
    out
}

/// A client that stops reading holds the source back, and carries on from where it was. Then a client
/// hanging up stops the reader and the task, and leaves no file.
#[tokio::test]
async fn a_slow_reader_slows_the_source_and_hanging_up_leaves_nothing() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("long.mkv");
    // Over 40 MB, which is far past what a socket, a pipe and the buffer hold between them.
    let bytes = p7_clip_repeated(Layer::Mel, 2500).unwrap();
    assert!(bytes.len() > 40_000_000, "{}", bytes.len());
    std::fs::write(&path, &bytes).unwrap();
    let dv = DvJob {
        audio: AudioStep::None,
        ..job(&path, Options::default())
    };
    let served = start(&tools, dv).await;
    let addr = served.addr;
    let url = format!("{}/stream.mkv", served.base);

    let mut stream =
        tokio::task::spawn_blocking(move || HttpStream::request(addr, "GET", &url, &[]).unwrap())
            .await
            .unwrap();
    assert_eq!(stream.status, 200);
    let pid = served.session.reader_pid().expect("a reader is running");
    assert_process(pid, true, "no reader is running");

    // Read nothing. It goes as far as the buffers and stops, far short of the whole clip.
    let session = served.session.clone();
    let mut last = 0;
    let mut same_for = 0;
    let settled = Instant::now();
    while same_for < 25 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let now = session.status().bytes;
        same_for = if now == last { same_for + 1 } else { 0 };
        last = now;
        assert!(
            settled.elapsed() < Duration::from_secs(60),
            "it never stopped"
        );
    }
    let held = session.status().bytes;
    eprintln!(
        "  with no reader, {held} of {} bytes went out, and it stopped",
        bytes.len()
    );
    assert!(
        held < bytes.len() as u64 / 2,
        "{held} of {} bytes with nobody reading",
        bytes.len()
    );
    assert_process(pid, true, "a slow reader isn't a reason to stop");

    // Read a good deal, and it carries on past that.
    let read = tokio::task::spawn_blocking(move || {
        let mut buf = vec![0u8; 1024 * 1024];
        let mut total = 0usize;
        while total < 16 * 1024 * 1024 {
            let n = std::io::Read::read(&mut stream, &mut buf).unwrap();
            assert!(n > 0);
            total += n;
        }
        (stream, total)
    })
    .await
    .unwrap();
    let (stream, total) = read;
    wait_until("it didn't carry on", Duration::from_secs(10), || {
        session.status().bytes > held
    })
    .await;
    eprintln!(
        "  after reading {total} bytes, {} went out",
        session.status().bytes
    );

    // Hang up partway. The reader goes, the task goes, and there are no files beyond the index's cache.
    let before_hang_up = Instant::now();
    drop(stream);
    wait_until(
        "the run outlived its client",
        Duration::from_secs(5),
        || session.active_runs() == 0,
    )
    .await;
    assert_process(pid, false, "the reader outlived its client");
    eprintln!(
        "  gone {} ms after hanging up",
        before_hang_up.elapsed().as_millis()
    );
    assert_eq!(session.reader_pid(), None);
    let status = session.status();
    assert!(!status.ended_whole);
    assert_eq!(status.failure, None, "hanging up isn't a failure");
    let left: Vec<_> = files_under(served.root.path())
        .into_iter()
        .filter(|p| !p.components().any(|c| c.as_os_str() == "keyframes"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

/// A second request replaces the first: one viewer, one place, one reader. The first stream is cut off,
/// and doesn't look finished.
#[tokio::test]
async fn a_new_request_replaces_the_stream_and_the_old_one_is_cut_off() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("long.mkv");
    std::fs::write(&path, p7_clip_repeated(Layer::Mel, 2500).unwrap()).unwrap();
    let dv = DvJob {
        audio: AudioStep::None,
        ..job(&path, Options::default())
    };
    let served = start(&tools, dv).await;
    let addr = served.addr;
    let url = format!("{}/stream.mkv", served.base);
    let first = {
        let url = url.clone();
        tokio::task::spawn_blocking(move || HttpStream::request(addr, "GET", &url, &[]).unwrap())
            .await
            .unwrap()
    };
    let first_pid = served.session.reader_pid().unwrap();
    let second = {
        let url = url.clone();
        tokio::task::spawn_blocking(move || HttpStream::request(addr, "GET", &url, &[]).unwrap())
            .await
            .unwrap()
    };
    assert_eq!(second.status, 200);
    assert_eq!(served.session.active_runs(), 1);
    assert_ne!(served.session.reader_pid(), Some(first_pid));
    assert_process(first_pid, false, "the replaced reader is still there");
    let (_, first) = tokio::task::spawn_blocking(move || first.body())
        .await
        .unwrap();
    assert!(first.cut_short, "the replaced stream looked finished");
    assert!(!first.ended_whole);

    // Stopping the session ends what's left of it the same way.
    let (status, _) = {
        let base = served.base.clone();
        let response = tokio::task::spawn_blocking(move || {
            HttpStream::request(addr, "DELETE", &base, &[]).unwrap()
        })
        .await
        .unwrap();
        (response.status, ())
    };
    assert_eq!(status, 204);
    let (_, second) = tokio::task::spawn_blocking(move || second.body())
        .await
        .unwrap();
    assert!(second.cut_short, "a stopped stream looked finished");
    assert_eq!(served.session.active_runs(), 0);
    let refused = served.session.stream(0).await;
    assert!(matches!(refused, Err(SessionError::Stopped)));
}

/// Reads a stream that's meant to fail. Everything that arrived must be good, right up to the cut.
fn assert_good_up_to_the_cut(bytes: &[u8], clip_bytes: &[u8]) -> Comparison {
    let width = mp_dovi::read_video_packets(clip_bytes).unwrap().length_size;
    let mut out = MkvReader::new(Cursor::new(bytes));
    let mut source = SourceStream::new(
        MkvReader::new(Cursor::new(clip_bytes)),
        1,
        Some(2),
        width,
        Opening::FilmStart,
    );
    // Reads until the bytes stop, and compares what's there without asking the two to end together.
    let frames = {
        let mut counter = MkvReader::new(Cursor::new(bytes));
        let mut tracks = vec![];
        while let Ok(Some(block)) = counter.next_block() {
            tracks.push(block.track);
        }
        let video = counter.track_with_codec("V_MPEGH/ISO/HEVC");
        tracks.iter().filter(|t| Some(**t) == video).count() as u64
    };
    let c = compare_stream(&mut out, &mut source, Some(frames), |_| {});
    assert!(c.faults.is_empty(), "before the cut: {:#?}", c.faults);
    c
}

/// A source that ends partway, after the index has seen all of it, doesn't end the stream cleanly.
#[tokio::test]
async fn a_source_that_ends_midway_ends_the_stream_with_a_route() {
    let Some(tools) = tools() else { return };
    let clip = clip();
    let served = start(&tools, job(&clip.path, Options::default())).await;
    // Cut the file in the middle of a cluster, the way a dropped disk or a failed copy would.
    std::fs::write(&clip.path, &clip.bytes[..clip.bytes.len() / 2]).unwrap();
    let (bytes, response) = get(served.addr, &format!("{}/stream.mkv", served.base), &[]).await;
    assert_eq!(response.status, 200, "the first frame is there");
    assert!(response.cut_short, "it ended looking complete");
    assert!(!response.ended_whole);
    assert_good_up_to_the_cut(&bytes, &clip.bytes);
    let status = served.session.status();
    let failure = status.failure.expect("no failure recorded");
    assert_eq!(
        failure.route,
        FailedRoute::Repackage {
            container: Container::Matroska
        }
    );
    assert!(failure.why.contains("ended early"), "{}", failure.why);
    assert!(!status.ended_whole);
    assert!(!failure.why.contains(&*clip.path.to_string_lossy()));
    // It says so to a client that asks.
    let (body, response) = get(served.addr, &format!("{}/stream/status", served.base), &[]).await;
    assert_eq!(response.status, 200);
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        json["failure"]["route"]["Repackage"]["container"],
        "Matroska"
    );
    assert_eq!(json["ended_whole"], false);
}

/// A broken packet partway, in the picture, stops the stream at that frame, with the rewriter's route.
#[tokio::test]
async fn a_broken_packet_stops_the_stream_at_that_frame() {
    let Some(tools) = tools() else { return };
    for (fault, words) in [
        (Fault::BadNalLength(100), "frame 100"),
        (Fault::BrokenRpu(100), "frame 100"),
        (Fault::NoRpu(100), "frame 100"),
    ] {
        let clip = clip_with(&[fault], 1, 1);
        let served = start(&tools, job(&clip.path, Options::default())).await;
        let (bytes, response) = get(served.addr, &format!("{}/stream.mkv", served.base), &[]).await;
        assert_eq!(response.status, 200, "{fault:?}");
        assert!(response.cut_short, "{fault:?} ended looking complete");
        let status = served.session.status();
        let failure = status.failure.expect("no failure recorded");
        assert_eq!(failure.route, FailedRoute::DvRewrite, "{fault:?}");
        assert!(failure.why.contains(words), "{fault:?}: {}", failure.why);
        // What did go out is good, and nothing after the broken frame's cluster does.
        let good = mp_dovi::synth::p7_clip_with_sound(Layer::Fel, &[], 1, &clip.sound).unwrap();
        let c = assert_good_up_to_the_cut(&bytes, &good);
        assert!(c.video.compared < 101, "{fault:?}: {}", c.video.compared);
        assert_eq!(served.session.active_runs(), 0);
    }
}

/// Failing before the first frame is an honest HTTP error, with the route, and not a stream that stops.
#[tokio::test]
async fn failing_before_the_first_frame_is_a_500_with_the_route() {
    let Some(tools) = tools() else { return };
    let clip = clip_with(&[Fault::NoRpu(0)], 1, 1);
    let served = start(&tools, job(&clip.path, Options::default())).await;
    let (body, response) = get(served.addr, &format!("{}/stream.mkv", served.base), &[]).await;
    assert_eq!(response.status, 500);
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["failure"]["route"], "DvRewrite");
    // The reason stays on the server. A client gets the route, and it can hold FFmpeg's own words.
    assert_eq!(json["failure"].get("why"), None);
    let failure = served.session.failure().expect("no failure recorded");
    assert!(failure.why.contains("no Dolby Vision metadata"));
    assert_eq!(served.session.active_runs(), 0);
}

/// A reader that dies partway stops the stream too, with its route. This stands in for a crash. It kills
/// the process with `kill`, so it only runs where that is.
#[cfg(unix)]
#[tokio::test]
async fn a_reader_that_dies_stops_the_stream() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("long.mkv");
    std::fs::write(&path, p7_clip_repeated(Layer::Mel, 2500).unwrap()).unwrap();
    let dv = DvJob {
        audio: AudioStep::None,
        ..job(&path, Options::default())
    };
    let served = start(&tools, dv).await;
    let addr = served.addr;
    let url = format!("{}/stream.mkv", served.base);
    let stream =
        tokio::task::spawn_blocking(move || HttpStream::request(addr, "GET", &url, &[]).unwrap())
            .await
            .unwrap();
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
    assert!(
        !failure.why.contains(&*path.to_string_lossy()),
        "{}",
        failure.why
    );
}

/// An index that disagrees with the film: a seek stops, and a cached copy goes.
#[tokio::test]
async fn negative_control_an_index_that_doesnt_match_stops_the_seek_and_loses_its_cache() {
    let Some(tools) = tools() else { return };
    let clip = clip_with(&[], 3, 1);
    let mut index = index_of(&clip);
    // A keyframe the film doesn't have, between two it does.
    let (a, b) = (index.keyframes[6], index.keyframes[7]);
    let invented = Keyframe {
        pts_ms: (a.pts_ms + b.pts_ms) / 2,
        earliest_decodable_ms: (a.pts_ms + b.pts_ms) / 2,
        earliest_ms: (a.pts_ms + b.pts_ms) / 2,
        ..a
    };
    index.keyframes.insert(7, invented);
    let dir = tempfile::tempdir().unwrap();
    let cached = dir.path().join("cached.json");
    std::fs::write(&cached, b"{}").unwrap();
    let session = DvMatroskaSession::new(
        tools.clone(),
        job(&clip.path, Options::default()),
        MatroskaConfig::default(),
        index,
        Some(cached.clone()),
        0,
    );
    let refused = session.stream(invented.pts_ms as u64).await;
    let Err(SessionError::Stream(failure)) = refused else {
        panic!("it should have stopped");
    };
    assert_eq!(failure.route, FailedRoute::DvRewrite);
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

/// A device like a Shield is said to be: profile 8.1 and TrueHD passthrough, and nobody has tried a live
/// Matroska stream on it.
fn shield_like() -> DeviceCaps {
    let mode = json!({"width": 3840, "height": 2160, "refresh": {"num": 60, "den": 1}, "dynamic_range": "Sdr"});
    let hdr = json!([fact(json!("Hdr10")), fact(json!("DolbyVision"))]);
    serde_json::from_value(json!({
        "schema_version": CAPS_SCHEMA_VERSION,
        "surface": "test",
        "device_class": "App",
        "model": serde_json::to_value(DeviceModel::default()).unwrap(),
        "engines": [{
            "engine": "media3",
            "containers": [fact(json!("FragmentedMp4Hls")), fact(json!("Mp4")), fact(json!("Matroska"))],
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

fn report(matroska_stream: Result<(), String>) -> SelfTest {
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
        matroska_stream: matroska_stream.clone(),
        plain_matroska: matroska_stream,
    }
}

fn request_for(media: core_mediainfo::MediaInfo, report: &SelfTest) -> Request {
    Request {
        versions: vec![Version {
            id: "main".into(),
            media,
        }],
        caps: shield_like(),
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

/// What the engine itself plans for this film and device is startable: that's the point. And when the
/// self-test fails, it plans something else.
#[tokio::test]
async fn the_engines_own_plan_starts_this_route_and_only_when_the_self_test_passed() {
    let Some(tools) = tools() else { return };
    let clip = clip();
    let (media, _) = probe_source(&tools, &clip.path).await.unwrap();
    assert!(media.audio.iter().any(|a| a.codec == AudioCodec::TrueHd));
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
    assert!(
        matches!(plan.video, VideoAction::DvRewrite { .. }),
        "{plan:#?}"
    );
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
    assert_eq!(PlanRoute::of(&plan), PlanRoute::DolbyVisionMatroska);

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
    let ActiveSession::DolbyVisionMatroska(session) = session else {
        panic!("the wrong route");
    };
    assert_eq!(session.runs_started(), 0, "it starts nothing until asked");
    let addr = serve(manager.clone()).await;
    let (bytes, response) = get(addr, &format!("/{}/stream.mkv", session.id()), &[]).await;
    assert!(response.ended_whole);
    let (c, _) = compare(&bytes, &clip.bytes, Opening::FilmStart);
    assert!(c.faults.is_empty(), "{:#?}", c.faults);

    // A self-test that failed: the engine doesn't plan this, and a plan from before that is refused,
    // with the route.
    let failed = report(Err("no".into()));
    let other = decide(&request_for(media.clone(), &failed));
    assert_ne!(other.delivery, plan.delivery, "{other:#?}");
    let refused = manager
        .start_from_plan(&plan, &media, &failed, &clip.path, None, root.path(), 0)
        .await;
    let Err(error) = refused else {
        panic!("a failed self-test should refuse this")
    };
    assert_eq!(
        error.failed_route(),
        Some(FailedRoute::Repackage {
            container: Container::Matroska
        })
    );
    // Once the route's been reported as failed, the engine looks elsewhere too.
    let mut told = request_for(media.clone(), &passed);
    told.choice.excluded_routes = vec![FailedRoute::Repackage {
        container: Container::Matroska,
    }];
    assert_ne!(decide(&told).delivery, plan.delivery);
}

fn fake_plan(audio: AudioAction) -> core_decision::PlaybackPlan {
    core_decision::PlaybackPlan {
        status: PlanStatus::Ready,
        engine: Some("e".into()),
        version: Some("main".into()),
        delivery: Delivery::DirectStream {
            container: Container::Matroska,
        },
        video: VideoAction::DvRewrite {
            to: core_capabilities::DvProfileCap::P8_1,
        },
        audio,
        subtitles: core_decision::SubAction::Off,
        subtitle_error: None,
        display_request: None,
        expected: core_decision::ExpectedOutput {
            picture: Picture::DolbyVision,
            atmos: true,
            channels: 2,
        },
        ladder_step: 4,
        reasons: vec![],
        alternatives: vec![],
        decision_rules_version: 1,
    }
}

/// Plans this route can't do are refused by name, and never lose the sound quietly.
#[tokio::test]
async fn plans_this_route_cant_do_are_refused() {
    let Some(tools) = tools() else { return };
    let clip = clip();
    let (media, _) = probe_source(&tools, &clip.path).await.unwrap();
    let ok = report(Ok(()));
    let source = clip.path.as_path();
    // Copying, passing through, and decoding on the device all mean the same bytes here.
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
        assert_eq!(
            DvJob::from_matroska_plan(&fake_plan(copying), &media, &ok, source)
                .unwrap()
                .audio,
            AudioStep::Copy { stream: 1 }
        );
    }
    let plan = fake_plan(AudioAction::Copy { track: 9 });
    assert!(matches!(
        DvJob::from_matroska_plan(&plan, &media, &ok, source),
        Err(PlanError::BadMedia(_))
    ));
    let plan = fake_plan(AudioAction::Transcode {
        track: 1,
        codec: AudioCodec::Eac3,
        channels: 6,
    });
    assert!(matches!(
        DvJob::from_matroska_plan(&plan, &media, &ok, source),
        Err(PlanError::NotBuilt(_))
    ));
    let mut wrong_sound = media.clone();
    wrong_sound.audio[0].codec = AudioCodec::Ac3;
    let plan = fake_plan(AudioAction::Copy { track: 1 });
    assert!(matches!(
        DvJob::from_matroska_plan(&plan, &wrong_sound, &ok, source),
        Err(PlanError::NotBuilt(_))
    ));
    // A plain copy isn't this route's: the rewrite refuses it by name, and the session manager sends it
    // to the plain copy (SRV-283), which `plain_matroska.rs` checks.
    let mut plain = fake_plan(AudioAction::Copy { track: 1 });
    plain.video = VideoAction::Copy;
    assert_eq!(PlanRoute::of(&plain), PlanRoute::PlainMatroska);
    assert!(matches!(
        DvJob::from_matroska_plan(&plain, &media, &ok, source),
        Err(PlanError::MatroskaWithoutRewrite)
    ));
    let root = tempfile::tempdir().unwrap();
    let manager = SessionManager::new(tools, root.path().to_owned(), SessionConfig::default());
    let started = manager
        .start_from_plan(&plain, &media, &ok, source, None, root.path(), 0)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(started, ActiveSession::PlainMatroska(_)));
    manager.stop_all().await;
    // Not profile 7.
    let mut not_p7 = media.clone();
    not_p7.video[0].hdr.dolby_vision = None;
    assert!(matches!(
        DvJob::from_matroska_plan(&fake_plan(AudioAction::None), &not_p7, &ok, source),
        Err(PlanError::BadMedia(_))
    ));
}

/// The self-test passes on a good build, and fails on a conversion made wrong in each way a stream can
/// be wrong. So it's the run that says the route works, and not a flag.
#[tokio::test]
async fn the_self_test_passes_and_fails_for_the_right_reasons() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let started = Instant::now();
    self_test_with(&tools, dir.path(), Options::default())
        .await
        .unwrap();
    eprintln!("  self-test took {} ms", started.elapsed().as_millis());
    assert!(!dir.path().join("dv-matroska-selftest").exists());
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
        (Mutant::KeepConfig, "dvvC"),
    ] {
        let err = self_test_with(&tools, dir.path(), Options::default().with_mutant(mutant))
            .await
            .unwrap_err();
        assert!(err.contains(words), "{mutant:?}: {err}");
    }
    // An FFmpeg that isn't one. A shell script, so only where those run.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let fake = dir.path().join("ffmpeg");
        std::fs::write(&fake, "#!/bin/sh\nexit 1\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let err = self_test_with(&FfmpegTools::beside(&fake), dir.path(), Options::default())
            .await
            .unwrap_err();
        eprintln!("  with a fake FFmpeg: {err}");
    }
}

/// A real decoder reads the live stream, from the start and from a seek point, piped from a socket. Our
/// LGPL FFmpeg has no network, so the pipe stands in for one. It shows the bytes make sense to a decoder.
/// It doesn't show Dolby Vision: this decoder ignores that, and nothing's on a screen.
#[tokio::test]
async fn a_real_decoder_reads_the_stream_with_no_errors() {
    let Some(tools) = tools() else { return };
    let clip = clip_with(&[], 3, 1);
    let index = index_of(&clip);
    let served = start(&tools, job(&clip.path, Options::default())).await;
    let key = index.keyframes[index.keyframes.len() / 2];
    for (path, opening) in [
        (format!("{}/stream.mkv", served.base), None),
        (
            format!("{}/stream.mkv?start_ms={}", served.base, key.pts_ms),
            Some(key),
        ),
    ] {
        let (bytes, response) = get(served.addr, &path, &[]).await;
        assert!(response.ended_whole);
        let mut decoder = tokio::process::Command::new(&tools.ffmpeg)
            .args([
                "-hide_banner",
                "-nostdin",
                "-v",
                "error",
                "-xerror",
                "-f",
                "matroska",
                "-i",
                "pipe:0",
                "-map",
                "0:v",
                "-map",
                "0:a",
                "-f",
                "null",
                "-",
            ])
            .stdin(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = decoder.stdin.take().unwrap();
        tokio::spawn(async move {
            let _ = tokio::io::AsyncWriteExt::write_all(&mut stdin, &bytes).await;
        });
        let done = decoder.wait_with_output().await.unwrap();
        let said = String::from_utf8_lossy(&done.stderr);
        assert!(done.status.success(), "{opening:?}: {said}");
        assert!(said.trim().is_empty(), "{opening:?}: {said}");
    }
}

/// A seek's entry point, in terms of a film's real shape: a second keyframe has no room for a run-up, so
/// it's read from the file's start, and the gate still opens it on the right frame.
#[test]
fn entries_are_exact_about_the_film_start() {
    let key = |pts_ms: i64| Keyframe {
        pts_ms,
        position: 0,
        nal_type: 21,
        rasl: 2,
        radl: 0,
        earliest_ms: pts_ms - 84,
        earliest_decodable_ms: pts_ms,
    };
    let keys = [key(84), key(334), key(1210)];
    let entry = entry_for(&keys, 400, 500).unwrap();
    assert_eq!(entry.read_from_ms, None);
    assert_eq!(entry.gate.unwrap().key_ms, 334);
}
