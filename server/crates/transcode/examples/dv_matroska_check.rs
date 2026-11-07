//! Runs the Matroska stream (SRV-264) over HTTP on a real profile 7 film, and checks it. Read only: it
//! never writes to the film, never prints its name, and never looks at a picture. No frame is saved, and
//! nothing's kept in its work folder when it ends.
//!
//!   dv_matroska_check check <ffmpeg> <film> <empty work folder> [--whole] [--seeks N] [--frames N]
//!                           [--real-reader <an ffmpeg with network, or none>]
//!   dv_matroska_check serve <ffmpeg> <film> <empty work folder>
//!
//! `check` starts `serve` as its own process, so what it measures is that process and its reader. With
//! `--whole` it reads the whole film from the HTTP stream, and holds every frame and TrueHD packet to the
//! source, which it reads directly with `tests/support/mkv_read.rs`, not through FFmpeg. It then seeks, and
//! does the same for a stretch after each seek. It exits with status 1 and lists faults if anything's wrong.
//!
//! `MP_DV_CHECK_WRONG=picture-mid-film` flips one bit of the keyframe halfway through the film, and
//! `sound-mid-film` one bit of the sound packets at that time. Only `--whole` can reach them. Each must
//! then fail, at the packet this check works out from the source before it's reached.
//!
//! `check` needs `ps` and `pgrep` to measure memory and to see a reader has gone. Without them those would
//! read as nothing running, which looks like a pass, so it refuses to run anywhere but Unix.

#[path = "../tests/support/mod.rs"]
mod support;

use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use core_mediainfo::AudioCodec;
use mp_dovi::index::KeyframeIndex;
use mp_dovi::{Mutant, Options};
use mp_transcode::FfmpegTools;
use mp_transcode::dv_index::load_index;
use mp_transcode::dv_remux::DvJob;
use mp_transcode::pipeline::{AudioStep, probe_source};
use mp_transcode::session::{SessionConfig, SessionManager};
use support::mkv_read::{
    Comparison, HttpStream, MkvReader, Opening, SourceStream, compare_stream, layout_faults,
};

/// One second, the ticket's limit for a seek.
const SEEK_LIMIT_MS: f64 = 1000.0;

struct Args {
    ffmpeg: String,
    film: String,
    work: String,
    whole: bool,
    seeks: usize,
    frames: u64,
    real_reader: Option<String>,
}

fn parse_args() -> (String, Args) {
    let all: Vec<String> = std::env::args().skip(1).collect();
    if all.len() < 4 {
        eprintln!("usage: dv_matroska_check check|serve <ffmpeg> <film> <work folder> [options]");
        std::process::exit(2);
    }
    let mut args = Args {
        ffmpeg: all[1].clone(),
        film: all[2].clone(),
        work: all[3].clone(),
        whole: false,
        seeks: 24,
        frames: 96,
        real_reader: None,
    };
    let mut rest = all[4..].iter();
    while let Some(flag) = rest.next() {
        match flag.as_str() {
            "--whole" => args.whole = true,
            "--seeks" => args.seeks = rest.next().expect("--seeks what?").parse().unwrap(),
            "--frames" => args.frames = rest.next().expect("--frames what?").parse().unwrap(),
            "--real-reader" => {
                let tool = rest.next().expect("--real-reader what?");
                args.real_reader = (tool != "none").then(|| tool.clone());
            }
            other => panic!("don't know {other}"),
        }
    }
    (all[0].clone(), args)
}

fn mid_film_key(index: &KeyframeIndex) -> i64 {
    index.keyframes[index.keyframes.len() / 2].pts_ms
}

fn wrong() -> String {
    std::env::var("MP_DV_CHECK_WRONG").unwrap_or_default()
}

fn options_for(index: &KeyframeIndex) -> Options {
    let ms = mid_film_key(index);
    let mutant = match wrong().as_str() {
        "" => return Options::default(),
        "picture-mid-film" => Mutant::FlipPictureBitAt { ms },
        "sound-mid-film" => Mutant::FlipOtherTrackBitAt { ms },
        other => panic!("MP_DV_CHECK_WRONG doesn't know {other}"),
    };
    println!("server: converting wrongly on purpose: {mutant:?}");
    Options::default().with_mutant(mutant)
}

async fn serve(args: Args) {
    let tools = FfmpegTools::beside(&args.ffmpeg);
    let work = PathBuf::from(&args.work);
    let film = Path::new(&args.film);
    let (media, _) = probe_source(&tools, film).await.unwrap();
    let track = media.main_video().expect("no video track");
    let sound = media
        .audio
        .iter()
        .find(|a| a.codec == AudioCodec::TrueHd)
        .expect("this film has no TrueHD");
    let manager = Arc::new(SessionManager::new(
        tools.clone(),
        work.join("sessions"),
        SessionConfig::default(),
    ));
    let (index, _) = load_index(film, track.index, Some(&work.join("sessions/keyframes"))).unwrap();
    let job = DvJob {
        source: film.to_owned(),
        video_stream: track.index,
        audio: AudioStep::Copy {
            stream: sound.index,
        },
        options: options_for(&index),
    };
    let session = manager.start_dv_matroska(job, 0).await.unwrap();
    let app = mp_transcode::http::router(manager.clone());
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    println!("READY {addr} {}", session.id());
    let _ = std::io::stdout().flush();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let waiting = tokio::task::spawn_blocking(|| {
        let mut sink = Vec::new();
        let _ = std::io::stdin().read_to_end(&mut sink);
    });
    let _ = waiting.await;
    server.abort();
    manager.stop_all().await;
    let _ = std::fs::remove_dir_all(work.join("sessions"));
}

fn rss_kb(pid: u32) -> u64 {
    let Ok(out) = Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
    else {
        return 0;
    };
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .unwrap_or(0)
}

fn children_of(pid: u32) -> Vec<u32> {
    let Ok(out) = Command::new("pgrep")
        .args(["-P", &pid.to_string()])
        .output()
    else {
        return vec![];
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .collect()
}

struct Peaks {
    server_kb: AtomicU64,
    reader_kb: AtomicU64,
    samples: AtomicU64,
    stop: AtomicBool,
}

/// A bare reader, for finding the source's layout.
fn source_tracks(film: &Path) -> (u64, u64, usize) {
    let file = std::fs::File::open(film).unwrap();
    let mut reader = MkvReader::new(BufReader::with_capacity(1024 * 1024, file));
    let _ = reader.next_block().unwrap();
    let video = reader
        .track_with_codec("V_MPEGH/ISO/HEVC")
        .expect("no HEVC");
    let sound = reader.track_with_codec("A_TRUEHD").expect("no TrueHD");
    let private = &reader
        .layout
        .tracks
        .iter()
        .find(|t| t.number == video)
        .unwrap()
        .private;
    (video, sound, usize::from(private[21] & 3) + 1)
}

/// Where the cluster holding this file position starts. Looks back for a Cluster ID that's followed by a
/// length and a cluster's Timestamp, so four matching bytes inside a picture aren't enough.
fn cluster_before(file: &mut std::fs::File, position: u64) -> u64 {
    const WINDOW: u64 = 64 * 1024 * 1024;
    let from = position.saturating_sub(WINDOW);
    file.seek(SeekFrom::Start(from)).unwrap();
    let mut bytes = vec![0u8; (position - from) as usize];
    file.read_exact(&mut bytes).unwrap();
    let mut at = bytes.len().saturating_sub(16);
    loop {
        if bytes[at..].starts_with(&[0x1f, 0x43, 0xb6, 0x75]) {
            let width = bytes[at + 4].leading_zeros() as usize + 1;
            if bytes.get(at + 4 + width) == Some(&0xe7) {
                return from + at as u64;
            }
        }
        assert!(at > 0, "no cluster in the window before {position}");
        at -= 1;
    }
}

/// Notes when the first byte comes.
struct Timed<R> {
    inner: R,
    first: Option<Instant>,
}

impl<R: Read> Read for Timed<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 && self.first.is_none() {
            self.first = Some(Instant::now());
        }
        Ok(n)
    }
}

fn get(addr: &str, path: &str, extra: &[&str]) -> HttpStream {
    HttpStream::request(addr.parse().unwrap(), "GET", path, extra).unwrap()
}

fn report_comparison(name: &str, c: &Comparison, seconds: f64) {
    println!(
        "{name}: video {} compared, {} differ. TrueHD {} compared, {} differ. {:.0} s",
        c.video.compared, c.video.differing, c.sound.compared, c.sound.differing, seconds
    );
}

fn whole_film(
    args: &Args,
    addr: &str,
    base: &str,
    index: &KeyframeIndex,
    tracks: (u64, u64, usize),
    faults: &mut Vec<String>,
) {
    let film = Path::new(&args.film);
    let started = Instant::now();
    let stream = get(addr, &format!("{base}/stream.mkv"), &[]);
    if stream.status != 200 {
        faults.push(format!("whole film: status {}", stream.status));
        return;
    }
    let mut out = MkvReader::new(stream);
    let file = std::fs::File::open(film).unwrap();
    let mut source = SourceStream::new(
        MkvReader::new(BufReader::with_capacity(8 * 1024 * 1024, file)),
        tracks.0,
        Some(tracks.1),
        tracks.2,
        Opening::FilmStart,
    );
    let mid = mid_film_key(index);
    match wrong().as_str() {
        "picture-mid-film" => source.watch_frame_ms = Some(mid),
        "sound-mid-film" => source.watch_sound_ms = Some(mid),
        _ => {}
    }
    let c = compare_stream(&mut out, &mut source, None, |_| {});
    let seconds = started.elapsed().as_secs_f64();
    report_comparison("whole film over HTTP", &c, seconds);
    println!(
        "whole film: left out by rule: {} RASL frames, 0 TrueHD packets. {} source frames read. {} frames lost a discardable flag (only the flag). {} random access frames gained a keyframe flag the source lacks",
        source.rasl_left_out, source.video_frames_read, c.discardable_flags_lost, c.key_flags_added
    );
    println!(
        "whole film: TrueHD blocks holding exactly one access unit: source {} of {}, output {} of {}",
        source.sound_one_unit,
        source.sound_one_unit + source.sound_other,
        c.out_one_unit,
        c.out_one_unit + c.out_other
    );
    println!(
        "whole film: first picture {:?} ms, first sound {:?} ms, first major sync {:?} ms",
        c.first_video_ms, c.first_sound_ms, c.first_major_sync_ms
    );
    println!(
        "whole film: clusters going back in time: {}",
        out.layout.cluster_times_backwards
    );
    let response = out.inner();
    println!(
        "whole film: final chunk {}, cut short {}, {} blocks backwards in sound, {} in keyframes",
        response.ended_whole, response.cut_short, c.sound_backwards, c.keyframes_backwards
    );
    if !response.ended_whole {
        faults.push("whole film: the response didn't end with a final chunk".into());
    }
    for fault in layout_faults(&out.layout) {
        faults.push(format!("whole film: {fault}"));
    }
    println!(
        "whole film: header: Segment length known {}, Duration {}, DURATION tag {}, top-level elements {:x?}",
        out.layout.segment_size_known,
        out.layout.info_has_duration,
        out.layout.tags_say_duration,
        out.layout.top_level
    );
    let video = out.layout.tracks.iter().find(|t| t.kind == 1).unwrap();
    println!(
        "whole film: video track's block mappings {:?}",
        video.mappings
    );
    if let Some(n) = source.watched_frame_number {
        println!(
            "the fault was put on the keyframe at {mid} ms: predicted frame {n} of those written"
        );
    }
    if let Some(n) = source.watched_sound_number {
        println!("the fault was put on sound at {mid} ms: predicted packet {n} of those written");
    }
    for fault in c.faults {
        faults.push(format!("whole film: {fault}"));
    }
}

struct SeekResult {
    first_byte_ms: f64,
    first_frame_ms: f64,
}

#[allow(clippy::too_many_arguments)]
fn one_seek(
    args: &Args,
    addr: &str,
    base: &str,
    index: &KeyframeIndex,
    tracks: (u64, u64, usize),
    at_ms: i64,
    number: usize,
    faults: &mut Vec<String>,
) -> Option<SeekResult> {
    let keys = &index.keyframes;
    let at = keys
        .partition_point(|k| k.pts_ms <= at_ms)
        .saturating_sub(1);
    let key = keys[at];
    assert!(at >= 2, "a seek this early has no run-up to test");
    let mut file = std::fs::File::open(&args.film).unwrap();
    let from = cluster_before(&mut file, keys[at - 2].position);
    file.seek(SeekFrom::Start(from)).unwrap();
    let mut source = SourceStream::new(
        MkvReader::from_cluster(BufReader::with_capacity(4 * 1024 * 1024, file)),
        tracks.0,
        Some(tracks.1),
        tracks.2,
        Opening::Keyframe {
            key_ms: key.pts_ms,
            sound_from_ms: key.earliest_decodable_ms,
        },
    );
    let started = Instant::now();
    let response = get(addr, &format!("{base}/stream.mkv?start_ms={at_ms}"), &[]);
    let headers_ms = started.elapsed().as_secs_f64() * 1000.0;
    if response.status != 200 {
        faults.push(format!("seek {number}: status {}", response.status));
        return None;
    }
    let said_start = response.header("x-stream-start-ms").map(str::to_owned);
    let mut out = MkvReader::new(Timed {
        inner: response,
        first: None,
    });
    let mut first_frame = None;
    let mut video_track = None;
    let c = {
        let mut watch = |block: &support::mkv_read::Block| {
            // The first video block is the first one from the lowest track number: FFmpeg writes video first.
            let video = *video_track.get_or_insert(1);
            if block.track == video && first_frame.is_none() {
                first_frame = Some(Instant::now());
            }
        };
        compare_stream(&mut out, &mut source, Some(args.frames), &mut watch)
    };
    let first_byte = out.inner().first.unwrap_or(started);
    let first_byte_ms = (first_byte - started).as_secs_f64() * 1000.0;
    let first_frame_ms = first_frame.map_or(f64::MAX, |t| (t - started).as_secs_f64() * 1000.0);
    let picture = c.first_video_ms.unwrap_or(i64::MIN);
    let sound = c.first_sound_ms.unwrap_or(i64::MIN);
    let major = c.first_major_sync_ms.unwrap_or(i64::MIN);
    println!(
        "seek {number}: asked {at_ms} ms, keyframe {} ms, RASL {} (left out {}), head {headers_ms:.0} ms, first byte {first_byte_ms:.0} ms, first frame {first_frame_ms:.0} ms, sound {} ms from picture, major sync {} ms from picture, video {}/{} differ, TrueHD {}/{} differ, run-up left out {} frames {} packets",
        key.pts_ms,
        key.rasl,
        source.rasl_left_out,
        sound - key.earliest_decodable_ms,
        major - key.earliest_decodable_ms,
        c.video.differing,
        c.video.compared,
        c.sound.differing,
        c.sound.compared,
        source.video_before_opening,
        source.sound_before_opening,
    );
    if picture != key.pts_ms {
        faults.push(format!(
            "seek {number}: opened at {picture} ms, and the keyframe is {} ms",
            key.pts_ms
        ));
    }
    if said_start != Some(key.earliest_decodable_ms.to_string()) {
        faults.push(format!("seek {number}: the header says {said_start:?}"));
    }
    if !(0..=2).contains(&(sound - key.earliest_decodable_ms)) {
        faults.push(format!(
            "seek {number}: sound starts {} ms from the first picture",
            sound - key.earliest_decodable_ms
        ));
    }
    if u64::from(key.rasl) != source.rasl_left_out {
        faults.push(format!(
            "seek {number}: the index says {} RASL frames, and the source had {}",
            key.rasl, source.rasl_left_out
        ));
    }
    if !source.saw_sound_before_opening {
        faults.push(format!(
            "seek {number}: the source's window started too late"
        ));
    }
    for fault in layout_faults(&out.layout) {
        faults.push(format!("seek {number}: {fault}"));
    }
    for fault in c.faults {
        faults.push(format!("seek {number}: {fault}"));
    }
    Some(SeekResult {
        first_byte_ms,
        first_frame_ms,
    })
}

fn median_and_worst(mut values: Vec<f64>) -> (f64, f64) {
    values.sort_by(f64::total_cmp);
    (values[values.len() / 2], values[values.len() - 1])
}

fn http_behaviour(addr: &str, base: &str, server: u32, faults: &mut Vec<String>) {
    let path = format!("{base}/stream.mkv");
    let parsed = addr.parse().unwrap();
    let head = HttpStream::request(parsed, "HEAD", &path, &[]).unwrap();
    println!(
        "HEAD: {}, accept-ranges {:?}, readers running after it: {}",
        head.status,
        head.header("accept-ranges"),
        children_of(server).len()
    );
    if head.status != 200 {
        faults.push(format!("HEAD: status {}", head.status));
    }
    let ranged = get(addr, &path, &["Range: bytes=1000-"]);
    println!("Range bytes=1000-: {}", ranged.status);
    if ranged.status != 416 {
        faults.push(format!("Range: status {}", ranged.status));
    }
    // Hanging up partway leaves nothing.
    let mut stream = get(addr, &path, &["Range: bytes=0-"]);
    let mut buf = vec![0u8; 4 * 1024 * 1024];
    let _ = stream.read(&mut buf).unwrap();
    let running = children_of(server).len();
    let hung_up = Instant::now();
    drop(stream);
    while !children_of(server).is_empty() && hung_up.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let left = children_of(server).len();
    println!(
        "hanging up: {running} reader running before, {left} after, gone in {} ms",
        hung_up.elapsed().as_millis()
    );
    if left != 0 {
        faults.push("hanging up: a reader was left running".into());
    }
    let (status, _) = HttpStream::request(parsed, "GET", &format!("{base}/stream/status"), &[])
        .map(|s| (s.status, s.body().0))
        .unwrap();
    if status != 200 {
        faults.push(format!("status route: {status}"));
    }
}

/// A player other than ours, reading the live stream. Decoding to nothing: no frame is saved or viewed.
fn real_reader(
    reader: &str,
    lgpl: &str,
    addr: &str,
    base: &str,
    key_ms: i64,
    faults: &mut Vec<String>,
) {
    let tail = ["-map", "0:v", "-map", "0:a", "-t", "20", "-f", "null", "-"];
    for (name, url) in [
        ("from the start", format!("http://{addr}{base}/stream.mkv")),
        (
            "from a seek",
            format!("http://{addr}{base}/stream.mkv?start_ms={key_ms}"),
        ),
    ] {
        let started = Instant::now();
        let run = Command::new(reader)
            .args([
                "-hide_banner",
                "-nostdin",
                "-v",
                "error",
                "-progress",
                "pipe:1",
            ])
            .args(["-i", &url])
            .args(tail)
            .output()
            .unwrap();
        let progress = String::from_utf8_lossy(&run.stdout);
        let last = |key: &str| {
            progress
                .lines()
                .rev()
                .find_map(|l| l.strip_prefix(key))
                .unwrap_or("?")
                .to_owned()
        };
        let said = String::from_utf8_lossy(&run.stderr);
        println!(
            "real reader, over HTTP, {name}: exit {:?}, {} error lines, frames decoded {}, out_time {}, {:.0} s",
            run.status.code(),
            said.lines().count(),
            last("frame="),
            last("out_time="),
            started.elapsed().as_secs_f64()
        );
        for line in said.lines().take(3) {
            println!("  it said: {line}");
        }
        if !run.status.success() {
            faults.push(format!("real reader, {name}: it failed"));
        }
    }
    let probe = Command::new(Path::new(reader).with_file_name("ffprobe"))
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_name,channels:stream_side_data=dv_profile,dv_bl_signal_compatibility_id,el_present_flag",
            "-of",
            "compact=p=0",
            &format!("http://{addr}{base}/stream.mkv"),
        ])
        .output()
        .unwrap();
    println!(
        "real reader's ffprobe, over HTTP: {}",
        String::from_utf8_lossy(&probe.stdout).trim()
    );

    // Our LGPL build has no network, so the same stream goes to it down a pipe.
    let mut stream = get(addr, &format!("{base}/stream.mkv?start_ms={key_ms}"), &[]);
    let mut decoder = Command::new(lgpl)
        .args([
            "-hide_banner",
            "-nostdin",
            "-v",
            "error",
            "-progress",
            "pipe:1",
        ])
        .args(["-f", "matroska", "-i", "pipe:0"])
        .args(tail)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = decoder.stdin.take().unwrap();
    let feeder = std::thread::spawn(move || {
        let mut buf = vec![0u8; 1024 * 1024];
        while let Ok(n) = stream.read(&mut buf) {
            if n == 0 || pipe.write_all(&buf[..n]).is_err() {
                break;
            }
        }
    });
    let run = decoder.wait_with_output().unwrap();
    let _ = feeder.join();
    let progress = String::from_utf8_lossy(&run.stdout);
    let frames = progress
        .lines()
        .rev()
        .find_map(|l| l.strip_prefix("frame="))
        .unwrap_or("?");
    let said = String::from_utf8_lossy(&run.stderr);
    println!(
        "LGPL FFmpeg, down a pipe, from a seek: exit {:?}, {} error lines, frames decoded {frames}",
        run.status.code(),
        said.lines().count()
    );
    for line in said.lines().take(3) {
        println!("  it said: {line}");
    }
    if !run.status.success() {
        faults.push("LGPL FFmpeg: it failed".into());
    }
}

async fn check(args: Args) {
    if !cfg!(unix) {
        eprintln!("this check needs ps and pgrep, so it only runs on Unix. Nothing was checked.");
        std::process::exit(2);
    }
    let film = PathBuf::from(&args.film);
    std::fs::create_dir_all(&args.work).unwrap();
    let tools = FfmpegTools::beside(&args.ffmpeg);
    let (media, _) = probe_source(&tools, &film).await.unwrap();
    let stream = media.main_video().expect("no video track").index;
    let started = Instant::now();
    let (index, _) = load_index(&film, stream, None).unwrap();
    println!(
        "index: {:?}, {} keyframes in {:.2} s, film ends {} ms",
        index.source,
        index.keyframes.len(),
        started.elapsed().as_secs_f64(),
        index.end_ms
    );
    let tracks = source_tracks(&film);
    println!(
        "source: track {} is the picture, track {} is TrueHD, NAL lengths {} bytes",
        tracks.0, tracks.1, tracks.2
    );

    // The server, in its own process.
    let mut server = Command::new(std::env::current_exe().unwrap())
        .args(["serve", &args.ffmpeg, &args.film, &args.work])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let server_pid = server.id();
    let mut lines = BufReader::new(server.stdout.take().unwrap());
    let (addr, id) = loop {
        let mut line = String::new();
        assert!(
            std::io::BufRead::read_line(&mut lines, &mut line).unwrap() > 0,
            "the server stopped"
        );
        if let Some(rest) = line.trim().strip_prefix("READY ") {
            let (addr, id) = rest.split_once(' ').unwrap();
            break (addr.to_owned(), id.to_owned());
        }
        print!("{line}");
    };
    let base = format!("/{id}");
    let peaks = Arc::new(Peaks {
        server_kb: AtomicU64::new(0),
        reader_kb: AtomicU64::new(0),
        samples: AtomicU64::new(0),
        stop: AtomicBool::new(false),
    });
    let sampler = {
        let peaks = peaks.clone();
        std::thread::spawn(move || {
            while !peaks.stop.load(Ordering::Relaxed) {
                peaks
                    .server_kb
                    .fetch_max(rss_kb(server_pid), Ordering::Relaxed);
                for child in children_of(server_pid) {
                    peaks.reader_kb.fetch_max(rss_kb(child), Ordering::Relaxed);
                }
                peaks.samples.fetch_add(1, Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(250));
            }
        })
    };

    let mut faults: Vec<String> = vec![];
    if args.whole {
        whole_film(&args, &addr, &base, &index, tracks, &mut faults);
        println!(
            "memory so far, whole film: server process {} MB, its FFmpeg {} MB",
            peaks.server_kb.load(Ordering::Relaxed) / 1024,
            peaks.reader_kb.load(Ordering::Relaxed) / 1024
        );
    }

    // Seeks spread across the film, none exactly on a keyframe.
    let (mut bytes_ms, mut frames_ms) = (vec![], vec![]);
    let span = index.end_ms;
    for n in 0..args.seeks {
        let at = (span as f64 * (0.02 + 0.96 * n as f64 / args.seeks as f64)) as i64 + 137;
        if let Some(result) = one_seek(&args, &addr, &base, &index, tracks, at, n, &mut faults) {
            bytes_ms.push(result.first_byte_ms);
            frames_ms.push(result.first_frame_ms);
        }
    }
    if !bytes_ms.is_empty() {
        let (median, worst) = median_and_worst(bytes_ms);
        let (frame_median, frame_worst) = median_and_worst(frames_ms);
        println!(
            "seeks over HTTP on this machine, {} of them: first byte median {median:.0} ms, worst {worst:.0} ms. First whole video frame median {frame_median:.0} ms, worst {frame_worst:.0} ms. Limit {SEEK_LIMIT_MS:.0} ms",
            args.seeks
        );
        if frame_worst >= SEEK_LIMIT_MS || worst >= SEEK_LIMIT_MS {
            faults.push(format!(
                "seeks: the worst took {frame_worst:.0} ms, and the limit is {SEEK_LIMIT_MS:.0} ms"
            ));
        }
    }

    http_behaviour(&addr, &base, server_pid, &mut faults);
    if let Some(reader) = &args.real_reader {
        let key = index.keyframes[index.keyframes.len() / 3].pts_ms;
        real_reader(reader, &args.ffmpeg, &addr, &base, key, &mut faults);
    }

    peaks.stop.store(true, Ordering::Relaxed);
    let _ = sampler.join();
    println!(
        "peak memory, sampled {} times by ps: server process {} MB, its FFmpeg {} MB. The server process holds nothing of the check's, which runs beside it. It's an example build, with the fault code in it, and not the shipped binary",
        peaks.samples.load(Ordering::Relaxed),
        peaks.server_kb.load(Ordering::Relaxed) / 1024,
        peaks.reader_kb.load(Ordering::Relaxed) / 1024
    );
    drop(server.stdin.take());
    let _ = server.wait();
    let _ = std::fs::remove_dir_all(&args.work);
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
