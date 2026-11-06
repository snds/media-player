//! SRV-249, the real thing: a profile 7 Matroska file goes in, and HLS comes out with the source's
//! timestamps, the same picture bytes, and a `dvvC` box saying profile 8.
//!
//! The clips are synthetic (`mp_dovi::synth`). Their metadata is upstream's, and their picture is a
//! test pattern, so these test the plumbing and the metadata, and say nothing about how a real film
//! looks. A real profile 7 film goes through `examples/dv_check.rs`.
//!
//! These need an LGPL FFmpeg from `scripts/build-ffmpeg-lgpl.sh`, or `MP_TEST_FFMPEG` pointing at one.
//! With neither, each test prints SKIPPED and passes, so a green run on such a machine proves nothing
//! here. `MP_REQUIRE_TRANSCODE=1` turns the skip into a failure. They never use whatever `ffmpeg` is
//! on the PATH: that might be a GPL build. The conversion itself is tested without FFmpeg, in
//! `crates/dovi/tests/known_answers.rs`.

mod support;

use std::path::{Path, PathBuf};
use std::time::Duration;

use mp_dovi::synth::{Fault, Layer, p7_clip, p7_clip_repeated, rpu_nal};
use mp_dovi::{FelMapping, Mutant, Options, StreamRewriter};
use mp_transcode::dv_remux::{self, DvJob, DvRemux, DvRemuxConfig};
use mp_transcode::ffmpeg::capture_for;
use mp_transcode::pipeline::AudioStep;
use mp_transcode::{FfmpegTools, ProcessState};
use support::dv_checks::{self, Nals, Packet};

/// The test clip's frame length, rounded up: 1001/24000 s.
const FRAME_MS: i64 = 42;

fn tools() -> Option<FfmpegTools> {
    // `MP_TEST_FFMPEG=none` behaves as a machine with no FFmpeg, to check the skip itself.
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

fn job(source: &Path, options: Options) -> DvJob {
    DvJob {
        source: source.to_owned(),
        video_stream: 0,
        audio: AudioStep::None,
        options,
    }
}

/// Doesn't hold back for a player, so a run goes straight to the end.
fn free_running() -> DvRemuxConfig {
    DvRemuxConfig {
        segment_secs: 2,
        ahead_segments: 100_000,
        ..DvRemuxConfig::default()
    }
}

struct Source {
    path: PathBuf,
    packets: Vec<Packet>,
    nals: Nals,
}

async fn write_source(tools: &FfmpegTools, dir: &Path, name: &str, clip: Vec<u8>) -> Source {
    let path = dir.join(name);
    std::fs::write(&path, clip).unwrap();
    read_source(tools, path).await
}

async fn read_source(tools: &FfmpegTools, path: PathBuf) -> Source {
    let packets = dv_checks::video_packets(tools, &path, &[]).await;
    let nals = dv_checks::walk_nals(tools, &path, &[]).await;
    Source {
        path,
        packets,
        nals,
    }
}

/// Runs the whole path, and returns the faults found in what came out.
async fn run_and_check(
    tools: &FfmpegTools,
    source: &Source,
    layer: Layer,
    options: Options,
) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let run = DvRemux::start(
        tools.clone(),
        job(&source.path, options),
        dir.path(),
        free_running(),
        0,
    )
    .await
    .unwrap();
    let state = run.wait().await;
    if let ProcessState::Failed(why) = &state {
        run.stop().await.unwrap();
        return vec![format!("refused: {why}")];
    }
    assert_eq!(state, ProcessState::Finished);
    let want = dv_checks::rpu_hash(&rpu_nal(layer.known_answer()));
    let found = dv_checks::faults(
        tools,
        run.dir(),
        dir.path(),
        &source.packets,
        &source.nals,
        Some(want),
        FRAME_MS,
    )
    .await;
    run.stop().await.unwrap();
    found
}

/// The ticket's acceptance, and a guard on the test clip: it must have B-frames, or matching
/// timestamps would prove nothing, because timestamps in order can be counted.
#[tokio::test]
async fn a_profile_7_file_comes_out_as_8_1_hls_with_everything_intact() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    for layer in [Layer::Mel, Layer::Fel] {
        let source = write_source(&tools, dir.path(), "p7.mkv", p7_clip(layer, &[]).unwrap()).await;
        assert_eq!(source.packets.len(), 216);
        assert!(source.packets.windows(2).any(|w| w[1].pts_ms < w[0].pts_ms));
        assert!(
            source.nals.enhancement >= 216,
            "no enhancement layer went in"
        );
        assert_eq!(source.nals.rpu_sha256.len(), 216);
        let found = run_and_check(&tools, &source, layer, Options::default()).await;
        assert!(found.is_empty(), "{layer:?}: {found:#?}");
    }
}

/// Every wrong rewrite must fail, on the check that should catch it. If one of these starts passing,
/// the green result above stops meaning anything.
#[tokio::test]
async fn negative_control_each_wrong_rewrite_is_caught() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let fel = write_source(
        &tools,
        dir.path(),
        "fel.mkv",
        p7_clip(Layer::Fel, &[]).unwrap(),
    )
    .await;
    let cases = [
        (Mutant::KeepEnhancementLayer, "enhancement layer:"),
        (Mutant::LeaveRpuAlone, "rpu:"),
        (Mutant::WrongFelMapping, "rpu:"),
        (Mutant::FlipPictureBit, "base layer:"),
        (Mutant::ShiftTimestamps, "timestamps:"),
        (Mutant::CountTimestamps, "timestamps:"),
        (Mutant::DropFrame, "frames:"),
        // The product checks this one itself, as it goes.
        (
            Mutant::KeepConfig,
            "refused: the output isn't Dolby Vision 8.1",
        ),
    ];
    for (mutant, check) in cases {
        let options = Options::default().with_mutant(mutant);
        let found = run_and_check(&tools, &fel, Layer::Fel, options).await;
        assert!(
            found.iter().any(|f| f.starts_with(check)),
            "{mutant:?} should fail the {check} check. It found: {found:#?}"
        );
        eprintln!("  {mutant:?}: caught by {found:?}");
    }
    let without = write_source(
        &tools,
        dir.path(),
        "gap.mkv",
        p7_clip(Layer::Fel, &[Fault::NoRpu(100)]).unwrap(),
    )
    .await;
    let options = Options::default().with_mutant(Mutant::PassFramesWithoutRpu);
    let found = run_and_check(&tools, &without, Layer::Fel, options).await;
    assert!(found.iter().any(|f| f.starts_with("rpu:")), "{found:#?}");
}

/// Real films have several slices a frame, and that's the shape the check got wrong at first. Every
/// frame comes out with all of them, first and last frames included. So does a window's source count.
#[tokio::test]
async fn a_multi_slice_film_comes_out_whole() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let clip = mp_dovi::synth::p7_clip_multi_slice(Layer::Mel, 8).unwrap();
    let source = write_source(&tools, dir.path(), "multi.mkv", clip).await;
    assert_eq!(source.nals.per_frame.len(), 216);
    assert!(source.nals.per_frame.iter().all(|f| f.slices == 8));
    assert_eq!(source.nals.slice_count, 216 * 8);
    let found = run_and_check(&tools, &source, Layer::Mel, Options::default()).await;
    assert!(found.is_empty(), "{found:#?}");

    // Stopping after some frames must still count the last of them whole.
    for stop in [1u64, 2, 100, 216] {
        let mut walker = dv_checks::Walker::default();
        walker.stop_after = Some(stop);
        walker.walk(&tools, &source.path, &[]).await;
        let got = walker.finish();
        assert_eq!(got.slice_count, stop * 8, "stopping after {stop}");
        assert_eq!(
            got.per_frame.as_slice(),
            &source.nals.per_frame[..stop as usize],
            "stopping after {stop}"
        );
    }
}

/// A frame losing all but one slice must fail, wherever in the film it is. It's the first frame, the
/// last and one between, because a run's two ends are where this would most easily hide.
#[tokio::test]
async fn negative_control_one_frame_losing_slices_is_caught() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let clip = mp_dovi::synth::p7_clip_multi_slice(Layer::Mel, 8).unwrap();
    let source = write_source(&tools, dir.path(), "multi.mkv", clip).await;
    for frame in [0u64, 100, 215] {
        let options = Options::default().with_mutant(Mutant::LoseSlices { frame });
        let found = run_and_check(&tools, &source, Layer::Mel, options).await;
        let says = format!("base layer: frame {frame} was 8 slices");
        assert!(
            found.iter().any(|f| f.starts_with(&says)),
            "losing slices on frame {frame} should be caught. It found: {found:#?}"
        );
    }
}

/// FEL at the other setting still gives a valid 8.1 stream, with different metadata. That's what
/// SRV-250 will choose between.
#[tokio::test]
async fn the_fel_setting_reaches_the_stream() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let fel = write_source(
        &tools,
        dir.path(),
        "fel.mkv",
        p7_clip(Layer::Fel, &[]).unwrap(),
    )
    .await;
    let options = Options::default().with_fel_mapping(FelMapping::Flatten);
    let found = run_and_check(&tools, &fel, Layer::Fel, options).await;
    assert_eq!(
        found.len(),
        1,
        "only the known answer should differ: {found:#?}"
    );
    assert!(found[0].starts_with("rpu: frame 0"), "{found:#?}");
}

/// A seek is a new run from a timestamp. It starts on the keyframe before that time, and every frame
/// keeps the film's own time from there on.
#[tokio::test]
async fn a_seek_restarts_at_a_timestamp_with_the_films_own_times() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let source = write_source(
        &tools,
        dir.path(),
        "p7.mkv",
        p7_clip(Layer::Fel, &[]).unwrap(),
    )
    .await;
    let first = DvRemux::start(
        tools.clone(),
        job(&source.path, Options::default()),
        dir.path(),
        free_running(),
        0,
    )
    .await
    .unwrap();
    first.segment(0).await.unwrap();
    let old_folder = first.dir().to_owned();
    for seek_ms in [3100u64, 4600, 6200] {
        let run = first.seek(seek_ms).await.unwrap();
        assert!(!old_folder.exists(), "the old run's folder is still there");
        let started = std::time::Instant::now();
        run.segment(0).await.unwrap();
        eprintln!(
            "  seek to {seek_ms} ms: first segment after {:?}",
            started.elapsed()
        );
        assert_eq!(run.wait().await, ProcessState::Finished);
        let scratch = tempfile::tempdir().unwrap();
        // FFmpeg picks the keyframe, and with no cue list in the file it may go back a little further
        // than the nearest. What matters is that it's a keyframe at or before the time asked for.
        let hls = dv_checks::read_hls(run.dir());
        let first_segment = std::fs::read(run.dir().join(&hls.segments[0].0)).unwrap();
        let first_time = dv_checks::segment_times(&hls.init, &first_segment).unwrap()[0].0;
        let from = source
            .packets
            .iter()
            .position(|p| p.pts_ms == first_time)
            .unwrap();
        assert!(
            source.packets[from].key,
            "it starts on a frame that isn't a keyframe"
        );
        assert!(first_time <= seek_ms as i64, "it starts at {first_time} ms");
        assert!(from > 0, "the seek went back to the start");
        // RASL frames can't be decoded after a seek, so they don't come out. All this clip's leading
        // frames are RASL. A rule by time gives the same frames here, and is a separate check of it.
        let keep = |i: usize| source.packets[i].pts_ms >= first_time;
        let want: Vec<Packet> = (from..source.packets.len())
            .filter(|i| keep(*i))
            .map(|i| source.packets[i])
            .collect();
        assert!(
            want.len() < source.packets.len() - from,
            "no leading frames to test"
        );
        let clip = mp_dovi::read_video_packets(&std::fs::read(&source.path).unwrap()).unwrap();
        let frames: Vec<&[u8]> = (from..source.packets.len())
            .filter(|i| keep(*i))
            .map(|i| clip.packets[i].2.as_slice())
            .collect();
        let cut = dv_checks::nals_of_packets(&frames, clip.length_size);
        let found = dv_checks::faults(
            &tools,
            run.dir(),
            scratch.path(),
            &want,
            &cut,
            Some(dv_checks::rpu_hash(&rpu_nal(Layer::Fel.known_answer()))),
            FRAME_MS,
        )
        .await;
        assert!(found.is_empty(), "seek to {seek_ms}: {found:#?}");
        run.stop().await.unwrap();
    }
}

/// Stops with the reason, and doesn't call it finished. What's already out stays good, and it never
/// gets a frame past the bad one.
#[tokio::test]
async fn a_stream_it_cant_convert_stops_with_a_clear_error() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let cases: &[(&str, &[Fault], &str)] = &[
        ("no metadata", &[Fault::NoRpu(100)], "frame 100"),
        ("broken metadata", &[Fault::BrokenRpu(100)], "frame 100"),
        (
            "profile 8 metadata",
            &[Fault::OtherRpu(100, mp_dovi::synth::PROFILE_8)],
            "profile 8",
        ),
        ("no config", &[Fault::NoConfig], "no Dolby Vision"),
        ("wrong config", &[Fault::ConfigProfile(5)], "profile 5"),
    ];
    for (name, faults, says) in cases {
        let path = dir.path().join("bad.mkv");
        std::fs::write(&path, p7_clip(Layer::Mel, faults).unwrap()).unwrap();
        let run = DvRemux::start(
            tools.clone(),
            job(&path, Options::default()),
            dir.path(),
            free_running(),
            0,
        )
        .await
        .unwrap();
        let state = run.wait().await;
        let ProcessState::Failed(text) = &state else {
            panic!("{name}: it ended as {state:?}, and a bad stream must not end well");
        };
        assert!(text.contains(says), "{name}: {text}");
        eprintln!("  {name}: {text}");
        let err = run.segment(999).await.unwrap_err();
        assert!(err.failed_route().is_some(), "{name}: {err}");
        run.stop().await.unwrap();
    }
}

async fn with_audio(tools: &FfmpegTools, dir: &Path, name: &str) -> PathBuf {
    let plain = dir.join("plain.mkv");
    std::fs::write(&plain, p7_clip(Layer::Mel, &[]).unwrap()).unwrap();
    let out = dir.join(name);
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
            "sine=frequency=440:duration=9,aformat=channel_layouts=stereo[a]",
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
        Duration::from_secs(30),
    )
    .await
    .unwrap();
    assert!(run.success, "{}", run.stderr);
    out
}

async fn audio_packets(tools: &FfmpegTools, file: &Path) -> Vec<(f64, String)> {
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
        Duration::from_secs(30),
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

/// Sound frames line up by bytes and within a millisecond, because Matroska stores whole milliseconds
/// and MP4 stores each sound frame's exact length.
fn assert_same_audio(before: &[(f64, String)], after: &[(f64, String)]) {
    assert!(before.len() > 100);
    assert_eq!(before.len(), after.len());
    for (i, (a, b)) in before.iter().zip(after).enumerate() {
        assert_eq!(a.1, b.1, "sound frame {i} changed");
        assert!((a.0 - b.0).abs() <= 0.0011, "sound frame {i}: {a:?} {b:?}");
    }
}

/// A file FFmpeg itself wrote, with its seek table, cue list and CRCs in place, and real sound. The
/// sound keeps its bytes and times, and the picture all it should.
#[tokio::test]
async fn sound_copied_along_keeps_its_bytes_and_times() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = with_audio(&tools, dir.path(), "with-audio.mkv").await;
    let source = read_source(&tools, path).await;
    let mut dv = job(&source.path, Options::default());
    dv.audio = AudioStep::Copy { stream: 1 };
    let run = DvRemux::start(tools.clone(), dv, dir.path(), free_running(), 0)
        .await
        .unwrap();
    assert_eq!(run.wait().await, ProcessState::Finished);
    let scratch = tempfile::tempdir().unwrap();
    let found = dv_checks::faults(
        &tools,
        run.dir(),
        scratch.path(),
        &source.packets,
        &source.nals,
        Some(dv_checks::rpu_hash(&rpu_nal(Layer::Mel.known_answer()))),
        FRAME_MS,
    )
    .await;
    assert!(found.is_empty(), "{found:#?}");
    let hls = dv_checks::read_hls(run.dir());
    let joined = dv_checks::join_hls(&hls, run.dir(), scratch.path(), "joined.mp4");
    let before = audio_packets(&tools, &source.path).await;
    let after = audio_packets(&tools, &joined).await;
    assert_same_audio(&before, &after);
    run.stop().await.unwrap();
}

/// The bytes between the two FFmpegs are a valid Matroska stream, with the converted configuration
/// and the sound untouched. It's the interface streamed Matroska (SRV-264) would start from: nothing
/// here serves it to anyone, and `abilities` doesn't claim it.
#[tokio::test]
async fn the_stream_between_the_two_ffmpegs_is_good_matroska() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = with_audio(&tools, dir.path(), "with-audio.mkv").await;
    let mut dv = job(&path, Options::default());
    dv.audio = AudioStep::Copy { stream: 1 };
    let read = tokio::process::Command::new(&tools.ffmpeg)
        .args(dv.reader_args(0))
        .output()
        .await
        .unwrap();
    assert!(read.status.success());
    let mut rewriter = StreamRewriter::new(dv.options);
    let mut out = vec![];
    rewriter.push(&read.stdout, &mut out).unwrap();
    let stats = rewriter.finish().unwrap();
    assert_eq!(stats.frames, 216);
    let stream = dir.path().join("stream.mkv");
    std::fs::write(&stream, out).unwrap();
    let probe = capture_for(
        &tools.ffprobe,
        [
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream_side_data=dv_profile,el_present_flag,rpu_present_flag,bl_present_flag,dv_bl_signal_compatibility_id",
            "-of",
            "default=nw=1",
            &stream.to_string_lossy(),
        ],
        Duration::from_secs(20),
    )
    .await
    .unwrap();
    for line in [
        "dv_profile=8",
        "el_present_flag=0",
        "rpu_present_flag=1",
        "bl_present_flag=1",
        "dv_bl_signal_compatibility_id=1",
    ] {
        assert!(probe.stdout.contains(line), "{line}: {}", probe.stdout);
    }
    assert_same_audio(
        &audio_packets(&tools, &path).await,
        &audio_packets(&tools, &stream).await,
    );

    // The file itself has a seek table, a cue list and CRCs, which the first FFmpeg doesn't write to a
    // pipe. They'd all be wrong after a rewrite, so they must go, or a player could trust them.
    let file = std::fs::read(&path).unwrap();
    assert!(
        file.windows(4).any(|w| w == [0x1c, 0x53, 0xbb, 0x6b]),
        "the test file has no cues"
    );
    let mut rewriter = StreamRewriter::new(dv.options);
    let mut out = vec![];
    rewriter.push(&file, &mut out).unwrap();
    assert_eq!(rewriter.finish().unwrap().frames, 216);
    assert!(!out.windows(4).any(|w| w == [0x1c, 0x53, 0xbb, 0x6b]));
    assert!(!out.windows(4).any(|w| w == [0x11, 0x4d, 0x9b, 0x74]));
    std::fs::write(&stream, out).unwrap();
    let read_back = dv_checks::video_packets(&tools, &stream, &[]).await;
    assert_eq!(read_back.len(), 216);
}

/// With the player far behind, the run waits instead of writing the whole film to disk. Waiting isn't
/// taken for a hang, even with a stall limit far shorter than the wait.
#[tokio::test]
async fn it_holds_back_for_the_player_and_carries_on_when_asked() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p7.mkv");
    std::fs::write(&path, p7_clip_repeated(Layer::Mel, 30).unwrap()).unwrap();
    let mut config = free_running();
    config.segment_secs = 1;
    config.ahead_segments = 1;
    config.supervisor.stall_timeout = Some(Duration::from_millis(400));
    let run = DvRemux::start(
        tools.clone(),
        job(&path, Options::default()),
        dir.path(),
        config,
        0,
    )
    .await
    .unwrap();
    run.segment(0).await.unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let count = || {
        std::fs::read_dir(run.dir())
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".m4s")
            })
            .count()
    };
    let held = count();
    assert!(
        matches!(run.state(), ProcessState::Running { .. }),
        "{:?}",
        run.state()
    );
    // 270 s of film. Pipes and one read chunk hold some of it, and at this clip's tiny bitrate that's
    // a lot of seconds, so the check is that it stopped well short.
    assert!(held < 135, "made {held} segments with the player at 0");
    eprintln!("  held at {held} segments with the player at 0");
    let mut n = 1;
    while run.segment(n).await.is_ok() {
        n += 1;
    }
    assert_eq!(run.wait().await, ProcessState::Finished);
    assert!(n > 135, "{n}");
    assert_eq!(count() as u32, n);
}

/// Killing the output FFmpeg mid-film costs a restart and nothing else.
#[cfg(unix)]
#[tokio::test]
async fn a_crash_restarts_and_the_output_is_still_right() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let source = write_source(
        &tools,
        dir.path(),
        "p7.mkv",
        p7_clip_repeated(Layer::Fel, 30).unwrap(),
    )
    .await;
    let mut config = free_running();
    config.ahead_segments = 1;
    let run = DvRemux::start(
        tools.clone(),
        job(&source.path, Options::default()),
        dir.path(),
        config,
        0,
    )
    .await
    .unwrap();
    run.segment(0).await.unwrap();
    let ProcessState::Running {
        pid: Some(pid),
        attempt: 0,
    } = run.state()
    else {
        panic!("{:?}", run.state());
    };
    let killed = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status()
        .unwrap();
    assert!(killed.success());
    // Tell it the player is at the end, so it stops holding back.
    let far = 1000;
    let _ = tokio::time::timeout(Duration::from_secs(30), run.segment(far)).await;
    assert_eq!(run.wait().await, ProcessState::Finished);
    let scratch = tempfile::tempdir().unwrap();
    let found = dv_checks::faults(
        &tools,
        run.dir(),
        scratch.path(),
        &source.packets,
        &source.nals,
        Some(dv_checks::rpu_hash(&rpu_nal(Layer::Fel.known_answer()))),
        FRAME_MS,
    )
    .await;
    assert!(found.is_empty(), "{found:#?}");
    run.stop().await.unwrap();
}

/// `abilities` says only what's true. This FFmpeg passes. A wrapper around it that drops the option
/// the `dvvC` box needs still runs and exits 0, and only the self-test's look at the output catches it.
#[cfg(unix)]
#[tokio::test]
async fn the_self_test_tells_a_working_ffmpeg_from_a_broken_one() {
    use std::os::unix::fs::PermissionsExt;
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let build = tools.identify().await.unwrap();
    assert_eq!(
        dv_remux::self_test(&tools, &build, dir.path()).await,
        Ok(())
    );
    let script = |name: &str, body: String| {
        let path = dir.path().join(name);
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    };
    let real = tools.ffmpeg.display();
    let no_label = script(
        "no-label",
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do shift; [ \"$a\" = unofficial ] && a=normal; set -- \"$@\" \"$a\"; done\nexec \"{real}\" \"$@\"\n"
        ),
    );
    let fake = FfmpegTools {
        ffmpeg: no_label,
        ffprobe: tools.ffprobe.clone(),
    };
    let err = dv_remux::self_test(&fake, &build, dir.path())
        .await
        .unwrap_err();
    assert!(err.contains("dvvC"), "{err}");
    let broken = script(
        "broken",
        "#!/bin/sh\necho 'driver said no' >&2\nexit 1\n".into(),
    );
    let fake = FfmpegTools {
        ffmpeg: broken,
        ffprobe: tools.ffprobe.clone(),
    };
    let err = dv_remux::self_test(&fake, &build, dir.path())
        .await
        .unwrap_err();
    assert!(err.contains("driver said no"), "{err}");
    let mut no_muxer = build.clone();
    no_muxer.muxers.remove("matroska");
    assert!(
        dv_remux::self_test(&tools, &no_muxer, dir.path())
            .await
            .unwrap_err()
            .contains("matroska")
    );
}
