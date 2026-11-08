//! SRV-081: a profile 7 film as a whole session. The playlist is listed before any video is made,
//! segments come on demand, a seek is a new run, and the bytes don't depend on the run.
//!
//! The clips are synthetic (`mp_dovi::synth`), so these test the plumbing and the metadata. A real film
//! goes through `examples/dv_session_check.rs`, and a real player through
//! `spikes/server-media/apple/DvJumpProbe.swift`.
//!
//! These need an LGPL FFmpeg, as `dv_rewrite.rs` does. With none, each prints SKIPPED and passes, and
//! `MP_REQUIRE_TRANSCODE=1` turns the skip into a failure.

mod support;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use core_capabilities::DvProfileCap;
use core_decision::{
    AudioAction, Delivery, ExpectedOutput, FailedRoute, Picture, PlanStatus, PlaybackPlan,
    SubAction, VideoAction,
};
use core_mediainfo::{AudioCodec, Container, MediaInfo};
use mp_dovi::index::{CueProblem, IndexSource, KeyframeIndex};
use mp_dovi::synth::{Layer, p7_clip, p7_clip_from_frame, p7_clip_repeated, rpu_nal};
use mp_dovi::{Mutant, Options};
use mp_transcode::dv_index::{Boundaries, IndexOrigin, SegmentPlan, cache_path, load_index};
use mp_transcode::dv_remux::DvJob;
use mp_transcode::dv_session::{
    DvSession, DvSessionConfig, INDEX_MISMATCH, IndependentClaim, master_text,
};
use mp_transcode::ffmpeg::capture_for;
use mp_transcode::fmp4::{Init, StreamFacts, segment_frames};
use mp_transcode::pipeline::{AudioStep, PlanError, probe_source};
use mp_transcode::session::{ActiveSession, PlanRoute, SessionConfig, SessionManager};
use mp_transcode::{BuildInfo, FfmpegTools, Licence, ProcessState, SelfTest, SessionError};
use support::dv_checks::{self, http_get};

const FRAME_MS: i64 = 42;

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

fn job(source: &Path, audio: AudioStep, options: Options) -> DvJob {
    DvJob {
        source: source.to_owned(),
        video_stream: 0,
        audio,
        options,
    }
}

fn config() -> DvSessionConfig {
    DvSessionConfig {
        segment_secs: 2,
        ahead_segments: 100_000,
        ..DvSessionConfig::default()
    }
}

async fn start(
    tools: &FfmpegTools,
    root: &Path,
    job: DvJob,
    config: DvSessionConfig,
    start_ms: u64,
) -> Arc<DvSession> {
    let (index, _) = load_index(&job.source, job.video_stream, None).unwrap();
    DvSession::start(
        tools.clone(),
        job,
        root,
        config,
        index,
        Some(24000.0 / 1001.0),
        None,
        start_ms,
    )
    .await
    .unwrap()
}

async fn segment_bytes(session: &DvSession, n: u32) -> Vec<u8> {
    std::fs::read(session.segment(n).await.unwrap()).unwrap()
}

/// Where two segments first part, by box, for a failure message.
fn first_difference(a: &[u8], b: &[u8]) -> String {
    fn split(mut d: &[u8]) -> Vec<(String, &[u8])> {
        let mut out = vec![];
        while d.len() >= 8 {
            let len = u32::from_be_bytes(d[..4].try_into().unwrap()) as usize;
            out.push((String::from_utf8_lossy(&d[4..8]).into_owned(), &d[..len]));
            d = &d[len..];
        }
        out
    }
    let (x, y) = (split(a), split(b));
    for (i, (p, q)) in x.iter().zip(&y).enumerate() {
        if p.1 != q.1 {
            let at = p.1.iter().zip(q.1).position(|(u, v)| u != v);
            let around = |d: &[u8]| {
                let from = at.unwrap_or(0).saturating_sub(24);
                format!("{:02x?}", &d[from..(from + 40).min(d.len())])
            };
            return format!(
                "box {i}, {}, {} bytes against {}, first at {at:?}, {} against {}",
                p.0,
                p.1.len(),
                q.1.len(),
                around(p.1),
                around(q.1)
            );
        }
    }
    format!("{} boxes against {}", x.len(), y.len())
}

/// A clip with B-frames, open-GOP keyframes and a real sound track, written by FFmpeg, so it has a cue
/// list, as most films do.
async fn with_sound(
    tools: &FfmpegTools,
    dir: &Path,
    name: &str,
    clip: Vec<u8>,
    secs: u32,
) -> PathBuf {
    with_sound_at(tools, dir, name, clip, secs, 48_000).await
}

async fn with_sound_at(
    tools: &FfmpegTools,
    dir: &Path,
    name: &str,
    clip: Vec<u8>,
    secs: u32,
    rate: u32,
) -> PathBuf {
    let plain = dir.join(format!("{name}-plain.mkv"));
    std::fs::write(&plain, clip).unwrap();
    let out = dir.join(name);
    let filter = format!(
        "sine=frequency=440:sample_rate={rate}:duration={secs},aformat=channel_layouts=stereo[a]"
    );
    let run = capture_for(
        &tools.ffmpeg,
        [
            "-hide_banner",
            "-nostdin",
            "-v",
            "error",
            "-y",
            "-i",
            &plain.to_string_lossy(),
            "-filter_complex",
            &filter,
            "-map",
            "0:v",
            "-map",
            "[a]",
            "-c:v",
            "copy",
            "-c:a",
            "ac3",
            "-b:a",
            "96k",
            "-strict",
            "unofficial",
            "-f",
            "matroska",
            &out.to_string_lossy(),
        ],
        Duration::from_secs(60),
    )
    .await
    .unwrap();
    assert!(run.success, "{}", run.stderr);
    std::fs::remove_file(&plain).unwrap();
    out
}

/// What a listed playlist says against what's written, as a list of faults. Lengths have to match to
/// the millisecond: each is the gap between two segments' opening keyframes, and the last runs to the
/// end of the last frame. `SegmentPlan::length_ms` says why keyframes.
fn length_faults(listed: &[f64], written: &[(i64, i64)]) -> Vec<String> {
    let mut out = vec![];
    if listed.len() != written.len() {
        out.push(format!(
            "lengths: {} listed and {} written",
            listed.len(),
            written.len()
        ));
    }
    for (n, w) in written.windows(2).enumerate() {
        let real = (w[1].0 - w[0].0) as f64 / 1000.0;
        if (listed[n] - real).abs() > 0.0011 {
            out.push(format!(
                "lengths: segment {n} is listed at {:.3} s and runs {real:.3} s",
                listed[n]
            ));
        }
    }
    if let (Some(last), Some(claimed)) = (written.last(), listed.last()) {
        let real = (last.1 - last.0) as f64 / 1000.0;
        if (claimed - real).abs() > 2.5 * FRAME_MS as f64 / 1000.0 {
            out.push(format!(
                "lengths: the last segment is listed at {claimed:.3} s and runs {real:.3} s"
            ));
        }
    }
    out
}

fn listed(playlist: &str) -> Vec<f64> {
    playlist
        .lines()
        .filter_map(|l| l.strip_prefix("#EXTINF:"))
        .map(|l| l.trim_end_matches(',').parse().unwrap())
        .collect()
}

/// Every segment's opening keyframe's show time, and when its last frame stops.
async fn written_spans(session: &DvSession) -> Vec<(i64, i64)> {
    let init = std::fs::read(session.init_segment().await.unwrap()).unwrap();
    let info = Init::parse(&init).unwrap();
    let ms = |t: i64| (info.seconds(t) * 1000.0).round() as i64;
    let mut out = vec![];
    for n in 0..session.total_segments() {
        let frames = segment_frames(&info, &segment_bytes(session, n).await).unwrap();
        out.push((
            ms(frames[0].pts),
            frames.iter().map(|f| ms(f.pts + f.duration)).max().unwrap(),
        ));
    }
    out
}

async fn keyframes_by_ffprobe(tools: &FfmpegTools, file: &Path) -> Vec<i64> {
    dv_checks::video_packets(tools, file, &[])
        .await
        .iter()
        .filter(|p| p.key)
        .map(|p| p.pts_ms)
        .collect()
}

/// The index, on a file with no cue list and one with, against what FFmpeg itself says.
#[tokio::test]
async fn the_index_agrees_with_ffprobe_with_a_cue_list_or_without() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let plain = dir.path().join("plain.mkv");
    std::fs::write(&plain, p7_clip(Layer::Mel, &[]).unwrap()).unwrap();
    let cued = with_sound(
        &tools,
        dir.path(),
        "cued.mkv",
        p7_clip(Layer::Mel, &[]).unwrap(),
        9,
    )
    .await;

    let (index, _) = load_index(&plain, 0, None).unwrap();
    assert_eq!(index.source, IndexSource::Scan);
    let times: Vec<i64> = index.keyframes.iter().map(|k| k.pts_ms).collect();
    assert_eq!(times, keyframes_by_ffprobe(&tools, &plain).await);

    let (from_cues, _) = load_index(&cued, 0, None).unwrap();
    assert_eq!(
        from_cues.source,
        IndexSource::Cues,
        "{:?}",
        from_cues.cue_problem
    );
    let scanned = mp_transcode::dv_index::scan_file(&cued, 0).unwrap();
    assert_eq!(scanned.source, IndexSource::Scan);
    // FFmpeg cues keyframes it starts clusters on, so a cue list may hold fewer, and never others.
    let all = keyframes_by_ffprobe(&tools, &cued).await;
    assert!(from_cues.keyframes.iter().all(|k| all.contains(&k.pts_ms)));
    assert!(scanned.keyframes.iter().all(|k| all.contains(&k.pts_ms)));
    assert_eq!(scanned.keyframes.len(), all.len());
    for k in &from_cues.keyframes {
        let same = scanned
            .keyframes
            .iter()
            .find(|s| s.pts_ms == k.pts_ms)
            .unwrap();
        assert_eq!(same, k);
    }
    assert_eq!(scanned.end_ms, from_cues.end_ms);
    // The clip has to hold what this index is for, or none of that showed anything.
    assert!(
        index.keyframes.iter().any(|k| k.rasl > 0),
        "no RASL frames in the clip"
    );
}

fn cue_time_positions(file: &[u8]) -> Vec<(usize, usize)> {
    // Finds each CueTime in the file's cue list: element 0xB3 directly inside a CuePoint, 0xBB.
    // The ID also appears in the seek table, where what follows isn't a CuePoint.
    let after_head = |at: &usize| *at + 4 + file[*at + 4].leading_zeros() as usize + 1;
    let cues = (0..file.len() - 16)
        .find(|at| {
            file[*at..*at + 4] == [0x1c, 0x53, 0xbb, 0x6b]
                && matches!(file[after_head(at)], 0xbb | 0xbf)
        })
        .expect("no cue list");
    let mut out = vec![];
    let mut at = after_head(&cues);
    // FFmpeg starts a list with a CRC-32.
    if file[at] == 0xbf {
        at += 6;
    }
    while file.get(at) == Some(&0xbb) {
        let width = file[at + 1].leading_zeros() as usize + 1;
        let mut size = usize::from(file[at + 1]) & ((1usize << (8 - width)) - 1);
        for b in &file[at + 2..at + 1 + width] {
            size = (size << 8) | usize::from(*b);
        }
        let body = at + 1 + width;
        assert_eq!(file[body], 0xb3);
        let len = usize::from(file[body + 1] & 0x7f);
        out.push((body + 2, len));
        at = body + size;
    }
    out
}

/// A cue is only a claim. One that doesn't hold up means a scan, which says why.
#[tokio::test]
async fn negative_control_a_cue_list_that_lies_isnt_believed() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let cued = with_sound(
        &tools,
        dir.path(),
        "cued.mkv",
        p7_clip(Layer::Mel, &[]).unwrap(),
        9,
    )
    .await;
    let mut bytes = std::fs::read(&cued).unwrap();
    let cues = cue_time_positions(&bytes);
    assert!(
        cues.len() >= 3,
        "{cues:?}, in a list of {} bytes",
        bytes.len()
    );
    let honest = load_index(&cued, 0, None).unwrap().0;
    assert_eq!(honest.source, IndexSource::Cues);

    // The second cue's time moves by a frame's worth, to somewhere with no keyframe.
    let (at, len) = cues[1];
    bytes[at + len - 1] = bytes[at + len - 1].wrapping_add(7);
    let tampered = dir.path().join("tampered.mkv");
    std::fs::write(&tampered, &bytes).unwrap();
    let index = load_index(&tampered, 0, None).unwrap().0;
    assert_eq!(index.source, IndexSource::Scan);
    assert!(
        matches!(
            index.cue_problem,
            Some(CueProblem::NoBlock(1) | CueProblem::NotKey(1))
        ),
        "{:?}",
        index.cue_problem
    );
    // And the scan, which doesn't read cues, still gets it right.
    assert_eq!(
        index.keyframes.len(),
        keyframes_by_ffprobe(&tools, &cued).await.len()
    );
}

/// The ticket's own bug: lengths in the listed playlist against what's later written. Every run here
/// is cut to the plan, so this checks the plan against FFmpeg's real output.
#[tokio::test]
async fn listed_lengths_match_whats_written_and_the_film_comes_out_whole() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p7.mkv");
    std::fs::write(&path, p7_clip(Layer::Fel, &[]).unwrap()).unwrap();
    let packets = dv_checks::video_packets(&tools, &path, &[]).await;
    let nals = dv_checks::walk_nals(&tools, &path, &[]).await;
    let root = tempfile::tempdir().unwrap();
    let session = start(
        &tools,
        root.path(),
        job(&path, AudioStep::None, Options::default()),
        config(),
        0,
    )
    .await;
    let playlist = session.media_playlist();
    assert!(playlist.contains("#EXT-X-PLAYLIST-TYPE:VOD"));
    assert!(playlist.ends_with("#EXT-X-ENDLIST\n"));
    let lengths = listed(&playlist);
    assert!(lengths.len() >= 3, "{playlist}");
    let spans = written_spans(&session).await;
    let found = length_faults(&lengths, &spans);
    assert!(found.is_empty(), "{found:#?}");
    let target: f64 = playlist
        .lines()
        .find_map(|l| l.strip_prefix("#EXT-X-TARGETDURATION:"))
        .unwrap()
        .parse()
        .unwrap();
    assert!(lengths.iter().all(|l| l.round() <= target));

    // Laid out as a finished run, this goes through the whole frame-by-frame check.
    let scratch = tempfile::tempdir().unwrap();
    let finished = scratch.path().join("run");
    std::fs::create_dir(&finished).unwrap();
    let mut text = String::new();
    // That check measures a segment from its earliest show time, so it gets lengths measured that way.
    let init = std::fs::read(session.init_segment().await.unwrap()).unwrap();
    let info = Init::parse(&init).unwrap();
    let mut earliest = vec![];
    for n in 0..session.total_segments() {
        let frames = segment_frames(&info, &segment_bytes(&session, n).await).unwrap();
        earliest.push(frames.iter().map(|f| f.pts).min().unwrap());
        let name = format!("seg{n:05}.m4s");
        std::fs::copy(session.segment(n).await.unwrap(), finished.join(&name)).unwrap();
    }
    for n in 0..earliest.len() {
        let name = format!("seg{n:05}.m4s");
        let length = earliest.get(n + 1).map_or(
            session.plan().end_ms as f64 / 1000.0 - info.seconds(earliest[n]),
            |next| info.seconds(next - earliest[n]),
        );
        text.push_str(&format!("#EXTINF:{length:.3},\n{name}\n"));
    }
    text.push_str("#EXT-X-ENDLIST\n");
    std::fs::copy(
        session.init_segment().await.unwrap(),
        finished.join("init.mp4"),
    )
    .unwrap();
    std::fs::write(finished.join("run.m3u8"), text).unwrap();
    let found = dv_checks::faults(
        &tools,
        &finished,
        scratch.path(),
        &packets,
        &nals,
        Some(dv_checks::rpu_hash(&rpu_nal(Layer::Fel.known_answer()))),
        FRAME_MS,
    )
    .await;
    assert!(found.is_empty(), "{found:#?}");
    session.stop().await.unwrap();
}

/// If the check above stopped being able to see a wrong length, it would still pass.
#[test]
fn negative_control_a_wrong_listed_length_is_caught() {
    let written = [(0, 4000), (4000, 8000), (8000, 12000)];
    assert!(length_faults(&[4.0, 4.0, 4.0], &written).is_empty());
    assert!(length_faults(&[4.002, 4.0, 4.0], &written)[0].contains("segment 0"));
    assert!(length_faults(&[4.0, 3.9, 4.0], &written)[0].contains("segment 1"));
    assert!(length_faults(&[4.0, 4.0, 5.0], &written)[0].contains("last"));
    assert!(length_faults(&[4.0, 4.0], &written)[0].contains("2 listed"));
}

/// A film opening on a keyframe with RASL frames: they're left out (DR-60), and the listing allows for
/// it, from the very first segment.
#[tokio::test]
async fn a_film_opening_on_rasl_frames_is_listed_without_them() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p7.mkv");
    let base = mp_dovi::read_video_packets(mp_dovi::synth::BASE_CLIP).unwrap();
    let keys: Vec<usize> = base
        .packets
        .iter()
        .enumerate()
        .filter(|(_, p)| p.1)
        .map(|(i, _)| i)
        .collect();
    let mut opened = None;
    for k in keys.iter().skip(1) {
        std::fs::write(&path, p7_clip_from_frame(Layer::Mel, *k).unwrap()).unwrap();
        let (index, _) = load_index(&path, 0, None).unwrap();
        if index.keyframes[0].rasl > 0 {
            opened = Some(index);
            break;
        }
    }
    let index = opened.expect("the clip has no keyframe with RASL frames to open on");
    let k = index.keyframes[0];
    assert_ne!(k.earliest_ms, k.earliest_decodable_ms);
    let root = tempfile::tempdir().unwrap();
    let session = start(
        &tools,
        root.path(),
        job(&path, AudioStep::None, Options::default()),
        config(),
        0,
    )
    .await;
    let spans = written_spans(&session).await;
    assert_eq!(spans[0].0, k.pts_ms);
    // RASL frames show before their keyframe, and none is left in this segment to do that.
    let init = std::fs::read(session.init_segment().await.unwrap()).unwrap();
    let info = Init::parse(&init).unwrap();
    let frames = segment_frames(&info, &segment_bytes(&session, 0).await).unwrap();
    let earliest = frames.iter().map(|f| f.pts).min().unwrap();
    assert_eq!(
        (info.seconds(earliest) * 1000.0).round() as i64,
        k.earliest_decodable_ms
    );
    let found = length_faults(&listed(&session.media_playlist()), &spans);
    assert!(found.is_empty(), "{found:#?}");
    assert!(session.stats().undecodable_leading_dropped > 0);
    session.stop().await.unwrap();
}

/// Segment identity. Every segment from a run that started right at it, against the same segment
/// from a run that got to it from the film's start. Picture and sound, init segment too.
#[tokio::test]
async fn a_segments_bytes_are_the_same_whichever_run_made_it() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = with_sound(
        &tools,
        dir.path(),
        "p7.mkv",
        p7_clip_repeated(Layer::Fel, 3).unwrap(),
        27,
    )
    .await;
    let dv = job(&path, AudioStep::Copy { stream: 1 }, Options::default());
    let root = tempfile::tempdir().unwrap();
    let whole = start(&tools, root.path(), dv.clone(), config(), 0).await;
    let total = whole.total_segments();
    assert!(total >= 8, "{total}");
    let mut all = vec![];
    for n in 0..total {
        all.push(segment_bytes(&whole, n).await);
    }
    let whole_init = std::fs::read(whole.init_segment().await.unwrap()).unwrap();
    let mut open_ones = 0;
    for n in 0..total {
        let at = whole.plan().segments[n as usize];
        open_ones += u32::from(at.rasl > 0);
        let fresh = start(&tools, root.path(), dv.clone(), config(), at.key_ms as u64).await;
        assert_eq!(fresh.runs_started(), 1);
        let bytes = segment_bytes(&fresh, n).await;
        assert!(
            bytes == all[n as usize],
            "segment {n} differs when a run starts at it: {}",
            first_difference(&all[n as usize], &bytes)
        );
        let init = std::fs::read(fresh.init_segment().await.unwrap()).unwrap();
        assert!(
            init == whole_init,
            "the init segment differs when a run starts at {n}"
        );
        fresh.stop().await.unwrap();
    }
    // Keyframes with RASL frames are the hard case, so the test has to have hit them.
    assert!(open_ones >= 2, "{open_ones} segments open on RASL frames");
    assert_eq!(whole.differences(), 0);
    whole.stop().await.unwrap();
}

/// The exception, stated exactly: AC-3 at 44.1 kHz is 34.83 ms a frame, so a run's sound clock can
/// differ by under a millisecond, and a sound frame can land in the next fragment for it. The picture
/// doesn't change: the same frames, at the same times, and a segment's length moves by at most a
/// couple of sound frames.
#[tokio::test]
async fn sound_frames_of_no_whole_length_can_differ_and_the_picture_doesnt() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = with_sound_at(
        &tools,
        dir.path(),
        "p7.mkv",
        p7_clip_repeated(Layer::Mel, 3).unwrap(),
        27,
        44_100,
    )
    .await;
    let dv = job(&path, AudioStep::Copy { stream: 1 }, Options::default());
    let root = tempfile::tempdir().unwrap();
    let whole = start(&tools, root.path(), dv.clone(), config(), 0).await;
    let init = std::fs::read(whole.init_segment().await.unwrap()).unwrap();
    let info = Init::parse(&init).unwrap();
    let (mut same, mut differ) = (0, 0);
    for n in 0..whole.total_segments() {
        let a = segment_bytes(&whole, n).await;
        let at = whole.plan().segments[n as usize].key_ms as u64;
        let fresh = start(&tools, root.path(), dv.clone(), config(), at).await;
        let b = segment_bytes(&fresh, n).await;
        fresh.stop().await.unwrap();
        if a == b {
            same += 1;
        } else {
            differ += 1;
        }
        assert_eq!(
            segment_frames(&info, &a).unwrap(),
            segment_frames(&info, &b).unwrap(),
            "segment {n}'s picture"
        );
        // 96 kbit/s AC-3 at 44.1 kHz is 418 bytes a frame.
        assert!(a.len().abs_diff(b.len()) < 1024, "segment {n}");
    }
    eprintln!("  {same} the same, {differ} differing in the sound");
    // If this never happens, the top of dv_session.rs is wrong to say it does.
    assert!(differ > 0, "no difference at all at 44.1 kHz");
    whole.stop().await.unwrap();
}

/// A run reaching what another made compares as it goes, and counts what doesn't match. So here a
/// segment on disk really is wrong when a run comes past it, and the count can't just be stuck at zero.
#[tokio::test]
async fn negative_control_a_run_that_differs_is_noticed() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p7.mkv");
    std::fs::write(&path, p7_clip_repeated(Layer::Mel, 2).unwrap()).unwrap();
    let root = tempfile::tempdir().unwrap();
    let session = start(
        &tools,
        root.path(),
        job(&path, AudioStep::None, Options::default()),
        config(),
        0,
    )
    .await;
    let last = session.total_segments() - 1;
    let good = segment_bytes(&session, 0).await;
    session.segment(last).await.unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while session.run_state().await != Some(ProcessState::Finished) && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(session.compared(), (0, 0));

    // Segment 3 goes wrong, and 2 goes missing, so a run has to come back over them.
    let three = session.segment(3).await.unwrap();
    let mut wrong = std::fs::read(&three).unwrap();
    let middle = wrong.len() / 2;
    wrong[middle] ^= 1;
    std::fs::write(&three, &wrong).unwrap();
    std::fs::remove_file(session.segment(2).await.unwrap()).unwrap();
    session.segment(2).await.unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while session.differences() == 0 && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(
        session.differences() >= 1,
        "a differing segment went unnoticed"
    );
    while session.run_state().await != Some(ProcessState::Finished) && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let (same, differ) = session.compared();
    assert!(differ >= 1);
    assert!(same >= 1, "nothing else was compared, so this says little");
    // What's there first stays, because a player may be reading it.
    assert_eq!(std::fs::read(&three).unwrap(), wrong);
    assert_eq!(segment_bytes(&session, 0).await, good);
    session.stop().await.unwrap();

    // A wrong conversion really does give other bytes, so comparing them means something.
    let flipped = Options::default().with_mutant(Mutant::FlipPictureBit);
    let bad = start(
        &tools,
        root.path(),
        job(&path, AudioStep::None, flipped),
        config(),
        0,
    )
    .await;
    assert_ne!(segment_bytes(&bad, 0).await, good);
    bad.stop().await.unwrap();
}

/// A wrong index never reaches a player as a wrong playlist. Each lie stops the run with a reason.
#[tokio::test]
async fn negative_control_an_index_that_doesnt_match_the_film_stops_the_run() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p7.mkv");
    std::fs::write(&path, p7_clip(Layer::Mel, &[]).unwrap()).unwrap();
    let (honest, _) = load_index(&path, 0, None).unwrap();
    // A keyframe the plan cuts at, because a lie about any other changes nothing.
    let plan = SegmentPlan::new(&honest, 2, Boundaries::AnyKeyframe);
    let key = plan.segments[1].key_ms;
    let cut = honest
        .keyframes
        .iter()
        .position(|k| k.pts_ms == key)
        .unwrap();
    type Lie = Box<dyn Fn(&mut KeyframeIndex)>;
    let lies: Vec<(&str, Lie)> = vec![
        (
            "a keyframe that isn't there",
            Box::new(move |i| i.keyframes[cut].pts_ms += 20),
        ),
        (
            "a listed start that's wrong",
            Box::new(move |i| i.keyframes[cut].earliest_ms += 20),
        ),
        ("a film that ends sooner", Box::new(|i| i.end_ms -= 2000)),
        (
            "keyframes past the end",
            Box::new(|i| {
                let mut extra = *i.keyframes.last().unwrap();
                extra.pts_ms += 3000;
                extra.earliest_ms += 3000;
                extra.earliest_decodable_ms += 3000;
                i.keyframes.push(extra);
            }),
        ),
    ];
    for (name, lie) in lies {
        let mut index = honest.clone();
        lie(&mut index);
        let root = tempfile::tempdir().unwrap();
        let session = DvSession::start(
            tools.clone(),
            job(&path, AudioStep::None, Options::default()),
            root.path(),
            config(),
            index,
            None,
            None,
            0,
        )
        .await
        .unwrap();
        let mut found = None;
        for n in 0..session.total_segments() {
            if let Err(e) = session.segment(n).await {
                found = Some(e);
                break;
            }
        }
        // The last segment's lie shows only once the run's end does.
        if found.is_none() {
            let deadline = Instant::now() + Duration::from_secs(10);
            while Instant::now() < deadline && found.is_none() {
                if let Some(ProcessState::Failed(text)) = session.run_state().await {
                    found = Some(SessionError::DvFailed(text));
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
        let err = found.unwrap_or_else(|| panic!("{name}: nothing noticed"));
        assert!(err.to_string().contains(INDEX_MISMATCH), "{name}: {err}");
        assert_eq!(err.failed_route(), Some(FailedRoute::DvRewrite), "{name}");
        eprintln!("  {name}: {err}");
        session.stop().await.unwrap();
    }
}

/// A cached index that turns out wrong gets thrown away, so the next try reads the file.
#[tokio::test]
async fn a_wrong_cached_index_is_dropped_when_a_run_finds_it_out() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p7.mkv");
    std::fs::write(&path, p7_clip(Layer::Mel, &[]).unwrap()).unwrap();
    let root = tempfile::tempdir().unwrap();
    let cache_dir = root.path().join("keyframes");
    let (mut index, _) = load_index(&path, 0, Some(&cache_dir)).unwrap();
    assert_eq!(
        load_index(&path, 0, Some(&cache_dir)).unwrap().1,
        IndexOrigin::Cached
    );
    let plan = SegmentPlan::new(&index, 2, Boundaries::AnyKeyframe);
    let key = plan.segments[1].key_ms;
    index
        .keyframes
        .iter_mut()
        .find(|k| k.pts_ms == key)
        .unwrap()
        .pts_ms += 20;
    let cache_file = cache_path(&cache_dir, &path, 0);
    let session = DvSession::start(
        tools.clone(),
        job(&path, AudioStep::None, Options::default()),
        root.path(),
        config(),
        index,
        None,
        Some(cache_file.clone()),
        0,
    )
    .await
    .unwrap();
    let mut n = 0;
    while session.segment(n).await.is_ok() {
        n += 1;
    }
    assert!(!cache_file.exists());
    assert_eq!(
        load_index(&path, 0, Some(&cache_dir)).unwrap().1,
        IndexOrigin::Read
    );
    session.stop().await.unwrap();
}

/// A seek: far ahead starts a new run, anything already made is reused with no run at all, and only one
/// run ever goes at once.
#[tokio::test]
async fn a_seek_starts_a_new_run_and_reuses_whats_made() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p7.mkv");
    std::fs::write(&path, p7_clip_repeated(Layer::Mel, 8).unwrap()).unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut settings = config();
    settings.ahead_segments = 4;
    settings.restart_gap = 2;
    let dv = job(&path, AudioStep::None, Options::default());
    let session = start(&tools, root.path(), dv, settings, 0).await;
    let total = session.total_segments();
    assert!(total > 20, "{total}");

    let zero = segment_bytes(&session, 0).await;
    assert_eq!(session.runs_started(), 1);

    // Far ahead: a new run there, quickly, and nothing in between made.
    let far = total - 6;
    let started = Instant::now();
    let far_bytes = segment_bytes(&session, far).await;
    eprintln!("  jump to {far} of {total}: {:?}", started.elapsed());
    assert_eq!(session.runs_started(), 2);
    assert!(
        !session
            .dir()
            .join(format!("seg{:05}.m4s", far - 3))
            .exists(),
        "it made the segments in between"
    );

    // What's made gets reused, with no new run, and the next one just waits for this run.
    assert_eq!(segment_bytes(&session, far).await, far_bytes);
    segment_bytes(&session, far + 1).await;
    assert_eq!(session.runs_started(), 2, "reusing a segment started a run");

    // Back to the start: that file is served as it is. A new run may start, but only for what comes
    // after it, because the player is now there and nothing's made beyond it.
    let path = session.segment(0).await.unwrap();
    let written = std::fs::metadata(&path).unwrap().modified().unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), zero);
    assert!(session.runs_started() <= 3, "{}", session.runs_started());
    let one = segment_bytes(&session, 1).await;
    assert!(!one.is_empty());
    assert_eq!(
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        written,
        "a run wrote over what was there"
    );
    assert_eq!(session.differences(), 0);
    session.stop().await.unwrap();
}

/// Two requests waiting a long way apart mustn't take turns restarting the run. The newer gets it,
/// and the older one gets its turn after.
#[tokio::test]
async fn two_waiting_requests_dont_fight_over_the_run() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p7.mkv");
    std::fs::write(&path, p7_clip_repeated(Layer::Mel, 12).unwrap()).unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut settings = config();
    settings.restart_gap = 1;
    settings.ahead_segments = 3;
    let dv = job(&path, AudioStep::None, Options::default());
    let session = start(&tools, root.path(), dv, settings, 0).await;
    let total = session.total_segments();
    let (a, b) = tokio::join!(session.segment(total / 2), session.segment(total - 3));
    a.unwrap();
    b.unwrap();
    assert!(
        session.runs_started() <= 4,
        "{} runs",
        session.runs_started()
    );
    session.stop().await.unwrap();
}

/// The player has enough, so the run stops, with no FFmpeg left going. It starts again as the player
/// comes close, and an idle session goes away altogether, folder and all.
#[cfg(unix)]
#[tokio::test]
async fn runs_nobody_needs_stop_and_idle_sessions_go() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p7.mkv");
    std::fs::write(&path, p7_clip_repeated(Layer::Mel, 12).unwrap()).unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut settings = config();
    settings.ahead_segments = 4;
    let manager = SessionManager::new(
        tools.clone(),
        root.path().to_owned(),
        SessionConfig::default(),
    )
    .with_dv_config(settings);
    let dv = job(&path, AudioStep::None, Options::default());
    let session = manager.start_dv(dv, Some(23.976), 0).await.unwrap();
    session.segment(0).await.unwrap();
    let total = session.total_segments();
    let deadline = Instant::now() + Duration::from_secs(10);
    while session.run_state().await.is_some() && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(session.run_state().await, None, "the run is still going");
    let count = || {
        std::fs::read_dir(session.dir())
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".m4s")
            })
            .count() as u32
    };
    // Exactly the limit, however fast the machine: the run's cutter waits there for the watcher. A
    // run that could make the rest of this short clip before the watcher looked used to finish it.
    let made = count();
    assert!(made < total, "{made} of {total} made");
    assert_eq!(
        made, 4,
        "{made} of {total} made, with the player at 0 and 4 allowed ahead"
    );
    let film = path.to_string_lossy().into_owned();
    let running = || {
        std::process::Command::new("pgrep")
            .args(["-f", &film])
            .status()
            .unwrap()
            .success()
    };
    assert!(!running(), "an FFmpeg is still reading the film");
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(count(), made, "it made more while stopped");

    // The player comes close to the end of what's made.
    session.segment(made - 1).await.unwrap();
    assert_eq!(session.runs_started(), 2, "it didn't start again");
    assert!(session.run_state().await.is_some());

    // Nobody asks for a while.
    let folder = session.dir().to_owned();
    assert_eq!(manager.reap_idle(Duration::from_secs(3600)).await, 0);
    assert!(folder.exists());
    assert_eq!(manager.reap_idle(Duration::ZERO).await, 1);
    assert!(!folder.exists(), "the folder is still there");
    assert!(manager.get(session.id()).is_none());
    let deadline = Instant::now() + Duration::from_secs(5);
    while running() && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(!running(), "an FFmpeg outlived its session");
    assert!(matches!(
        session.segment(0).await,
        Err(SessionError::Stopped)
    ));
}

/// The disk limit: what's behind the player goes, and asking for it again makes the same bytes.
#[tokio::test]
async fn the_disk_limit_holds_and_a_deleted_segment_comes_back_the_same() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p7.mkv");
    std::fs::write(&path, p7_clip_repeated(Layer::Mel, 8).unwrap()).unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut settings = config();
    settings.ahead_segments = 2;
    let dv = job(&path, AudioStep::None, Options::default());
    let session = start(&tools, root.path(), dv.clone(), settings, 0).await;
    let zero = segment_bytes(&session, 0).await;
    let one_segment = zero.len() as u64;
    session.stop().await.unwrap();
    // Room for about four.
    settings.max_disk_bytes = one_segment * 4;
    let session = start(&tools, root.path(), dv, settings, 0).await;
    let total = session.total_segments();
    assert_eq!(segment_bytes(&session, 0).await, zero);
    let sum = || -> u64 {
        std::fs::read_dir(session.dir())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().ends_with(".m4s"))
            .map(|e| e.metadata().unwrap().len())
            .sum()
    };
    let mut peak = 0;
    for n in 0..total {
        session.segment(n).await.unwrap();
        tokio::time::sleep(Duration::from_millis(120)).await;
        peak = peak.max(sum());
    }
    // A run can overshoot by what it makes between two looks, and this clip's segments are tiny.
    assert!(
        peak <= one_segment * 16,
        "{peak} bytes with a limit of {}",
        one_segment * 4
    );
    assert!(!session.dir().join("seg00000.m4s").exists(), "nothing went");
    assert_eq!(segment_bytes(&session, 0).await, zero);
    session.stop().await.unwrap();
}

fn query(text: &str, name: &str) -> String {
    let at = text
        .find(&format!("{name}="))
        .unwrap_or_else(|| panic!("no {name} in {text}"));
    let rest = &text[at + name.len() + 1..];
    if let Some(quoted) = rest.strip_prefix('"') {
        quoted.split('"').next().unwrap().to_owned()
    } else {
        rest.split([',', '\n']).next().unwrap().to_owned()
    }
}

/// Every field against what something else says about the same stream: ffprobe on what was written.
#[tokio::test]
async fn the_master_playlist_says_whats_true_of_the_stream() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = with_sound(
        &tools,
        dir.path(),
        "p7.mkv",
        p7_clip(Layer::Mel, &[]).unwrap(),
        9,
    )
    .await;
    let root = tempfile::tempdir().unwrap();
    let dv = job(&path, AudioStep::Copy { stream: 1 }, Options::default());
    let session = start(&tools, root.path(), dv, config(), 0).await;
    let master = session.master_playlist().await.unwrap();
    eprintln!("{master}");
    let init = std::fs::read(session.init_segment().await.unwrap()).unwrap();
    let joined = dir.path().join("written.mp4");
    let mut written = init.clone();
    written.extend(segment_bytes(&session, 0).await);
    std::fs::write(&joined, written).unwrap();
    let (media, _) = probe_source(&tools, &joined).await.unwrap();
    let video = media.main_video().unwrap();
    assert_eq!(
        query(&master, "RESOLUTION"),
        format!("{}x{}", video.width, video.height)
    );
    let codecs = query(&master, "CODECS");
    let mut parts = codecs.split(',');
    // Our own reading of the stream's `hvcC`, against the string worked out from ffprobe's answer.
    assert_eq!(
        parts.next().unwrap(),
        core_mediainfo::codec_string::plain_video(video).unwrap()
    );
    assert_eq!(
        parts.next(),
        core_mediainfo::codec_string::audio(&media.audio[0]).as_deref()
    );
    let (dv_profile, dv_level) = {
        let dv = video.hdr.dolby_vision.unwrap();
        (dv.profile, dv.level)
    };
    assert_eq!((dv_profile, dv_level), (8, 6));
    assert_eq!(
        query(&master, "SUPPLEMENTAL-CODECS"),
        format!("dvh1.{dv_profile:02}.{dv_level:02}/db1p")
    );
    // The source's real rate, as ffprobe reads it from the source.
    let (source_media, _) = probe_source(&tools, &path).await.unwrap();
    let rate = source_media.main_video().unwrap().frame_rate.unwrap();
    let want = f64::from(rate.num) / f64::from(rate.den);
    let said: f64 = query(&master, "FRAME-RATE").parse().unwrap();
    assert!((said - want).abs() < 0.002, "{said} against {want}");
    assert_eq!(query(&master, "VIDEO-RANGE"), "PQ");
    let peak: u64 = query(&master, "BANDWIDTH").parse().unwrap();
    let average: u64 = query(&master, "AVERAGE-BANDWIDTH").parse().unwrap();
    assert!(peak >= average && average > 0);
    // BANDWIDTH must be an upper bound on what's sent.
    let mut sent = 0;
    for n in 0..session.total_segments() {
        let len = segment_bytes(&session, n).await.len() as u64;
        sent = sent.max(len * 8 * 1000 / session.plan().length_ms(n as usize).max(1) as u64);
    }
    assert!(peak >= sent, "{peak} listed, and a segment ran at {sent}");
    session.stop().await.unwrap();
}

/// The playlist's label for video-only output has no sound in it, and it won't hard-code one.
#[tokio::test]
async fn negative_control_a_master_playlist_wont_label_a_stream_it_isnt() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p7.mkv");
    std::fs::write(&path, p7_clip(Layer::Mel, &[]).unwrap()).unwrap();
    let root = tempfile::tempdir().unwrap();
    let dv = job(&path, AudioStep::None, Options::default());
    let session = start(&tools, root.path(), dv, config(), 0).await;
    let init = std::fs::read(session.init_segment().await.unwrap()).unwrap();
    session.stop().await.unwrap();
    let good = master_text(&init, Some(23.976), 2, 1).unwrap();
    assert!(!query(&good, "CODECS").contains(','), "{good}");

    let swap = |from: &[u8; 4], to: &[u8; 4]| {
        let mut bad = init.clone();
        let at = bad.windows(4).position(|w| w == from).unwrap();
        bad[at..at + 4].copy_from_slice(to);
        bad
    };
    let no_dv = swap(b"dvvC", b"free");
    assert!(
        master_text(&no_dv, Some(23.976), 2, 1)
            .unwrap_err()
            .contains("dvvC")
    );
    let dvh1 = swap(b"hvc1", b"dvh1");
    assert!(
        master_text(&dvh1, Some(23.976), 2, 1)
            .unwrap_err()
            .contains("dvh1")
    );
    assert!(
        master_text(&init, None, 2, 1)
            .unwrap_err()
            .contains("frame rate")
    );

    // Profile 7 still in the box.
    let mut seven = init.clone();
    let at = seven.windows(4).position(|w| w == b"dvvC").unwrap();
    seven[at + 4 + 2] = (7 << 1) | (seven[at + 4 + 2] & 1);
    assert!(
        master_text(&seven, Some(23.976), 2, 1)
            .unwrap_err()
            .contains("profile 7")
    );
}

/// The boxes from an init segment's start down to a video sample entry's `colr`, walked by their sizes
/// and not by looking for four letters. Where the `colr` type starts.
fn colr_offset(init: &[u8]) -> usize {
    fn inside(data: &[u8], from: usize, to: usize, name: &[u8; 4]) -> (usize, usize) {
        let mut at = from;
        while at + 8 <= to {
            let size = u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize;
            assert!(size >= 8 && at + size <= to, "a box doesn't fit");
            if &data[at + 4..at + 8] == name {
                return (at + 8, at + size);
            }
            at += size;
        }
        panic!(
            "there's no {} box where there should be",
            String::from_utf8_lossy(name)
        );
    }
    let mut span = (0, init.len());
    for name in [b"moov", b"trak", b"mdia", b"minf", b"stbl", b"stsd"] {
        span = inside(init, span.0, span.1, name);
    }
    // stsd: 4 version bytes, 4 count bytes. hvc1: 78 bytes of visual sample entry fields.
    let entry = inside(init, span.0 + 8, span.1, b"hvc1");
    inside(init, entry.0 + 78, entry.1, b"colr").0 - 4
}

/// A clip with real colour tags, through the whole path, so the box is where FFmpeg really writes it.
/// There's no way round this test: a clip that gets no box fails it.
#[tokio::test]
async fn negative_control_the_colour_box_decides_the_range() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let init_of = async |name: &str, transfer: u64| {
        let path = dir.path().join(name);
        let clip = mp_dovi::synth::p7_clip_with_colour(Layer::Mel, 9, transfer, 9).unwrap();
        std::fs::write(&path, clip).unwrap();
        let dv = job(&path, AudioStep::None, Options::default());
        let session = start(&tools, root.path(), dv, config(), 0).await;
        let init = std::fs::read(session.init_segment().await.unwrap()).unwrap();
        session.stop().await.unwrap();
        init
    };
    let init = init_of("pq.mkv", 16).await;
    let at = colr_offset(&init);
    assert_eq!(&init[at..at + 4], b"colr");
    assert_eq!(&init[at + 4..at + 8], b"nclx");
    let field = |bytes: &[u8], offset: usize| {
        u16::from_be_bytes(bytes[at + offset..at + offset + 2].try_into().unwrap())
    };
    assert_eq!(field(&init, 8), 9, "primaries");
    assert_eq!(field(&init, 10), 16, "transfer");
    assert_eq!(field(&init, 12), 9, "matrix");
    assert_eq!(StreamFacts::parse(&init).unwrap().transfer, Some(16));
    let good = master_text(&init, Some(23.976), 2, 1).unwrap();
    assert_eq!(query(&good, "VIDEO-RANGE"), "PQ");

    // The same box with only the transfer field changed.
    let mut bad = init.clone();
    bad[at + 10..at + 12].copy_from_slice(&1u16.to_be_bytes());
    assert_eq!(field(&bad, 8), 9, "that wasn't the transfer field");
    assert_eq!(field(&bad, 12), 9, "that wasn't the transfer field");
    assert_eq!(StreamFacts::parse(&bad).unwrap().transfer, Some(1));
    assert!(
        master_text(&bad, Some(23.976), 2, 1)
            .unwrap_err()
            .contains("transfer 1")
    );

    // And a clip tagged that way from the start, not patched, so nothing here depends on the patch.
    let init = init_of("sdr-tagged.mkv", 1).await;
    assert_eq!(StreamFacts::parse(&init).unwrap().transfer, Some(1));
    assert_eq!(field_of(&init), 1);
    assert!(
        master_text(&init, Some(23.976), 2, 1)
            .unwrap_err()
            .contains("transfer 1")
    );
}

fn field_of(init: &[u8]) -> u16 {
    let at = colr_offset(init);
    u16::from_be_bytes(init[at + 10..at + 12].try_into().unwrap())
}

/// The whole-film comparison, as `dv_session_check --whole` uses it. Honest, it finds nothing. With one
/// bit flipped in one frame far from the start, it finds that frame and no other, while a check of the
/// film's opening stretch alone sees nothing wrong.
#[tokio::test]
async fn negative_control_a_fault_mid_film_is_found_at_its_own_frame() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p7.mkv");
    std::fs::write(&path, p7_clip_repeated(Layer::Mel, 4).unwrap()).unwrap();
    let packets = dv_checks::video_packets(&tools, &path, &[]).await;
    let (index, _) = load_index(&path, 0, None).unwrap();
    let key = index.keyframes[index.keyframes.len() * 3 / 4];
    let expected = packets.iter().position(|p| p.pts_ms == key.pts_ms).unwrap();
    assert!(expected > 400, "{expected} isn't mid-film");

    let compare = async |options: Options| {
        let root = tempfile::tempdir().unwrap();
        let mut settings = config();
        settings.ahead_segments = 2;
        let dv = job(&path, AudioStep::None, options);
        let session = start(&tools, root.path(), dv, settings, 0).await;
        // A jump there first, so that segment comes from a run of its own and the walk takes a second:
        // a film takes many runs, and the fault has to land in whichever one reaches it.
        let there = session.plan().segment_at(key.pts_ms as u64);
        assert!(there > 0);
        session.segment(there).await.unwrap();
        let init = std::fs::read(session.init_segment().await.unwrap()).unwrap();
        let scratch = root.path().join("one.mp4");
        let mut film = dv_checks::FilmComparison::new(dv_checks::SourceFrames::open(&tools, &path));
        let mut opening = None;
        for n in 0..session.total_segments() {
            let bytes = segment_bytes(&session, n).await;
            let written = dv_checks::segment_nals(&tools, &init, &bytes, &scratch).await;
            film.segment(written).await;
            if film.frames >= 200 && opening.is_none() {
                opening = Some(film.differing);
            }
        }
        let runs = session.runs_started();
        session.stop().await.unwrap();
        (film.finish().await, opening.unwrap(), runs)
    };

    let (honest, _, _) = compare(Options::default()).await;
    assert_eq!(honest.frames, packets.len() as u64);
    assert_eq!(honest.differing, 0, "{:#?}", honest.faults);

    let flipped = Options::default().with_mutant(Mutant::FlipPictureBitAt { ms: key.pts_ms });
    let (found, opening, runs) = compare(flipped).await;
    assert!(
        runs > 1,
        "one run only, so this says nothing about a fault across runs"
    );
    assert_eq!(opening, 0, "the opening stretch should see nothing");
    assert_eq!(found.differing, 1, "{:#?}", found.faults);
    let says = format!("base layer: frame {expected} was ");
    assert!(found.faults[0].starts_with(&says), "{:#?}", found.faults);
}

async fn audio_hashes(tools: &FfmpegTools, file: &Path) -> Vec<(f64, String)> {
    let run = capture_for(
        &tools.ffprobe,
        [
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_data_hash",
            "sha256",
            "-show_entries",
            "packet=pts_time,data_hash",
            "-of",
            "csv=p=0",
            &file.to_string_lossy(),
        ],
        Duration::from_secs(60),
    )
    .await
    .unwrap();
    assert!(run.success, "{}", run.stderr);
    run.stdout
        .lines()
        .map(|l| {
            let (time, hash) = l.split_once(',').unwrap();
            (time.parse().unwrap(), hash.trim_end_matches(',').to_owned())
        })
        .collect()
}

/// Sound joined from all a session's segments: every frame of the source's, in order, untouched.
#[tokio::test]
async fn copied_sound_arrives_whole_from_every_segment() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = with_sound(
        &tools,
        dir.path(),
        "p7.mkv",
        p7_clip(Layer::Mel, &[]).unwrap(),
        9,
    )
    .await;
    let root = tempfile::tempdir().unwrap();
    let dv = job(&path, AudioStep::Copy { stream: 1 }, Options::default());
    let session = start(&tools, root.path(), dv, config(), 0).await;
    let mut all = std::fs::read(session.init_segment().await.unwrap()).unwrap();
    for n in 0..session.total_segments() {
        let bytes = segment_bytes(&session, n).await;
        // Each segment on its own has sound, so a jump to any of them isn't silent.
        let one = dir.path().join("one.mp4");
        let mut alone = std::fs::read(session.init_segment().await.unwrap()).unwrap();
        alone.extend_from_slice(&bytes);
        std::fs::write(&one, alone).unwrap();
        assert!(
            !audio_hashes(&tools, &one).await.is_empty(),
            "segment {n} is silent"
        );
        all.extend(bytes);
    }
    let joined = dir.path().join("joined.mp4");
    std::fs::write(&joined, all).unwrap();
    let before = audio_hashes(&tools, &path).await;
    let after = audio_hashes(&tools, &joined).await;
    assert!(before.len() > 100);
    assert_eq!(before.len(), after.len());
    for (i, (a, b)) in before.iter().zip(&after).enumerate() {
        assert_eq!(a.1, b.1, "sound frame {i} changed");
        assert!((a.0 - b.0).abs() <= 0.0011, "sound frame {i}: {a:?} {b:?}");
    }
    session.stop().await.unwrap();
}

/// Converted sound: there, the right codec in the master playlist, and for the whole film. This
/// stands in for TrueHD, which this FFmpeg can read but can't write, so no synthetic clip can have
/// it. The real film's TrueHD goes through `dv_session_check`.
#[tokio::test]
async fn converted_sound_is_there_and_labelled() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = with_sound(
        &tools,
        dir.path(),
        "p7.mkv",
        p7_clip(Layer::Mel, &[]).unwrap(),
        9,
    )
    .await;
    let root = tempfile::tempdir().unwrap();
    let dv = job(
        &path,
        AudioStep::Encode {
            stream: 1,
            codec: AudioCodec::Eac3,
            channels: 2,
        },
        Options::default(),
    );
    let session = start(&tools, root.path(), dv, config(), 0).await;
    let master = session.master_playlist().await.unwrap();
    assert!(query(&master, "CODECS").ends_with(",ec-3"), "{master}");
    let mut all = std::fs::read(session.init_segment().await.unwrap()).unwrap();
    for n in 0..session.total_segments() {
        all.extend(segment_bytes(&session, n).await);
    }
    let joined = dir.path().join("joined.mp4");
    std::fs::write(&joined, all).unwrap();
    let after = audio_hashes(&tools, &joined).await;
    let span = after.last().unwrap().0 - after.first().unwrap().0;
    assert!(span > 8.5, "{span} s of sound");
    session.stop().await.unwrap();
}

/// Sound that's wanted and missing must be noticed. Same check, on a run told to leave it out.
#[tokio::test]
async fn negative_control_no_sound_is_noticed() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = with_sound(
        &tools,
        dir.path(),
        "p7.mkv",
        p7_clip(Layer::Mel, &[]).unwrap(),
        9,
    )
    .await;
    let root = tempfile::tempdir().unwrap();
    let session = start(
        &tools,
        root.path(),
        job(&path, AudioStep::None, Options::default()),
        config(),
        0,
    )
    .await;
    let mut alone = std::fs::read(session.init_segment().await.unwrap()).unwrap();
    alone.extend(segment_bytes(&session, 0).await);
    let one = dir.path().join("one.mp4");
    std::fs::write(&one, alone).unwrap();
    assert!(audio_hashes(&tools, &one).await.is_empty());
    let master = session.master_playlist().await.unwrap();
    assert!(!query(&master, "CODECS").contains("ac-3"));
    session.stop().await.unwrap();
}

/// Kill either FFmpeg in mid-film. A restart picks up at the first missing segment, and it comes out
/// the same as if nothing had happened.
#[cfg(unix)]
#[tokio::test]
async fn killing_either_ffmpeg_costs_a_restart_and_nothing_else() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = with_sound(
        &tools,
        dir.path(),
        "p7.mkv",
        p7_clip_repeated(Layer::Mel, 6).unwrap(),
        54,
    )
    .await;
    let dv = job(&path, AudioStep::Copy { stream: 1 }, Options::default());
    let root = tempfile::tempdir().unwrap();
    let clean = start(&tools, root.path(), dv.clone(), config(), 0).await;
    let total = clean.total_segments();
    let mut want = vec![];
    for n in 0..total {
        want.push(segment_bytes(&clean, n).await);
    }
    clean.stop().await.unwrap();

    for target in ["writer", "reader"] {
        let root = tempfile::tempdir().unwrap();
        let mut slow = config();
        // Held back by the player, so the kill lands mid-film.
        slow.ahead_segments = 4;
        let session = start(&tools, root.path(), dv.clone(), slow, 0).await;
        session.segment(0).await.unwrap();
        // Keep a run going by moving the player along, and kill as soon as there's one to hit.
        let mut killed = false;
        let mut got = vec![];
        for n in 0..total {
            let bytes = segment_bytes(&session, n).await;
            got.push(bytes);
            if !killed && n >= 3 {
                let pid = match target {
                    // Only the reader names the film.
                    "reader" => pid_of(&path),
                    _ => match session.run_state().await {
                        Some(ProcessState::Running { pid: Some(pid), .. }) => Some(pid.to_string()),
                        _ => None,
                    },
                };
                if let Some(pid) = pid {
                    let status = std::process::Command::new("kill")
                        .args(["-9", &pid])
                        .status()
                        .unwrap();
                    killed = status.success();
                }
            }
        }
        assert!(killed, "never found the {target} to kill");
        for (n, (a, b)) in want.iter().zip(&got).enumerate() {
            assert!(
                a == b,
                "{target}: segment {n} differs after the kill: {}",
                first_difference(a, b)
            );
        }
        assert_eq!(session.differences(), 0, "{target}");
        session.stop().await.unwrap();
    }
}

#[cfg(unix)]
fn pid_of(film: &Path) -> Option<String> {
    // This test's film has its own path, so nothing else's FFmpeg is named here.
    let out = std::process::Command::new("pgrep")
        .args(["-n", "-f"])
        .arg(film)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// If FFmpeg keeps dying, the session says so, with a route for the engine to try another way.
#[cfg(unix)]
#[tokio::test]
async fn an_ffmpeg_that_keeps_dying_fails_with_a_route() {
    use std::os::unix::fs::PermissionsExt;
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p7.mkv");
    std::fs::write(&path, p7_clip(Layer::Mel, &[]).unwrap()).unwrap();
    let broken = dir.path().join("broken");
    std::fs::write(&broken, "#!/bin/sh\necho 'driver said no' >&2\nexit 1\n").unwrap();
    std::fs::set_permissions(&broken, std::fs::Permissions::from_mode(0o755)).unwrap();
    let fake = FfmpegTools {
        ffmpeg: broken,
        ffprobe: tools.ffprobe.clone(),
    };
    let root = tempfile::tempdir().unwrap();
    let session = start(
        &fake,
        root.path(),
        job(&path, AudioStep::None, Options::default()),
        config(),
        0,
    )
    .await;
    let err = session.segment(0).await.unwrap_err();
    assert!(err.to_string().contains("driver said no"), "{err}");
    assert_eq!(err.failed_route(), Some(FailedRoute::DvRewrite));
    let err = session.master_playlist().await.unwrap_err();
    assert_eq!(err.failed_route(), Some(FailedRoute::DvRewrite));
    session.stop().await.unwrap();
}

fn report() -> SelfTest {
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
        plain_matroska: Ok(()),
    }
}

fn rewrite_plan(audio: AudioAction, container: Container) -> PlaybackPlan {
    PlaybackPlan {
        status: PlanStatus::Ready,
        engine: Some("e".into()),
        version: Some("main".into()),
        delivery: Delivery::DirectStream { container },
        video: VideoAction::DvRewrite {
            to: DvProfileCap::P8_1,
        },
        audio,
        subtitles: SubAction::Off,
        subtitle_error: None,
        display_request: None,
        expected: ExpectedOutput {
            picture: Picture::DolbyVision,
            atmos: false,
            channels: 2,
        },
        ladder_step: 4,
        reasons: vec![],
        alternatives: vec![],
        decision_rules_version: 1,
    }
}

/// `core_mediainfo`'s parse of a clip, with the Dolby Vision profile ffprobe saw.
async fn media_of(tools: &FfmpegTools, path: &Path) -> MediaInfo {
    probe_source(tools, path).await.unwrap().0
}

/// A plan calling for this route gets it, through the same manager and routes as a transcode, over a
/// real socket. No sign-in here, as with transcode: `crates/api/tests/media.rs` has it behind sign-in.
#[tokio::test]
async fn a_plan_for_this_route_gets_it_over_http() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = with_sound(
        &tools,
        dir.path(),
        "p7.mkv",
        p7_clip(Layer::Mel, &[]).unwrap(),
        9,
    )
    .await;
    let media = media_of(&tools, &path).await;
    let plan = rewrite_plan(AudioAction::Copy { track: 1 }, Container::FragmentedMp4Hls);
    assert_eq!(PlanRoute::of(&plan), PlanRoute::DolbyVision);
    let root = tempfile::tempdir().unwrap();
    let manager = Arc::new(
        SessionManager::new(
            tools.clone(),
            root.path().to_owned(),
            SessionConfig::default(),
        )
        .with_dv_config(config()),
    );
    let session = manager
        .start_from_plan(&plan, &media, &report(), &path, None, root.path(), 0)
        .await
        .unwrap();
    assert!(matches!(session, ActiveSession::DolbyVision(_)));
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let app = mp_transcode::http::router(manager.clone());
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let base = format!("/{}", session.id());
    let (status, master) = http_get(addr, &format!("{base}/master.m3u8")).await;
    assert_eq!(status, 200);
    let master = String::from_utf8(master).unwrap();
    assert!(master.contains("SUPPLEMENTAL-CODECS"), "{master}");
    assert!(master.contains(",ac-3\""), "{master}");
    let (status, media_list) = http_get(addr, &format!("{base}/media.m3u8")).await;
    assert_eq!(status, 200);
    let lengths = listed(&String::from_utf8(media_list).unwrap());
    let (status, init) = http_get(addr, &format!("{base}/init.mp4")).await;
    assert_eq!(status, 200);
    assert!(mp_transcode::dv_remux::check_init(&init).is_ok());
    let last = lengths.len() - 1;
    let (status, segment) = http_get(addr, &format!("{base}/seg/{last:05}.m4s")).await;
    assert_eq!(status, 200);
    assert!(
        !segment_frames(&Init::parse(&init).unwrap(), &segment)
            .unwrap()
            .is_empty()
    );
    let past = lengths.len();
    assert_eq!(
        http_get(addr, &format!("{base}/seg/{past:05}.m4s")).await.0,
        404
    );
    assert_eq!(http_get(addr, "/nothing-here/master.m3u8").await.0, 404);
    server.abort();
    manager.stop_all().await;
}

/// What the engine asks for on a file with only TrueHD, now that streamed Matroska isn't built: the
/// sound converted, in a real rewrite plan (`core/crates/decision/tests/hand_worked.rs` has that case).
/// A plan that says to copy TrueHD anyway is refused, by name, and doesn't lose the sound quietly.
#[tokio::test]
async fn truehd_is_converted_or_refused_and_never_lost_quietly() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = with_sound(
        &tools,
        dir.path(),
        "p7.mkv",
        p7_clip(Layer::Mel, &[]).unwrap(),
        9,
    )
    .await;
    let mut media = media_of(&tools, &path).await;
    media.audio[0].codec = AudioCodec::TrueHd;
    let ok = report();
    let source = Path::new("/m.mkv");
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
        let plan = rewrite_plan(copying, Container::FragmentedMp4Hls);
        let err = DvJob::from_plan(&plan, &media, &ok, source).unwrap_err();
        assert!(
            matches!(err, PlanError::AudioDoesNotFit(AudioCodec::TrueHd)),
            "{err}"
        );
    }
    let plan = rewrite_plan(
        AudioAction::Transcode {
            track: 1,
            codec: AudioCodec::Eac3,
            channels: 6,
        },
        Container::FragmentedMp4Hls,
    );
    assert_eq!(
        DvJob::from_plan(&plan, &media, &ok, source).unwrap().audio,
        AudioStep::Encode {
            stream: 1,
            codec: AudioCodec::Eac3,
            channels: 6
        }
    );
    // A sound track the file doesn't have.
    let plan = rewrite_plan(AudioAction::Copy { track: 9 }, Container::FragmentedMp4Hls);
    assert!(matches!(
        DvJob::from_plan(&plan, &media, &ok, source),
        Err(PlanError::BadMedia(_))
    ));
    // This job only knows fragmented MP4, and streamed Matroska has its own (SRV-264). The error names
    // the route either way.
    let plan = rewrite_plan(AudioAction::Copy { track: 1 }, Container::Matroska);
    let err = DvJob::from_plan(&plan, &media, &ok, source).unwrap_err();
    assert_eq!(
        err.failed_route(),
        Some(FailedRoute::Repackage {
            container: Container::Matroska
        })
    );
    // Through the manager, the same.
    let root = tempfile::tempdir().unwrap();
    let manager = SessionManager::new(tools, root.path().to_owned(), SessionConfig::default());
    let plan = rewrite_plan(AudioAction::Copy { track: 1 }, Container::FragmentedMp4Hls);
    let refused = manager
        .start_from_plan(&plan, &media, &ok, &path, None, root.path(), 0)
        .await;
    assert!(matches!(
        refused,
        Err(SessionError::Plan(PlanError::AudioDoesNotFit(_)))
    ));
}

/// The claim in the playlist follows the setting, and the setting's default follows the plan.
#[tokio::test]
async fn the_independent_claim_is_only_made_when_its_true_by_default() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p7.mkv");
    std::fs::write(&path, p7_clip_repeated(Layer::Mel, 3).unwrap()).unwrap();
    let root = tempfile::tempdir().unwrap();
    for (cut, claim, want) in [
        (Boundaries::AnyKeyframe, IndependentClaim::WhenTrue, false),
        (Boundaries::AnyKeyframe, IndependentClaim::Always, true),
        (Boundaries::Clean, IndependentClaim::WhenTrue, true),
        (Boundaries::Clean, IndependentClaim::Never, false),
    ] {
        let mut settings = config();
        settings.boundaries = cut;
        settings.independent = claim;
        let dv = job(&path, AudioStep::None, Options::default());
        let session = start(&tools, root.path(), dv, settings, 0).await;
        let text = session.media_playlist();
        assert_eq!(
            text.contains("#EXT-X-INDEPENDENT-SEGMENTS"),
            want,
            "{cut:?} {claim:?}"
        );
        if cut == Boundaries::Clean {
            let opens: Vec<i64> = session.plan().segments.iter().map(|s| s.key_ms).collect();
            let index = session.index();
            for key in opens.iter().skip(1) {
                let k = index.keyframes.iter().find(|k| k.pts_ms == *key).unwrap();
                assert_eq!(k.rasl, 0);
            }
        }
        session.stop().await.unwrap();
    }
}
