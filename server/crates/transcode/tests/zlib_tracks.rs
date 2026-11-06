//! SRV-278: our FFmpeg must read Matroska tracks stored with zlib compression. mkvmerge compresses
//! PGS subtitles that way by default, so real Blu-ray remuxes are full of them.
//!
//! An FFmpeg without zlib still lists such a track, with the right format name, and still exits 0. So
//! these tests check what only a working build can do: read the bitmap's size and decode the pictures.
//!
//! The clip is `fixtures/zlib-pgs.mkv`, 6 KB and entirely synthetic. `fixtures/make-zlib-pgs.py` made
//! it, using mkvmerge, which these tests can't depend on (DR-51).
//!
//! The FFmpeg comes from the same places as `hdr_to_sdr.rs`: `scripts/build-ffmpeg-lgpl.sh`, or
//! `MP_TEST_FFMPEG`. With neither, each test prints SKIPPED and passes, so a green run on such a machine
//! proves nothing here. `MP_REQUIRE_TRANSCODE=1` turns the skip into a failure.

use std::path::{Path, PathBuf};
use std::time::Duration;

use core_mediainfo::SubFormat;
use mp_transcode::FfmpegTools;
use mp_transcode::ffmpeg::capture_for;
use mp_transcode::pipeline::probe_source;
use serde_json::Value;

/// The clip's PGS track is the second stream, with two pictures and two "clear the screen" events.
const TRACK: &str = "s:0";
const PICTURES: usize = 2;
const WIDTH: i64 = 320;
const HEIGHT: i64 = 180;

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

fn clip() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/zlib-pgs.mkv")
}

/// Runs ffprobe on the clip's PGS track. Returns its JSON and what it said on stderr.
async fn probe_track(tools: &FfmpegTools, what: &[&str]) -> (Value, String) {
    let path = clip().to_string_lossy().into_owned();
    let mut args = vec!["-v", "warning", "-of", "json", "-select_streams", TRACK];
    args.extend_from_slice(what);
    args.push(&path);
    let run = capture_for(&tools.ffprobe, args, Duration::from_secs(20))
        .await
        .unwrap();
    assert!(run.success, "ffprobe failed: {}", run.stderr);
    (serde_json::from_str(&run.stdout).unwrap(), run.stderr)
}

/// Without this, swapping in an uncompressed clip would let a build with no zlib pass.
#[test]
fn the_clip_really_is_compressed() {
    let bytes = std::fs::read(clip()).unwrap();
    let has = |id: &[u8]| bytes.windows(id.len()).any(|w| w == id);
    // Matroska's ContentEncodings and ContentCompression element IDs.
    assert!(has(&[0x6D, 0x80]) && has(&[0x50, 0x34]));
    assert!(bytes.len() < 100 * 1024);
}

#[tokio::test]
async fn a_zlib_compressed_pgs_track_has_a_readable_size() {
    let Some(tools) = tools() else { return };
    let (json, stderr) = probe_track(&tools, &["-show_streams"]).await;
    let stream = &json["streams"][0];
    assert_eq!(stream["codec_name"], "hdmv_pgs_subtitle");
    // The size is only known once the compressed data has been read.
    assert_eq!(
        (stream["width"].as_i64(), stream["height"].as_i64()),
        (Some(WIDTH), Some(HEIGHT)),
        "FFmpeg can't read the track, so it's probably built without zlib: {stderr}"
    );
    assert!(
        !stderr.contains("Unsupported encoding type"),
        "built without zlib: {stderr}"
    );
}

#[tokio::test]
async fn a_zlib_compressed_pgs_track_decodes_to_pictures() {
    let Some(tools) = tools() else { return };
    let (json, stderr) = probe_track(&tools, &["-show_frames"]).await;
    let pictures = json["frames"].as_array().map_or(0, |frames| {
        frames.iter().filter(|f| f["num_rects"] == 1).count()
    });
    assert_eq!(
        pictures, PICTURES,
        "FFmpeg can't read the track, so it's probably built without zlib: {stderr}"
    );
}

/// The way the product sees the track. This passes without zlib too, which is why the tests above exist.
#[tokio::test]
async fn probe_source_lists_the_track() {
    let Some(tools) = tools() else { return };
    let (media, _) = probe_source(&tools, &clip()).await.unwrap();
    assert_eq!(media.subtitles.len(), 1);
    assert_eq!(media.subtitles[0].format, SubFormat::Pgs);
    assert_eq!(media.subtitles[0].language.as_deref(), Some("eng"));
}
