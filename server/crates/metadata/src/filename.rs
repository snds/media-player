//! Titles, years, episode numbers and IDs read from file and folder names (SRV-050).
//!
//! This is the last local source, after NFO files and tags. It understands the common layouts:
//!
//! - Films: `Title (2001)/Title (2001).mkv`, `Title.2001.1080p.BluRay.mkv`, `Title [2001].mkv`,
//!   a folder that names the film when the file doesn't (`Title (2001)/movie.mkv`, or a disc's
//!   `VIDEO_TS` and `BDMV` folders), an edition after the year (`Title (2001) - Director's Cut`),
//!   and a film split over files (`Title (2001) - cd1.avi`).
//! - Episodes: `Show/Season 1/Show - S01E02 - Name.mkv`, `Show.1x02.mkv`, several episodes in one
//!   file (`S01E01-E02`, `1x01-02`), daily shows named by date (`Show 2024-03-15`, or year last
//!   when the day is over 12, `Show 15.03.2024`; `03.04.2024` reads two ways and isn't guessed),
//!   which get the date and no numbers, and, inside a
//!   show library only, a number alone, with the season from the folder or else season 1
//!   (`Season 1/02 - Name.mkv`, `Episode 3.mkv`, `[Group] Show - 012 [1080p].mkv`).
//!
//! IDs in braces or brackets, such as `{tmdb-123}` or `[imdbid-tt0000001]`, and an edition such as
//! `{edition-Director's Cut}`, are read and taken out of the title. Both `/` and `\` separate
//! folders.

use std::sync::LazyLock;

use regex::Regex;

use crate::nfo::clean_id;

/// What a film's name says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct MovieName {
    pub title: String,
    pub year: Option<i64>,
    pub ids: Vec<(String, String)>,
    pub edition: Option<String>,
    /// Which file of a film split over several, such as 2 for `cd2`.
    pub part: Option<i64>,
}

/// What a show's folder name says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct ShowName {
    pub title: String,
    pub year: Option<i64>,
    pub ids: Vec<(String, String)>,
}

/// What an episode's path says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct EpisodeName {
    pub show: ShowName,
    /// Empty for a daily show named by date: a name's date says nothing of the show's own
    /// numbering, which only an NFO file or tags can give.
    pub season: Option<i64>,
    /// Empty for a daily show named by date, as for `season`.
    pub episode: Option<i64>,
    /// A daily show's date, from names such as `Show 2024-03-15` or `Show 15.03.2024`.
    pub date: Option<NameDate>,
    /// The last episode in a file that holds several, such as 2 for `S01E01-E02`.
    pub episode_end: Option<i64>,
    /// True when nothing named the season and season 1 was assumed, as for a number alone.
    pub season_guessed: bool,
    /// The words after the episode number, if any, or the date for a daily show.
    pub title: Option<String>,
    pub ids: Vec<(String, String)>,
}

/// A date in an episode's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameDate {
    /// A date that reads only one way, as `YYYY-MM-DD`: year first (`2024-03-15`), or year last
    /// with a day over 12 (`15.03.2024`, or `03.15.2024`).
    Known(String),
    /// Year last with both other numbers 12 or under, such as `03.04.2024`, which could be the
    /// 3rd of April or the 4th of March. Not guessed: it's kept as written, for review.
    Unclear {
        /// The year, which is clear.
        year: i64,
        /// The date as written, with dots: `03.04.2024`.
        written: String,
    },
}

impl NameDate {
    /// The year, which both kinds know.
    pub fn year(&self) -> i64 {
        match self {
            // `YYYY-MM-DD`, checked when it was made.
            NameDate::Known(iso) => iso[..4].parse().unwrap_or_default(),
            NameDate::Unclear { year, .. } => *year,
        }
    }
}

/// The date as `YYYY-MM-DD`, if the day exists: no 31st of April, and the 29th of February only
/// in a leap year.
pub(crate) fn iso_date(year: i64, month: i64, day: i64) -> Option<String> {
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    ((1..=days).contains(&day) && (1..=9999).contains(&year))
        .then(|| format!("{year:04}-{month:02}-{day:02}"))
}

static ID_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)[\[{]\s*(imdb|tmdb|tvdb)(?:id)?\s*[-=]\s*(tt\d+|\d+)\s*[\]}]").unwrap()
});
static EDITION_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\{\s*edition\s*-\s*([^}]{1,100})\}").unwrap());
static BRACKETS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[[^\]]*\]|\{[^}]*\}").unwrap());
/// A year alone in square brackets, which stays a year: `Title [2001]`.
static BRACKET_YEAR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\s*((?:18|19|20)\d{2})\s*\]").unwrap());
static DIGITS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+").unwrap());
/// Where release details start. Everything from here on isn't the title.
static RELEASE_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)\b(
            2160p|1080p|1080i|720p|576p|480p|4k|uhd|hdr10|hdr|dovi|10bit|
            blu[\s-]?ray|bdrip|brrip|bdremux|remux|bd|web[\s-]?dl|webrip|hdtv|dvdrip|hdrip|
            x264|x265|h264|h265|hevc|xvid|divx|
            ac3|eac3|truehd|aac|dts|atmos|
            proper|repack
        )\b",
    )
    .unwrap()
});
/// A disc number, which ends a title even without a year: `Title - cd1`.
static DISC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(?:cd|dis[ck])\s?\d{1,2}\b").unwrap());
/// A part number after the title: `cd1`, `disc 2`, `part1`, `pt2`.
static PART: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|[\s(-])(?:cd|dis[ck]|part|pt)\s?(\d{1,2})(?:[\s)-]|$)").unwrap()
});
/// Editions written after the title, without `{edition-...}`.
static EDITION_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)\b(?:
            (director'?s\s+cut)|
            (extended(?:\s+(?:edition|cut|version))?)|
            (theatrical(?:\s+(?:cut|edition|version))?)|
            (unrated(?:\s+(?:edition|cut))?)|
            (uncut)|
            (remastered)|
            (special\s+edition)|
            (final\s+cut)|
            (imax(?:\s+edition)?)|
            (anniversary\s+edition)
        )\b",
    )
    .unwrap()
});
/// What each group in [`EDITION_WORDS`] is stored as.
const EDITION_NAMES: &[&str] = &[
    "Director's Cut",
    "Extended",
    "Theatrical",
    "Unrated",
    "Uncut",
    "Remastered",
    "Special Edition",
    "Final Cut",
    "IMAX",
    "Anniversary Edition",
];
/// File names that say nothing about the film, so its folder names it.
static GENERIC_STEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(?:movie|film|video|feature|main|vts_\d{2}_\d|video_ts|\d{5}|title_?t?\d{2})$",
    )
    .unwrap()
});
/// A folder per disc of a film split over several: `CD1`, `Disc 2`.
static PART_FOLDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:cd|dis[ck]|part)[\s._-]?(\d{1,2})$").unwrap());
/// Folders inside a disc's copy, which never name the film.
const DISC_FOLDERS: &[&str] = &[
    "video_ts", "bdmv", "stream", "playlist", "clipinf", "backup",
];
static VERSION_MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[vV]\d").unwrap());
static SXXEYY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:^|[^a-z0-9])s(\d{1,3})[\s._-]*e(\d{1,4})").unwrap());
/// More episodes after `S01E01`: `E02`, `-E02`, `-02`, `-S01E02`.
static MORE_SXXEYY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:[\s._]*-[\s._]*(?:s\d{1,3}[\s._-]*)?e?|[\s._-]*e)(\d{1,4})").unwrap()
});
static NXNN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:^|[^a-z0-9])(\d{1,2})x(\d{2,3})").unwrap());
/// More episodes after `1x01`: `-02`, `-1x02`.
static MORE_NXNN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^[\s._]*-[\s._]*(?:\d{1,2}x)?(\d{2,3})").unwrap());
/// A date, for daily shows: `2024-03-15`, `2024.03.15`, `2024_03_15`.
static DATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|[^0-9])((?:19|20)\d{2})[.\-_ ](0[1-9]|1[0-2])[.\-_ ](0[1-9]|[12]\d|3[01])(?:[^0-9]|$)")
        .unwrap()
});
/// A date with the year last, for daily shows: `15.03.2024`, `15-03-2024`, `03.15.2024`. Two digits
/// each for the day and month, so `DTS 5.1 2019` isn't one.
static DATE_YEAR_LAST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|[^0-9])([0-3]\d)[.\-_ ]([0-3]\d)[.\-_ ]((?:19|20)\d{2})(?:[^0-9]|$)").unwrap()
});
/// A number after a word that says it's an episode: `Episode 3`, `Ep07`, `E02`, `Special 4`.
static EPISODE_WORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:^|[^a-z0-9])(episode|ep|e|part|pt|special)\s?(\d{1,4})(?:v\d)?(?:[^a-z0-9]|$)",
    )
    .unwrap()
});
/// A number at the start: `02 - Name`.
static LEADING_NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(\d{1,3})(?:\s|$)").unwrap());
/// A number after a dash, as anime releases number episodes: `Show - 012v2`.
static DASH_NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|\s)-\s*(\d{1,4})(?:v\d)?(?:\s|$)").unwrap());
static SEASON_WORD_FOLDER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(.*?)[\s._-]*\b(?:season|series|staffel|saison)[\s._-]*(\d{1,4})$").unwrap()
});
static SEASON_SHORT_FOLDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(.*?)[\s._-]*\bs(\d{1,4})$").unwrap());
static SPECIALS_FOLDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(.*?)[\s._-]*\bspecials?$").unwrap());

/// Folder names that hold extras rather than the film or episode itself.
const EXTRAS_FOLDERS: &[&str] = &[
    "extras",
    "extra",
    "featurettes",
    "behind the scenes",
    "deleted scenes",
    "interviews",
    "scenes",
    "shorts",
    "trailers",
    "trailer",
    "samples",
    "sample",
    "clips",
    "backdrops",
];
/// Name endings that mark an extra, such as `Film-trailer.mkv`.
const EXTRAS_SUFFIXES: &[&str] = &[
    "-trailer",
    "-sample",
    "-featurette",
    "-behindthescenes",
    "-deleted",
    "-interview",
    "-scene",
    "-short",
    "-other",
    "-extra",
    ".sample",
];
/// Whole file names that mark an extra.
const EXTRAS_NAMES: &[&str] = &[
    "sample",
    "trailer",
    "teaser",
    "featurette",
    "behindthescenes",
    "behind the scenes",
    "deleted scenes",
    "making of",
];
/// A trailer or sample named after a separator, such as `Film (2001) - Trailer` or `Film.SAMPLE`.
static EXTRAS_ENDING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)[._-]\s*(?:trailer|teaser|sample)\d*$").unwrap());

/// The parts of a relative path, whichever separator it uses.
pub(crate) fn components(relative: &str) -> Vec<&str> {
    relative
        .split(['/', '\\'])
        .filter(|c| !c.is_empty())
        .collect()
}

/// The season a folder names, and any words before it: `Season 1` is `(1, "")`, `Show - S02` is
/// `(2, "Show")` and `Specials` is `(0, "")`.
fn season_folder(name: &str) -> Option<(i64, &str)> {
    if let Some(c) = SEASON_WORD_FOLDER
        .captures(name)
        .or_else(|| SEASON_SHORT_FOLDER.captures(name))
    {
        return Some((c[2].parse().ok()?, c.get(1).map_or("", |m| m.as_str())));
    }
    SPECIALS_FOLDER
        .captures(name)
        .map(|c| (0, c.get(1).map_or("", |m| m.as_str())))
}

/// True for `Season 1`, `Series 02`, `S01`, `Show - Season 2`, `Specials` and the like.
pub(crate) fn is_season_folder(name: &str) -> bool {
    season_folder(name).is_some()
}

/// A file name without its extension.
fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(s, _)| s)
}

/// True for trailers, samples and other extras, which aren't items of their own yet.
pub fn is_extra(relative: &str) -> bool {
    let parts = components(relative);
    let Some((file, folders)) = parts.split_last() else {
        return false;
    };
    let lower = stem(file).to_lowercase();
    folders
        .iter()
        .any(|f| EXTRAS_FOLDERS.contains(&f.to_lowercase().as_str()))
        || EXTRAS_SUFFIXES.iter().any(|s| lower.ends_with(s))
        || EXTRAS_ENDING.is_match(&lower)
        || lower.starts_with("sample-")
        || lower.starts_with("sample.")
        || EXTRAS_NAMES.contains(&lower.as_str())
}

/// Turns dots and underscores into spaces when the name uses them instead of spaces.
fn spaced(text: &str) -> String {
    if text.contains(' ') {
        text.replace('_', " ")
    } else {
        text.replace(['.', '_'], " ")
    }
}

/// A name with IDs, groups and other bracketed notes taken out, and spaces between words.
fn cleaned(name: &str) -> String {
    let years_kept = BRACKET_YEAR.replace_all(name, " ($1) ");
    spaced(&BRACKETS.replace_all(&years_kept, " "))
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Takes separators and stray brackets off both ends.
fn trim_title(text: &str) -> String {
    collapse(text.trim_matches(|c: char| c.is_whitespace() || "-–_.,:;([{".contains(c)))
}

fn ids_of(text: &str) -> Vec<(String, String)> {
    let mut ids: Vec<(String, String)> = Vec::new();
    for c in ID_TAG.captures_iter(text) {
        if let Some(id) = clean_id(&c[1], &c[2])
            && !ids.iter().any(|(p, _)| *p == id.0)
        {
            ids.push(id);
        }
    }
    ids
}

/// Years standing on their own, as `(start, end, year)`: four digits from 1800 to 2099, with
/// nothing but a space, a bracket or an end on either side.
fn years(text: &str) -> impl Iterator<Item = (usize, usize, i64)> + '_ {
    DIGITS.find_iter(text).filter_map(move |m| {
        let ok_before = text[..m.start()]
            .chars()
            .next_back()
            .is_none_or(|c| c.is_whitespace() || "([".contains(c));
        let ok_after = text[m.end()..]
            .chars()
            .next()
            .is_none_or(|c| c.is_whitespace() || ")]".contains(c));
        let year: i64 = m.as_str().parse().ok()?;
        (m.len() == 4 && (1800..=2099).contains(&year) && ok_before && ok_after).then_some((
            m.start(),
            m.end(),
            year,
        ))
    })
}

/// One name split into a title, a year, and what comes after the title.
struct Split {
    title: String,
    year: Option<i64>,
    rest: String,
}

/// Splits a name such as `Title (2001) [tmdbid-1]`, `Title.2001.1080p` or `Title - cd1`.
fn split_name(name: &str) -> Split {
    let text = cleaned(name);
    // The last year that isn't the whole title, so `1917 (2019)` is 1917 from 2019.
    let year = years(&text)
        .filter(|(start, _, _)| !text[..*start].trim().is_empty())
        .last();
    // With a year, the title is what comes before it. Without one, it ends where release
    // details such as `1080p`, or a disc number, start.
    let (before, rest, year) = match year {
        Some((start, end, year)) => (&text[..start], &text[end..], Some(year)),
        None => {
            let stop = [RELEASE_WORDS.find(&text), DISC.find(&text)]
                .into_iter()
                .flatten()
                .map(|m| m.start())
                .filter(|&i| !text[..i].trim().is_empty())
                .min();
            match stop {
                Some(i) => (&text[..i], &text[i..], None),
                None => (text.as_str(), "", None),
            }
        }
    };
    let title = article_first(&trim_title(before));
    Split {
        title: if title.is_empty() {
            trim_title(&text)
        } else {
            title
        },
        year,
        rest: rest.to_string(),
    }
}

/// `Long Quay, The` back to `The Long Quay`.
fn article_first(title: &str) -> String {
    for article in ["The", "A", "An"] {
        if let Some(head) = title.strip_suffix(article)
            && let Some(head) = head.strip_suffix(", ")
            && !head.is_empty()
        {
            return format!("{article} {head}");
        }
    }
    title.to_string()
}

/// An edition written in words after the title, such as `Directors Cut` or `EXTENDED`.
fn edition_in(rest: &str) -> Option<String> {
    let c = EDITION_WORDS.captures(rest)?;
    (1..c.len())
        .find(|&i| c.get(i).is_some())
        .map(|i| EDITION_NAMES[i - 1].to_string())
}

fn part_in(rest: &str) -> Option<i64> {
    PART.captures(rest)?[1].parse().ok().filter(|&n| n > 0)
}

/// Reads a film from its path. Uses the folder when the file name has no year and the folder
/// does, as in `Title (2001)/Title.mkv`, or when the file's name says nothing, as in
/// `Title (2001)/movie.mkv` or `Title (2001)/VIDEO_TS/VTS_01_1.VOB`.
pub fn parse_movie(relative: &str) -> MovieName {
    let parts = components(relative);
    let (file, mut folders) = match parts.split_last() {
        Some((file, folders)) => (*file, folders),
        None => (relative, &[][..]),
    };
    let file_stem = stem(file);
    // A disc's own folders say nothing; the one above them names the film.
    let mut generic = GENERIC_STEM.is_match(file_stem);
    while let Some((last, above)) = folders.split_last()
        && DISC_FOLDERS.contains(&last.to_lowercase().as_str())
    {
        folders = above;
        generic = true;
    }
    // A folder per disc says which part this is, and the folder above it names the film.
    let mut folder_part = None;
    if let Some((last, above)) = folders.split_last()
        && let Some(c) = PART_FOLDER.captures(last)
    {
        folder_part = c[1].parse().ok();
        folders = above;
    }
    let mut ids = ids_of(file_stem);
    let own = split_name(file_stem);
    let mut edition = EDITION_TAG
        .captures(file_stem)
        .map(|c| collapse(&c[1]))
        .filter(|e| !e.is_empty())
        .or_else(|| edition_in(&own.rest));
    let part = part_in(&own.rest).or(folder_part);
    let (mut title, mut year) = (own.title, own.year);
    if let Some(folder) = folders.last() {
        for id in ids_of(folder) {
            if !ids.iter().any(|(p, _)| *p == id.0) {
                ids.push(id);
            }
        }
        let named = split_name(folder);
        if generic || (year.is_none() && named.year.is_some()) {
            title = named.title;
            year = named.year;
            edition = edition.or_else(|| edition_in(&named.rest));
        }
    }
    MovieName {
        title,
        year,
        ids,
        edition,
        part,
    }
}

/// Reads a show from its folder's name, such as `Show (2011) [tvdbid-1]`.
fn parse_show(name: &str) -> ShowName {
    let split = split_name(name);
    ShowName {
        title: split.title,
        year: split.year,
        ids: ids_of(name),
    }
}

/// Where an episode number was found in a name.
struct Found {
    /// `None` when the name gives a number alone, or a date.
    season: Option<i64>,
    /// `None` when the name gives a date.
    episode: Option<i64>,
    episode_end: Option<i64>,
    date: Option<NameDate>,
    /// The name before the number, which may name the show, and after it, which may name the
    /// episode.
    before: String,
    after: String,
    /// A title to use when nothing follows the number, such as the date of a daily show.
    fallback_title: Option<String>,
}

/// True when the next character doesn't carry on a word or number. A release's version mark,
/// as in `S01E02v2`, doesn't count.
fn ends_cleanly(text: &str) -> bool {
    let text = VERSION_MARK.find(text).map_or(text, |m| &text[m.end()..]);
    text.chars().next().is_none_or(|c| !c.is_alphanumeric())
}

/// Reads more episode numbers after the first, as long as `more` keeps matching. Returns the
/// last one, if it's later than `first`, and where reading stopped.
fn more_episodes(text: &str, mut at: usize, more: &Regex, first: i64) -> (Option<i64>, usize) {
    let mut last = first;
    while let Some(c) = more.captures(&text[at..]) {
        let end = at + c.get(0).map_or(0, |m| m.end());
        let rest = &text[end..];
        let Some(n) = c[1]
            .parse::<i64>()
            .ok()
            .filter(|_| ends_cleanly(rest) || more.is_match(rest))
        else {
            break;
        };
        last = n;
        at = end;
    }
    ((last > first).then_some(last), at)
}

/// `S01E02`, a date, or `1x02`: forms that can't be anything but an episode.
fn strict_episode(file_stem: &str) -> Option<Found> {
    if let Some(c) = SXXEYY.captures(file_stem)
        && let Some(whole) = c.get(0)
        && let (Ok(season), Ok(episode)) = (c[1].parse::<i64>(), c[2].parse::<i64>())
    {
        let (episode_end, stop) = more_episodes(file_stem, whole.end(), &MORE_SXXEYY, episode);
        if ends_cleanly(&file_stem[stop..]) {
            return Some(Found {
                season: Some(season),
                episode: Some(episode),
                episode_end,
                date: None,
                before: file_stem[..whole.start()].to_string(),
                after: file_stem[stop..].to_string(),
                fallback_title: None,
            });
        }
    }
    if let Some(c) = DATE.captures(file_stem)
        && let (Some(y), Some(d)) = (c.get(1), c.get(3))
        && let (Ok(year), Ok(month), Ok(day)) = (
            y.as_str().parse::<i64>(),
            c[2].parse::<i64>(),
            d.as_str().parse::<i64>(),
        )
        && let Some(iso) = iso_date(year, month, day)
    {
        return Some(Found {
            season: None,
            episode: None,
            episode_end: None,
            date: Some(NameDate::Known(iso.clone())),
            before: file_stem[..y.start()].to_string(),
            after: file_stem[d.end()..].to_string(),
            fallback_title: Some(iso),
        });
    }
    if let Some(found) = year_last_date(file_stem) {
        return Some(found);
    }
    if let Some(c) = NXNN.captures(file_stem)
        && let Some(whole) = c.get(0)
        && ends_cleanly(&file_stem[whole.end()..])
        && let (Ok(season), Ok(episode)) = (c[1].parse::<i64>(), c[2].parse::<i64>())
    {
        let (episode_end, stop) = more_episodes(file_stem, whole.end(), &MORE_NXNN, episode);
        return Some(Found {
            season: Some(season),
            episode: Some(episode),
            episode_end,
            date: None,
            before: file_stem[..whole.start()].to_string(),
            after: file_stem[stop..].to_string(),
            fallback_title: None,
        });
    }
    None
}

/// A date with the year last: `15.03.2024`. With one of the first two numbers over 12, it reads
/// only one way, day first or month first. With both 12 or under, it could be either, so it's
/// kept as written and not guessed.
fn year_last_date(file_stem: &str) -> Option<Found> {
    let c = DATE_YEAR_LAST.captures(file_stem)?;
    let (a_at, y_at) = (c.get(1)?, c.get(3)?);
    let (a, b, year): (i64, i64, i64) = (
        a_at.as_str().parse().ok()?,
        c[2].parse().ok()?,
        y_at.as_str().parse().ok()?,
    );
    let date = match (a, b) {
        (13..=31, 1..=12) => NameDate::Known(iso_date(year, b, a)?),
        (1..=12, 13..=31) => NameDate::Known(iso_date(year, a, b)?),
        (1..=12, 1..=12) => NameDate::Unclear {
            year,
            written: format!("{a:02}.{b:02}.{year:04}"),
        },
        _ => return None,
    };
    let fallback = match &date {
        NameDate::Known(iso) => iso.clone(),
        NameDate::Unclear { written, .. } => written.clone(),
    };
    Some(Found {
        season: None,
        episode: None,
        episode_end: None,
        date: Some(date),
        before: file_stem[..a_at.start()].to_string(),
        after: file_stem[y_at.end()..].to_string(),
        fallback_title: Some(fallback),
    })
}

/// A number alone, which is an episode only in a show library: `Episode 3`, `Special 4`,
/// `02 - Name` or `Show - 012`.
fn loose_episode(file_stem: &str) -> Option<Found> {
    let text = cleaned(file_stem);
    let found = |m: regex::Match<'_>, whole: regex::Match<'_>, season: Option<i64>| {
        let episode: i64 = m.as_str().parse().ok()?;
        Some(Found {
            season,
            episode: Some(episode),
            episode_end: None,
            date: None,
            before: text[..whole.start()].to_string(),
            after: text[whole.end()..].to_string(),
            fallback_title: None,
        })
    };
    if let Some(c) = EPISODE_WORD.captures(&text) {
        let special = c[1].eq_ignore_ascii_case("special");
        return found(c.get(2)?, c.get(0)?, special.then_some(0));
    }
    if let Some(c) = LEADING_NUMBER.captures(&text) {
        return found(c.get(1)?, c.get(0)?, None);
    }
    // Four digits that look like a year are a year, not an episode.
    DASH_NUMBER
        .captures_iter(&text)
        .find(|c| years(&c[1]).next().is_none())
        .and_then(|c| found(c.get(1)?, c.get(0)?, None))
}

/// Reads an episode from its path, or `None` when no episode number or show can be found. A
/// number alone counts, with the season from the folder, or else season 1; this is for show
/// libraries, where every file is an episode.
pub fn parse_episode(relative: &str) -> Option<EpisodeName> {
    parse_episode_with(relative, true)
}

/// True when the name says the file is an episode: `S01E02`, `1x02` or a date, or any episode
/// number inside a season folder. For libraries of unknown type, where a number alone could be
/// part of a film's title.
pub fn looks_like_episode(relative: &str) -> bool {
    let in_season_folder = components(relative)
        .iter()
        .rev()
        .nth(1)
        .is_some_and(|f| is_season_folder(f));
    parse_episode_with(relative, in_season_folder).is_some()
}

fn parse_episode_with(relative: &str, loose: bool) -> Option<EpisodeName> {
    let parts = components(relative);
    let (file, folders) = parts.split_last()?;
    let file_stem = stem(file);
    let found = strict_episode(file_stem).or_else(|| {
        if loose {
            loose_episode(file_stem)
        } else {
            None
        }
    })?;

    // The show is the folder above `Season 1`, or the words before the season in a folder such
    // as `Show - Season 1`, or else the folder the file is in, or else the words before the
    // episode number.
    let season_dir = folders.last().and_then(|f| season_folder(f));
    let show = match (season_dir, folders.len()) {
        (Some(_), n) if n >= 2 => parse_show(folders[n - 2]),
        (Some((_, words)), _) if !words.trim().is_empty() => parse_show(words),
        (Some(_), _) => parse_show(&found.before),
        (None, 0) => parse_show(&found.before),
        (None, n) => parse_show(folders[n - 1]),
    };
    if show.title.is_empty() {
        return None;
    }
    // A daily show's date says nothing of its numbering, and a season folder beside it, such as
    // `Season 2024`, only names the year again.
    let (season, season_guessed) = match (found.season, season_dir, &found.date) {
        (_, _, Some(_)) => (None, false),
        (Some(season), _, None) => (Some(season), false),
        (None, Some((season, _)), None) => (Some(season), false),
        (None, None, None) => (Some(1), true),
    };

    let after = spaced(&BRACKETS.replace_all(&found.after, " "));
    let after = match RELEASE_WORDS.find(&after) {
        Some(m) => &after[..m.start()],
        None => after.as_str(),
    };
    let title = Some(trim_title(after))
        .filter(|t| !t.is_empty())
        .or(found.fallback_title);
    Some(EpisodeName {
        show,
        season,
        episode: found.episode,
        episode_end: found.episode_end,
        date: found.date,
        season_guessed,
        title,
        ids: ids_of(file_stem),
    })
}

/// A key that two spellings of one title share: lower case letters and digits, single spaces.
pub fn title_key(title: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in title.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            if gap && !out.is_empty() {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        } else if c != '\'' {
            gap = true;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn movie(path: &str) -> (String, Option<i64>) {
        let m = parse_movie(path);
        (m.title, m.year)
    }

    #[test]
    fn films_from_common_layouts() {
        for (path, title, year) in [
            (
                "Quiet Hill (1998)/Quiet Hill (1998).mkv",
                "Quiet Hill",
                Some(1998),
            ),
            (
                "Quiet.Hill.1998.1080p.BluRay.x264-GRP.mkv",
                "Quiet Hill",
                Some(1998),
            ),
            ("Quiet_Hill_1998.mp4", "Quiet Hill", Some(1998)),
            ("Quiet Hill.mkv", "Quiet Hill", None),
            ("Quiet Hill 1080p.mkv", "Quiet Hill", None),
            ("1917 (2019).mkv", "1917", Some(2019)),
            ("2049.mkv", "2049", None),
            ("Mr. Owl (2003).mkv", "Mr. Owl", Some(2003)),
            ("Quiet Hill (1998)/movie.mkv", "Quiet Hill", Some(1998)),
            (
                "Quiet Hill (1998)/Quiet Hill - 2160p.mkv",
                "Quiet Hill",
                Some(1998),
            ),
            (
                "Quiet Hill (1998) [tmdbid-900001].mkv",
                "Quiet Hill",
                Some(1998),
            ),
            (
                "Quiet Hill (1998) {edition-Director's Cut}.mkv",
                "Quiet Hill",
                Some(1998),
            ),
            (
                r"Quiet Hill (1998)\Quiet Hill (1998).mkv",
                "Quiet Hill",
                Some(1998),
            ),
        ] {
            assert_eq!(movie(path), (title.to_string(), year), "{path}");
        }
    }

    #[test]
    fn ids_and_editions_come_out_of_names() {
        let m = parse_movie(
            "Quiet Hill (1998) [imdbid-tt9000001]/Quiet Hill (1998) {tmdb-900001} {edition-Final Cut}.mkv",
        );
        assert_eq!(
            m.ids,
            [
                ("tmdb".to_string(), "900001".to_string()),
                ("imdb".to_string(), "tt9000001".to_string())
            ]
        );
        assert_eq!(m.edition.as_deref(), Some("Final Cut"));
        assert_eq!(m.title, "Quiet Hill");
        assert!(parse_movie("A {tmdb-abc}.mkv").ids.is_empty());
    }

    #[test]
    fn episodes_from_common_layouts() {
        for (path, show, season, episode, title) in [
            (
                "Harbour Lights/Season 2/Harbour Lights - S02E05 - Low Tide.mkv",
                "Harbour Lights",
                2,
                5,
                Some("Low Tide"),
            ),
            (
                "Harbour Lights/Season 02/s02e05.mkv",
                "Harbour Lights",
                2,
                5,
                None,
            ),
            (
                "Harbour.Lights.S02E05.720p.HDTV.mkv",
                "Harbour Lights",
                2,
                5,
                None,
            ),
            (
                "Harbour Lights/Harbour.Lights.2x05.mkv",
                "Harbour Lights",
                2,
                5,
                None,
            ),
            (
                "Harbour Lights (2011)/Specials/Harbour Lights S00E01.mkv",
                "Harbour Lights",
                0,
                1,
                None,
            ),
            (
                "Harbour Lights/Season 1/Harbour Lights - S01E01E02 - Pilot.mkv",
                "Harbour Lights",
                1,
                1,
                Some("Pilot"),
            ),
        ] {
            let e = parse_episode(path).unwrap_or_else(|| panic!("{path}"));
            assert_eq!(
                (
                    e.show.title.as_str(),
                    e.season,
                    e.episode,
                    e.title.as_deref()
                ),
                (show, Some(season), Some(episode), title),
                "{path}"
            );
        }
        let with_year =
            parse_episode("Harbour Lights (2011) [tvdbid-700001]/Season 1/S01E01.mkv").unwrap();
        assert_eq!(with_year.show.year, Some(2011));
        assert_eq!(
            with_year.show.ids,
            [("tvdb".to_string(), "700001".to_string())]
        );
    }

    #[test]
    fn no_episode_number_is_no_episode() {
        assert_eq!(parse_episode("Harbour Lights/Season 1/Pilot.mkv"), None);
        assert_eq!(parse_episode("Quiet Hill (1998).mkv"), None);
        assert_eq!(parse_episode("S01E01.mkv"), None, "no show name anywhere");
        // Words that only contain the pattern don't count.
        assert_eq!(parse_episode("Classe01e02.mkv"), None);
    }

    #[test]
    fn extras_are_spotted() {
        assert!(is_extra("Quiet Hill (1998)/Extras/Making of.mkv"));
        assert!(is_extra("Quiet Hill (1998)/Quiet Hill-trailer.mkv"));
        assert!(is_extra("Quiet Hill (1998)/sample.mkv"));
        assert!(!is_extra("Quiet Hill (1998)/Quiet Hill (1998).mkv"));
        assert!(!is_extra("Other People (2004).mkv"));
    }

    #[test]
    fn title_keys_ignore_case_and_punctuation() {
        assert_eq!(title_key("Quiet Hill"), title_key("quiet.hill"));
        assert_eq!(title_key("Owl's Night: Part 2"), "owls night part 2");
        assert_eq!(title_key("  "), "");
        assert_eq!(title_key("Amélie"), "amélie");
    }

    #[test]
    fn years_in_square_brackets_stay_years_and_a_year_after_a_year_counts() {
        assert_eq!(
            movie("Glasswater [1987].mkv"),
            ("Glasswater".into(), Some(1987))
        );
        assert_eq!(
            movie("Room.1999.2006.1080p.mkv"),
            ("Room 1999".into(), Some(2006))
        );
        assert_eq!(
            movie("Long Quay, The (2013).mkv"),
            ("The Long Quay".into(), Some(2013))
        );
    }

    #[test]
    fn a_disc_copy_or_a_name_that_says_nothing_takes_the_folders_name() {
        for path in [
            "Quiet Hill (1998)/VIDEO_TS/VTS_01_1.VOB",
            "Quiet Hill (1998)/BDMV/STREAM/00000.m2ts",
            "Quiet Hill (1998)/movie.mkv",
            r"Quiet Hill (1998)\BDMV\STREAM\00001.m2ts",
        ] {
            assert_eq!(movie(path), ("Quiet Hill".into(), Some(1998)), "{path}");
        }
        let split = parse_movie("Quiet Hill (1998)/CD2/qh.avi");
        assert_eq!(
            (split.title.as_str(), split.year, split.part),
            ("Quiet Hill", Some(1998), Some(2))
        );
    }

    #[test]
    fn editions_in_words_go_to_the_edition_not_the_title() {
        for (path, edition) in [
            (
                "Quiet.Hill.1998.Directors.Cut.1080p.BluRay.mkv",
                "Director's Cut",
            ),
            ("Quiet Hill (1998) - Extended Edition.mkv", "Extended"),
            ("Quiet.Hill.1998.EXTENDED.mkv", "Extended"),
            ("Quiet Hill (1998) - Special Edition.mkv", "Special Edition"),
            (
                "Quiet Hill (1998)/Quiet Hill (1998) - Theatrical Cut.mkv",
                "Theatrical",
            ),
        ] {
            let m = parse_movie(path);
            assert_eq!(
                (m.title.as_str(), m.edition.as_deref()),
                ("Quiet Hill", Some(edition)),
                "{path}"
            );
        }
        // Quality isn't an edition, and words before the year are the title's.
        let m = parse_movie("Quiet Hill (1998) 4K Remux.mkv");
        assert_eq!((m.title.as_str(), m.edition), ("Quiet Hill", None));
        let m = parse_movie("The Final Cut (2004).mkv");
        assert_eq!((m.title.as_str(), m.edition), ("The Final Cut", None));
        // A written edition tag wins over words.
        let m = parse_movie("Quiet Hill (1998) {edition-Rough Cut} Extended.mkv");
        assert_eq!(m.edition.as_deref(), Some("Rough Cut"));
    }

    #[test]
    fn a_film_split_over_files_knows_its_part() {
        for (path, title, year, part) in [
            ("Quiet Hill (1998) - cd1.avi", "Quiet Hill", Some(1998), 1),
            ("Quiet.Hill.1998.CD2.avi", "Quiet Hill", Some(1998), 2),
            ("Quiet Hill (1998) - part2.mkv", "Quiet Hill", Some(1998), 2),
            ("Quiet Hill (1998) pt1.mkv", "Quiet Hill", Some(1998), 1),
            ("Quiet Hill - disc2.mkv", "Quiet Hill", None, 2),
        ] {
            let m = parse_movie(path);
            assert_eq!(
                (m.title.as_str(), m.year, m.part),
                (title, year, Some(part)),
                "{path}"
            );
        }
        let sequel = parse_movie("Quiet Hill Part 2 (2003).mkv");
        assert_eq!(
            (sequel.title.as_str(), sequel.part),
            ("Quiet Hill Part 2", None)
        );
    }

    #[test]
    fn several_episodes_in_one_file_keep_the_range() {
        for (path, first, last) in [
            (
                "Harbour Lights/Harbour Lights - S01E01-E02 - Pilot.mkv",
                1,
                Some(2),
            ),
            ("Harbour Lights/Harbour Lights S01E01E02E03.mkv", 1, Some(3)),
            ("Harbour.Lights.S01E05-06.720p.mkv", 5, Some(6)),
            ("Harbour Lights/Harbour Lights - 1x05-1x06.mkv", 5, Some(6)),
            (
                "Harbour Lights/Harbour Lights - 1x05-06 - Low Tide.mkv",
                5,
                Some(6),
            ),
            ("Harbour.Lights.S01E05-720p.mkv", 5, None),
            ("Harbour.Lights.S01E05.mkv", 5, None),
        ] {
            let e = parse_episode(path).unwrap_or_else(|| panic!("{path}"));
            assert_eq!((e.episode, e.episode_end), (Some(first), last), "{path}");
        }
        let e = parse_episode("Harbour Lights/Harbour Lights - 1x05-06 - Low Tide.mkv").unwrap();
        assert_eq!(e.title.as_deref(), Some("Low Tide"));
        let e = parse_episode("Harbour Lights/Harbour Lights S01E02v2.mkv").unwrap();
        assert_eq!(
            e.episode,
            Some(2),
            "a version mark isn't part of the number"
        );
    }

    #[test]
    fn daily_shows_are_placed_by_their_date_not_by_made_up_numbers() {
        for path in [
            "Evening Ledger/Evening.Ledger.2024.03.15.Mara.Voss.720p.mkv",
            "Evening Ledger/Evening Ledger - 2024-03-15 - Mara Voss.mkv",
            "Evening.Ledger.2024_03_15.mkv",
            "Evening Ledger/Season 2024/Evening Ledger 2024-03-15.mkv",
            "Evening Ledger/Evening Ledger 15.03.2024.mkv",
            "Evening.Ledger.15-03-2024.Mara.Voss.mkv",
            "Evening Ledger/Evening Ledger 03.15.2024.mkv",
        ] {
            let e = parse_episode(path).unwrap_or_else(|| panic!("{path}"));
            assert_eq!(
                (e.show.title.as_str(), e.season, e.episode, e.date),
                (
                    "Evening Ledger",
                    None,
                    None,
                    Some(NameDate::Known("2024-03-15".into()))
                ),
                "{path}"
            );
            assert!(!e.season_guessed, "{path}");
            assert!(
                looks_like_episode(path),
                "a date is enough, even in a mixed library"
            );
        }
        let e = parse_episode("Evening Ledger/Evening Ledger 2024-03-15.mkv").unwrap();
        assert_eq!(e.title.as_deref(), Some("2024-03-15"), "the date names it");
        let e =
            parse_episode("Evening Ledger/Evening Ledger - 2024-03-15 - Mara Voss.mkv").unwrap();
        assert_eq!(e.title.as_deref(), Some("Mara Voss"));
        for impossible in [
            "Evening Ledger/Evening Ledger 2024-13-15.mkv",
            "Evening Ledger/Evening Ledger 2023-02-29.mkv",
            "Evening Ledger/Evening Ledger 31.04.2024.mkv",
            "Evening Ledger/Evening Ledger 13.13.2024.mkv",
        ] {
            assert_eq!(
                parse_episode(impossible).and_then(|e| e.date),
                None,
                "{impossible}: no such day"
            );
        }
        assert_eq!(
            parse_episode("Evening Ledger/Evening Ledger 2024-02-29.mkv").and_then(|e| e.date),
            Some(NameDate::Known("2024-02-29".into())),
            "a leap day"
        );
        // Day and month both 12 or under: it could be either, so it isn't guessed.
        let e = parse_episode("Evening Ledger/Evening Ledger 03.04.2024.mkv").unwrap();
        assert_eq!(
            e.date,
            Some(NameDate::Unclear {
                year: 2024,
                written: "03.04.2024".into()
            })
        );
        assert_eq!(e.title.as_deref(), Some("03.04.2024"));
        // Two digits each, so sound channels before a year aren't a date.
        assert!(!looks_like_episode("Quiet Hill DTS 5.1 2019.mkv"));
    }

    #[test]
    fn a_number_alone_is_an_episode_only_in_a_show_library() {
        for (path, show, season, episode, guessed) in [
            (
                "Harbour Lights/Season 2/03 - Low Tide.mkv",
                "Harbour Lights",
                2,
                3,
                false,
            ),
            (
                "Harbour Lights/Season 2/Episode 3.mkv",
                "Harbour Lights",
                2,
                3,
                false,
            ),
            ("Harbour Lights/S02/E03.mkv", "Harbour Lights", 2, 3, false),
            (
                "Harbour Lights/Specials/Harbour Lights - Special 4.mkv",
                "Harbour Lights",
                0,
                4,
                false,
            ),
            (
                "Iron Petal/[Kumo] Iron Petal - 012 [1080p].mkv",
                "Iron Petal",
                1,
                12,
                true,
            ),
            (
                "[Kumo] Iron Petal - 07v2 [720p].mkv",
                "Iron Petal",
                1,
                7,
                true,
            ),
            (
                "Iron Petal/Season 2/[Kumo] Iron Petal - 05 [1080p].mkv",
                "Iron Petal",
                2,
                5,
                false,
            ),
            ("Iron Petal/Iron Petal Ep08.mkv", "Iron Petal", 1, 8, true),
            ("Kiln House/Kiln.House.Part.3.mkv", "Kiln House", 1, 3, true),
        ] {
            let e = parse_episode(path).unwrap_or_else(|| panic!("{path}"));
            assert_eq!(
                (e.show.title.as_str(), e.season, e.episode, e.season_guessed),
                (show, Some(season), Some(episode), guessed),
                "{path}"
            );
        }
        assert!(!looks_like_episode(
            "Iron Petal/[Kumo] Iron Petal - 012 [1080p].mkv"
        ));
        assert!(
            !looks_like_episode("Station 12 - 2.mkv"),
            "a sequel's number"
        );
        assert!(
            looks_like_episode("Kiln House/Season 1/02 - Second Shift.mkv"),
            "a season folder says so"
        );
        assert_eq!(
            parse_episode("Iron Petal/Iron Petal - 2019.mkv"),
            None,
            "a year after a dash is a year"
        );
    }

    #[test]
    fn season_folders_come_in_many_spellings() {
        for (path, show, season) in [
            (
                "Harbour Lights/S02/Harbour Lights S02E01.mkv",
                "Harbour Lights",
                2,
            ),
            ("Harbour Lights/Season.02/x.S02E01.mkv", "Harbour Lights", 2),
            (
                "Harbour Lights/Harbour Lights Season 2/S02E01.mkv",
                "Harbour Lights",
                2,
            ),
            (
                "Harbour Lights - Season 2/Harbour Lights S02E01.mkv",
                "Harbour Lights",
                2,
            ),
            ("Harbour Lights/Series 2/S02E01.mkv", "Harbour Lights", 2),
            (
                "TV/Harbour Lights/Season_2/Harbour_Lights_S02E01.mkv",
                "Harbour Lights",
                2,
            ),
        ] {
            let e = parse_episode(path).unwrap_or_else(|| panic!("{path}"));
            assert_eq!(
                (e.show.title.as_str(), e.season),
                (show, Some(season)),
                "{path}"
            );
        }
        assert!(is_season_folder("S01"));
        assert!(!is_season_folder("Harbour Lights"));
        assert!(!is_season_folder("Lumen 7"));
    }

    #[test]
    fn more_extras_are_spotted() {
        for path in [
            "sample-quiet.hill.1998.mkv",
            "Quiet Hill (1998)/Quiet Hill (1998) - Trailer.mp4",
            "Quiet Hill (1998)/Quiet.Hill.1998.SAMPLE.mkv",
            "Quiet Hill (1998)/Quiet Hill (1998)-other.mkv",
            "Quiet Hill (1998)/Quiet Hill (1998)-teaser.mkv",
            "Quiet Hill (1998)/featurette.mkv",
            "Harbour Lights/Season 1/Harbour Lights S01E01 - Sample.mkv",
            "Quiet Hill (1998)/Clips/Opening.mkv",
            "Quiet Hill (1998)/Backdrops/Loop.mp4",
        ] {
            assert!(is_extra(path), "{path}");
        }
        for path in ["Sample People (2004).mkv", "Park Trailer (2010).mkv"] {
            assert!(!is_extra(path), "{path}");
        }
    }
}
