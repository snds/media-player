//! Who each playback session belongs to (SRV-273), who may start one (SRV-060), and what this server can
//! do.
//!
//! Being signed in isn't enough to reach a session. It belongs to one account and profile, recorded when
//! it's registered, and reads go only to that account and profile, on any of their devices. To anyone
//! else it doesn't exist, so an ID reveals nothing. A session that was never registered can't be reached
//! at all.
//!
//! `POST /api/v1/playback/sessions` (`routes/playback.rs`) starts one. Before it starts anything it holds
//! a [`Slot`] here. Taking a slot and counting what's running happen under one lock, so two starts at
//! once can't both get past a limit. A slot is given up when it's dropped, whatever went wrong.
//!
//! Direct play has a session too, with nothing running on the server. It counts against the profile's
//! `max_streams` and not against [`MAX_FFMPEG_SESSIONS`]. It's only a record: the bytes come from
//! `GET /media/files/{file_id}`, which checks library access and doesn't ask for a session. So a client
//! that skips the POST can read a file without being counted (SRV-290).
//!
//! All of this is kept in memory, like the sessions themselves. A restart loses it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use core_decision::ServerAbilities;
use core_mediainfo::MediaInfo;
use mp_auth::policy::Principal;
use mp_transcode::pipeline::probe_source;
use mp_transcode::{FfmpegError, FfmpegTools, SelfTest, SessionManager};

/// How often a running Matroska stream checks that its device is still signed in. SRV-035 gives a
/// revoked device 60 seconds, and two checks fit in that (working number).
pub const STREAM_RECHECK_EVERY: Duration = Duration::from_secs(30);

/// How many sessions may have FFmpeg on the go at once, across the whole server (working number).
/// SRV-072 asks an N100 for three 4K transcodes at once, and a Dolby Vision rewrite costs far less than
/// one, so four leaves a little room. Nobody has measured it on that machine yet.
pub const MAX_FFMPEG_SESSIONS: usize = 4;

/// How many files' facts are remembered. Each is small, and a person starts few films.
const FACTS_REMEMBERED: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Owner {
    user_id: String,
    profile_id: String,
}

impl Owner {
    fn of(who: &Principal) -> Owner {
        Owner {
            user_id: who.user_id.clone(),
            profile_id: who.profile_id.clone(),
        }
    }
}

/// Why a session couldn't be given an owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegisterError {
    /// The manager has no session with that ID.
    NoSuchSession,
    /// It has an owner already, and an owner can't be replaced.
    AlreadyOwned,
}

/// Which limit a start ran into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LimitHit {
    /// This profile is already playing as many streams as `Limits.max_streams` allows.
    ProfileStreams,
    /// [`MAX_FFMPEG_SESSIONS`], or the number a test set.
    ServerFfmpeg,
}

/// What the self-test found, ready for planning.
#[derive(Clone)]
pub struct KnownAbilities {
    /// What the decision engine is told.
    pub abilities: ServerAbilities,
    /// The report behind it, which starting a session needs. `None` when nothing passed.
    pub report: Option<Arc<SelfTest>>,
}

impl KnownAbilities {
    /// A server that can do nothing but hand out the original file.
    pub fn nothing() -> KnownAbilities {
        KnownAbilities {
            abilities: ServerAbilities {
                remux: false,
                dv_rewrite: false,
                matroska_stream: false,
                video_encoders: vec![],
                audio_encoders: vec![],
                p5_reshape: false,
                hlg_to_pq: false,
            },
            report: None,
        }
    }

    /// Only what passed, from a real report.
    pub fn from_report(report: SelfTest) -> KnownAbilities {
        KnownAbilities {
            abilities: report.abilities(),
            report: Some(Arc::new(report)),
        }
    }
}

/// What a probe found about one file.
#[derive(Clone, Debug)]
pub struct MediaFacts {
    /// What the decision engine plans with.
    pub media: MediaInfo,
    /// The brightest the first frame claims, for tone mapping.
    pub claimed_peak_nits: Option<u32>,
}

/// Why a file's facts couldn't be found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeFailure {
    /// There's no program to ask, or it wouldn't start. Says nothing about the file.
    NoTool,
    /// It ran past its time limit. Trying again later may work.
    TimedOut,
    /// The file couldn't be read as media.
    Unreadable,
}

/// Finds a file's facts at session start. The database's rows don't hold what the decision needs: frame
/// rate, HDR10+, Dolby Vision's compatibility and layers, commentary flags or colour tags. The real one is
/// ffprobe. Tests give their own, so a golden file doesn't need FFmpeg.
#[async_trait]
pub trait MediaProbe: Send + Sync {
    /// Reads this file. Never let a guess about Dolby Vision or Atmos come out of here as a yes.
    async fn probe(&self, path: &Path) -> Result<MediaFacts, ProbeFailure>;
}

struct Ffprobe(FfmpegTools);

#[async_trait]
impl MediaProbe for Ffprobe {
    async fn probe(&self, path: &Path) -> Result<MediaFacts, ProbeFailure> {
        match probe_source(&self.0, path).await {
            Ok((media, claimed_peak_nits)) => Ok(MediaFacts {
                media,
                claimed_peak_nits,
            }),
            Err(FfmpegError::Start { .. }) => Err(ProbeFailure::NoTool),
            Err(FfmpegError::TimedOut(_)) => Err(ProbeFailure::TimedOut),
            Err(_) => Err(ProbeFailure::Unreadable),
        }
    }
}

/// A language tag is free text in the file, and a subtitle error sends it to the client. Anything that
/// isn't shaped like a language tag goes, so a file can't put a title or a path there.
fn only_plain_languages(mut media: MediaInfo) -> MediaInfo {
    let plain = |tag: &Option<String>| {
        tag.as_ref().is_some_and(|tag| {
            tag.len() <= 35 && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
    };
    for track in &mut media.audio {
        if !plain(&track.language) {
            track.language = None;
        }
    }
    for track in &mut media.subtitles {
        if !plain(&track.language) {
            track.language = None;
        }
    }
    media
}

#[derive(Clone, Hash, PartialEq, Eq)]
struct FactsKey {
    file_id: String,
    size_bytes: i64,
    modified_at_ms: i64,
}

/// One running session's record.
struct Entry {
    owner: Owner,
    device_id: String,
    kind: EntryKind,
}

enum EntryKind {
    /// In the manager, and it can run FFmpeg.
    Ffmpeg,
    /// A record only. It goes when nobody has asked for the file for a while.
    Direct {
        file_id: String,
        last_touch: Instant,
        transfers: u32,
    },
}

/// A start in progress.
struct Reservation {
    owner: Owner,
    needs_ffmpeg: bool,
}

#[derive(Default)]
struct Book {
    entries: HashMap<String, Entry>,
    reservations: HashMap<u64, Reservation>,
}

impl Book {
    fn profile_streams(&self, owner: &Owner, leaving_device: &str) -> usize {
        let running = self
            .entries
            .values()
            .filter(|e| &e.owner == owner && e.device_id != leaving_device)
            .count();
        let starting = self
            .reservations
            .values()
            .filter(|r| &r.owner == owner)
            .count();
        running + starting
    }

    fn ffmpeg_sessions(&self, leaving_device: &str, skip_reservation: Option<u64>) -> usize {
        let running = self
            .entries
            .values()
            .filter(|e| matches!(e.kind, EntryKind::Ffmpeg) && e.device_id != leaving_device)
            .count();
        let starting = self
            .reservations
            .iter()
            .filter(|(id, r)| r.needs_ffmpeg && Some(**id) != skip_reservation)
            .count();
        running + starting
    }

    /// Takes every session of this device out of the book, and says which were in the manager.
    fn take_device(&mut self, device_id: &str, except: Option<&str>) -> Vec<String> {
        let leaving: Vec<String> = self
            .entries
            .iter()
            .filter(|(id, e)| e.device_id == device_id && Some(id.as_str()) != except)
            .map(|(id, _)| id.clone())
            .collect();
        leaving
            .into_iter()
            .filter(|id| {
                self.entries
                    .remove(id)
                    .is_some_and(|e| matches!(e.kind, EntryKind::Ffmpeg))
            })
            .collect()
    }
}

/// Playback sessions, who each one belongs to, and what this server can do.
pub struct Playback {
    manager: Option<Arc<SessionManager>>,
    book: Mutex<Book>,
    next_reservation: AtomicU64,
    ffmpeg_limit: usize,
    stream_recheck: Duration,
    abilities: RwLock<Option<Arc<KnownAbilities>>>,
    probe: Option<Arc<dyn MediaProbe>>,
    facts: Mutex<HashMap<FactsKey, MediaFacts>>,
}

impl Playback {
    /// For a server that can run FFmpeg. What it can do isn't known until
    /// [`Playback::learn_abilities`] has run, and until then a start is told to try again.
    pub fn new(manager: Arc<SessionManager>) -> Self {
        let probe = Arc::new(Ffprobe(manager.tools().clone()));
        Self::build(Some(manager), None, Some(probe))
    }

    /// For a server with no usable FFmpeg. Every session started some other way answers as if it doesn't
    /// exist. Direct play still works if something can read a file's facts: see [`Playback::with_ffprobe`].
    pub fn without_ffmpeg() -> Self {
        Self::build(None, Some(KnownAbilities::nothing()), None)
    }

    fn build(
        manager: Option<Arc<SessionManager>>,
        abilities: Option<KnownAbilities>,
        probe: Option<Arc<dyn MediaProbe>>,
    ) -> Self {
        Self {
            manager,
            book: Mutex::default(),
            next_reservation: AtomicU64::new(0),
            ffmpeg_limit: MAX_FFMPEG_SESSIONS,
            stream_recheck: STREAM_RECHECK_EVERY,
            abilities: RwLock::new(abilities.map(Arc::new)),
            probe,
            facts: Mutex::default(),
        }
    }

    /// With this time between a running stream's checks, so a test takes seconds and not minutes.
    pub fn with_stream_recheck(mut self, every: Duration) -> Self {
        self.stream_recheck = every;
        self
    }

    /// With abilities already known, instead of waiting for the self-test.
    pub fn with_abilities(self, known: KnownAbilities) -> Self {
        *self.abilities.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(known));
        self
    }

    /// With this way of reading a file's facts.
    pub fn with_probe(mut self, probe: Arc<dyn MediaProbe>) -> Self {
        self.probe = Some(probe);
        self
    }

    /// With ffprobe for reading facts. FFmpeg and ffprobe are two programs, so a server can lack the
    /// first and still have the second.
    pub fn with_ffprobe(self, tools: FfmpegTools) -> Self {
        self.with_probe(Arc::new(Ffprobe(tools)))
    }

    /// With this many FFmpeg sessions allowed at once, in place of [`MAX_FFMPEG_SESSIONS`].
    pub fn with_ffmpeg_session_limit(mut self, limit: usize) -> Self {
        self.ffmpeg_limit = limit;
        self
    }

    /// The sessions, for starting one. `None` on a server with no usable FFmpeg.
    pub fn manager(&self) -> Option<&Arc<SessionManager>> {
        self.manager.as_ref()
    }

    /// Whether the self-test still has to finish.
    pub fn learned_nothing_yet(&self) -> bool {
        self.abilities().is_none()
    }

    /// What this server can do. `None` until the self-test has finished.
    pub(crate) fn abilities(&self) -> Option<Arc<KnownAbilities>> {
        self.abilities
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Runs the self-test and keeps what it found. It takes many seconds, so run this in the background:
    /// a server shouldn't wait for it to start, and starts are told to try again until it's done. If it
    /// can't run or panics, the server plans with nothing but direct play, and the log says so.
    pub async fn learn_abilities(self: Arc<Self>) {
        let Some(manager) = self.manager.clone() else {
            return;
        };
        let work_dir = manager.root().join("self-test");
        let tools = manager.tools().clone();
        let run = tokio::spawn(async move { SelfTest::run(&tools, &work_dir).await });
        let known = match run.await {
            Ok(Ok(report)) => KnownAbilities::from_report(report),
            Ok(Err(error)) => {
                // Its own wording can name the file it ran, and logs never do.
                let why = match error {
                    FfmpegError::Start { source, .. } => source.to_string(),
                    FfmpegError::TimedOut(_) => "it took too long".to_owned(),
                    FfmpegError::BadOutput(_) | FfmpegError::Unsupported(_) => {
                        "it didn't answer as expected".to_owned()
                    }
                };
                tracing::warn!(%why, "FFmpeg's self-test couldn't run, so only direct play is planned");
                KnownAbilities::nothing()
            }
            Err(_) => {
                tracing::error!("FFmpeg's self-test panicked, so only direct play is planned");
                KnownAbilities::nothing()
            }
        };
        tracing::info!(
            remux = known.abilities.remux,
            dv_rewrite = known.abilities.dv_rewrite,
            matroska_stream = known.abilities.matroska_stream,
            video_encoders = known.abilities.video_encoders.len(),
            "FFmpeg's self-test finished"
        );
        *self.abilities.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(known));
    }

    /// Where the tone-map curves go.
    pub(crate) fn cube_dir(&self) -> Option<PathBuf> {
        self.manager.as_ref().map(|m| m.root().join("cubes"))
    }

    /// A file's facts. A probe costs a process or two, and the same file with the same size and time
    /// has the same answer, so that's remembered. A failure isn't.
    pub(crate) async fn facts_for(
        &self,
        file_id: &str,
        size_bytes: i64,
        modified_at_ms: i64,
        path: &Path,
    ) -> Result<MediaFacts, ProbeFailure> {
        let key = FactsKey {
            file_id: file_id.to_owned(),
            size_bytes,
            modified_at_ms,
        };
        let remembered = self
            .facts
            .lock()
            .ok()
            .and_then(|facts| facts.get(&key).cloned());
        if let Some(facts) = remembered {
            return Ok(facts);
        }
        let probe = self.probe.as_ref().ok_or(ProbeFailure::NoTool)?;
        let mut found = probe.probe(path).await?;
        found.media = only_plain_languages(found.media);
        if let Ok(mut facts) = self.facts.lock() {
            if facts.len() >= FACTS_REMEMBERED {
                // Which one goes hardly matters. Forgetting costs one more probe.
                facts.clear();
            }
            facts.insert(key, found.clone());
        }
        Ok(found)
    }

    /// Makes a running session belong to the account and profile of whoever asked for it. Until this
    /// is called, nobody can reach it through the API.
    pub fn register_session(
        &self,
        session_id: &str,
        owner: &Principal,
    ) -> Result<(), RegisterError> {
        let manager = self.manager.as_ref().ok_or(RegisterError::NoSuchSession)?;
        if manager.get(session_id).is_none() {
            return Err(RegisterError::NoSuchSession);
        }
        let mut book = self.book.lock().map_err(|_| RegisterError::AlreadyOwned)?;
        if book.entries.contains_key(session_id) {
            return Err(RegisterError::AlreadyOwned);
        }
        book.entries.insert(
            session_id.to_owned(),
            Entry {
                owner: Owner::of(owner),
                device_id: owner.device_id.clone(),
                kind: EntryKind::Ffmpeg,
            },
        );
        Ok(())
    }

    /// Gets a place for a new session, or says which limit is in the way. On success, this device's
    /// older sessions are already out of the book, and it comes back with the ones to stop: the caller
    /// stops them before it starts anything. Being refused leaves them alone.
    pub(crate) fn admit(
        self: &Arc<Self>,
        caller: &Principal,
        max_streams: Option<i64>,
        needs_ffmpeg: bool,
    ) -> Result<(Slot, Vec<String>), LimitHit> {
        let owner = Owner::of(caller);
        let mut book = self.book.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(max) = max_streams
            && i64::try_from(book.profile_streams(&owner, &caller.device_id)).unwrap_or(i64::MAX)
                >= max
        {
            return Err(LimitHit::ProfileStreams);
        }
        if needs_ffmpeg && book.ffmpeg_sessions(&caller.device_id, None) >= self.ffmpeg_limit {
            return Err(LimitHit::ServerFfmpeg);
        }
        let id = self.next_reservation.fetch_add(1, Ordering::Relaxed);
        book.reservations.insert(
            id,
            Reservation {
                owner,
                needs_ffmpeg,
            },
        );
        let to_stop = book.take_device(&caller.device_id, None);
        Ok((
            Slot {
                playback: self.clone(),
                id,
            },
            to_stop,
        ))
    }

    /// Stops sessions that have left the book.
    pub(crate) async fn stop_all_of(&self, session_ids: Vec<String>) {
        let Some(manager) = &self.manager else { return };
        for id in session_ids {
            // Not the error's text, which can hold FFmpeg's words.
            if manager.stop(&id).await.is_err() {
                tracing::warn!("a session that was replaced or refused didn't stop cleanly");
            }
        }
    }

    /// Whether this caller has a direct-play session with this ID, and if so forgets it. Nothing is
    /// running, so there's nothing else to stop.
    pub(crate) fn stop_direct(&self, session_id: &str, caller: &Principal) -> bool {
        let Ok(mut book) = self.book.lock() else {
            return false;
        };
        let theirs = book.entries.get(session_id).is_some_and(|e| {
            e.owner == Owner::of(caller) && matches!(e.kind, EntryKind::Direct { .. })
        });
        if theirs {
            book.entries.remove(session_id);
        }
        theirs
    }

    /// A caller is reading a file, so their sessions on it aren't idle. Comes back with what says the
    /// reading has ended. Reading a file with no session is allowed, and nothing is counted then.
    pub(crate) fn reading_file(self: &Arc<Self>, caller: &Principal, file_id: &str) -> ReadingFile {
        let owner = Owner::of(caller);
        if let Ok(mut book) = self.book.lock() {
            for entry in book.entries.values_mut() {
                if entry.owner == owner
                    && let EntryKind::Direct {
                        file_id: file,
                        last_touch,
                        transfers,
                    } = &mut entry.kind
                    && file == file_id
                {
                    *last_touch = Instant::now();
                    *transfers += 1;
                }
            }
        }
        ReadingFile {
            playback: self.clone(),
            owner,
            file_id: file_id.to_owned(),
        }
    }

    /// The manager, if this caller may reach this session. Being refused and there being no session
    /// come out the same, on purpose.
    pub(crate) fn reachable_by(
        &self,
        session_id: &str,
        caller: &Principal,
    ) -> Option<Arc<SessionManager>> {
        let manager = self.manager.as_ref()?;
        let book = self.book.lock().ok()?;
        let entry = book.entries.get(session_id)?;
        (entry.owner == Owner::of(caller) && matches!(entry.kind, EntryKind::Ffmpeg))
            .then(|| manager.clone())
    }

    pub(crate) fn stream_recheck(&self) -> Duration {
        self.stream_recheck
    }

    /// Forgets the owners of sessions that have gone.
    pub(crate) fn forget_gone(&self) {
        if let Ok(mut book) = self.book.lock() {
            book.entries.retain(|id, entry| match entry.kind {
                EntryKind::Direct { .. } => true,
                EntryKind::Ffmpeg => self.manager.as_ref().is_some_and(|m| m.get(id).is_some()),
            });
        }
    }

    /// Stops sessions idle for longer than `limit`. Returns how many. A direct-play session with a
    /// file still being sent isn't idle, however long that takes.
    pub async fn reap_idle(&self, limit: Duration) -> usize {
        let mut reaped = 0;
        if let Some(manager) = &self.manager {
            reaped += manager.reap_idle(limit).await;
        }
        self.forget_gone();
        if let Ok(mut book) = self.book.lock() {
            let before = book.entries.len();
            book.entries.retain(|_, entry| match &entry.kind {
                EntryKind::Ffmpeg => true,
                EntryKind::Direct {
                    last_touch,
                    transfers,
                    ..
                } => *transfers > 0 || last_touch.elapsed() <= limit,
            });
            reaped += before - book.entries.len();
        }
        reaped
    }

    /// Stops everything, for shutdown. Running streams end as incomplete responses.
    pub async fn stop_all(&self) {
        if let Some(manager) = &self.manager {
            manager.stop_all().await;
        }
        if let Ok(mut book) = self.book.lock() {
            book.entries.clear();
        }
    }

    /// How many sessions are on the books, for tests and reports.
    pub fn session_count(&self) -> usize {
        self.book.lock().map_or(0, |book| book.entries.len())
    }
}

/// A place held for a session that's being started. Dropping it gives the place back.
pub(crate) struct Slot {
    playback: Arc<Playback>,
    id: u64,
}

impl Slot {
    /// The plan changed, and what it needs with it. Going from no FFmpeg to FFmpeg can run into the cap.
    pub(crate) fn needs_ffmpeg(&mut self, needs: bool, device_id: &str) -> Result<(), LimitHit> {
        let mut book = self.playback.book.lock().unwrap_or_else(|e| e.into_inner());
        if needs && book.ffmpeg_sessions(device_id, Some(self.id)) >= self.playback.ffmpeg_limit {
            return Err(LimitHit::ServerFfmpeg);
        }
        if let Some(reservation) = book.reservations.get_mut(&self.id) {
            reservation.needs_ffmpeg = needs;
        }
        Ok(())
    }

    /// Writes the session in as the owner's and gives up the place, in one step. If a session of this
    /// device got in meanwhile, it comes back to be stopped.
    pub(crate) fn commit_ffmpeg(
        self,
        session_id: &str,
        owner: &Principal,
    ) -> Result<Vec<String>, RegisterError> {
        self.playback.register_session(session_id, owner)?;
        let mut book = self.playback.book.lock().unwrap_or_else(|e| e.into_inner());
        Ok(book.take_device(&owner.device_id, Some(session_id)))
    }

    /// The same for direct play, which has nothing in the manager. Returns the new session's ID and the
    /// sessions to stop.
    pub(crate) fn commit_direct(self, file_id: &str, owner: &Principal) -> (String, Vec<String>) {
        let id = ulid::Ulid::generate().to_string();
        let mut book = self.playback.book.lock().unwrap_or_else(|e| e.into_inner());
        let to_stop = book.take_device(&owner.device_id, None);
        book.entries.insert(
            id.clone(),
            Entry {
                owner: Owner::of(owner),
                device_id: owner.device_id.clone(),
                kind: EntryKind::Direct {
                    file_id: file_id.to_owned(),
                    last_touch: Instant::now(),
                    transfers: 0,
                },
            },
        );
        (id, to_stop)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut book = self.playback.book.lock().unwrap_or_else(|e| e.into_inner());
        book.reservations.remove(&self.id);
    }
}

/// While this lives, the caller's direct-play sessions on this file aren't idle.
pub(crate) struct ReadingFile {
    playback: Arc<Playback>,
    owner: Owner,
    file_id: String,
}

impl Drop for ReadingFile {
    fn drop(&mut self) {
        if let Ok(mut book) = self.playback.book.lock() {
            for entry in book.entries.values_mut() {
                if entry.owner == self.owner
                    && let EntryKind::Direct {
                        file_id,
                        last_touch,
                        transfers,
                    } = &mut entry.kind
                    && file_id == &self.file_id
                {
                    *last_touch = Instant::now();
                    *transfers = transfers.saturating_sub(1);
                }
            }
        }
    }
}
