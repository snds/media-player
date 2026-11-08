//! Titles, years, episode numbers and IDs read from file and folder names (SRV-050).
//!
//! This is the last local source, after NFO files and tags. It understands the common layouts:
//! `Title (2001)/Title (2001).mkv`, `Title.2001.1080p.BluRay.mkv`, `Show/Season 1/Show - S01E02 -
//! Name.mkv` and `Show.1x02.mkv`. IDs in braces or brackets, such as `{tmdb-123}` or
//! `[imdbid-tt0000001]`, and an edition such as `{edition-Director's Cut}`, are read and taken out
//! of the title.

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
    pub season: i64,
    pub episode: i64,
    /// The words after the episode number, if any.
    pub title: Option<String>,
    pub ids: Vec<(String, String)>,
}

static ID_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)[\[{]\s*(imdb|tmdb|tvdb)(?:id)?\s*[-=]\s*(tt\d+|\d+)\s*[\]}]").unwrap()
});
static EDITION_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\{\s*edition\s*-\s*([^}]{1,100})\}").unwrap());
static BRACKETS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[[^\]]*\]|\{[^}]*\}").unwrap());
/// A year standing on its own, in brackets or between separators.
static YEAR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|[\s(\[])((?:18|19|20)\d{2})(?:[\s)\]]|$)").unwrap());
/// Where release details start. Everything from here on isn't the title.
static RELEASE_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)\b(
            2160p|1080p|1080i|720p|576p|480p|4k|uhd|hdr10|hdr|dovi|
            blu[\s-]?ray|bdrip|brrip|bdremux|remux|web[\s-]?dl|webrip|hdtv|dvdrip|hdrip|
            x264|x265|h264|h265|hevc|xvid|divx|
            ac3|eac3|truehd|
            proper|repack
        )\b",
    )
    .unwrap()
});
static SXXEYY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|[^a-z0-9])s(\d{1,3})[\s._-]*e(\d{1,4})(?:[\s._-]*e\d{1,4})*").unwrap()
});
static NXNN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:^|[^a-z0-9])(\d{1,2})x(\d{2,3})(?:[^a-z0-9]|$)").unwrap());
static SEASON_FOLDER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:(?:season|series|staffel|saison)[\s._-]*\d{1,3}|specials?)$").unwrap()
});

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
    ".sample",
];

/// The parts of a relative path, whichever separator it uses.
pub(crate) fn components(relative: &str) -> Vec<&str> {
    relative
        .split(['/', '\\'])
        .filter(|c| !c.is_empty())
        .collect()
}

/// True for `Season 1`, `Series 02`, `Specials` and the like.
pub(crate) fn is_season_folder(name: &str) -> bool {
    SEASON_FOLDER.is_match(name)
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
        || lower == "sample"
        || lower == "trailer"
}

/// Turns dots and underscores into spaces when the name uses them instead of spaces.
fn spaced(text: &str) -> String {
    if text.contains(' ') {
        text.replace('_', " ")
    } else {
        text.replace(['.', '_'], " ")
    }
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

/// A title and year from one name, such as `Title (2001) [tmdbid-1]` or `Title.2001.1080p`.
fn title_and_year(name: &str) -> (String, Option<i64>) {
    let cleaned = BRACKETS.replace_all(name, " ");
    let text = spaced(&cleaned);
    // The last year that isn't the whole title, so `1917 (2019)` is 1917 from 2019.
    let year = YEAR
        .captures_iter(&text)
        .filter_map(|c| c.get(1))
        .filter(|m| !text[..m.start()].trim().is_empty())
        .last();
    // With a year, the title is what comes before it. Without one, it ends where release
    // details such as `1080p` start.
    let (before, year) = match year {
        Some(m) => (&text[..m.start()], m.as_str().parse().ok()),
        None => match RELEASE_WORDS.find(&text) {
            Some(m) if !text[..m.start()].trim().is_empty() => (&text[..m.start()], None),
            _ => (text.as_str(), None),
        },
    };
    let title = trim_title(before);
    if title.is_empty() {
        (trim_title(&text), year)
    } else {
        (title, year)
    }
}

/// Reads a film from its path. Uses the folder when the file name has no year and the folder
/// does, as in `Title (2001)/movie.mkv`.
pub fn parse_movie(relative: &str) -> MovieName {
    let parts = components(relative);
    let file = parts.last().copied().unwrap_or(relative);
    let file_stem = stem(file);
    let mut ids = ids_of(file_stem);
    let edition = EDITION_TAG
        .captures(file_stem)
        .map(|c| collapse(&c[1]))
        .filter(|e| !e.is_empty());
    let (mut title, mut year) = title_and_year(file_stem);
    if let Some(folder) = parts.len().checked_sub(2).map(|i| parts[i]) {
        for id in ids_of(folder) {
            if !ids.iter().any(|(p, _)| *p == id.0) {
                ids.push(id);
            }
        }
        let (folder_title, folder_year) = title_and_year(folder);
        if year.is_none() && folder_year.is_some() {
            title = folder_title;
            year = folder_year;
        }
    }
    MovieName {
        title,
        year,
        ids,
        edition,
    }
}

/// Reads a show from its folder's name, such as `Show (2011) [tvdbid-1]`.
fn parse_show(name: &str) -> ShowName {
    let (title, year) = title_and_year(name);
    ShowName {
        title,
        year,
        ids: ids_of(name),
    }
}

/// Reads an episode from its path, or `None` when no season and episode can be found.
pub fn parse_episode(relative: &str) -> Option<EpisodeName> {
    let parts = components(relative);
    let (file, folders) = parts.split_last()?;
    let file_stem = stem(file);
    let found = SXXEYY
        .captures(file_stem)
        .or_else(|| NXNN.captures(file_stem))?;
    let whole = found.get(0)?;
    let season: i64 = found[1].parse().ok()?;
    let episode: i64 = found[2].parse().ok()?;

    // The show is the folder above `Season 1`, or else the folder the file is in, or else the
    // words before the episode number.
    let season_folder = folders.last().filter(|f| is_season_folder(f));
    let show_folder = match (season_folder, folders.len()) {
        (Some(_), n) if n >= 2 => Some(folders[n - 2]),
        (Some(_), _) => None,
        (None, n) if n >= 1 => Some(folders[n - 1]),
        _ => None,
    };
    let show = match show_folder {
        Some(folder) => parse_show(folder),
        None => parse_show(&file_stem[..whole.start()]),
    };
    if show.title.is_empty() {
        return None;
    }

    let after = spaced(&BRACKETS.replace_all(&file_stem[whole.end()..], " "));
    let after = match RELEASE_WORDS.find(&after) {
        Some(m) => &after[..m.start()],
        None => after.as_str(),
    };
    let title = Some(trim_title(after)).filter(|t| !t.is_empty());
    Some(EpisodeName {
        show,
        season,
        episode,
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
                (show, season, episode, title),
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
}
