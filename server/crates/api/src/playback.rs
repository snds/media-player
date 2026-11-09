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
//! `max_streams` and not against [`MAX_FFMPEG_SESSIONS`]. Its bytes come only through it, from
//! `GET /media/sessions/{id}/file` (SRV-290), so a read is always one the profile's count already holds.
//! Each read hangs off its session: when the session ends, because the device started another, it was
//! stopped, or the server is stopping, every read of it is cut. A range request, and so a seek, is just
//! another read of the same session. `GET /media/files/{file_id}` is the download, for a profile allowed
//! one, and isn't counted here: see `routes/media.rs`.
//!
//! What an admin sees of a session (SRV-292) is kept here too: the item and its length, where the
//! player last said it was and what it was doing (`PUT /api/v1/playback/sessions/{id}/progress`), and
//! how the server converts it. Each start, change of state and end goes on the event bus as
//! [`Event::PlaybackSessionChanged`] at once. A position on its own goes at most every
//! [`POSITION_EVENTS_EVERY`] for each session, so a player reporting every second can't flood the
//! channel.
//!
//! **Scans give way to playback (SRV-041).** With a scan gate ([`Playback::with_scan_gate`]), every
//! start holds it from its first step, through probing the file and starting FFmpeg, and every
//! session holds it for as long as it's on the books. A held gate narrows a library scan to one file
//! at a time with a pause after each, so a scan never competes with a start. The holds are guards,
//! one in the start and one in the session's entry, so each is let go whichever way a start fails or
//! a session ends.
//!
//! All of this is kept in memory, like the sessions themselves. A restart loses it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use core_decision::ServerAbilities;
use core_mediainfo::{AudioCodec, Container, MediaInfo, VideoCodec};
use mp_auth::policy::Principal;
use mp_events::{Bus, Event, PlayState, SessionChange, SessionChanged};
use mp_scanner::{PlaybackGate, PlaybackSession};
use mp_transcode::pipeline::probe_source;
use mp_transcode::{EncoderInfo, FfmpegError, FfmpegTools, SelfTest, SessionManager};
use tokio_util::sync::CancellationToken;

use crate::subtitles::SubtitleOffer;

/// How often a running Matroska stream checks that its device is still signed in. SRV-035 gives a
/// revoked device 60 seconds, and two checks fit in that (working number).
pub const STREAM_RECHECK_EVERY: Duration = Duration::from_secs(30);

/// How many sessions may have FFmpeg on the go at once, across the whole server (working number).
/// SRV-072 asks an N100 for three 4K transcodes at once, and a Dolby Vision rewrite costs far less than
/// one, so four leaves a little room. Nobody has measured it on that machine yet.
pub const MAX_FFMPEG_SESSIONS: usize = 4;

/// How many files' facts are remembered. Each is small, and a person starts few films.
const FACTS_REMEMBERED: usize = 1024;

/// The shortest time between two position events of one session (working number). A start, a
/// change of state and an end go at once. Five seconds keeps an admin's screen close enough, and a
/// screen can count on from `position_ms` between events.
pub const POSITION_EVENTS_EVERY: Duration = Duration::from_secs(5);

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

/// What the picture goes through on the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VideoWork {
    /// Copied as it is.
    Copy,
    /// Encoded again.
    Encode,
    /// Encoded again, with HDR mapped down.
    ToneMap,
    /// Copied, with its Dolby Vision metadata rewritten.
    DolbyVisionRewrite,
}

/// What the sound goes through on the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AudioWork {
    /// Copied as it is.
    Copy,
    /// Encoded again.
    Encode,
}

/// The picture's part of a conversion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VideoConversion {
    pub work: VideoWork,
    /// What the file holds. `None` when the probe didn't say.
    pub from: Option<VideoCodec>,
    /// What the player gets.
    pub to: Option<VideoCodec>,
    /// The size it's encoded at, when it's encoded.
    pub size: Option<(u32, u32)>,
}

/// The sound's part of a conversion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AudioConversion {
    pub work: AudioWork,
    pub from: Option<AudioCodec>,
    pub to: Option<AudioCodec>,
    /// Channels it's encoded to, when it's encoded.
    pub channels: Option<u8>,
}

/// How the server converts a session it runs FFmpeg for, as planned when it started (SRV-292).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Conversion {
    /// What the player gets: HLS fragments or one Matroska stream.
    pub container: Container,
    /// `None` when the output has no picture.
    pub video: Option<VideoConversion>,
    /// `None` when the output has no sound.
    pub audio: Option<AudioConversion>,
    /// The encoder, when the picture is encoded.
    pub encoder: Option<EncoderInfo>,
}

/// What a start knew about what it plays, for an admin's list (SRV-292).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct StartFacts {
    /// The library item the file belongs to, if it was matched to one.
    pub item_id: Option<String>,
    /// The film's length, as the probe found it.
    pub duration_ms: Option<u64>,
    /// Where it started, on the film's clock.
    pub start_ms: u64,
    /// How it's converted. `None` for direct play.
    pub conversion: Option<Conversion>,
    /// The subtitles the start offered, which the session's subtitle route gives (SRV-100). Kept with
    /// the session, so the IDs it handed out mean the same tracks for as long as it lasts, whatever a
    /// scan finds meanwhile.
    pub subtitles: Vec<SubtitleOffer>,
}

/// Where the player last said it was.
#[derive(Clone, Debug)]
struct Progress {
    position_ms: u64,
    state: PlayState,
    reported_at_ms: Option<i64>,
    /// When this session's last start, state or position event went out.
    last_event: Option<Instant>,
}

/// One running session's record.
struct Entry {
    owner: Owner,
    device_id: String,
    started_at_ms: i64,
    kind: EntryKind,
    facts: StartFacts,
    progress: Progress,
    /// Holds the scan gate while the session lasts.
    _scan_hold: Option<PlaybackSession>,
}

impl Entry {
    fn new(
        owner: &Principal,
        kind: EntryKind,
        facts: StartFacts,
        scan_hold: Option<PlaybackSession>,
    ) -> Entry {
        Entry {
            _scan_hold: scan_hold,
            owner: Owner::of(owner),
            device_id: owner.device_id.clone(),
            started_at_ms: mp_db::now_ms(),
            kind,
            progress: Progress {
                position_ms: facts.start_ms,
                state: PlayState::NotReported,
                reported_at_ms: None,
                last_event: Some(Instant::now()),
            },
            facts,
        }
    }

    fn summary(&self, id: &str) -> SessionSummary {
        let (runs_ffmpeg, file_id) = match &self.kind {
            EntryKind::Ffmpeg { file_id } => (true, file_id.clone()),
            EntryKind::Direct { file_id, .. } => (false, Some(file_id.clone())),
        };
        SessionSummary {
            id: id.to_owned(),
            user_id: self.owner.user_id.clone(),
            profile_id: self.owner.profile_id.clone(),
            device_id: self.device_id.clone(),
            started_at_ms: self.started_at_ms,
            runs_ffmpeg,
            file_id,
            item_id: self.facts.item_id.clone(),
            duration_ms: self.facts.duration_ms,
            position_ms: self.progress.position_ms,
            play_state: self.progress.state,
            position_reported_at_ms: self.progress.reported_at_ms,
            conversion: self.facts.conversion.clone(),
        }
    }

    /// The event for this change.
    fn changed(&self, id: &str, change: SessionChange) -> Event {
        Event::PlaybackSessionChanged(SessionChanged {
            session_id: id.to_owned(),
            user_id: self.owner.user_id.clone(),
            profile_id: self.owner.profile_id.clone(),
            device_id: self.device_id.clone(),
            change,
            play_state: self.progress.state,
            position_ms: self.progress.position_ms,
        })
    }
}

/// Who a session belongs to and what it plays, for an admin's list (SRV-286).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SessionSummary {
    pub id: String,
    pub user_id: String,
    pub profile_id: String,
    pub device_id: String,
    pub started_at_ms: i64,
    /// FFmpeg makes what it sends. Otherwise it's direct play of the original file.
    pub runs_ffmpeg: bool,
    /// The library file. `None` only for a session registered by hand, as tests do.
    pub file_id: Option<String>,
    /// The item that file belongs to, if it was matched to one when the session started.
    pub item_id: Option<String>,
    /// The film's length, if the probe found it.
    pub duration_ms: Option<u64>,
    /// Where the player last said it was, or where it started.
    pub position_ms: u64,
    /// What the player last said it was doing.
    pub play_state: PlayState,
    /// When the player last said where it was. `None` if it never has.
    pub position_reported_at_ms: Option<i64>,
    /// How it's converted. `None` for direct play.
    pub conversion: Option<Conversion>,
}

impl SessionSummary {
    /// Whether it belongs to this caller's own account and profile.
    pub fn is_of(&self, caller: &Principal) -> bool {
        self.user_id == caller.user_id && self.profile_id == caller.profile_id
    }
}

enum EntryKind {
    /// In the manager, and it can run FFmpeg.
    Ffmpeg {
        /// The library file it plays, which each request checks the caller may still reach. `None`
        /// only for a session registered by hand, as tests do, which a profile with a rating
        /// ceiling can never reach.
        file_id: Option<String>,
    },
    /// A record only. It goes when nobody has asked for the file for a while.
    Direct {
        file_id: String,
        last_touch: Instant,
        transfers: u32,
        /// Cancelled when the session ends, which cuts every read of it.
        ended: CancellationToken,
    },
}

impl Entry {
    /// What happens to a session as it leaves the book: a direct-play one cuts its reads, and
    /// whoever may see it is told it ended.
    fn ending(self, id: &str, events: &Announcer) -> Self {
        if let EntryKind::Direct { ended, .. } = &self.kind {
            ended.cancel();
        }
        events.publish(self.changed(id, SessionChange::Ended));
        self
    }
}

/// Where session events go. Empty until the router connects it, and in tests that don't.
#[derive(Default)]
struct Announcer(OnceLock<Bus>);

impl Announcer {
    fn publish(&self, event: Event) {
        if let Some(bus) = self.0.get() {
            bus.publish(event);
        }
    }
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
            .filter(|e| matches!(e.kind, EntryKind::Ffmpeg { .. }) && e.device_id != leaving_device)
            .count();
        let starting = self
            .reservations
            .iter()
            .filter(|(id, r)| r.needs_ffmpeg && Some(**id) != skip_reservation)
            .count();
        running + starting
    }

    /// Takes every session of this device out of the book, and says which were in the manager.
    fn take_device(
        &mut self,
        device_id: &str,
        except: Option<&str>,
        events: &Announcer,
    ) -> Vec<String> {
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
                    .map(|e| e.ending(id, events))
                    .is_some_and(|e| matches!(e.kind, EntryKind::Ffmpeg { .. }))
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
    /// Cancelled by [`Playback::stop_all`], which cuts every download, then replaced.
    downloads: Mutex<CancellationToken>,
    events: Announcer,
    position_events_every: Duration,
    scan_gate: Option<PlaybackGate>,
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
            downloads: Mutex::default(),
            events: Announcer::default(),
            position_events_every: POSITION_EVENTS_EVERY,
            scan_gate: None,
        }
    }

    /// Holds this gate while a session starts and while it lasts, so library scans give way
    /// (SRV-041). The server passes the same gate to its scans.
    pub fn with_scan_gate(mut self, gate: PlaybackGate) -> Self {
        self.scan_gate = Some(gate);
        self
    }

    /// A hold on the scan gate, if there is one, until it's dropped. A start takes one for as long as
    /// it runs, and each session one for as long as it lasts.
    pub(crate) fn scan_hold(&self) -> Option<PlaybackSession> {
        self.scan_gate.as_ref().map(PlaybackGate::session_started)
    }

    /// Sends each session's start, changes and end to this bus. Only the first call counts: the
    /// router makes it.
    pub(crate) fn connect_events(&self, bus: Bus) {
        let _ = self.events.0.set(bus);
    }

    /// With this shortest time between two position events of one session, in place of
    /// [`POSITION_EVENTS_EVERY`], so a test takes a second and not many.
    pub fn with_position_events_every(mut self, every: Duration) -> Self {
        self.position_events_every = every;
        self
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
    /// is called, nobody can reach it through the API. The session names no library file, so a
    /// profile with a rating ceiling can't reach it: starts go through [`Slot::commit_ffmpeg`], which
    /// names the file.
    pub fn register_session(
        &self,
        session_id: &str,
        owner: &Principal,
    ) -> Result<(), RegisterError> {
        self.register_session_of(session_id, owner, None, StartFacts::default())
    }

    fn register_session_of(
        &self,
        session_id: &str,
        owner: &Principal,
        file_id: Option<&str>,
        facts: StartFacts,
    ) -> Result<(), RegisterError> {
        let manager = self.manager.as_ref().ok_or(RegisterError::NoSuchSession)?;
        if manager.get(session_id).is_none() {
            return Err(RegisterError::NoSuchSession);
        }
        let mut book = self.book.lock().map_err(|_| RegisterError::AlreadyOwned)?;
        if book.entries.contains_key(session_id) {
            return Err(RegisterError::AlreadyOwned);
        }
        let entry = Entry::new(
            owner,
            EntryKind::Ffmpeg {
                file_id: file_id.map(str::to_owned),
            },
            facts,
            self.scan_hold(),
        );
        self.events
            .publish(entry.changed(session_id, SessionChange::Started));
        book.entries.insert(session_id.to_owned(), entry);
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
        let to_stop = book.take_device(&caller.device_id, None, &self.events);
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

    /// Who a session belongs to and what it plays, whoever asks. Callers decide who may see it.
    pub(crate) fn summary(&self, session_id: &str) -> Option<SessionSummary> {
        let book = self.book.lock().ok()?;
        book.entries.get(session_id).map(|e| e.summary(session_id))
    }

    /// Every session on the books, in ID order. Callers decide who may see which.
    pub(crate) fn summaries(&self) -> Vec<SessionSummary> {
        let Ok(book) = self.book.lock() else {
            return Vec::new();
        };
        let mut all: Vec<SessionSummary> =
            book.entries.iter().map(|(id, e)| e.summary(id)).collect();
        all.sort_by(|a, b| a.id.cmp(&b.id));
        all
    }

    /// Stops a session, whoever it belongs to: callers check who may first. A direct-play session is
    /// forgotten and its reads are cut. One with FFmpeg is stopped, and what it's sending is cut.
    /// `Ok(false)` means there was none by then.
    pub(crate) async fn stop_session(
        &self,
        session_id: &str,
    ) -> Result<bool, mp_transcode::SessionError> {
        let direct = {
            let Ok(mut book) = self.book.lock() else {
                return Ok(false);
            };
            match book.entries.get(session_id).map(|e| &e.kind) {
                None => return Ok(false),
                Some(EntryKind::Direct { .. }) => {
                    if let Some(entry) = book.entries.remove(session_id) {
                        entry.ending(session_id, &self.events);
                    }
                    true
                }
                Some(EntryKind::Ffmpeg { .. }) => false,
            }
        };
        if direct {
            return Ok(true);
        }
        let Some(manager) = &self.manager else {
            return Ok(false);
        };
        let stopped = manager.stop(session_id).await;
        self.forget_gone();
        stopped
    }

    /// A read of a direct-play session's file, if this caller may reach that session. Being refused and
    /// there being no session come out the same, as with [`Playback::owned_by`]. While what comes back
    /// lives, the session isn't idle.
    pub(crate) fn direct_read(
        self: &Arc<Self>,
        session_id: &str,
        caller: &Principal,
    ) -> Option<DirectRead> {
        let mut book = self.book.lock().ok()?;
        let entry = book.entries.get_mut(session_id)?;
        if entry.owner != Owner::of(caller) {
            return None;
        }
        let EntryKind::Direct {
            file_id,
            last_touch,
            transfers,
            ended,
        } = &mut entry.kind
        else {
            return None;
        };
        *last_touch = Instant::now();
        *transfers += 1;
        Some(DirectRead {
            file_id: file_id.clone(),
            cut: ended.child_token(),
            reading: Reading {
                playback: self.clone(),
                session_id: session_id.to_owned(),
            },
        })
    }

    /// The manager and the library file the session plays, if this caller may reach this session.
    /// Being refused and there being no session come out the same, on purpose. The media routes check
    /// the caller may still reach that file before they answer (SRV-291).
    pub(crate) fn owned_by(
        &self,
        session_id: &str,
        caller: &Principal,
    ) -> Option<(Arc<SessionManager>, Option<String>)> {
        let manager = self.manager.as_ref()?;
        let book = self.book.lock().ok()?;
        let entry = book.entries.get(session_id)?;
        match &entry.kind {
            EntryKind::Ffmpeg { file_id } if entry.owner == Owner::of(caller) => {
                Some((manager.clone(), file_id.clone()))
            }
            _ => None,
        }
    }

    /// One subtitle a session offered, and the library file the session plays, if this caller may reach
    /// this session: the same owner check as [`Playback::owned_by`], for direct play too. Being refused,
    /// there being no session and there being no such subtitle all come out the same. The caller still
    /// checks the file is in reach.
    pub(crate) fn subtitle_of(
        &self,
        session_id: &str,
        caller: &Principal,
        id: u32,
    ) -> Option<(Option<String>, SubtitleOffer)> {
        let book = self.book.lock().ok()?;
        let entry = book.entries.get(session_id)?;
        if entry.owner != Owner::of(caller) {
            return None;
        }
        let file_id = match &entry.kind {
            EntryKind::Ffmpeg { file_id } => {
                // As `owned_by`: a server with no FFmpeg has no such session.
                self.manager.as_ref()?;
                file_id.clone()
            }
            EntryKind::Direct { file_id, .. } => Some(file_id.clone()),
        };
        let offer = entry.facts.subtitles.iter().find(|o| o.id == id)?.clone();
        Some((file_id, offer))
    }

    pub(crate) fn stream_recheck(&self) -> Duration {
        self.stream_recheck
    }

    /// Forgets the owners of sessions that have gone.
    pub(crate) fn forget_gone(&self) {
        if let Ok(mut book) = self.book.lock() {
            let gone: Vec<String> = book
                .entries
                .iter()
                .filter(|(id, entry)| {
                    matches!(entry.kind, EntryKind::Ffmpeg { .. })
                        && !self.manager.as_ref().is_some_and(|m| m.get(id).is_some())
                })
                .map(|(id, _)| id.clone())
                .collect();
            for id in gone {
                if let Some(entry) = book.entries.remove(&id) {
                    entry.ending(&id, &self.events);
                }
            }
        }
    }

    /// Takes what a session's own player says: where it is and what it's doing. `None` if this
    /// caller can't reach that session, which looks the same as there being none. A position past
    /// the end of a film of known length counts as the end. A change of state goes out as an event
    /// at once, and a position on its own at most every [`POSITION_EVENTS_EVERY`], counted from the
    /// session's last event of any kind.
    pub(crate) fn report_progress(
        &self,
        session_id: &str,
        caller: &Principal,
        position_ms: u64,
        state: PlayState,
    ) -> Option<()> {
        let mut book = self.book.lock().ok()?;
        let entry = book.entries.get_mut(session_id)?;
        if entry.owner != Owner::of(caller) {
            return None;
        }
        let position_ms = entry
            .facts
            .duration_ms
            .map_or(position_ms, |length| position_ms.min(length));
        let now = Instant::now();
        let change = if entry.progress.state != state {
            Some(SessionChange::StateChanged)
        } else if entry
            .progress
            .last_event
            .is_none_or(|last| now.duration_since(last) >= self.position_events_every)
        {
            Some(SessionChange::Position)
        } else {
            None
        };
        entry.progress.position_ms = position_ms;
        entry.progress.state = state;
        entry.progress.reported_at_ms = Some(mp_db::now_ms());
        if let Some(change) = change {
            entry.progress.last_event = Some(now);
            self.events.publish(entry.changed(session_id, change));
        }
        Some(())
    }

    /// How fast FFmpeg is encoding this session's picture now, if it is.
    pub(crate) async fn encode_progress(
        &self,
        session_id: &str,
    ) -> Option<mp_transcode::EncodeProgress> {
        let session = self.manager.as_ref()?.get(session_id)?;
        session.encode_progress().await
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
            book.entries.retain(|id, entry| match &entry.kind {
                EntryKind::Ffmpeg { .. } => true,
                EntryKind::Direct {
                    last_touch,
                    transfers,
                    ended,
                    ..
                } => {
                    let keep = *transfers > 0 || last_touch.elapsed() <= limit;
                    if !keep {
                        ended.cancel();
                        self.events.publish(entry.changed(id, SessionChange::Ended));
                    }
                    keep
                }
            });
            reaped += before - book.entries.len();
        }
        reaped
    }

    /// What cuts a download. Downloads aren't sessions, so only [`Playback::stop_all`] cuts them all.
    pub(crate) fn download_cut(&self) -> CancellationToken {
        self.downloads
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .child_token()
    }

    /// Stops everything, for shutdown. Running streams, direct-play reads and downloads end as
    /// incomplete responses, and their connections close even if nobody is reading them (SRV-287).
    pub async fn stop_all(&self) {
        let downloads =
            std::mem::take(&mut *self.downloads.lock().unwrap_or_else(|e| e.into_inner()));
        downloads.cancel();
        if let Some(manager) = &self.manager {
            manager.stop_all().await;
        }
        if let Ok(mut book) = self.book.lock() {
            for (id, entry) in book.entries.drain() {
                entry.ending(&id, &self.events);
            }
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
        file_id: &str,
        facts: StartFacts,
    ) -> Result<Vec<String>, RegisterError> {
        self.playback
            .register_session_of(session_id, owner, Some(file_id), facts)?;
        let mut book = self.playback.book.lock().unwrap_or_else(|e| e.into_inner());
        Ok(book.take_device(&owner.device_id, Some(session_id), &self.playback.events))
    }

    /// The same for direct play, which has nothing in the manager. Returns the new session's ID and the
    /// sessions to stop.
    pub(crate) fn commit_direct(
        self,
        file_id: &str,
        owner: &Principal,
        facts: StartFacts,
    ) -> (String, Vec<String>) {
        let id = ulid::Ulid::generate().to_string();
        let mut book = self.playback.book.lock().unwrap_or_else(|e| e.into_inner());
        let to_stop = book.take_device(&owner.device_id, None, &self.playback.events);
        let entry = Entry::new(
            owner,
            EntryKind::Direct {
                file_id: file_id.to_owned(),
                last_touch: Instant::now(),
                transfers: 0,
                ended: CancellationToken::new(),
            },
            facts,
            self.playback.scan_hold(),
        );
        self.playback
            .events
            .publish(entry.changed(&id, SessionChange::Started));
        book.entries.insert(id.clone(), entry);
        (id, to_stop)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut book = self.playback.book.lock().unwrap_or_else(|e| e.into_inner());
        book.reservations.remove(&self.id);
    }
}

/// One read of a direct-play session's file.
pub(crate) struct DirectRead {
    /// The file the session was started for.
    pub file_id: String,
    /// Cancelled when the session ends. Cancelling it ends only this read.
    pub cut: CancellationToken,
    /// Keeps the session from going idle while the read lasts.
    pub reading: Reading,
}

/// While this lives, its direct-play session isn't idle.
pub(crate) struct Reading {
    playback: Arc<Playback>,
    session_id: String,
}

impl Drop for Reading {
    fn drop(&mut self) {
        if let Ok(mut book) = self.playback.book.lock()
            && let Some(entry) = book.entries.get_mut(&self.session_id)
            && let EntryKind::Direct {
                last_touch,
                transfers,
                ..
            } = &mut entry.kind
        {
            *last_touch = Instant::now();
            *transfers = transfers.saturating_sub(1);
        }
    }
}
