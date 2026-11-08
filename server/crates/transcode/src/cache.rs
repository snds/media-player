//! One limit on the disk space every HLS session's segments take together (SRV-078).
//!
//! Each Dolby Vision or plain remux session already keeps its own segments under
//! [`crate::DvSessionConfig::max_disk_bytes`]. This is the limit across all sessions, transcode ones
//! included, so several viewers can't fill the disk between them.
//!
//! **What counts:** every file in a session's folder. Segments, init segments, FFmpeg's playlists, and
//! files still being written (`.tmp` from FFmpeg, `.part` from a remux cutter). Only finished segments
//! (`segNNNNN.m4s`) can be deleted, and a deleted one is made again when a player asks for it: a remux
//! run makes it byte for byte, and a transcode session restarts FFmpeg at it, as for a seek.
//!
//! **What goes first:** segments of sessions nobody has asked anything of for a while, or that have
//! reached the film's end. Then the rest. Within each, the one used longest ago, by when a player last
//! got it, or else when it was written.
//!
//! **What never goes:** for a session still in use, the segment its player asked for last and the ones
//! after it that the session makes ahead (its `ahead_segments`). Nor anything handed to a player in the
//! last few seconds, which it may still be reading.
//!
//! **How the limit holds:**
//!
//! - A remux cutter asks for room before it writes a segment ([`SegmentCache::make_room`]). Room is
//!   made first, and held until the file is written, so two sessions can't both take the same space.
//! - FFmpeg writes a transcode session's segments itself, so those can't be asked about first. The cache
//!   looks every [`CacheLimits::check_every`] and keeps back room for two of the biggest segment seen
//!   for every session that's writing, which covers what FFmpeg can write before the next look.
//! - If every segment left is one a player needs now, the cache can't go lower. It says so in the log
//!   and lets the segment be written, because a player stuck waiting is worse than a disk a little
//!   fuller than asked.
//!
//! The log says how many segments went and how many bytes, and never a path, a session's name or a film.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant, SystemTime};

/// The limit when nothing else is set: 16 GiB. Room for several films' worth of segments ahead of
/// their players, even at a remux's 72 Mbit/s, and small next to a media library's disk.
pub const DEFAULT_MAX_BYTES: u64 = 16 * 1024 * 1024 * 1024;

/// A segment written this recently, or a `.tmp` or `.part` file, means the session is writing.
const RECENTLY_WRITTEN: Duration = Duration::from_secs(1);

/// The cache's settings.
#[derive(Clone, Copy, Debug)]
pub struct CacheLimits {
    /// The most every session's files may take on disk together.
    pub max_bytes: u64,
    /// A session nobody has asked anything of for this long is idle, and its segments go first.
    pub idle_after: Duration,
    /// How often the cache looks, for what FFmpeg wrote on its own.
    pub check_every: Duration,
    /// A segment handed to a player this recently may still be being read, and stays.
    pub recently_served: Duration,
}

impl Default for CacheLimits {
    fn default() -> CacheLimits {
        CacheLimits {
            max_bytes: DEFAULT_MAX_BYTES,
            idle_after: Duration::from_secs(30),
            check_every: Duration::from_millis(250),
            recently_served: Duration::from_secs(10),
        }
    }
}

/// How full the cache is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CacheUsage {
    /// Bytes every session's files take now, as of the latest look.
    pub used_bytes: u64,
    /// The limit.
    pub max_bytes: u64,
    /// Segments deleted to keep to the limit since the server started.
    pub evicted_segments: u64,
    /// Sessions with segments on disk.
    pub sessions: usize,
}

/// What a session's player has had, and what the cache took from it. Each HLS session has one.
#[derive(Debug, Default)]
pub struct SegmentUse {
    served: Mutex<HashMap<u32, Instant>>,
    evicted: Mutex<BTreeSet<u32>>,
}

impl SegmentUse {
    /// A player was given segment `n`.
    pub fn served(&self, n: u32) {
        if let Ok(mut map) = self.served.lock() {
            map.insert(n, Instant::now());
        }
    }

    #[cfg(test)]
    fn served_at(&self, n: u32, at: Instant) {
        self.served.lock().unwrap().insert(n, at);
    }

    fn last_served(&self, n: u32) -> Option<Instant> {
        self.served.lock().ok()?.get(&n).copied()
    }

    fn mark_evicted(&self, n: u32) {
        if let Ok(mut set) = self.evicted.lock() {
            set.insert(n);
        }
    }

    /// The cache deleted segment `n` after it was made, and no run since has started at or before it.
    pub fn was_evicted(&self, n: u32) -> bool {
        self.evicted.lock().is_ok_and(|set| set.contains(&n))
    }

    /// A run starts at `from`, and will make everything from there again.
    pub fn clear_evicted_from(&self, from: u32) {
        if let Ok(mut set) = self.evicted.lock() {
            set.retain(|n| *n < from);
        }
    }
}

/// Where a session's player is, for the cache.
#[derive(Clone, Copy, Debug)]
pub struct MemberView {
    /// The segment the player asked for last.
    pub playhead: u32,
    /// How many segments from there the session makes ahead. Those stay while it's in use.
    pub ahead: u32,
    /// How many segments the film has.
    pub total: u32,
    /// Time since a player last asked for something.
    pub idle: Duration,
    /// Whether the session asks for room before each write, as a remux cutter does. If not, the cache
    /// keeps room back for what it writes between looks.
    pub asks_first: bool,
}

/// A session whose segments the cache looks after.
pub trait CacheMember: Send + Sync {
    /// Its folder.
    fn cache_dir(&self) -> &Path;
    /// Where its player is.
    fn cache_view(&self) -> MemberView;
    /// What its player has had.
    fn segment_use(&self) -> &SegmentUse;
}

/// Room held for one write. Let go when it's dropped, once the file is written.
#[must_use]
pub struct Reservation<'a> {
    cache: &'a SegmentCache,
    bytes: u64,
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        self.cache.pending.fetch_sub(self.bytes, Ordering::SeqCst);
    }
}

/// The limit across every session. One per [`crate::SessionManager`].
pub struct SegmentCache {
    limits: CacheLimits,
    members: Mutex<Vec<Weak<dyn CacheMember>>>,
    /// One look at a time.
    pass: Mutex<()>,
    /// Room held for writes about to happen.
    pending: AtomicU64,
    /// The biggest segment seen, for the room kept back for FFmpeg.
    biggest: AtomicU64,
    used: AtomicU64,
    sessions: AtomicU64,
    evicted: AtomicU64,
    watching: AtomicBool,
}

struct Candidate {
    member: usize,
    n: u32,
    bytes: u64,
    /// Idle or finished sessions first.
    later: bool,
    last_used: SystemTime,
}

impl SegmentCache {
    /// A cache with these settings. Nothing is watched until a session joins.
    pub fn new(limits: CacheLimits) -> Arc<SegmentCache> {
        Arc::new(SegmentCache {
            limits,
            members: Mutex::new(Vec::new()),
            pass: Mutex::new(()),
            pending: AtomicU64::new(0),
            biggest: AtomicU64::new(0),
            used: AtomicU64::new(0),
            sessions: AtomicU64::new(0),
            evicted: AtomicU64::new(0),
            watching: AtomicBool::new(false),
        })
    }

    /// Its settings.
    pub fn limits(&self) -> CacheLimits {
        self.limits
    }

    /// Adds a session. The first one starts the regular look, if there's a Tokio runtime to run it on.
    pub fn join(self: &Arc<Self>, member: Weak<dyn CacheMember>) {
        if let Ok(mut members) = self.members.lock() {
            members.push(member);
        }
        if !self.watching.swap(true, Ordering::SeqCst) {
            match tokio::runtime::Handle::try_current() {
                Ok(handle) => {
                    handle.spawn(watch(Arc::downgrade(self)));
                }
                Err(_) => self.watching.store(false, Ordering::SeqCst),
            }
        }
    }

    /// How full it is, as of the latest look.
    pub fn usage(&self) -> CacheUsage {
        CacheUsage {
            used_bytes: self.used.load(Ordering::SeqCst),
            max_bytes: self.limits.max_bytes,
            evicted_segments: self.evicted.load(Ordering::SeqCst),
            sessions: self.sessions.load(Ordering::SeqCst) as usize,
        }
    }

    /// Looks now, and deletes what it must to keep to the limit.
    pub fn enforce(&self) -> CacheUsage {
        self.trim(0);
        self.usage()
    }

    /// Makes room for a file of `bytes` about to be written, and holds it until the reservation is
    /// dropped. If there's no room to be had, it says so in the log, and the write goes ahead.
    pub fn make_room(&self, bytes: u64) -> Reservation<'_> {
        self.trim(bytes);
        Reservation { cache: self, bytes }
    }

    fn live_members(&self) -> Vec<Arc<dyn CacheMember>> {
        let Ok(mut members) = self.members.lock() else {
            return vec![];
        };
        members.retain(|m| m.strong_count() > 0);
        members.iter().filter_map(Weak::upgrade).collect()
    }

    /// One look. `incoming` is a write about to happen, whose room is added to what's held once found.
    fn trim(&self, incoming: u64) {
        let Ok(_pass) = self.pass.lock() else { return };
        // Room held is read before the folders, never after. A remux writes `segN.m4s.part`, renames
        // it, and only then lets its room go. Read after the folders, a rename in the middle of the
        // look could hide that segment twice over: the folder listing has `.part`, which is gone by
        // the time its size is read, and the room is let go by the time it's read. The look would
        // then count one segment too few and let the next write past the limit. Read first, any room
        // let go after this is still counted, and any let go before it was renamed before the look
        // began, so the look sees the finished file. New room is only taken under `pass`.
        let held = self.pending.load(Ordering::SeqCst);
        let members = self.live_members();
        let now_mono = Instant::now();
        let now = SystemTime::now();
        let mut used = 0u64;
        let mut writers = 0u64;
        let mut candidates = Vec::new();
        let mut present = 0u64;
        for (index, member) in members.iter().enumerate() {
            let Ok(entries) = std::fs::read_dir(member.cache_dir()) else {
                continue;
            };
            present += 1;
            let view = member.cache_view();
            let idle = view.idle > self.limits.idle_after;
            let finished = view.playhead.saturating_add(1) >= view.total;
            let window = view.playhead..view.playhead.saturating_add(view.ahead.max(1));
            let uses = member.segment_use();
            let mut writing = false;
            for entry in entries.filter_map(Result::ok) {
                let Ok(meta) = entry.metadata() else { continue };
                if !meta.is_file() {
                    continue;
                }
                let bytes = meta.len();
                used += bytes;
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.ends_with(".tmp") || name.ends_with(".part") {
                    writing = true;
                    continue;
                }
                let Some(n) = segment_number(&name) else {
                    continue;
                };
                self.biggest.fetch_max(bytes, Ordering::SeqCst);
                let written = meta.modified().unwrap_or(now);
                if now.duration_since(written).unwrap_or_default() < RECENTLY_WRITTEN {
                    writing = true;
                }
                let served = uses.last_served(n);
                if served.is_some_and(|t| now_mono.duration_since(t) < self.limits.recently_served)
                {
                    continue;
                }
                if !idle && window.contains(&n) {
                    continue;
                }
                let last_used = served
                    .and_then(|t| now.checked_sub(now_mono.duration_since(t)))
                    .map_or(written, |s| s.max(written));
                candidates.push(Candidate {
                    member: index,
                    n,
                    bytes,
                    later: !(idle || finished),
                    last_used,
                });
            }
            if writing && !view.asks_first {
                writers += 1;
            }
        }
        let kept_back = writers * 2 * self.biggest.load(Ordering::SeqCst);
        let limit = self.limits.max_bytes;
        let mut evicted = 0u64;
        let mut freed = 0u64;
        if used + held + kept_back + incoming > limit {
            candidates.sort_by_key(|c| (c.later, c.last_used));
            for c in candidates {
                if used + held + kept_back + incoming <= limit {
                    break;
                }
                let member = &members[c.member];
                let path = segment_path(member.cache_dir(), c.n);
                // On Windows a file a player has open can't go. It stays, and the next one goes.
                if std::fs::remove_file(&path).is_ok() {
                    member.segment_use().mark_evicted(c.n);
                    used -= c.bytes.min(used);
                    freed += c.bytes;
                    evicted += 1;
                }
            }
        }
        if incoming > 0 {
            self.pending.fetch_add(incoming, Ordering::SeqCst);
        }
        self.used.store(used, Ordering::SeqCst);
        self.sessions.store(present, Ordering::SeqCst);
        if evicted > 0 {
            self.evicted.fetch_add(evicted, Ordering::SeqCst);
            tracing::info!(
                evicted,
                freed_bytes = freed,
                used_bytes = used,
                max_bytes = limit,
                "deleted cached segments to keep to the cache's limit"
            );
        }
        if used + held + incoming > limit {
            tracing::warn!(
                used_bytes = used,
                max_bytes = limit,
                "the segment cache is over its limit, because every segment left is one a player needs now"
            );
        }
    }
}

/// Looks every [`CacheLimits::check_every`] until the cache is gone.
async fn watch(cache: Weak<SegmentCache>) {
    loop {
        let every = match cache.upgrade() {
            Some(c) => c.limits.check_every,
            None => return,
        };
        tokio::time::sleep(every).await;
        let Some(c) = cache.upgrade() else { return };
        let _ = tokio::task::spawn_blocking(move || c.trim(0)).await;
    }
}

/// `seg00012.m4s` is 12. Anything else isn't a segment.
fn segment_number(name: &str) -> Option<u32> {
    let digits = name.strip_prefix("seg")?.strip_suffix(".m4s")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

fn segment_path(dir: &Path, n: u32) -> PathBuf {
    dir.join(format!("seg{n:05}.m4s"))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        dir: PathBuf,
        view: Mutex<MemberView>,
        uses: SegmentUse,
        /// Runs once, the next time the cache looks at this session: something else happening
        /// in the middle of a look.
        meanwhile: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    }

    impl CacheMember for Fake {
        fn cache_dir(&self) -> &Path {
            &self.dir
        }
        fn cache_view(&self) -> MemberView {
            if let Some(then) = self.meanwhile.lock().unwrap().take() {
                then();
            }
            *self.view.lock().unwrap()
        }
        fn segment_use(&self) -> &SegmentUse {
            &self.uses
        }
    }

    fn fake(root: &Path, name: &str, playhead: u32, idle: Duration) -> Arc<Fake> {
        let dir = root.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        Arc::new(Fake {
            dir,
            view: Mutex::new(MemberView {
                playhead,
                ahead: 2,
                total: 100,
                idle,
                asks_first: true,
            }),
            uses: SegmentUse::default(),
            meanwhile: Mutex::new(None),
        })
    }

    /// Writes segments `ns` of 100 bytes, oldest first, a second apart on the clock.
    fn write(member: &Fake, ns: &[u32], base: SystemTime) {
        for (i, n) in ns.iter().enumerate() {
            let path = segment_path(&member.dir, *n);
            std::fs::write(&path, [0u8; 100]).unwrap();
            let file = std::fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(base + Duration::from_secs(i as u64))
                .unwrap();
        }
    }

    fn present(member: &Fake) -> Vec<u32> {
        let mut found: Vec<u32> = std::fs::read_dir(&member.dir)
            .unwrap()
            .filter_map(|e| segment_number(&e.unwrap().file_name().to_string_lossy()))
            .collect();
        found.sort();
        found
    }

    fn cache(max_bytes: u64) -> Arc<SegmentCache> {
        SegmentCache::new(CacheLimits {
            max_bytes,
            ..CacheLimits::default()
        })
    }

    fn join(cache: &Arc<SegmentCache>, member: &Arc<Fake>) {
        let weak: Weak<dyn CacheMember> = Arc::downgrade(&(member.clone() as Arc<dyn CacheMember>));
        cache.join(weak);
    }

    fn long_ago() -> SystemTime {
        SystemTime::now() - Duration::from_secs(3600)
    }

    #[test]
    fn only_segment_files_are_segments() {
        assert_eq!(segment_number("seg00012.m4s"), Some(12));
        assert_eq!(segment_number("seg00012.m4s.tmp"), None);
        assert_eq!(segment_number("seg.m4s"), None);
        assert_eq!(segment_number("seg-1.m4s"), None);
        assert_eq!(segment_number("init.mp4"), None);
    }

    #[test]
    fn under_the_limit_nothing_goes() {
        let root = tempfile::tempdir().unwrap();
        let a = fake(root.path(), "a", 0, Duration::ZERO);
        write(&a, &[0, 1, 2, 3, 4], long_ago());
        let cache = cache(500);
        join(&cache, &a);
        let usage = cache.enforce();
        assert_eq!(usage.used_bytes, 500);
        assert_eq!(usage.evicted_segments, 0);
        assert_eq!(present(&a), vec![0, 1, 2, 3, 4]);
    }

    /// An idle session's segments go before an active one's, even when the active one's are older.
    /// Within each, the one used longest ago goes first.
    #[test]
    fn idle_sessions_go_first_and_then_the_least_recently_used() {
        let root = tempfile::tempdir().unwrap();
        let active = fake(root.path(), "active", 10, Duration::ZERO);
        let idle = fake(root.path(), "idle", 10, Duration::from_secs(3600));
        // The active session's old segments were written before the idle one's.
        write(&active, &[0, 1, 2, 10, 11], long_ago());
        write(&idle, &[5, 3, 4], long_ago() + Duration::from_secs(100));
        let cache = cache(600);
        join(&cache, &active);
        join(&cache, &idle);
        let usage = cache.enforce();
        // 800 bytes down to 600: the idle session's two used longest ago, 5 then 3.
        assert_eq!(usage.used_bytes, 600);
        assert_eq!(usage.evicted_segments, 2);
        assert_eq!(present(&idle), vec![4]);
        assert_eq!(present(&active), vec![0, 1, 2, 10, 11]);
        assert!(idle.uses.was_evicted(5) && idle.uses.was_evicted(3));
        // Then the idle one's last, and then the active one's oldest.
        let cache = self::cache(300);
        join(&cache, &active);
        join(&cache, &idle);
        cache.enforce();
        assert_eq!(present(&idle), Vec::<u32>::new());
        assert_eq!(present(&active), vec![2, 10, 11]);
    }

    /// A segment a player was given a moment ago may still be being read, so it stays.
    #[test]
    fn a_segment_a_player_just_had_stays() {
        let root = tempfile::tempdir().unwrap();
        let a = fake(root.path(), "a", 50, Duration::ZERO);
        write(&a, &[0, 1, 2], long_ago());
        a.uses.served(0);
        // With no room at all, being the newest wouldn't save it. Only having just been served does.
        let cache = cache(0);
        join(&cache, &a);
        cache.enforce();
        assert_eq!(present(&a), vec![0]);
    }

    /// Being given to a player counts as being used, and later than when it was written.
    #[test]
    fn a_segment_a_player_had_counts_as_used_then() {
        let root = tempfile::tempdir().unwrap();
        let a = fake(root.path(), "a", 50, Duration::ZERO);
        write(&a, &[0, 1, 2], long_ago());
        a.uses
            .served_at(0, Instant::now() - Duration::from_secs(60));
        let cache = cache(200);
        join(&cache, &a);
        cache.enforce();
        assert_eq!(present(&a), vec![0, 2]);
    }

    /// The segment the player asked for, and the ones it makes ahead, stay, even past the limit. A
    /// session that's finished loses its older segments before one that's still playing.
    #[test]
    fn the_playhead_window_never_goes() {
        let root = tempfile::tempdir().unwrap();
        let a = fake(root.path(), "a", 3, Duration::ZERO);
        write(&a, &[0, 1, 2, 3, 4, 5], long_ago());
        let cache = cache(100);
        join(&cache, &a);
        let usage = cache.enforce();
        // 3 and 4 are its window, so 200 bytes is as low as it goes.
        assert_eq!(present(&a), vec![3, 4]);
        assert_eq!(usage.used_bytes, 200);
        assert!(!a.uses.was_evicted(3));
        a.view.lock().unwrap().playhead = 4;
        cache.enforce();
        assert_eq!(present(&a), vec![4]);
    }

    #[test]
    fn a_finished_session_goes_before_one_still_playing() {
        let root = tempfile::tempdir().unwrap();
        let playing = fake(root.path(), "playing", 50, Duration::ZERO);
        let finished = fake(root.path(), "finished", 99, Duration::ZERO);
        write(&playing, &[0, 1], long_ago());
        write(&finished, &[7, 8], long_ago() + Duration::from_secs(100));
        let cache = cache(200);
        join(&cache, &playing);
        join(&cache, &finished);
        cache.enforce();
        assert_eq!(present(&finished), Vec::<u32>::new());
        assert_eq!(present(&playing), vec![0, 1]);
    }

    /// What's being written counts, and can't go, so more of what's finished goes instead. Room held
    /// for a write about to happen counts too, until it's let go.
    #[test]
    fn writes_in_progress_and_held_room_count() {
        let root = tempfile::tempdir().unwrap();
        let a = fake(root.path(), "a", 50, Duration::ZERO);
        write(&a, &[0, 1, 2, 3], long_ago());
        std::fs::write(a.dir.join("seg00050.m4s.tmp"), [0u8; 100]).unwrap();
        let cache = cache(400);
        join(&cache, &a);
        cache.enforce();
        assert_eq!(present(&a), vec![1, 2, 3]);
        {
            let _room = cache.make_room(100);
            assert_eq!(present(&a), vec![2, 3]);
            // Another write while that room is held has to find its own.
            let _more = cache.make_room(100);
            assert_eq!(present(&a), vec![3]);
        }
        assert_eq!(cache.pending.load(Ordering::SeqCst), 0);
    }

    /// A remux finishes a segment, renames it into a folder the look has already read, and lets its
    /// room go, all while the look is reading another folder. The segment must still count: as room
    /// held, since the folder listing missed it. If the look read the room held only after the
    /// folders, it would count the segment nowhere and let the next write go past the limit.
    #[test]
    fn a_segment_finished_in_the_middle_of_a_look_still_counts() {
        let root = tempfile::tempdir().unwrap();
        let writer = fake(root.path(), "writer", 50, Duration::ZERO);
        let other = fake(root.path(), "other", 50, Duration::ZERO);
        write(&other, &[0, 1], long_ago());
        let cache = cache(300);
        join(&cache, &writer);
        join(&cache, &other);
        // The writer holds room for its segment, as `make_room` left it.
        cache.pending.fetch_add(100, Ordering::SeqCst);
        let (held_by, dir) = (cache.clone(), writer.dir.clone());
        *other.meanwhile.lock().unwrap() = Some(Box::new(move || {
            // The writer's folder was read already: the segment lands there, and the room goes.
            std::fs::write(segment_path(&dir, 7), [0u8; 100]).unwrap();
            held_by.pending.fetch_sub(100, Ordering::SeqCst);
        }));
        // Another 100 bytes are coming. With the writer's 100 and the other's 200, one of the other's
        // two must go to stay at 300.
        let _room = cache.make_room(100);
        assert_eq!(
            present(&other),
            vec![1],
            "nothing went, so the disk ends at 400"
        );
        assert_eq!(present(&writer), vec![7]);
    }

    /// FFmpeg writes on its own, so room for two of the biggest segment is kept back for each session
    /// that's writing and doesn't ask first.
    #[test]
    fn room_is_kept_back_for_ffmpeg() {
        let root = tempfile::tempdir().unwrap();
        let a = fake(root.path(), "a", 50, Duration::ZERO);
        a.view.lock().unwrap().asks_first = false;
        write(&a, &[0, 1, 2, 3, 4], long_ago());
        std::fs::write(a.dir.join("seg00050.m4s.tmp"), [0u8; 10]).unwrap();
        let cache = cache(600);
        join(&cache, &a);
        cache.enforce();
        // 510 bytes, and 200 kept back: down to 310.
        assert_eq!(present(&a), vec![2, 3, 4]);
    }

    #[test]
    fn a_new_run_clears_what_it_will_make_again() {
        let uses = SegmentUse::default();
        for n in [2, 5, 9] {
            uses.mark_evicted(n);
        }
        uses.clear_evicted_from(5);
        assert!(uses.was_evicted(2));
        assert!(!uses.was_evicted(5) && !uses.was_evicted(9));
    }

    #[test]
    fn a_session_that_is_gone_is_forgotten() {
        let root = tempfile::tempdir().unwrap();
        let a = fake(root.path(), "a", 0, Duration::ZERO);
        write(&a, &[0, 1], long_ago());
        let cache = cache(1000);
        join(&cache, &a);
        assert_eq!(cache.enforce().sessions, 1);
        drop(a);
        let usage = cache.enforce();
        assert_eq!((usage.sessions, usage.used_bytes), (0, 0));
    }
}
