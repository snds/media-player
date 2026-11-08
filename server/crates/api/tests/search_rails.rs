//! SRV-046 and SRV-047 through the real router: search and the home rails, with real items, for a
//! profile with a rating ceiling and only some libraries. Nothing above the ceiling, unrated, or in a
//! library the profile wasn't given ever appears, on any page, in any group or rail.

mod common;

use std::collections::BTreeSet;

use axum::http::StatusCode;
use common::playback::{add_file, library};
use common::{App, assert_problem, token};
use mp_config::Layers;
use mp_db::{ContentRating, FieldSource, FileMatch, ItemFacts, MatchTarget, Sourced};
use serde_json::{Value, json};

const CEILING: i64 = 10;

fn facts(key: &str, title: &str, age: Option<i64>) -> ItemFacts {
    ItemFacts {
        keys: vec![key.to_owned()],
        external_ids: Vec::new(),
        title: Sourced::new(title.to_owned(), FieldSource::Nfo),
        sort_title: None,
        original_title: None,
        year: None,
        overview: None,
        content_rating: age.map(|a| {
            Sourced::new(
                ContentRating {
                    text: format!("age {a}"),
                    min_age: Some(a),
                },
                FieldSource::Nfo,
            )
        }),
        season_number: None,
        episode_number: None,
        air_date: None,
        match_source: FieldSource::Nfo,
        confidence_pct: 95,
    }
}

/// What the test made, and which of it the ceiling profile may see.
#[derive(Default)]
struct Made {
    visible: BTreeSet<String>,
    hidden: BTreeSet<String>,
}

impl Made {
    fn note(&mut self, id: &str, visible: bool) {
        if visible {
            self.visible.insert(id.to_owned());
        } else {
            self.hidden.insert(id.to_owned());
        }
    }
}

async fn film(app: &App, library: &Value, title: &str, age: Option<i64>) -> String {
    let file = add_file(app, library, &format!("{title}.mkv"), b"x").await;
    app.db
        .apply_file_match(&FileMatch {
            file_id: file.clone(),
            library_id: library["id"].as_str().unwrap().to_owned(),
            signature: format!("sig-{file}"),
            edition: None,
            target: MatchTarget::Movie(facts(&format!("t:{title}"), title, age)),
        })
        .await
        .unwrap()
}

/// An episode of a show rated `show_age`, with its own rating or none.
async fn episode(
    app: &App,
    library: &Value,
    show: (&str, Option<i64>),
    number: i64,
    title: &str,
    age: Option<i64>,
) -> String {
    let file = add_file(app, library, &format!("{}/e{number}.mkv", show.0), b"x").await;
    let mut season = facts("s1", "Season 1", None);
    season.season_number = Some(1);
    let mut ep = facts(&format!("e{number}"), title, age);
    ep.season_number = Some(1);
    ep.episode_number = Some(number);
    app.db
        .apply_file_match(&FileMatch {
            file_id: file.clone(),
            library_id: library["id"].as_str().unwrap().to_owned(),
            signature: format!("sig-{file}"),
            edition: None,
            target: MatchTarget::Episode {
                show: facts(&format!("show:{}", show.0), show.0, show.1),
                season,
                episode: ep,
                also: Vec::new(),
            },
        })
        .await
        .unwrap()
}

async fn show_of(app: &App, episode_id: &str) -> String {
    let season = app.db.item(episode_id).await.unwrap().unwrap().parent_id;
    let season = app.db.item(&season.unwrap()).await.unwrap().unwrap();
    season.parent_id.unwrap()
}

/// Pushes watch events as this person's device.
async fn push(app: &App, tokens: &Value, events: &[(&str, Value)]) {
    let now = mp_db::now_ms() as u64;
    let body: Vec<Value> = events
        .iter()
        .enumerate()
        .map(|(seq, (item, change))| {
            let mut event = json!({
                "device_id": tokens["sync_device_id"],
                "seq": seq,
                "time": {"wall_ms": now + seq as u64, "counter": 0},
                "profile_sync_id": tokens["profile_sync_id"],
                "item_id": item,
            });
            for (key, value) in change.as_object().unwrap() {
                event[key] = value.clone();
            }
            event
        })
        .collect();
    let (status, _, reply) = app
        .send(
            "POST",
            "/api/v1/sync/events",
            Some(json!({"events": body})),
            Some(token(tokens)),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reply}");
}

fn progress(secs: u32) -> Value {
    json!({"kind": "progress", "position_secs": secs})
}

fn ids(items: &Value) -> Vec<String> {
    items
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap().to_owned())
        .collect()
}

/// Every page of one search group, following its cursors. Each page but the last is full.
async fn all_pages(app: &App, bearer: &str, q: &str, kind: &str, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let mut uri = format!("/api/v1/search?q={q}&kind={kind}&limit={limit}");
        if let Some(c) = &cursor {
            uri.push_str(&format!("&cursor={c}"));
        }
        let (status, _, body) = app.send("GET", &uri, None, Some(bearer)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let group = &body[format!("{kind}s")];
        let page = ids(&group["items"]);
        match group["next_cursor"].as_str() {
            Some(next) => {
                assert_eq!(page.len(), limit, "a page with more after it is full");
                cursor = Some(next.to_owned());
                out.extend(page);
            }
            None => {
                out.extend(page);
                return out;
            }
        }
    }
}

#[tokio::test]
async fn a_ceiling_profile_never_finds_or_is_offered_anything_above_it() {
    let app = common::claimed(Layers::default()).await;
    let films = library(&app, "films").await;
    let secret = library(&app, "secret").await;
    let mut made = Made::default();
    let mut lantern_visible = BTreeSet::new();

    // Twelve films sharing a word: some under the ceiling, some over, some with no known rating.
    for n in 0..12 {
        let (age, visible) = match n % 4 {
            0 | 1 => (Some(7), true),
            2 => (Some(13), false),
            _ => (None, false),
        };
        let id = film(&app, &films, &format!("Lantern {n}"), age).await;
        made.note(&id, visible);
        if visible {
            lantern_visible.insert(id);
        }
    }
    // One at the ceiling exactly, and one in a library the profile isn't given.
    let at = film(&app, &films, "Lantern Edge", Some(CEILING)).await;
    made.note(&at, true);
    lantern_visible.insert(at);
    let elsewhere = film(&app, &secret, "Lantern Secret", Some(0)).await;
    made.note(&elsewhere, false);
    // A show over the ceiling, and one under it whose third episode is over it.
    let bay = episode(&app, &films, ("Lantern Bay", Some(12)), 1, "Arrival", None).await;
    made.note(&bay, false);
    let bay_show = show_of(&app, &bay).await;
    made.note(&bay_show, false);
    let mut harbour = Vec::new();
    for (n, age) in [(1, None), (2, None), (3, Some(13)), (4, None)] {
        let id = episode(
            &app,
            &films,
            ("Harbour", Some(7)),
            n,
            &format!("Harbour Night {n}"),
            age,
        )
        .await;
        made.note(&id, age.is_none());
        harbour.push(id);
    }
    let harbour_show = show_of(&app, &harbour[0]).await;
    made.note(&harbour_show, true);
    // 100 minutes each, so 10 minutes in is well short of finished.
    sqlx::query("UPDATE media_files SET duration_ms = 6000000")
        .execute(app.db.pool())
        .await
        .unwrap();

    let (tokens, profile) = app.user("sam", "member").await;
    let profile_id = profile["id"].as_str().unwrap();
    sqlx::query("UPDATE profiles SET rating_ceiling_age = $1 WHERE id = $2")
        .bind(CEILING)
        .bind(profile_id)
        .execute(app.db.pool())
        .await
        .unwrap();
    app.grant(profile_id, &[films["id"].as_str().unwrap()])
        .await;
    let bearer = token(&tokens);

    // Search: every page of every group holds only what the profile may see, and all of it.
    let lantern_films = all_pages(&app, bearer, "lantern", "movie", 2).await;
    let found: BTreeSet<String> = lantern_films.iter().cloned().collect();
    assert_eq!(found, lantern_visible);
    assert_eq!(
        lantern_films.len(),
        found.len(),
        "no item twice across pages"
    );
    assert_eq!(found.len(), 7, "six films at 7 and the one at the ceiling");
    let typo = all_pages(&app, bearer, "lanturn", "movie", 50).await;
    assert_eq!(
        typo, lantern_films,
        "one typo still finds them, in the same order"
    );
    assert!(
        all_pages(&app, bearer, "lantern", "show", 50)
            .await
            .is_empty()
    );
    assert!(
        all_pages(&app, bearer, "secret", "movie", 50)
            .await
            .is_empty()
    );
    let nights: BTreeSet<String> = all_pages(&app, bearer, "harbour+night", "episode", 1)
        .await
        .into_iter()
        .collect();
    let want: BTreeSet<String> = [&harbour[0], &harbour[1], &harbour[3]]
        .into_iter()
        .cloned()
        .collect();
    assert_eq!(nights, want, "episode 3 is over the ceiling");
    // The grouped first page agrees with the groups' own pages.
    let (status, _, grouped) = app
        .send("GET", "/api/v1/search?q=lantern", None, Some(bearer))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids(&grouped["movies"]["items"]), lantern_films);
    assert!(grouped["shows"]["items"].as_array().unwrap().is_empty());
    // A group's cursor works only with that group's kind, and only for the same search.
    let (_, _, first) = app
        .send(
            "GET",
            "/api/v1/search?q=lantern&kind=movie&limit=2",
            None,
            Some(bearer),
        )
        .await;
    let cursor = first["movies"]["next_cursor"].as_str().unwrap();
    for uri in [
        format!("/api/v1/search?q=lantern&cursor={cursor}"),
        format!("/api/v1/search?q=lantern&kind=show&cursor={cursor}"),
        format!("/api/v1/search?q=harbour&kind=movie&cursor={cursor}"),
    ] {
        let (status, headers, body) = app.send("GET", &uri, None, Some(bearer)).await;
        assert_problem(&headers, &body, status, "PAGE.CURSOR_INVALID");
    }

    // The owner, with no ceiling, finds the rest.
    let owner = token(app.owner.as_ref().unwrap()).to_owned();
    let everything = all_pages(&app, &owner, "lantern", "movie", 50).await;
    assert_eq!(everything.len(), 14);
    assert_eq!(
        all_pages(&app, &owner, "lantern", "show", 50).await,
        std::slice::from_ref(&bay_show)
    );

    // Watch history, including items the profile can't see: the log takes any item ID.
    let visible_film = made
        .visible
        .iter()
        .find(|id| lantern_films.contains(id))
        .unwrap()
        .clone();
    let hidden_film = made
        .hidden
        .iter()
        .find(|id| everything.contains(id) && **id != elsewhere)
        .unwrap()
        .clone();
    push(
        &app,
        &tokens,
        &[
            (visible_film.as_str(), progress(600)),
            (hidden_film.as_str(), progress(600)),
            (elsewhere.as_str(), progress(600)),
            (bay.as_str(), json!({"kind": "watched", "is_watched": true})),
            (
                harbour[1].as_str(),
                json!({"kind": "watched", "is_watched": true}),
            ),
        ],
    )
    .await;
    let (status, _, home) = app
        .send("GET", "/api/v1/home?per_rail=50", None, Some(bearer))
        .await;
    assert_eq!(status, StatusCode::OK, "{home}");
    let continuing: Vec<String> = home["continue_watching"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["item"]["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(continuing, std::slice::from_ref(&visible_film));
    assert_eq!(home["continue_watching"][0]["position_secs"], 600);
    // After episode 2 comes 3, which is over the ceiling, so it's never offered.
    let next_up = ids(&home["next_up"]);
    assert!(!next_up.contains(&harbour[2]), "{next_up:?}");
    assert_eq!(next_up, [harbour[3].clone()]);
    let recent = ids(&home["recently_added"]);
    assert!(!recent.is_empty());
    for (rail, items) in [
        ("continue watching", &continuing),
        ("next up", &next_up),
        ("recently added", &recent),
    ] {
        for id in items.iter() {
            assert!(made.visible.contains(id), "{rail} offered {id}");
        }
    }
    assert!(recent.contains(&harbour_show) && !recent.contains(&bay_show));

    // The owner's rails are their own: nothing the member watched shows there.
    let (_, _, owner_home) = app.send("GET", "/api/v1/home", None, Some(&owner)).await;
    assert!(
        owner_home["continue_watching"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(ids(&owner_home["recently_added"]).len(), 16);
}

#[tokio::test]
async fn bad_searches_and_rails_are_refused_plainly() {
    let app = common::claimed(Layers::default()).await;
    let owner = token(app.owner.as_ref().unwrap()).to_owned();
    let get = |uri: &'static str| app.send("GET", uri, None, Some(&owner));
    let (status, headers, body) = get("/api/v1/search?q=%20--%20").await;
    assert_problem(&headers, &body, status, "REQUEST.INVALID");
    assert_eq!(body["errors"][0]["code"], "REQUEST.MISSING");
    let (status, headers, body) = get("/api/v1/search").await;
    assert_problem(&headers, &body, status, "REQUEST.INVALID_QUERY");
    let long = format!("/api/v1/search?q={}", "a".repeat(201));
    let (status, headers, body) = app.send("GET", &long, None, Some(&owner)).await;
    assert_problem(&headers, &body, status, "REQUEST.INVALID");
    let (status, headers, body) = get("/api/v1/search?q=owl&kind=season").await;
    assert_problem(&headers, &body, status, "REQUEST.INVALID_QUERY");
    let (status, headers, body) = get("/api/v1/search?q=owl&cursor=abc").await;
    assert_problem(&headers, &body, status, "PAGE.CURSOR_INVALID");
    let (status, headers, body) = get("/api/v1/search?q=owl&kind=movie&cursor=abc").await;
    assert_problem(&headers, &body, status, "PAGE.CURSOR_INVALID");
    let (status, headers, body) = get("/api/v1/home?per_rail=0").await;
    assert_problem(&headers, &body, status, "REQUEST.INVALID");
    let (status, headers, body) = get("/api/v1/home?per_rail=51").await;
    assert_problem(&headers, &body, status, "REQUEST.INVALID");
    let (status, _, body) = get("/api/v1/search?q=owl").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["movies"]["items"].as_array().unwrap().is_empty());
    let (status, _, body) = get("/api/v1/home").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({"continue_watching": [], "next_up": [], "recently_added": []})
    );
}
