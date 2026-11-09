//! The privacy filter: removes credentials and media paths from text before it is logged.
//!
//! It deliberately over-redacts. A line that loses context is a small cost; a log that holds
//! someone's library or token is not. It is a pattern filter, so it can't promise to recognise
//! every possible secret: a short secret with no label, passed in free text, would get through.

use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

/// What replaces a removed value.
pub const REDACTED: &str = "[redacted]";

/// Field names whose values are always removed.
const SENSITIVE_NAME_PARTS: &[&str] = &[
    "token",
    "password",
    "passwd",
    "pwd",
    "secret",
    "api_key",
    "apikey",
    "authorization",
    "cookie",
    "credential",
    "signature",
    "path",
    "filename",
    "file_name",
    "folder",
    "title",
    "url",
    "uri",
    "query",
];

/// Whether a field's value must never be logged, judged by its name.
pub fn is_sensitive_field(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    SENSITIVE_NAME_PARTS.iter().any(|part| name.contains(part))
}

static AUTH_SCHEME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(bearer|basic)\s+[A-Za-z0-9._~+/=-]+").unwrap());
static LABELLED_SECRET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)\b(access_token|refresh_token|id_token|token|password|passwd|pwd|secret|api[_-]?key|authorization|set-cookie|cookie|signature|sig)\b\s*[:=]\s*("[^"]*"|'[^']*'|\[redacted\]|[^\s&,;]+)"#,
    )
    .unwrap()
});
static URL_CREDENTIALS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([a-zA-Z][a-zA-Z0-9+.-]*://)[^\s/@]+@").unwrap());
static JWT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\beyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+(\.[A-Za-z0-9_-]+)?").unwrap()
});
/// Long unbroken runs look like opaque tokens. Our own IDs are at most 31 characters.
static OPAQUE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b[A-Za-z0-9_-]{32,}\b").unwrap());
/// The start of something path-like. The filter cuts from here to the end of the text, because
/// paths hold spaces and there's no reliable way to see where one stops.
static PATH_START: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?x)
        (?:^|[\s"'=(\[:,<])
        (
            \\\\[^\s\\]                # UNC share
          | [A-Za-z]:[\\/]             # Windows drive
          | (?:file|smb|nfs|afp|cifs|ftp|sftp)://  # URLs that name files
          | ~[\\/]                     # home folder
          | \.\.?[\\/]                 # relative with dots
          | /[^\s/"'][^\s"']*          # Unix absolute
        )"#,
    )
    .unwrap()
});
/// Routes the server itself exposes. These are safe to log, once their query strings are cleaned.
const ROUTE_PREFIXES: &[&str] = &["/api/", "/.well-known/"];
/// The media routes' patterns, as the request log writes them (SRV-288). `/media/` is also where Linux
/// mounts discs and drives, so a real path there could be someone's library. Only these exact patterns
/// stay, with their `{...}` names unfilled, and anything else under `/media/` is still a path. A test in
/// `mp-api` checks this list against the routes the API really has.
pub const MEDIA_ROUTE_PATTERNS: &[&str] = &[
    "/media/sessions/{session_id}/master.m3u8",
    "/media/sessions/{session_id}/media.m3u8",
    "/media/sessions/{session_id}/init.mp4",
    "/media/sessions/{session_id}/seg/{file}",
    "/media/sessions/{session_id}/stream.mkv",
    "/media/sessions/{session_id}/stream/status",
    "/media/sessions/{session_id}/subtitles/{subtitle}",
    "/media/sessions/{session_id}/file",
    "/media/files/{file_id}",
];
/// A media or subtitle file name without any folder.
static MEDIA_FILE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\.(mkv|mp4|m4v|mov|avi|wmv|webm|ts|m2ts|mts|mpg|mpeg|vob|flv|mp3|flac|m4a|m4b|aac|ogg|opus|wav|wma|alac|dts|ac3|jpg|jpeg|png|heic|gif|webp|tif|tiff|srt|ass|ssa|vtt|sub|idx|sup|nfo)\b",
    )
    .unwrap()
});

/// Returns `text` with credentials and paths removed.
pub fn scrub(text: &str) -> Cow<'_, str> {
    let mut out = text.to_string();
    out = AUTH_SCHEME.replace_all(&out, "$1 [redacted]").into_owned();
    out = LABELLED_SECRET
        .replace_all(&out, "$1=[redacted]")
        .into_owned();
    out = URL_CREDENTIALS
        .replace_all(&out, "$1[redacted]@")
        .into_owned();
    out = JWT.replace_all(&out, REDACTED).into_owned();
    out = OPAQUE.replace_all(&out, REDACTED).into_owned();
    out = cut_paths(out);
    if MEDIA_FILE.is_match(&without_media_routes(&out)) {
        // A bare file name can start with any number of words, so keep none of this value.
        return Cow::Borrowed("[redacted: held a file name]");
    }
    if out == text {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(out)
    }
}

/// The length of the media route pattern that starts `text`, if one does and ends where a word could.
/// So `/media/files/{file_id}/x` isn't one.
fn media_route_at(text: &str) -> Option<usize> {
    MEDIA_ROUTE_PATTERNS
        .iter()
        .find(|pattern| {
            text.strip_prefix(**pattern).is_some_and(|rest| {
                rest.chars()
                    .next()
                    .is_none_or(|c| c.is_whitespace() || matches!(c, '?' | '"' | '\'' | ','))
            })
        })
        .map(|pattern| pattern.len())
}

/// The text with each media route pattern taken out, so the file-name check doesn't take
/// `stream.mkv` in a pattern for someone's film.
fn without_media_routes(text: &str) -> Cow<'_, str> {
    if !text.contains("/media/") {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("/media/") {
        out.push_str(&rest[..at]);
        let candidate = &rest[at..];
        match media_route_at(candidate) {
            Some(length) => rest = &candidate[length..],
            None => {
                out.push_str("/media/");
                rest = &candidate["/media/".len()..];
            }
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

fn cut_paths(text: String) -> String {
    let mut search_from = 0;
    while let Some(found) = PATH_START
        .captures_at(&text, search_from)
        .and_then(|c| c.get(1))
    {
        let candidate = &text[found.start()..];
        if ROUTE_PREFIXES.iter().any(|p| candidate.starts_with(p)) {
            search_from = found.end();
            continue;
        }
        if let Some(length) = media_route_at(candidate) {
            search_from = found.start() + length;
            continue;
        }
        let mut kept = text[..found.start()].to_string();
        kept.push_str("[path]");
        return kept;
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_is_untouched() {
        for text in [
            "scan finished",
            "http/1.1 200 ok",
            "text/plain",
            "ratio 3/4",
            "at 12:30:01",
        ] {
            assert_eq!(scrub(text), text);
            assert!(matches!(scrub(text), Cow::Borrowed(_)));
        }
    }

    #[test]
    fn paths_are_cut_to_the_end_of_the_text() {
        assert_eq!(scrub("cannot open /mnt/My Movie/a b"), "cannot open [path]");
        assert_eq!(scrub(r"cannot open C:\Users\me\a b"), "cannot open [path]");
        assert_eq!(scrub("cannot open ./rel/a"), "cannot open [path]");
        assert_eq!(scrub("cannot open ~/rel/a"), "cannot open [path]");
    }

    #[test]
    fn routes_stay_but_their_secrets_go() {
        assert_eq!(
            scrub("GET /api/v1/items?limit=2"),
            "GET /api/v1/items?limit=2"
        );
        assert_eq!(
            scrub("GET /api/v1/items?token=abc&limit=2"),
            "GET /api/v1/items?token=[redacted]&limit=2"
        );
    }

    #[test]
    fn media_route_patterns_stay_and_real_media_paths_go() {
        for pattern in MEDIA_ROUTE_PATTERNS {
            assert_eq!(scrub(pattern), *pattern);
            let line = format!("GET {pattern} failed");
            assert_eq!(scrub(&line), line);
        }
        // Their queries are cleaned like any route's.
        assert_eq!(
            scrub("/media/sessions/{session_id}/stream.mkv?sig=mps_abc.def"),
            "/media/sessions/{session_id}/stream.mkv?sig=[redacted]"
        );
        // A real path under /media/, as Linux mounts drives, is still a path, and so is a filled-in
        // route or anything that only starts like a pattern.
        assert_eq!(scrub("cannot open /media/films/x"), "cannot open [path]");
        for not_a_pattern in [
            "/media/sessions/01J9ZZZZZZZZZZZZZZZZZZZZZZ/stream.mkv",
            "/media/sessions/{session_id}/stream.mkv/../../home/me/x",
            "/media/files/{file_id}/x",
            "/media/sessions/{session_id}/stream.mkvx",
        ] {
            assert_eq!(scrub(not_a_pattern), "[path]", "{not_a_pattern}");
        }
        assert_eq!(
            scrub("/media/sessions/{session_id}/file and /media/usb/My Film.mkv"),
            "/media/sessions/{session_id}/file and [path]"
        );
        // A film's name with no folder still takes the whole value, pattern or not.
        assert_eq!(
            scrub("/media/sessions/{session_id}/file for My Film.mkv"),
            "[redacted: held a file name]"
        );
        assert_eq!(
            scrub("/media/sessions/{session_id}/file and /media/usb/notes"),
            "/media/sessions/{session_id}/file and [path]"
        );
    }

    #[test]
    fn a_bare_file_name_loses_the_whole_value() {
        assert_eq!(
            scrub("Some Film (2019).mkv was odd"),
            "[redacted: held a file name]"
        );
    }

    #[test]
    fn sensitive_names_are_recognised() {
        for name in [
            "token",
            "ACCESS_TOKEN",
            "file_path",
            "media_path",
            "Password",
            "title",
            "request_url",
        ] {
            assert!(is_sensitive_field(name), "{name}");
        }
        for name in [
            "route",
            "status",
            "file_id",
            "library_id",
            "correlation_id",
            "latency_ms",
        ] {
            assert!(!is_sensitive_field(name), "{name}");
        }
    }
}
