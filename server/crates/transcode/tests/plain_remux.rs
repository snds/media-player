//! SRV-074 and SRV-079: a plain remux to HLS, the picture untouched, the sound copied or converted. The
//! playlist is listed before any video is made, segments come on demand, a seek is a new run, and the
//! bytes don't depend on the run.
//!
//! "Untouched" is checked, not assumed: every picture packet that comes out is compared with the source's,
//! by its bytes' MD5 and its show time, exactly, in decode order.
//!
//! The clips are synthetic. HEVC is `mp_dovi::synth`'s base clip, which has B-frames and open-GOP
//! keyframes with RASL frames after them. H.264 with B-frames is `fixtures/h264-bframes.mp4`, because no
//! encoder in the Linux CI build makes B-frames: see `fixtures/make-h264-bframes.sh`. Sound is added by
//! FFmpeg from a sine wave. No real player is used here.
//!
//! These need an LGPL FFmpeg, as `dv_session.rs` does. With none, each prints SKIPPED and passes, and
//! `MP_REQUIRE_TRANSCODE=1` turns the skip into a failure.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use core_mediainfo::{AudioCodec, VideoCodec};
use mp_dovi::index::IndexSource;
use mp_dovi::synth::{Colour, plain_hevc_clip, plain_hevc_clip_from_frame};
use mp_transcode::FfmpegTools;
use mp_transcode::dv_index::{Boundaries, SegmentPlan, load_remux_index};
use mp_transcode::dv_session::{DvSessionConfig, RemuxSession};
use mp_transcode::ffmpeg::capture_for;
use mp_transcode::fmp4::{Init, StreamFacts, segment_frames};
use mp_transcode::pipeline::AudioStep;
use mp_transcode::plain_remux::{PlainJob, Range, check_plain_init};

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

fn config() -> DvSessionConfig {
    DvSessionConfig {
        segment_secs: 2,
        ahead_segments: 100_000,
        ..DvSessionConfig::default()
    }
}

async fn ffmpeg(tools: &FfmpegTools, args: &[&str]) {
    let mut all = vec!["-hide_banner", "-nostdin", "-v", "error", "-y"];
    all.extend_from_slice(args);
    let run = capture_for(&tools.ffmpeg, all, Duration::from_secs(60))
        .await
        .unwrap();
    assert!(run.success, "{}", run.stderr);
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

/// The base HEVC clip, with no Dolby Vision, written out.
fn hevc_mkv(dir: &Path, colour: Option<Colour>) -> PathBuf {
    let path = dir.join("hevc.mkv");
    std::fs::write(&path, plain_hevc_clip(colour).unwrap()).unwrap();
    path
}

/// The checked-in H.264 clip, in MP4 as it is, or copied into Matroska.
async fn h264(tools: &FfmpegTools, dir: &Path, matroska: bool) -> PathBuf {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join(H264_BFRAMES);
    if !matroska {
        return fixture;
    }
    let out = dir.join("h264.mkv");
    ffmpeg(tools, &["-i", s(&fixture), "-c", "copy", s(&out)]).await;
    out
}

/// `video` with nine seconds of a sine wave beside it, in this codec, in a container that suits `out`.
async fn with_sound(tools: &FfmpegTools, video: &Path, out: &Path, codec: &str, rate: u32) {
    let filter = format!(
        "sine=frequency=440:sample_rate={rate}:duration=9,aformat=channel_layouts=stereo[a]"
    );
    ffmpeg(
        tools,
        &[
            "-i",
            s(video),
            "-filter_complex",
            &filter,
            "-map",
            "0:v",
            "-map",
            "[a]",
            "-c:v",
            "copy",
            "-c:a",
            codec,
            "-b:a",
            "128k",
            "-shortest",
            s(out),
        ],
    )
    .await;
}

fn job(source: &Path, codec: VideoCodec, audio: AudioStep) -> PlainJob {
    PlainJob {
        source: source.to_owned(),
        video_stream: 0,
        codec,
        audio,
        range: Range::Sdr,
    }
}

async fn start(
    tools: &FfmpegTools,
    root: &Path,
    job: PlainJob,
    start_ms: u64,
) -> Arc<RemuxSession> {
    let (index, _) = load_remux_index(tools, &job.source, job.video_stream, None)
        .await
        .unwrap();
    RemuxSession::start_plain(
        tools.clone(),
        job,
        root,
        config(),
        index,
        Some(24000.0 / 1001.0),
        None,
        start_ms,
    )
    .await
    .unwrap()
}

/// The init segment and every segment, in order.
async fn whole_output(session: &RemuxSession) -> (Vec<u8>, Vec<Vec<u8>>) {
    let init = std::fs::read(session.init_segment().await.unwrap()).unwrap();
    let mut segments = vec![];
    for n in 0..session.total_segments() {
        segments.push(std::fs::read(session.segment(n).await.unwrap()).unwrap());
    }
    (init, segments)
}

/// One packet: its show time in seconds as a fraction, its size, and its bytes' MD5.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Packet {
    pts: (i64, i64),
    size: u64,
    md5: String,
}

/// Every packet of one stream, as FFmpeg's `framemd5` lists them: in decode order, with the MD5 of the
/// bytes as stored. With `-c copy` nothing is decoded.
async fn packets(tools: &FfmpegTools, file: &Path, stream: &str) -> Vec<Packet> {
    let run = capture_for(
        &tools.ffmpeg,
        [
            "-hide_banner",
            "-nostdin",
            "-v",
            "error",
            "-copyts",
            "-i",
            s(file),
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
    let mut den = 1;
    let mut out = vec![];
    for line in run.stdout.lines() {
        if let Some(tb) = line.strip_prefix("#tb 0: ") {
            let (n, d) = tb.split_once('/').unwrap();
            assert_eq!(n.trim(), "1");
            den = d.trim().parse().unwrap();
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split(',').map(str::trim).collect();
        out.push(Packet {
            pts: (f[2].parse().unwrap(), den),
            size: f[4].parse().unwrap(),
            md5: f[5].to_owned(),
        });
    }
    out
}

/// The session's output as one file, as a player that fetched it all would have it.
fn joined(dir: &Path, name: &str, init: &[u8], segments: &[Vec<u8>]) -> PathBuf {
    let path = dir.join(name);
    let mut all = init.to_vec();
    for segment in segments {
        all.extend_from_slice(segment);
    }
    std::fs::write(&path, all).unwrap();
    path
}

fn same_time(a: (i64, i64), b: (i64, i64)) -> bool {
    i128::from(a.0) * i128::from(b.1) == i128::from(b.0) * i128::from(a.1)
}

/// The proof the picture wasn't touched: the same packets, byte for byte, in the same order, each at the
/// same show time to the tick. Show times come from the segments' own boxes, read as the standard says,
/// not from FFmpeg's reading of them, which shifts them. Returns how many packets were compared.
async fn assert_picture_untouched(
    tools: &FfmpegTools,
    source: &Path,
    init: &[u8],
    segments: &[Vec<u8>],
    scratch: &Path,
) -> usize {
    assert_picture_copied(tools, source, init, segments, scratch, false).await
}

/// As [`assert_picture_untouched`]. With `opening_guessed`, the leading frames of the file's opening
/// keyframe may show at other times, as long as they still show before it: FFmpeg guesses those, having
/// no decode times for them, and they can't be decoded anyway. Their bytes are still checked.
async fn assert_picture_copied(
    tools: &FfmpegTools,
    source: &Path,
    init: &[u8],
    segments: &[Vec<u8>],
    scratch: &Path,
    opening_guessed: bool,
) -> usize {
    let wanted = packets(tools, source, "0:v:0").await;
    let whole = joined(scratch, "whole.mp4", init, segments);
    let got = packets(tools, &whole, "0:v:0").await;
    let info = Init::parse(init).unwrap();
    let times: Vec<i64> = segments
        .iter()
        .flat_map(|seg| segment_frames(&info, seg).unwrap())
        .map(|f| f.pts)
        .collect();
    assert_eq!(got.len(), wanted.len(), "a different number of pictures");
    assert_eq!(times.len(), wanted.len());
    let opening = wanted[0].pts;
    let before = |a: (i64, i64), b: (i64, i64)| {
        i128::from(a.0) * i128::from(b.1) < i128::from(b.0) * i128::from(a.1)
    };
    let leading = wanted[1..]
        .iter()
        .take_while(|p| before(p.pts, opening))
        .count();
    for (n, ((w, g), t)) in wanted.iter().zip(&got).zip(&times).enumerate() {
        assert_eq!(
            (w.size, &w.md5),
            (g.size, &g.md5),
            "picture {n}'s bytes differ"
        );
        let out = (*t, info.timescale as i64);
        if opening_guessed && (1..=leading).contains(&n) {
            assert!(
                before(out, opening),
                "leading picture {n} shows at {out:?}, after the keyframe"
            );
            continue;
        }
        assert!(
            same_time(w.pts, out),
            "picture {n} shows at {:?} in the source and {out:?} out of the remux",
            w.pts
        );
    }
    // A clip with no B-frames would prove much less. Decode order isn't show order here.
    assert!(
        wanted
            .windows(2)
            .any(|p| !same_time(p[0].pts, p[1].pts) && {
                let (a, b) = (p[0].pts, p[1].pts);
                i128::from(a.0) * i128::from(b.1) > i128::from(b.0) * i128::from(a.1)
            }),
        "the clip has no frames out of order"
    );
    wanted.len()
}

/// The playlist lists segments whose lengths add up to the film, and the session makes them.
fn listed(playlist: &str) -> Vec<f64> {
    playlist
        .lines()
        .filter_map(|l| l.strip_prefix("#EXTINF:"))
        .map(|l| l.trim_end_matches(',').parse().unwrap())
        .collect()
}

#[tokio::test]
async fn the_self_test_passes_with_this_ffmpeg() {
    let Some(tools) = tools() else { return };
    let build = tools.identify().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let started = std::time::Instant::now();
    mp_transcode::plain_remux::self_test(&tools, &build, dir.path())
        .await
        .unwrap();
    eprintln!(
        "  the plain remux self-test took {} ms",
        started.elapsed().as_millis()
    );
}

/// HEVC with B-frames, from Matroska, from MP4, and H.264 with B-frames, from MP4 and from Matroska. Every
/// picture comes out as it went in.
#[tokio::test]
async fn h264_and_hevc_with_b_frames_come_out_untouched_from_matroska_and_mp4() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let hevc_mkv = hevc_mkv(dir.path(), None);
    let hevc_mp4 = dir.path().join("hevc.mp4");
    ffmpeg(
        &tools,
        &[
            "-i",
            s(&hevc_mkv),
            "-c",
            "copy",
            "-tag:v",
            "hvc1",
            s(&hevc_mp4),
        ],
    )
    .await;
    let cases = [
        (
            "HEVC in Matroska",
            hevc_mkv.clone(),
            VideoCodec::Hevc,
            IndexSource::Scan,
        ),
        (
            "HEVC in MP4",
            hevc_mp4,
            VideoCodec::Hevc,
            IndexSource::Packets,
        ),
        (
            "H.264 in MP4",
            h264(&tools, dir.path(), false).await,
            VideoCodec::H264,
            IndexSource::Packets,
        ),
        (
            "H.264 in Matroska",
            h264(&tools, dir.path(), true).await,
            VideoCodec::H264,
            IndexSource::Packets,
        ),
    ];
    for (what, source, codec, index_source) in cases {
        let (index, _) = load_remux_index(&tools, &source, 0, None).await.unwrap();
        assert_eq!(index.keyframes.source, index_source, "{what}");
        let root = tempfile::tempdir().unwrap();
        let session = start(&tools, root.path(), job(&source, codec, AudioStep::None), 0).await;
        let playlist = session.media_playlist();
        let lengths = listed(&playlist);
        assert!(lengths.len() >= 2, "{what}: {playlist}");
        let (init, segments) = whole_output(&session).await;
        let facts = check_plain_init(&init, codec).unwrap();
        assert!(facts.audio_codec.is_none());
        let scratch = tempfile::tempdir().unwrap();
        let n = assert_picture_untouched(&tools, &source, &init, &segments, scratch.path()).await;
        // Listed lengths are keyframe to keyframe, and the last runs to the end: they add up to the film.
        let total: f64 = lengths.iter().sum();
        let plan = session.plan();
        let film = (plan.end_ms - plan.segments[0].key_ms) as f64 / 1000.0;
        assert!(
            (total - film).abs() < 0.01,
            "{what}: {total} against {film}"
        );
        let master = session.master_playlist().await.unwrap();
        let entry = if codec == VideoCodec::Hevc {
            "hvc1."
        } else {
            "avc1."
        };
        assert!(
            master.contains(&format!("CODECS=\"{entry}")),
            "{what}: {master}"
        );
        assert!(master.contains("VIDEO-RANGE=SDR"), "{what}: {master}");
        assert!(!master.contains("SUPPLEMENTAL-CODECS"), "{what}: {master}");
        assert_eq!(session.differences(), 0);
        eprintln!(
            "  {what}: {n} pictures, {} segments, all untouched",
            segments.len()
        );
        session.stop().await.unwrap();
    }
}

/// A seek is a new run that starts a little early. Every segment it makes is the same bytes as the run from
/// the start made, with the sound copied: AC-3 and E-AC-3 at 48 kHz, whose frames are whole milliseconds.
#[tokio::test]
async fn a_seek_makes_the_same_bytes_with_copied_ac3_and_eac3() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let hevc = hevc_mkv(dir.path(), None);
    let h264_mp4 = h264(&tools, dir.path(), false).await;
    let h264_mkv = h264(&tools, dir.path(), true).await;
    // FFmpeg's own MP4 from Matroska: its first keyframe decodes sooner before it shows than the rest do,
    // which is what [`mp_transcode::dv_index::DecodeOffsets`] is for.
    let hevc_mp4 = dir.path().join("hevc.mp4");
    ffmpeg(
        &tools,
        &["-i", s(&hevc), "-c", "copy", "-tag:v", "hvc1", s(&hevc_mp4)],
    )
    .await;
    for (what, video, codec, sound, ext) in [
        (
            "HEVC MP4 with AC-3",
            &hevc_mp4,
            VideoCodec::Hevc,
            "ac3",
            "mp4",
        ),
        (
            "HEVC Matroska with AC-3",
            &hevc,
            VideoCodec::Hevc,
            "ac3",
            "mkv",
        ),
        (
            "HEVC Matroska with E-AC-3",
            &hevc,
            VideoCodec::Hevc,
            "eac3",
            "mkv",
        ),
        (
            "H.264 MP4 with AC-3",
            &h264_mp4,
            VideoCodec::H264,
            "ac3",
            "mp4",
        ),
        (
            "H.264 Matroska with E-AC-3",
            &h264_mkv,
            VideoCodec::H264,
            "eac3",
            "mkv",
        ),
    ] {
        let source = dir
            .path()
            .join(format!("{sound}-{}.{ext}", codec_name(codec)));
        with_sound(&tools, video, &source, sound, 48_000).await;
        if what.starts_with("HEVC MP4") {
            // Or this case shows nothing a plain case doesn't.
            let (index, _) = load_remux_index(&tools, &source, 0, None).await.unwrap();
            let offsets = index.decode_offsets.expect("an MP4 has decode times");
            let first = offsets.by_key[0].1;
            assert!(offsets.by_key.iter().any(|k| k.1 != first), "{offsets:?}");
        }
        let root = tempfile::tempdir().unwrap();
        let audio = AudioStep::Copy { stream: 1 };
        let whole = start(&tools, root.path(), job(&source, codec, audio), 0).await;
        let (init, segments) = whole_output(&whole).await;
        let total = segments.len() as u32;
        assert!(total >= 3, "{what}");
        let facts = StreamFacts::parse(&init).unwrap();
        assert_eq!(
            facts.audio_codec.as_deref(),
            Some(
                sound
                    .replace("eac3", "ec-3")
                    .replace("ac3", "ac-3")
                    .as_str()
            )
        );
        for middle in [1, total / 2, total - 1] {
            let at = whole.plan().segments[middle as usize].key_ms as u64;
            let seek = start(&tools, root.path(), job(&source, codec, audio), at).await;
            assert_eq!(seek.runs_started(), 1);
            for n in middle..total {
                let again = std::fs::read(seek.segment(n).await.unwrap()).unwrap();
                assert!(
                    again == segments[n as usize],
                    "{what}: segment {n} from a run that started at {middle} differs"
                );
            }
            let seek_init = std::fs::read(seek.init_segment().await.unwrap()).unwrap();
            assert_eq!(seek_init, init, "{what}: the init segment differs");
            seek.stop().await.unwrap();
        }
        let scratch = tempfile::tempdir().unwrap();
        assert_picture_untouched(&tools, &source, &init, &segments, scratch.path()).await;
        // The copied sound too: every packet's bytes, in order.
        let joined_path = joined(scratch.path(), "with-sound.mp4", &init, &segments);
        let (want, got) = (
            packets(&tools, &source, "0:a:0").await,
            packets(&tools, &joined_path, "0:a:0").await,
        );
        let md5 = |p: &[Packet]| p.iter().map(|x| x.md5.clone()).collect::<Vec<_>>();
        assert_eq!(md5(&got), md5(&want), "{what}: the copied sound differs");
        eprintln!("  {what}: {total} segments, the same from any start");
        whole.stop().await.unwrap();
    }
}

fn codec_name(codec: VideoCodec) -> &'static str {
    match codec {
        VideoCodec::H264 => "h264",
        _ => "hevc",
    }
}

/// AAC's frames aren't whole milliseconds, and Matroska stores each frame's time to the millisecond, so two
/// runs can put a sound frame a millisecond apart (see `dv_session.rs`). The picture still comes out the
/// same bytes, and the sound the same bytes within a millisecond.
#[tokio::test]
async fn a_seek_with_copied_aac_differs_by_a_millisecond_at_most() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let hevc = hevc_mkv(dir.path(), None);
    let source = dir.path().join("aac.mkv");
    with_sound(&tools, &hevc, &source, "aac", 48_000).await;
    let root = tempfile::tempdir().unwrap();
    let audio = AudioStep::Copy { stream: 1 };
    let whole = start(
        &tools,
        root.path(),
        job(&source, VideoCodec::Hevc, audio),
        0,
    )
    .await;
    let (init, segments) = whole_output(&whole).await;
    let total = segments.len() as u32;
    let middle = total / 2;
    let at = whole.plan().segments[middle as usize].key_ms as u64;
    let seek = start(
        &tools,
        root.path(),
        job(&source, VideoCodec::Hevc, audio),
        at,
    )
    .await;
    let mut from_seek = segments[..middle as usize].to_vec();
    let mut identical = 0;
    for n in middle..total {
        let again = std::fs::read(seek.segment(n).await.unwrap()).unwrap();
        identical += usize::from(again == segments[n as usize]);
        from_seek.push(again);
    }
    let scratch = tempfile::tempdir().unwrap();
    // The picture is the same either way.
    assert_picture_untouched(&tools, &source, &init, &from_seek, scratch.path()).await;
    let a = packets(
        &tools,
        &joined(scratch.path(), "a.mp4", &init, &segments),
        "0:a:0",
    )
    .await;
    let b = packets(
        &tools,
        &joined(scratch.path(), "b.mp4", &init, &from_seek),
        "0:a:0",
    )
    .await;
    assert_eq!(a.len(), b.len());
    let mut worst = 0.0f64;
    for (x, y) in a.iter().zip(&b) {
        assert_eq!(x.md5, y.md5, "a sound frame's bytes differ");
        let secs = |p: (i64, i64)| p.0 as f64 / p.1 as f64;
        worst = worst.max((secs(x.pts) - secs(y.pts)).abs());
    }
    assert!(worst <= 0.001 + 1e-9, "sound moved by {worst} s");
    eprintln!(
        "  AAC: {identical} of {} segments identical, sound at most {:.3} ms apart",
        total - middle,
        worst * 1000.0
    );
    seek.stop().await.unwrap();
    whole.stop().await.unwrap();
}

/// SRV-079: the sound converted, the picture copied. To AAC and to E-AC-3, from AC-3, and the picture is
/// every one of its own packets.
#[tokio::test]
async fn sound_is_converted_and_the_picture_is_copied() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let hevc = hevc_mkv(dir.path(), None);
    let source = dir.path().join("ac3.mkv");
    with_sound(&tools, &hevc, &source, "ac3", 48_000).await;
    for (codec, label, ffmpeg_name) in [
        (AudioCodec::Aac, "mp4a.40.2", "aac"),
        (AudioCodec::Eac3, "ec-3", "eac3"),
    ] {
        let root = tempfile::tempdir().unwrap();
        let audio = AudioStep::Encode {
            stream: 1,
            codec,
            channels: 2,
        };
        let session = start(
            &tools,
            root.path(),
            job(&source, VideoCodec::Hevc, audio),
            0,
        )
        .await;
        let (init, segments) = whole_output(&session).await;
        let facts = StreamFacts::parse(&init).unwrap();
        assert_eq!(facts.audio_codec.as_deref(), Some(label));
        let master = session.master_playlist().await.unwrap();
        assert!(master.contains(&format!(",{label}\"")), "{master}");
        let scratch = tempfile::tempdir().unwrap();
        let n = assert_picture_untouched(&tools, &source, &init, &segments, scratch.path()).await;
        // And the sound really is the new codec, about as long as the film.
        let whole = joined(scratch.path(), "converted.mp4", &init, &segments);
        let probe = capture_for(
            &tools.ffprobe,
            [
                "-v",
                "error",
                "-select_streams",
                "a:0",
                "-show_entries",
                "stream=codec_name,channels",
                "-of",
                "csv=p=0",
                s(&whole),
            ],
            Duration::from_secs(20),
        )
        .await
        .unwrap();
        assert!(
            probe.stdout.trim().starts_with(&format!("{ffmpeg_name},2")),
            "{}",
            probe.stdout
        );
        let sound = packets(&tools, &whole, "0:a:0").await;
        let last = sound.last().unwrap().pts;
        assert!(
            last.0 as f64 / last.1 as f64 > 8.0,
            "the sound stops at {last:?}"
        );
        eprintln!(
            "  {label}: {n} pictures copied, {} sound packets converted",
            sound.len()
        );
        session.stop().await.unwrap();
    }
}

/// HDR10's tags and static metadata, and HLG's tags, come through to the init segment, and the playlist
/// says so. The probe's range is SDR in the job here, so only what was written can make it say PQ.
#[tokio::test]
async fn hdr10_and_hlg_tags_come_through() {
    let Some(tools) = tools() else { return };
    for (colour, transfer, range) in [(Colour::hdr10(), 16, "PQ"), (Colour::hlg(), 18, "HLG")] {
        let dir = tempfile::tempdir().unwrap();
        let source = hevc_mkv(dir.path(), Some(colour));
        let root = tempfile::tempdir().unwrap();
        let session = start(
            &tools,
            root.path(),
            job(&source, VideoCodec::Hevc, AudioStep::None),
            0,
        )
        .await;
        let (init, segments) = whole_output(&session).await;
        let facts = StreamFacts::parse(&init).unwrap();
        assert_eq!(
            (facts.primaries, facts.transfer, facts.matrix),
            (Some(9), Some(transfer), Some(9))
        );
        let hdr10 = colour.mastering.is_some();
        assert_eq!(facts.mastering_display, hdr10, "{range}");
        assert_eq!(facts.content_light, hdr10, "{range}");
        let master = session.master_playlist().await.unwrap();
        assert!(master.contains(&format!("VIDEO-RANGE={range}")), "{master}");
        if hdr10 {
            // FFmpeg reads back the same mastering display and light levels from what was written.
            let whole = joined(dir.path(), "hdr.mp4", &init, &segments);
            let probe = capture_for(
                &tools.ffprobe,
                [
                    "-v",
                    "error",
                    "-select_streams",
                    "v:0",
                    "-show_entries",
                    "stream_side_data=max_luminance,min_luminance,max_content,max_average,red_x",
                    "-of",
                    "default=nw=1",
                    s(&whole),
                ],
                Duration::from_secs(20),
            )
            .await
            .unwrap();
            let said: BTreeMap<&str, &str> = probe
                .stdout
                .lines()
                .filter_map(|l| l.split_once('='))
                .collect();
            assert_eq!(
                said.get("max_luminance"),
                Some(&"10000000/10000"),
                "{}",
                probe.stdout
            );
            assert_eq!(
                said.get("min_luminance"),
                Some(&"50/10000"),
                "{}",
                probe.stdout
            );
            assert_eq!(said.get("max_content"), Some(&"1000"), "{}", probe.stdout);
            assert_eq!(said.get("max_average"), Some(&"400"), "{}", probe.stdout);
            assert_eq!(said.get("red_x"), Some(&"34000/50000"), "{}", probe.stdout);
        }
        session.stop().await.unwrap();
    }
}

/// A file that opens on a keyframe with RASL frames after it, as one cut from a longer film can. FFmpeg
/// copies those frames too, so the first segment starts with them, and the plan for a copy says so.
#[tokio::test]
async fn a_file_that_opens_on_rasl_frames_keeps_them() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let base = mp_dovi::read_video_packets(mp_dovi::synth::BASE_CLIP).unwrap();
    // The second keyframe, which has leading frames after it.
    let second = base.packets.iter().skip(1).position(|p| p.1).unwrap() + 1;
    let source = dir.path().join("opens-on-rasl.mkv");
    std::fs::write(&source, plain_hevc_clip_from_frame(second).unwrap()).unwrap();
    let (index, _) = load_remux_index(&tools, &source, 0, None).await.unwrap();
    assert!(
        index.keyframes.keyframes[0].rasl > 0,
        "the clip doesn't open on RASL frames"
    );
    let plan = SegmentPlan::for_copy(&index.keyframes, 2, Boundaries::AnyKeyframe);
    assert!(plan.segments[0].earliest_ms < plan.segments[0].key_ms);
    let root = tempfile::tempdir().unwrap();
    let session = start(
        &tools,
        root.path(),
        job(&source, VideoCodec::Hevc, AudioStep::None),
        0,
    )
    .await;
    let (init, segments) = whole_output(&session).await;
    let scratch = tempfile::tempdir().unwrap();
    assert_picture_copied(&tools, &source, &init, &segments, scratch.path(), true).await;
    session.stop().await.unwrap();
}

/// A segment that's gone, as one trimmed for disk space is, is made again, byte for byte.
#[tokio::test]
async fn a_deleted_segment_is_made_again_byte_for_byte() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let source = hevc_mkv(dir.path(), None);
    let root = tempfile::tempdir().unwrap();
    let session = start(
        &tools,
        root.path(),
        job(&source, VideoCodec::Hevc, AudioStep::None),
        0,
    )
    .await;
    let (_, segments) = whole_output(&session).await;
    std::fs::remove_file(session.dir().join("seg00001.m4s")).unwrap();
    let again = std::fs::read(session.segment(1).await.unwrap()).unwrap();
    assert_eq!(again, segments[1]);
    assert!(session.runs_started() >= 2);
    assert_eq!(session.differences(), 0);
    session.stop().await.unwrap();
    assert!(!session.dir().exists());
}

/// A run whose FFmpeg dies partway isn't a film that ended. The cutter knows the end by FFmpeg's closing
/// `mfra` box, not by its output stopping, so the run is started again from the first missing segment,
/// and the film still comes out whole and untouched. The FFmpeg here is a script that cuts the first run's
/// output short and fails, then runs the real one.
#[cfg(unix)]
#[tokio::test]
async fn a_run_that_dies_partway_is_started_again_and_the_film_comes_out_whole() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let source = hevc_mkv(dir.path(), None);
    let mark = dir.path().join("died-once");
    let script = dir.path().join("ffmpeg");
    mp_transcode::testing::write_executable(&script, &format!(
            "#!/bin/sh\nif [ ! -e '{mark}' ]; then touch '{mark}'; '{real}' \"$@\" | head -c 40000; exit 1; fi\nexec '{real}' \"$@\"\n",
            mark = mark.display(),
            real = tools.ffmpeg.display(),
        )).unwrap();
    let dying = FfmpegTools {
        ffmpeg: script,
        ffprobe: tools.ffprobe.clone(),
    };
    let root = tempfile::tempdir().unwrap();
    let session = start(
        &dying,
        root.path(),
        job(&source, VideoCodec::Hevc, AudioStep::None),
        0,
    )
    .await;
    let (init, segments) = whole_output(&session).await;
    assert!(mark.exists(), "the first run didn't die");
    let scratch = tempfile::tempdir().unwrap();
    assert_picture_untouched(&tools, &source, &init, &segments, scratch.path()).await;
    assert_eq!(session.differences(), 0);
    session.stop().await.unwrap();
}

/// Bytes in every session folder under `root`, files only, as the disk has them. The keyframe cache
/// isn't a session's, and doesn't count.
fn bytes_on_disk(root: &Path) -> u64 {
    let Ok(sessions) = std::fs::read_dir(root) else {
        return 0;
    };
    sessions
        .filter_map(Result::ok)
        .filter(|e| e.file_name() != "keyframes" && e.path().is_dir())
        .filter_map(|e| std::fs::read_dir(e.path()).ok())
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

/// Bytes in every session folder under `root`, as one moment had them, if a look can tell.
///
/// Reading several folders file by file takes a while, and the cache deletes and writes meanwhile. So
/// one pass can add up a file deleted after it was read and a file written after the deletion, which
/// were never on disk together, and come out over the limit when the disk never was. So after the pass,
/// each file it counted is looked for again. If every one is still there (a `.part` file may have been
/// renamed to its segment by then, the same bytes), they were all on disk together at that moment, and
/// the total is a true reading. If one is gone, the pass straddled a change, and it says `None`. Returns
/// the pass's total either way, for the log.
fn bytes_at_one_moment(root: &Path) -> (u64, Option<u64>) {
    let mut counted = vec![];
    if let Ok(sessions) = std::fs::read_dir(root) {
        for session in sessions.filter_map(Result::ok) {
            if session.file_name() == "keyframes" {
                continue;
            }
            let Ok(files) = std::fs::read_dir(session.path()) else {
                continue;
            };
            for file in files.filter_map(Result::ok) {
                if let Ok(meta) = file.metadata()
                    && meta.is_file()
                {
                    counted.push((file.path(), meta.len()));
                }
            }
        }
    }
    let total = counted.iter().map(|(_, bytes)| bytes).sum();
    let all_still_there = counted.iter().all(|(path, _)| {
        path.exists()
            || path
                .to_str()
                .and_then(|p| p.strip_suffix(".part"))
                .is_some_and(|done| Path::new(done).exists())
    });
    (total, all_still_there.then_some(total))
}

/// SRV-078: three sessions playing at once keep to one limit between them, measured on disk about every
/// half millisecond by this test, not by the cache, counting only readings of one moment
/// ([`bytes_at_one_moment`]). What the cache deleted is made again when asked for,
/// byte for byte, and every segment each player gets is the one a session alone made.
#[tokio::test]
async fn several_sessions_keep_to_one_limit_and_what_went_comes_back_the_same() {
    use mp_transcode::cache::CacheLimits;
    use mp_transcode::session::{SessionConfig, SessionManager};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("long.mkv");
    std::fs::write(
        &source,
        mp_dovi::synth::plain_hevc_clip_with_sound(None, false, 6, &[]).unwrap(),
    )
    .unwrap();
    let plain = || job(&source, VideoCodec::Hevc, AudioStep::None);
    let mut settings = config();
    settings.ahead_segments = 2;
    // One session alone, with no limit to speak of, says what every segment is.
    let alone = SessionManager::new(
        tools.clone(),
        dir.path().join("alone"),
        SessionConfig::default(),
    )
    .with_remux_config(settings);
    let s = alone.start_plain(plain(), None, 0).await.unwrap();
    let total = s.total_segments();
    let mut expected = vec![];
    for n in 0..total {
        expected.push(std::fs::read(s.segment(n).await.unwrap()).unwrap());
    }
    alone.stop_all().await;
    let biggest = expected.iter().map(Vec::len).max().unwrap() as u64;
    let all: u64 = expected.iter().map(|e| e.len() as u64).sum();
    // Three players each hold two segments ahead and one being written: nine of the biggest. A little
    // over that leaves the rest to be deleted as they go.
    let limit = biggest * 12;
    assert!(
        all * 3 > limit * 2,
        "the clip is too short to need the limit"
    );
    let root = dir.path().join("shared");
    let manager = Arc::new(
        SessionManager::new(tools.clone(), root.clone(), SessionConfig::default())
            .with_remux_config(settings)
            .with_cache_limits(CacheLimits {
                max_bytes: limit,
                check_every: Duration::from_millis(20),
                recently_served: Duration::ZERO,
                ..CacheLimits::default()
            }),
    );
    let done = Arc::new(AtomicBool::new(false));
    let peak = Arc::new(AtomicU64::new(0));
    // Readings that straddled a change are left out, and counted, so the log shows how many were kept.
    let (kept, straddled) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0)));
    let sampler = {
        let (done, peak, root) = (done.clone(), peak.clone(), root.clone());
        let (kept, straddled) = (kept.clone(), straddled.clone());
        std::thread::spawn(move || {
            while !done.load(Ordering::SeqCst) {
                match bytes_at_one_moment(&root).1 {
                    Some(bytes) => {
                        peak.fetch_max(bytes, Ordering::SeqCst);
                        kept.fetch_add(1, Ordering::SeqCst);
                    }
                    None => {
                        straddled.fetch_add(1, Ordering::SeqCst);
                    }
                }
                std::thread::sleep(Duration::from_micros(500));
            }
        })
    };
    let mut sessions = vec![];
    for _ in 0..3 {
        sessions.push(manager.start_plain(plain(), None, 0).await.unwrap());
    }
    let play = |s: Arc<RemuxSession>| {
        let expected = &expected;
        async move {
            for n in 0..total {
                let got = std::fs::read(s.segment(n).await.unwrap()).unwrap();
                assert_eq!(got, expected[n as usize], "segment {n}");
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }
    };
    tokio::join!(
        play(sessions[0].clone()),
        play(sessions[1].clone()),
        play(sessions[2].clone())
    );
    let usage = manager.cache().enforce();
    assert!(usage.evicted_segments > 0, "{usage:?}");
    // The first segment went long ago, and comes back the same, through the route a player uses.
    let first = sessions[0].dir().join("seg00000.m4s");
    assert!(!first.exists(), "segment 0 was never deleted");
    let app = mp_transcode::http::router(manager.clone());
    let request = axum::http::Request::builder()
        .uri(format!("/{}/seg/00000.m4s", sessions[0].id()))
        .body(axum::body::Body::empty())
        .unwrap();
    let response = tower::ServiceExt::oneshot(app, request).await.unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(body.to_vec(), expected[0]);
    done.store(true, Ordering::SeqCst);
    sampler.join().unwrap();
    let peak = peak.load(Ordering::SeqCst);
    let (kept, straddled) = (
        kept.load(Ordering::SeqCst),
        straddled.load(Ordering::SeqCst),
    );
    eprintln!(
        "{total} segments a session, the biggest {biggest} bytes, the limit {limit}, the most on disk {peak}, {} deleted, {kept} readings kept and {straddled} left out",
        usage.evicted_segments
    );
    assert!(
        kept >= 20 && kept > straddled,
        "too few readings were of one moment to say anything: {kept} kept, {straddled} left out"
    );
    assert!(
        peak <= limit,
        "{peak} bytes on disk with a limit of {limit}"
    );
    for s in &sessions {
        assert_eq!(s.differences(), 0);
    }
    manager.stop_all().await;
    assert_eq!(bytes_on_disk(&root), 0);
}
