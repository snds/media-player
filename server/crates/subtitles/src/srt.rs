//! SubRip to WebVTT.
//!
//! A SubRip file is blocks of: a number, a line `start --> end`, then the words, then a blank line.
//! Real files skip the number, skip the blank line, put `.` for `,`, add positions after the times
//! (`X1:100 X2:200 ...`), and carry `<font>` tags and SubStation-style `{\an8}` codes. All of that is
//! taken. The times line is what starts a cue, so a missing blank line or number loses nothing.

use crate::cue::{Cue, cue_text, parse_time, push_escaped, write_webvtt};

/// The start and end on a SubRip times line, or `None` if it isn't one. Anything after the end time,
/// such as a position, is ignored.
fn times_line(line: &str) -> Option<(u64, u64)> {
    let (start, end) = line.split_once("-->")?;
    let start = parse_time(start)?;
    let end = parse_time(end.split_whitespace().next()?)?;
    Some((start, end))
}

/// Whether a line is only a cue number.
fn is_number(line: &str) -> bool {
    let line = line.trim();
    !line.is_empty() && line.bytes().all(|b| b.is_ascii_digit())
}

/// A SubRip file as WebVTT.
pub fn srt_to_webvtt(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    let mut cues = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let Some((start_ms, end_ms)) = times_line(lines[at]) else {
            at += 1;
            continue;
        };
        at += 1;
        let first = at;
        // The words run to a blank line, or to the next cue when the blank line is missing: a times line,
        // or a number with a times line under it.
        while at < lines.len() && !lines[at].trim().is_empty() && times_line(lines[at]).is_none() {
            let numbered_cue_next =
                is_number(lines[at]) && lines.get(at + 1).is_some_and(|l| times_line(l).is_some());
            if numbered_cue_next {
                break;
            }
            at += 1;
        }
        let words: Vec<String> = lines[first..at].iter().map(|l| words_of(l)).collect();
        if let Some(text) = cue_text(words.iter().map(String::as_str)) {
            cues.push(Cue {
                start_ms,
                end_ms,
                text,
            });
        }
    }
    write_webvtt(cues)
}

/// The tags WebVTT shares with SubRip. They stay, in lower case.
const KEPT_TAGS: [&str; 6] = ["b", "/b", "i", "/i", "u", "/u"];

/// One line of SubRip words as WebVTT cue text: `<b>`, `<i>` and `<u>` kept, every other tag and every
/// `{...}` code dropped, and everything else escaped.
fn words_of(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        match c {
            '<' => {
                if let Some(end) = rest.find('>') {
                    let inner = rest[1..end].trim().to_ascii_lowercase();
                    let looks_like_a_tag = inner
                        .trim_start_matches('/')
                        .starts_with(|c: char| c.is_ascii_alphabetic());
                    if looks_like_a_tag {
                        if KEPT_TAGS.contains(&inner.as_str()) {
                            out.push('<');
                            out.push_str(&inner);
                            out.push('>');
                        }
                        rest = &rest[end + 1..];
                        continue;
                    }
                }
                push_escaped(&mut out, c);
                rest = &rest[1..];
            }
            '{' if rest.starts_with("{\\") => match rest.find('}') {
                Some(end) => rest = &rest[end + 1..],
                None => {
                    push_escaped(&mut out, c);
                    rest = &rest[1..];
                }
            },
            other => {
                push_escaped(&mut out, other);
                rest = &rest[other.len_utf8()..];
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ordinary_file() {
        let srt = "1\n00:00:01,000 --> 00:00:02,500\nHello.\n\n2\n00:00:03,000 --> 00:00:04,000\nTwo\nlines\n";
        assert_eq!(
            srt_to_webvtt(srt),
            "WEBVTT\n\n00:00:01.000 --> 00:00:02.500\nHello.\n\n00:00:03.000 --> 00:00:04.000\nTwo\nlines\n"
        );
    }

    #[test]
    fn timing_is_kept_to_the_millisecond_past_an_hour() {
        let srt = "1\n01:59:59,999 --> 02:00:00,001\nLate\n";
        assert_eq!(
            srt_to_webvtt(srt),
            "WEBVTT\n\n01:59:59.999 --> 02:00:00.001\nLate\n"
        );
    }

    /// What real files do: Windows line ends, no numbers, no blank line between two cues, `.` for `,`,
    /// a one-digit hour, spaces, positions after the times, a cue with no words, a cue whose times are
    /// broken, and one that ends before it starts.
    #[test]
    fn odd_input_is_taken() {
        let srt = concat!(
            "\r\n\r\n",
            "1\r\n00:00:05,000 --> 00:00:06,000\r\nFifth\r\n",
            "2\r\n00:00:01,000 --> 00:00:02,000 X1:100 X2:200 Y1:10 Y2:20\r\nFirst\r\n",
            "00:00:03.5-->0:00:04\r\nNo number, no blank line\r\n",
            "\r\n7\r\n00:00:07,000 --> 00:00:08,000\r\n\r\n",
            "8\r\n00:00:09,000 --> 00:00:xx,000\r\nBroken times\r\n\r\n",
            "9\r\n00:00:11,000 --> 00:00:10,000\r\nBackwards\r\n\r\n",
            "10\r\n  00:00:12,000  -->  00:00:13,000  \r\n   Spaced   \r\n",
        );
        assert_eq!(
            srt_to_webvtt(srt),
            concat!(
                "WEBVTT\n",
                "\n00:00:01.000 --> 00:00:02.000\nFirst\n",
                "\n00:00:03.500 --> 00:00:04.000\nNo number, no blank line\n",
                "\n00:00:05.000 --> 00:00:06.000\nFifth\n",
                "\n00:00:12.000 --> 00:00:13.000\nSpaced\n",
            )
        );
    }

    #[test]
    fn a_number_as_the_words_stays() {
        let srt =
            "1\n00:00:01,000 --> 00:00:02,000\n42\n\n2\n00:00:03,000 --> 00:00:04,000\nNext\n";
        assert!(srt_to_webvtt(srt).contains("00:00:02.000\n42\n"));
    }

    #[test]
    fn tags_are_kept_dropped_or_escaped() {
        let srt = concat!(
            "1\n00:00:01,000 --> 00:00:02,000\n",
            "<I>Hi</I> <font color=\"#ff0000\">red</font> {\\an8}top & 1 < 2 > 0\n",
            "<script>x</script> <3 a-->b\n",
        );
        assert_eq!(
            srt_to_webvtt(srt),
            concat!(
                "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\n",
                "<i>Hi</i> red top &amp; 1 &lt; 2 &gt; 0\n",
                "x &lt;3 a--&gt;b\n",
            )
        );
    }

    #[test]
    fn nothing_readable_is_an_empty_document() {
        assert_eq!(srt_to_webvtt(""), "WEBVTT\n");
        assert_eq!(srt_to_webvtt("not a subtitle\n\x00\x01"), "WEBVTT\n");
    }
}
