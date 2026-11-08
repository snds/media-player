//! Content ratings, read as the youngest age they allow (for SRV-291).
//!
//! A profile's `rating_ceiling_age` is an age from 0 to 21, and it may see an item whose
//! minimum age is at or below it. This module turns ratings as they appear in NFO files and tags,
//! such as `Rated PG-13`, `gb:15`, `FSK 12` or `TV-MA`, into that age.
//!
//! The ages are this project's own reading of each system's published meaning, written for this
//! table. Where a system only advises, such as US `PG`, the age is a cautious one. A label with no
//! country is read as every system that uses it, and the oldest age wins, so `M` is 16 whether it
//! meant Australia (15) or New Zealand (16). Anything the table doesn't know, or "not rated",
//! gives no age at all, which is not the same as "suitable for everyone".

use mp_db::ContentRating;

/// The longest rating text kept. Real ones are a few characters.
const MAX_RATING_CHARS: usize = 40;

/// One rating system's labels and the youngest age each allows.
struct System {
    /// Country codes and names that pick this system, in lower case.
    countries: &'static [&'static str],
    labels: &'static [(&'static str, i64)],
}

/// Labels are compared upper case, with spaces and dashes taken out, so `PG-13`, `pg 13` and
/// `PG13` are one label.
const SYSTEMS: &[System] = &[
    // United States: film (MPA) and television (TV Parental Guidelines).
    System {
        countries: &["us", "usa", "united states"],
        labels: &[
            ("G", 0),
            ("PG", 10),
            ("PG13", 13),
            ("R", 17),
            ("NC17", 18),
            ("X", 18),
            ("TVY", 0),
            ("TVY7", 7),
            ("TVY7FV", 7),
            ("TVG", 0),
            ("TVPG", 10),
            ("TV14", 14),
            ("TVMA", 17),
        ],
    },
    // United Kingdom (BBFC).
    System {
        countries: &["gb", "uk", "united kingdom", "great britain"],
        labels: &[
            ("U", 0),
            ("UC", 0),
            ("PG", 8),
            ("12", 12),
            ("12A", 12),
            ("15", 15),
            ("18", 18),
            ("R18", 18),
        ],
    },
    // Germany (FSK).
    System {
        countries: &["de", "germany", "deutschland"],
        labels: &[
            ("FSK0", 0),
            ("FSK6", 6),
            ("FSK12", 12),
            ("FSK16", 16),
            ("FSK18", 18),
            ("0", 0),
            ("6", 6),
            ("12", 12),
            ("16", 16),
            ("18", 18),
        ],
    },
    // Australia.
    System {
        countries: &["au", "australia"],
        labels: &[
            ("G", 0),
            ("PG", 8),
            ("M", 15),
            ("MA15+", 15),
            ("MA15", 15),
            ("R18+", 18),
            ("R18", 18),
            ("X18+", 18),
            ("X18", 18),
        ],
    },
    // New Zealand.
    System {
        countries: &["nz", "new zealand"],
        labels: &[
            ("G", 0),
            ("PG", 8),
            ("M", 16),
            ("R13", 13),
            ("R15", 15),
            ("R16", 16),
            ("R18", 18),
            ("R", 18),
        ],
    },
    // Ireland.
    System {
        countries: &["ie", "ireland"],
        labels: &[
            ("G", 0),
            ("PG", 8),
            ("12A", 12),
            ("15A", 15),
            ("16", 16),
            ("18", 18),
        ],
    },
    // Netherlands (Kijkwijzer) and France (CNC) use plain ages, read below.
];

/// Words that mean there is no rating.
const UNRATED: &[&str] = &[
    "NR", "NOTRATED", "UNRATED", "UNR", "NONE", "UNKNOWN", "N/A", "NA",
];

/// Tidies a rating as found and reads its age. `None` when the text is empty or too long to be
/// a rating.
pub fn parse(raw: &str) -> Option<ContentRating> {
    let text: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() || text.chars().count() > MAX_RATING_CHARS {
        return None;
    }
    let min_age = min_age(&text);
    Some(ContentRating { text, min_age })
}

/// The youngest age a rating allows, if the table knows it.
pub fn min_age(text: &str) -> Option<i64> {
    let mut rest = text.trim();
    // iTunes keeps ratings as `mpaa|PG-13|300|`: the system, then the label.
    let mut country: Option<String> = None;
    if rest.contains('|') {
        let mut parts = rest.split('|');
        let system = parts.next().unwrap_or("").trim().to_ascii_lowercase();
        rest = parts.next().unwrap_or("").trim();
        country = Some(match system.as_str() {
            "mpaa" | "us-tv" => "us".to_string(),
            "uk-movie" | "uk-tv" => "gb".to_string(),
            "de-movie" | "de-tv" => "de".to_string(),
            "au-movie" | "au-tv" => "au".to_string(),
            other => other.to_string(),
        });
    } else if let Some((before, after)) = rest.split_once(':') {
        // Kodi writes `UK:15` or `gb:15`, or `Rated PG-13` with no country.
        country = Some(before.trim().to_ascii_lowercase());
        rest = after.trim();
    }
    let lowered = rest.to_ascii_lowercase();
    for word in ["rated ", "rating ", "certificate "] {
        if lowered.starts_with(word) {
            rest = rest[word.len()..].trim();
            break;
        }
    }
    // `PG-13 for some violence` keeps its first word, and `FSK 12` its two.
    let label = label_of(rest);
    if label.is_empty() || UNRATED.contains(&label.as_str()) {
        return None;
    }
    let systems: Vec<&System> = match country.as_deref() {
        Some(c) if !c.is_empty() => {
            let chosen: Vec<&System> = SYSTEMS
                .iter()
                .filter(|s| s.countries.contains(&c))
                .collect();
            if chosen.is_empty() {
                SYSTEMS.iter().collect()
            } else {
                chosen
            }
        }
        _ => SYSTEMS.iter().collect(),
    };
    let from_table = systems
        .iter()
        .flat_map(|s| s.labels.iter())
        .filter(|(l, _)| *l == label)
        .map(|(_, age)| *age)
        .max();
    from_table.or_else(|| plain_age(&label))
}

/// The label, upper case, without spaces or dashes. Only the first word counts, unless the first
/// word is a system name such as `FSK`, which takes the number after it.
fn label_of(text: &str) -> String {
    let mut words = text.split_whitespace();
    let first = words.next().unwrap_or("");
    let mut label = first.to_string();
    if matches!(
        first.to_ascii_uppercase().as_str(),
        "FSK" | "TV" | "NC" | "PG"
    ) && let Some(next) = words.next()
        && next
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
    {
        label.push_str(next);
    }
    label
        .chars()
        .filter(|c| !matches!(c, '-' | '_' | ' ' | '.'))
        .collect::<String>()
        .to_ascii_uppercase()
}

/// A plain age such as `12`, `16+` or `-12`, the way the Netherlands, France and others write
/// them. Only ages 0 to 21 count.
fn plain_age(label: &str) -> Option<i64> {
    let digits = label.trim_end_matches('+');
    if digits.is_empty() || digits.len() > 2 || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    digits
        .parse::<i64>()
        .ok()
        .filter(|age| (0..=21).contains(age))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_forms_read_as_ages() {
        for (text, age) in [
            ("PG-13", Some(13)),
            ("Rated PG-13", Some(13)),
            // No country: US R is 17, New Zealand R is 18, and the older wins.
            ("rated r", Some(18)),
            ("US:R", Some(17)),
            ("us:PG", Some(10)),
            ("NC-17", Some(18)),
            ("G", Some(0)),
            ("UK:15", Some(15)),
            ("gb:12A", Some(12)),
            ("GB:U", Some(0)),
            ("de:FSK 16", Some(16)),
            ("FSK 12", Some(12)),
            ("FSK12", Some(12)),
            ("Germany:6", Some(6)),
            ("TV-MA", Some(17)),
            ("TV-Y7", Some(7)),
            ("tv-14", Some(14)),
            ("TV-PG", Some(10)),
            ("mpaa|PG-13|300|", Some(13)),
            ("uk-movie|15|350|", Some(15)),
            ("MA15+", Some(15)),
            ("au:M", Some(15)),
            ("12", Some(12)),
            ("16+", Some(16)),
            ("PG-13 for some violence", Some(13)),
        ] {
            assert_eq!(min_age(text), age, "{text}");
        }
    }

    #[test]
    fn a_label_with_no_country_takes_the_oldest_reading() {
        // US PG is 10, UK and Australian PG are 8.
        assert_eq!(min_age("PG"), Some(10));
        // Australian M is 15, New Zealand M is 16.
        assert_eq!(min_age("M"), Some(16));
        // A country the table doesn't know falls back to every system.
        assert_eq!(min_age("xx:R"), Some(18));
    }

    #[test]
    fn unrated_and_unknown_give_no_age() {
        for text in [
            "NR",
            "Not Rated",
            "Unrated",
            "",
            "   ",
            "Rated",
            "Suitable",
            "99",
            "123",
            "US:",
            "mpaa||",
        ] {
            assert_eq!(min_age(text), None, "{text:?}");
        }
    }

    #[test]
    fn parse_tidies_and_refuses_what_cant_be_a_rating() {
        let r = parse("  Rated   PG-13 ").unwrap();
        assert_eq!(r.text, "Rated PG-13");
        assert_eq!(r.min_age, Some(13));
        let unknown = parse("Not Rated").unwrap();
        assert_eq!(unknown.min_age, None, "kept as text, with no age");
        assert!(parse("").is_none());
        assert!(parse(&"x".repeat(41)).is_none());
    }

    #[test]
    fn every_age_in_the_table_is_one_a_ceiling_can_hold() {
        for system in SYSTEMS {
            for (_, age) in system.labels {
                assert!((0..=21).contains(age));
            }
        }
    }
}
