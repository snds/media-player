//! Serves one transcode on 127.0.0.1 for a player to test, then exits. No sign-in: test use only.
//!
//! usage: serve_hls <ffmpeg> <source> <h264|hevc> <sdr|hdr> <segment seconds> <work dir> <encoder name or auto>
//! Prints `READY <url>`, and stops when stdin closes or after five minutes.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use core_decision::Encode;
use core_mediainfo::VideoCodec;
use mp_transcode::pipeline::{AudioStep, Job, Tone, probe_source};
use mp_transcode::session::{SessionConfig, SessionManager};
use mp_transcode::tonemap::{CubeSource, ensure_cube};
use mp_transcode::{FfmpegTools, SelfTest};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let tools = FfmpegTools::beside(&args[1]);
    let source = PathBuf::from(&args[2]);
    let codec = if args[3] == "hevc" {
        VideoCodec::Hevc
    } else {
        VideoCodec::H264
    };
    let hdr = args[4] == "hdr";
    let secs: u32 = args[5].parse().unwrap();
    let work = PathBuf::from(&args[6]);
    let mut report = SelfTest::run(&tools, &work.join("selftest")).await.unwrap();
    if args[7] != "auto" {
        report.encoders.retain(|e| e.info.name == args[7]);
    }
    println!("abilities: {:?}", report.abilities());
    for e in &report.encoders {
        println!(
            "encoder {}: {:?} ten_bit={}",
            e.info.name, e.status, e.ten_bit
        );
    }
    let depth = if hdr { 10 } else { 8 };
    let chosen = report
        .choose(codec, depth)
        .expect("no working encoder for that");
    let (media, peak) = probe_source(&tools, &source).await.unwrap();
    let track = media.main_video().unwrap();
    let tone = if hdr {
        Tone::KeepPq
    } else {
        let cube =
            ensure_cube(&work.join("cubes"), CubeSource::pq_from_claimed_peak(peak)).unwrap();
        Tone::ToSdr { cube }
    };
    let job = Job {
        source: source.clone(),
        video_stream: track.index,
        duration_ms: media.duration_ms.unwrap(),
        encoder: chosen.info,
        encode: Encode {
            codec,
            width: 1920,
            height: 1080,
            bitrate_kbps: 8000,
            bit_depth: depth,
        },
        tone,
        audio: AudioStep::None,
        source_range: track.colour.range,
    };
    let config = SessionConfig {
        segment_secs: secs,
        ..SessionConfig::default()
    };
    let manager = Arc::new(SessionManager::new(tools, work.join("sessions"), config));
    let session = manager.start(job, 0).await.unwrap();
    let app = mp_transcode::http::router(manager.clone());
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    println!("READY http://{addr}/{}/master.m3u8", session.id());
    println!("MEDIA http://{addr}/{}/media.m3u8", session.id());
    let folder: &Path = session.dir();
    println!("FOLDER {}", folder.display());
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    // Blocking on purpose: this is a test tool. When stdin closes, the session stops.
    let waiting = tokio::task::spawn_blocking(|| {
        let mut sink = Vec::new();
        let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut sink);
    });
    let _ = tokio::time::timeout(Duration::from_secs(300), waiting).await;
    server.abort();
    manager.stop_all().await;
    println!("STOPPED");
}
