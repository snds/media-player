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
pub const MATCH_VERSION: &str = "m2";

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
/// year, so a second version with only a name still finds an item an NFO renamed.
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

    let season_known = own.and_then(|n| n.season).or(tags.season);
    // A number alone, as anime releases use, says nothing of the season, and season 1 is a
    // guess. The review queue (SRV-058) should see it.
    let season_guessed = season_known.is_none() && name.as_ref().is_some_and(|n| n.season_guessed);
    let season = season_known.or(name.as_ref().map(|n| n.season))?;
    let number = own
        .and_then(|n| n.episode)
        .or(tags.episode)
        .or(name.as_ref().map(|n| n.episode))?;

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
    };

    // The season: only its number is known locally.
    let season_title = if season == 0 {
        "Specials".to_string()
    } else {
        format!("Season {season}")
    };
    let season_facts = ItemFacts {
        keys: vec![format!("s:{season}")],
        external_ids: Vec::new(),
        title: Sourced::new(season_title, FieldSource::Filename),
        sort_title: Some(Sourced::new(format!("{season:05}"), FieldSource::Filename)),
        original_title: None,
        year: None,
        overview: None,
        content_rating: None,
        season_number: Some(season),
        episode_number: None,
        match_source: FieldSource::Filename,
        confidence_pct: if season_guessed {
            GUESSED_SEASON_PCT
        } else {
            100
        },
    };

    // The episode itself.
    let title = first([
        from(own.and_then(|n| n.title.clone()), FieldSource::Nfo),
        from(tags.title.clone(), FieldSource::Tags),
        from(
            name.as_ref().and_then(|n| n.title.clone()),
            FieldSource::Filename,
        ),
    ])
    .unwrap_or_else(|| Sourced::new(format!("Episode {number}"), FieldSource::Filename));
    let own_ids = own.map(|n| n.ids.as_slice()).unwrap_or_default();
    let name_ids = name.as_ref().map(|n| n.ids.as_slice()).unwrap_or_default();
    let ids = merge_ids(&[own_ids, name_ids]);
    let mut keys: Vec<String> = ids.iter().map(|(p, v)| format!("id:{p}:{v}")).collect();
    keys.push(format!("e:{number}"));
    let episode = ItemFacts {
        keys,
        confidence_pct: if season_guessed {
            GUESSED_SEASON_PCT
        } else {
            confidence(title.source, !ids.is_empty(), true)
        },
        match_source: title.source,
        external_ids: ids,
        sort_title: Some(Sourced::new(format!("{number:05}"), FieldSource::Filename)),
        original_title: None,
        year: first([
            from(own.and_then(|n| n.year), FieldSource::Nfo),
            from(tags.year, FieldSource::Tags),
        ]),
        overview: from(own.and_then(|n| n.plot.clone()), FieldSource::Nfo),
        content_rating: rating_from(own, tags),
        title,
        season_number: Some(season),
        episode_number: Some(number),
    };
    Some(LocalMatch {
        target: MatchTarget::Episode {
            show,
            season: season_facts,
            episode,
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
        } = &m.target
        else {
            panic!("not an episode");
        };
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
}
