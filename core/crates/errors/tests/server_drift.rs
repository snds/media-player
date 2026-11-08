//! Keeps the catalogue in step with the server (CORE-080), like the API client's `spec_drift`.
//!
//! CI runs this on every pull request. It reads the server's committed OpenAPI document and
//! the server's own source, finds every code in `AREA.NAME` form, and fails when the server
//! can send one the catalogue doesn't have, or the catalogue lists a server code the server
//! no longer sends. Playback reason codes are left out: they belong to `core_decision`.

use core_errors::{CATALOGUE, FixAction, Source};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Reason codes the server adds to a playback answer itself, beside the decision engine's
/// (`reason_of_note` in `server/crates/api/src/routes/playback.rs`). They are reasons, not
/// errors, so they aren't in the catalogue.
const SERVER_REASON_CODES: &[&str] = &["ROUTE.NOT_BUILT", "ROUTE.CONVERTED_INSTEAD"];

fn server() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../server")
}

/// Every `"AREA.NAME"` string in `text`: a run of capitals, digits, `_` and one `.`, with a
/// double quote on each side. Works on Rust source and on JSON alike.
fn quoted_codes(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for (start, _) in text.match_indices('"') {
        let rest = &text[start + 1..];
        let run = rest
            .find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_' || c == '.'))
            .unwrap_or(rest.len());
        if !rest[run..].starts_with('"') {
            continue;
        }
        let candidate = &rest[..run];
        let Some((area, name)) = candidate.split_once('.') else {
            continue;
        };
        let word = |s: &str| {
            s.starts_with(|c: char| c.is_ascii_uppercase())
                && !s.contains('.')
                && s.chars().any(|c| c.is_ascii_uppercase())
        };
        if word(area) && word(name) {
            found.insert(candidate.to_owned());
        }
    }
    found
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("can't read {}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|x| x == "rs") {
            out.push(path);
        }
    }
}

/// The text of every `.rs` file under each `server/crates/*/src`. Tests are left out: they
/// use made-up codes on purpose.
fn server_source() -> Vec<(PathBuf, String)> {
    let crates = server().join("crates");
    let mut files = Vec::new();
    let mut dirs: Vec<_> = std::fs::read_dir(&crates)
        .unwrap_or_else(|e| {
            panic!(
                "can't read the server's crates at {}: {e}",
                crates.display()
            )
        })
        .map(|e| e.unwrap().path().join("src"))
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    for dir in dirs {
        rust_files(&dir, &mut files);
    }
    assert!(files.len() > 20, "found only {} server files", files.len());
    files
        .into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            (p, text)
        })
        .collect()
}

fn spec_text() -> String {
    let path = server().join("openapi/openapi.json");
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("can't read the server's spec at {}: {e}", path.display()))
}

fn reason_codes() -> BTreeSet<&'static str> {
    core_decision::ReasonCode::ALL
        .iter()
        .map(|c| c.as_str())
        .chain(SERVER_REASON_CODES.iter().copied())
        .collect()
}

fn catalogue_ids() -> BTreeSet<&'static str> {
    CATALOGUE.iter().map(|e| e.id).collect()
}

/// Codes in `found` that are neither reasons nor in the catalogue.
fn unknown(found: &BTreeSet<String>) -> Vec<String> {
    let reasons = reason_codes();
    let known = catalogue_ids();
    found
        .iter()
        .filter(|c| !reasons.contains(c.as_str()) && !known.contains(c.as_str()))
        .cloned()
        .collect()
}

fn server_codes() -> BTreeSet<String> {
    let mut all = quoted_codes(&spec_text());
    for (_, text) in server_source() {
        all.extend(quoted_codes(&text));
    }
    all
}

#[test]
fn the_catalogue_knows_every_code_the_server_can_send() {
    let missing = unknown(&server_codes());
    assert!(
        missing.is_empty(),
        "the server can send codes the catalogue doesn't have: {missing:?}\n\
         Add each at the end of error_catalogue! in core/crates/errors/src/lib.rs, numbered \
         one past the last (the numbers are append-only). If it's a playback \
         reason instead, it belongs in core_decision or SERVER_REASON_CODES here."
    );
}

#[test]
fn every_server_code_in_the_catalogue_is_still_sent() {
    let sent = server_codes();
    let stale: Vec<_> = CATALOGUE
        .iter()
        .filter(|e| e.source.from_server() && !sent.contains(e.id))
        .map(|e| e.id)
        .collect();
    assert!(
        stale.is_empty(),
        "the catalogue lists server codes the server no longer sends: {stale:?}"
    );
    // And the reverse of the reason list: each one must still be a reason the server uses.
    for code in SERVER_REASON_CODES {
        assert!(sent.contains(*code), "{code} is no longer a server reason");
    }
}

#[test]
fn the_check_notices_a_new_code() {
    // Negative controls: a code added to the spec or to a route must be caught.
    let mut spec = spec_text();
    assert!(unknown(&quoted_codes(&spec)).is_empty());
    spec.push_str(r#"{"example": {"code": "LIBRARY.ON_FIRE"}}"#);
    assert_eq!(unknown(&quoted_codes(&spec)), ["LIBRARY.ON_FIRE"]);

    let route = r#"ApiError::new(StatusCode::CONFLICT, "PLAYBACK.ALREADY_WATCHING", "No.")"#;
    assert_eq!(unknown(&quoted_codes(route)), ["PLAYBACK.ALREADY_WATCHING"]);
    // A field code, through `invalid_field`.
    let field = r#"ApiError::invalid_field("name", "USER.NAME_RUDE", "Be nice.")"#;
    assert_eq!(unknown(&quoted_codes(field)), ["USER.NAME_RUDE"]);
    // Reasons are not errors, and ordinary strings aren't codes.
    let other = r#""DV.PROFILE7_CONVERTED" "ROUTE.NOT_BUILT" "x.y" "README.md" "A.B.C" "_.X""#;
    assert!(unknown(&quoted_codes(other)).is_empty(), "{other}");
}

#[test]
fn the_scan_finds_the_codes_it_should() {
    // If the scan quietly found nothing, the checks above would pass for nothing.
    let sent = server_codes();
    for code in [
        "AUTH.TOKEN_REVOKED",
        "SERVER.INTERNAL",
        "PLAYBACK.TOO_MANY_STREAMS",
        "LIBRARY.FOLDER_NOT_ABSOLUTE",
        "CONFIG.NOT_LOOPBACK",
        "JOB.CRASHED",
        "DEVICE.ONLY_APPROVE_WHAT_YOU_CAN_SEE",
    ] {
        assert!(sent.contains(code), "the scan missed {code}");
    }
    let from_server = CATALOGUE.iter().filter(|e| e.source.from_server()).count();
    assert!(from_server > 60, "only {from_server} server codes");
    assert!(CATALOGUE.iter().any(|e| e.source == Source::ServerJob));
}

#[test]
fn every_fix_the_server_names_is_known() {
    // A problem document's `fix`, set with `with_fix("...")`.
    let mut names = BTreeSet::new();
    for (path, text) in server_source() {
        for (at, _) in text.match_indices("with_fix(\"") {
            let rest = &text[at + "with_fix(\"".len()..];
            let name = &rest[..rest.find('"').unwrap()];
            assert!(
                FixAction::from_server_name(name).is_some(),
                "{} uses fix {name:?}, which FixAction doesn't know",
                path.display()
            );
            names.insert(name.to_owned());
        }
    }
    assert!(names.contains("sign_in"), "found {names:?}");
}
