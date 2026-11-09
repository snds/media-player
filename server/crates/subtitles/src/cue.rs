//! What every format comes down to: cues with a start, an end and some words, written out as WebVTT.

/// One line of dialogue on the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Cue {
    pub start_ms: u64,
    pub end_ms: u64,
    /// WebVTT cue text, already escaped. One or more lines, none of them empty.
    pub text: String,
}

/// A time such as `01:02:03,456`, `1:02:03.45` or `02:03.4`: hours if there are three parts, then
/// minutes and seconds under 60, then a fraction after `,` or `.`, of which the first three digits
/// count. `None` for anything else.
pub(crate) fn parse_time(text: &str) -> Option<u64> {
    let text = text.trim();
    let (clock, fraction) = match text.find([',', '.']) {
        Some(at) => (&text[..at], &text[at + 1..]),
        None => (text, ""),
    };
    let number = |part: &str| -> Option<u64> {
        if part.is_empty() || part.len() > 9 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    let parts: Vec<&str> = clock.split(':').collect();
    let (hours, minutes, seconds) = match parts.as_slice() {
        [h, m, s] => (number(h)?, number(m)?, number(s)?),
        [m, s] => (0, number(m)?, number(s)?),
        _ => return None,
    };
    if minutes >= 60 || seconds >= 60 {
        return None;
    }
    let millis = if fraction.is_empty() {
        0
    } else {
        if !fraction.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let first: String = fraction.chars().chain("00".chars()).take(3).collect();
        first.parse().ok()?
    };
    Some(((hours * 60 + minutes) * 60 + seconds) * 1000 + millis)
}

/// A time as WebVTT writes it: `HH:MM:SS.mmm`, with more hour digits only if it needs them.
pub(crate) fn format_time(ms: u64) -> String {
    let (hours, rest) = (ms / 3_600_000, ms % 3_600_000);
    let (minutes, rest) = (rest / 60_000, rest % 60_000);
    let (seconds, millis) = (rest / 1000, rest % 1000);
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

/// One character of subtitle text, escaped for a WebVTT cue.
pub(crate) fn push_escaped(out: &mut String, c: char) {
    match c {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        other => out.push(other),
    }
}

/// Text lines as one cue's text: each line's ends trimmed, and blank lines dropped, because a blank line
/// ends a WebVTT cue. `None` if nothing is left.
pub(crate) fn cue_text<'a>(lines: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let kept: Vec<&str> = lines
        .into_iter()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    (!kept.is_empty()).then(|| kept.join("\n"))
}

/// The cues as one WebVTT document, in the order they start. A cue that doesn't end after it starts
/// is left out.
pub(crate) fn write_webvtt(mut cues: Vec<Cue>) -> String {
    cues.retain(|c| c.end_ms > c.start_ms && !c.text.is_empty());
    // Stable, so cues that start together keep their order.
    cues.sort_by_key(|c| c.start_ms);
    let mut out = String::from("WEBVTT\n");
    for cue in cues {
        out.push('\n');
        out.push_str(&format_time(cue.start_ms));
        out.push_str(" --> ");
        out.push_str(&format_time(cue.end_ms));
        out.push('\n');
        out.push_str(&cue.text);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_leniently() {
        assert_eq!(parse_time("01:02:03,456"), Some(3_723_456));
        assert_eq!(parse_time("01:02:03.456"), Some(3_723_456));
        assert_eq!(
            parse_time(" 1:02:03.45 "),
            Some(3_723_450),
            "SubStation Alpha's hundredths"
        );
        assert_eq!(parse_time("1:02:03,4"), Some(3_723_400));
        assert_eq!(
            parse_time("02:03,4567"),
            Some(123_456),
            "only three digits count"
        );
        assert_eq!(parse_time("100:00:00,000"), Some(360_000_000));
        assert_eq!(parse_time("00:00:07"), Some(7_000));
        for bad in [
            "",
            "1",
            "a:b:c",
            "00:60:00,000",
            "00:00:60,000",
            "-1:00:00,000",
            "00:00:01,x",
            "1:2:3:4",
            "00:00:01,000 X1:40",
        ] {
            assert_eq!(parse_time(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn times_are_written_as_webvtt_has_them() {
        assert_eq!(format_time(0), "00:00:00.000");
        assert_eq!(format_time(3_723_456), "01:02:03.456");
        assert_eq!(format_time(360_000_001), "100:00:00.001");
    }

    #[test]
    fn cues_come_out_in_order_and_empty_or_backwards_ones_go() {
        let cue = |start_ms, end_ms, text: &str| Cue {
            start_ms,
            end_ms,
            text: text.to_owned(),
        };
        let out = write_webvtt(vec![
            cue(2000, 3000, "second"),
            cue(1000, 1500, "first"),
            cue(4000, 4000, "no length"),
            cue(5000, 4000, "backwards"),
            cue(6000, 7000, ""),
        ]);
        assert_eq!(
            out,
            "WEBVTT\n\n00:00:01.000 --> 00:00:01.500\nfirst\n\n00:00:02.000 --> 00:00:03.000\nsecond\n"
        );
    }
}
