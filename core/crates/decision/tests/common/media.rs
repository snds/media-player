//! Files to test with. `library` reads what ffprobe really said about a reference-library file.
//! The rest are written by hand, including the rows the library has no legal file for.

use core_decision::Enhancement;
use core_mediainfo::*;

pub fn library(id: &str) -> MediaInfo {
    let path = format!(
        "{}/../mediainfo/tests/fixtures/{id}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn video(
    codec: VideoCodec,
    profile: &str,
    width: u32,
    height: u32,
    depth: u8,
    hdr: Hdr,
) -> VideoTrack {
    VideoTrack {
        index: 0,
        codec,
        profile: Some(profile.to_owned()),
        level: None,
        width,
        height,
        bit_depth: depth,
        frame_rate: Some(Rational::new(24, 1)),
        bit_rate_kbps: None,
        hdr,
        colour: ColourTags::default(),
    }
}

fn pq(plus: bool, dv: Option<DolbyVision>) -> Hdr {
    Hdr {
        transfer: Transfer::Pq,
        hdr10plus: Some(plus),
        dolby_vision: dv,
    }
}

pub fn h264_1080() -> VideoTrack {
    video(VideoCodec::H264, "High", 1920, 1080, 8, Hdr::SDR)
}
pub fn hevc_main10_sdr() -> VideoTrack {
    video(VideoCodec::Hevc, "Main 10", 1920, 1080, 10, Hdr::SDR)
}
pub fn hevc_4k_sdr() -> VideoTrack {
    video(VideoCodec::Hevc, "Main 10", 3840, 2160, 10, Hdr::SDR)
}
pub fn vc1_1080() -> VideoTrack {
    video(VideoCodec::Vc1, "Advanced", 1920, 1080, 8, Hdr::SDR)
}
pub fn hdr10_4k() -> VideoTrack {
    video(VideoCodec::Hevc, "Main 10", 3840, 2160, 10, pq(false, None))
}
pub fn hdr10plus_4k() -> VideoTrack {
    video(VideoCodec::Hevc, "Main 10", 3840, 2160, 10, pq(true, None))
}

pub fn hdr10_1080() -> VideoTrack {
    video(VideoCodec::Hevc, "Main 10", 1920, 1080, 10, pq(false, None))
}
pub fn hlg_4k() -> VideoTrack {
    video(
        VideoCodec::Hevc,
        "Main 10",
        3840,
        2160,
        10,
        Hdr {
            transfer: Transfer::Hlg,
            hdr10plus: Some(false),
            dolby_vision: None,
        },
    )
}
pub fn hlg_1080() -> VideoTrack {
    video(
        VideoCodec::Hevc,
        "Main 10",
        1920,
        1080,
        10,
        Hdr {
            transfer: Transfer::Hlg,
            hdr10plus: Some(false),
            dolby_vision: None,
        },
    )
}

fn dv(profile: u8, compat: u8, el: bool) -> DolbyVision {
    DolbyVision::from_config(profile, 6, compat, true, el)
}

pub fn dv_5() -> VideoTrack {
    video(
        VideoCodec::Hevc,
        "Main 10",
        3840,
        2160,
        10,
        pq(false, Some(dv(5, 0, false))),
    )
}
/// Profile 5, with whatever a badly written record or the frame tags claim about it.
pub fn dv_5_claiming(compat: u8, transfer: Transfer) -> VideoTrack {
    video(
        VideoCodec::Hevc,
        "Main 10",
        3840,
        2160,
        10,
        Hdr {
            transfer,
            hdr10plus: Some(false),
            dolby_vision: Some(dv(5, compat, false)),
        },
    )
}
/// Profile 10 with no compatible base layer. Like profile 5, it has no picture of its own.
pub fn dv_10_no_base() -> VideoTrack {
    video(
        VideoCodec::Hevc,
        "Main 10",
        3840,
        2160,
        10,
        pq(false, Some(dv(10, 0, false))),
    )
}
pub fn dv_81() -> VideoTrack {
    video(
        VideoCodec::Hevc,
        "Main 10",
        3840,
        2160,
        10,
        pq(false, Some(dv(8, 1, false))),
    )
}
pub fn dv_84() -> VideoTrack {
    video(
        VideoCodec::Hevc,
        "Main 10",
        3840,
        2160,
        10,
        Hdr {
            transfer: Transfer::Hlg,
            hdr10plus: Some(false),
            dolby_vision: Some(dv(8, 4, false)),
        },
    )
}
pub fn dv_10() -> VideoTrack {
    video(
        VideoCodec::Av1,
        "Main",
        3840,
        2160,
        10,
        pq(false, Some(dv(10, 1, false))),
    )
}
pub fn dv_7(layer: Enhancement) -> VideoTrack {
    let mut record = dv(7, 6, true);
    record.enhancement = layer;
    video(
        VideoCodec::Hevc,
        "Main 10",
        3840,
        2160,
        10,
        pq(false, Some(record)),
    )
}

pub fn at_rate(mut t: VideoTrack, num: u32, den: u32) -> VideoTrack {
    t.frame_rate = Some(Rational::new(num, den));
    t
}

fn audio(codec: AudioCodec, channels: u8) -> AudioTrack {
    AudioTrack {
        index: 0,
        codec,
        profile: None,
        channels,
        sample_rate_hz: Some(48_000),
        bit_rate_kbps: None,
        atmos: false,
        dts_x: false,
        language: Some("eng".to_owned()),
        default: false,
        commentary: false,
    }
}

pub fn aac_51() -> AudioTrack {
    audio(AudioCodec::Aac, 6)
}
pub fn ac3_51() -> AudioTrack {
    audio(AudioCodec::Ac3, 6)
}
pub fn eac3_51() -> AudioTrack {
    audio(AudioCodec::Eac3, 6)
}
pub fn eac3_joc() -> AudioTrack {
    AudioTrack {
        atmos: true,
        ..audio(AudioCodec::Eac3, 6)
    }
}
pub fn dts_51() -> AudioTrack {
    audio(AudioCodec::Dts, 6)
}
pub fn truehd_71() -> AudioTrack {
    audio(AudioCodec::TrueHd, 8)
}
pub fn truehd_atmos() -> AudioTrack {
    AudioTrack {
        atmos: true,
        ..audio(AudioCodec::TrueHd, 8)
    }
}
pub fn dtshd_ma() -> AudioTrack {
    audio(AudioCodec::DtsHdMa, 8)
}
pub fn dtsx() -> AudioTrack {
    AudioTrack {
        dts_x: true,
        ..audio(AudioCodec::DtsHdMa, 8)
    }
}

fn subtitle(format: SubFormat, forced: bool) -> SubtitleTrack {
    SubtitleTrack {
        index: 0,
        format,
        language: Some("eng".to_owned()),
        default: false,
        forced,
        hearing_impaired: false,
    }
}

pub fn srt() -> SubtitleTrack {
    subtitle(SubFormat::Srt, false)
}
pub fn ass() -> SubtitleTrack {
    subtitle(SubFormat::Ass, false)
}
pub fn pgs() -> SubtitleTrack {
    subtitle(SubFormat::Pgs, false)
}
pub fn vobsub() -> SubtitleTrack {
    subtitle(SubFormat::VobSub, false)
}
pub fn subtitle_vtt() -> SubtitleTrack {
    subtitle(SubFormat::WebVtt, false)
}
pub fn forced_pgs() -> SubtitleTrack {
    subtitle(SubFormat::Pgs, true)
}

fn file<const N: usize>(
    container: Container,
    v: VideoTrack,
    tracks: [AudioTrack; N],
    kbps: u32,
) -> MediaInfo {
    let mut next = 1;
    let mut v = v;
    v.index = 0;
    let audio = tracks
        .into_iter()
        .map(|mut a| {
            a.index = next;
            next += 1;
            a
        })
        .collect();
    MediaInfo {
        container,
        duration_ms: Some(7_200_000),
        bit_rate_kbps: Some(kbps),
        video: vec![v],
        audio,
        subtitles: vec![],
    }
}

pub fn mkv<const N: usize>(v: VideoTrack, tracks: [AudioTrack; N]) -> MediaInfo {
    file(Container::Matroska, v, tracks, 12_000)
}

pub fn mkv_at<const N: usize>(v: VideoTrack, tracks: [AudioTrack; N], kbps: u32) -> MediaInfo {
    file(Container::Matroska, v, tracks, kbps)
}

pub fn mp4<const N: usize>(v: VideoTrack, tracks: [AudioTrack; N]) -> MediaInfo {
    file(Container::Mp4, v, tracks, 12_000)
}

pub fn with_subs(mut m: MediaInfo, mut s: SubtitleTrack) -> MediaInfo {
    s.index = 50;
    m.subtitles.push(s);
    m
}

/// One row of the golden table.
#[derive(Debug)]
pub struct GoldenRow {
    pub id: String,
    /// `ffprobe` read a real file. `written` means no legal file exists, so facts are by hand.
    pub facts: &'static str,
    pub media: MediaInfo,
}

pub fn golden_rows() -> Vec<GoldenRow> {
    const LIBRARY: &[&str] = &[
        "V-H264-8",
        "V-H264-10",
        "V-HEVC-MAIN",
        "V-HEVC-MAIN10",
        "V-AV1-8",
        "V-AV1-10",
        "V-VP9-P0",
        "V-VP9-P2",
        "V-MPEG2",
        "H-HDR10",
        "H-HLG",
        "H-HDR10P",
        "DV-P5",
        "DV-P5-MP4",
        "DV-P81",
        "DV-P81-MP4",
        "DV-P84",
        "DV-P7-FEL-PLUMB",
        "DV-P7-MEL-PLUMB",
        "A-AAC",
        "A-AC3",
        "A-EAC3",
        "A-TRUEHD",
        "A-DTS",
        "A-FLAC",
        "A-OPUS",
        "A-MP3",
        "A-PCM",
        "A-ALAC",
        "S-SRT",
        "S-VTT",
        "S-ASS",
        "S-PGS",
        "S-VOBSUB",
        "S-DVB",
        "S-MOVTEXT",
        "S-FORCED",
        "S-SDH",
        "C-MKV",
        "C-MP4",
        "C-TS",
        "C-FPS-23976",
        "C-FPS-24",
        "C-FPS-25",
        "C-FPS-2997",
        "C-FPS-50",
        "C-FPS-5994",
        "C-VFR",
        "C-TRUNCATED",
        "C-NO-CUES",
        "C-HIGH-BITRATE",
        "C-VER-4K",
        "C-VER-1080",
        "C-PART-1",
        "C-PART-2",
    ];
    let mut rows: Vec<GoldenRow> = LIBRARY
        .iter()
        .map(|id| GoldenRow {
            id: (*id).to_owned(),
            facts: "ffprobe",
            media: library(id),
        })
        .collect();
    let mut written = |id: &str, media: MediaInfo| {
        rows.push(GoldenRow {
            id: id.to_owned(),
            facts: "written",
            media,
        });
    };
    written("V-VC1", mkv(vc1_1080(), [ac3_51()]));
    written("DV-P10", mkv(dv_10(), [aac_51()]));
    written(
        "DV-P7-FEL-REAL",
        mkv(dv_7(Enhancement::Fel), [truehd_atmos()]),
    );
    written("DV-P7-MEL-REAL", mkv(dv_7(Enhancement::Mel), [truehd_71()]));
    // Dolby Vision next to Atmos. No legal file has either real Atmos or real P7.
    written("DA-P81-JOC-MKV", mkv(dv_81(), [eac3_joc()]));
    written("DA-P81-JOC-MP4", mp4(dv_81(), [eac3_joc()]));
    written("DA-P81-THD-MKV", mkv(dv_81(), [truehd_atmos()]));
    written(
        "DA-P81-THD-JOC-MKV",
        mkv(dv_81(), [truehd_atmos(), eac3_joc()]),
    );
    written(
        "DA-P81-AC3-THD-MKV",
        mkv(dv_81(), [ac3_51(), truehd_atmos()]),
    );
    written("DA-P5-JOC-MP4", mp4(dv_5(), [eac3_joc()]));
    written("DA-P5-THD-MKV", mkv(dv_5(), [truehd_atmos()]));
    written("DA-P7-JOC-MKV", mkv(dv_7(Enhancement::Mel), [eac3_joc()]));
    written(
        "DA-P7-THD-MKV",
        mkv(dv_7(Enhancement::Mel), [truehd_atmos()]),
    );
    written(
        "DA-P7-THD-JOC-MKV",
        mkv(dv_7(Enhancement::Mel), [truehd_atmos(), eac3_joc()]),
    );
    written("A-EAC3-JOC", mkv(h264_1080(), [eac3_joc()]));
    written("A-TRUEHD-ATMOS", mkv(h264_1080(), [truehd_atmos()]));
    written("A-DTSHD-MA", mkv(h264_1080(), [dtshd_ma()]));
    written("A-DTSX", mkv(h264_1080(), [dtsx()]));
    rows
}
