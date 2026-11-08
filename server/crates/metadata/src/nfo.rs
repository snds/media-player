//! NFO files: the XML sidecars Kodi and others write beside films and episodes (SRV-050).
//!
//! The layout followed is Kodi's published one: a `<movie>`, `<tvshow>` or `<episodedetails>`
//! root with fields such as `<title>`, `<year>`, `<mpaa>` and `<uniqueid type="tmdb">`.
//!
//! NFO files are untrusted. Reading one never touches the network or another file: the parser
//! reads events and loads no DTD, so an external entity can't be fetched, and an entity defined
//! inside the file is never expanded, so an entity bomb can't grow. A field holding any entity
//! other than XML's own five is dropped. The caller caps the file's size ([`MAX_NFO_BYTES`]),
//! and this module caps nesting, the number of events and the length of each field.
//!
//! Kodi also accepts an NFO that is only a link, such as an IMDb address. For those, and for XML
//! that won't parse, only IDs are read from the text.

use std::sync::LazyLock;

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use regex::Regex;

/// The largest NFO file read. Real ones with long cast lists are a few hundred KiB.
pub const MAX_NFO_BYTES: u64 = 1024 * 1024;
/// Deeper than this, the file is given up on.
const MAX_DEPTH: usize = 32;
/// More events than this, the file is given up on.
const MAX_EVENTS: usize = 100_000;
/// Longer fields are cut to this many characters.
const MAX_FIELD_CHARS: usize = 10_000;
/// Longer IDs are refused.
const MAX_ID_CHARS: usize = 64;

/// What the NFO describes, from its root element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NfoKind {
    /// `<movie>`.
    Movie,
    /// `<tvshow>`.
    Show,
    /// `<episodedetails>`.
    Episode,
    /// No root this module knows, or not XML. Only IDs are read.
    #[default]
    Other,
}

/// What one NFO file says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct Nfo {
    pub kind: NfoKind,
    pub title: Option<String>,
    pub original_title: Option<String>,
    pub sort_title: Option<String>,
    /// From `<year>`, or else the year of `<premiered>` or `<aired>`.
    pub year: Option<i64>,
    pub plot: Option<String>,
    /// From `<mpaa>` and `<certification>`, in that order.
    pub ratings: Vec<String>,
    /// `(provider, value)`, such as `("imdb", "tt0000001")`. Providers are `imdb`, `tmdb` and
    /// `tvdb`.
    pub ids: Vec<(String, String)>,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    /// An episode's `<showtitle>`.
    pub show_title: Option<String>,
    /// An episode's `<aired>`, as `YYYY-MM-DD`, when it's a real day.
    pub aired: Option<String>,
}

static IMDB_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\btt\d{7,10}\b").unwrap());
static TMDB_LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"themoviedb\.org/(?:movie|tv)/(\d{1,10})").unwrap());
static TVDB_LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"thetvdb\.com/\S*?(?:[?&]id=|/series/)(\d{1,10})").unwrap());

/// Reads an NFO file's bytes. `None` when there's nothing useful in it.
pub fn parse(bytes: &[u8]) -> Option<Nfo> {
    if bytes.len() as u64 > MAX_NFO_BYTES {
        return None;
    }
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).ok()?;
    match parse_xml(text) {
        Some(nfo) => Some(nfo),
        None => ids_from_text(text),
    }
}

/// Where the reader is inside a field.
struct Field {
    name: String,
    /// `<uniqueid type="...">` keeps its type here.
    id_type: Option<String>,
    text: String,
    /// An unknown entity, or text that can't be decoded, spoils the whole field.
    is_spoiled: bool,
}

fn parse_xml(text: &str) -> Option<Nfo> {
    // Text isn't trimmed piece by piece, or the spaces around `&amp;` would go. Each field is
    // trimmed whole when it's stored.
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);
    let mut nfo = Nfo::default();
    let mut depth = 0usize;
    let mut has_root = false;
    let mut field: Option<Field> = None;
    let mut events = 0usize;
    loop {
        events += 1;
        if events > MAX_EVENTS {
            return None;
        }
        let event = reader.read_event().ok()?;
        match event {
            Event::Start(start) => {
                depth += 1;
                if depth > MAX_DEPTH {
                    return None;
                }
                if depth == 1 {
                    nfo.kind = root_kind(&start);
                    has_root = true;
                } else if depth == 2 {
                    field = Some(open_field(&start));
                }
            }
            Event::Empty(_) if depth == 0 => return None,
            Event::End(_) => {
                if depth == 2
                    && let Some(done) = field.take()
                {
                    store(&mut nfo, done);
                }
                depth = depth.checked_sub(1)?;
                // Several roots, as in a file holding two episodes, keep the first.
                if depth == 0 && has_root {
                    break;
                }
            }
            Event::Text(t) if depth == 2 => {
                // The reader works on text already checked as UTF-8, so these can't fail.
                if let Some(f) = field.as_mut() {
                    push_text(f, &t.xml10_content());
                }
            }
            Event::CData(c) if depth == 2 => {
                if let Some(f) = field.as_mut() {
                    push_text(f, &c.xml10_content());
                }
            }
            Event::GeneralRef(r) if depth == 2 => {
                if let Some(f) = field.as_mut() {
                    match entity_text(&r) {
                        Some(c) => push_text(f, c.encode_utf8(&mut [0; 4])),
                        None => f.is_spoiled = true,
                    }
                }
            }
            Event::Eof => break,
            // Declarations, comments, processing instructions and the DOCTYPE are skipped. A
            // DOCTYPE's entities are never defined, so using one spoils its field.
            _ => {}
        }
    }
    if !has_root || nfo.kind == NfoKind::Other {
        return None;
    }
    Some(nfo)
}

fn root_kind(start: &BytesStart<'_>) -> NfoKind {
    match start.local_name().as_ref().to_ascii_lowercase().as_str() {
        "movie" => NfoKind::Movie,
        "tvshow" => NfoKind::Show,
        "episodedetails" => NfoKind::Episode,
        _ => NfoKind::Other,
    }
}

fn open_field(start: &BytesStart<'_>) -> Field {
    let name = start.local_name().as_ref().to_ascii_lowercase();
    let id_type = if name == "uniqueid" {
        // Only XML's own five entities resolve here. Any other spoils the attribute.
        start
            .try_get_attribute("type")
            .ok()
            .flatten()
            .and_then(|a| {
                a.normalized_value(XmlVersion::Implicit1_0)
                    .ok()
                    .map(|v| v.to_ascii_lowercase())
            })
    } else {
        None
    };
    Field {
        name,
        id_type,
        text: String::new(),
        is_spoiled: false,
    }
}

fn push_text(field: &mut Field, text: &str) {
    let room = MAX_FIELD_CHARS.saturating_sub(field.text.chars().count());
    field.text.extend(text.chars().take(room));
}

/// XML's own five entities and character references. Anything else is unknown.
fn entity_text(r: &quick_xml::events::BytesRef<'_>) -> Option<char> {
    if r.is_char_ref() {
        return r.resolve_char_ref().ok().flatten();
    }
    match r.xml10_content().as_ref() {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => None,
    }
}

fn store(nfo: &mut Nfo, field: Field) {
    if field.is_spoiled {
        return;
    }
    let value = field.text.trim();
    if value.is_empty() {
        return;
    }
    let set = |slot: &mut Option<String>| {
        if slot.is_none() {
            *slot = Some(value.to_string());
        }
    };
    match field.name.as_str() {
        "title" => set(&mut nfo.title),
        "originaltitle" => set(&mut nfo.original_title),
        "sorttitle" => set(&mut nfo.sort_title),
        "plot" => set(&mut nfo.plot),
        "outline" if nfo.plot.is_none() => set(&mut nfo.plot),
        "showtitle" => set(&mut nfo.show_title),
        "mpaa" | "certification" => nfo.ratings.push(value.to_string()),
        "year" => {
            if let Some(year) = year_of(value) {
                nfo.year = Some(year);
            }
        }
        "aired" => {
            if nfo.aired.is_none() {
                nfo.aired = date_of(value);
            }
            if nfo.year.is_none() {
                nfo.year = year_of(value);
            }
        }
        "premiered" if nfo.year.is_none() => nfo.year = year_of(value),
        "season" => nfo.season = small_number(value),
        "episode" => nfo.episode = small_number(value),
        "uniqueid" => {
            if let Some(kind) = field.id_type.as_deref() {
                add_id(nfo, kind, value);
            }
        }
        "imdbid" => add_id(nfo, "imdb", value),
        "tmdbid" => add_id(nfo, "tmdb", value),
        "tvdbid" => add_id(nfo, "tvdb", value),
        // Older files put an IMDb or TVDB number in `<id>`.
        "id" if value.starts_with("tt") => add_id(nfo, "imdb", value),
        "id" if nfo.kind != NfoKind::Movie => add_id(nfo, "tvdb", value),
        _ => {}
    }
}

/// A four-digit year from a field such as `2001` or `2001-06-01`.
pub(crate) fn year_of(text: &str) -> Option<i64> {
    let digits: String = text.trim().chars().take(4).collect();
    if digits.len() != 4 || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    digits
        .parse::<i64>()
        .ok()
        .filter(|y| (1870..=2200).contains(y))
}

/// A day from a field such as `2024-03-15`, as `YYYY-MM-DD`, if the day exists.
pub(crate) fn date_of(text: &str) -> Option<String> {
    let text = text.trim();
    let mut parts = text.get(..10)?.split('-');
    let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
    if (y.len(), m.len(), d.len()) != (4, 2, 2) {
        return None;
    }
    crate::filename::iso_date(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)
}

fn small_number(text: &str) -> Option<i64> {
    text.trim()
        .parse::<i64>()
        .ok()
        .filter(|n| (0..=100_000).contains(n))
}

/// Adds an ID if the provider is one the server knows and the value looks like an ID.
pub(crate) fn add_id(nfo: &mut Nfo, provider: &str, value: &str) {
    if let Some(id) = clean_id(provider, value)
        && !nfo.ids.iter().any(|(p, _)| *p == id.0)
    {
        nfo.ids.push(id);
    }
}

/// `(provider, value)` for an ID worth keeping, or `None`.
pub(crate) fn clean_id(provider: &str, value: &str) -> Option<(String, String)> {
    let provider = match provider.trim().to_ascii_lowercase().as_str() {
        "imdb" => "imdb",
        "tmdb" | "themoviedb" => "tmdb",
        "tvdb" | "thetvdb" => "tvdb",
        _ => return None,
    };
    let value = value.trim();
    let is_shaped = match provider {
        "imdb" => {
            value.len() > 2
                && value.starts_with("tt")
                && value[2..].chars().all(|c| c.is_ascii_digit())
        }
        _ => !value.is_empty() && value.chars().all(|c| c.is_ascii_digit()),
    };
    if !is_shaped || value.len() > MAX_ID_CHARS || value.trim_start_matches(['t', '0']).is_empty() {
        return None;
    }
    Some((provider.to_string(), value.to_string()))
}

/// IDs from an NFO that is only a link, or isn't XML that parses.
fn ids_from_text(text: &str) -> Option<Nfo> {
    let mut nfo = Nfo::default();
    if let Some(m) = IMDB_ID.find(text) {
        add_id(&mut nfo, "imdb", m.as_str());
    }
    if let Some(c) = TMDB_LINK.captures(text) {
        add_id(&mut nfo, "tmdb", &c[1]);
    }
    if let Some(c) = TVDB_LINK.captures(text) {
        add_id(&mut nfo, "tvdb", &c[1]);
    }
    (!nfo.ids.is_empty()).then_some(nfo)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_film() {
        let nfo = parse(
            br#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?>
            <movie>
              <title>The Quiet Hill</title>
              <originaltitle>La Colline</originaltitle>
              <sorttitle>Quiet Hill</sorttitle>
              <year>1998</year>
              <plot>A &amp; B walk &#x2014; slowly.</plot>
              <mpaa>Rated PG-13</mpaa>
              <uniqueid type="tmdb" default="true">900001</uniqueid>
              <uniqueid type="imdb">tt9000001</uniqueid>
              <uniqueid type="mystery">x</uniqueid>
              <actor><name>Someone</name><role>Title</role></actor>
            </movie>"#,
        )
        .unwrap();
        assert_eq!(nfo.kind, NfoKind::Movie);
        assert_eq!(nfo.title.as_deref(), Some("The Quiet Hill"));
        assert_eq!(nfo.original_title.as_deref(), Some("La Colline"));
        assert_eq!(nfo.sort_title.as_deref(), Some("Quiet Hill"));
        assert_eq!(nfo.year, Some(1998));
        assert_eq!(nfo.plot.as_deref(), Some("A & B walk \u{2014} slowly."));
        assert_eq!(nfo.ratings, ["Rated PG-13"]);
        assert_eq!(
            nfo.ids,
            [
                ("tmdb".to_string(), "900001".to_string()),
                ("imdb".to_string(), "tt9000001".to_string())
            ]
        );
    }

    #[test]
    fn reads_shows_and_episodes() {
        let show = parse(
            b"<tvshow><title>Harbour Lights</title><premiered>2011-03-04</premiered>\
              <certification>gb:12</certification><uniqueid type=\"tvdb\">700001</uniqueid></tvshow>",
        )
        .unwrap();
        assert_eq!(show.kind, NfoKind::Show);
        assert_eq!(show.year, Some(2011));
        assert_eq!(show.ratings, ["gb:12"]);
        assert_eq!(show.ids, [("tvdb".to_string(), "700001".to_string())]);

        // Two episodes in one file: the first counts.
        let episode = parse(
            b"<episodedetails><title>Low Tide</title><season>2</season><episode>5</episode>\
              <showtitle>Harbour Lights</showtitle><aired>2012-01-01</aired></episodedetails>\
              <episodedetails><title>High Tide</title><episode>6</episode></episodedetails>",
        )
        .unwrap();
        assert_eq!(episode.kind, NfoKind::Episode);
        assert_eq!(episode.title.as_deref(), Some("Low Tide"));
        assert_eq!((episode.season, episode.episode), (Some(2), Some(5)));
        assert_eq!(episode.show_title.as_deref(), Some("Harbour Lights"));
        assert_eq!(episode.year, Some(2012));
        assert_eq!(episode.aired.as_deref(), Some("2012-01-01"));
        assert_eq!(show.aired, None, "a show's premiere isn't an air date");
        assert_eq!(date_of("2012-02-30"), None, "no such day");
        assert_eq!(date_of("2012"), None);
    }

    #[test]
    fn entities_are_never_expanded_or_fetched() {
        // An external entity: the parser has no way to fetch it, and the field goes.
        let xxe = br#"<?xml version="1.0"?>
            <!DOCTYPE movie [<!ENTITY xxe SYSTEM "file:///etc/passwd">]>
            <movie><title>&xxe;</title><year>2001</year></movie>"#;
        let nfo = parse(xxe).unwrap();
        assert_eq!(nfo.title, None);
        assert_eq!(nfo.year, Some(2001), "the rest of the file still reads");

        // An entity bomb stays the size it was written.
        let mut bomb =
            String::from("<?xml version=\"1.0\"?><!DOCTYPE movie [<!ENTITY a \"aaaaaaaaaa\">");
        for i in 1..10 {
            let prev = if i == 1 {
                "a".to_string()
            } else {
                format!("a{}", i - 1)
            };
            bomb.push_str(&format!(
                "<!ENTITY a{i} \"{}\">",
                format!("&{prev};").repeat(10)
            ));
        }
        bomb.push_str("]><movie><title>&a9;</title><plot>ok</plot></movie>");
        let started = std::time::Instant::now();
        let nfo = parse(bomb.as_bytes()).unwrap();
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
        assert_eq!(nfo.title, None);
        assert_eq!(nfo.plot.as_deref(), Some("ok"));

        // An unknown entity in an attribute drops that ID.
        let nfo =
            parse(b"<movie><uniqueid type=\"&x;\">1</uniqueid><title>A</title></movie>").unwrap();
        assert!(nfo.ids.is_empty());
    }

    #[test]
    fn limits_hold() {
        let deep = format!("<movie>{}{}</movie>", "<a>".repeat(40), "</a>".repeat(40));
        assert_eq!(parse(deep.as_bytes()), None, "too deep");
        let long = format!("<movie><plot>{}</plot></movie>", "x".repeat(20_000));
        assert_eq!(
            parse(long.as_bytes())
                .unwrap()
                .plot
                .unwrap()
                .chars()
                .count(),
            MAX_FIELD_CHARS
        );
        let wide = format!(
            "<movie>{}<title>A</title></movie>",
            "<a/>".repeat(MAX_EVENTS + 1)
        );
        assert_eq!(parse(wide.as_bytes()), None, "too many events");
        // RUSTSEC-2026-0194: many attributes on one tag made reading `type` take quadratic time
        // before quick-xml 0.41. 80,000 fits under the size cap and took seconds then.
        let attrs: String = (0..80_000).map(|i| format!(" a{i}=\"\"")).collect();
        let crowded = format!(
            "<movie><uniqueid{attrs} type=\"tmdb\">900001</uniqueid><title>A</title></movie>"
        );
        assert!(crowded.len() < MAX_NFO_BYTES as usize);
        let started = std::time::Instant::now();
        let nfo = parse(crowded.as_bytes()).unwrap();
        assert!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(nfo.ids, [("tmdb".to_string(), "900001".to_string())]);

        // A good file, padded one byte past the cap, so only the cap can refuse it.
        let mut big = b"<movie><title>A</title></movie>".to_vec();
        big.resize(MAX_NFO_BYTES as usize + 1, b' ');
        assert_eq!(parse(&big), None, "too large");
        big.truncate(MAX_NFO_BYTES as usize);
        assert!(parse(&big).is_some(), "at the cap is fine");
    }

    #[test]
    fn broken_or_foreign_files_give_ids_or_nothing() {
        let link = parse(b"https://www.imdb.com/title/tt9000002/\n").unwrap();
        assert_eq!(link.kind, NfoKind::Other);
        assert_eq!(link.ids, [("imdb".to_string(), "tt9000002".to_string())]);
        let tmdb = parse(b"https://www.themoviedb.org/movie/900003-a-film").unwrap();
        assert_eq!(tmdb.ids, [("tmdb".to_string(), "900003".to_string())]);
        assert_eq!(parse(b"<movie><title>A</titel></movie>"), None);
        assert_eq!(parse(b"<album><title>A</title></album>"), None);
        assert_eq!(parse(b"\xff\xfe<movie/>"), None, "not UTF-8");
        assert_eq!(parse(b""), None);
        assert_eq!(parse(b"just some notes"), None);
        // A byte order mark is fine.
        let bom = parse(b"\xEF\xBB\xBF<movie><title>A</title></movie>").unwrap();
        assert_eq!(bom.title.as_deref(), Some("A"));
    }

    #[test]
    fn ids_must_look_like_ids() {
        assert_eq!(clean_id("TMDB", " 42 "), Some(("tmdb".into(), "42".into())));
        assert_eq!(clean_id("tmdb", "4x2"), None);
        assert_eq!(clean_id("tmdb", "0"), None);
        assert_eq!(clean_id("imdb", "tt"), None);
        assert_eq!(clean_id("imdb", "9000001"), None);
        assert_eq!(clean_id("anidb", "1"), None);
        assert_eq!(clean_id("tvdb", &"1".repeat(65)), None);
    }

    #[test]
    fn years_are_four_digits_in_range() {
        assert_eq!(year_of("2001-05-06"), Some(2001));
        assert_eq!(year_of("0001"), None);
        assert_eq!(year_of("20"), None);
        assert_eq!(year_of("abcd"), None);
    }
}
