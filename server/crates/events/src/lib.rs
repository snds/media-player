//! What happened in the server, handed to whoever is listening: the event bus behind the WebSocket
//! event channel (SRV-022).
//!
//! Anything that changes things the apps show publishes an [`Event`] here: a scan's progress, items it
//! added or changed, a profile's watch state. Each open connection holds a [`Subscription`], and the API
//! turns events into messages for it, after checking what its profile may see. This crate knows nothing
//! of sockets or of who may see what.
//!
//! **Memory stays bounded.** Each subscription has a queue of a fixed size. Publishing never waits: an
//! event that doesn't fit means its reader has fallen behind, and that subscription is closed with
//! [`CloseReason::TooSlow`] and dropped. Its client reconnects and fetches what it missed, since events
//! are hints and the REST API is the truth (style guide section 9). A slow client can't hold up the
//! scanner, and it can't make the server keep a growing backlog for it.
//!
//! **One connection per device.** A device that subscribes again replaces its old subscription, which
//! closes with [`CloseReason::Replaced`].
//!
//! **Remote-control commands go to one device** (SRV-023). [`Bus::send_command`] queues a
//! [`RemoteCommand`] only on its target device's subscription, and says whether that device was
//! listening, so a sender learns at once that nothing can reach it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use tokio::sync::mpsc;
use tokio::sync::mpsc::error::TrySendError;
use tokio_util::sync::CancellationToken;

/// Something that happened, for whoever may see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// How a library scan is going. Sent while it runs and once when it ends.
    ScanProgressed(ScanProgress),
    /// Items a scan added or brought up to date, in one library.
    ItemsChanged {
        /// The library they're in.
        library_id: String,
        /// The items, each at most once.
        items: Vec<ItemChange>,
    },
    /// A profile's watch state changed, because one of its devices pushed sync events. Only that
    /// profile's subscriptions get it.
    WatchStateChanged {
        /// The profile.
        profile_id: String,
        /// The device that pushed.
        by_device_id: String,
    },
    /// The queue of devices asking to pair from the local network changed (SRV-039). Only accounts
    /// that manage every device see it.
    PairingQueueChanged {
        /// The request that came, or went.
        request_id: String,
        /// What happened to it.
        change: PairingChange,
    },
    /// A playback session started, its player said it changed state or where it is, or it ended
    /// (SRV-292). Only accounts that may see that session in the admin list get it.
    PlaybackSessionChanged(SessionChanged),
    /// A library was made, renamed, given another type, given or relieved of a folder, or deleted.
    /// Only accounts that may reach it hear of it.
    LibraryChanged {
        /// The library.
        library_id: String,
        /// What happened to it.
        change: LibraryChange,
        /// For a deleted library, the profiles it had been granted to by name, since its grants
        /// are gone by the time the event is read. Empty otherwise.
        granted_profiles: Vec<String>,
    },
    /// A server health check changed status (SRV-048), such as file watching finding Linux's watch
    /// limit too low. Only accounts that manage the server hear of it.
    HealthChanged {
        /// Which check.
        check: HealthCheck,
        /// Its new status, in the API's words for that check.
        status: &'static str,
    },
    /// A profile's personal settings were saved (SRV-294). Only the account the profile belongs to
    /// hears of it, on devices that may read that profile's settings.
    ProfileSettingsChanged {
        /// The account the profile belongs to.
        user_id: String,
        /// The profile.
        profile_id: String,
        /// The device that saved them.
        by_device_id: String,
    },
    /// One device tells another to do something (SRV-023). Only the target device's subscription
    /// gets it, and the API has checked the sender may control it before it's published.
    RemoteCommand(RemoteCommand),
}

/// A remote-control command for one device (SRV-023).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteCommand {
    /// The command, which the target answers by.
    pub command_id: String,
    /// The device that should do it. Nobody else hears of it.
    pub target_device_id: String,
    /// The device that sent it.
    pub from_device_id: String,
    /// When the sender stops waiting for an answer, in milliseconds since 1970.
    pub answer_by_ms: i64,
    /// What to do.
    pub action: RemoteAction,
}

/// What a remote-control command asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteAction {
    /// Carry on playing this session.
    Play {
        /// The target's session.
        session_id: String,
    },
    /// Pause this session.
    Pause {
        /// The target's session.
        session_id: String,
    },
    /// Jump to a place in this session.
    Seek {
        /// The target's session.
        session_id: String,
        /// Where to, on the film's own clock.
        position_ms: u64,
    },
    /// Stop this session.
    Stop {
        /// The target's session.
        session_id: String,
    },
    /// Start playing this file where the sender is, and carry on from there: "continue on that
    /// device".
    Handoff {
        /// The sender's session, which the sender stops once the target has answered.
        from_session_id: String,
        /// The library file to start.
        file_id: String,
        /// Its item, if it was matched to one.
        item_id: Option<String>,
        /// Where to start, on the film's own clock.
        position_ms: u64,
    },
}

/// A server health check, one card on the admin overview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealthCheck {
    /// Whether the system lets the server watch every library folder (SRV-048).
    FileWatching,
}

/// What happened to a library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryChange {
    /// It was made.
    Created,
    /// Its name or type changed.
    Updated,
    /// A folder was added to it or taken out.
    FoldersChanged,
    /// It was deleted.
    Deleted,
}

/// What happened to a playback session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionChanged {
    /// The session.
    pub session_id: String,
    /// The account it belongs to.
    pub user_id: String,
    /// The profile it plays for.
    pub profile_id: String,
    /// The device that started it.
    pub device_id: String,
    /// What happened.
    pub change: SessionChange,
    /// What its player last said it's doing.
    pub play_state: PlayState,
    /// Where it is in the film, in milliseconds: the player's last word, or where it started.
    pub position_ms: u64,
}

/// What happened to a playback session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionChange {
    /// It started.
    Started,
    /// Its player said it's now playing, paused or buffering.
    StateChanged,
    /// Its player said where it is, with no change of state. Sent at most every few seconds.
    Position,
    /// It ended: stopped, replaced by a new start on its device, idle too long, or the server stopping.
    Ended,
}

/// What a player says it's doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayState {
    /// Its player hasn't said yet.
    NotReported,
    /// Playing.
    Playing,
    /// Paused.
    Paused,
    /// Waiting for data.
    Buffering,
}

/// What happened to a request in the pairing queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairingChange {
    /// A device asked.
    Requested,
    /// Someone approved it. The device gets its tokens at its next poll.
    Approved,
    /// Someone said no.
    Denied,
}

/// A scan's counts so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanProgress {
    /// The library being scanned.
    pub library_id: String,
    /// The scan's job, when it runs as one.
    pub job_id: Option<String>,
    /// Where it stands.
    pub state: ScanState,
    /// Media files found so far.
    pub files_seen: u64,
    /// Files finished with so far, whatever the result.
    pub files_done: u64,
    /// About how many media files the scan covers in all, once it has counted them (SRV-044). The
    /// count runs ahead of the scan, which waits on its probes, so an app can say "120 of about 4,000"
    /// early on. `None` until the count is done.
    pub files_expected: Option<u64>,
}

/// Where a scan stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanState {
    /// Still going.
    Running,
    /// Done.
    Finished,
    /// Ended early: stopped, giving way to other work, or failed. A later run picks it up.
    Ended,
}

/// One item that was added or brought up to date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemChange {
    /// The item.
    pub item_id: String,
    /// Its kind as stored: `movie`, `show`, `season` or `episode`.
    pub kind: String,
    /// Its show or season, if it has one.
    pub parent_id: Option<String>,
    /// It's new, not just changed.
    pub added: bool,
}

/// Why a subscription was closed from the server's side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseReason {
    /// Its device was signed out, or its account disabled.
    SignedOut,
    /// The same device opened another connection.
    Replaced,
    /// Its queue was full, because its client wasn't reading fast enough.
    TooSlow,
    /// Nothing was heard from its client for too long.
    Idle,
    /// The server is stopping.
    ServerStopping,
}

/// Who a subscription is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listener {
    /// The account.
    pub user_id: String,
    /// The profile its device is bound to.
    pub profile_id: String,
    /// The device.
    pub device_id: String,
}

/// Closes a subscription once, with the first reason given.
#[derive(Debug, Default)]
struct Closer {
    token: CancellationToken,
    reason: OnceLock<CloseReason>,
}

impl Closer {
    fn close(&self, reason: CloseReason) {
        let _ = self.reason.set(reason);
        self.token.cancel();
    }
}

struct Entry {
    listener: Listener,
    sender: mpsc::Sender<Arc<Event>>,
    closer: Arc<Closer>,
}

struct Inner {
    capacity: usize,
    next_id: AtomicU64,
    entries: Mutex<HashMap<u64, Entry>>,
}

impl Inner {
    fn entries(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Entry>> {
        // A panic while holding the lock leaves the map as it was, so it's still usable.
        self.entries.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Closes and drops every subscription `which` picks.
    fn close_where(&self, reason: CloseReason, which: impl Fn(&Listener) -> bool) -> usize {
        let mut closed = 0;
        self.entries().retain(|_, entry| {
            if which(&entry.listener) {
                entry.closer.close(reason);
                closed += 1;
                false
            } else {
                true
            }
        });
        closed
    }
}

/// The event bus. Clones share it.
#[derive(Clone)]
pub struct Bus {
    inner: Arc<Inner>,
}

impl Bus {
    /// A bus whose subscriptions each hold at most `capacity` events not yet read.
    pub fn new(capacity: usize) -> Self {
        Self {
            inner: Arc::new(Inner {
                capacity: capacity.max(1),
                next_id: AtomicU64::new(1),
                entries: Mutex::new(HashMap::new()),
            }),
        }
    }

    /// Starts listening for this device. An older subscription of the same device is closed with
    /// [`CloseReason::Replaced`].
    pub fn subscribe(&self, listener: Listener) -> Subscription {
        let (sender, receiver) = mpsc::channel(self.inner.capacity);
        let closer = Arc::new(Closer::default());
        let id = self.inner.next_id.fetch_add(1, Ordering::Relaxed);
        let mut entries = self.inner.entries();
        entries.retain(|_, entry| {
            if entry.listener.device_id == listener.device_id {
                entry.closer.close(CloseReason::Replaced);
                false
            } else {
                true
            }
        });
        entries.insert(
            id,
            Entry {
                listener: listener.clone(),
                sender,
                closer: closer.clone(),
            },
        );
        Subscription {
            id,
            listener,
            inner: self.inner.clone(),
            receiver,
            closer,
        }
    }

    /// Hands an event to every subscription it's for. It never waits. A subscription whose queue is
    /// full is closed with [`CloseReason::TooSlow`] and dropped.
    pub fn publish(&self, event: Event) {
        self.hand_over(Arc::new(event));
    }

    /// Hands a remote-control command to its target device's subscription, if it has one open.
    /// Returns whether it was queued there: `false` means that device isn't listening now, or was
    /// too slow and has just been dropped. Never waits.
    pub fn send_command(&self, command: RemoteCommand) -> bool {
        self.hand_over(Arc::new(Event::RemoteCommand(command))) > 0
    }

    /// The devices of this account with a subscription open now, each once.
    pub fn listening_devices(&self, user_id: &str) -> Vec<String> {
        let mut devices: Vec<String> = self
            .inner
            .entries()
            .values()
            .filter(|entry| entry.listener.user_id == user_id)
            .map(|entry| entry.listener.device_id.clone())
            .collect();
        devices.sort();
        devices.dedup();
        devices
    }

    /// Whether this device has a subscription open now.
    pub fn is_listening(&self, device_id: &str) -> bool {
        self.inner
            .entries()
            .values()
            .any(|entry| entry.listener.device_id == device_id)
    }

    /// Queues an event for every subscription it's for, and says how many took it.
    fn hand_over(&self, event: Arc<Event>) -> usize {
        let only_profile = match &*event {
            Event::WatchStateChanged { profile_id, .. } => Some(profile_id.clone()),
            _ => None,
        };
        let only_device = match &*event {
            Event::RemoteCommand(command) => Some(command.target_device_id.clone()),
            _ => None,
        };
        let mut queued = 0;
        self.inner.entries().retain(|_, entry| {
            if only_profile
                .as_ref()
                .is_some_and(|p| *p != entry.listener.profile_id)
                || only_device
                    .as_ref()
                    .is_some_and(|d| *d != entry.listener.device_id)
            {
                return true;
            }
            match entry.sender.try_send(event.clone()) {
                Ok(()) => {
                    queued += 1;
                    true
                }
                Err(TrySendError::Full(_)) => {
                    entry.closer.close(CloseReason::TooSlow);
                    false
                }
                Err(TrySendError::Closed(_)) => false,
            }
        });
        queued
    }

    /// Closes this device's subscription, if it has one. Returns how many closed.
    pub fn close_device(&self, device_id: &str, reason: CloseReason) -> usize {
        self.inner
            .close_where(reason, |listener| listener.device_id == device_id)
    }

    /// Closes every subscription of this account's devices, but `except`. Returns how many closed.
    pub fn close_user(&self, user_id: &str, except: Option<&str>, reason: CloseReason) -> usize {
        self.inner.close_where(reason, |listener| {
            listener.user_id == user_id && Some(listener.device_id.as_str()) != except
        })
    }

    /// Closes every subscription. Returns how many closed.
    pub fn close_all(&self, reason: CloseReason) -> usize {
        self.inner.close_where(reason, |_| true)
    }

    /// How many subscriptions are open now.
    pub fn subscriptions(&self) -> usize {
        self.inner.entries().len()
    }
}

/// What [`Subscription::next`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    /// An event.
    Event(Arc<Event>),
    /// The subscription was closed, for this reason.
    Closed(CloseReason),
}

/// One device listening. Dropping it stops the listening.
pub struct Subscription {
    id: u64,
    listener: Listener,
    inner: Arc<Inner>,
    receiver: mpsc::Receiver<Arc<Event>>,
    closer: Arc<Closer>,
}

impl Subscription {
    /// Who it's for.
    pub fn listener(&self) -> &Listener {
        &self.listener
    }

    /// The next event, or why it was closed. Once it's closed, events still queued aren't handed
    /// over. Safe to cancel.
    pub async fn next(&mut self) -> Next {
        tokio::select! {
            biased;
            () = self.closer.token.cancelled() => Next::Closed(self.reason()),
            event = self.receiver.recv() => match event {
                Some(event) => Next::Event(event),
                // The bus only drops a sender after closing it.
                None => Next::Closed(self.reason()),
            },
        }
    }

    /// Waits until it's closed, and says why.
    pub async fn closed(&self) -> CloseReason {
        self.closer.token.cancelled().await;
        self.reason()
    }

    /// Whether it's closed.
    pub fn is_closed(&self) -> bool {
        self.closer.token.is_cancelled()
    }

    fn reason(&self) -> CloseReason {
        self.closer
            .reason
            .get()
            .copied()
            .unwrap_or(CloseReason::ServerStopping)
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.inner.entries().remove(&self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listener(user: &str, profile: &str, device: &str) -> Listener {
        Listener {
            user_id: user.into(),
            profile_id: profile.into(),
            device_id: device.into(),
        }
    }

    fn progress(n: u64) -> Event {
        Event::ScanProgressed(ScanProgress {
            library_id: "lib_1".into(),
            job_id: None,
            state: ScanState::Running,
            files_seen: n,
            files_done: n,
            files_expected: None,
        })
    }

    async fn event(sub: &mut Subscription) -> Event {
        match sub.next().await {
            Next::Event(event) => (*event).clone(),
            other => panic!("expected an event, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_reader_that_falls_behind_is_dropped_at_the_queue_bound_and_others_are_not() {
        let bus = Bus::new(4);
        let mut keeping_up = bus.subscribe(listener("u1", "p1", "d1"));
        let mut behind = bus.subscribe(listener("u2", "p2", "d2"));
        for n in 0..4 {
            bus.publish(progress(n));
            assert_eq!(event(&mut keeping_up).await, progress(n));
        }
        // Four queued for the one not reading: full, but not over.
        assert!(!behind.is_closed());
        assert_eq!(bus.subscriptions(), 2);
        bus.publish(progress(4));
        assert!(behind.is_closed());
        assert_eq!(bus.subscriptions(), 1);
        assert_eq!(behind.next().await, Next::Closed(CloseReason::TooSlow));
        assert_eq!(event(&mut keeping_up).await, progress(4));
        // Nothing more reaches the dropped one, however much is published.
        for n in 5..100 {
            bus.publish(progress(n));
            assert_eq!(event(&mut keeping_up).await, progress(n));
        }
        assert_eq!(bus.subscriptions(), 1);
    }

    #[tokio::test]
    async fn watch_state_goes_only_to_its_own_profile() {
        let bus = Bus::new(8);
        let mut mine = bus.subscribe(listener("u1", "p1", "d1"));
        let mut theirs = bus.subscribe(listener("u1", "p2", "d2"));
        let changed = Event::WatchStateChanged {
            profile_id: "p1".into(),
            by_device_id: "d9".into(),
        };
        bus.publish(changed.clone());
        bus.publish(progress(1));
        assert_eq!(event(&mut mine).await, changed);
        assert_eq!(event(&mut theirs).await, progress(1));
    }

    #[tokio::test]
    async fn a_device_has_one_subscription_and_closing_finds_the_right_ones() {
        let bus = Bus::new(8);
        let mut first = bus.subscribe(listener("u1", "p1", "d1"));
        let second = bus.subscribe(listener("u1", "p1", "d1"));
        assert!(first.is_closed(), "the first is replaced at once");
        assert_eq!(first.next().await, Next::Closed(CloseReason::Replaced));
        assert_eq!(bus.subscriptions(), 1);
        let other = bus.subscribe(listener("u1", "p1", "d2"));
        let stranger = bus.subscribe(listener("u2", "p3", "d3"));
        assert_eq!(bus.close_user("u1", Some("d2"), CloseReason::SignedOut), 1);
        assert_eq!(second.closed().await, CloseReason::SignedOut);
        assert!(!other.is_closed());
        assert_eq!(bus.close_device("d2", CloseReason::SignedOut), 1);
        assert!(other.is_closed());
        assert!(!stranger.is_closed());
        assert_eq!(bus.close_all(CloseReason::ServerStopping), 1);
        assert_eq!(stranger.closed().await, CloseReason::ServerStopping);
        assert_eq!(bus.subscriptions(), 0);
    }

    #[tokio::test]
    async fn a_command_goes_only_to_its_target_device() {
        let bus = Bus::new(8);
        let mut tv = bus.subscribe(listener("u1", "p1", "tv"));
        let mut phone = bus.subscribe(listener("u1", "p1", "phone"));
        let mut stranger = bus.subscribe(listener("u2", "p2", "other"));
        let command = RemoteCommand {
            command_id: "cmd_1".into(),
            target_device_id: "tv".into(),
            from_device_id: "phone".into(),
            answer_by_ms: 0,
            action: RemoteAction::Pause {
                session_id: "s1".into(),
            },
        };
        assert!(bus.send_command(command.clone()));
        bus.publish(progress(1));
        assert_eq!(event(&mut tv).await, Event::RemoteCommand(command.clone()));
        assert_eq!(event(&mut phone).await, progress(1));
        assert_eq!(event(&mut stranger).await, progress(1));
        assert_eq!(bus.listening_devices("u1"), vec!["phone", "tv"]);
        assert!(bus.is_listening("tv"));
        drop(tv);
        assert!(!bus.is_listening("tv"));
        assert!(
            !bus.send_command(command),
            "nobody listening on that device"
        );
    }

    #[tokio::test]
    async fn dropping_a_subscription_stops_it() {
        let bus = Bus::new(8);
        let sub = bus.subscribe(listener("u1", "p1", "d1"));
        assert_eq!(bus.subscriptions(), 1);
        drop(sub);
        assert_eq!(bus.subscriptions(), 0);
        bus.publish(progress(1));
    }
}
