//! Turning text subtitles into WebVTT (SRV-100), so any player that draws WebVTT can show them.
//!
//! **What comes in.** SubRip (`.srt`), SubStation Alpha (`.ass`, `.ssa`) and WebVTT, as bytes. A file
//! beside a film is read as it is. A track inside a film is pulled out by FFmpeg first (the API crate
//! does that), still as SubRip or SubStation Alpha text, and then comes through here the same way.
//! Picture subtitles (PGS, VobSub, DVB) are pictures, not text, and nothing here can turn them into text.
//!
//! **What goes out.** One WebVTT document, as UTF-8 text: the `WEBVTT` line, then one cue for each line
//! of dialogue, in the order they start, each with its start and end and its words. Nothing else: no
//! positions, no regions, no styles. SubStation Alpha's styling (fonts, colours, placement, karaoke and
//! drawings) is dropped, and only the words stay. SubRip's `<b>`, `<i>` and `<u>` stay, because WebVTT
//! has the same three. Any other tag is dropped. Everything else is written as text, with `&`, `<` and
//! `>` escaped, so nothing in a subtitle can become markup.
//!
//! **Written from the formats' public descriptions**, as the clean-room rule asks
//! (`docs/clean-room-note.md`): SubRip's numbered blocks with `HH:MM:SS,mmm --> HH:MM:SS,mmm`, the
//! `[Events]` section of SubStation Alpha with its `Format:` line and `Dialogue:` lines, and the
//! W3C WebVTT cue syntax. No other program's code was read.
//!
//! **Odd input is the normal case.** Subtitles are made by hand and by many tools. So a file that isn't
//! UTF-8 is read in the encoding its byte-order mark names, or as Windows-1252, which is what most old
//! SubRip files are in ([`decode_text`]). Missing blank lines, missing cue numbers, `.` where `,` should
//! be, one-digit hours, extra spaces and positions after the times are all taken. A cue whose times
//! can't be read, or that ends before it starts, is left out, and the rest still come through.

#![forbid(unsafe_code)]

mod ass;
mod cue;
mod srt;
mod text;

pub use ass::ass_to_webvtt;
pub use srt::srt_to_webvtt;
pub use text::decode_text;

/// The largest subtitle this crate is asked to read. A film's subtitles are well under 1 MB, and a long
/// SubStation Alpha file with karaoke rarely reaches 10 MB. Anything bigger isn't a subtitle.
pub const MAX_SUBTITLE_BYTES: u64 = 16 * 1024 * 1024;

/// A text subtitle format this crate reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextFormat {
    /// SubRip.
    Srt,
    /// SubStation Alpha, version 4 or 4+ (`.ssa`, `.ass`).
    Ass,
    /// WebVTT.
    WebVtt,
}

/// Why a subtitle couldn't become WebVTT.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConvertError {
    /// Larger than [`MAX_SUBTITLE_BYTES`].
    TooLarge,
    /// It says it's WebVTT, and doesn't start with `WEBVTT`.
    NotWebVtt,
}

/// Any text subtitle, as one WebVTT document.
pub fn to_webvtt(bytes: &[u8], format: TextFormat) -> Result<String, ConvertError> {
    if bytes.len() as u64 > MAX_SUBTITLE_BYTES {
        return Err(ConvertError::TooLarge);
    }
    let text = decode_text(bytes);
    match format {
        TextFormat::Srt => Ok(srt_to_webvtt(&text)),
        TextFormat::Ass => Ok(ass_to_webvtt(&text)),
        TextFormat::WebVtt => tidy_webvtt(&text),
    }
}

/// A WebVTT file, checked and tidied: its `WEBVTT` line is there, its lines end with `\n`, and nothing
/// that can't be in text is left in it. Its cues are passed on as written.
fn tidy_webvtt(text: &str) -> Result<String, ConvertError> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let first = text.lines().next().unwrap_or_default();
    let header_ok = first
        .strip_prefix("WEBVTT")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t']));
    if !header_ok {
        return Err(ConvertError::NotWebVtt);
    }
    let mut out = text;
    if !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webvtt_is_checked_and_passed_on() {
        let vtt = to_webvtt(
            b"WEBVTT\r\n\r\n00:00.000 --> 00:01.000\r\nHi",
            TextFormat::WebVtt,
        )
        .unwrap();
        assert_eq!(vtt, "WEBVTT\n\n00:00.000 --> 00:01.000\nHi\n");
        assert_eq!(
            to_webvtt(b"\xEF\xBB\xBFWEBVTT - a title\n", TextFormat::WebVtt).unwrap(),
            "WEBVTT - a title\n",
            "a byte-order mark and a header text"
        );
        assert_eq!(
            to_webvtt(
                b"1\n00:00:01,000 --> 00:00:02,000\nHi\n",
                TextFormat::WebVtt
            ),
            Err(ConvertError::NotWebVtt)
        );
        assert_eq!(
            to_webvtt(b"WEBVTTX\n", TextFormat::WebVtt),
            Err(ConvertError::NotWebVtt)
        );
    }

    #[test]
    fn nothing_too_large_is_read() {
        let big = vec![b'a'; MAX_SUBTITLE_BYTES as usize + 1];
        assert_eq!(
            to_webvtt(&big, TextFormat::Srt),
            Err(ConvertError::TooLarge)
        );
    }
}
