//! The codec strings of RFC 6381, as HLS playlists and browsers' `canPlayType` want them.
//!
//! **Where these are best guesses.** ffprobe gives no HEVC tier or constraint bytes, so those are
//! `L` and `B0`, the usual values. It often gives no VP9 level, so that comes from the picture
//! size. A device check on these strings can be wrong in those details.
//!
//! Where ffprobe writes its own `mime_codec_string`, read from the stream's real bytes, the strings
//! here must equal it: `codec_strings_match_ffprobe_on_every_library_stream` checks that.

use crate::{AudioCodec, AudioTrack, DvBaseLayer, DvKind, VideoCodec, VideoTrack};

/// `dvh1` needs the parameter sets kept in the sample entry, as our MP4 output does. So does `hvc1`.
pub fn video(track: &VideoTrack) -> Option<String> {
    if let Some(dv) = track.hdr.dolby_vision {
        return dolby_vision(track, dv.profile, dv.level, dv.kind);
    }
    plain_video(track)
}

/// The string for the base layer alone, for a device that ignores Dolby Vision.
pub fn plain_video(track: &VideoTrack) -> Option<String> {
    let profile = track.profile.as_deref().unwrap_or("");
    match track.codec {
        VideoCodec::H264 => {
            let (idc, constraint) = match profile {
                // constraint_set0 and set1, as x264 writes and as ffprobe and the server's own
                // `avcC` reader see on the library (`avc1.42C00C`).
                "Constrained Baseline" => (0x42, 0xC0),
                "Baseline" => (0x42, 0x00),
                "Main" => (0x4D, 0x00),
                "High" => (0x64, 0x00),
                "High 10" => (0x6E, 0x00),
                "High 4:2:2" => (0x7A, 0x00),
                "High 4:4:4 Predictive" => (0xF4, 0x00),
                _ => return None,
            };
            Some(format!(
                "avc1.{idc:02X}{constraint:02X}{:02X}",
                track.level?
            ))
        }
        VideoCodec::Hevc => {
            let (idc, compat) = match profile {
                "Main" => (1, 6),
                "Main 10" => (2, 4),
                _ => return None,
            };
            Some(format!("hvc1.{idc}.{compat}.L{}.B0", track.level?))
        }
        VideoCodec::Av1 => {
            let idc = match profile {
                "Main" => 0,
                "High" => 1,
                "Professional" => 2,
                _ => return None,
            };
            Some(format!(
                "av01.{idc}.{:02}M.{:02}",
                track.level?, track.bit_depth
            ))
        }
        VideoCodec::Vp9 => {
            let idc = match profile {
                "Profile 0" => 0,
                "Profile 1" => 1,
                "Profile 2" => 2,
                "Profile 3" => 3,
                _ => return None,
            };
            Some(format!(
                "vp09.{idc:02}.{}.{:02}",
                vp9_level(track),
                track.bit_depth
            ))
        }
        VideoCodec::Mpeg2 => Some("mp4v.61".to_owned()),
        VideoCodec::Mpeg4 => Some("mp4v.20.9".to_owned()),
        _ => None,
    }
}

fn dolby_vision(track: &VideoTrack, profile: u8, level: u8, kind: DvKind) -> Option<String> {
    let fits = track
        .hdr
        .dolby_vision
        .is_some_and(|dv| dv.fits(track.codec));
    match (track.codec, kind) {
        // A profile on the wrong codec is a broken record: name the picture as what it is.
        _ if !fits => plain_video(track),
        (VideoCodec::Hevc, _) => Some(format!("dvh1.{profile:02}.{level:02}")),
        (VideoCodec::Av1, _) => Some(format!("dav1.{profile:02}.{level:02}")),
        (VideoCodec::H264, _) => Some(format!("dvav.{profile:02}.{level:02}")),
        _ => plain_video(track),
    }
}

/// HLS `SUPPLEMENTAL-CODECS` for Dolby Vision carried on a base layer other devices can play, with
/// `plain_video` as `CODECS`. The brand after the slash names that base, as in Dolby's public
/// ISOBMFF and HLS documents: `db1p` HDR10, `db2g` SDR, `db4h` HLG. So 8.1 is `dvh1.08.LL/db1p`
/// and 8.4 is `dvh1.08.LL/db4h`.
///
/// `None` with no base layer to fall back on (profile 5, 10.0), where `video` is the only string,
/// and for profile 7, which is rewritten to 8.1 before it's streamed (CORE-044).
pub fn dolby_vision_supplemental(track: &VideoTrack) -> Option<String> {
    let dv = track.hdr.dolby_vision?;
    if dv.kind == DvKind::P7 || !dv.fits(track.codec) {
        return None;
    }
    let brand = match dv.base_layer() {
        DvBaseLayer::Hdr10 => "db1p",
        DvBaseLayer::Sdr => "db2g",
        DvBaseLayer::Hlg => "db4h",
        DvBaseLayer::None => return None,
    };
    Some(format!("{}/{brand}", video(track)?))
}

fn vp9_level(track: &VideoTrack) -> u8 {
    let pixels = u64::from(track.width) * u64::from(track.height);
    let fast = track.frame_rate.is_some_and(|r| r.as_f64() > 31.0);
    match (pixels, fast) {
        (0..=921_600, false) => 31,
        (0..=921_600, true) => 40,
        (921_601..=2_228_224, false) => 40,
        (921_601..=2_228_224, true) => 41,
        (2_228_225..=8_912_896, false) => 50,
        (2_228_225..=8_912_896, true) => 51,
        (_, false) => 60,
        (_, true) => 61,
    }
}

pub fn audio(track: &AudioTrack) -> Option<String> {
    let text = match track.codec {
        AudioCodec::Aac => match track.profile.as_deref() {
            Some("HE-AAC") => "mp4a.40.5",
            Some("HE-AACv2") => "mp4a.40.29",
            _ => "mp4a.40.2",
        },
        AudioCodec::Ac3 => "ac-3",
        AudioCodec::Eac3 => "ec-3",
        AudioCodec::Flac => "flac",
        AudioCodec::Opus => "opus",
        AudioCodec::Mp3 => "mp4a.40.34",
        AudioCodec::Alac => "alac",
        AudioCodec::TrueHd => "mlpa",
        AudioCodec::Dts => "dtsc",
        AudioCodec::DtsHdHra => "dtsh",
        AudioCodec::DtsHdMa => "dtsl",
        AudioCodec::Vorbis => "vorbis",
        AudioCodec::Pcm | AudioCodec::Other => return None,
    };
    Some(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DolbyVision, Hdr, Rational};

    fn track(codec: VideoCodec, profile: &str, level: i32, depth: u8) -> VideoTrack {
        VideoTrack {
            index: 0,
            codec,
            profile: Some(profile.to_owned()),
            level: Some(level),
            width: 1920,
            height: 1080,
            bit_depth: depth,
            frame_rate: Some(Rational::new(24, 1)),
            bit_rate_kbps: None,
            hdr: Hdr::SDR,
            colour: Default::default(),
        }
    }

    // Worked by hand from RFC 6381 and each format's codec-string rules, not from this code.
    #[test]
    fn known_strings() {
        let v = |c, p, l, d| video(&track(c, p, l, d)).unwrap();
        assert_eq!(v(VideoCodec::H264, "High", 40, 8), "avc1.640028");
        assert_eq!(
            v(VideoCodec::H264, "Constrained Baseline", 30, 8),
            "avc1.42C01E"
        );
        assert_eq!(v(VideoCodec::H264, "Main", 31, 8), "avc1.4D001F");
        assert_eq!(v(VideoCodec::Hevc, "Main 10", 153, 10), "hvc1.2.4.L153.B0");
        assert_eq!(v(VideoCodec::Hevc, "Main", 120, 8), "hvc1.1.6.L120.B0");
        assert_eq!(v(VideoCodec::Av1, "Main", 8, 10), "av01.0.08M.10");
        assert_eq!(v(VideoCodec::Vp9, "Profile 2", -1, 10), "vp09.02.40.10");
    }

    #[test]
    fn dolby_vision_uses_its_own_prefix_and_the_base_layer_does_not() {
        let mut t = track(VideoCodec::Hevc, "Main 10", 153, 10);
        t.hdr.dolby_vision = Some(DolbyVision::from_config(5, 6, 0, true, false));
        assert_eq!(video(&t).unwrap(), "dvh1.05.06");
        assert_eq!(plain_video(&t).unwrap(), "hvc1.2.4.L153.B0");
        let mut t = track(VideoCodec::Av1, "Main", 8, 10);
        t.hdr.dolby_vision = Some(DolbyVision::from_config(10, 9, 1, true, false));
        assert_eq!(video(&t).unwrap(), "dav1.10.09");
    }

    // Brands worked by hand from Dolby's public HLS and ISOBMFF documents, not from this code.
    #[test]
    fn supplemental_codecs_name_the_base_layer_and_only_when_there_is_one() {
        let dv = |codec, profile: &str, p: u8, compat: u8| {
            let mut t = track(codec, profile, 153, 10);
            t.hdr.dolby_vision = Some(DolbyVision::from_config(p, 6, compat, true, p == 7));
            dolby_vision_supplemental(&t)
        };
        let hevc = VideoCodec::Hevc;
        assert_eq!(dv(hevc, "Main 10", 8, 1).unwrap(), "dvh1.08.06/db1p");
        assert_eq!(dv(hevc, "Main 10", 8, 2).unwrap(), "dvh1.08.06/db2g");
        assert_eq!(dv(hevc, "Main 10", 8, 4).unwrap(), "dvh1.08.06/db4h");
        assert_eq!(
            dv(VideoCodec::Av1, "Main", 10, 1).unwrap(),
            "dav1.10.06/db1p"
        );
        assert_eq!(
            dv(VideoCodec::Av1, "Main", 10, 4).unwrap(),
            "dav1.10.06/db4h"
        );
        // No base layer to fall back on, or rewritten before it's streamed.
        assert_eq!(dv(hevc, "Main 10", 5, 0), None);
        assert_eq!(dv(VideoCodec::Av1, "Main", 10, 0), None);
        assert_eq!(dv(hevc, "Main 10", 7, 6), None);
        // A profile on the wrong codec.
        assert_eq!(dv(VideoCodec::Av1, "Main", 8, 1), None);
        // No Dolby Vision at all.
        assert_eq!(
            dolby_vision_supplemental(&track(hevc, "Main 10", 153, 10)),
            None
        );
    }

    #[test]
    fn a_profile_on_the_wrong_codec_is_named_as_its_plain_picture() {
        let mut t = track(VideoCodec::Av1, "Main", 8, 10);
        t.hdr.dolby_vision = Some(DolbyVision::from_config(8, 6, 1, true, false));
        assert_eq!(video(&t).unwrap(), "av01.0.08M.10");
        let mut t = track(VideoCodec::Hevc, "Main 10", 153, 10);
        t.hdr.dolby_vision = Some(DolbyVision::from_config(10, 6, 1, true, false));
        assert_eq!(video(&t).unwrap(), "hvc1.2.4.L153.B0");
    }

    #[test]
    fn unknown_profiles_give_nothing_rather_than_a_wrong_string() {
        assert_eq!(plain_video(&track(VideoCodec::Hevc, "Rext", 120, 12)), None);
        assert_eq!(plain_video(&track(VideoCodec::Vc1, "Advanced", 3, 8)), None);
        let mut no_level = track(VideoCodec::H264, "High", 40, 8);
        no_level.level = None;
        assert_eq!(plain_video(&no_level), None);
    }
}
