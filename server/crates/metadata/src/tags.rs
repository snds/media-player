//! The few tags inside a media file that matching reads (SRV-050).
//!
//! The probe hands over the container's tags as name and value pairs. Names differ by container
//! and by the program that wrote them, so they are compared without case, and a few spellings are
//! accepted for each field. The result is stored with the file as JSON, so a rescan can match
//! again without probing.

use serde::{Deserialize, Serialize};

/// Longer tag values are refused. Real titles are far shorter.
const MAX_TAG_CHARS: usize = 500;

/// What matching reads from a file's own tags.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[allow(missing_docs)]
pub struct EmbeddedTags {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<i64>,
    /// A series name, from a TV file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub season: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episode: Option<i64>,
    /// The day it aired, as `YYYY-MM-DD`, from a full date in the same tags as `year`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub air_date: Option<String>,
    /// A content rating as written, such as `PG-13` or `mpaa|PG-13|300|`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<String>,
}

impl EmbeddedTags {
    /// Picks the fields out of a container's tags. Unknown names are ignored. The first
    /// spelling found for a field wins.
    pub fn from_pairs<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let mut tags = EmbeddedTags::default();
        for (name, value) in pairs {
            let value = value.trim();
            if value.is_empty() || value.chars().count() > MAX_TAG_CHARS {
                continue;
            }
            let text = || Some(value.to_string());
            match name.trim().to_ascii_lowercase().as_str() {
                "title" => tags.title = tags.title.take().or_else(text),
                // Matroska's DATE_RELEASED, MP4's date, and the odd plain year.
                "date_released" | "date" | "year" => {
                    tags.year = tags.year.or_else(|| crate::nfo::year_of(value));
                    tags.air_date = tags.air_date.take().or_else(|| crate::nfo::date_of(value));
                }
                "show" | "tvshow" => tags.show = tags.show.take().or_else(text),
                "season_number" | "season" => {
                    tags.season = tags.season.or_else(|| small_number(value));
                }
                "episode_sort" | "episode_number" | "part_number" => {
                    tags.episode = tags.episode.or_else(|| small_number(value));
                }
                // MP4's `rating` is a yes-or-no explicit flag, not an age, so it isn't read.
                "law_rating" | "content_rating" | "itunextc" | "certification" | "mpaa" => {
                    tags.rating = tags.rating.take().or_else(text);
                }
                _ => {}
            }
        }
        tags
    }

    /// True when the file gave nothing matching uses.
    pub fn is_empty(&self) -> bool {
        *self == EmbeddedTags::default()
    }
}

fn small_number(text: &str) -> Option<i64> {
    text.parse::<i64>()
        .ok()
        .filter(|n| (0..=100_000).contains(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_fields_whatever_the_case_or_container() {
        let tags = EmbeddedTags::from_pairs([
            ("TITLE", "Low Tide"),
            ("DATE_RELEASED", "2012-01-01"),
            ("show", "Harbour Lights"),
            ("season_number", "2"),
            ("episode_sort", "5"),
            ("LAW_RATING", "TV-14"),
            ("encoder", "something"),
        ]);
        assert_eq!(tags.title.as_deref(), Some("Low Tide"));
        assert_eq!(tags.year, Some(2012));
        assert_eq!(tags.air_date.as_deref(), Some("2012-01-01"));
        assert_eq!(
            EmbeddedTags::from_pairs([("date", "2012")]).air_date,
            None,
            "a year alone is no day"
        );
        assert_eq!(tags.show.as_deref(), Some("Harbour Lights"));
        assert_eq!((tags.season, tags.episode), (Some(2), Some(5)));
        assert_eq!(tags.rating.as_deref(), Some("TV-14"));
    }

    #[test]
    fn junk_is_left_out() {
        let tags = EmbeddedTags::from_pairs([
            ("title", "  "),
            ("date", "soon"),
            ("rating", "1"),
            ("season_number", "-3"),
            ("title", &"x".repeat(501)),
        ]);
        assert!(tags.is_empty(), "{tags:?}");
    }
}
