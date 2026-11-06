//! Runs a real profile 7 film through the live conversion, and checks what comes out frame by frame
//! against the source. Read only: it doesn't write to the film, and it never prints its name. Output
//! goes in the work folder a segment at a time, and it's gone again when this ends.
//!
//! usage: dv_check <ffmpeg> <film> <empty work folder> [seconds per window, default 120, 0 for all]
//!                 [window starts in seconds, default 0, 25% and 60% of the film]
//!
//! Two more, which don't take a real film:
//!   dv_check --make-synthetic <mel|fel> <output.mkv> [HEVC Matroska file to use as the picture]
//!   dv_check --write-hls <ffmpeg> <film> <output folder> [start seconds]
//! The first makes a synthetic profile 7 file. The second leaves the HLS output for a player to test.
//!
//! `MP_DV_CHECK_WRONG=<enhancement|rpu|fel|picture|shift|count|drop|slices>` converts deliberately wrongly, to
//! show that this check would notice. It must then report faults.
//!
//! It exits with status 1 and lists the faults if anything's wrong. For each window it compares:
//! every frame's show time, keyframes, frame count, a hash of every picture slice, that no enhancement
//! layer is left, that each RPU is the library's conversion of the source's, that level 5 offsets
//! didn't change, the colour tags, the `dvvC` box, and each segment's claimed length against the
//! frames in it.

#[path = "../tests/support/mod.rs"]
mod support;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use core_mediainfo::DvKind;
use mp_dovi::synth::{Layer, p7_clip, p7_clip_from_file};
use mp_dovi::{Mutant, Options, Stats};
use mp_transcode::dv_remux::{DvJob, DvRemux, DvRemuxConfig, DvRemuxError};
use mp_transcode::ffmpeg::capture_for;
use mp_transcode::fmp4::{Init, segment_frames};
use mp_transcode::pipeline::{AudioStep, probe_source};
use mp_transcode::{FfmpegTools, ProcessState};
use support::dv_checks::{Packet, Walker, video_packets};

/// Rough resident memory of one process, in megabytes, from `ps`.
fn rss_mb(pid: u32) -> Option<u64> {
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    let kb: u64 = String::from_utf8_lossy(&out.stdout).trim().parse().ok()?;
    Some(kb / 1024)
}

struct Window {
    faults: Vec<String>,
    frames: u64,
    segments: u32,
    longest: f64,
}

async fn speed(tools: &FfmpegTools, job: &DvJob, work: &Path, at_ms: u64, seconds: u64, fps: f64) {
    // A player far behind would hold this back, so tell it the player is at the frontier each time.
    let config = DvRemuxConfig {
        ahead_segments: 8,
        ..DvRemuxConfig::default()
    };
    let run = DvRemux::start(tools.clone(), job.clone(), work, config, at_ms)
        .await
        .unwrap();
    let started = Instant::now();
    let mut peak = 0;
    let mut n = 0;
    let mut covered = 0.0;
    let target = seconds as f64;
    while target == 0.0 || covered < target {
        match run.segment(n).await {
            Ok(path) => {
                let _ = std::fs::remove_file(&path);
            }
            Err(_) => break,
        }
        covered = run.stats().frames as f64 / fps;
        n += 1;
        peak = peak.max(rss_mb(std::process::id()).unwrap_or(0));
    }
    let stats: Stats = run.stats();
    let wall = started.elapsed().as_secs_f64();
    println!(
        "speed: {} frames in {wall:.1} s, {:.0} x real time. This program's memory peaked near {peak} MB, and it held at most {:.1} MB of stream at once.",
        stats.frames,
        stats.frames as f64 / fps / wall,
        stats.peak_buffered_bytes as f64 / 1e6
    );
    let _ = run.stop().await;
}

async fn window(
    tools: &FfmpegTools,
    source: &Path,
    job: &DvJob,
    work: &Path,
    at_ms: u64,
    seconds: u64,
    frame_ms: i64,
) -> Window {
    let config = DvRemuxConfig::default();
    let run: Arc<DvRemux> = DvRemux::start(tools.clone(), job.clone(), work, config, at_ms)
        .await
        .unwrap();
    let mut faults = vec![];
    let init_path = run.init_segment().await.unwrap();
    let init_bytes = std::fs::read(&init_path).unwrap();
    let info = Init::parse(&init_bytes).unwrap();
    let scratch = work.join("one-segment.mp4");
    let (before, after) = (
        colour_tags(tools, source).await,
        colour_tags(tools, &init_path).await,
    );
    if before != after {
        faults.push(format!("colour: was {before} and came out {after}"));
    }
    let mut output = Walker::default();
    let mut times: Vec<i64> = vec![];
    let mut n = 0u32;
    let mut longest: f64 = 0.0;
    let mut start_ms = None;
    let ms = |ticks: i64| (info.seconds(ticks) * 1000.0).round() as i64;
    loop {
        let segment = match run.segment(n).await {
            Ok(path) => path,
            Err(DvRemuxError::NoSuchSegment(_)) => break,
            Err(e) => {
                faults.push(format!("run: {e}"));
                break;
            }
        };
        let bytes = std::fs::read(&segment).unwrap();
        let frames = segment_frames(&info, &bytes).unwrap();
        times.extend(frames.iter().map(|f| ms(f.pts)));
        // Its length against the playlist, as a player would read it.
        let playlist = run.media_playlist().await.unwrap_or_default();
        let name = format!("seg{n:05}.m4s");
        let claimed = playlist
            .lines()
            .collect::<Vec<_>>()
            .windows(2)
            .find(|w| w[1] == name)
            .and_then(|w| w[0].strip_prefix("#EXTINF:"))
            .and_then(|d| d.trim_end_matches(',').parse::<f64>().ok());
        let (Some(first), Some(last)) = (
            frames.iter().map(|f| ms(f.pts)).min(),
            frames.iter().map(|f| ms(f.pts)).max(),
        ) else {
            faults.push(format!("segments: {name} has no frames"));
            break;
        };
        let real = (last - first + frame_ms) as f64 / 1000.0;
        longest = longest.max(real);
        if let Some(claimed) = claimed
            && (claimed - real).abs() > 2.5 * frame_ms as f64 / 1000.0
        {
            faults.push(format!(
                "segments: {name} claims {claimed:.3} s and holds {real:.3} s"
            ));
        }
        let mut one = init_bytes.clone();
        one.extend_from_slice(&bytes);
        std::fs::write(&scratch, one).unwrap();
        output.walk(tools, &scratch, &[]).await;
        let _ = std::fs::remove_file(&segment);
        start_ms = start_ms.or(frames.first().map(|f| ms(f.pts)));
        n += 1;
        if seconds > 0 && times.len() as i64 * frame_ms >= seconds as i64 * 1000 {
            break;
        }
    }
    let _ = std::fs::remove_file(&scratch);
    let stats = run.stats();
    match run.state() {
        ProcessState::Failed(text) => faults.push(format!("run: {text}")),
        _ => {
            let first = start_ms.unwrap_or(0);
            // The source's packets near there, to find where this run begins. Cue lists may put the
            // keyframe well before the time asked for.
            let earliest = first.saturating_sub(5_000) as f64 / 1000.0;
            let span = if seconds > 0 {
                format!("{earliest:.3}%+{}", seconds + 60)
            } else {
                format!("{earliest:.3}%")
            };
            // From the start, the whole list, so that a frame missing at the very start shows up.
            let narrow = ["-read_intervals", span.as_str()];
            let from_zero = at_ms == 0 && seconds == 0;
            let packets: Vec<Packet> =
                video_packets(tools, source, if from_zero { &[] } else { &narrow }).await;
            let mut from_source = Walker::default();
            from_source.skip_opening_rasl = true;
            from_source.stop_after = Some(times.len() as u64);
            // What a right conversion gives, whatever this run was told to do.
            from_source.convert = Some(Options::default());
            let seek = format!("{}.{:03}", at_ms / 1000, at_ms % 1000);
            let input: Vec<&str> = if at_ms > 0 {
                vec!["-copyts", "-ss", &seek]
            } else {
                vec![]
            };
            from_source.walk(tools, source, &input).await;
            let from_source = from_source.finish();
            let from_output = output.finish();
            println!(
                "  source frames left out at the start, by HEVC's RASL rule: {:?}. The run says it left out {}.",
                from_source.skipped, stats.undecodable_leading_dropped
            );
            if from_source.skipped.len() as u64 != stats.undecodable_leading_dropped {
                faults.push("frames: the run and the source differ on what to leave out".into());
            }
            compare_times(
                &packets,
                &times,
                &from_source.skipped,
                at_ms == 0,
                seconds == 0,
                &mut faults,
            );
            print_ends("source", &from_source);
            print_ends("output", &from_output);
            compare_nals(&from_source, &from_output, times.len() as u64, &mut faults);
        }
    }
    let _ = run.stop().await;
    Window {
        faults,
        frames: times.len() as u64,
        segments: n,
        longest,
    }
}

fn print_ends(name: &str, nals: &support::dv_checks::Nals) {
    if let (Some(first), Some(last)) = (nals.per_frame.first(), nals.per_frame.last()) {
        println!(
            "  {name}: {} frames, {} slices. First frame {}. Last frame {}.",
            nals.per_frame.len(),
            nals.slice_count,
            first.text(),
            last.text()
        );
    }
}

/// `skipped` holds positions counted from the run's first frame in the source.
fn compare_times(
    packets: &[Packet],
    times: &[i64],
    skipped: &[u64],
    from_the_start: bool,
    to_the_end: bool,
    faults: &mut Vec<String>,
) {
    let Some(&first) = times.first() else {
        faults.push("frames: the run has no frames".to_owned());
        return;
    };
    let Some(from) = packets.iter().position(|p| p.pts_ms == first) else {
        faults.push(format!("timestamps: no source frame shows at {first} ms"));
        return;
    };
    if !packets[from].key {
        faults.push("segments: the run doesn't start on a keyframe".to_owned());
    }
    if from_the_start && from != 0 {
        faults.push(format!(
            "frames: a run from the start began at source frame {from}"
        ));
    }
    let wanted: Vec<i64> = packets[from..]
        .iter()
        .enumerate()
        .filter(|(i, _)| !skipped.contains(&(*i as u64)))
        .map(|(_, p)| p.pts_ms)
        .collect();
    if to_the_end && wanted.len() != times.len() {
        faults.push(format!(
            "frames: the source has {} frames from there, {} of them left out by rule, and the run wrote {}",
            packets.len() - from,
            skipped.len(),
            times.len()
        ));
    }
    if times.len() > wanted.len() {
        faults.push(format!(
            "frames: the run wrote {} and the source list has {}",
            times.len(),
            wanted.len()
        ));
    }
    let mismatch = wanted
        .iter()
        .zip(times)
        .enumerate()
        .find(|(_, (want, got))| want != got);
    if let Some((i, (want, got))) = mismatch {
        faults.push(format!(
            "timestamps: frame {i} of this run should show at {want} ms and shows at {got} ms"
        ));
    }
}

fn compare_nals(
    source: &support::dv_checks::Nals,
    output: &support::dv_checks::Nals,
    frames: u64,
    faults: &mut Vec<String>,
) {
    if source.slices_sha256 != output.slices_sha256 {
        faults.push(format!(
            "base layer: hash changed, {} slices against {}",
            source.slice_count, output.slice_count
        ));
    }
    faults.extend(support::dv_checks::frame_faults(
        &source.per_frame,
        &output.per_frame,
    ));
    if output.enhancement != 0 {
        faults.push(format!(
            "enhancement layer: {} NAL units left",
            output.enhancement
        ));
    }
    if output.rpu_sha256.len() as u64 != frames {
        faults.push(format!(
            "rpu: {frames} frames have {} RPUs",
            output.rpu_sha256.len()
        ));
    }
    if let Some(i) = source
        .rpu_sha256
        .iter()
        .zip(&output.rpu_sha256)
        .position(|(a, b)| a != b)
    {
        faults.push(format!(
            "rpu: frame {i} isn't the library's conversion of the source's"
        ));
    }
    if source.level5_changed != 0 {
        faults.push(format!(
            "rpu: conversion changed level 5 on {} frames",
            source.level5_changed
        ));
    }
}

fn options_from_env() -> Options {
    let wrong = std::env::var("MP_DV_CHECK_WRONG").unwrap_or_default();
    let mutant = match wrong.as_str() {
        "" => return Options::default(),
        "enhancement" => Mutant::KeepEnhancementLayer,
        "rpu" => Mutant::LeaveRpuAlone,
        "fel" => Mutant::WrongFelMapping,
        "picture" => Mutant::FlipPictureBit,
        "shift" => Mutant::ShiftTimestamps,
        "count" => Mutant::CountTimestamps,
        "drop" => Mutant::DropFrame,
        "slices" => Mutant::LoseSlices { frame: 100 },
        other => panic!("MP_DV_CHECK_WRONG doesn't know {other}"),
    };
    println!("converting wrongly on purpose: {mutant:?}. This run must report faults.");
    Options::default().with_mutant(mutant)
}

/// The colour tags a player sees, from a file.
async fn colour_tags(tools: &FfmpegTools, file: &Path) -> String {
    let probe = capture_for(
        &tools.ffprobe,
        [
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=color_range,color_space,color_transfer,color_primaries",
            "-of",
            "compact=nk=0",
            &file.to_string_lossy(),
        ],
        Duration::from_secs(30),
    )
    .await
    .unwrap();
    probe.stdout.trim().to_owned()
}

fn make_synthetic(kind: &str, output: &str, picture: Option<&String>) {
    let layer = if kind == "fel" {
        Layer::Fel
    } else {
        Layer::Mel
    };
    let clip = match picture {
        Some(path) => p7_clip_from_file(&std::fs::read(path).unwrap(), layer).unwrap(),
        None => p7_clip(layer, &[]).unwrap(),
    };
    std::fs::write(output, clip).unwrap();
}

async fn write_hls(ffmpeg: &str, source: &Path, output: &Path, start_secs: u64) {
    let tools = FfmpegTools::beside(ffmpeg);
    let (media, _) = probe_source(&tools, source).await.unwrap();
    let job = DvJob {
        source: source.to_owned(),
        video_stream: media.main_video().expect("no video track").index,
        audio: AudioStep::None,
        options: Options::default(),
    };
    let config = DvRemuxConfig {
        ahead_segments: u32::MAX / 2,
        ..DvRemuxConfig::default()
    };
    std::fs::create_dir_all(output).unwrap();
    let run = DvRemux::start(tools, job, output, config, start_secs * 1000)
        .await
        .unwrap();
    assert_eq!(run.wait().await, ProcessState::Finished);
    for entry in std::fs::read_dir(run.dir()).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), output.join(entry.file_name())).unwrap();
    }
    println!("{:?}", run.stats());
    run.stop().await.unwrap();
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--make-synthetic") => return make_synthetic(&args[2], &args[3], args.get(4)),
        Some("--write-hls") => {
            let start: u64 = args.get(5).map_or(0, |s| s.parse().unwrap());
            return write_hls(&args[2], Path::new(&args[3]), Path::new(&args[4]), start).await;
        }
        _ => {}
    }
    if args.len() < 4 {
        eprintln!(
            "usage: dv_check <ffmpeg> <film> <empty work folder> [seconds per window, 0 for all] [start seconds...]"
        );
        std::process::exit(2);
    }
    let tools = FfmpegTools::beside(&args[1]);
    let source = Path::new(&args[2]);
    let work = Path::new(&args[3]);
    let seconds: u64 = args.get(4).map_or(120, |s| s.parse().unwrap());
    std::fs::create_dir_all(work).unwrap();
    let (media, _) = probe_source(&tools, source).await.unwrap();
    let track = media.main_video().expect("no video track");
    let dv = track.hdr.dolby_vision.expect("not Dolby Vision");
    assert_eq!(dv.kind, DvKind::P7, "this film isn't profile 7: {dv:?}");
    // Only a synthetic file has no length, and only the default windows need one.
    let duration_ms = media.duration_ms.unwrap_or(0);
    let rate = track.frame_rate.expect("unknown frame rate");
    let fps = f64::from(rate.num) / f64::from(rate.den);
    let frame_ms = (1000.0 / fps).ceil() as i64;
    println!(
        "film: {:.0} minutes, {fps:.3} frames a second, {}x{}, {dv:?}",
        duration_ms as f64 / 60_000.0,
        track.width,
        track.height
    );
    let job = DvJob {
        source: source.to_owned(),
        video_stream: track.index,
        audio: AudioStep::None,
        options: options_from_env(),
    };
    let starts: Vec<u64> = if args.len() > 5 {
        args[5..]
            .iter()
            .map(|s| s.parse::<u64>().unwrap() * 1000)
            .collect()
    } else if seconds == 0 {
        vec![0]
    } else {
        vec![0, duration_ms / 4, duration_ms * 3 / 5]
    };
    speed(&tools, &job, work, starts[0], seconds, fps).await;
    let mut bad = 0;
    for at_ms in starts {
        let started = Instant::now();
        let w = tokio::time::timeout(
            Duration::from_secs(6 * 3600),
            window(&tools, source, &job, work, at_ms, seconds, frame_ms),
        )
        .await
        .expect("a window took more than six hours");
        println!(
            "window at {:.0} s: {} frames, {} segments, longest {:.2} s, checked in {:.1} s",
            at_ms as f64 / 1000.0,
            w.frames,
            w.segments,
            w.longest,
            started.elapsed().as_secs_f64()
        );
        for fault in &w.faults {
            println!("  FAULT {fault}");
        }
        bad += w.faults.len();
    }
    if bad > 0 {
        println!("FAILED: {bad} faults");
        std::process::exit(1);
    }
    println!("PASSED: every check, on every window");
}
