//! What the tests of starting a session share: capability reports, synthetic files, and ways of knowing
//! a file's facts or a server's abilities with no FFmpeg.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use core_capabilities::{
    AudioOutputReport, AudioRoute, Bitstream, CAPS_SCHEMA_VERSION, DecodePath, DeviceCaps,
    DeviceClass, DeviceModel, DisplayCapsReport, DisplayMode, DisplaySource, DvProfileCap,
    DynamicRange, EngineCaps, Fact, HdrFormat, MatroskaStreamCaps, Provenance, SwitchPolicy, Tri,
    VideoDecodeFact,
};
use core_mediainfo::{
    AudioCodec, AudioTrack, ColourRange, ColourTags, Container, DolbyVision, Hdr, Matrix,
    MediaInfo, Primaries, Rational, SubFormat, Transfer, VideoCodec, VideoTrack,
};
use mp_api::{KnownAbilities, MediaFacts, MediaProbe, Playback, ProbeFailure};
use mp_db::ProbedFile;
use mp_transcode::encoders::{CANDIDATES, EncoderResult, EncoderStatus};
use mp_transcode::{BuildInfo, FfmpegTools, Licence, SelfTest, SessionConfig, SessionManager};
use serde_json::{Value, json};

use super::App;

fn yes<T>(value: T) -> Fact<T> {
    Fact::new(value, Tri::Yes, Provenance::Probe)
}

fn unknown<T>(value: T) -> Fact<T> {
    Fact::new(value, Tri::Unknown, Provenance::Probe)
}

fn decode(codec: VideoCodec, max_bit_depth: u8) -> VideoDecodeFact {
    VideoDecodeFact {
        codec,
        max_bit_depth,
        max_width: 3840,
        max_height: 2160,
        max_fps: 60,
        max_level: None,
        path: DecodePath::Hardware,
        state: Tri::Yes,
        source: Provenance::Probe,
    }
}

fn engine(name: &str) -> EngineCaps {
    EngineCaps {
        engine: name.to_owned(),
        containers: vec![],
        matroska_stream: MatroskaStreamCaps::not_claimed(),
        refused_pairs: vec![],
        video: vec![],
        hdr_decode: vec![],
        dv_profiles: vec![],
        dv_containers: vec![],
        can_signal_dv: Fact::not_claimed(),
        client_tone_map: vec![],
        client_hlg_to_pq: Fact::not_claimed(),
        client_primaries_to_709: Fact::not_claimed(),
        audio_decode: vec![],
        can_emit_mat: Fact::not_claimed(),
        subtitle_render: vec![],
        max_bitrate_kbps: None,
    }
}

fn device(engine: EngineCaps, screen: Vec<HdrFormat>, passthrough: Vec<Bitstream>) -> DeviceCaps {
    let mode = DisplayMode {
        width: 3840,
        height: 2160,
        refresh: Rational::new(60, 1),
        dynamic_range: DynamicRange::Sdr,
    };
    DeviceCaps {
        schema_version: CAPS_SCHEMA_VERSION,
        surface: "test".to_owned(),
        device_class: DeviceClass::App,
        model: DeviceModel::default(),
        engines: vec![engine],
        display: DisplayCapsReport {
            hdr_accepted: [HdrFormat::Hdr10, HdrFormat::Hlg, HdrFormat::DolbyVision]
                .into_iter()
                .map(|format| {
                    let state = if screen.contains(&format) {
                        Tri::Yes
                    } else {
                        Tri::No
                    };
                    Fact::new(format, state, Provenance::Probe)
                })
                .collect(),
            converts_hdr_for_sdr: Fact::not_checked(),
            current: mode,
            modes: vec![mode],
            switching: SwitchPolicy::None,
            peak_nits: None,
            source: DisplaySource::HdmiEdid,
        },
        audio_out: AudioOutputReport {
            route: AudioRoute::HdmiDirect,
            passthrough: passthrough.into_iter().map(yes).collect(),
            pcm_max_channels: yes(6),
            spatial: Fact::not_claimed(),
            mat_available: Fact::not_claimed(),
            latency_ms: None,
        },
        quirks_applied: vec![],
        probed_at_ms: 0,
        caps_version: 1,
    }
}

/// A browser: H.264 at 8 bits in MP4 or HLS, no Matroska, and an SDR screen.
pub fn sdr_browser() -> DeviceCaps {
    let mut e = engine("html5");
    e.containers = vec![yes(Container::Mp4), yes(Container::FragmentedMp4Hls)];
    e.video = vec![decode(VideoCodec::H264, 8)];
    e.audio_decode = vec![yes(AudioCodec::Aac)];
    e.subtitle_render = vec![yes(SubFormat::WebVtt)];
    device(e, vec![], vec![])
}

/// A TV that takes HDR10 and has no Dolby Vision. It reads Matroska and HLS, with no Dolby Vision at all.
pub fn hdr10_tv() -> DeviceCaps {
    let mut e = engine("tv");
    e.containers = vec![
        yes(Container::Matroska),
        yes(Container::Mp4),
        yes(Container::FragmentedMp4Hls),
    ];
    e.video = vec![decode(VideoCodec::Hevc, 10), decode(VideoCodec::H264, 8)];
    e.hdr_decode = vec![yes(HdrFormat::Hdr10)];
    e.audio_decode = vec![
        yes(AudioCodec::Aac),
        yes(AudioCodec::Ac3),
        yes(AudioCodec::Eac3),
    ];
    e.subtitle_render = vec![yes(SubFormat::WebVtt), yes(SubFormat::Srt)];
    device(e, vec![HdrFormat::Hdr10], vec![])
}

/// A device that plays profile 8.1 and not profile 7, reads HLS, and nobody has tried a live Matroska
/// stream on it.
pub fn dv_profile8_device() -> DeviceCaps {
    let mut caps = hdr10_tv();
    let e = &mut caps.engines[0];
    e.engine = "media3".to_owned();
    e.containers = vec![yes(Container::Mp4), yes(Container::FragmentedMp4Hls)];
    e.hdr_decode.push(yes(HdrFormat::DolbyVision));
    e.dv_profiles = vec![yes(DvProfileCap::P8_1)];
    e.can_signal_dv = yes(true);
    caps.display.hdr_accepted = [HdrFormat::Hdr10, HdrFormat::DolbyVision]
        .into_iter()
        .map(yes)
        .collect();
    caps
}

/// A device that reads Matroska and has no way at all of playing TrueHD.
pub fn no_truehd_device() -> DeviceCaps {
    let mut caps = hdr10_tv();
    caps.engines[0].engine = "no-truehd".to_owned();
    caps.engines[0].audio_decode = vec![yes(AudioCodec::Aac), yes(AudioCodec::Eac3)];
    caps
}

/// Profile 8.1, HLS, Matroska streams nobody has tried, and a receiver that takes every bitstream whole.
pub fn passthrough_receiver() -> DeviceCaps {
    let mut caps = dv_profile8_device();
    let e = &mut caps.engines[0];
    e.engine = "receiver".to_owned();
    e.containers.push(yes(Container::Matroska));
    e.matroska_stream = MatroskaStreamCaps {
        reads: unknown(true),
        dolby_vision: unknown(true),
        truehd: unknown(true),
    };
    caps.audio_out.passthrough = [
        Bitstream::Ac3,
        Bitstream::Eac3,
        Bitstream::Eac3Joc,
        Bitstream::Dts,
        Bitstream::DtsHdMa,
        Bitstream::TrueHd,
    ]
    .into_iter()
    .map(yes)
    .collect();
    caps
}

/// Every report in the golden table, by the name the file uses.
pub fn devices() -> Vec<(&'static str, DeviceCaps)> {
    vec![
        ("sdr_browser", sdr_browser()),
        ("hdr10_tv", hdr10_tv()),
        ("dv_profile8_device", dv_profile8_device()),
        ("no_truehd_device", no_truehd_device()),
        ("passthrough_receiver", passthrough_receiver()),
    ]
}

fn video(codec: VideoCodec, bit_depth: u8, hdr: Hdr) -> VideoTrack {
    let wide = hdr.transfer != Transfer::Sdr;
    VideoTrack {
        index: 0,
        codec,
        profile: None,
        level: None,
        width: if wide { 3840 } else { 1920 },
        height: if wide { 2160 } else { 1080 },
        bit_depth,
        frame_rate: Some(Rational::new(24000, 1001)),
        bit_rate_kbps: None,
        hdr,
        colour: ColourTags {
            primaries: if wide {
                Primaries::Bt2020
            } else {
                Primaries::Bt709
            },
            matrix: if wide {
                Matrix::Bt2020Ncl
            } else {
                Matrix::Bt709
            },
            range: ColourRange::Limited,
            pq_inferred: false,
        },
    }
}

fn sound(codec: AudioCodec, channels: u8, atmos: bool) -> AudioTrack {
    AudioTrack {
        index: 1,
        codec,
        profile: None,
        channels,
        sample_rate_hz: Some(48_000),
        bit_rate_kbps: None,
        atmos,
        dts_x: false,
        language: Some("en".to_owned()),
        default: true,
        commentary: false,
    }
}

fn film(container: Container, kbps: u32, video: VideoTrack, audio: AudioTrack) -> MediaInfo {
    MediaInfo {
        container,
        duration_ms: Some(60_000),
        bit_rate_kbps: Some(kbps),
        video: vec![video],
        audio: vec![audio],
        subtitles: vec![],
    }
}

const PQ: Hdr = Hdr {
    transfer: Transfer::Pq,
    hdr10plus: None,
    dolby_vision: None,
};

fn dv_profile_7() -> Hdr {
    Hdr {
        transfer: Transfer::Pq,
        hdr10plus: None,
        dolby_vision: Some(DolbyVision::from_config(7, 6, 6, true, true)),
    }
}

/// SDR H.264 in MP4, with AAC.
pub fn sdr_h264_mp4() -> MediaInfo {
    let v = video(VideoCodec::H264, 8, Hdr::SDR);
    film(Container::Mp4, 4_000, v, sound(AudioCodec::Aac, 2, false))
}

/// SDR H.264 in Matroska, with AAC.
pub fn sdr_h264_mkv() -> MediaInfo {
    let v = video(VideoCodec::H264, 8, Hdr::SDR);
    film(
        Container::Matroska,
        4_000,
        v,
        sound(AudioCodec::Aac, 2, false),
    )
}

/// HDR10 HEVC in Matroska, with E-AC-3.
pub fn hdr10_hevc_mkv() -> MediaInfo {
    let v = video(VideoCodec::Hevc, 10, PQ);
    film(
        Container::Matroska,
        40_000,
        v,
        sound(AudioCodec::Eac3, 6, false),
    )
}

/// Dolby Vision profile 7 in Matroska, with E-AC-3. A layer of unknown kind, as a plain probe gives.
pub fn dv_profile7_mkv() -> MediaInfo {
    let v = video(VideoCodec::Hevc, 10, dv_profile_7());
    film(
        Container::Matroska,
        40_000,
        v,
        sound(AudioCodec::Eac3, 6, false),
    )
}

/// Dolby Vision profile 7 in Matroska, with TrueHD Atmos.
pub fn dv_profile7_truehd_mkv() -> MediaInfo {
    let v = video(VideoCodec::Hevc, 10, dv_profile_7());
    film(
        Container::Matroska,
        60_000,
        v,
        sound(AudioCodec::TrueHd, 8, true),
    )
}

/// HDR10 HEVC in Matroska, with TrueHD Atmos.
pub fn truehd_hdr10_mkv() -> MediaInfo {
    let v = video(VideoCodec::Hevc, 10, PQ);
    film(
        Container::Matroska,
        60_000,
        v,
        sound(AudioCodec::TrueHd, 8, true),
    )
}

/// Every film in the golden table, by the name the file uses.
pub fn films() -> Vec<(&'static str, MediaInfo)> {
    vec![
        ("sdr_h264_mp4", sdr_h264_mp4()),
        ("sdr_h264_mkv", sdr_h264_mkv()),
        ("hdr10_hevc_mkv", hdr10_hevc_mkv()),
        ("dv_profile7_mkv", dv_profile7_mkv()),
        ("dv_profile7_truehd_mkv", dv_profile7_truehd_mkv()),
        ("truehd_hdr10_mkv", truehd_hdr10_mkv()),
    ]
}

/// A self-test's report with these encoders passing, written by hand, so nothing has to run. `(name, passes
/// at 10 bits)`. Everything else passes too: this is a server as good as its encoders.
pub fn report(encoders: &[(&str, bool)]) -> SelfTest {
    SelfTest {
        build: BuildInfo {
            version: "9.0.2".into(),
            licence: Licence::Lgpl,
            configuration: String::new(),
            encoders: BTreeSet::new(),
            filters: BTreeSet::new(),
            muxers: BTreeSet::new(),
        },
        encoders: encoders
            .iter()
            .map(|(name, ten_bit)| EncoderResult {
                info: *CANDIDATES.iter().find(|e| e.name == *name).unwrap(),
                status: EncoderStatus::Working {
                    fps: 300.0,
                    psnr_db: 40.0,
                },
                ten_bit: *ten_bit,
            })
            .collect(),
        tone_map: Ok(()),
        audio: vec![AudioCodec::Eac3, AudioCodec::Aac, AudioCodec::Ac3],
        can_package: true,
        plain_remux: Ok(()),
        dv_rewrite: Ok(()),
        matroska_stream: Ok(()),
        plain_matroska: Ok(()),
    }
}

/// A Mac: hardware H.264, and HEVC that passes at 10 bits.
pub fn mac_report() -> SelfTest {
    report(&[("hevc_videotoolbox", true), ("h264_videotoolbox", false)])
}

/// Our own build on a machine with no GPU: OpenH264 and nothing else.
pub fn software_report() -> SelfTest {
    report(&[("libopenh264", false)])
}

/// Knows files by name, and counts how often it's asked.
pub struct FakeProbe {
    pub films: HashMap<String, Result<MediaFacts, ProbeFailure>>,
    pub asked: AtomicUsize,
}

impl FakeProbe {
    pub fn new(films: impl IntoIterator<Item = (String, MediaInfo)>) -> Arc<FakeProbe> {
        Arc::new(FakeProbe {
            films: films
                .into_iter()
                .map(|(name, media)| {
                    let facts = MediaFacts {
                        media,
                        claimed_peak_nits: None,
                    };
                    (name, Ok(facts))
                })
                .collect(),
            asked: AtomicUsize::new(0),
        })
    }

    pub fn failing(name: &str, failure: ProbeFailure) -> Arc<FakeProbe> {
        Arc::new(FakeProbe {
            films: [(name.to_owned(), Err(failure))].into_iter().collect(),
            asked: AtomicUsize::new(0),
        })
    }

    pub fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }
}

#[async_trait::async_trait]
impl MediaProbe for FakeProbe {
    async fn probe(&self, path: &Path) -> Result<MediaFacts, ProbeFailure> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let name = path.file_name().unwrap().to_string_lossy();
        self.films
            .get(name.as_ref())
            .cloned()
            .unwrap_or(Err(ProbeFailure::Unreadable))
    }
}

/// A real manager and a FFmpeg that doesn't exist, with these abilities and these facts. A session starts
/// and has nothing to run, which is all a test of the route needs. Holds its folder for the test's length.
pub struct FakeServer {
    pub playback: Playback,
    pub folder: tempfile::TempDir,
}

pub fn fake_server(known: KnownAbilities, probe: Arc<dyn MediaProbe>) -> FakeServer {
    let folder = tempfile::tempdir().unwrap();
    let manager = SessionManager::new(
        FfmpegTools::beside(folder.path().join("no-such-ffmpeg")),
        folder.path().join("sessions"),
        SessionConfig::default(),
    );
    FakeServer {
        playback: Playback::new(Arc::new(manager))
            .with_abilities(known)
            .with_probe(probe),
        folder,
    }
}

/// A library with a folder of its own.
pub async fn library(app: &App, name: &str) -> Value {
    let folder = app.media.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    app.create_library(name, &folder).await
}

pub fn folder_of(library: &Value) -> std::path::PathBuf {
    library["folders"][0]["path"].as_str().unwrap().into()
}

/// A scan's row for what's on disk at this relative path.
pub async fn store_row(app: &App, library: &Value, relative: &str, container: &str) -> String {
    let path = folder_of(library).join(relative);
    let (size_bytes, modified_at_ms) = std::fs::metadata(&path).map_or((5, 5), |m| {
        (
            m.len() as i64,
            m.modified()
                .unwrap()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis() as i64,
        )
    });
    app.db
        .upsert_probed_file(ProbedFile {
            library_id: library["id"].as_str().unwrap().to_owned(),
            folder_id: library["folders"][0]["id"].as_str().unwrap().to_owned(),
            relative_path: relative.to_owned(),
            size_bytes,
            modified_at_ms,
            scan_id: "scan_test".to_owned(),
            probed_at_ms: 0,
            probe_error_code: None,
            fingerprint: None,
            embedded_tags_json: None,
            container: Some(container.to_owned()),
            duration_ms: Some(60_000),
            bit_rate_kbps: None,
            streams: vec![],
        })
        .await
        .unwrap()
}

/// Writes a file into the library, as a scan would have found it. Returns its ID.
pub async fn add_file(app: &App, library: &Value, relative: &str, bytes: &[u8]) -> String {
    let path = folder_of(library).join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, bytes).unwrap();
    store_row(app, library, relative, "matroska,webm").await
}

/// A small real Dolby Vision clip, because the rewrite routes read a film's keyframes when they start.
/// Nothing else looks inside the bytes.
pub fn clip() -> Vec<u8> {
    mp_dovi::synth::p7_clip(mp_dovi::synth::Layer::Mel, &[]).unwrap()
}

pub fn start_body(file_id: &str, caps: &DeviceCaps) -> Value {
    json!({"file_id": file_id, "capabilities": serde_json::to_value(caps).unwrap()})
}

impl App {
    /// `POST /api/v1/playback/sessions` as whoever holds this token.
    pub async fn start_session(
        &self,
        bearer: &str,
        body: Value,
    ) -> (axum::http::StatusCode, axum::http::HeaderMap, Value) {
        self.send(
            "POST",
            "/api/v1/playback/sessions",
            Some(body),
            Some(bearer),
        )
        .await
    }

    /// Lets a profile reach only these libraries.
    pub async fn grant(&self, profile_id: &str, library_ids: &[&str]) {
        let (status, _, body) = self
            .call(
                "PUT",
                &format!("/api/v1/profiles/{profile_id}/library-access"),
                Some(json!({"all_libraries": false, "library_ids": library_ids})),
                true,
            )
            .await;
        assert_eq!(status, axum::http::StatusCode::OK, "{body}");
    }

    /// Sets a child's profile's time windows as the owner (SRV-037). `null` is no limit, `[]` never.
    pub async fn set_time_windows(&self, profile_id: &str, windows: Value) -> Value {
        let (status, _, body) = self
            .call(
                "PUT",
                &format!("/api/v1/profiles/{profile_id}/time-windows"),
                Some(json!({"time_windows": windows})),
                true,
            )
            .await;
        assert_eq!(status, axum::http::StatusCode::OK, "{body}");
        body
    }

    /// Sets a profile's stream limit.
    pub async fn set_max_streams(&self, profile_id: &str, max: i64) {
        sqlx::query("UPDATE profiles SET max_streams = $1 WHERE id = $2")
            .bind(max)
            .bind(profile_id)
            .execute(self.db.pool())
            .await
            .unwrap();
    }
}
