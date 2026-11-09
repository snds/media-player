//! A profile's personal settings (SRV-294): how subtitles look, a quality ceiling, and the audio and
//! subtitle languages to prefer. The browser's Settings screen (WEB-037, `web/apps/browser/src/settings.ts`)
//! keeps the same choices; this is where they live so every device of the profile sees them.
//!
//! **The document.** A JSON object with a `version`, the fields below, and anything else a newer app
//! wrote. Saving replaces the fields this server knows, and one left out takes its default. Fields it
//! doesn't know are kept as they came, at the top and inside `subtitles`, and one a save leaves out stays
//! as it was, so an older app saving never loses what a newer one wrote. The whole stored document is at
//! most [`MAX_BYTES`].
//!
//! **The quality ceiling** is `null` (automatic) or kbps. A save above the profile's own limit
//! (`max_bitrate_kbps`) is refused with `PROFILE.QUALITY_ABOVE_LIMIT`, so the person learns there's a
//! limit. If the limit is lowered after a save, what's stored stays, but every read and every play start
//! gets the lower of the two, so the ceiling as used never exceeds the limit.
//!
//! **A child on its own profile** may change how subtitles look and nothing else: everything else on a
//! child's profile is set by whoever manages it, so to the child it's locked. A save that changes
//! anything outside `subtitles` is refused with `PROFILE.SETTING_LOCKED`; sending back what's there is
//! fine. See `mp_auth::SettingsAccess`.
//!
//! **At play start**, a client that sends no `choice.quality_cap_kbps` gets the stored ceiling, and one
//! that sends no `choice.audio_track` gets the first track in the stored audio language, when the file's
//! default track isn't in it already.

use axum::http::StatusCode;
use core_mediainfo::MediaInfo;
use mp_auth::SettingsAccess;
use serde_json::{Map, Value, json};

use crate::problem::ApiError;

/// The document version this server writes. A newer one is accepted, and its fields this server knows
/// are checked the same way.
pub(crate) const VERSION: u64 = 1;
/// The largest stored document, in bytes of JSON. The browser's own settings are about 200.
pub(crate) const MAX_BYTES: usize = 8 * 1024;
/// The lowest quality ceiling, in kbps. Below this nothing watchable comes out.
pub(crate) const MIN_QUALITY_KBPS: u64 = 100;
/// The highest quality ceiling, in kbps: far beyond any film.
pub(crate) const MAX_QUALITY_KBPS: u64 = 1_000_000;
/// The longest language code. BCP 47 asks every implementation to take at least 35 characters.
const MAX_LANGUAGE_CHARS: usize = 35;

/// Subtitle text sizes, as the browser's `TEXT_SIZES`.
pub(crate) const SIZES: [&str; 4] = ["small", "medium", "large", "largest"];
/// Subtitle text colours, as `TEXT_COLOURS`.
pub(crate) const COLOURS: [&str; 4] = ["white", "yellow", "cyan", "black"];
/// Subtitle backgrounds, as `BACKGROUNDS`.
pub(crate) const BACKGROUNDS: [&str; 4] = ["none", "see_through", "solid", "light"];
/// Subtitle text edges, as `EDGES`.
pub(crate) const EDGES: [&str; 5] = ["none", "outline", "shadow", "raised", "depressed"];

const SUBTITLE_FIELDS: [(&str, &[&str]); 4] = [
    ("size", &SIZES),
    ("colour", &COLOURS),
    ("background", &BACKGROUNDS),
    ("edge", &EDGES),
];

/// The settings of a profile that never saved any, as `DEFAULTS` in the browser.
pub(crate) fn defaults() -> Map<String, Value> {
    let Value::Object(map) = json!({
        "version": VERSION,
        "subtitles": {"size": "medium", "colour": "white", "background": "see_through", "edge": "none"},
        "quality_cap_kbps": null,
        "audio_language": null,
        "subtitle_language": null,
    }) else {
        unreachable!("an object literal")
    };
    map
}

/// What's stored, as an object. Text this server didn't write reads as nothing saved.
fn stored_object(stored: Option<&str>) -> Map<String, Value> {
    match stored.map(serde_json::from_str::<Value>) {
        Some(Ok(Value::Object(map))) => map,
        Some(_) => {
            tracing::warn!("a profile's stored settings couldn't be read, so the defaults apply");
            Map::new()
        }
        None => Map::new(),
    }
}

/// Puts `top` over `base`, field by field, and inside `subtitles` field by field too.
fn overlay(base: &mut Map<String, Value>, top: &Map<String, Value>) {
    for (key, value) in top {
        match (key.as_str(), base.get_mut(key), value) {
            ("subtitles", Some(Value::Object(inner)), Value::Object(new)) => {
                for (k, v) in new {
                    inner.insert(k.clone(), v.clone());
                }
            }
            _ => {
                base.insert(key.clone(), value.clone());
            }
        }
    }
}

fn version_of(map: &Map<String, Value>) -> u64 {
    map.get("version")
        .and_then(Value::as_u64)
        .unwrap_or(VERSION)
}

/// The document as answered: the defaults, what's stored over them, and the quality ceiling no higher
/// than the profile's limit.
pub(crate) fn answered(stored: Option<&str>, limit_kbps: Option<i64>) -> Map<String, Value> {
    let mut doc = defaults();
    overlay(&mut doc, &stored_object(stored));
    let limit = limit_kbps.and_then(|l| u64::try_from(l).ok());
    if let (Some(chosen), Some(limit)) =
        (doc.get("quality_cap_kbps").and_then(Value::as_u64), limit)
        && chosen > limit
    {
        doc.insert("quality_cap_kbps".to_owned(), json!(limit));
    }
    doc
}

fn too_large() -> ApiError {
    ApiError::new(
        StatusCode::PAYLOAD_TOO_LARGE,
        "REQUEST.TOO_LARGE",
        format!("A profile's settings can be at most {MAX_BYTES} bytes."),
    )
}

/// A language code as people write it: a primary language of two or three letters, then any parts such
/// as a region or script (BCP 47). Tidied as the browser's `tidyLanguage` does (`PT-br` is `pt-BR`), or
/// `None` when it isn't one.
pub(crate) fn tidy_language(raw: &str) -> Option<String> {
    let raw = raw.trim().replace('_', "-");
    if raw.len() > MAX_LANGUAGE_CHARS {
        return None;
    }
    let mut parts = raw.split('-');
    let first = parts.next()?;
    if !(2..=3).contains(&first.len()) || !first.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let mut out = first.to_ascii_lowercase();
    for part in parts {
        if !(2..=8).contains(&part.len()) || !part.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        let letters = part.bytes().all(|b| b.is_ascii_alphabetic());
        out.push('-');
        match part.len() {
            2 if letters => out.push_str(&part.to_ascii_uppercase()),
            4 if letters => {
                out.push_str(&part[..1].to_ascii_uppercase());
                out.push_str(&part[1..].to_ascii_lowercase());
            }
            _ => out.push_str(&part.to_ascii_lowercase()),
        }
    }
    Some(out)
}

/// The fields this server knows, checked and tidied, or every problem with them.
fn checked(body: &Map<String, Value>) -> Result<Map<String, Value>, ApiError> {
    let mut problems: Vec<(String, &'static str)> = Vec::new();
    let mut clean = Map::new();

    match body.get("version").map(Value::as_u64) {
        None => problems.push(("version".into(), "REQUEST.MISSING")),
        Some(Some(v)) if v >= 1 => {
            clean.insert("version".into(), json!(v));
        }
        Some(_) => problems.push(("version".into(), "REQUEST.OUT_OF_RANGE")),
    }

    match body.get("subtitles") {
        Some(Value::Object(style)) => {
            // Fields inside `subtitles` this server doesn't know are kept as they came.
            let out = style.clone();
            for (field, allowed) in SUBTITLE_FIELDS {
                match style.get(field) {
                    None => problems.push((format!("subtitles.{field}"), "REQUEST.MISSING")),
                    Some(Value::String(v)) if allowed.contains(&v.as_str()) => {}
                    Some(_) => {
                        problems.push((format!("subtitles.{field}"), "REQUEST.OUT_OF_RANGE"));
                    }
                }
            }
            clean.insert("subtitles".into(), Value::Object(out));
        }
        None => problems.push(("subtitles".into(), "REQUEST.MISSING")),
        Some(_) => problems.push(("subtitles".into(), "REQUEST.INVALID")),
    }

    match body.get("quality_cap_kbps") {
        None | Some(Value::Null) => {
            clean.insert("quality_cap_kbps".into(), Value::Null);
        }
        Some(v) => match v.as_u64() {
            Some(kbps) if (MIN_QUALITY_KBPS..=MAX_QUALITY_KBPS).contains(&kbps) => {
                clean.insert("quality_cap_kbps".into(), json!(kbps));
            }
            _ => problems.push(("quality_cap_kbps".into(), "REQUEST.OUT_OF_RANGE")),
        },
    }

    for field in ["audio_language", "subtitle_language"] {
        match body.get(field) {
            None | Some(Value::Null) => {
                clean.insert(field.into(), Value::Null);
            }
            // The browser keeps "" for "none", so it's taken as that.
            Some(Value::String(s)) if s.trim().is_empty() => {
                clean.insert(field.into(), Value::Null);
            }
            Some(Value::String(s)) => match tidy_language(s) {
                Some(code) => {
                    clean.insert(field.into(), json!(code));
                }
                None => problems.push((field.into(), "REQUEST.INVALID")),
            },
            Some(_) => problems.push((field.into(), "REQUEST.INVALID")),
        }
    }

    if problems.is_empty() {
        return Ok(clean);
    }
    let mut error = ApiError::new(
        StatusCode::BAD_REQUEST,
        "REQUEST.INVALID",
        "Some of these settings aren't ones this server knows. Each field at fault is named.",
    );
    for (field, code) in problems {
        error = error.with_field(field, code);
    }
    Err(error)
}

/// Checks a save against what's stored, and gives the document to store. `limit_kbps` is the
/// profile's own limit (`max_bitrate_kbps`), and `access` what the caller may change.
pub(crate) fn apply(
    stored: Option<&str>,
    body: &Value,
    limit_kbps: Option<i64>,
    access: SettingsAccess,
) -> Result<String, ApiError> {
    if serde_json::to_string(body).map_or(true, |text| text.len() > MAX_BYTES) {
        return Err(too_large());
    }
    let Value::Object(body) = body else {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "REQUEST.INVALID_BODY",
            "A profile's settings are a JSON object.",
        ));
    };
    let clean = checked(body)?;
    // What was sent, with the known fields tidied and filled in.
    let mut sent = body.clone();
    for (key, value) in &clean {
        sent.insert(key.clone(), value.clone());
    }

    let mut doc = stored_object(stored);
    let stored_version = doc.get("version").and_then(Value::as_u64);
    match access {
        SettingsAccess::SubtitleStyleOnly => {
            let current = answered(stored, limit_kbps);
            for (key, value) in &sent {
                if key == "version" || key == "subtitles" {
                    continue;
                }
                if current.get(key) != Some(value) {
                    return Err(ApiError::new(
                        StatusCode::FORBIDDEN,
                        "PROFILE.SETTING_LOCKED",
                        "On a child's profile, only how subtitles look can be changed here. A grown-up sets the rest.",
                    )
                    .with_field(key.clone(), "PROFILE.SETTING_LOCKED"));
                }
            }
            let mut only = Map::new();
            only.insert("subtitles".into(), sent["subtitles"].clone());
            overlay(&mut doc, &only);
        }
        SettingsAccess::All => {
            let limit = limit_kbps.and_then(|l| u64::try_from(l).ok());
            if let (Some(chosen), Some(limit)) = (sent["quality_cap_kbps"].as_u64(), limit)
                && chosen > limit
            {
                return Err(ApiError::new(
                    StatusCode::BAD_REQUEST,
                    "PROFILE.QUALITY_ABOVE_LIMIT",
                    format!(
                        "This profile is limited to {limit} kbps, so its quality ceiling can't be higher."
                    ),
                )
                .with_field("quality_cap_kbps", "PROFILE.QUALITY_ABOVE_LIMIT"));
            }
            overlay(&mut doc, &sent);
        }
    }
    // A newer app's version number stays, so the document never claims to be older than it is.
    let version = stored_version.unwrap_or(VERSION).max(version_of(&sent));
    doc.insert("version".into(), json!(version));
    let text = serde_json::to_string(&Value::Object(doc)).map_err(|_| ApiError::internal())?;
    if text.len() > MAX_BYTES {
        return Err(too_large());
    }
    Ok(text)
}

/// What a play start uses when the client sends none of its own.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct PlayDefaults {
    /// The quality ceiling, no higher than the limit.
    pub quality_cap_kbps: Option<u32>,
    /// The preferred audio language.
    pub audio_language: Option<String>,
    /// The preferred subtitle language (SRV-100).
    pub subtitle_language: Option<String>,
}

/// The defaults a play start takes from what's stored.
pub(crate) fn play_defaults(stored: Option<&str>, limit_kbps: Option<i64>) -> PlayDefaults {
    let doc = answered(stored, limit_kbps);
    PlayDefaults {
        quality_cap_kbps: doc
            .get("quality_cap_kbps")
            .and_then(Value::as_u64)
            .and_then(|k| u32::try_from(k).ok()),
        audio_language: doc
            .get("audio_language")
            .and_then(Value::as_str)
            .map(str::to_owned),
        subtitle_language: doc
            .get("subtitle_language")
            .and_then(Value::as_str)
            .map(str::to_owned),
    }
}

/// The two-letter code for a three-letter one files often carry (ISO 639-2, both forms), for the
/// languages people most often have tracks in. Anything else compares as written.
fn two_letter(code: &str) -> &str {
    match code {
        "eng" => "en",
        "fre" | "fra" => "fr",
        "ger" | "deu" => "de",
        "spa" => "es",
        "ita" => "it",
        "jpn" => "ja",
        "chi" | "zho" => "zh",
        "kor" => "ko",
        "por" => "pt",
        "rus" => "ru",
        "dut" | "nld" => "nl",
        "swe" => "sv",
        "nor" => "no",
        "dan" => "da",
        "fin" => "fi",
        "pol" => "pl",
        "hin" => "hi",
        "ara" => "ar",
        "tur" => "tr",
        "heb" => "he",
        "gre" | "ell" => "el",
        "cze" | "ces" => "cs",
        "hun" => "hu",
        "tha" => "th",
        "vie" => "vi",
        "ind" => "id",
        "ukr" => "uk",
        "rum" | "ron" => "ro",
        other => other,
    }
}

/// Whether a track's language tag is the same language as a chosen code. Only the primary language
/// counts: `pt-BR` matches a track tagged `por` or `pt`.
pub(crate) fn same_language(chosen: &str, track: &str) -> bool {
    let primary = |code: &str| {
        let first = code
            .split(['-', '_'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        two_letter(&first).to_owned()
    };
    let (a, b) = (primary(chosen), primary(track));
    !a.is_empty() && a == b
}

/// The audio track to ask for in this language, or `None` to leave the choice to the plan: when the
/// file's default track is already in it, or no track is. Commentary tracks are never picked.
pub(crate) fn audio_track_for(language: &str, media: &MediaInfo) -> Option<u32> {
    let fits =
        |language_tag: Option<&str>| language_tag.is_some_and(|t| same_language(language, t));
    if media
        .default_audio()
        .is_some_and(|t| fits(t.language.as_deref()))
    {
        return None;
    }
    media
        .audio
        .iter()
        .find(|t| !t.commentary && fits(t.language.as_deref()))
        .map(|t| t.index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> Value {
        json!({
            "version": 1,
            "subtitles": {"size": "large", "colour": "yellow", "background": "solid", "edge": "outline"},
            "quality_cap_kbps": 4000,
            "audio_language": "PT_br",
            "subtitle_language": "en",
        })
    }

    fn saved(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn languages_are_tidied_as_the_browser_tidies_them() {
        assert_eq!(tidy_language("PT-br").as_deref(), Some("pt-BR"));
        assert_eq!(tidy_language(" zh_hant_tw ").as_deref(), Some("zh-Hant-TW"));
        assert_eq!(tidy_language("es-419").as_deref(), Some("es-419"));
        assert_eq!(tidy_language("fil").as_deref(), Some("fil"));
        for wrong in [
            "",
            "e",
            "engl",
            "en--US",
            "en-a",
            "1n",
            "en-US!",
            "x-toolongtagpart",
        ] {
            assert_eq!(tidy_language(wrong), None, "{wrong}");
        }
        assert_eq!(
            tidy_language(&format!("en-{}", "abcdefgh-".repeat(4))),
            None
        );
    }

    #[test]
    fn a_save_is_checked_and_tidied() {
        let text = apply(None, &doc(), None, SettingsAccess::All).unwrap();
        let got = saved(&text);
        assert_eq!(got["audio_language"], "pt-BR");
        assert_eq!(got["quality_cap_kbps"], 4000);
        assert_eq!(got["subtitles"]["colour"], "yellow");

        // Left out: the default.
        let mut some = doc();
        some.as_object_mut().unwrap().remove("audio_language");
        some["subtitle_language"] = json!("");
        let got = saved(&apply(None, &some, None, SettingsAccess::All).unwrap());
        assert_eq!(got["audio_language"], Value::Null);
        assert_eq!(got["subtitle_language"], Value::Null);
    }

    #[test]
    fn every_wrong_field_is_named() {
        let bad = json!({
            "version": 0,
            "subtitles": {"size": "huge", "colour": 3, "background": "none"},
            "quality_cap_kbps": 50,
            "audio_language": "english",
            "subtitle_language": 7,
        });
        let error = apply(None, &bad, None, SettingsAccess::All).unwrap_err();
        let fields: Vec<(String, String)> = error
            .field_errors()
            .iter()
            .map(|f| (f.field.clone(), f.code.clone()))
            .collect();
        let want = [
            ("version", "REQUEST.OUT_OF_RANGE"),
            ("subtitles.size", "REQUEST.OUT_OF_RANGE"),
            ("subtitles.colour", "REQUEST.OUT_OF_RANGE"),
            ("subtitles.edge", "REQUEST.MISSING"),
            ("quality_cap_kbps", "REQUEST.OUT_OF_RANGE"),
            ("audio_language", "REQUEST.INVALID"),
            ("subtitle_language", "REQUEST.INVALID"),
        ];
        let want: Vec<(String, String)> = want
            .iter()
            .map(|(f, c)| ((*f).to_owned(), (*c).to_owned()))
            .collect();
        assert_eq!(fields, want);
        for body in [json!([]), json!("x"), json!(null)] {
            assert_eq!(
                apply(None, &body, None, SettingsAccess::All)
                    .unwrap_err()
                    .code(),
                "REQUEST.INVALID_BODY"
            );
        }
        let no_version = json!({"subtitles": doc()["subtitles"]});
        assert!(apply(None, &no_version, None, SettingsAccess::All).is_err());
    }

    #[test]
    fn fields_this_server_doesnt_know_are_kept() {
        let mut newer = doc();
        newer["version"] = json!(3);
        newer["dialogue_boost"] = json!({"level": 2});
        newer["subtitles"]["font"] = json!("serif");
        let first = apply(None, &newer, None, SettingsAccess::All).unwrap();
        // An older app saves without them.
        let mut older = doc();
        older["subtitles"]["size"] = json!("small");
        let second = apply(Some(&first), &older, None, SettingsAccess::All).unwrap();
        let got = saved(&second);
        assert_eq!(got["dialogue_boost"], json!({"level": 2}));
        assert_eq!(got["subtitles"]["font"], "serif");
        assert_eq!(got["subtitles"]["size"], "small");
        assert_eq!(got["version"], 3, "the newer version number stays");
        let answer = answered(Some(&second), None);
        assert_eq!(answer["dialogue_boost"], json!({"level": 2}));
    }

    #[test]
    fn the_size_is_capped() {
        let mut big = doc();
        big["notes"] = json!("x".repeat(MAX_BYTES));
        let error = apply(None, &big, None, SettingsAccess::All).unwrap_err();
        assert_eq!(error.code(), "REQUEST.TOO_LARGE");
        // Small saves that add up past the cap are refused too.
        let mut half = doc();
        half["a"] = json!("x".repeat(MAX_BYTES / 2));
        let first = apply(None, &half, None, SettingsAccess::All).unwrap();
        let mut other = doc();
        other["b"] = json!("x".repeat(MAX_BYTES / 2));
        let error = apply(Some(&first), &other, None, SettingsAccess::All).unwrap_err();
        assert_eq!(error.code(), "REQUEST.TOO_LARGE");
    }

    #[test]
    fn the_ceiling_never_exceeds_the_limit() {
        let mut fast = doc();
        fast["quality_cap_kbps"] = json!(20_000);
        let error = apply(None, &fast, Some(8_000), SettingsAccess::All).unwrap_err();
        assert_eq!(error.code(), "PROFILE.QUALITY_ABOVE_LIMIT");
        fast["quality_cap_kbps"] = json!(8_000);
        let text = apply(None, &fast, Some(8_000), SettingsAccess::All).unwrap();
        fast["quality_cap_kbps"] = Value::Null;
        apply(None, &fast, Some(8_000), SettingsAccess::All).unwrap();
        // Lowered later: reads and play starts get the limit.
        assert_eq!(
            answered(Some(&text), Some(4_000))["quality_cap_kbps"],
            4_000
        );
        assert_eq!(
            play_defaults(Some(&text), Some(4_000)).quality_cap_kbps,
            Some(4_000)
        );
        assert_eq!(
            play_defaults(Some(&text), None).quality_cap_kbps,
            Some(8_000)
        );
    }

    #[test]
    fn a_child_changes_only_how_subtitles_look() {
        let grown_up = apply(None, &doc(), Some(8_000), SettingsAccess::All).unwrap();
        let mut back = Value::Object(answered(Some(&grown_up), Some(8_000)));
        back["subtitles"]["size"] = json!("largest");
        let text = apply(
            Some(&grown_up),
            &back,
            Some(8_000),
            SettingsAccess::SubtitleStyleOnly,
        )
        .unwrap();
        assert_eq!(saved(&text)["subtitles"]["size"], "largest");
        for (field, value) in [
            ("quality_cap_kbps", json!(1_500)),
            ("quality_cap_kbps", Value::Null),
            ("audio_language", json!("fr")),
            ("subtitle_language", Value::Null),
            ("something_new", json!(true)),
        ] {
            let mut changed = back.clone();
            changed[field] = value;
            let error = apply(
                Some(&grown_up),
                &changed,
                Some(8_000),
                SettingsAccess::SubtitleStyleOnly,
            )
            .unwrap_err();
            assert_eq!(error.code(), "PROFILE.SETTING_LOCKED", "{field}");
        }
        // With nothing saved, the defaults are what's there.
        let mut defaults_back = Value::Object(defaults());
        defaults_back["subtitles"]["edge"] = json!("shadow");
        apply(
            None,
            &defaults_back,
            None,
            SettingsAccess::SubtitleStyleOnly,
        )
        .unwrap();
    }

    #[test]
    fn languages_match_across_two_and_three_letter_codes() {
        assert!(same_language("pt-BR", "por"));
        assert!(same_language("fr", "fre"));
        assert!(same_language("fr", "fra"));
        assert!(same_language("en", "en-GB"));
        assert!(same_language("fil", "fil"));
        assert!(!same_language("en", "fre"));
        assert!(!same_language("en", ""));
    }
}
