//! SRV-050 acceptance, local half: the share of files in the QA fixture set that match correctly
//! from their names alone, with no NFO, no tags and no network.
//!
//! The target is 97% overall. The floors below sit just under what the rules reach now (544 of
//! 547 rows on 2026-11-08, match version `m3`), so the test fails if a change makes matching
//! worse. Run with `--nocapture` to see the rate per category and every miss.
//!
//! Since `m3`, daily shows are checked by air date with no season or episode number, a file
//! holding several episodes by the last episode item it gives, and the `tv-date-dayfirst` rows
//! (10, written for `m3`) check that a day-first date reads only when the day is over 12, and
//! that one reading two ways comes out unsure, for review.
//!
//! The rows and the rules have the same author, so a high score here is a regression floor, not
//! independent proof. The `hard` rows were written before the rules were run against them, and
//! scored 22 of 33 the first time. Before this file's rules (match version `m1`), the whole set
//! scored 396 of 537 (73.7%).

use std::collections::BTreeMap;

use mp_db::{ItemFacts, MatchTarget};
use mp_library::ContentType;
use mp_metadata::filename::{parse_episode, parse_movie, title_key};
use mp_metadata::{EmbeddedTags, LocalInput, layout_for, match_local};

/// The lowest overall rate, in tenths of a percent, the fixture set may reach.
const FLOOR_PERMILLE: usize = 990;
/// The lowest rate for any one category, in tenths of a percent.
const CATEGORY_FLOOR_PERMILLE: usize = 900;
/// The lowest rate for the `hard` rows, which hold layouts not handled yet.
const HARD_FLOOR_PERMILLE: usize = 850;

fn text<'a>(row: &'a toml::Value, key: &str) -> Option<&'a str> {
    row.get(key).and_then(toml::Value::as_str)
}

fn int(row: &toml::Value, key: &str) -> Option<i64> {
    row.get(key).and_then(toml::Value::as_integer)
}

fn library(name: &str) -> ContentType {
    match name {
        "movies" => ContentType::Movies,
        "shows" => ContentType::Shows,
        "unknown" => ContentType::Unknown,
        other => panic!("unknown library type {other}"),
    }
}

/// What went wrong with one row, or `None` when it matched as expected.
fn check(row: &toml::Value) -> Option<String> {
    let path = text(row, "path").unwrap();
    let lib = library(text(row, "lib").unwrap());
    let expect = text(row, "expect").unwrap();
    let tags = EmbeddedTags::default();
    let found = layout_for(lib, path).and_then(|layout| {
        match_local(&LocalInput {
            layout,
            relative_path: path,
            own_nfo: None,
            show_nfo: None,
            tags: &tags,
        })
    });
    let same_title =
        |facts: &ItemFacts| title_key(&facts.title.value) == title_key(text(row, "title").unwrap());
    let year = |facts: &ItemFacts| facts.year.as_ref().map(|y| y.value);
    match (expect, found.as_ref().map(|f| (&f.target, &f.edition))) {
        ("none", None) => None,
        ("none", Some(_)) => Some("became an item".into()),
        (_, None) => Some("no item".into()),
        ("movie", Some((MatchTarget::Movie(facts), edition))) => {
            let mut wrong = Vec::new();
            if !same_title(facts) {
                wrong.push(format!("title {:?}", facts.title.value));
            }
            if year(facts) != int(row, "year") {
                wrong.push(format!("year {:?}", year(facts)));
            }
            if edition.as_deref() != text(row, "edition") {
                wrong.push(format!("edition {edition:?}"));
            }
            let part = parse_movie(path).part;
            if part != int(row, "part") {
                wrong.push(format!("part {part:?}"));
            }
            (!wrong.is_empty()).then(|| wrong.join(", "))
        }
        (
            "episode",
            Some((
                MatchTarget::Episode {
                    show,
                    season,
                    episode,
                    also,
                },
                _,
            )),
        ) => {
            let mut wrong = Vec::new();
            if !same_title(show) {
                wrong.push(format!("show {:?}", show.title.value));
            }
            if year(show) != int(row, "year") {
                wrong.push(format!("show year {:?}", year(show)));
            }
            if season.season_number != int(row, "season") {
                wrong.push(format!("season {:?}", season.season_number));
            }
            if episode.episode_number != int(row, "episode") {
                wrong.push(format!("episode {:?}", episode.episode_number));
            }
            // A file holding several episodes gives one item per episode.
            let end = also.last().and_then(|e| e.episode_number);
            if end != int(row, "episode_end") {
                wrong.push(format!("last episode {end:?}"));
            }
            let parsed_end = parse_episode(path).and_then(|e| e.episode_end);
            if parsed_end != int(row, "episode_end") {
                wrong.push(format!("range read as ending at {parsed_end:?}"));
            }
            if episode.air_date.as_deref() != text(row, "air_date") {
                wrong.push(format!("air date {:?}", episode.air_date));
            }
            if let Some(want) = int(row, "confidence_under")
                && episode.confidence_pct >= want
            {
                wrong.push(format!("confidence {}", episode.confidence_pct));
            }
            if let Some(want) = text(row, "episode_title")
                && title_key(&episode.title.value) != title_key(want)
            {
                wrong.push(format!("episode title {:?}", episode.title.value));
            }
            (!wrong.is_empty()).then(|| wrong.join(", "))
        }
        (_, Some((target, _))) => Some(format!("wrong kind: {target:?}")),
    }
}

#[test]
fn the_fixture_set_matches_at_or_above_the_floor_overall_and_per_category() {
    let table: toml::Table = toml::from_str(include_str!("fixtures/matching.toml")).unwrap();
    let rows = table["rows"].as_array().unwrap();
    assert!(
        rows.len() >= 300,
        "the fixture set shrank to {}",
        rows.len()
    );

    let mut per_category: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    let mut misses = Vec::new();
    for row in rows {
        let category = text(row, "cat").unwrap();
        let tally = per_category.entry(category).or_default();
        tally.1 += 1;
        match check(row) {
            None => tally.0 += 1,
            Some(why) => misses.push(format!(
                "[{category}] {}: {why}",
                text(row, "path").unwrap()
            )),
        }
    }
    let (right, total) = per_category
        .values()
        .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    println!(
        "overall {right}/{total} = {:.1}%",
        right as f64 * 100.0 / total as f64
    );
    for (category, (r, t)) in &per_category {
        println!(
            "  {category:<18} {r:>3}/{t:<3} {:.1}%",
            *r as f64 * 100.0 / *t as f64
        );
    }
    println!("misses:\n  {}", misses.join("\n  "));

    assert!(
        right * 1000 >= total * FLOOR_PERMILLE,
        "overall {right}/{total} is under the floor; misses: {misses:#?}"
    );
    for (category, (r, t)) in &per_category {
        let floor = if *category == "hard" {
            HARD_FLOOR_PERMILLE
        } else {
            CATEGORY_FLOOR_PERMILLE
        };
        assert!(
            r * 1000 >= t * floor,
            "{category}: {r}/{t} is under the floor; misses: {misses:#?}"
        );
    }
}
