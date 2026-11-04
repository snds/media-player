//! SRV-001 spike: scan a large library into SQLite with a bounded ffprobe pool,
//! then measure the home-screen queries. Throwaway code. Nothing here is product code.

use rusqlite::{params, Connection};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

const SCHEMA: &str = "
PRAGMA journal_mode=WAL;
PRAGMA synchronous=NORMAL;
CREATE TABLE IF NOT EXISTS items(
  id INTEGER PRIMARY KEY, kind TEXT NOT NULL CHECK(kind IN ('movie','episode')),
  title TEXT NOT NULL, year INTEGER, show TEXT, season INTEGER, episode INTEGER,
  added_at INTEGER NOT NULL, duration_ms INTEGER) STRICT;
CREATE TABLE IF NOT EXISTS files(
  id INTEGER PRIMARY KEY, item_id INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
  path TEXT NOT NULL UNIQUE, size INTEGER NOT NULL, mtime INTEGER NOT NULL,
  container TEXT, probed_at INTEGER, probe_error TEXT) STRICT;
CREATE TABLE IF NOT EXISTS streams(
  file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE, idx INTEGER NOT NULL,
  kind TEXT NOT NULL, codec TEXT, width INTEGER, height INTEGER, transfer TEXT,
  channels INTEGER, lang TEXT, PRIMARY KEY(file_id, idx)) STRICT, WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS user_state(
  user_id INTEGER NOT NULL, item_id INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
  position_ms INTEGER NOT NULL, watched INTEGER NOT NULL, last_played_at INTEGER NOT NULL,
  PRIMARY KEY(user_id, item_id)) STRICT, WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS items_kind_added ON items(kind, added_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS items_show_order ON items(show, season, episode) WHERE kind='episode';
CREATE INDEX IF NOT EXISTS state_recent ON user_state(user_id, last_played_at DESC);
CREATE INDEX IF NOT EXISTS files_item ON files(item_id);
";

fn is_media(p: &Path) -> bool {
    matches!(
        p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(),
        Some("mkv" | "mp4" | "m4v" | "mov" | "ts" | "webm" | "avi")
    )
}

/// Runs ffprobe with a hard time limit. One bad file must never stall the pool.
fn probe(ffprobe: &str, path: &Path, limit: Duration) -> Result<Value, String> {
    let mut child = Command::new(ffprobe)
        .args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams"])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut out = child.stdout.take().unwrap();
    let mut err = child.stderr.take().unwrap();
    let reader = thread::spawn(move || {
        let (mut o, mut e) = (Vec::new(), String::new());
        let _ = out.read_to_end(&mut o);
        let _ = err.read_to_string(&mut e);
        (o, e)
    });
    let start = Instant::now();
    loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => {
                let (o, e) = reader.join().unwrap();
                if !status.success() {
                    return Err(e.lines().next().unwrap_or("ffprobe failed").to_string());
                }
                return serde_json::from_slice(&o).map_err(|e| e.to_string());
            }
            None if start.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("timed out".into());
            }
            None => thread::sleep(Duration::from_millis(1)),
        }
    }
}

struct Parsed {
    kind: &'static str,
    title: String,
    year: Option<i64>,
    show: Option<String>,
    season: Option<i64>,
    episode: Option<i64>,
}

/// Just enough naming logic for the spike: `Title (Year).ext` and `Show S01E02.ext`.
fn parse_name(path: &Path) -> Parsed {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
    if let Some(i) = stem.rfind(" S") {
        let tail = &stem[i + 2..];
        if let Some((s, e)) = tail.split_once('E') {
            if let (Ok(s), Ok(e)) = (s.parse::<i64>(), e.parse::<i64>()) {
                return Parsed {
                    kind: "episode",
                    title: stem.clone(),
                    year: None,
                    show: Some(stem[..i].to_string()),
                    season: Some(s),
                    episode: Some(e),
                };
            }
        }
    }
    let (title, year) = match stem.rfind(" (") {
        Some(i) => (stem[..i].to_string(), stem[i + 2..].trim_end_matches(')').parse().ok()),
        None => (stem.clone(), None),
    };
    Parsed { kind: "movie", title, year, show: None, season: None, episode: None }
}

fn str_field(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(|x| x.as_str()).map(str::to_string)
}

struct Probed {
    path: PathBuf,
    size: i64,
    mtime: i64,
    result: Result<Value, String>,
}

fn write_batch(db: &mut Connection, batch: &[Probed], now: i64) -> rusqlite::Result<()> {
    let tx = db.transaction()?;
    for p in batch {
        let n = parse_name(&p.path);
        let duration = p.result.as_ref().ok().and_then(|v| {
            v["format"]["duration"].as_str().and_then(|d| d.parse::<f64>().ok()).map(|d| (d * 1000.0) as i64)
        });
        tx.execute(
            "INSERT INTO items(kind,title,year,show,season,episode,added_at,duration_ms) VALUES(?,?,?,?,?,?,?,?)",
            params![n.kind, n.title, n.year, n.show, n.season, n.episode, now, duration],
        )?;
        let item = tx.last_insert_rowid();
        let (container, error) = match &p.result {
            Ok(v) => (v["format"].get("format_name").and_then(|x| x.as_str()).map(str::to_string), None),
            Err(e) => (None, Some(e.clone())),
        };
        tx.execute(
            "INSERT INTO files(item_id,path,size,mtime,container,probed_at,probe_error) VALUES(?,?,?,?,?,?,?)",
            params![item, p.path.to_string_lossy(), p.size, p.mtime, container, now, error],
        )?;
        let file = tx.last_insert_rowid();
        if let Ok(v) = &p.result {
            for (i, s) in v["streams"].as_array().map(|a| a.as_slice()).unwrap_or(&[]).iter().enumerate() {
                tx.execute(
                    "INSERT INTO streams(file_id,idx,kind,codec,width,height,transfer,channels,lang) VALUES(?,?,?,?,?,?,?,?,?)",
                    params![
                        file, i as i64, str_field(s, "codec_type").unwrap_or_default(), str_field(s, "codec_name"),
                        s.get("width").and_then(|x| x.as_i64()), s.get("height").and_then(|x| x.as_i64()),
                        str_field(s, "color_transfer"), s.get("channels").and_then(|x| x.as_i64()),
                        s["tags"].get("language").and_then(|x| x.as_str()),
                    ],
                )?;
            }
        }
    }
    tx.commit()
}

const HOME: [&str; 4] = [
    // Continue watching.
    "SELECT i.id,i.title,s.position_ms FROM user_state s JOIN items i ON i.id=s.item_id
     WHERE s.user_id=?1 AND s.watched=0 AND s.position_ms>0 ORDER BY s.last_played_at DESC LIMIT 20",
    // Recently added movies, with the fields a poster row needs.
    "SELECT i.id,i.title,i.year,(SELECT height FROM streams st JOIN files f ON f.id=st.file_id
       WHERE f.item_id=i.id AND st.kind='video' LIMIT 1), ?1
     FROM items i WHERE i.kind='movie' ORDER BY i.added_at DESC, i.id DESC LIMIT 20",
    // Recently added episodes.
    "SELECT i.id,i.show,i.season,i.episode,?1 FROM items i WHERE i.kind='episode' ORDER BY i.added_at DESC, i.id DESC LIMIT 20",
    // Next up: the first unwatched episode after the last one played, per recent show.
    "WITH recent AS (
       SELECT i.show AS show, MAX(s.last_played_at) AS at FROM user_state s JOIN items i ON i.id=s.item_id
       WHERE s.user_id=?1 AND i.kind='episode' GROUP BY i.show ORDER BY at DESC LIMIT 20)
     SELECT r.show,(SELECT e.id FROM items e LEFT JOIN user_state u ON u.item_id=e.id AND u.user_id=?1
        WHERE e.kind='episode' AND e.show=r.show AND COALESCE(u.watched,0)=0
        ORDER BY e.season,e.episode LIMIT 1) FROM recent r",
];

fn run_home(db: &Connection, user: i64) -> rusqlite::Result<usize> {
    let mut rows = 0;
    for sql in HOME {
        let mut st = db.prepare_cached(sql)?;
        let mut r = st.query(params![user])?;
        while r.next()?.is_some() {
            rows += 1;
        }
    }
    Ok(rows)
}

fn percentile(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if v.is_empty() {
        return 0.0;
    }
    v[((v.len() - 1) as f64 * p) as usize]
}

fn scan(root: &str, db_path: &str, workers: usize, ffprobe: &str) -> rusqlite::Result<()> {
    let mut db = Connection::open(db_path)?;
    db.execute_batch(SCHEMA)?;
    let known: HashMap<String, (i64, i64)> = {
        let mut st = db.prepare("SELECT path,size,mtime FROM files")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?))))?;
        rows.collect::<Result<_, _>>()?
    };
    let start = Instant::now();
    let mut todo = Vec::new();
    let mut seen = 0u64;
    for e in walkdir::WalkDir::new(root).into_iter().filter_map(Result::ok) {
        if !e.file_type().is_file() || !is_media(e.path()) {
            continue;
        }
        seen += 1;
        let Ok(m) = e.metadata() else { continue };
        let size = m.len() as i64;
        let mtime = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
        if known.get(e.path().to_string_lossy().as_ref()) != Some(&(size, mtime)) {
            todo.push((e.into_path(), size, mtime));
        }
    }
    println!("walk: {seen} media files, {} to probe, {:.1}s", todo.len(), start.elapsed().as_secs_f64());

    let total = todo.len();
    let queue = Arc::new(Mutex::new(todo));
    let (tx, rx) = mpsc::sync_channel::<Probed>(workers * 8); // Bounded: probes wait if the writer lags.
    let mut handles = Vec::new();
    for _ in 0..workers {
        let (queue, tx, ffprobe) = (queue.clone(), tx.clone(), ffprobe.to_string());
        handles.push(thread::spawn(move || loop {
            let Some((path, size, mtime)) = queue.lock().unwrap().pop() else { return };
            let result = probe(&ffprobe, &path, Duration::from_secs(30));
            if tx.send(Probed { path, size, mtime, result }).is_err() {
                return;
            }
        }));
    }
    drop(tx);

    // Home queries keep running while the scan writes, as they would for a real viewer.
    let stop = Arc::new(AtomicBool::new(false));
    let live = {
        let (stop, path) = (stop.clone(), db_path.to_string());
        thread::spawn(move || {
            let db = Connection::open(path).unwrap();
            let mut t = Vec::new();
            while !stop.load(Ordering::Relaxed) {
                let s = Instant::now();
                if run_home(&db, 1).is_ok() {
                    t.push(s.elapsed().as_secs_f64() * 1000.0);
                }
                thread::sleep(Duration::from_millis(100));
            }
            t
        })
    };

    let now = std::time::SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
    let (mut done, mut errors) = (0u64, 0u64);
    let mut batch = Vec::with_capacity(500);
    let mut last_report = Instant::now();
    for p in rx {
        errors += p.result.is_err() as u64;
        batch.push(p);
        if batch.len() >= 500 {
            write_batch(&mut db, &batch, now)?;
            done += batch.len() as u64;
            batch.clear();
            if last_report.elapsed() > Duration::from_secs(60) {
                println!("  {done}/{total} after {:.0}s", start.elapsed().as_secs_f64());
                last_report = Instant::now();
            }
        }
    }
    write_batch(&mut db, &batch, now)?;
    done += batch.len() as u64;
    for h in handles {
        let _ = h.join();
    }
    stop.store(true, Ordering::Relaxed);
    let mut lat = live.join().unwrap();
    let secs = start.elapsed().as_secs_f64();
    println!(
        "scan: {done} probed, {errors} errors, {secs:.1}s total, {:.0} files/s, {workers} workers",
        done as f64 / secs.max(0.001)
    );
    println!("home during scan: {} runs, p50 {:.1} ms, p95 {:.1} ms", lat.len(), percentile(&mut lat, 0.5), percentile(&mut lat, 0.95));
    Ok(())
}

/// Adds viewing history for three users so the home queries have real work to do.
fn seed(db_path: &str) -> rusqlite::Result<()> {
    let mut db = Connection::open(db_path)?;
    let ids: Vec<i64> = {
        let mut st = db.prepare("SELECT id FROM items ORDER BY id")?;
        let r = st.query_map([], |r| r.get(0))?;
        r.collect::<Result<_, _>>()?
    };
    let tx = db.transaction()?;
    tx.execute("DELETE FROM user_state", [])?;
    let mut n = 0;
    for user in 1..=3i64 {
        let mut x = user as u64 * 2_654_435_761;
        for (i, id) in ids.iter().enumerate() {
            x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            if (x >> 60) < 5 { // About a third of the library has history.
                let watched = ((x >> 50) & 3 != 0) as i64;
                tx.execute(
                    "INSERT INTO user_state VALUES(?,?,?,?,?)",
                    params![user, id, if watched == 1 { 0 } else { 600_000 }, watched, i as i64],
                )?;
                n += 1;
            }
        }
    }
    tx.commit()?;
    db.execute_batch("ANALYZE; PRAGMA optimize;")?;
    println!("seed: {n} user_state rows across 3 users");
    Ok(())
}

fn query(db_path: &str, runs: usize) -> rusqlite::Result<()> {
    let db = Connection::open(db_path)?;
    db.set_prepared_statement_cache_capacity(16);
    let mut t = Vec::with_capacity(runs);
    let mut rows = 0;
    for i in 0..runs {
        let s = Instant::now();
        rows = run_home(&db, (i % 3) as i64 + 1)?;
        t.push(s.elapsed().as_secs_f64() * 1000.0);
    }
    let (p50, p95, p99) = (percentile(&mut t, 0.5), percentile(&mut t, 0.95), percentile(&mut t, 0.99));
    println!("home: {runs} runs, {rows} rows per run, p50 {p50:.2} ms, p95 {p95:.2} ms, p99 {p99:.2} ms");
    let count = |sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0));
    println!(
        "db: {} items, {} files, {} streams, {} errors",
        count("SELECT COUNT(*) FROM items")?, count("SELECT COUNT(*) FROM files")?,
        count("SELECT COUNT(*) FROM streams")?, count("SELECT COUNT(*) FROM files WHERE probe_error IS NOT NULL")?
    );
    println!("db size: {} MB", std::fs::metadata(db_path).map_or(0, |m| m.len() / 1_000_000));
    Ok(())
}

/// Clones small templates into a realistic folder layout. APFS clones use almost no disk.
fn fixture(templates: &str, root: &str, count: u64) -> std::io::Result<()> {
    let tpls: Vec<PathBuf> = std::fs::read_dir(templates)?.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| is_media(p)).collect();
    let n = AtomicU64::new(0);
    let movies = count / 5;
    let mut pick = 0usize;
    let mut next_tpl = || { pick += 1; &tpls[pick % tpls.len()] };
    for i in 0..movies {
        let name = format!("Movie {i:05} ({})", 1950 + i % 75);
        let dir = Path::new(root).join("Movies").join(&name);
        std::fs::create_dir_all(&dir)?;
        let t = next_tpl();
        std::fs::copy(t, dir.join(format!("{name}.{}", t.extension().unwrap().to_str().unwrap())))?;
        n.fetch_add(1, Ordering::Relaxed);
    }
    let (mut show, mut season, mut ep) = (0u64, 1u64, 1u64);
    while n.load(Ordering::Relaxed) < count {
        let dir = Path::new(root).join("Shows").join(format!("Show {show:04}")).join(format!("Season {season:02}"));
        std::fs::create_dir_all(&dir)?;
        let t = next_tpl();
        std::fs::copy(t, dir.join(format!("Show {show:04} S{season:02}E{ep:02}.{}", t.extension().unwrap().to_str().unwrap())))?;
        n.fetch_add(1, Ordering::Relaxed);
        ep += 1;
        if ep > 12 {
            ep = 1;
            season += 1;
            if season > 6 {
                season = 1;
                show += 1;
            }
        }
    }
    // Deliberately broken files: they must become errors, not stalls.
    let broken = Path::new(root).join("Movies").join("Broken");
    std::fs::create_dir_all(&broken)?;
    for i in 0..25 {
        std::fs::write(broken.join(format!("Broken {i} (2000).mkv")), b"this is not a video file")?;
    }
    println!("fixture: {} files + 25 broken in {root}", n.load(Ordering::Relaxed));
    Ok(())
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let r = match a.get(1).map(String::as_str) {
        Some("fixture") => fixture(&a[2], &a[3], a[4].parse().unwrap()).map_err(|e| e.to_string()),
        Some("scan") => scan(&a[2], &a[3], a[4].parse().unwrap(), &a[5]).map_err(|e| e.to_string()),
        Some("seed") => seed(&a[2]).map_err(|e| e.to_string()),
        Some("query") => query(&a[2], a[3].parse().unwrap()).map_err(|e| e.to_string()),
        _ => Err("usage: fixture|scan|seed|query".to_string()),
    };
    if let Err(e) = r {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
