//! SubStation Alpha (`.ssa`, `.ass`) to WebVTT, keeping only the words.
//!
//! The dialogue is in the `[Events]` section. Its `Format:` line names the fields of each `Dialogue:`
//! line in order, and `Text` is always last, so the text keeps any commas it has. Times are
//! `H:MM:SS.cc`, in hundredths. In the text, `{...}` holds override codes, which are dropped, `\N` and
//! `\n` are line breaks and `\h` is a space that doesn't break. A `\p1` code starts a drawing, whose
//! "text" is the shape's coordinates, so everything until `\p0` is dropped too. Styles, fonts, colours,
//! positions, layers and effects are all left behind: WebVTT has no way to say most of them, and the
//! ticket says to drop them (SRV-101 is where styled ASS is kept, for players that draw it).

use crate::cue::{Cue, cue_text, parse_time, push_escaped, write_webvtt};

/// The fields of a `Dialogue:` line when the file has no `Format:` line: SubStation Alpha v4+'s own
/// order.
const DEFAULT_FORMAT: [&str; 10] = [
    "layer", "start", "end", "style", "name", "marginl", "marginr", "marginv", "effect", "text",
];

/// A SubStation Alpha file as WebVTT.
pub fn ass_to_webvtt(text: &str) -> String {
    let mut in_events = false;
    let mut format: Vec<String> = DEFAULT_FORMAT.iter().map(|f| (*f).to_owned()).collect();
    let mut cues = Vec::new();
    for line in text.lines() {
        let line = line.trim_start();
        if line.starts_with('[') {
            in_events = line.trim_end().eq_ignore_ascii_case("[events]");
            continue;
        }
        if !in_events {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key.eq_ignore_ascii_case("format") {
            format = value
                .split(',')
                .map(|f| f.trim().to_ascii_lowercase())
                .collect();
        } else if key.eq_ignore_ascii_case("dialogue")
            && let Some(cue) = dialogue(&format, value)
        {
            cues.push(cue);
        }
    }
    write_webvtt(cues)
}

/// One `Dialogue:` line's cue, or `None` if its times can't be read or it has no words.
fn dialogue(format: &[String], value: &str) -> Option<Cue> {
    let fields: Vec<&str> = value.trim_start().splitn(format.len(), ',').collect();
    let field = |name: &str| {
        format
            .iter()
            .position(|f| f == name)
            .and_then(|at| fields.get(at).copied())
    };
    let start_ms = parse_time(field("start")?)?;
    let end_ms = parse_time(field("end")?)?;
    let words = words_of(field("text")?);
    let text = cue_text(words.split('\n'))?;
    Some(Cue {
        start_ms,
        end_ms,
        text,
    })
}

/// The words of a `Text` field as WebVTT cue text, with every code dropped and line breaks as `\n`.
fn words_of(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut drawing = false;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c == '{'
            && let Some(end) = rest.find('}')
        {
            if let Some(scale) = drawing_scale(&rest[1..end]) {
                drawing = scale > 0;
            }
            rest = &rest[end + 1..];
            continue;
        }
        if c == '\\' {
            let code = match rest[1..].chars().next() {
                Some('N' | 'n') => Some('\n'),
                Some('h') => Some('\u{a0}'),
                _ => None,
            };
            if let Some(code) = code {
                if !drawing {
                    out.push(code);
                }
                rest = &rest[2..];
                continue;
            }
        }
        if !drawing {
            push_escaped(&mut out, c);
        }
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// The last `\p<n>` in an override block, if it has one: above 0 starts a drawing, and 0 ends it. A
/// `\pos` or `\pbo` isn't one.
fn drawing_scale(block: &str) -> Option<u32> {
    let mut found = None;
    for code in block.split('\\').skip(1) {
        if let Some(digits) = code.strip_prefix('p')
            && !digits.is_empty()
            && digits.bytes().all(|b| b.is_ascii_digit())
        {
            found = digits.parse().ok();
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "[Script Info]\nTitle: A test\nScriptType: v4.00+\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize\nStyle: Default,Arial,20\n\n";

    #[test]
    fn dialogue_becomes_cues_with_the_styling_dropped() {
        let ass = format!(
            "{HEADER}[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n\
             Dialogue: 0,0:00:01.00,0:00:02.50,Default,,0,0,0,,{{\\i1\\c&H0000FF&}}Hello{{\\i0}}, world\\Nsecond line\n\
             Comment: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,not shown\n\
             Dialogue: 0,0:00:00.10,0:00:00.90,Default,,0,0,0,,First\\hof all & <more>\n"
        );
        assert_eq!(
            ass_to_webvtt(&ass),
            "WEBVTT\n\n00:00:00.100 --> 00:00:00.900\nFirst\u{a0}of all &amp; &lt;more&gt;\n\n\
             00:00:01.000 --> 00:00:02.500\nHello, world\nsecond line\n"
        );
    }

    /// SubStation Alpha v4 (`.ssa`) starts with `Marked` where v4+ has `Layer`. The `Format:` line says
    /// so, and is what counts.
    #[test]
    fn the_format_line_decides_the_fields() {
        let ssa = "[Events]\r\nFormat: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\r\n\
                   Dialogue: Marked=0,0:00:03.00,0:00:04.00,*Default,NTP,0000,0000,0000,!Effect,Old style\r\n";
        assert_eq!(
            ass_to_webvtt(ssa),
            "WEBVTT\n\n00:00:03.000 --> 00:00:04.000\nOld style\n"
        );
        let reordered =
            "[Events]\nFormat: End, Start, Text\nDialogue: 0:00:02.00,0:00:01.00,a, b\n";
        assert_eq!(
            ass_to_webvtt(reordered),
            "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\na, b\n",
            "the text keeps its commas"
        );
    }

    #[test]
    fn with_no_format_line_the_v4_plus_order_is_assumed() {
        let ass = "[Events]\nDialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Fine\n";
        assert_eq!(
            ass_to_webvtt(ass),
            "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nFine\n"
        );
    }

    #[test]
    fn drawings_are_dropped() {
        let ass = "[Events]\nDialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,{\\pos(10,10)}Sign{\\p1}m 0 0 l 100 0 100 100{\\p0} here\n\
                   Dialogue: 0,0:00:03.00,0:00:04.00,Default,,0,0,0,,{\\p1}m 0 0 l 1 1\n";
        assert_eq!(
            ass_to_webvtt(ass),
            "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nSign here\n"
        );
    }

    #[test]
    fn lines_outside_events_and_broken_lines_are_ignored() {
        let ass = "[Script Info]\nDialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Not dialogue\n\
                   [Events]\nDialogue: 0,0:00:xx.00,0:00:02.00,Default,,0,0,0,,Broken\nDialogue: too few\n\
                   Dialogue: 0,0:00:05.00,0:00:06.00,Default,,0,0,0,,{unclosed\n\
                   Dialogue: 0,0:00:07.00,0:00:08.00,Default,,0,0,0,,\\N\\N\n\
                   [Fonts]\nDialogue: 0,0:00:09.00,0:00:10.00,Default,,0,0,0,,After\n";
        assert_eq!(
            ass_to_webvtt(ass),
            "WEBVTT\n\n00:00:05.000 --> 00:00:06.000\n{unclosed\n"
        );
    }
}
