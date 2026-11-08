//! SRV-046 and SRV-047's speed targets, on a synthetic library of 53,000 items: 30,000 films, 1,000
//! shows with 2 seasons and 20 episodes each. Search should answer in under 150 ms at the 95th
//! percentile, and the home rails in under 120 ms. Ignored by default because building the library
//! takes a while. Run it in release, on SQLite:
//!
//! `cargo test -p mp-db --release --test search_speed -- --ignored --nocapture`
//!
//! It prints the numbers it saw. The targets are for the N100 reference box; this measures whatever
//! machine runs it.

use std::time::{Duration, Instant};

use mp_db::{ContentFilter, Db, LibraryFilter, NewFolder, NewLibrary, SearchKind, SearchQuery};

const FILMS: usize = 30_000;
const SHOWS: usize = 1_000;
const SEASONS_PER_SHOW: usize = 2;
const EPISODES_PER_SEASON: usize = 10;
const PROFILE: i64 = 5;
const RUNS: usize = 200;

/// A small fixed-seed generator, so runs compare.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// Made-up words from syllables, so titles share words the way real ones do.
fn word(rng: &mut Rng) -> String {
    const SYLLABLES: [&str; 24] = [
        "ka", "lo", "mi", "ren", "sa", "tor", "vel", "dun", "ari", "bel", "cor", "fen", "gal",
        "hin", "is", "jor", "lun", "mar", "nor", "ost", "pel", "quin", "rav", "sil",
    ];
    (0..2 + rng.below(2))
        .map(|_| SYLLABLES[rng.below(SYLLABLES.len())])
        .collect()
}

fn title(rng: &mut Rng) -> String {
    let words: Vec<String> = (0..1 + rng.below(3)).map(|_| word(rng)).collect();
    let mut t = words.join(" ");
    t[..1].make_ascii_uppercase();
    t
}

fn p95(mut times: Vec<Duration>) -> (Duration, Duration) {
    times.sort();
    let p95 = times[(times.len() * 95).div_ceil(100) - 1];
    (times[times.len() / 2], p95)
}

/// One letter of one word changed, sometimes, and sometimes the last word cut short.
fn search_for(rng: &mut Rng, title: &str) -> String {
    let mut words: Vec<String> = title
        .to_lowercase()
        .split(' ')
        .map(str::to_string)
        .collect();
    words.truncate(2);
    let i = rng.below(words.len());
    if rng.below(2) == 0 && words[i].len() >= 4 {
        let mut chars: Vec<char> = words[i].chars().collect();
        let at = 1 + rng.below(chars.len() - 1);
        chars[at] = 'x';
        words[i] = chars.into_iter().collect();
    } else if words.last().unwrap().len() > 3 {
        let last = words.last_mut().unwrap();
        last.truncate(3);
    }
    words.join(" ")
}

#[tokio::test]
#[ignore = "builds a 53,000-item library; run with --ignored in release"]
async fn search_and_rails_meet_their_targets_on_53000_items() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::connect(&mp_db::sqlite_url(&dir.path().join("speed.db")), 4)
        .await
        .unwrap();
    db.migrate().await.unwrap();
    let lib = db
        .create_library(NewLibrary {
            name: "Big".into(),
            content_type: "movies".into(),
            folders: vec![NewFolder {
                path: "/big".into(),
                detected_content_type: "movies".into(),
                detected_confidence_pct: 90,
                is_mixed: false,
            }],
        })
        .await
        .unwrap();
    let folder = db.library_folders(&lib.id).await.unwrap()[0].id.clone();
    let mut rng = Rng(0x5EED_1234_ABCD_0001);
    let ages = [
        Some(0),
        Some(7),
        Some(12),
        Some(13),
        Some(16),
        Some(18),
        None,
    ];
    let started = Instant::now();
    let mut tx = db.pool().begin().await.unwrap();
    let mut titles = Vec::new();
    let mut n = 0_i64;
    let mut insert = async |tx: &mut sqlx::Transaction<'static, sqlx::Any>,
                            kind: &str,
                            parent: Option<&str>,
                            title: &str,
                            age: Option<i64>,
                            season: Option<i64>,
                            episode: Option<i64>| {
        n += 1;
        let id = format!("itm_{n:08}");
        sqlx::query(
            "INSERT INTO items (id, library_id, kind, parent_id, title, sort_title, year,
                 season_number, episode_number, rating_min_age, match_source,
                 match_confidence_pct, created_at_ms, updated_at_ms, added_at_ms)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'nfo', 90, $11, $11, $11)",
        )
        .bind(id.as_str())
        .bind(lib.id.as_str())
        .bind(kind)
        .bind(parent)
        .bind(title)
        .bind(mp_db::sort_title_of(title))
        .bind(1950 + n % 75)
        .bind(season)
        .bind(episode)
        .bind(age)
        .bind(n)
        .execute(&mut **tx)
        .await
        .unwrap();
        if kind == "movie" || kind == "episode" {
            sqlx::query(
                "INSERT INTO media_files (id, library_id, folder_id, relative_path, size_bytes,
                     modified_at_ms, probe_status, duration_ms, last_seen_scan, probed_at_ms,
                     item_id)
                 VALUES ($1, $2, $3, $4, 1, 1, 'ok', 6000000, 's', 1, $5)",
            )
            .bind(format!("file_{n:08}"))
            .bind(lib.id.as_str())
            .bind(folder.as_str())
            .bind(format!("{n}.mkv"))
            .bind(id.as_str())
            .execute(&mut **tx)
            .await
            .unwrap();
        }
        id
    };
    let mut films = Vec::new();
    for _ in 0..FILMS {
        let t = title(&mut rng);
        let age = ages[rng.below(ages.len())];
        films.push(insert(&mut tx, "movie", None, &t, age, None, None).await);
        titles.push(t);
    }
    let mut first_episodes = Vec::new();
    for _ in 0..SHOWS {
        let t = title(&mut rng);
        let age = ages[rng.below(ages.len())];
        let show = insert(&mut tx, "show", None, &t, age, None, None).await;
        titles.push(t);
        let mut episodes = Vec::new();
        for s in 1..=SEASONS_PER_SHOW as i64 {
            let season = insert(
                &mut tx,
                "season",
                Some(&show),
                &format!("Season {s}"),
                None,
                Some(s),
                None,
            )
            .await;
            for e in 1..=EPISODES_PER_SEASON as i64 {
                let et = title(&mut rng);
                episodes.push(
                    insert(
                        &mut tx,
                        "episode",
                        Some(&season),
                        &et,
                        None,
                        Some(s),
                        Some(e),
                    )
                    .await,
                );
            }
        }
        first_episodes.push(episodes);
    }
    tx.commit().await.unwrap();
    let items: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM items")
        .fetch_one(db.pool())
        .await
        .unwrap();
    let built = started.elapsed();
    let indexing = Instant::now();
    let indexed = db.index_unsearchable_items().await.unwrap();
    let indexing = indexing.elapsed();

    // A profile part way through 300 films and 200 shows.
    let mut write = db.sync_write(PROFILE).await.unwrap();
    for (i, film) in films.iter().take(300).enumerate() {
        let state = mp_db::WatchState {
            position_secs: 600 + i as i64,
            is_watched: 0,
            in_continue: 1,
            plays: 0,
            last_progress_ms: Some(i as i64),
            last_activity_ms: i as i64,
        };
        write.put_watch_state(film, &state).await.unwrap();
    }
    for (i, episodes) in first_episodes.iter().take(200).enumerate() {
        for (j, episode) in episodes.iter().take(1 + i % 12).enumerate() {
            let state = mp_db::WatchState {
                position_secs: 0,
                is_watched: 1,
                in_continue: 0,
                plays: 1,
                last_progress_ms: None,
                last_activity_ms: 1_000 + (i * 20 + j) as i64,
            };
            write.put_watch_state(episode, &state).await.unwrap();
        }
    }
    write.commit().await.unwrap();

    let all = ContentFilter::from(LibraryFilter::All);
    let ceiling = ContentFilter {
        libraries: LibraryFilter::All,
        max_age: Some(13),
    };
    // Warm the cache once, as the target is for a warm server.
    let warm = SearchQuery::parse("kalo").unwrap();
    db.search_items(&warm, SearchKind::Movie, all)
        .await
        .unwrap();

    let mut search_times = Vec::new();
    let mut found = 0;
    for run in 0..RUNS {
        let pick = rng.below(titles.len());
        let text = search_for(&mut rng, &titles[pick]);
        let query = SearchQuery::parse(&text).unwrap();
        let filter = if run % 2 == 0 { all } else { ceiling };
        let t = Instant::now();
        for kind in [SearchKind::Movie, SearchKind::Show, SearchKind::Episode] {
            found += db.search_items(&query, kind, filter).await.unwrap().len();
        }
        search_times.push(t.elapsed());
    }
    let mut rail_times = Vec::new();
    let mut offered = 0;
    for run in 0..RUNS {
        let filter = if run % 2 == 0 { all } else { ceiling };
        let t = Instant::now();
        offered += db
            .continue_watching(PROFILE, filter, 20)
            .await
            .unwrap()
            .len();
        offered += db.next_up(PROFILE, filter, 20).await.unwrap().len();
        offered += db.recently_added(filter, 20).await.unwrap().len();
        rail_times.push(t.elapsed());
    }
    let (search_median, search_p95) = p95(search_times);
    let (rails_median, rails_p95) = p95(rail_times);
    eprintln!(
        "library: {items} items built in {built:?}; {indexed} search documents written in {indexing:?}"
    );
    eprintln!(
        "search, 3 kinds per run, {RUNS} runs: median {search_median:?}, p95 {search_p95:?}, \
         {found} results in all"
    );
    eprintln!(
        "home rails, 3 rails per run, {RUNS} runs: median {rails_median:?}, p95 {rails_p95:?}, \
         {offered} items offered in all"
    );
    assert_eq!(
        items,
        (FILMS + SHOWS * (1 + SEASONS_PER_SHOW * (1 + EPISODES_PER_SEASON))) as i64
    );
    assert!(found > 0 && offered > 0);
    assert!(
        search_p95 < Duration::from_millis(150),
        "search p95 {search_p95:?}"
    );
    assert!(
        rails_p95 < Duration::from_millis(120),
        "rails p95 {rails_p95:?}"
    );
    db.close().await;
}
