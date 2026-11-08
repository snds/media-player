//! The real thing: synthetic HDR goes in, and segments come out with the right tags and colours.
//!
//! These need an LGPL FFmpeg from `scripts/build-ffmpeg-lgpl.sh`, or `MP_TEST_FFMPEG` pointing at one.
//! With neither, each test prints SKIPPED and passes, so a green run on such a machine proves
//! nothing here. `MP_REQUIRE_TRANSCODE=1` turns the skip into a failure. They never use whatever
//! `ffmpeg` is on the PATH: that might be a GPL build.
//!
//! Only the `transcode-linux` job in CI has such a build (SRV-276), and every other job still skips.
//! That job has only OpenH264, so it also sets `MP_REQUIRE_ENCODERS=libopenh264`, which fails a test
//! if any encoder named there isn't offered. Two tests here can't run in that job, and print why:
//! `hdr_kept_stays_10_bit_pq_with_right_colours` and `hdr_kept_clip_keeps_metadata`.
//! `scripts/check-transcode-log.py` names them, and fails the job on any other skip.
//!
//! Hardware encoders fail their self-test inside a sandbox, on macOS at least, and the tests then
//! carry on with what's left. The summary line each test prints says which encoders really ran.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use core_capabilities::{CAPS_SCHEMA_VERSION, DeviceCaps, DeviceModel};
use core_decision::{
    AudioAction, Network, PlanStatus, Policy, Request, Route, ServerAbilities, ToneMapTarget,
    UserChoice, Version, VideoAction, decide,
};
use core_mediainfo::VideoCodec;
use mp_transcode::colour::{self, LUMA_709, LUMA_2020};
use mp_transcode::ffmpeg::capture_for;
use mp_transcode::pipeline::{AudioStep, Job, Tone, probe_source};
use mp_transcode::session::{Session, SessionConfig, SessionManager, neutralise_edit_lists};
#[cfg(unix)]
use mp_transcode::supervisor::ProcessState;
use mp_transcode::{Backend, EncoderStatus, FfmpegTools, Licence, SelfTest};
use serde_json::{Value, json};
use tower::ServiceExt;

/// The tolerance. Set by the colour test's check of this same curve (run_filters.py): the
/// mean Delta E ITP over all patches, and the worst single patch. 1 is about a just-noticeable step.
const MAX_MEAN: f64 = 2.0;
const MAX_WORST: f64 = 8.0;
/// A display black, so near-black patches don't dominate. The colour test's value.
const SDR_FLOOR: f64 = 0.05;
const HDR_FLOOR: f64 = 0.005;
const W: usize = 1280;
const H: usize = 720;
const COLS: usize = 16;
const ROWS: usize = 9;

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

/// The self-test's report, for a test to use. `None` means skip.
async fn working_report(tools: &FfmpegTools, dir: &Path) -> Option<SelfTest> {
    let report = SelfTest::run(tools, dir)
        .await
        .expect("FFmpeg should identify itself");
    assert_eq!(report.tone_map, Ok(()), "tone-map self-test");
    // A slow machine shows up here too: a software encoder can work and still not be offered.
    let found = || -> Vec<String> {
        report
            .encoders
            .iter()
            .filter(|e| !matches!(e.status, EncoderStatus::NotInBuild))
            .map(|e| format!("{}: {:?}", e.info.name, e.status))
            .collect()
    };
    if let Ok(names) = std::env::var("MP_REQUIRE_ENCODERS") {
        for name in names.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            assert!(
                report
                    .encoders
                    .iter()
                    .any(|e| e.info.name == name && e.offered()),
                "MP_REQUIRE_ENCODERS names {name}, and it isn't offered. In this build: {:?}",
                found()
            );
        }
    }
    if report.encoders.iter().any(|e| e.offered()) {
        Some(report)
    } else {
        assert!(
            std::env::var_os("MP_REQUIRE_TRANSCODE").is_none(),
            "MP_REQUIRE_TRANSCODE is set and no encoder passed. In this build: {:?}",
            found()
        );
        eprintln!(
            "SKIPPED: FFmpeg found, and no video encoder passed its self-test. Nothing was tested."
        );
        None
    }
}

/// A video codec this server offers, for a test that doesn't mind which. `None` means skip.
fn any_codec(report: &SelfTest, test: &str) -> Option<VideoCodec> {
    let codec = report.abilities().video_encoders.first().copied();
    if codec.is_none() {
        assert!(
            std::env::var_os("MP_REQUIRE_TRANSCODE").is_none(),
            "MP_REQUIRE_TRANSCODE is set and {test} found no video encoder on offer"
        );
        eprintln!("SKIPPED: {test}: the server offers no video encoder. Nothing was tested.");
    }
    codec
}

fn srgb_linear(v: f64) -> f64 {
    let v = v / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// The colour test's patches, from content.py: skin, ColorChecker, saturated, greys, highlights.
fn hdr_patches() -> Vec<[f64; 3]> {
    const SDR: [(f64, f64, f64); 24] = [
        (244., 208., 177.),
        (231., 180., 143.),
        (210., 153., 108.),
        (165., 110., 75.),
        (120., 75., 50.),
        (75., 50., 38.),
        (115., 82., 68.),
        (194., 150., 130.),
        (98., 122., 157.),
        (87., 108., 67.),
        (133., 128., 177.),
        (103., 189., 170.),
        (214., 126., 44.),
        (80., 91., 166.),
        (193., 90., 99.),
        (94., 60., 108.),
        (157., 188., 64.),
        (224., 163., 46.),
        (56., 61., 150.),
        (70., 148., 73.),
        (175., 54., 60.),
        (231., 199., 31.),
        (187., 86., 149.),
        (8., 133., 161.),
    ];
    let mut out = Vec::new();
    for (r, g, b) in SDR {
        out.push(colour::to2020(
            [r, g, b].map(|v| srgb_linear(v) * colour::HDR_WHITE),
        ));
    }
    let hues: [[f64; 3]; 6] = [
        [1., 0., 0.],
        [0., 1., 0.],
        [0., 0., 1.],
        [0., 1., 1.],
        [1., 0., 1.],
        [1., 1., 0.],
    ];
    for level in [100.0, 400.0, 1000.0] {
        for h in hues {
            out.push(h.map(|v| v * level));
        }
    }
    for level in [203.0, 600.0] {
        for h in &hues[..3] {
            out.push(colour::p3_to2020(h.map(|v| v * level)));
        }
    }
    for g in [
        0.1, 0.5, 1., 5., 10., 26., 50., 100., 203., 400., 600., 1000., 2000., 4000.,
    ] {
        out.push([g, g, g]);
    }
    for c in [
        [4000., 1200., 100.],
        [1000., 40., 40.],
        [40., 1000., 60.],
        [60., 60., 1000.],
        [1600., 700., 200.],
        [2500., 1900., 500.],
        [900., 1100., 1500.],
        [3000., 3000., 3000.],
    ] {
        out.push(c);
    }
    assert_eq!(out.len(), 70);
    out
}

/// What the patches are as HLG can hold them. Nothing over 1,000 nits.
fn hlg_hold(rgb: [f64; 3]) -> [f64; 3] {
    let limited = rgb.map(|v| v.min(1000.0));
    let s = colour::hlg_signal_from_display(limited).map(|v| v.clamp(0.0, 1.0));
    colour::hlg_display(s, 1000.0)
}

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Pq,
    Hlg,
}

/// One 4:2:0 10-bit frame of patch codes. `Y` first, then Cb, then Cr.
fn patch_frame(source: Source) -> Vec<u8> {
    let codes: Vec<[u16; 3]> = hdr_patches()
        .into_iter()
        .map(|rgb| {
            let signal = match source {
                Source::Pq => rgb.map(colour::pq_from_nits),
                Source::Hlg => colour::hlg_signal_from_display(rgb.map(|v| v.min(1000.0))),
            };
            colour::quantise_narrow(colour::rgb_to_ycc(signal, LUMA_2020), 10)
        })
        .collect();
    let at = |x: usize, y: usize, plane: usize| {
        let k = (y * ROWS / H) * COLS + x * COLS / W;
        codes.get(k).map_or([64, 512, 512][plane], |c| c[plane])
    };
    let mut out = Vec::with_capacity(W * H * 3);
    for y in 0..H {
        for x in 0..W {
            out.extend_from_slice(&at(x, y, 0).to_le_bytes());
        }
    }
    for plane in 1..=2 {
        for y in (0..H).step_by(2) {
            for x in (0..W).step_by(2) {
                out.extend_from_slice(&at(x, y, plane).to_le_bytes());
            }
        }
    }
    out
}

/// A lossless synthetic file with sound. Our own build has FFV1 for this, so the test needs no GPL
/// encoder. FFV1 can't carry ST 2086, so metadata survival is tested in the spike and in
/// `hdr_kept_clip_keeps_metadata`.
async fn make_source(tools: &FfmpegTools, dir: &Path, source: Source, secs: u32) -> PathBuf {
    make_source_with_audio(tools, dir, source, secs, "aac").await
}

async fn make_source_with_audio(
    tools: &FfmpegTools,
    dir: &Path,
    source: Source,
    secs: u32,
    audio: &str,
) -> PathBuf {
    let raw = dir.join("frame.raw");
    tokio::fs::write(&raw, patch_frame(source)).await.unwrap();
    let out = dir.join("source.mkv");
    let trc = if source == Source::Pq {
        "smpte2084"
    } else {
        "arib-std-b67"
    };
    let loops = (secs * 24 - 1).to_string();
    let run = capture_for(
        &tools.ffmpeg,
        [
            "-hide_banner",
            "-nostdin",
            "-v",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "yuv420p10le",
            "-s",
            &format!("{W}x{H}"),
            "-r",
            "24",
            "-stream_loop",
            &loops,
            "-i",
            &raw.to_string_lossy(),
            "-filter_complex",
            &format!("sine=frequency=440:duration={secs}[a]"),
            "-map",
            "0:v",
            "-map",
            "[a]",
            "-vf",
            &format!(
                "setparams=color_primaries=bt2020:color_trc={trc}:colorspace=bt2020nc:range=tv"
            ),
            "-c:v",
            "ffv1",
            "-color_primaries",
            "bt2020",
            "-color_trc",
            trc,
            "-colorspace",
            "bt2020nc",
            "-color_range",
            "tv",
            "-c:a",
            audio,
            &out.to_string_lossy(),
        ],
        Duration::from_secs(120),
    )
    .await
    .unwrap();
    assert!(run.success, "making the source: {}", run.stderr);
    out
}

fn fact(v: Value) -> Value {
    json!({"value": v, "state": "Yes", "source": "Probe"})
}
fn no() -> Value {
    json!({"value": false, "state": "No", "source": "Default"})
}

/// A device that plays HLS, decodes this codec and AAC, and has an SDR screen, or an HDR10 one.
fn screen_caps(codec: VideoCodec, depth: u8, hdr10: bool) -> DeviceCaps {
    let codec_name = serde_json::to_value(codec).unwrap();
    let mode = json!({"width": 3840, "height": 2160, "refresh": {"num": 60, "den": 1}, "dynamic_range": "Sdr"});
    let hdr = if hdr10 {
        json!([fact(json!("Hdr10"))])
    } else {
        json!([])
    };
    serde_json::from_value(json!({
        "schema_version": CAPS_SCHEMA_VERSION,
        "surface": "test",
        "device_class": "App",
        "model": serde_json::to_value(DeviceModel::default()).unwrap(),
        "engines": [{
            "engine": "test",
            "containers": [fact(json!("FragmentedMp4Hls"))],
            "matroska_stream": {"reads": no(), "dolby_vision": no(), "truehd": no()},
            "refused_pairs": [],
            "video": [{"codec": codec_name, "max_bit_depth": depth, "max_width": 3840, "max_height": 2160, "max_fps": 60,
                       "max_level": null, "path": "Hardware", "state": "Yes", "source": "Probe"}],
            "hdr_decode": hdr,
            "dv_profiles": [],
            "dv_containers": [],
            "can_signal_dv": no(),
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
        "audio_out": {"route": "HdmiDirect", "passthrough": [], "pcm_max_channels": fact(json!(2)), "spatial": no(), "mat_available": no(), "latency_ms": null},
        "quirks_applied": [],
        "probed_at_ms": 0,
        "caps_version": 1
    }))
    .expect("caps JSON should match DeviceCaps")
}

fn only_encoder(report: &SelfTest, name: &str) -> SelfTest {
    let mut r = report.clone();
    r.encoders.retain(|e| e.info.name == name);
    r
}

/// Asks the real decision engine, then turns its plan into a job, with the abilities from the test.
async fn plan_job(
    tools: &FfmpegTools,
    report: &SelfTest,
    source: &Path,
    caps: DeviceCaps,
    cube_dir: &Path,
    max_height: Option<u32>,
) -> (core_decision::PlaybackPlan, Job) {
    let (media, peak) = probe_source(tools, source).await.unwrap();
    let request = Request {
        versions: vec![Version {
            id: "main".into(),
            media: media.clone(),
        }],
        caps,
        policy: Policy {
            role_max_height: max_height,
            ..Policy::default()
        },
        network: Network {
            route: Route::Lan,
            measured_kbps: None,
        },
        server: report.abilities(),
        choice: UserChoice::default(),
        subtitle_settings: Default::default(),
    };
    let plan = decide(&request);
    let job = Job::from_plan(&plan, &media, report, source, peak, cube_dir)
        .unwrap_or_else(|e| panic!("{e}: {plan:#?}"));
    (plan, job)
}

/// All segments asked for in order, joined with the init segment, as a player would see them.
async fn fetch_all(session: &Session, into: &Path) -> PathBuf {
    let mut bytes = tokio::fs::read(session.init_segment().await.unwrap())
        .await
        .unwrap();
    for n in 0..session.total_segments() {
        let seg = session
            .segment(n)
            .await
            .unwrap_or_else(|e| panic!("segment {n}: {e}"));
        bytes.extend(tokio::fs::read(seg).await.unwrap());
    }
    let out = into.join("joined.mp4");
    tokio::fs::write(&out, bytes).await.unwrap();
    out
}

async fn stream_facts(tools: &FfmpegTools, file: &Path) -> Value {
    let p = capture_for(
        &tools.ffprobe,
        [
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_streams",
            "-show_frames",
            "-read_intervals",
            "%+#1",
            "-of",
            "json",
            &file.to_string_lossy(),
        ],
        Duration::from_secs(20),
    )
    .await
    .unwrap();
    serde_json::from_str(&p.stdout).unwrap()
}

/// The middle of each patch, as codes, read by the decoder with no conversion.
async fn read_codes(
    tools: &FfmpegTools,
    file: &Path,
    w: usize,
    h: usize,
    bits: u32,
) -> Vec<[f64; 3]> {
    let raw = file.with_extension("raw");
    let pix = if bits > 8 { "yuv420p10le" } else { "yuv420p" };
    let run = capture_for(
        &tools.ffmpeg,
        [
            "-hide_banner",
            "-nostdin",
            "-v",
            "error",
            "-y",
            "-ss",
            "1",
            "-i",
            &file.to_string_lossy(),
            "-frames:v",
            "1",
            "-pix_fmt",
            pix,
            "-f",
            "rawvideo",
            &raw.to_string_lossy(),
        ],
        Duration::from_secs(30),
    )
    .await
    .unwrap();
    assert!(run.success, "decoding: {}", run.stderr);
    let data = tokio::fs::read(&raw).await.unwrap();
    let bps = if bits > 8 { 2 } else { 1 };
    assert!(
        data.len() >= w * h * bps * 3 / 2,
        "short frame: {} bytes",
        data.len()
    );
    let sample = |x: usize, y: usize, stride: usize, base: usize| -> f64 {
        let i = base + (y * stride + x) * bps;
        if bits > 8 {
            f64::from(u16::from_le_bytes([data[i], data[i + 1]]))
        } else {
            f64::from(data[i])
        }
    };
    let (cw, ch) = (w / 2, h / 2);
    let (cb, cr) = (w * h * bps, w * h * bps + cw * ch * bps);
    (0..70)
        .map(|k| {
            let cx = (k % COLS) * w / COLS + w / (2 * COLS);
            let cy = (k / COLS) * h / ROWS + h / (2 * ROWS);
            [
                sample(cx, cy, w, 0),
                sample(cx / 2, cy / 2, cw, cb),
                sample(cx / 2, cy / 2, cw, cr),
            ]
        })
        .collect()
}

/// Mean and worst Delta E ITP of decoded BT.709 codes against the reference, on an ideal SDR screen.
fn score_sdr(codes: &[[f64; 3]], want: &[[f64; 3]], peak: f64) -> (f64, f64) {
    let mut sum = 0.0;
    let mut worst: f64 = 0.0;
    for (code, x) in codes.iter().zip(want) {
        let rgb = colour::ycc_to_rgb(colour::dequantise_narrow(*code, 8), LUMA_709);
        let got = colour::sdr_light_2020(rgb);
        let reference =
            colour::to2020(colour::reference_sdr_709(*x, peak).map(|v| v * colour::SDR_WHITE));
        let d = colour::de_itp(got, reference, SDR_FLOOR);
        sum += d;
        worst = worst.max(d);
    }
    (sum / codes.len() as f64, worst)
}

/// As above for HDR kept, against the source itself.
fn score_pq(codes: &[[f64; 3]], want: &[[f64; 3]]) -> (f64, f64) {
    let mut sum = 0.0;
    let mut worst: f64 = 0.0;
    for (code, x) in codes.iter().zip(want) {
        let rgb = colour::ycc_to_rgb(colour::dequantise_narrow(*code, 10), LUMA_2020);
        let got = rgb.map(|v| colour::nits_from_pq(v.clamp(0.0, 1.0)));
        let d = colour::de_itp(got, *x, HDR_FLOOR);
        sum += d;
        worst = worst.max(d);
    }
    (sum / codes.len() as f64, worst)
}

fn assert_sdr_tags(facts: &Value, codec: &str) {
    let s = &facts["streams"][0];
    assert_eq!(s["codec_name"], codec);
    assert_eq!(s["color_primaries"], "bt709");
    assert_eq!(s["color_transfer"], "bt709");
    assert_eq!(s["color_space"], "bt709");
    assert_eq!(s["color_range"], "tv");
    let text = facts.to_string();
    for wrong in [
        "Mastering display",
        "Content light",
        "Dolby Vision",
        "HDR Dynamic",
    ] {
        assert!(
            !text.contains(wrong),
            "{wrong} left on an SDR stream: {text}"
        );
    }
}

/// The one the brief asks for. HDR10 in, through a real plan, out on every encoder that works here.
#[tokio::test]
async fn hdr10_becomes_correct_sdr_on_every_working_encoder() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let Some(report) = working_report(&tools, &dir.path().join("t")).await else {
        return;
    };
    let source = make_source(&tools, dir.path(), Source::Pq, 4).await;
    let patches = hdr_patches();
    // Spaces and commas in the path prove the filter escaping on a real run.
    let cube_dir = dir.path().join("a b, c");
    let mut ran = Vec::new();
    for enc in report.encoders.iter().filter(|e| e.offered()) {
        let one = only_encoder(&report, enc.info.name);
        let abilities = one.abilities();
        assert_eq!(abilities.video_encoders, vec![enc.info.codec]);
        // Downscaled too, to prove the scale step holds its colours.
        let caps = screen_caps(enc.info.codec, 8, false);
        let (plan, job) = plan_job(&tools, &one, &source, caps, &cube_dir, Some(540)).await;
        assert!(
            matches!(
                plan.video,
                VideoAction::ToneMap {
                    to: ToneMapTarget::Sdr,
                    ..
                }
            ),
            "{:?}",
            plan.video
        );
        assert!(
            matches!(
                plan.audio,
                AudioAction::Copy { .. } | AudioAction::Transcode { .. }
            ),
            "{:?}",
            plan.audio
        );
        let session = Session::start(
            tools.clone(),
            job.clone(),
            &dir.path().join("s"),
            SessionConfig::default(),
            0,
        )
        .await
        .unwrap();
        let joined = fetch_all(&session, dir.path()).await;
        let facts = stream_facts(&tools, &joined).await;
        let codec = if enc.info.codec == VideoCodec::Hevc {
            "hevc"
        } else {
            "h264"
        };
        assert_sdr_tags(&facts, codec);
        let (w, h) = (job.encode.width as usize, job.encode.height as usize);
        assert_eq!((w, h), (960, 540));
        let codes = read_codes(&tools, &joined, w, h, 8).await;
        let (mean, worst) = score_sdr(&codes, &patches, 4000.0);
        eprintln!(
            "  {}: mean {mean:.2}, worst {worst:.1}, tags ok",
            enc.info.name
        );
        assert!(
            mean <= MAX_MEAN && worst <= MAX_WORST,
            "{}: {mean} / {worst}",
            enc.info.name
        );
        let master = session.master_playlist().await.unwrap();
        assert!(master.contains("VIDEO-RANGE=SDR"), "{master}");
        assert!(
            master.contains("avc1.") || master.contains("hvc1."),
            "{master}"
        );
        session.stop().await.unwrap();
        ran.push(enc.info.name);
    }
    eprintln!("RAN hdr10_becomes_correct_sdr on: {ran:?}");
    assert!(!ran.is_empty());
}

/// What the engine plans from these abilities, for a test that wants the plan and no job.
async fn plan_only(
    tools: &FfmpegTools,
    report: &SelfTest,
    source: &Path,
    caps: DeviceCaps,
) -> core_decision::PlaybackPlan {
    let (media, _) = probe_source(tools, source).await.unwrap();
    decide(&Request {
        versions: vec![Version {
            id: "main".into(),
            media,
        }],
        caps,
        policy: Policy::default(),
        network: Network {
            route: Route::Lan,
            measured_kbps: None,
        },
        server: report.abilities(),
        choice: UserChoice::default(),
        subtitle_settings: Default::default(),
    })
}

/// OpenH264 is the fallback when no hardware encoder passes: the real self-test's result, the real
/// engine's plan, and a real encode. With hardware working, the job must not use it.
#[tokio::test]
async fn the_software_fallback_runs_only_when_no_hardware_passes() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let Some(report) = working_report(&tools, &dir.path().join("t")).await else {
        return;
    };
    let openh264 = |e: &mp_transcode::EncoderResult| e.info.name == "libopenh264" && e.offered();
    if !report.encoders.iter().any(openh264) {
        assert!(
            std::env::var_os("MP_REQUIRE_TRANSCODE").is_none(),
            "MP_REQUIRE_TRANSCODE is set and OpenH264 isn't offered"
        );
        eprintln!(
            "SKIPPED: the_software_fallback_runs_only_when_no_hardware_passes: OpenH264 isn't offered here."
        );
        return;
    }
    let source = make_source(&tools, dir.path(), Source::Pq, 4).await;
    let cubes = dir.path().join("c");

    let hardware = report.encoders.iter().find(|e| {
        e.info.codec == VideoCodec::H264 && e.offered() && e.info.backend != Backend::Software
    });
    if let Some(hardware) = hardware {
        let caps = screen_caps(VideoCodec::H264, 8, false);
        let (_, job) = plan_job(&tools, &report, &source, caps, &cubes, None).await;
        assert_eq!(job.encoder.name, hardware.info.name);
        eprintln!("  with hardware passing, the job used {}", job.encoder.name);
    } else {
        eprintln!("  no hardware passed here, so this run proves only the fallback half");
    }

    // The same machine with every hardware encoder failed.
    let fallback = only_encoder(&report, "libopenh264");
    assert_eq!(fallback.abilities().video_encoders, vec![VideoCodec::H264]);
    let caps = screen_caps(VideoCodec::H264, 8, false);
    let (plan, job) = plan_job(&tools, &fallback, &source, caps, &cubes, None).await;
    assert_eq!(job.encoder.name, "libopenh264");
    assert!(
        matches!(
            plan.video,
            VideoAction::ToneMap {
                to: ToneMapTarget::Sdr,
                ..
            }
        ),
        "{:?}",
        plan.video
    );
    let session = Session::start(
        tools.clone(),
        job,
        &dir.path().join("s"),
        SessionConfig::default(),
        0,
    )
    .await
    .unwrap();
    let joined = fetch_all(&session, dir.path()).await;
    assert_sdr_tags(&stream_facts(&tools, &joined).await, "h264");
    session.stop().await.unwrap();

    // What the fallback gives. A device that only takes HEVC gets a refusal, not a job that can't run.
    let plan = plan_only(
        &tools,
        &fallback,
        &source,
        screen_caps(VideoCodec::H264, 8, true),
    )
    .await;
    assert!(
        matches!(plan.video, VideoAction::ToneMap { to: ToneMapTarget::Sdr, encode } if encode.codec == VideoCodec::H264 && encode.bit_depth == 8),
        "HDR10 screen that decodes H.264: {:?}",
        plan.video
    );
    for (what, caps) in [
        (
            "10-bit HEVC, HDR10 screen",
            screen_caps(VideoCodec::Hevc, 10, true),
        ),
        (
            "8-bit HEVC, SDR screen",
            screen_caps(VideoCodec::Hevc, 8, false),
        ),
    ] {
        let plan = plan_only(&tools, &fallback, &source, caps).await;
        assert_eq!(
            plan.status,
            PlanStatus::Unplayable,
            "{what}: {:?}",
            plan.video
        );
    }
}

/// Sound the device can't play gets converted in the same session, and stays in the output.
#[tokio::test]
async fn audio_is_converted_when_the_plan_says_so() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let Some(report) = working_report(&tools, &dir.path().join("t")).await else {
        return;
    };
    let Some(codec) = any_codec(&report, "audio_is_converted_when_the_plan_says_so") else {
        return;
    };
    let source = make_source_with_audio(&tools, dir.path(), Source::Pq, 4, "flac").await;
    let (plan, job) = plan_job(
        &tools,
        &report,
        &source,
        screen_caps(codec, 8, false),
        &dir.path().join("c"),
        None,
    )
    .await;
    assert!(
        matches!(
            plan.audio,
            AudioAction::Transcode {
                codec: core_mediainfo::AudioCodec::Aac,
                ..
            }
        ),
        "{:?}",
        plan.audio
    );
    let session = Session::start(
        tools.clone(),
        job,
        &dir.path().join("s"),
        SessionConfig::default(),
        0,
    )
    .await
    .unwrap();
    let joined = fetch_all(&session, dir.path()).await;
    let p = capture_for(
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
            &joined.to_string_lossy(),
        ],
        Duration::from_secs(10),
    )
    .await
    .unwrap();
    assert!(p.stdout.trim().starts_with("aac"), "{}", p.stdout);
    session.stop().await.unwrap();
}

/// The scoring must catch a known-wrong picture, or the test above means nothing. PQ relabelled as
/// BT.709 with nothing converted is the colour test's X2, and it scored 59 there.
#[tokio::test]
async fn known_wrong_colours_fail_the_same_check() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let source = make_source(&tools, dir.path(), Source::Pq, 2).await;
    let out = dir.path().join("wrong.mkv");
    let run = capture_for(
        &tools.ffmpeg,
        ["-hide_banner", "-nostdin", "-v", "error", "-y", "-i", &source.to_string_lossy(),
         "-vf", "format=yuv420p,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv",
         "-c:v", "ffv1", "-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709", "-an", &out.to_string_lossy()],
        Duration::from_secs(60),
    )
    .await
    .unwrap();
    assert!(run.success, "{}", run.stderr);
    let codes = read_codes(&tools, &out, W, H, 8).await;
    let (mean, worst) = score_sdr(&codes, &hdr_patches(), 4000.0);
    eprintln!("  known wrong: mean {mean:.2}, worst {worst:.1}");
    assert!(
        mean > 30.0 && worst > MAX_WORST,
        "the check didn't catch it: {mean} / {worst}"
    );
}

#[tokio::test]
async fn hlg_becomes_correct_sdr() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let Some(report) = working_report(&tools, &dir.path().join("t")).await else {
        return;
    };
    let Some(codec) = any_codec(&report, "hlg_becomes_correct_sdr") else {
        return;
    };
    let source = make_source(&tools, dir.path(), Source::Hlg, 3).await;
    let (plan, job) = plan_job(
        &tools,
        &report,
        &source,
        screen_caps(codec, 8, false),
        &dir.path().join("c"),
        None,
    )
    .await;
    // Today's engine says "re-encode at 8 bits" and calls the picture HlgAsSdr. The job converts it.
    assert!(
        matches!(plan.video, VideoAction::Transcode { encode } if encode.bit_depth == 8)
            || matches!(
                plan.video,
                VideoAction::ToneMap {
                    to: ToneMapTarget::Sdr,
                    ..
                }
            ),
        "{:?}",
        plan.video
    );
    let session = Session::start(
        tools.clone(),
        job,
        &dir.path().join("s"),
        SessionConfig::default(),
        0,
    )
    .await
    .unwrap();
    let joined = fetch_all(&session, dir.path()).await;
    assert_sdr_tags(
        &stream_facts(&tools, &joined).await,
        if codec == VideoCodec::Hevc {
            "hevc"
        } else {
            "h264"
        },
    );
    let codes = read_codes(&tools, &joined, W, H, 8).await;
    let want: Vec<[f64; 3]> = hdr_patches().into_iter().map(hlg_hold).collect();
    let (mean, worst) = score_sdr(&codes, &want, 1000.0);
    eprintln!("  HLG: mean {mean:.2}, worst {worst:.1}");
    assert!(mean <= MAX_MEAN && worst <= MAX_WORST, "{mean} / {worst}");
    session.stop().await.unwrap();
}

/// A straight lower-bitrate transcode with HDR kept.
#[tokio::test]
async fn hdr_kept_stays_10_bit_pq_with_right_colours() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let Some(report) = working_report(&tools, &dir.path().join("t")).await else {
        return;
    };
    if report.choose(VideoCodec::Hevc, 10).is_none() {
        eprintln!(
            "SKIPPED: hdr_kept_stays_10_bit_pq_with_right_colours: no encoder here passed at 10 bits. HDR kept wasn't tested."
        );
        return;
    }
    let source = make_source(&tools, dir.path(), Source::Pq, 3).await;
    let (plan, job) = plan_job(
        &tools,
        &report,
        &source,
        screen_caps(VideoCodec::Hevc, 10, true),
        &dir.path().join("c"),
        None,
    )
    .await;
    assert!(
        matches!(plan.video, VideoAction::Transcode { encode } if encode.bit_depth == 10),
        "{:?}",
        plan.video
    );
    let session = Session::start(
        tools.clone(),
        job,
        &dir.path().join("s"),
        SessionConfig::default(),
        0,
    )
    .await
    .unwrap();
    let joined = fetch_all(&session, dir.path()).await;
    let facts = stream_facts(&tools, &joined).await;
    let s = &facts["streams"][0];
    assert_eq!(s["codec_name"], "hevc");
    assert_eq!(s["codec_tag_string"], "hvc1");
    assert_eq!(s["pix_fmt"], "yuv420p10le");
    assert_eq!(s["color_transfer"], "smpte2084");
    assert_eq!(s["color_primaries"], "bt2020");
    assert_eq!(s["color_space"], "bt2020nc");
    let codes = read_codes(&tools, &joined, W, H, 10).await;
    let (mean, worst) = score_pq(&codes, &hdr_patches());
    eprintln!("  HDR kept: mean {mean:.2}, worst {worst:.1}");
    assert!(mean <= MAX_MEAN && worst <= MAX_WORST, "{mean} / {worst}");
    assert!(
        session
            .master_playlist()
            .await
            .unwrap()
            .contains("VIDEO-RANGE=PQ")
    );
    session.stop().await.unwrap();
}

/// Run by hand with a real HEVC clip carrying ST 2086 and MaxCLL, because FFV1 can't hold them:
/// `MP_TEST_HDR_CLIP=/path/clip.mkv`. Skips otherwise.
#[tokio::test]
async fn hdr_kept_clip_keeps_metadata() {
    let Some(tools) = tools() else { return };
    let Some(clip) = std::env::var_os("MP_TEST_HDR_CLIP").map(PathBuf::from) else {
        eprintln!(
            "SKIPPED: hdr_kept_clip_keeps_metadata: MP_TEST_HDR_CLIP not set. Metadata survival wasn't tested in this run."
        );
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let Some(report) = working_report(&tools, &dir.path().join("t")).await else {
        return;
    };
    if report.choose(VideoCodec::Hevc, 10).is_none() {
        eprintln!("SKIPPED: hdr_kept_clip_keeps_metadata: no encoder here passed at 10 bits.");
        return;
    }
    // Built by hand: this clip plays as it is on a device that decodes HEVC, so no plan re-encodes it.
    let (media, _) = probe_source(&tools, &clip).await.unwrap();
    let track = media.main_video().unwrap();
    let job = Job {
        source: clip.clone(),
        video_stream: track.index,
        duration_ms: media.duration_ms.unwrap(),
        encoder: report.choose(VideoCodec::Hevc, 10).unwrap().info,
        encode: core_decision::Encode {
            codec: VideoCodec::Hevc,
            width: 1280,
            height: 720,
            bitrate_kbps: 4000,
            bit_depth: 10,
        },
        tone: Tone::KeepPq,
        audio: AudioStep::None,
        source_range: track.colour.range,
    };
    let session = Session::start(
        tools.clone(),
        job,
        &dir.path().join("s"),
        SessionConfig::default(),
        0,
    )
    .await
    .unwrap();
    let joined = fetch_all(&session, dir.path()).await;
    let facts = stream_facts(&tools, &joined).await.to_string();
    assert!(facts.contains("Mastering display"), "{facts}");
    assert!(facts.contains("Content light"), "{facts}");
    assert!(!facts.contains("Dolby Vision"), "{facts}");
    session.stop().await.unwrap();
}

async fn first_packet_secs(tools: &FfmpegTools, init: &Path, segment: &Path, into: &Path) -> f64 {
    let mut bytes = tokio::fs::read(init).await.unwrap();
    bytes.extend(tokio::fs::read(segment).await.unwrap());
    let joined = into.join("one.mp4");
    tokio::fs::write(&joined, bytes).await.unwrap();
    let p = capture_for(
        &tools.ffprobe,
        [
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "packet=pts_time",
            "-read_intervals",
            "%+#1",
            "-of",
            "csv=p=0",
            &joined.to_string_lossy(),
        ],
        Duration::from_secs(10),
    )
    .await
    .unwrap();
    p.stdout
        .lines()
        .next()
        .unwrap_or("")
        .trim_end_matches(',')
        .parse()
        .unwrap_or(-1.0)
}

/// A seek restarts FFmpeg at that time, and the times in the segment match the playlist.
#[tokio::test]
async fn a_seek_restarts_at_the_right_time_and_segments_stay_consistent() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let Some(report) = working_report(&tools, &dir.path().join("t")).await else {
        return;
    };
    let Some(codec) = any_codec(
        &report,
        "a_seek_restarts_at_the_right_time_and_segments_stay_consistent",
    ) else {
        return;
    };
    let source = make_source(&tools, dir.path(), Source::Pq, 30).await;
    let (_, job) = plan_job(
        &tools,
        &report,
        &source,
        screen_caps(codec, 8, false),
        &dir.path().join("c"),
        None,
    )
    .await;
    let session = Session::start(
        tools.clone(),
        job,
        &dir.path().join("s"),
        SessionConfig {
            ahead_segments: 2,
            ..SessionConfig::default()
        },
        0,
    )
    .await
    .unwrap();
    let init = session.init_segment().await.unwrap();
    // Forward, far from anything made so far.
    let started = Instant::now();
    let far = session.segment(12).await.unwrap();
    eprintln!("  seek forward to segment 12: {:?}", started.elapsed());
    let t = first_packet_secs(&tools, &init, &far, dir.path()).await;
    assert!(
        (t - 24.0).abs() < 0.2,
        "segment 12 starts at {t}, should be 24"
    );
    // Backward, before where the last run started: something not yet made.
    let back = session.segment(8).await.unwrap();
    let t = first_packet_secs(&tools, &init, &back, dir.path()).await;
    assert!(
        (t - 16.0).abs() < 0.2,
        "segment 8 starts at {t}, should be 16"
    );
    // Every run's init segment must match, because a player keeps using the first.
    let mut inits: Vec<Vec<u8>> = Vec::new();
    for e in std::fs::read_dir(session.dir()).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        if name.starts_with("init-") && name.ends_with(".mp4") {
            let mut bytes = std::fs::read(p).unwrap();
            neutralise_edit_lists(&mut bytes);
            inits.push(bytes);
        }
    }
    assert!(
        inits.len() >= 3,
        "expected a run per seek, saw {}",
        inits.len()
    );
    assert!(
        inits.windows(2).all(|w| w[0] == w[1]),
        "init segments differ between runs"
    );
    assert_eq!(
        session.segment(999).await.unwrap_err().to_string(),
        "there's no segment 999"
    );
    session.stop().await.unwrap();
}

/// SRV-070: a crashed FFmpeg restarts and the session resumes within 3 seconds.
#[cfg(unix)]
#[tokio::test]
async fn a_killed_ffmpeg_restarts_and_the_session_resumes_within_3_seconds() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let Some(report) = working_report(&tools, &dir.path().join("t")).await else {
        return;
    };
    let Some(codec) = any_codec(
        &report,
        "a_killed_ffmpeg_restarts_and_the_session_resumes_within_3_seconds",
    ) else {
        return;
    };
    let source = make_source(&tools, dir.path(), Source::Pq, 40).await;
    let (_, job) = plan_job(
        &tools,
        &report,
        &source,
        screen_caps(codec, 8, false),
        &dir.path().join("c"),
        None,
    )
    .await;
    let session = Session::start(
        tools.clone(),
        job,
        &dir.path().join("s"),
        SessionConfig::default(),
        0,
    )
    .await
    .unwrap();
    session.segment(0).await.unwrap();
    let Some(ProcessState::Running {
        pid: Some(pid),
        attempt: 0,
    }) = session.encoder_state().await
    else {
        panic!("not running: {:?}", session.encoder_state().await);
    };
    let killed = capture_for(
        Path::new("kill"),
        ["-9", &pid.to_string()],
        Duration::from_secs(5),
    )
    .await
    .unwrap();
    assert!(killed.success, "{}", killed.stderr);
    let at_kill = Instant::now();
    // Ask for the first segment missing after the kill.
    let mut n = 0;
    while session.dir().join(format!("seg{n:05}.m4s")).exists() {
        n += 1;
    }
    session.segment(n).await.unwrap();
    let took = at_kill.elapsed();
    eprintln!("  resumed at segment {n}, {took:?} after the kill");
    assert!(took < Duration::from_secs(3), "took {took:?}");
    let state = session.encoder_state().await;
    assert!(
        matches!(
            state,
            Some(ProcessState::Running { attempt: 1.., .. } | ProcessState::Finished)
        ),
        "{state:?}"
    );
    // And the rest still comes, with colours intact.
    let joined = fetch_all(&session, dir.path()).await;
    let codes = read_codes(&tools, &joined, W, H, 8).await;
    let (mean, worst) = score_sdr(&codes, &hdr_patches(), 4000.0);
    assert!(mean <= MAX_MEAN && worst <= MAX_WORST, "{mean} / {worst}");
    session.stop().await.unwrap();
}

/// Stop kills the process and deletes everything. Parking stops the encoder when it's far ahead.
#[cfg(unix)]
#[tokio::test]
async fn parking_and_stop_leave_nothing_running_or_on_disk() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let Some(report) = working_report(&tools, &dir.path().join("t")).await else {
        return;
    };
    let Some(codec) = any_codec(&report, "parking_and_stop_leave_nothing_running_or_on_disk")
    else {
        return;
    };
    let source = make_source(&tools, dir.path(), Source::Pq, 30).await;
    let (_, job) = plan_job(
        &tools,
        &report,
        &source,
        screen_caps(codec, 8, false),
        &dir.path().join("c"),
        None,
    )
    .await;
    let config = SessionConfig {
        ahead_segments: 3,
        ..SessionConfig::default()
    };
    let session = Session::start(tools.clone(), job, &dir.path().join("s"), config, 0)
        .await
        .unwrap();
    session.segment(0).await.unwrap();
    let Some(ProcessState::Running { pid: Some(pid), .. }) = session.encoder_state().await else {
        panic!("not running");
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    while session.encoder_state().await.is_some() {
        assert!(
            Instant::now() < deadline,
            "never parked: {:?}",
            session.encoder_state().await
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let made = std::fs::read_dir(session.dir())
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .path()
                .extension()
                .is_some_and(|x| x == "m4s")
        })
        .count();
    eprintln!(
        "  parked with {made} of {} segments made",
        session.total_segments()
    );
    assert!((made as u32) < session.total_segments());
    assert_process_gone(pid).await;
    // The player catches up, and it starts again by itself.
    session.segment(2).await.unwrap();
    session
        .segment(u32::try_from(made).unwrap() + 1)
        .await
        .unwrap();
    let folder = session.dir().to_owned();
    let Some(ProcessState::Running {
        pid: Some(pid2), ..
    }) = session.encoder_state().await
    else {
        // It may already have parked again. Fine: stop still has to clean up.
        session.stop().await.unwrap();
        assert!(!folder.exists());
        return;
    };
    session.stop().await.unwrap();
    assert_process_gone(pid2).await;
    assert!(!folder.exists(), "the session folder should be gone");
    assert!(matches!(
        session.segment(0).await,
        Err(mp_transcode::SessionError::Stopped)
    ));
}

/// Bytes in every session folder under `root`, files only, as the disk has them.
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

/// SRV-078 for transcode sessions, whose FFmpeg writes segments itself: three players at once keep to
/// one limit, measured on disk by this test. A segment the cache deleted after FFmpeg finished the film
/// is encoded again when it's asked for.
#[tokio::test]
async fn transcode_sessions_keep_to_one_limit_and_a_deleted_segment_is_made_again() {
    use mp_transcode::cache::CacheLimits;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let Some(report) = working_report(&tools, &dir.path().join("t")).await else {
        return;
    };
    let Some(codec) = any_codec(
        &report,
        "transcode_sessions_keep_to_one_limit_and_a_deleted_segment_is_made_again",
    ) else {
        return;
    };
    let source = make_source(&tools, dir.path(), Source::Pq, 30).await;
    let (_, job) = plan_job(
        &tools,
        &report,
        &source,
        screen_caps(codec, 8, false),
        &dir.path().join("c"),
        None,
    )
    .await;
    let config = SessionConfig {
        ahead_segments: 3,
        ..SessionConfig::default()
    };
    // One session alone says how big a segment gets.
    let alone = Session::start(tools.clone(), job.clone(), &dir.path().join("a"), config, 0)
        .await
        .unwrap();
    let total = alone.total_segments();
    let mut biggest = 0;
    for n in 0..total {
        biggest = biggest.max(
            std::fs::metadata(alone.segment(n).await.unwrap())
                .unwrap()
                .len(),
        );
    }
    alone.stop().await.unwrap();
    // Three players, each with three segments ahead, one being written, and room kept back for two
    // more: eighteen of the biggest. A little over that.
    let limit = biggest * 24;
    let root = dir.path().join("s");
    let manager = Arc::new(
        SessionManager::new(tools.clone(), root.clone(), config).with_cache_limits(CacheLimits {
            max_bytes: limit,
            check_every: Duration::from_millis(20),
            recently_served: Duration::ZERO,
            ..CacheLimits::default()
        }),
    );
    let done = Arc::new(AtomicBool::new(false));
    let peak = Arc::new(AtomicU64::new(0));
    let sampler = {
        let (done, peak, root) = (done.clone(), peak.clone(), root.clone());
        std::thread::spawn(move || {
            while !done.load(Ordering::SeqCst) {
                peak.fetch_max(bytes_on_disk(&root), Ordering::SeqCst);
                std::thread::sleep(Duration::from_micros(500));
            }
        })
    };
    let mut sessions = vec![];
    for _ in 0..3 {
        sessions.push(manager.start(job.clone(), 0).await.unwrap());
    }
    let play = |s: Arc<Session>| async move {
        for n in 0..total {
            let got = std::fs::read(s.segment(n).await.unwrap()).unwrap();
            assert!(!got.is_empty(), "segment {n}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::join!(
        play(sessions[0].clone()),
        play(sessions[1].clone()),
        play(sessions[2].clone())
    );
    let usage = manager.cache().enforce();
    assert!(usage.evicted_segments > 0, "{usage:?}");
    done.store(true, Ordering::SeqCst);
    sampler.join().unwrap();
    let peak = peak.load(Ordering::SeqCst);
    eprintln!(
        "  {total} segments a session, the biggest {biggest} bytes, the limit {limit}, the most on disk {peak}, {} deleted",
        usage.evicted_segments
    );
    assert!(
        peak <= limit,
        "{peak} bytes on disk with a limit of {limit}"
    );
    // FFmpeg reached the film's end long ago, and segment 0 went. Asking for it encodes it again.
    let first = sessions[0].dir().join("seg00000.m4s");
    assert!(!first.exists(), "segment 0 was never deleted");
    let again = tokio::time::timeout(Duration::from_secs(20), sessions[0].segment(0))
        .await
        .expect("a deleted segment never came back")
        .unwrap();
    let bytes = std::fs::read(again).unwrap();
    assert!(!bytes.is_empty());
    let init = sessions[0].init_segment().await.unwrap();
    let joined = dir.path().join("again.mp4");
    let mut whole = std::fs::read(init).unwrap();
    whole.extend(bytes);
    std::fs::write(&joined, whole).unwrap();
    let facts = stream_facts(&tools, &joined).await;
    assert!(
        facts["frames"].as_array().is_some_and(|f| !f.is_empty()),
        "no frame decodes from it: {facts}"
    );
    manager.stop_all().await;
    assert_eq!(bytes_on_disk(&root), 0);
}

#[cfg(unix)]
async fn assert_process_gone(pid: u32) {
    for _ in 0..50 {
        let alive = capture_for(
            Path::new("kill"),
            ["-0", &pid.to_string()],
            Duration::from_secs(5),
        )
        .await
        .unwrap()
        .success;
        if !alive {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("process {pid} is still running");
}

/// What the server reports matches what passed, and our own build is LGPL.
#[tokio::test]
async fn abilities_come_from_the_self_test_not_a_list() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let report = SelfTest::run(&tools, dir.path()).await.unwrap();
    if std::env::var_os("MP_TEST_FFMPEG").is_none() {
        assert_eq!(
            report.build.licence,
            Licence::Lgpl,
            "{}",
            report.build.configuration
        );
    }
    let abilities: ServerAbilities = report.abilities();
    for codec in &abilities.video_encoders {
        assert!(
            report
                .encoders
                .iter()
                .any(|e| e.info.codec == *codec && e.offered()),
            "{codec:?}"
        );
    }
    assert!(!abilities.p5_reshape, "SRV-265 isn't built");
    assert_eq!(abilities.dv_rewrite, report.dv_rewrite.is_ok());
    assert!(abilities.dv_rewrite, "{:?}", report.dv_rewrite);
    // This ability comes from a real run too, and the shared default doesn't move on its account.
    assert_eq!(
        abilities.matroska_stream,
        report.matroska_stream.is_ok() || report.plain_matroska.is_ok()
    );
    assert!(
        report.matroska_stream.is_ok(),
        "{:?}",
        report.matroska_stream
    );
    assert!(report.plain_matroska.is_ok(), "{:?}", report.plain_matroska);
    assert!(!core_decision::ServerAbilities::today().matroska_stream);
    assert!(!abilities.hlg_to_pq, "SRV-268 isn't built");
    assert!(abilities.remux);
    assert!(
        abilities
            .audio_encoders
            .contains(&core_mediainfo::AudioCodec::Aac)
    );
    eprintln!("  abilities: {abilities:?}");
    for e in &report.encoders {
        eprintln!("  {}: {:?}", e.info.name, e.status);
    }
}

/// The routes, through the same session.
#[tokio::test]
async fn the_http_routes_serve_a_session_and_stop_it() {
    let Some(tools) = tools() else { return };
    let dir = tempfile::tempdir().unwrap();
    let Some(report) = working_report(&tools, &dir.path().join("t")).await else {
        return;
    };
    let Some(codec) = any_codec(&report, "the_http_routes_serve_a_session_and_stop_it") else {
        return;
    };
    let source = make_source(&tools, dir.path(), Source::Pq, 4).await;
    let (_, job) = plan_job(
        &tools,
        &report,
        &source,
        screen_caps(codec, 8, false),
        &dir.path().join("c"),
        None,
    )
    .await;
    let manager = std::sync::Arc::new(SessionManager::new(
        tools.clone(),
        dir.path().join("s"),
        SessionConfig::default(),
    ));
    let session = manager.start(job, 0).await.unwrap();
    let id = session.id().to_owned();
    let folder = session.dir().to_owned();
    drop(session);
    let app = mp_transcode::http::router(manager.clone());
    let get = |uri: String, method: &'static str| {
        let app = app.clone();
        async move {
            let req = axum::http::Request::builder()
                .uri(uri)
                .method(method)
                .body(axum::body::Body::empty())
                .unwrap();
            let res = app.oneshot(req).await.unwrap();
            let status = res.status();
            let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
                .await
                .unwrap();
            (status, bytes)
        }
    };
    let (s, body) = get(format!("/{id}/media.m3u8"), "GET").await;
    assert_eq!(s, 200);
    let text = String::from_utf8(body.to_vec()).unwrap();
    assert!(
        text.contains("#EXT-X-MAP:URI=\"init.mp4\"")
            && text.contains("seg/00001.m4s")
            && text.contains("#EXT-X-ENDLIST"),
        "{text}"
    );
    let (s, body) = get(format!("/{id}/master.m3u8"), "GET").await;
    assert_eq!(s, 200);
    assert!(String::from_utf8_lossy(&body).contains("media.m3u8"));
    let (s, body) = get(format!("/{id}/init.mp4"), "GET").await;
    assert_eq!(s, 200);
    assert!(!body.is_empty());
    let (s, body) = get(format!("/{id}/seg/00001.m4s"), "GET").await;
    assert_eq!(s, 200);
    assert!(!body.is_empty());
    let (s, _) = get(format!("/{id}/seg/00999.m4s"), "GET").await;
    assert_eq!(s, 404);
    let (s, _) = get(format!("/{id}"), "DELETE").await;
    assert_eq!(s, 204);
    assert!(!folder.exists());
    let (s, _) = get(format!("/{id}/media.m3u8"), "GET").await;
    assert_eq!(s, 404);
}
