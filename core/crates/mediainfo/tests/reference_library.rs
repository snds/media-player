//! CORE-041's acceptance: detect DV 5, 7, 8.x and 10, HDR10+ and HLG on the reference library.
//!
//! Inputs are real ffprobe output on the library's real files, recorded by
//! core/scripts/capture-probe-fixtures.py. Expected HDR classes below were written by hand from
//! each row's `case` text, not from this crate. The library is synthetic. It has no P10 file,
//! and no real P7 (manifest rows DV-P10, DV-P7-*-REAL), so those are only partly covered here.

use core_mediainfo::{
    AudioCodec, Container, DvBaseLayer, DvKind, Enhancement, MediaInfo, ParseError, Rational,
    SubFormat, Transfer, VideoCodec, parse,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn fixture(id: &str) -> MediaInfo {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/{id}.json"));
    parse(&std::fs::read_to_string(path).unwrap()).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn manifest() -> Vec<BTreeMap<String, String>> {
    let path = root().join("research/reference-media/manifest.csv");
    csv::Reader::from_path(path)
        .unwrap()
        .deserialize()
        .map(Result::unwrap)
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    Sdr,
    Hdr10,
    Hdr10Plus,
    Hlg,
    Dv(DvKind),
}

fn classify(info: &MediaInfo) -> Class {
    let v = info.main_video().unwrap();
    if let Some(dv) = v.hdr.dolby_vision {
        return Class::Dv(dv.kind);
    }
    match (v.hdr.transfer, v.hdr.hdr10plus) {
        (Transfer::Pq, Some(true)) => Class::Hdr10Plus,
        (Transfer::Pq, _) => Class::Hdr10,
        (Transfer::Hlg, _) => Class::Hlg,
        (Transfer::Sdr, _) => Class::Sdr,
    }
}

/// By hand, from the manifest's `case` column. Every other row with video is expected to be SDR.
fn expected_class(id: &str) -> Class {
    match id {
        "H-HDR10" => Class::Hdr10,
        "H-HLG" => Class::Hlg,
        "H-HDR10P" => Class::Hdr10Plus,
        "DV-P5" | "DV-P5-MP4" => Class::Dv(DvKind::P5),
        "DV-P81" | "DV-P81-MP4" => Class::Dv(DvKind::P8_1),
        "DV-P84" => Class::Dv(DvKind::P8_4),
        "DV-P7-FEL-PLUMB" | "DV-P7-MEL-PLUMB" => Class::Dv(DvKind::P7),
        _ => Class::Sdr,
    }
}

#[test]
fn hdr_and_dolby_vision_detection_is_right_on_every_library_file_with_video() {
    let mut checked = 0;
    let mut hdr_rows = 0;
    for row in manifest() {
        let id = &row["id"];
        if row["file"].is_empty() || id == "C-BROKEN-MOOV" || id == "S-CEA608-SCC" {
            continue;
        }
        let info = fixture(id);
        if info.main_video().is_none() {
            continue;
        }
        let expected = expected_class(id);
        assert_eq!(classify(&info), expected, "{id}");
        checked += 1;
        hdr_rows += usize::from(expected != Class::Sdr);
    }
    assert_eq!(
        hdr_rows, 10,
        "all HDR and DV rows that have files were reached"
    );
    eprintln!("classified {checked} files, {hdr_rows} of them HDR or DV");
}

/// Reads the manifest's `expected` column, which was checked against ffprobe on its own.
#[test]
fn facts_match_the_manifests_expected_column() {
    let mut compared = 0;
    for row in manifest() {
        let id = &row["id"];
        let expected = &row["expected"];
        if expected.is_empty() || expected == "nofacts" {
            continue;
        }
        let info = fixture(id);
        for check in expected.split(';') {
            let (key, want) = check.split_once('=').unwrap();
            let v = info.main_video();
            let a = info.audio.first();
            let s = info.subtitles.first();
            let dv = v.and_then(|v| v.hdr.dolby_vision);
            let got: Option<String> = match key {
                "v.codec_name" => v.map(|v| match v.codec {
                    VideoCodec::H264 => "h264".into(),
                    VideoCodec::Hevc => "hevc".into(),
                    VideoCodec::Av1 => "av1".into(),
                    VideoCodec::Vp9 => "vp9".into(),
                    VideoCodec::Mpeg2 => "mpeg2video".into(),
                    other => format!("{other:?}"),
                }),
                "v.pix_fmt" => v.map(|v| {
                    if v.bit_depth == 10 {
                        "yuv420p10le".into()
                    } else {
                        "yuv420p".to_owned()
                    }
                }),
                "v.profile" => v.and_then(|v| v.profile.clone()),
                "v.color_transfer" => v.map(|v| match v.hdr.transfer {
                    Transfer::Pq => "smpte2084".into(),
                    Transfer::Hlg => "arib-std-b67".into(),
                    Transfer::Sdr => "sdr".into(),
                }),
                "v.dv_profile" => dv.map(|d| d.profile.to_string()),
                "v.dv_bl_signal_compatibility_id" => dv.map(|d| d.bl_compatibility.to_string()),
                "v.el_present_flag" => {
                    dv.map(|d| u8::from(d.enhancement != Enhancement::None).to_string())
                }
                "v.width" => v.map(|v| v.width.to_string()),
                "v.r_frame_rate" => v
                    .and_then(|v| v.frame_rate)
                    .map(|r| format!("{}/{}", r.num, r.den)),
                "a.codec_name" => a.map(|a| match a.codec {
                    AudioCodec::Aac => "aac".into(),
                    AudioCodec::Ac3 => "ac3".into(),
                    AudioCodec::Eac3 => "eac3".into(),
                    AudioCodec::TrueHd => "truehd".into(),
                    AudioCodec::Dts => "dts".into(),
                    AudioCodec::Flac => "flac".into(),
                    AudioCodec::Opus => "opus".into(),
                    AudioCodec::Mp3 => "mp3".into(),
                    AudioCodec::Pcm => "pcm_s24le".into(),
                    AudioCodec::Alac => "alac".into(),
                    other => format!("{other:?}"),
                }),
                "a.channels" => a.map(|a| a.channels.to_string()),
                "s.codec_name" => s.map(|s| match s.format {
                    SubFormat::Srt => "subrip".into(),
                    SubFormat::WebVtt => "webvtt".into(),
                    SubFormat::Ass => "ass".into(),
                    SubFormat::Pgs => "hdmv_pgs_subtitle".into(),
                    SubFormat::VobSub => "dvd_subtitle".into(),
                    SubFormat::Dvb => "dvb_subtitle".into(),
                    SubFormat::MovText => "mov_text".into(),
                    other => format!("{other:?}"),
                }),
                "s.disp_forced" => s.map(|s| u8::from(s.forced).to_string()),
                "s.disp_hearing_impaired" => s.map(|s| u8::from(s.hearing_impaired).to_string()),
                "f.format_name" => Some(
                    match info.container {
                        Container::Matroska | Container::WebM => "matroska,webm",
                        Container::Mp4 => "mov,mp4,m4a,3gp,3g2,mj2",
                        Container::MpegTs => "mpegts",
                        _ => "other",
                    }
                    .to_owned(),
                ),
                // Facts we don't model: attachments and the raw MP4 tag.
                "t.codec_type" | "v.color_primaries" | "v.codec_tag_string" => continue,
                other => panic!("{id}: no mapping for manifest key {other}"),
            };
            assert_eq!(got.as_deref(), Some(want), "{id}: {key}");
            compared += 1;
        }
    }
    assert!(compared >= 70, "only {compared} facts compared");
    eprintln!("compared {compared} manifest facts");
}

#[test]
fn every_library_file_has_a_fixture_or_is_the_known_broken_one() {
    for row in manifest() {
        if row["file"].is_empty() || row["id"] == "C-BROKEN-MOOV" {
            continue;
        }
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("tests/fixtures/{}.json", row["id"]));
        assert!(
            path.exists(),
            "{}: rerun capture-probe-fixtures.py",
            row["id"]
        );
    }
}

#[test]
fn profile_7_says_a_layer_exists_and_does_not_guess_which_kind() {
    for id in ["DV-P7-FEL-PLUMB", "DV-P7-MEL-PLUMB"] {
        let dv = fixture(id).main_video().unwrap().hdr.dolby_vision.unwrap();
        assert_eq!(dv.enhancement, Enhancement::Unknown, "{id}");
        assert_eq!(dv.base_layer(), DvBaseLayer::Hdr10, "{id}");
        assert!(dv.rpu_present);
    }
}

#[test]
fn webm_and_matroska_are_told_apart_by_file_name() {
    assert_eq!(fixture("V-VP9-P0").container, Container::WebM);
    assert_eq!(fixture("C-MKV").container, Container::Matroska);
}

#[test]
fn mkv_frame_rate_noise_still_reads_as_the_standard_rate() {
    let rate = fixture("C-FPS-5994")
        .main_video()
        .unwrap()
        .frame_rate
        .unwrap();
    assert_eq!(rate.nominal(), Rational::new(60000, 1001));
}

// The rows the library has no file for. These JSON shapes follow ffprobe's documented form, and
// NOT a real file, so they show the logic only. A real file could still surprise us.
fn stream_json(extra: &str) -> String {
    format!(
        r#"{{"format":{{"format_name":"matroska,webm","filename":"x.mkv"}},"streams":[{extra}]}}"#
    )
}

#[test]
fn profile_10_on_av1_from_a_written_example_not_a_real_file() {
    let json = stream_json(
        r#"{"index":0,"codec_type":"video","codec_name":"av1","profile":"Main","level":8,"pix_fmt":"yuv420p10le","width":3840,"height":2160,
            "side_data_list":[{"side_data_type":"DOVI configuration record","dv_profile":10,"dv_level":9,"rpu_present_flag":1,"el_present_flag":0,"bl_present_flag":1,"dv_bl_signal_compatibility_id":1}]}"#,
    );
    let dv = parse(&json).unwrap().video[0].hdr.dolby_vision.unwrap();
    assert_eq!((dv.kind, dv.profile, dv.level), (DvKind::P10, 10, 9));
    assert_eq!(dv.base_layer(), DvBaseLayer::Hdr10);
}

#[test]
fn atmos_and_dts_variants_from_written_examples_not_real_files() {
    let audio = |codec: &str, profile: &str| {
        let json = stream_json(&format!(
            r#"{{"index":0,"codec_type":"audio","codec_name":"{codec}","profile":"{profile}","channels":8}}"#
        ));
        parse(&json).unwrap().audio.remove(0)
    };
    let joc = audio("eac3", "Dolby Digital Plus + Dolby Atmos");
    assert!(joc.atmos && joc.codec == AudioCodec::Eac3);
    let thd = audio("truehd", "Dolby TrueHD + Dolby Atmos");
    assert!(thd.atmos && thd.codec == AudioCodec::TrueHd);
    let dtsx = audio("dts", "DTS-HD MA + DTS:X");
    assert!(dtsx.dts_x && dtsx.codec == AudioCodec::DtsHdMa);
    assert_eq!(audio("dts", "DTS-HD HRA").codec, AudioCodec::DtsHdHra);
    assert_eq!(audio("dts", "DTS").codec, AudioCodec::Dts);
    let plain = audio("eac3", "");
    assert!(!plain.atmos);
}

#[test]
fn cover_art_is_not_the_video() {
    let json = stream_json(
        r#"{"index":0,"codec_type":"video","codec_name":"mjpeg","disposition":{"attached_pic":1}},
           {"index":1,"codec_type":"audio","codec_name":"flac","channels":2}"#,
    );
    let info = parse(&json).unwrap();
    assert!(info.main_video().is_none());
    assert_eq!(info.audio[0].index, 1);
}

#[test]
fn without_frames_hdr10plus_is_unknown_rather_than_no() {
    let json = stream_json(
        r#"{"index":0,"codec_type":"video","codec_name":"hevc","color_transfer":"smpte2084"}"#,
    );
    assert_eq!(parse(&json).unwrap().video[0].hdr.hdr10plus, None);
}

#[test]
fn bad_input_is_an_error_or_a_blank_never_a_panic() {
    assert_eq!(parse("not json"), Err(ParseError::NotJson));
    assert_eq!(parse("[1,2]"), Err(ParseError::NotJson));
    assert_eq!(parse("{}"), Err(ParseError::NoStreams));
    assert_eq!(parse(r#"{"streams":[]}"#), Err(ParseError::NoStreams));
    assert_eq!(
        parse(&" ".repeat(9 * 1024 * 1024)),
        Err(ParseError::TooLarge)
    );
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    assert_eq!(parse(&deep), Err(ParseError::NotJson));
    // Every field has the wrong type or a silly value.
    let json = r#"{"format":{"duration":"NaN","bit_rate":-5,"format_name":7},"streams":[
        {"index":"x","codec_type":"video","codec_name":9,"width":-1,"height":1e99,"level":"q",
         "r_frame_rate":"0/0","pix_fmt":null,"side_data_list":[{"side_data_type":"DOVI configuration record","dv_profile":999}],
         "disposition":"nope","tags":[]},
        {"codec_type":"audio","channels":100000,"sample_rate":"abc"},
        "not an object"]}"#;
    let info = parse(json).unwrap();
    assert_eq!(info.video[0].codec, VideoCodec::Other);
    assert_eq!(info.video[0].hdr.dolby_vision, None);
    assert_eq!(info.video[0].frame_rate, None);
    assert_eq!(info.audio[0].channels, u8::MAX);
    assert_eq!(info.duration_ms, None);
}

/// ffprobe writes its own `mime_codec_string` for some streams, read from the stream's real bytes
/// (the `avcC`, the AV1 sequence header). Ours is worked out from the parsed facts, so the two are
/// separate readings: they must agree on every library stream where ffprobe has one.
#[test]
fn codec_strings_match_ffprobe_on_every_library_stream() {
    use core_mediainfo::codec_string;
    let mut compared = 0;
    for row in manifest() {
        let id = &row["id"];
        if row["file"].is_empty() || id == "C-BROKEN-MOOV" {
            continue;
        }
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/{id}.json"));
        let raw: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let info = fixture(id);
        for stream in raw["streams"].as_array().unwrap() {
            let Some(theirs) = stream["mime_codec_string"].as_str() else {
                continue;
            };
            let index = stream["index"].as_u64().unwrap() as u32;
            let ours = match stream["codec_type"].as_str() {
                Some("video") => info
                    .video
                    .iter()
                    .find(|v| v.index == index)
                    .and_then(codec_string::video),
                Some("audio") => info
                    .audio
                    .iter()
                    .find(|a| a.index == index)
                    .and_then(codec_string::audio),
                _ => continue,
            };
            // RFC 6381 hex digits don't depend on case. ffprobe writes them in lower case, and
            // AV1's tier letter in upper case.
            assert_eq!(
                ours.map(|s| s.to_ascii_lowercase()),
                Some(theirs.to_ascii_lowercase()),
                "{id} stream {index}"
            );
            compared += 1;
        }
    }
    assert!(compared >= 60, "only {compared} codec strings compared");
    eprintln!("compared {compared} codec strings with ffprobe's");
}

/// By hand from Dolby's public HLS and ISOBMFF documents: the base layer goes in `CODECS`, Dolby
/// Vision and its base's brand in `SUPPLEMENTAL-CODECS`. The library's files say level 1.
#[test]
fn dolby_vision_codec_strings_on_the_library() {
    use core_mediainfo::codec_string::{dolby_vision_supplemental, plain_video, video};
    let strings = |id: &str| {
        let info = fixture(id);
        let v = info.main_video().unwrap();
        (
            video(v).unwrap(),
            plain_video(v).unwrap(),
            dolby_vision_supplemental(v),
        )
    };
    let hevc = "hvc1.2.4.L93.B0".to_owned();
    for id in ["DV-P5", "DV-P5-MP4"] {
        assert_eq!(
            strings(id),
            ("dvh1.05.01".into(), hevc.clone(), None),
            "{id}"
        );
    }
    for id in ["DV-P81", "DV-P81-MP4"] {
        let want = Some("dvh1.08.01/db1p".to_owned());
        assert_eq!(
            strings(id),
            ("dvh1.08.01".into(), hevc.clone(), want),
            "{id}"
        );
    }
    let want = Some("dvh1.08.01/db4h".to_owned());
    assert_eq!(strings("DV-P84"), ("dvh1.08.01".into(), hevc.clone(), want));
    for id in ["DV-P7-FEL-PLUMB", "DV-P7-MEL-PLUMB"] {
        assert_eq!(
            strings(id),
            ("dvh1.07.01".into(), hevc.clone(), None),
            "{id}"
        );
    }
    for id in ["H-HDR10", "H-HDR10P", "H-HLG"] {
        assert_eq!(strings(id), (hevc.clone(), hevc.clone(), None), "{id}");
    }
}

/// Each profile belongs to one codec. A record on the wrong one is kept, but as `Other`, so the
/// decision plays the base layer. Written examples in ffprobe's form, not real files.
#[test]
fn a_dolby_vision_profile_on_the_wrong_codec_is_not_believed() {
    let dv = |codec: &str, profile: &str, dv_profile: u8, compat: u8| {
        let json = stream_json(&format!(
            r#"{{"index":0,"codec_type":"video","codec_name":"{codec}","profile":"{profile}","level":8,"pix_fmt":"yuv420p10le","width":3840,"height":2160,
                "side_data_list":[{{"side_data_type":"DOVI configuration record","dv_profile":{dv_profile},"dv_level":6,"rpu_present_flag":1,"el_present_flag":0,"bl_present_flag":1,"dv_bl_signal_compatibility_id":{compat}}}]}}"#
        ));
        parse(&json).unwrap().video[0].hdr.dolby_vision.unwrap()
    };
    let wrong = [
        ("av1", "Main", 8, 1, DvBaseLayer::Hdr10),
        ("av1", "Main", 5, 0, DvBaseLayer::None),
        ("av1", "Main", 7, 6, DvBaseLayer::Hdr10),
        ("hevc", "Main 10", 10, 1, DvBaseLayer::Hdr10),
        ("hevc", "Main 10", 9, 2, DvBaseLayer::Sdr),
        ("h264", "High", 8, 4, DvBaseLayer::Hlg),
        ("vp9", "Profile 2", 8, 1, DvBaseLayer::Hdr10),
    ];
    for (codec, profile, p, compat, base) in wrong {
        let record = dv(codec, profile, p, compat);
        assert_eq!(record.kind, DvKind::Other, "profile {p} on {codec}");
        assert_eq!(record.profile, p, "the record is kept");
        assert_eq!(record.base_layer(), base, "profile {p} on {codec}");
    }
    let right = [
        ("hevc", "Main 10", 5, 0, DvKind::P5),
        ("hevc", "Main 10", 7, 6, DvKind::P7),
        ("hevc", "Main 10", 8, 1, DvKind::P8_1),
        ("hevc", "Main 10", 8, 4, DvKind::P8_4),
        ("av1", "Main", 10, 1, DvKind::P10),
        ("av1", "Main", 10, 0, DvKind::P10),
    ];
    for (codec, profile, p, compat, kind) in right {
        assert_eq!(
            dv(codec, profile, p, compat).kind,
            kind,
            "profile {p} on {codec}"
        );
    }
}

/// CORE-165: the colour tags as ffprobe wrote them, on files whose tags we know.
#[test]
fn colour_tags_are_read_from_the_reference_library() {
    use core_mediainfo::{ColourRange, Matrix, Primaries};
    for id in ["H-HDR10", "H-HDR10P", "H-HLG", "DV-P5", "DV-P81", "DV-P84"] {
        let info = fixture(id);
        let colour = info.main_video().unwrap().colour;
        assert_eq!(colour.primaries, Primaries::Bt2020, "{id}");
        assert_eq!(colour.matrix, Matrix::Bt2020Ncl, "{id}");
        assert_eq!(colour.range, ColourRange::Limited, "{id}");
        assert!(!colour.pq_inferred, "{id} has a transfer tag");
    }
    let plain = fixture("V-H264-8").main_video().unwrap().colour;
    assert_eq!(plain.primaries, Primaries::Unspecified);
    assert_eq!(plain.matrix, Matrix::Unspecified);
    assert_eq!(plain.range, ColourRange::Limited);
}
