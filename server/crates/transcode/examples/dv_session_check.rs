//! Runs a whole Dolby Vision session over HTTP on a real profile 7 film, and checks it, or serves one
//! for a player to test. Read only: it never writes to the film, never prints its name, and never looks
//! at a picture. Output goes under the work folder, and it's gone again when this ends.
//!
//!   dv_session_check check <ffmpeg> <film> <empty work folder> [--scan] [--whole]
//!                          [--sound none|copy:N|convert:N] [--run-up MILLISECONDS]
//!   dv_session_check serve <ffmpeg> <film> <empty work folder> [--cut any|clean]
//!                          [--claim true|always|never] [--sound none|copy:N|convert:N]
//!
//! `check` exits with status 1 and lists the faults if anything's wrong. `serve` prints `READY <url>`, a
//! line per segment opening on RASL frames, and stops when stdin closes.
//!
//! `check` compares the first stretch of the film with its source frame by frame, jumps around, compares
//! bytes between runs, and with `--whole` walks every segment of the film over HTTP, comparing every
//! frame of it with the source.
//!
//! `MP_DV_CHECK_WRONG=<picture|picture-mid-film|drop|shift>` converts deliberately wrongly, and
//! `MP_DV_CHECK_LIE=listed` lists a wrong length, to show this check notices. Each must then report
//! faults. `picture-mid-film` flips one bit in the keyframe halfway through the film, which only
//! `--whole` can reach, so without it that run passes.

#[path = "../tests/support/mod.rs"]
mod support;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use core_mediainfo::AudioCodec;
use mp_dovi::index::KeyframeIndex;
use mp_dovi::{Mutant, Options};
use mp_transcode::dv_index::{Boundaries, load_index, scan_file};
use mp_transcode::dv_remux::DvJob;
use mp_transcode::dv_session::{DvSession, DvSessionConfig, IndependentClaim};
use mp_transcode::fmp4::{Init, StreamFacts, segment_frames};
use mp_transcode::pipeline::{AudioStep, probe_source};
use mp_transcode::session::{SessionConfig, SessionManager};
use mp_transcode::{FfmpegTools, ffmpeg::capture_for};
use sha2::{Digest, Sha256};
use support::dv_checks::{
    FilmComparison, SourceFrames, Walker, frame_faults, http_get, segment_nals, video_packets,
};

struct Args {
    ffmpeg: String,
    film: String,
    work: String,
    scan: bool,
    whole: bool,
    run_up: u64,
    sound: String,
    cut: String,
    claim: String,
}

fn options_from_env(mid_film_key_ms: i64) -> Options {
    let mutant = match std::env::var("MP_DV_CHECK_WRONG")
        .unwrap_or_default()
        .as_str()
    {
        "" => return Options::default(),
        "picture" => Mutant::FlipPictureBit,
        "picture-mid-film" => Mutant::FlipPictureBitAt {
            ms: mid_film_key_ms,
        },
        "drop" => Mutant::DropFrame,
        "shift" => Mutant::ShiftTimestamps,
        other => panic!("MP_DV_CHECK_WRONG doesn't know {other}"),
    };
    println!("converting wrongly on purpose: {mutant:?}. This run must report faults.");
    Options::default().with_mutant(mutant)
}

fn parse_args() -> (String, Args) {
    let all: Vec<String> = std::env::args().skip(1).collect();
    if all.len() < 4 {
        eprintln!("usage: dv_session_check check|serve <ffmpeg> <film> <work folder> [options]");
        std::process::exit(2);
    }
    let mut args = Args {
        ffmpeg: all[1].clone(),
        film: all[2].clone(),
        work: all[3].clone(),
        scan: false,
        whole: false,
        run_up: DvSessionConfig::default().preroll_ms,
        sound: "none".into(),
        cut: "any".into(),
        claim: "true".into(),
    };
    let mut rest = all[4..].iter();
    while let Some(flag) = rest.next() {
        match flag.as_str() {
            "--scan" => args.scan = true,
            "--whole" => args.whole = true,
            "--run-up" => {
                args.run_up = rest
                    .next()
                    .expect("--run-up what?")
                    .parse()
                    .expect("milliseconds")
            }
            "--sound" => args.sound = rest.next().expect("--sound what?").clone(),
            "--cut" => args.cut = rest.next().expect("--cut what?").clone(),
            "--claim" => args.claim = rest.next().expect("--claim what?").clone(),
            other => panic!("don't know {other}"),
        }
    }
    (all[0].clone(), args)
}

fn sound(text: &str) -> AudioStep {
    let (kind, stream) = text.split_once(':').unwrap_or((text, "0"));
    let stream = stream.parse().expect("a stream number");
    match kind {
        "none" => AudioStep::None,
        "copy" => AudioStep::Copy { stream },
        "convert" => AudioStep::Encode {
            stream,
            codec: AudioCodec::Eac3,
            channels: 6,
        },
        other => panic!("--sound doesn't know {other}"),
    }
}

fn boundaries(text: &str) -> Boundaries {
    match text {
        "any" => Boundaries::AnyKeyframe,
        "clean" => Boundaries::Clean,
        _ => panic!("--cut doesn't know {text}"),
    }
}

fn claim(text: &str) -> IndependentClaim {
    match text {
        "true" => IndependentClaim::WhenTrue,
        "always" => IndependentClaim::Always,
        "never" => IndependentClaim::Never,
        _ => panic!("--claim doesn't know {text}"),
    }
}

/// The keyframe the mid-film fault lands on: the one halfway through the film.
fn mid_film_key(index: &KeyframeIndex) -> i64 {
    index.keyframes[index.keyframes.len() / 2].pts_ms
}

async fn job_for(tools: &FfmpegTools, args: &Args) -> (DvJob, Option<f64>) {
    let (media, _) = probe_source(tools, Path::new(&args.film)).await.unwrap();
    let track = media.main_video().expect("no video track");
    let wants_index = std::env::var("MP_DV_CHECK_WRONG").is_ok_and(|w| w == "picture-mid-film");
    let key_ms = if wants_index {
        let film = Path::new(&args.film);
        mid_film_key(&load_index(film, track.index, None).unwrap().0)
    } else {
        0
    };
    let rate = track
        .frame_rate
        .map(|r| f64::from(r.num) / f64::from(r.den));
    (
        DvJob {
            source: args.film.clone().into(),
            video_stream: track.index,
            audio: sound(&args.sound),
            options: options_from_env(key_ms),
        },
        rate,
    )
}

fn manager(tools: &FfmpegTools, work: &Path, config: DvSessionConfig) -> Arc<SessionManager> {
    Arc::new(
        SessionManager::new(
            tools.clone(),
            work.join("sessions"),
            SessionConfig::default(),
        )
        .with_dv_config(config),
    )
}

async fn serve(args: Args) {
    let tools = FfmpegTools::beside(&args.ffmpeg);
    let work = Path::new(&args.work);
    let config = DvSessionConfig {
        boundaries: boundaries(&args.cut),
        independent: claim(&args.claim),
        ..DvSessionConfig::default()
    };
    let manager = manager(&tools, work, config);
    let (job, rate) = job_for(&tools, &args).await;
    let session = manager.start_dv(job, rate, 0).await.unwrap();
    let plan = session.plan();
    println!(
        "plan: {} segments, target {} s, independent: {}",
        plan.segments.len(),
        plan.target_duration(),
        plan.every_segment_independent()
    );
    let mut cum = 0i64;
    let first_ms = plan.segments[0].earliest_ms;
    let mut open = 0;
    for (n, s) in plan.segments.iter().enumerate() {
        if s.rasl > 0 && n > 0 {
            open += 1;
            // Sample only, so the list stays short. Every 200th open one, with its place on the
            // playlist's own clock: the sum of the lengths before it.
            if open % 200 == 1 {
                println!(
                    "OPEN {n} key_ms {} earliest_ms {} playlist_s {:.3} rasl {}",
                    s.key_ms,
                    s.earliest_ms,
                    cum as f64 / 1000.0,
                    s.rasl
                );
            }
        } else if n > 0 && s.rasl == 0 && n % 40 == 7 {
            println!(
                "CLEAN {n} key_ms {} earliest_ms {} playlist_s {:.3}",
                s.key_ms,
                s.earliest_ms,
                cum as f64 / 1000.0
            );
        }
        cum += plan.length_ms(n);
    }
    println!("first segment starts at {first_ms} ms");
    let app =
        mp_transcode::http::router(manager.clone()).layer(axum::middleware::from_fn(log_request));
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    println!("READY http://{addr}/{}/master.m3u8", session.id());
    println!("MEDIA http://{addr}/{}/media.m3u8", session.id());
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let waiting = tokio::task::spawn_blocking(|| {
        let mut sink = Vec::new();
        let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut sink);
    });
    let _ = waiting.await;
    println!(
        "runs started {}, segments compared with what was there {:?}",
        session.runs_started(),
        session.compared()
    );
    server.abort();
    manager.stop_all().await;
    let _ = std::fs::remove_dir_all(work.join("sessions"));
    println!("STOPPED");
}

/// What a player asked for, and how long it took to answer. Numbers and our own file names only.
async fn log_request(
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let path = request
        .uri()
        .path()
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_owned();
    let started = Instant::now();
    let response = next.run(request).await;
    println!(
        "GET {path} {} {} ms",
        response.status().as_u16(),
        started.elapsed().as_millis()
    );
    response
}

/// Rough resident memory of one process, in megabytes, from `ps`.
fn rss_mb(pid: u32) -> Option<u64> {
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    let kb: u64 = String::from_utf8_lossy(&out.stdout).trim().parse().ok()?;
    Some(kb / 1024)
}

/// What the init segment's colour box says, as the product's parser reads it and from the bytes.
fn colour_box(init: &[u8]) -> String {
    let parsed = StreamFacts::parse(init).map(|f| f.transfer);
    let Some(at) = init.windows(4).position(|w| w == b"colr") else {
        return format!("no colr box. The parser says transfer {parsed:?}");
    };
    let word = |o: usize| u16::from_be_bytes([init[at + o], init[at + o + 1]]);
    format!(
        "colr box type {}, primaries {}, transfer {}, matrix {}. The parser says transfer {parsed:?}",
        String::from_utf8_lossy(&init[at + 4..at + 8]),
        word(8),
        word(10),
        word(12)
    )
}

fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The listed length of each segment, from the playlist's text as a player reads it.
fn listed(playlist: &str) -> Vec<f64> {
    playlist
        .lines()
        .filter_map(|l| l.strip_prefix("#EXTINF:"))
        .map(|l| l.trim_end_matches(',').parse().unwrap())
        .collect()
}

async fn sound_of(
    tools: &FfmpegTools,
    init: &[u8],
    segment: &[u8],
    work: &Path,
) -> (u32, f64, f64) {
    let file = work.join("sound-probe.mp4");
    std::fs::write(&file, [init, segment].concat()).unwrap();
    let probe = capture_for(
        &tools.ffprobe,
        [
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "packet=pts_time",
            "-of",
            "csv=p=0",
            &file.to_string_lossy(),
        ],
        Duration::from_secs(60),
    )
    .await
    .unwrap();
    let _ = std::fs::remove_file(&file);
    let times: Vec<f64> = probe
        .stdout
        .lines()
        .filter_map(|l| l.trim_end_matches(',').parse().ok())
        .collect();
    (
        times.len() as u32,
        times.first().copied().unwrap_or(0.0),
        times.last().copied().unwrap_or(0.0),
    )
}

async fn check(args: Args) {
    let tools = FfmpegTools::beside(&args.ffmpeg);
    let work = Path::new(&args.work);
    std::fs::create_dir_all(work).unwrap();
    let mut faults: Vec<String> = vec![];
    let lie = std::env::var("MP_DV_CHECK_LIE").unwrap_or_default();
    let film = Path::new(&args.film);
    let (job, rate) = job_for(&tools, &args).await;
    let stream = job.video_stream;

    // The index: first without the cache, and then with it.
    let cache = work.join("sessions/keyframes");
    let started = Instant::now();
    let (index, _) = load_index(film, stream, Some(&cache)).unwrap();
    let first_index = started.elapsed().as_secs_f64();
    let started = Instant::now();
    let (again, origin) = load_index(film, stream, Some(&cache)).unwrap();
    println!(
        "index: {:?}, {} keyframes, {:.2} s to read, {:.3} s from the cache ({origin:?}), film ends {} ms",
        index.source,
        index.keyframes.len(),
        first_index,
        started.elapsed().as_secs_f64(),
        index.end_ms
    );
    if again.keyframes != index.keyframes {
        faults.push("index: the cached copy differs".into());
    }
    let mut kinds = std::collections::BTreeMap::new();
    for k in &index.keyframes {
        *kinds.entry((k.nal_type, k.rasl, k.radl)).or_insert(0u32) += 1;
    }
    println!("index: (HEVC type, RASL frames, RADL frames) counts {kinds:?}");
    if args.scan {
        let started = Instant::now();
        let scanned = scan_file(film, stream).unwrap();
        println!(
            "scan: {} keyframes in {:.1} s, same as the cue list: {}",
            scanned.keyframes.len(),
            started.elapsed().as_secs_f64(),
            scanned.keyframes == index.keyframes && scanned.end_ms == index.end_ms
        );
        if scanned.keyframes != index.keyframes {
            faults.push(format!(
                "index: the scan found {} keyframes and the cue list {}",
                scanned.keyframes.len(),
                index.keyframes.len()
            ));
        }
        if scanned.end_ms != index.end_ms {
            faults.push(format!(
                "index: the scan ends at {} ms and the cue list at {}",
                scanned.end_ms, index.end_ms
            ));
        }
    }

    // The whole session, over HTTP.
    let config = DvSessionConfig {
        boundaries: boundaries(&args.cut),
        independent: claim(&args.claim),
        preroll_ms: args.run_up,
        ..DvSessionConfig::default()
    };
    let manager = manager(&tools, work, config);
    let app = mp_transcode::http::router(manager.clone());
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let started = Instant::now();
    let session: Arc<DvSession> = manager.start_dv(job.clone(), rate, 0).await.unwrap();
    let base = format!("/{}", session.id());
    let (status, master) = http_get(addr, &format!("{base}/master.m3u8")).await;
    let master_ms = started.elapsed().as_secs_f64() * 1000.0;
    let master = String::from_utf8_lossy(&master).into_owned();
    println!("master ({status}, {master_ms:.0} ms):\n{master}");
    if status != 200 {
        faults.push(format!("master: status {status}"));
    }
    for field in [
        "CODECS=\"hvc1.",
        "SUPPLEMENTAL-CODECS=\"dvh1.08.",
        "VIDEO-RANGE=PQ",
        "RESOLUTION=",
        "FRAME-RATE=",
        "BANDWIDTH=",
    ] {
        if !master.contains(field) {
            faults.push(format!("master: there's no {field}"));
        }
    }
    let (status, playlist) = http_get(addr, &format!("{base}/media.m3u8")).await;
    let playlist = String::from_utf8_lossy(&playlist).into_owned();
    if status != 200 {
        faults.push(format!("playlist: status {status}"));
    }
    let mut lengths = listed(&playlist);
    let total = lengths.len();
    println!(
        "playlist: {total} segments, {:.1} s in all, longest {:.3} s, says independent: {}",
        lengths.iter().sum::<f64>(),
        lengths.iter().copied().fold(0.0, f64::max),
        playlist.contains("#EXT-X-INDEPENDENT-SEGMENTS")
    );
    if lie == "listed" {
        println!("listing a wrong length on purpose. This run must report faults.");
        lengths[1] += 0.25;
    }
    let (status, init_bytes) = http_get(addr, &format!("{base}/init.mp4")).await;
    if status != 200 {
        faults.push(format!("init: status {status}"));
    }
    let info = Init::parse(&init_bytes).unwrap();
    let ms = |t: i64| (info.seconds(t) * 1000.0).round() as i64;
    println!("init: {}", colour_box(&init_bytes));

    // A stretch from the start, in order, as a player plays it: listed lengths against what came.
    let sequential = 40usize.min(total);
    let mut output = Walker::default();
    let one_segment = work.join("one-segment.mp4");
    let mut first_times = vec![];
    let mut earliest_times = vec![];
    let mut frames_seen = 0usize;
    for n in 0..=sequential.min(total - 1) {
        let started = Instant::now();
        let (status, bytes) = http_get(addr, &format!("{base}/seg/{n:05}.m4s")).await;
        if status != 200 {
            faults.push(format!("segment {n}: status {status}"));
            break;
        }
        std::fs::write(
            &one_segment,
            [init_bytes.as_slice(), bytes.as_slice()].concat(),
        )
        .unwrap();
        output.walk(&tools, &one_segment, &[]).await;
        let frames = segment_frames(&info, &bytes).unwrap();
        frames_seen += frames.len();
        // The first frame stored is the keyframe. Lengths are listed from keyframe to keyframe.
        first_times.push(ms(frames[0].pts));
        earliest_times.push(frames.iter().map(|f| ms(f.pts)).min().unwrap());
        if n == 0 {
            println!(
                "first segment: {:.0} ms, {} frames, first shows at {} ms",
                started.elapsed().as_secs_f64() * 1000.0,
                frames.len(),
                first_times[0]
            );
        }
    }
    for (n, w) in first_times.windows(2).enumerate() {
        let real = (w[1] - w[0]) as f64 / 1000.0;
        if (real - lengths[n]).abs() > 0.0011 {
            faults.push(format!(
                "playlist: segment {n} is listed at {:.3} s and runs {real:.3} s",
                lengths[n]
            ));
        }
    }
    for (n, earliest) in earliest_times.iter().enumerate() {
        let listed = session.plan().segments[n].earliest_ms;
        if *earliest != listed {
            faults.push(format!(
                "index: segment {n} should show from {listed} ms, and shows from {earliest} ms"
            ));
        }
    }
    println!(
        "checked {} listed lengths against {frames_seen} frames written",
        first_times.len() - 1
    );
    let _ = std::fs::remove_file(&one_segment);

    // Those frames against the source's, each one: picture slices by hash, and metadata against the
    // library's conversion of the source's. What a right conversion gives, whatever this run was told.
    let mut source = Walker::default();
    source.skip_opening_rasl = true;
    source.stop_after = Some(frames_seen as u64);
    source.convert = Some(Options::default());
    source.walk(&tools, film, &[]).await;
    let source = source.finish();
    let output = output.finish();
    faults.extend(frame_faults(&source.per_frame, &output.per_frame));
    if source.rpu_sha256 != output.rpu_sha256 {
        faults.push(format!(
            "rpu: {} frames from the source and {} written, or they differ",
            source.rpu_sha256.len(),
            output.rpu_sha256.len()
        ));
    }
    if output.enhancement != 0 {
        faults.push(format!(
            "enhancement layer: {} NAL units left",
            output.enhancement
        ));
    }
    println!(
        "first stretch against the source: {} frames, {} slices, {} RPUs, {} left out by rule",
        output.per_frame.len(),
        output.slice_count,
        output.rpu_sha256.len(),
        source.skipped.len()
    );

    // Jumps to scattered places. Each is a new run, timed, and then one more run from a little before
    // gets to make the same segments, for comparing bytes.
    let picks: Vec<usize> = (0..24)
        .map(|i| (total as f64 * (0.03 + 0.04 * f64::from(i))) as usize)
        .collect();
    let mut seek_ms = vec![];
    let mut made: Vec<(usize, String)> = vec![];
    for &n in &picks {
        let started = Instant::now();
        let (status, bytes) = http_get(addr, &format!("{base}/seg/{n:05}.m4s")).await;
        let took = started.elapsed().as_secs_f64() * 1000.0;
        seek_ms.push(took);
        if status != 200 {
            faults.push(format!("jump to {n}: status {status}"));
            continue;
        }
        let frames = segment_frames(&info, &bytes).unwrap();
        let listed = session.plan().segments[n];
        let first = ms(frames[0].pts);
        if first != listed.key_ms {
            faults.push(format!(
                "jump to {n}: listed from keyframe {} ms, and it opens at {first} ms",
                listed.key_ms
            ));
        }
        let (count, from, to) = sound_of(&tools, &init_bytes, &bytes, work).await;
        let sound_wanted = !matches!(job.audio, AudioStep::None);
        println!(
            "jump to {n} (RASL {}): {took:.0} ms, {} frames, sound frames {count}, sound {from:.3}..{to:.3} s, picture from {:.3} s",
            listed.rasl,
            frames.len(),
            first as f64 / 1000.0
        );
        if sound_wanted && count == 0 {
            faults.push(format!("jump to {n}: no sound in the segment"));
        }
        made.push((n, hash(&bytes)));
    }
    seek_ms.sort_by(f64::total_cmp);
    println!(
        "seek times over HTTP on this machine: median {:.0} ms, worst {:.0} ms, of {} jumps",
        seek_ms[seek_ms.len() / 2],
        seek_ms[seek_ms.len() - 1],
        seek_ms.len()
    );

    // Those same segments again, from a second session that reaches them partway through a run.
    let other: Arc<DvSession> = manager.start_dv(job.clone(), rate, 0).await.unwrap();
    let other_base = format!("/{}", other.id());
    let mut same = 0;
    for (n, want) in &made {
        for from in n.saturating_sub(3)..*n {
            let _ = http_get(addr, &format!("{other_base}/seg/{from:05}.m4s")).await;
        }
        let (_, bytes) = http_get(addr, &format!("{other_base}/seg/{n:05}.m4s")).await;
        let got = hash(&bytes);
        let copied = !matches!(job.audio, AudioStep::Encode { .. });
        if &got == want {
            same += 1;
        } else if copied {
            faults.push(format!("identity: segment {n} differs between runs"));
        }
    }
    println!(
        "identity: {same} of {} segments the same bytes from two runs",
        made.len()
    );
    let (_, other_init) = http_get(addr, &format!("{other_base}/init.mp4")).await;
    if other_init != init_bytes {
        faults.push("identity: the init segment differs between sessions".into());
    }

    // The whole film in order, from one run, as a player that never seeks sees it. Each jump above
    // gets compared with this too, so a segment from a run's start is held against one from far into
    // a run that began at the film's start.
    if args.whole {
        let started = Instant::now();
        let long: Arc<DvSession> = manager.start_dv(job.clone(), rate, 0).await.unwrap();
        let long_base = format!("/{}", long.id());
        let (mut frames_total, mut bad_lengths, mut same_as_jump) = (0u64, 0u32, 0u32);
        let mut key_times: Vec<i64> = vec![];
        let mut last_end = 0;
        // Every frame against the source, as it arrives. It holds one segment at a time.
        let mut comparison = FilmComparison::new(SourceFrames::open(&tools, Path::new(&args.film)));
        let whole_scratch = work.join("whole-segment.mp4");
        for n in 0..total {
            let (status, bytes) = http_get(addr, &format!("{long_base}/seg/{n:05}.m4s")).await;
            if status != 200 {
                faults.push(format!("whole film: segment {n}: status {status}"));
                break;
            }
            comparison
                .segment(segment_nals(&tools, &init_bytes, &bytes, &whole_scratch).await)
                .await;
            if n % (total / 4).max(1) == 0 {
                println!(
                    "memory at segment {n} of {total}: {} MB",
                    rss_mb(std::process::id()).unwrap_or(0)
                );
            }
            let frames = segment_frames(&info, &bytes).unwrap();
            frames_total += frames.len() as u64;
            key_times.push(ms(frames[0].pts));
            last_end = frames.iter().map(|f| ms(f.pts + f.duration)).max().unwrap();
            let listed_at = long.plan().segments[n];
            let earliest = frames.iter().map(|f| ms(f.pts)).min().unwrap();
            if earliest != listed_at.earliest_ms || ms(frames[0].pts) != listed_at.key_ms {
                faults.push(format!(
                    "whole film: segment {n} opens {} and shows from {earliest}, listed {listed_at:?}",
                    ms(frames[0].pts)
                ));
            }
            if let Some((_, want)) = made.iter().find(|m| m.0 == n) {
                let copied = !matches!(job.audio, AudioStep::Encode { .. });
                if &hash(&bytes) == want {
                    same_as_jump += 1;
                } else if copied {
                    faults.push(format!(
                        "identity: segment {n} from the film's start differs from a jump to it"
                    ));
                }
            }
        }
        for (n, w) in key_times.windows(2).enumerate() {
            if ((w[1] - w[0]) as f64 / 1000.0 - lengths[n]).abs() > 0.0011 {
                bad_lengths += 1;
            }
        }
        if bad_lengths > 0 {
            faults.push(format!(
                "whole film: {bad_lengths} listed lengths are wrong"
            ));
        }
        let listed_end = long.plan().end_ms;
        println!(
            "whole film: {total} segments, {frames_total} frames in {:.0} s, {bad_lengths} wrong lengths, last frame ends {last_end} ms against {listed_end} listed, {same_as_jump} of {} jumps the same bytes as this run",
            started.elapsed().as_secs_f64(),
            made.len()
        );
        if (last_end - listed_end).abs() > 100 {
            faults.push("whole film: it doesn't end where it's listed to".into());
        }
        let _ = std::fs::remove_file(&whole_scratch);
        let film_compared = comparison.finish().await;
        println!(
            "whole film against the source: {} frames compared, {} differ, {} left out by rule",
            film_compared.frames,
            film_compared.differing,
            film_compared.source.left_out()
        );
        if film_compared.frames != frames_total {
            faults.push(format!(
                "whole film: {frames_total} frames written and {} compared",
                film_compared.frames
            ));
        }
        for fault in &film_compared.faults {
            faults.push(format!("whole film: {fault}"));
        }
        let packet_list = video_packets(&tools, film, &[]).await;
        if std::env::var("MP_DV_CHECK_WRONG").is_ok_and(|w| w == "picture-mid-film") {
            let key = mid_film_key(&index);
            let at = packet_list.iter().position(|p| p.pts_ms == key).unwrap();
            println!(
                "the fault was put on the keyframe at {key} ms: frame {} of those written",
                at - usize::from(index.keyframes[0].rasl)
            );
        }
        let packets = packet_list.len() as u64;
        let dropped = u64::from(index.keyframes[0].rasl);
        println!("source: {packets} frames, {dropped} left out by rule");
        if packets != frames_total + dropped {
            faults.push(format!(
                "whole film: {packets} frames in the source, {dropped} left out, {frames_total} written"
            ));
        }
        println!(
            "that run compared {:?}, and its stats {:?}",
            long.compared(),
            long.stats()
        );
    }

    println!(
        "this session: {} runs, compared {:?}. The other: {} runs, compared {:?}",
        session.runs_started(),
        session.compared(),
        other.runs_started(),
        other.compared()
    );
    if session.differences() + other.differences() > 0
        && !matches!(job.audio, AudioStep::Encode { .. })
    {
        faults.push("identity: a run made a segment differently".into());
    }
    server.abort();
    manager.stop_all().await;
    let _ = std::fs::remove_dir_all(work.join("sessions"));
    for fault in &faults {
        println!("  FAULT {fault}");
    }
    if !faults.is_empty() {
        println!("FAILED: {} faults", faults.len());
        std::process::exit(1);
    }
    println!("PASSED: every check");
}

#[tokio::main]
async fn main() {
    let (mode, args) = parse_args();
    match mode.as_str() {
        "check" => check(args).await,
        "serve" => serve(args).await,
        other => panic!("don't know {other}"),
    }
}
