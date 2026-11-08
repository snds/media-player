//! Matching files to items from local sources only (SRV-050).
//!
//! The order is plan 01 section 5.4's, without the online step: locked fields, then NFO files,
//! then tags inside the file, then IDs written in names, then the file and folder names. Each
//! field takes the first source that has it. Locks are kept by the database, which never lets a
//! scan change a locked field (SRV-054), so this crate doesn't need to know about them.
//!
//! Nothing here uses the network. Online providers (SRV-051 on) come later and add a step after
//! these.
//!
//! - [`nfo`] reads NFO files defensively.
//! - [`tags`] picks fields out of a file's own tags.
//! - [`filename`] reads titles, years, episode numbers and IDs from names.
//! - [`rating`] turns content ratings into the youngest age they allow.
//! - [`sidecar`] finds and reads NFO files on disk.

use filename::NameDate;
use mp_db::{ContentRating, FieldSource, ItemFacts, MatchTarget, Sourced};
use mp_library::{ContentType, FileKind, file_kind};

pub mod filename;
pub mod nfo;
pub mod rating;
pub mod sidecar;
pub mod tags;

pub use nfo::{Nfo, NfoKind};
pub use tags::EmbeddedTags;

/// Goes into every match signature. Changing how matching works means changing this, so the next
/// scan matches every file again.
pub const MATCH_VERSION: &str = "m3";

/// How a file is matched: as a film, or as an episode of a show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// A film.
    Movie,
    /// An episode.
    Episode,
}

/// How to match a file in a library of this type, or `None` when it isn't matched to an item:
/// anything that isn't video, extras such as trailers, and music and photo libraries, which come
/// with later tickets.
pub fn layout_for(library_type: ContentType, relative: &str) -> Option<Layout> {
    if file_kind(std::path::Path::new(relative)) != Some(FileKind::Video)
        || filename::is_extra(relative)
    {
        return None;
    }
    match library_type {
        ContentType::Movies => Some(Layout::Movie),
        ContentType::Shows => Some(Layout::Episode),
        ContentType::Unknown => Some(if filename::looks_like_episode(relative) {
            Layout::Episode
        } else {
            Layout::Movie
        }),
        ContentType::Music | ContentType::Photos => None,
    }
}

/// Everything matching reads for one file.
#[derive(Debug, Clone, Copy)]
pub struct LocalInput<'a> {
    /// From [`layout_for`].
    pub layout: Layout,
    /// The file's path inside its library folder.
    pub relative_path: &'a str,
    /// The file's own NFO.
    pub own_nfo: Option<&'a Nfo>,
    /// An episode's `tvshow.nfo`.
    pub show_nfo: Option<&'a Nfo>,
    /// The file's own tags.
    pub tags: &'a EmbeddedTags,
}

/// What matching found for one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalMatch {
    /// The items it belongs to.
    pub target: MatchTarget,
    /// Such as `Director's Cut`.
    pub edition: Option<String>,
}

/// Matches one file. `None` when an episode's season, episode number or show can't be found.
pub fn match_local(input: &LocalInput<'_>) -> Option<LocalMatch> {
    match input.layout {
        Layout::Movie => Some(match_movie(input)),
        Layout::Episode => match_episode(input),
    }
}

/// The first value found, in source order.
fn first<T>(options: impl IntoIterator<Item = Option<Sourced<T>>>) -> Option<Sourced<T>> {
    options.into_iter().flatten().next()
}

fn from<T>(value: Option<T>, source: FieldSource) -> Option<Sourced<T>> {
    value.map(|v| Sourced::new(v, source))
}

/// An NFO only counts for the kind of thing it describes, or for its IDs when it describes
/// nothing in particular.
fn nfo_of(nfo: Option<&Nfo>, kind: NfoKind) -> Option<&Nfo> {
    nfo.filter(|n| n.kind == kind || n.kind == NfoKind::Other)
}

fn rating_from(nfo: Option<&Nfo>, tags: &EmbeddedTags) -> Option<Sourced<ContentRating>> {
    let from_nfo = nfo.and_then(|n| n.ratings.iter().find_map(|r| rating::parse(r)));
    first([
        from(from_nfo, FieldSource::Nfo),
        from(
            tags.rating.as_deref().and_then(rating::parse),
            FieldSource::Tags,
        ),
    ])
}

/// IDs from every source, the first of each provider winning, as keys and as stored IDs.
fn merge_ids(lists: &[&[(String, String)]]) -> Vec<(String, String)> {
    let mut ids: Vec<(String, String)> = Vec::new();
    for list in lists {
        for (provider, value) in *list {
            if !ids.iter().any(|(p, _)| p == provider) {
                ids.push((provider.clone(), value.clone()));
            }
        }
    }
    ids
}

fn title_key(title: &str, year: Option<i64>) -> String {
    format!(
        "t:{}:{}",
        filename::title_key(title),
        year.map(|y| y.to_string()).unwrap_or_default()
    )
}

/// Keys strongest first: every ID, then the title and year found, then the name's own title and
/// year, so a second version with only a name still finds an item an NFO renamed. The database
/// joins by that last key only an item that nothing stronger than a name has named, so two files
/// both called `clip.mkv`, whose NFO files name two films, stay two films.
fn keys_of(
    ids: &[(String, String)],
    title: &str,
    year: Option<i64>,
    name_title: &str,
    name_year: Option<i64>,
) -> Vec<String> {
    let mut keys: Vec<String> = ids.iter().map(|(p, v)| format!("id:{p}:{v}")).collect();
    for key in [title_key(title, year), title_key(name_title, name_year)] {
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

fn confidence(title_source: FieldSource, has_ids: bool, has_year: bool) -> i64 {
    match title_source {
        FieldSource::Manual | FieldSource::Nfo => 95,
        _ if has_ids => 90,
        FieldSource::Filename if has_year => 80,
        FieldSource::Tags => 70,
        FieldSource::Filename => 60,
    }
}

/// How sure matching is of a season, and its episodes, when season 1 was only assumed.
const GUESSED_SEASON_PCT: i64 = 50;

/// How sure matching is of an episode named by a date that reads two ways, such as `03.04.2024`.
/// Low, so the review queue (SRV-058) finds it.
const UNCLEAR_DATE_PCT: i64 = 30;

/// The most episodes one file is taken to hold. A longer range in a name, such as `E01-E99`, is
/// read as its first episode alone.
pub const MAX_EPISODES_IN_FILE: i64 = 20;

fn match_movie(input: &LocalInput<'_>) -> LocalMatch {
    let nfo = nfo_of(input.own_nfo, NfoKind::Movie);
    let tags = input.tags;
    let name = filename::parse_movie(input.relative_path);
    let title = first([
        from(nfo.and_then(|n| n.title.clone()), FieldSource::Nfo),
        from(tags.title.clone(), FieldSource::Tags),
    ])
    .unwrap_or_else(|| Sourced::new(name.title.clone(), FieldSource::Filename));
    let year = first([
        from(nfo.and_then(|n| n.year), FieldSource::Nfo),
        from(tags.year, FieldSource::Tags),
        from(name.year, FieldSource::Filename),
    ]);
    let nfo_ids = nfo.map(|n| n.ids.as_slice()).unwrap_or_default();
    let ids = merge_ids(&[nfo_ids, &name.ids]);
    let keys = keys_of(
        &ids,
        &title.value,
        year.as_ref().map(|y| y.value),
        &name.title,
        name.year,
    );
    let facts = ItemFacts {
        keys,
        confidence_pct: confidence(title.source, !ids.is_empty(), year.is_some()),
        match_source: title.source,
        external_ids: ids,
        sort_title: from(nfo.and_then(|n| n.sort_title.clone()), FieldSource::Nfo),
        original_title: from(nfo.and_then(|n| n.original_title.clone()), FieldSource::Nfo),
        overview: from(nfo.and_then(|n| n.plot.clone()), FieldSource::Nfo),
        content_rating: rating_from(nfo, tags),
        title,
        year,
        season_number: None,
        episode_number: None,
        air_date: None,
    };
    LocalMatch {
        target: MatchTarget::Movie(facts),
        edition: name.edition,
    }
}

fn match_episode(input: &LocalInput<'_>) -> Option<LocalMatch> {
    let own = nfo_of(input.own_nfo, NfoKind::Episode);
    let show_nfo = nfo_of(input.show_nfo, NfoKind::Show);
    let tags = input.tags;
    let name = filename::parse_episode(input.relative_path);
    let name_date = name.as_ref().and_then(|n| n.date.clone());

    let season_known = own.and_then(|n| n.season).or(tags.season);
    let number_known = own.and_then(|n| n.episode).or(tags.episode);
    let air_date = own
        .and_then(|n| n.aired.clone())
        .or_else(|| tags.air_date.clone())
        .or_else(|| match &name_date {
            Some(NameDate::Known(iso)) => Some(iso.clone()),
            _ => None,
        });
    // A daily show: a date, and no episode number from an NFO, tags or the name. Its date places
    // it, and its numbers stay empty unless an NFO or tags give them.
    let unclear = match (&air_date, &name_date) {
        (None, Some(NameDate::Unclear { year, written })) => Some((*year, written.clone())),
        _ => None,
    };
    let name_number = name.as_ref().and_then(|n| n.episode);
    let dated = number_known.is_none()
        && name_number.is_none()
        && (air_date.is_some() || unclear.is_some());
    // A number alone, as anime releases use, says nothing of the season, and season 1 is a
    // guess. The review queue (SRV-058) should see it.
    let season_guessed =
        !dated && season_known.is_none() && name.as_ref().is_some_and(|n| n.season_guessed);
    let (season, number) = if dated {
        (season_known, None)
    } else {
        (
            Some(season_known.or(name.as_ref().and_then(|n| n.season))?),
            Some(number_known.or(name.as_ref().and_then(|n| n.episode))?),
        )
    };

    // The show.
    let name_show = name.as_ref().map(|n| &n.show);
    let show_title = first([
        from(show_nfo.and_then(|n| n.title.clone()), FieldSource::Nfo),
        from(own.and_then(|n| n.show_title.clone()), FieldSource::Nfo),
        from(tags.show.clone(), FieldSource::Tags),
        from(name_show.map(|s| s.title.clone()), FieldSource::Filename),
    ])
    .filter(|t| !t.value.trim().is_empty())?;
    let show_year = first([
        from(show_nfo.and_then(|n| n.year), FieldSource::Nfo),
        from(name_show.and_then(|s| s.year), FieldSource::Filename),
    ]);
    let show_nfo_ids = show_nfo.map(|n| n.ids.as_slice()).unwrap_or_default();
    let name_show_ids = name_show.map(|s| s.ids.as_slice()).unwrap_or_default();
    let show_ids = merge_ids(&[show_nfo_ids, name_show_ids]);
    let (name_show_title, name_show_year) = name_show
        .map(|s| (s.title.as_str(), s.year))
        .unwrap_or((show_title.value.as_str(), None));
    let show = ItemFacts {
        keys: keys_of(
            &show_ids,
            &show_title.value,
            show_year.as_ref().map(|y| y.value),
            name_show_title,
            name_show_year,
        ),
        confidence_pct: confidence(show_title.source, !show_ids.is_empty(), show_year.is_some()),
        match_source: show_title.source,
        external_ids: show_ids,
        sort_title: from(
            show_nfo.and_then(|n| n.sort_title.clone()),
            FieldSource::Nfo,
        ),
        original_title: from(
            show_nfo.and_then(|n| n.original_title.clone()),
            FieldSource::Nfo,
        ),
        overview: from(show_nfo.and_then(|n| n.plot.clone()), FieldSource::Nfo),
        content_rating: rating_from(show_nfo, &EmbeddedTags::default()),
        title: show_title,
        year: show_year,
        season_number: None,
        episode_number: None,
        air_date: None,
    };

    // The season: only its number is known locally. A daily show with no season number is
    // grouped by the year it aired, a group with no number of its own.
    let (season_keys, season_title, season_sort) = match season {
        Some(0) => (
            vec!["s:0".to_string()],
            "Specials".to_string(),
            format!("{:05}", 0),
        ),
        Some(n) => (
            vec![format!("s:{n}")],
            format!("Season {n}"),
            format!("{n:05}"),
        ),
        None => {
            let year = match (&air_date, &unclear) {
                (Some(iso), _) => iso.get(..4)?.to_string(),
                (None, Some((year, _))) => format!("{year:04}"),
                (None, None) => return None,
            };
            (vec![format!("y:{year}")], year.clone(), year)
        }
    };
    let season_facts = ItemFacts {
        keys: season_keys,
        external_ids: Vec::new(),
        title: Sourced::new(season_title, FieldSource::Filename),
        sort_title: Some(Sourced::new(season_sort, FieldSource::Filename)),
        original_title: None,
        year: None,
        overview: None,
        content_rating: None,
        season_number: season,
        episode_number: None,
        air_date: None,
        match_source: FieldSource::Filename,
        confidence_pct: if season_guessed {
            GUESSED_SEASON_PCT
        } else {
            100
        },
    };

    // The episode itself: by its number, or else by its air date, or else by the date as written.
    let (place_key, place_sort, place_title) = match (number, &air_date, &unclear) {
        (Some(n), _, _) => (format!("e:{n}"), format!("{n:05}"), format!("Episode {n}")),
        (None, Some(iso), _) => (format!("d:{iso}"), iso.clone(), iso.clone()),
        (None, None, Some((_, written))) => {
            (format!("d?:{written}"), written.clone(), written.clone())
        }
        (None, None, None) => return None,
    };
    let title = first([
        from(own.and_then(|n| n.title.clone()), FieldSource::Nfo),
        from(tags.title.clone(), FieldSource::Tags),
        from(
            name.as_ref().and_then(|n| n.title.clone()),
            FieldSource::Filename,
        ),
    ])
    .unwrap_or_else(|| Sourced::new(place_title, FieldSource::Filename));
    let own_ids = own.map(|n| n.ids.as_slice()).unwrap_or_default();
    let name_ids = name.as_ref().map(|n| n.ids.as_slice()).unwrap_or_default();
    let ids = merge_ids(&[own_ids, name_ids]);
    let mut keys: Vec<String> = ids.iter().map(|(p, v)| format!("id:{p}:{v}")).collect();
    keys.push(place_key);
    let confidence_pct = if season_guessed {
        GUESSED_SEASON_PCT
    } else if dated && air_date.is_none() {
        UNCLEAR_DATE_PCT
    } else {
        confidence(title.source, !ids.is_empty(), true)
    };
    let episode = ItemFacts {
        keys,
        confidence_pct,
        match_source: title.source,
        external_ids: ids,
        sort_title: Some(Sourced::new(place_sort, FieldSource::Filename)),
        original_title: None,
        year: first([
            from(own.and_then(|n| n.year), FieldSource::Nfo),
            from(tags.year, FieldSource::Tags),
        ]),
        overview: from(own.and_then(|n| n.plot.clone()), FieldSource::Nfo),
        content_rating: rating_from(own, tags),
        title,
        season_number: season,
        episode_number: number,
        air_date,
    };

    // The other episodes the file holds, from a range in its name such as `S01E03-E04`, when the
    // range starts at the episode this file is.
    let range_end = name
        .as_ref()
        .filter(|n| n.episode.is_some() && n.episode == number)
        .and_then(|n| n.episode_end);
    let also = match (number, range_end) {
        (Some(first), Some(last)) if last > first && last - first < MAX_EPISODES_IN_FILE => {
            let words = name.as_ref().and_then(|n| n.title.clone());
            (first + 1..=last)
                .map(|n| ItemFacts {
                    keys: vec![format!("e:{n}")],
                    external_ids: Vec::new(),
                    title: Sourced::new(
                        words.clone().unwrap_or_else(|| format!("Episode {n}")),
                        FieldSource::Filename,
                    ),
                    sort_title: Some(Sourced::new(format!("{n:05}"), FieldSource::Filename)),
                    original_title: None,
                    year: None,
                    overview: None,
                    content_rating: None,
                    season_number: season,
                    episode_number: Some(n),
                    air_date: None,
                    match_source: FieldSource::Filename,
                    confidence_pct: if season_guessed {
                        GUESSED_SEASON_PCT
                    } else {
                        confidence(FieldSource::Filename, false, true)
                    },
                })
                .collect()
        }
        _ => Vec::new(),
    };
    Some(LocalMatch {
        target: MatchTarget::Episode {
            show,
            season: season_facts,
            episode,
            also,
        },
        edition: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input<'a>(
        layout: Layout,
        path: &'a str,
        own: Option<&'a Nfo>,
        show: Option<&'a Nfo>,
        tags: &'a EmbeddedTags,
    ) -> LocalInput<'a> {
        LocalInput {
            layout,
            relative_path: path,
            own_nfo: own,
            show_nfo: show,
            tags,
        }
    }

    fn movie(m: &LocalMatch) -> &ItemFacts {
        match &m.target {
            MatchTarget::Movie(f) => f,
            other => panic!("not a film: {other:?}"),
        }
    }

    #[test]
    fn layouts_follow_the_library_type() {
        let p = "Quiet Hill (1998).mkv";
        assert_eq!(layout_for(ContentType::Movies, p), Some(Layout::Movie));
        assert_eq!(layout_for(ContentType::Shows, p), Some(Layout::Episode));
        assert_eq!(layout_for(ContentType::Unknown, p), Some(Layout::Movie));
        assert_eq!(
            layout_for(ContentType::Unknown, "Harbour/Harbour S01E01.mkv"),
            Some(Layout::Episode)
        );
        assert_eq!(layout_for(ContentType::Music, p), None);
        assert_eq!(layout_for(ContentType::Movies, "poster.jpg"), None);
        assert_eq!(layout_for(ContentType::Movies, "A/A-trailer.mkv"), None);
    }

    #[test]
    fn each_field_takes_the_first_source_that_has_it() {
        let nfo = nfo::parse(
            b"<movie><title>From NFO</title><mpaa>US:R</mpaa>\
              <uniqueid type=\"tmdb\">900001</uniqueid></movie>",
        )
        .unwrap();
        let tags = EmbeddedTags {
            title: Some("From Tags".into()),
            year: Some(1999),
            rating: Some("PG".into()),
            ..Default::default()
        };
        let path = "From Name (1998) [imdbid-tt9000001].mkv";

        // NFO first, then tags, then the name.
        let m = match_local(&input(Layout::Movie, path, Some(&nfo), None, &tags)).unwrap();
        let f = movie(&m);
        assert_eq!(f.title, Sourced::new("From NFO".into(), FieldSource::Nfo));
        assert_eq!(f.year, Some(Sourced::new(1999, FieldSource::Tags)));
        assert_eq!(f.content_rating.as_ref().unwrap().value.min_age, Some(17));
        assert_eq!(f.content_rating.as_ref().unwrap().source, FieldSource::Nfo);
        assert_eq!(
            f.keys,
            [
                "id:tmdb:900001",
                "id:imdb:tt9000001",
                "t:from nfo:1999",
                "t:from name:1998"
            ]
        );
        assert_eq!(f.confidence_pct, 95);

        let m = match_local(&input(Layout::Movie, path, None, None, &tags)).unwrap();
        let f = movie(&m);
        assert_eq!(f.title, Sourced::new("From Tags".into(), FieldSource::Tags));
        assert_eq!(f.content_rating.as_ref().unwrap().value.min_age, Some(10));

        let none = EmbeddedTags::default();
        let m = match_local(&input(Layout::Movie, path, None, None, &none)).unwrap();
        let f = movie(&m);
        assert_eq!(
            f.title,
            Sourced::new("From Name".into(), FieldSource::Filename)
        );
        assert_eq!(f.year, Some(Sourced::new(1998, FieldSource::Filename)));
        assert_eq!(f.content_rating, None);
        assert_eq!(
            f.keys[0], "id:imdb:tt9000001",
            "IDs in names come before titles"
        );
        assert_eq!(f.confidence_pct, 90);
    }

    #[test]
    fn an_nfo_for_something_else_is_ignored() {
        let show = nfo::parse(b"<tvshow><title>A Show</title></tvshow>").unwrap();
        let none = EmbeddedTags::default();
        let m = match_local(&input(
            Layout::Movie,
            "Film (2001).mkv",
            Some(&show),
            None,
            &none,
        ))
        .unwrap();
        assert_eq!(movie(&m).title.value, "Film");
    }

    #[test]
    fn episodes_build_show_season_and_episode() {
        let show_nfo = nfo::parse(
            b"<tvshow><title>Harbour Lights</title><mpaa>TV-14</mpaa>\
              <uniqueid type=\"tvdb\">700001</uniqueid></tvshow>",
        )
        .unwrap();
        let none = EmbeddedTags::default();
        let m = match_local(&input(
            Layout::Episode,
            "Harbour/Season 2/Harbour - S02E05 - Low Tide.mkv",
            None,
            Some(&show_nfo),
            &none,
        ))
        .unwrap();
        let MatchTarget::Episode {
            show,
            season,
            episode,
            also,
        } = &m.target
        else {
            panic!("not an episode");
        };
        assert!(also.is_empty(), "one episode in the file");
        assert_eq!(show.title.value, "Harbour Lights");
        assert_eq!(
            show.content_rating.as_ref().unwrap().value.min_age,
            Some(14)
        );
        assert_eq!(show.keys[0], "id:tvdb:700001");
        assert!(
            show.keys.contains(&"t:harbour:".to_string()),
            "{:?}",
            show.keys
        );
        assert_eq!(season.keys, ["s:2"]);
        assert_eq!(season.title.value, "Season 2");
        assert_eq!(episode.keys, ["e:5"]);
        assert_eq!(episode.title.value, "Low Tide");
        assert_eq!(
            (episode.season_number, episode.episode_number),
            (Some(2), Some(5))
        );
        assert_eq!(
            episode.content_rating, None,
            "the show's rating stays on the show"
        );
    }

    #[test]
    fn an_episode_nfo_or_tags_can_place_a_file_the_name_cant() {
        let own = nfo::parse(
            b"<episodedetails><title>Pilot</title><season>1</season><episode>1</episode>\
              <showtitle>Harbour Lights</showtitle></episodedetails>",
        )
        .unwrap();
        let none = EmbeddedTags::default();
        let m = match_local(&input(
            Layout::Episode,
            "pilot.mkv",
            Some(&own),
            None,
            &none,
        ))
        .unwrap();
        let MatchTarget::Episode { show, episode, .. } = &m.target else {
            panic!()
        };
        assert_eq!(show.title.value, "Harbour Lights");
        assert_eq!(episode.title.value, "Pilot");

        let tags = EmbeddedTags {
            show: Some("Harbour Lights".into()),
            season: Some(3),
            episode: Some(4),
            ..Default::default()
        };
        let m = match_local(&input(Layout::Episode, "x.mkv", None, None, &tags)).unwrap();
        let MatchTarget::Episode {
            season, episode, ..
        } = &m.target
        else {
            panic!()
        };
        assert_eq!(season.season_number, Some(3));
        assert_eq!(episode.title.value, "Episode 4");

        assert_eq!(
            match_local(&input(
                Layout::Episode,
                "Harbour/Pilot.mkv",
                None,
                None,
                &none
            )),
            None,
            "no numbers anywhere"
        );
    }

    #[test]
    fn a_guessed_season_is_marked_as_unsure_and_an_nfo_settles_it() {
        let none = EmbeddedTags::default();
        let path = "Iron Petal/[Kumo] Iron Petal - 12 [1080p].mkv";
        let m = match_local(&input(Layout::Episode, path, None, None, &none)).unwrap();
        let MatchTarget::Episode {
            season, episode, ..
        } = &m.target
        else {
            panic!()
        };
        assert_eq!(
            (season.season_number, episode.episode_number),
            (Some(1), Some(12))
        );
        assert_eq!((season.confidence_pct, episode.confidence_pct), (50, 50));

        // An NFO that names the season beats the name, and nothing is guessed.
        let own = nfo::parse(
            b"<episodedetails><title>Rust</title><season>2</season><episode>1</episode></episodedetails>",
        )
        .unwrap();
        let m = match_local(&input(Layout::Episode, path, Some(&own), None, &none)).unwrap();
        let MatchTarget::Episode {
            season, episode, ..
        } = &m.target
        else {
            panic!()
        };
        assert_eq!(
            (season.season_number, episode.episode_number),
            (Some(2), Some(1))
        );
        assert_eq!(episode.title.value, "Rust");
        assert_eq!((season.confidence_pct, episode.confidence_pct), (100, 95));

        // A season folder names it too.
        let m = match_local(&input(
            Layout::Episode,
            "Iron Petal/Season 2/[Kumo] Iron Petal - 12 [1080p].mkv",
            None,
            None,
            &none,
        ))
        .unwrap();
        let MatchTarget::Episode { season, .. } = &m.target else {
            panic!()
        };
        assert_eq!(
            (season.season_number, season.confidence_pct),
            (Some(2), 100)
        );
    }

    #[test]
    fn a_mixed_library_takes_a_number_alone_as_part_of_a_film() {
        assert_eq!(
            layout_for(ContentType::Unknown, "Station 12 - 2.mkv"),
            Some(Layout::Movie)
        );
        assert_eq!(
            layout_for(ContentType::Unknown, "Ledger/Ledger 2024-03-15.mkv"),
            Some(Layout::Episode)
        );
        assert_eq!(
            layout_for(ContentType::Shows, "Station 12 - 2.mkv"),
            Some(Layout::Episode)
        );
    }

    #[test]
    fn editions_come_from_the_name() {
        let none = EmbeddedTags::default();
        let m = match_local(&input(
            Layout::Movie,
            "Film (2001) {edition-Director's Cut}.mkv",
            None,
            None,
            &none,
        ))
        .unwrap();
        assert_eq!(m.edition.as_deref(), Some("Director's Cut"));
    }

    fn episode_parts(m: &LocalMatch) -> (&ItemFacts, &ItemFacts, &[ItemFacts]) {
        match &m.target {
            MatchTarget::Episode {
                season,
                episode,
                also,
                ..
            } => (season, episode, also),
            other => panic!("not an episode: {other:?}"),
        }
    }

    #[test]
    fn a_daily_show_keeps_its_date_and_no_made_up_numbers() {
        let none = EmbeddedTags::default();
        let path = "Evening Ledger/Evening Ledger 2024-03-15.mkv";
        let m = match_local(&input(Layout::Episode, path, None, None, &none)).unwrap();
        let (season, episode, also) = episode_parts(&m);
        assert_eq!(
            (
                episode.season_number,
                episode.episode_number,
                episode.air_date.as_deref()
            ),
            (None, None, Some("2024-03-15"))
        );
        assert_eq!(episode.keys, ["d:2024-03-15"]);
        assert_eq!(
            episode.sort_title.as_ref().unwrap().value,
            "2024-03-15",
            "sorting by title sorts by air date"
        );
        assert_eq!(episode.title.value, "2024-03-15");
        assert_eq!(
            (
                season.keys.as_slice(),
                season.title.value.as_str(),
                season.season_number
            ),
            (["y:2024".to_string()].as_slice(), "2024", None),
            "grouped by year, a group with no number"
        );
        assert!(also.is_empty());
        assert_eq!(episode.confidence_pct, 80);

        // An NFO's numbering is the show's own, and it's kept, with the date beside it.
        let own = nfo::parse(
            b"<episodedetails><season>7</season><episode>41</episode>\
              <aired>2024-03-15</aired></episodedetails>",
        )
        .unwrap();
        let m = match_local(&input(Layout::Episode, path, Some(&own), None, &none)).unwrap();
        let (season, episode, _) = episode_parts(&m);
        assert_eq!(
            (
                episode.season_number,
                episode.episode_number,
                episode.air_date.as_deref()
            ),
            (Some(7), Some(41), Some("2024-03-15"))
        );
        assert_eq!(
            (season.keys[0].as_str(), episode.keys[0].as_str()),
            ("s:7", "e:41")
        );

        // A date in the tags doesn't undo the numbers in a name.
        let tags = EmbeddedTags {
            air_date: Some("2012-01-01".into()),
            ..Default::default()
        };
        let m = match_local(&input(
            Layout::Episode,
            "Harbour/Season 2/Harbour S02E05.mkv",
            None,
            None,
            &tags,
        ))
        .unwrap();
        let (_, episode, _) = episode_parts(&m);
        assert_eq!(
            (
                episode.season_number,
                episode.episode_number,
                episode.air_date.as_deref()
            ),
            (Some(2), Some(5), Some("2012-01-01"))
        );
    }

    #[test]
    fn a_date_that_reads_two_ways_is_kept_as_written_for_review() {
        let none = EmbeddedTags::default();
        let clear = match_local(&input(
            Layout::Episode,
            "Evening Ledger/Evening Ledger 15.03.2024.mkv",
            None,
            None,
            &none,
        ))
        .unwrap();
        let (_, episode, _) = episode_parts(&clear);
        assert_eq!(episode.air_date.as_deref(), Some("2024-03-15"));
        assert_eq!(
            episode.keys,
            ["d:2024-03-15"],
            "the same episode as 2024-03-15"
        );

        let unclear = match_local(&input(
            Layout::Episode,
            "Evening Ledger/Evening Ledger 03.04.2024.mkv",
            None,
            None,
            &none,
        ))
        .unwrap();
        let (season, episode, _) = episode_parts(&unclear);
        assert_eq!(
            (
                episode.air_date.as_deref(),
                episode.episode_number,
                episode.confidence_pct
            ),
            (None, None, UNCLEAR_DATE_PCT)
        );
        const { assert!(UNCLEAR_DATE_PCT < GUESSED_SEASON_PCT) };
        assert_eq!(episode.keys, ["d?:03.04.2024"]);
        assert_eq!(episode.title.value, "03.04.2024");
        assert_eq!(season.keys, ["y:2024"], "the year is clear");

        // An NFO's air date settles it.
        let own =
            nfo::parse(b"<episodedetails><aired>2024-04-03</aired></episodedetails>").unwrap();
        let m = match_local(&input(
            Layout::Episode,
            "Evening Ledger/Evening Ledger 03.04.2024.mkv",
            Some(&own),
            None,
            &none,
        ))
        .unwrap();
        let (_, episode, _) = episode_parts(&m);
        assert_eq!(episode.air_date.as_deref(), Some("2024-04-03"));
        assert!(episode.confidence_pct > UNCLEAR_DATE_PCT);
    }

    #[test]
    fn a_file_holding_several_episodes_gives_each_its_own_facts() {
        let none = EmbeddedTags::default();
        let m = match_local(&input(
            Layout::Episode,
            "Harbour/Season 1/Harbour - S01E03E04E05 - Gale.mkv",
            None,
            None,
            &none,
        ))
        .unwrap();
        let (_, episode, also) = episode_parts(&m);
        assert_eq!(
            episode.episode_number,
            Some(3),
            "playback starts at the first"
        );
        let rest: Vec<(Option<i64>, Option<i64>, &str)> = also
            .iter()
            .map(|e| (e.season_number, e.episode_number, e.keys[0].as_str()))
            .collect();
        assert_eq!(rest, [(Some(1), Some(4), "e:4"), (Some(1), Some(5), "e:5")]);
        assert!(also.iter().all(|e| e.title.value == "Gale"));

        // A range too long to be real is read as its first episode alone.
        let m = match_local(&input(
            Layout::Episode,
            "Harbour/Season 1/Harbour - S01E01-E99.mkv",
            None,
            None,
            &none,
        ))
        .unwrap();
        let (_, episode, also) = episode_parts(&m);
        assert_eq!((episode.episode_number, also.len()), (Some(1), 0));

        // An NFO naming another episode isn't stretched over the name's range.
        let own =
            nfo::parse(b"<episodedetails><season>1</season><episode>9</episode></episodedetails>")
                .unwrap();
        let m = match_local(&input(
            Layout::Episode,
            "Harbour/Season 1/Harbour - S01E03E04.mkv",
            Some(&own),
            None,
            &none,
        ))
        .unwrap();
        let (_, episode, also) = episode_parts(&m);
        assert_eq!((episode.episode_number, also.len()), (Some(9), 0));
    }
}
