//! The speed halves of SRV-046 (typo-tolerant search, p95 under 150 ms on 50,000 items) and SRV-047
//! (the Home rails, p95 under 120 ms on 50,000 items), as a repeatable benchmark.
//!
//! It builds a library of exactly 50,000 items with a fixed seed, so every run builds the same one:
//! a films library and a shows library, with 800 shows of 1 to 5 seasons of 6 to 16 episodes, and
//! films filling the rest. Titles are made from English word lists in the patterns real titles use ("The
//! Silent Harbor", "Return to Ashford", "Winter of the Wolf", "Iron Road 2"), so common words are
//! shared by hundreds of titles, as they are in a real library; episode titles repeat across shows
//! ("Pilot", "The Storm"). Ratings are spread from all ages to 18, with some unknown. Four profiles
//! have watch history: a heavy adult (2,000 films seen, 40 in progress, 150 shows part watched), a
//! light adult, a teen with a ceiling of 13, and a child with a ceiling of 7 granted only the two
//! libraries by name, whose history holds only what the ceiling allows.
//!
//! Then it times, after a warm-up:
//! - search with the words of a title as typed, with one typo in one word (a letter wrong, missing,
//!   extra or two swapped), and with the last word cut to its first three letters, as while typing;
//!   each search asks all three kinds, as `GET /api/v1/search` does with no `kind`, for the adult,
//!   teen and child in turn;
//! - the Home rails (continue watching, next up, recently added, 20 each, as `GET /api/v1/home`
//!   does), for each profile in turn, and for the child alone.
//!
//! It prints p50, p95 and p99 of each and fails if a p95 misses its target. It measures the database
//! work the two routes do, not HTTP, sign-in or JSON. Ignored in the normal test run because it
//! takes a while. Run it in release:
//!
//! `cargo test -p mp-db --release --test search_speed -- --ignored --nocapture`
//!
//! On SQLite by default. With `MP_TEST_POSTGRES_URL` set it runs on that Postgres database instead,
//! and wipes its `public` schema first, so the database's name must contain "test". With
//! `MP_BENCH_SQLITE_PATH` set, the SQLite database is written there and kept, to look at query plans
//! with `sqlite3` afterwards. The targets are
//! for the N100 reference box; this measures whatever machine runs it.

use std::time::{Duration, Instant};

use mp_db::{
    ContentFilter, Db, LibraryFilter, NewFolder, NewLibrary, NewProfile, NewUser, SearchKind,
    SearchQuery, WatchState,
};

const ITEMS: usize = 50_000;
const SHOWS: usize = 800;
const WARM_UP: usize = 20;
/// Timed runs of each kind, after the warm-up. `MP_BENCH_RUNS` changes it, for a quick look.
const RUNS: usize = 300;
const PER_RAIL: i64 = 20;
const SEARCH_TARGET: Duration = Duration::from_millis(150);
const HOME_TARGET: Duration = Duration::from_millis(120);

/// A small fixed-seed generator, so every run builds the same library and asks the same things.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn pick<'a>(&mut self, list: &[&'a str]) -> &'a str {
        list[self.below(list.len())]
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

const ADJECTIVES: &[&str] = &[
    "silent",
    "broken",
    "hidden",
    "last",
    "lost",
    "dark",
    "golden",
    "wild",
    "quiet",
    "frozen",
    "burning",
    "secret",
    "little",
    "long",
    "black",
    "white",
    "red",
    "blue",
    "green",
    "crimson",
    "hollow",
    "endless",
    "distant",
    "bitter",
    "sweet",
    "brave",
    "lonely",
    "electric",
    "savage",
    "gentle",
    "final",
    "first",
    "forgotten",
    "eternal",
    "cold",
    "bright",
    "deep",
    "high",
    "empty",
    "iron",
    "silver",
    "stone",
    "glass",
    "paper",
    "velvet",
    "midnight",
    "summer",
    "winter",
    "autumn",
    "northern",
    "southern",
    "western",
    "eastern",
    "lucky",
    "crooked",
    "restless",
    "wicked",
    "perfect",
    "strange",
    "sudden",
    "fallen",
    "rising",
    "sleeping",
    "running",
    "dancing",
    "shattered",
    "pale",
];

const NOUNS: &[&str] = &[
    "harbor",
    "river",
    "mountain",
    "city",
    "road",
    "house",
    "garden",
    "storm",
    "fire",
    "shadow",
    "light",
    "heart",
    "dream",
    "night",
    "morning",
    "kingdom",
    "empire",
    "island",
    "forest",
    "ocean",
    "desert",
    "valley",
    "bridge",
    "tower",
    "station",
    "hotel",
    "theater",
    "circus",
    "orchard",
    "lighthouse",
    "frontier",
    "border",
    "signal",
    "machine",
    "engine",
    "letter",
    "promise",
    "secret",
    "witness",
    "stranger",
    "soldier",
    "sister",
    "brother",
    "daughter",
    "son",
    "mother",
    "father",
    "king",
    "queen",
    "hunter",
    "thief",
    "detective",
    "doctor",
    "pilot",
    "sailor",
    "dancer",
    "painter",
    "wolf",
    "fox",
    "raven",
    "horse",
    "tiger",
    "dragon",
    "bear",
    "lion",
    "falcon",
    "whale",
    "spider",
    "game",
    "war",
    "peace",
    "love",
    "truth",
    "lie",
    "crown",
    "sword",
    "mirror",
    "key",
    "door",
    "window",
    "clock",
    "bell",
    "song",
    "dance",
    "voice",
    "silence",
    "echo",
    "memory",
    "journey",
    "escape",
    "return",
    "arrival",
    "departure",
    "harvest",
    "flood",
    "winter",
    "summer",
    "season",
    "planet",
    "star",
    "moon",
    "sun",
    "sky",
    "rain",
    "snow",
    "wind",
    "thunder",
    "tide",
    "wave",
    "money",
    "gold",
    "diamond",
    "pearl",
    "ghost",
    "angel",
    "devil",
    "saint",
    "prophet",
    "outlaw",
    "sheriff",
    "ranger",
    "captain",
    "general",
    "professor",
    "inventor",
    "spy",
    "agent",
    "rebel",
];

const PLACES: &[&str] = &[
    "Ashford",
    "Brightwater",
    "Calloway",
    "Dunmore",
    "Eastbrook",
    "Fairhaven",
    "Glenmoor",
    "Hollowell",
    "Ironwood",
    "Juniper",
    "Kingsbridge",
    "Larkspur",
    "Millbrook",
    "Northgate",
    "Oakhurst",
    "Pinecrest",
    "Queensbury",
    "Ravenswood",
    "Stonebridge",
    "Thornfield",
    "Upton",
    "Valemont",
    "Westmere",
    "Yarrow",
    "Paris",
    "Berlin",
    "Tokyo",
    "Cairo",
    "Lisbon",
    "Havana",
    "Marseille",
    "Bombay",
    "Shanghai",
    "Vienna",
    "Prague",
    "Dublin",
    "Montana",
    "Texas",
    "Alaska",
    "Brooklyn",
    "Chicago",
    "Memphis",
];

const NAMES: &[&str] = &[
    "Anna", "Ben", "Clara", "Daniel", "Eva", "Frank", "Grace", "Henry", "Iris", "Jack", "Kate",
    "Leo", "Maria", "Nora", "Oscar", "Paul", "Rosa", "Sam", "Tess", "Victor", "Walter", "Zoe",
    "Molly", "Harvey", "Lucy", "Max", "Ruby", "Ethan", "Hazel", "Felix",
];

const EPISODE_TITLES: &[&str] = &[
    "Pilot",
    "The Beginning",
    "Homecoming",
    "The Storm",
    "Lost and Found",
    "Crossroads",
    "The Reckoning",
    "Fallout",
    "Aftermath",
    "Part One",
    "Part Two",
    "The Long Night",
    "Exposed",
    "Trust",
    "Betrayal",
    "Old Friends",
    "New Blood",
    "The Visitor",
    "Endgame",
    "Revelations",
    "Ghosts",
    "Leverage",
    "Checkmate",
    "The Offer",
    "Breaking Point",
    "Collateral",
    "Safe House",
    "Point of No Return",
    "Second Chances",
    "Family Business",
];

fn cap(word: &str) -> String {
    let mut c = word.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// A film or show title, in one of the shapes real titles take.
fn title(rng: &mut Rng) -> String {
    let base = match rng.below(12) {
        0 | 1 => format!("The {} {}", cap(rng.pick(ADJECTIVES)), cap(rng.pick(NOUNS))),
        2 => format!("{} {}", cap(rng.pick(ADJECTIVES)), cap(rng.pick(NOUNS))),
        3 => format!("The {}", cap(rng.pick(NOUNS))),
        4 => format!("{} of the {}", cap(rng.pick(NOUNS)), cap(rng.pick(NOUNS))),
        5 => format!("Return to {}", rng.pick(PLACES)),
        6 => format!("{}'s {}", rng.pick(NAMES), cap(rng.pick(NOUNS))),
        7 => format!("A {} in {}", cap(rng.pick(NOUNS)), rng.pick(PLACES)),
        8 => format!("{} {}", rng.pick(PLACES), cap(rng.pick(NOUNS))),
        9 => format!(
            "The {} and the {}",
            cap(rng.pick(NOUNS)),
            cap(rng.pick(NOUNS))
        ),
        10 => format!(
            "{} {} {}",
            cap(rng.pick(ADJECTIVES)),
            cap(rng.pick(ADJECTIVES)),
            cap(rng.pick(NOUNS))
        ),
        _ => format!("{} {}", rng.pick(NAMES), cap(rng.pick(NOUNS))),
    };
    match rng.below(20) {
        0 => format!("{base} 2"),
        1 => format!("{base} II"),
        2 => format!("{base}: Part Two"),
        _ => base,
    }
}

fn episode_title(rng: &mut Rng) -> String {
    if rng.chance(50) {
        rng.pick(EPISODE_TITLES).to_string()
    } else if rng.chance(50) {
        format!("The {}", cap(rng.pick(NOUNS)))
    } else {
        format!("{} {}", cap(rng.pick(ADJECTIVES)), cap(rng.pick(NOUNS)))
    }
}

/// An age rating, spread as a family library's might be: some unknown.
fn rating(rng: &mut Rng) -> Option<i64> {
    match rng.below(100) {
        0..15 => Some(0),
        15..30 => Some(7),
        30..50 => Some(12),
        50..65 => Some(13),
        65..80 => Some(16),
        80..90 => Some(18),
        _ => None,
    }
}

const STOP_WORDS: &[&str] = &["the", "a", "of", "and", "in", "to"];

/// The words someone would type for this title: one or two of its words, lower case.
fn typed(rng: &mut Rng, title: &str) -> Vec<String> {
    let words: Vec<String> = title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !w.is_empty() && !STOP_WORDS.contains(w))
        .map(str::to_string)
        .collect();
    let start = rng.below(words.len());
    let count = 1 + rng.below(2);
    words.into_iter().skip(start).take(count).collect()
}

/// One typo in one word of four letters or more: a letter wrong, missing, extra, or two swapped.
/// `None` when no word is long enough.
fn with_typo(rng: &mut Rng, words: &[String]) -> Option<Vec<String>> {
    let long: Vec<usize> = (0..words.len())
        .filter(|&i| words[i].chars().count() >= 4)
        .collect();
    if long.is_empty() {
        return None;
    }
    let i = long[rng.below(long.len())];
    let mut chars: Vec<char> = words[i].chars().collect();
    // Never the first letter: people rarely get that wrong, and the target says "one typo".
    let at = 1 + rng.below(chars.len() - 1);
    match rng.below(4) {
        0 => chars[at] = if chars[at] == 'x' { 'q' } else { 'x' },
        1 => {
            chars.remove(at);
        }
        2 => chars.insert(at, 'e'),
        _ => {
            let other = if at + 1 < chars.len() { at + 1 } else { at - 1 };
            chars.swap(at, other);
        }
    }
    let mut out = words.to_vec();
    out[i] = chars.into_iter().collect();
    Some(out)
}

/// The last word cut to its first three letters, as while typing.
fn part_typed(words: &[String]) -> Vec<String> {
    let mut out = words.to_vec();
    if let Some(last) = out.last_mut()
        && last.chars().count() > 3
    {
        *last = last.chars().take(3).collect();
    }
    out
}

/// p50, p95 and p99, nearest rank.
fn percentiles(mut times: Vec<Duration>) -> [Duration; 3] {
    times.sort();
    let at = |p: usize| times[(times.len() * p).div_ceil(100).max(1) - 1];
    [at(50), at(95), at(99)]
}

fn show(name: &str, times: Vec<Duration>, extra: &str) -> Duration {
    let runs = times.len();
    let [p50, p95, p99] = percentiles(times);
    eprintln!(
        "{name:<40} {runs} runs: p50 {p50:>10.2?}  p95 {p95:>10.2?}  p99 {p99:>10.2?}  {extra}"
    );
    p95
}

/// Inserts items and their files straight into the tables, as a scan would leave them.
struct Seeder {
    tx: sqlx::Transaction<'static, sqlx::Any>,
    folder: (String, String),
    n: i64,
}

impl Seeder {
    #[allow(clippy::too_many_arguments)]
    async fn item(
        &mut self,
        library: &(String, String),
        kind: &str,
        parent: Option<&str>,
        title: &str,
        year: Option<i64>,
        age: Option<i64>,
        numbers: (Option<i64>, Option<i64>),
    ) -> String {
        self.n += 1;
        let n = self.n;
        let id = format!("itm_{n:08}");
        // Added over about four years, a minute apart, in the order built.
        let added = 1_600_000_000_000 + n * 60_000;
        sqlx::query(
            "INSERT INTO items (id, library_id, kind, parent_id, title, sort_title, year,
                 season_number, episode_number, rating_min_age, match_source,
                 match_confidence_pct, created_at_ms, updated_at_ms, added_at_ms)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'nfo', 90, $11, $11, $11)",
        )
        .bind(id.as_str())
        .bind(library.0.as_str())
        .bind(kind)
        .bind(parent)
        .bind(title)
        .bind(mp_db::sort_title_of(title))
        .bind(year)
        .bind(numbers.0)
        .bind(numbers.1)
        .bind(age)
        .bind(added)
        .execute(&mut *self.tx)
        .await
        .unwrap();
        if kind == "movie" || kind == "episode" {
            let folder = if library.0 == self.folder.0 {
                &self.folder.1
            } else {
                &library.1
            };
            sqlx::query(
                "INSERT INTO media_files (id, library_id, folder_id, relative_path, size_bytes,
                     modified_at_ms, probe_status, duration_ms, last_seen_scan, probed_at_ms,
                     item_id)
                 VALUES ($1, $2, $3, $4, 1, 1, 'ok', $5, 's', 1, $6)",
            )
            .bind(format!("file_{n:08}"))
            .bind(library.0.as_str())
            .bind(folder.as_str())
            .bind(format!("{n}.mkv"))
            .bind(if kind == "movie" {
                6_600_000_i64
            } else {
                2_700_000
            })
            .bind(id.as_str())
            .execute(&mut *self.tx)
            .await
            .unwrap();
        }
        id
    }
}

async fn library(db: &Db, name: &str, kind: &str) -> (String, String) {
    let lib = db
        .create_library(NewLibrary {
            name: name.into(),
            content_type: kind.into(),
            folders: vec![NewFolder {
                path: format!("/media/{name}"),
                detected_content_type: kind.into(),
                detected_confidence_pct: 90,
                is_mixed: false,
            }],
        })
        .await
        .unwrap();
    let folder = db.library_folders(&lib.id).await.unwrap()[0].id.clone();
    (lib.id, folder)
}

/// A film the ceiling allows, or any film with no ceiling.
struct Film {
    id: String,
    age: Option<i64>,
}

struct Show {
    age: Option<i64>,
    /// Episodes in order, season by season.
    episodes: Vec<String>,
}

fn allows(ceiling: Option<i64>, age: Option<i64>) -> bool {
    match ceiling {
        None => true,
        Some(max) => age.is_some_and(|a| a <= max),
    }
}

/// Writes one profile's history: `seen` films watched, `in_progress` films part played, and
/// `shows` shows watched some way in, all within its ceiling.
#[allow(clippy::too_many_arguments)]
async fn history(
    db: &Db,
    rng: &mut Rng,
    profile: i64,
    ceiling: Option<i64>,
    films: &[Film],
    shows: &[Show],
    seen: usize,
    in_progress: usize,
    part_watched: usize,
) {
    let films: Vec<&Film> = films.iter().filter(|f| allows(ceiling, f.age)).collect();
    let shows: Vec<&Show> = shows.iter().filter(|s| allows(ceiling, s.age)).collect();
    let mut write = db.sync_write(profile).await.unwrap();
    let mut clock = 1_700_000_000_000_i64;
    for _ in 0..seen {
        clock += 3_600_000;
        let film = films[rng.below(films.len())];
        let state = WatchState {
            position_secs: 0,
            is_watched: 1,
            in_continue: 0,
            plays: 1,
            last_progress_ms: None,
            last_activity_ms: clock,
        };
        write.put_watch_state(&film.id, &state).await.unwrap();
    }
    for _ in 0..part_watched {
        let show = shows[rng.below(shows.len())];
        let upto = 1 + rng.below(show.episodes.len());
        for episode in &show.episodes[..upto] {
            clock += 2_700_000;
            let state = WatchState {
                position_secs: 0,
                is_watched: 1,
                in_continue: 0,
                plays: 1,
                last_progress_ms: None,
                last_activity_ms: clock,
            };
            write.put_watch_state(episode, &state).await.unwrap();
        }
    }
    for _ in 0..in_progress {
        clock += 1_800_000;
        let film = films[rng.below(films.len())];
        let state = WatchState {
            position_secs: 300 + rng.below(5_000) as i64,
            is_watched: 0,
            in_continue: 1,
            plays: 0,
            last_progress_ms: Some(clock),
            last_activity_ms: clock,
        };
        write.put_watch_state(&film.id, &state).await.unwrap();
    }
    write.commit().await.unwrap();
}

async fn open_database(dir: &tempfile::TempDir) -> (Db, &'static str) {
    if let Ok(url) = std::env::var("MP_TEST_POSTGRES_URL") {
        let name = url.rsplit('/').next().unwrap_or_default();
        assert!(
            name.contains("test"),
            "refusing to wipe a database not named for tests"
        );
        let db = Db::connect(&url, 4).await.unwrap();
        for sql in ["DROP SCHEMA public CASCADE", "CREATE SCHEMA public"] {
            sqlx::query(sql).execute(db.pool()).await.unwrap();
        }
        return (db, "Postgres");
    }
    // `MP_BENCH_SQLITE_PATH` keeps the database there afterwards, to look at query plans.
    let path = std::env::var_os("MP_BENCH_SQLITE_PATH")
        .map_or_else(|| dir.path().join("speed.db"), std::path::PathBuf::from);
    let _ = std::fs::remove_file(&path);
    (
        Db::connect(&mp_db::sqlite_url(&path), 4).await.unwrap(),
        "SQLite",
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "builds a 50,000-item library; run with --ignored in release"]
async fn search_and_home_meet_their_targets_on_50000_items() {
    let dir = tempfile::tempdir().unwrap();
    let (db, engine) = open_database(&dir).await;
    db.migrate().await.unwrap();
    let films_lib = library(&db, "Films", "movies").await;
    let shows_lib = library(&db, "Shows", "shows").await;

    let owner = db
        .create_user(
            NewUser {
                username: "owner".into(),
                display_name: "Owner".into(),
                role: "owner".into(),
                password_hash: None,
                parent_user_id: None,
            },
            NewProfile {
                name: "Heavy".into(),
                all_libraries: true,
                ..NewProfile::default()
            },
            None,
        )
        .await
        .unwrap();
    let profile = async |name: &str, ceiling: Option<i64>, child: bool| {
        db.create_profile(
            &owner.user.id,
            NewProfile {
                name: name.into(),
                is_child: child,
                rating_ceiling_age: ceiling,
                all_libraries: !child,
            },
        )
        .await
        .unwrap()
    };
    let light = profile("Light", None, false).await;
    let teen = profile("Teen", Some(13), false).await;
    let child = profile("Child", Some(7), true).await;
    db.set_library_access(
        &child.id,
        false,
        &[films_lib.0.clone(), shows_lib.0.clone()],
    )
    .await
    .unwrap();

    let mut rng = Rng(0x5EED_2026_1108_0050);
    let started = Instant::now();
    let tx = db.pool().begin().await.unwrap();
    let mut seed = Seeder {
        tx,
        folder: films_lib.clone(),
        n: 0,
    };
    let mut titles: Vec<String> = Vec::new();
    let mut shows = Vec::new();
    for _ in 0..SHOWS {
        let t = title(&mut rng);
        let age = rating(&mut rng);
        let year = 1990 + rng.below(36) as i64;
        let show_id = seed
            .item(&shows_lib, "show", None, &t, Some(year), age, (None, None))
            .await;
        titles.push(t);
        let mut episodes = Vec::new();
        for s in 1..=(1 + rng.below(5)) as i64 {
            let season = seed
                .item(
                    &shows_lib,
                    "season",
                    Some(&show_id),
                    &format!("Season {s}"),
                    None,
                    None,
                    (Some(s), None),
                )
                .await;
            for e in 1..=(6 + rng.below(11)) as i64 {
                let et = episode_title(&mut rng);
                let id = seed
                    .item(
                        &shows_lib,
                        "episode",
                        Some(&season),
                        &et,
                        None,
                        None,
                        (Some(s), Some(e)),
                    )
                    .await;
                episodes.push(id);
                if rng.chance(5) {
                    titles.push(et);
                }
            }
        }
        shows.push(Show { age, episodes });
    }
    assert!(
        (seed.n as usize) < ITEMS,
        "the shows alone came to {}",
        seed.n
    );
    let mut films = Vec::new();
    while (seed.n as usize) < ITEMS {
        let t = title(&mut rng);
        let age = rating(&mut rng);
        let year = 1930 + rng.below(96) as i64;
        let id = seed
            .item(&films_lib, "movie", None, &t, Some(year), age, (None, None))
            .await;
        titles.push(t);
        films.push(Film { id, age });
    }
    seed.tx.commit().await.unwrap();
    let built = started.elapsed();
    eprintln!("{engine}: items stored in {built:.1?}");
    let indexing = Instant::now();
    let indexed = db.index_unsearchable_items().await.unwrap();
    let indexing = indexing.elapsed();
    eprintln!("{engine}: search documents written in {indexing:.1?}");
    let items: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM items")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(items, ITEMS as i64);
    let episode_count: usize = shows.iter().map(|s| s.episodes.len()).sum();

    let histories = Instant::now();
    let heavy_id = owner.profile.sync_id;
    history(
        &db, &mut rng, heavy_id, None, &films, &shows, 2_000, 40, 150,
    )
    .await;
    history(
        &db,
        &mut rng,
        light.sync_id,
        None,
        &films,
        &shows,
        200,
        10,
        20,
    )
    .await;
    history(
        &db,
        &mut rng,
        teen.sync_id,
        Some(13),
        &films,
        &shows,
        300,
        15,
        40,
    )
    .await;
    history(
        &db,
        &mut rng,
        child.sync_id,
        Some(7),
        &films,
        &shows,
        150,
        10,
        30,
    )
    .await;
    let histories = histories.elapsed();
    eprintln!("{engine}: histories written in {histories:.1?}");
    let watch_rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM watch_states")
        .fetch_one(db.pool())
        .await
        .unwrap();

    let adult = ContentFilter::from(LibraryFilter::All);
    let teen_filter = ContentFilter {
        libraries: LibraryFilter::All,
        max_age: Some(13),
    };
    let child_filter = ContentFilter {
        libraries: LibraryFilter::GrantedTo(&child.id),
        max_age: Some(7),
    };
    let searchers = [adult, teen_filter, child_filter];
    let homes = [
        (heavy_id, adult),
        (light.sync_id, adult),
        (teen.sync_id, teen_filter),
        (child.sync_id, child_filter),
    ];

    eprintln!(
        "{engine}: {items} items ({} films, {SHOWS} shows, {episode_count} episodes) built in \
         {built:.1?}; {indexed} search documents in {indexing:.1?}; {watch_rows} watch states \
         for 4 profiles in {histories:.1?}",
        films.len()
    );

    let runs = std::env::var("MP_BENCH_RUNS")
        .ok()
        .and_then(|r| r.parse().ok())
        .unwrap_or(RUNS);
    // Three searches per kind of typing, made up front so each set asks the same things each run.
    let mut exact = Vec::new();
    let mut typo = Vec::new();
    let mut part = Vec::new();
    while typo.len() < WARM_UP + runs {
        let pick = rng.below(titles.len());
        let words = typed(&mut rng, &titles[pick]);
        let Some(wrong) = with_typo(&mut rng, &words) else {
            continue;
        };
        part.push(part_typed(&words).join(" "));
        exact.push(words.join(" "));
        typo.push(wrong.join(" "));
    }

    let mut search_p95 = Vec::new();
    for (name, texts) in [
        ("search, as typed", &exact),
        ("search, one typo", &typo),
        ("search, last word part typed", &part),
    ] {
        let mut times = Vec::new();
        let mut slowest: Vec<(Duration, &str, usize)> = Vec::new();
        let mut found = 0;
        let mut empty = 0;
        for (run, text) in texts.iter().enumerate() {
            let query = SearchQuery::parse(text).unwrap();
            let filter = searchers[run % searchers.len()];
            let t = Instant::now();
            let mut here = 0;
            for kind in [SearchKind::Movie, SearchKind::Show, SearchKind::Episode] {
                here += db.search_items(&query, kind, filter).await.unwrap().len();
            }
            let took = t.elapsed();
            if run >= WARM_UP {
                times.push(took);
                slowest.push((took, text, run % searchers.len()));
                found += here;
                empty += usize::from(here == 0);
            }
        }
        let extra = format!("{found} results, {empty} searches found nothing");
        search_p95.push((name, show(name, times, &extra)));
        slowest.sort_by_key(|s| std::cmp::Reverse(s.0));
        for (took, text, who) in slowest.iter().take(3) {
            let who = ["adult", "teen", "child"][*who];
            eprintln!("    slowest: {took:.2?} for {text:?} as the {who}");
        }
    }

    let mut all_times = Vec::new();
    let mut by_profile: [Vec<Duration>; 4] = Default::default();
    let mut by_rail: [Vec<Duration>; 3] = Default::default();
    let mut offered = 0;
    for run in 0..(WARM_UP + runs) * homes.len() {
        let who = run % homes.len();
        let (profile, filter) = homes[who];
        let t = Instant::now();
        let mut here = db
            .continue_watching(profile, filter, PER_RAIL)
            .await
            .unwrap()
            .len();
        let after_continue = t.elapsed();
        here += db.next_up(profile, filter, PER_RAIL).await.unwrap().len();
        let after_next_up = t.elapsed();
        here += db.recently_added(filter, PER_RAIL).await.unwrap().len();
        let took = t.elapsed();
        if run >= WARM_UP * homes.len() {
            all_times.push(took);
            by_profile[who].push(took);
            by_rail[0].push(after_continue);
            by_rail[1].push(after_next_up - after_continue);
            by_rail[2].push(took - after_next_up);
            offered += here;
        }
    }
    let home_p95 = show(
        "home, 3 rails, each of 4 profiles",
        all_times,
        &format!("{offered} items offered"),
    );
    let mut profile_p95 = Vec::new();
    for (name, times) in [
        "heavy adult",
        "light adult",
        "teen (ceiling 13)",
        "child (ceiling 7)",
    ]
    .iter()
    .zip(by_profile)
    {
        profile_p95.push((*name, show(&format!("  home, the {name}"), times, "")));
    }
    for (name, times) in ["continue watching", "next up", "recently added"]
        .iter()
        .zip(by_rail)
    {
        show(&format!("  rail: {name}"), times, "");
    }

    for (name, p95) in search_p95 {
        assert!(p95 < SEARCH_TARGET, "{name}: p95 {p95:?}");
    }
    assert!(home_p95 < HOME_TARGET, "home p95 {home_p95:?}");
    for (name, p95) in profile_p95 {
        assert!(p95 < HOME_TARGET, "the {name}'s home p95 {p95:?}");
    }
    db.close().await;
}

#[test]
fn a_typo_changes_exactly_one_letter_of_one_long_word() {
    let mut rng = Rng(7);
    for _ in 0..500 {
        let words = vec!["silent".to_string(), "sea".to_string()];
        let wrong = with_typo(&mut rng, &words).unwrap();
        assert_eq!(wrong[1], "sea", "a word under four letters is left alone");
        assert_ne!(wrong[0], "silent");
        assert!(wrong[0].starts_with('s'));
        let len = wrong[0].chars().count();
        assert!((5..=7).contains(&len), "{wrong:?}");
    }
    assert!(with_typo(&mut rng, &["sea".to_string()]).is_none());
    assert_eq!(
        part_typed(&["iron".into(), "harbor".into()]),
        vec!["iron", "har"]
    );
}
