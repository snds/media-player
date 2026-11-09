//! What the event channel brings into the core (CORE-022), kept for the `LiveEvents` screen.
//!
//! Events reach here two ways, and are handled the same:
//!
//! - A host that holds the WebSocket itself, such as a browser, passes each text message with
//!   `Action::ServerEvent` and its connection state with `Action::EventChannel`.
//! - The core's own channel on native targets (`core_api_client::events::EventChannel`) hands
//!   events to the facade through its `EventSink`, which `Core` implements.
//!
//! Rules:
//!
//! - `watch_state.changed` means another device changed this profile's watch state: the core
//!   wants a sync pull, and the sync status screen changes too. So does a reconnect, since the
//!   server keeps no events for a closed connection.
//! - `library.scan_progressed` keeps the latest progress per library.
//! - `library.items_changed` adds its items to a list of at most [`MAX_CHANGED_ITEMS`], oldest
//!   dropped first. Screens fetch the items again to show them; the server is the truth.
//! - A type or version this build doesn't read is counted and skipped. A message that isn't a
//!   valid event is counted and logged, with no part of its text.

use crate::types::*;
use core_api_client::events::{ChannelState, LiveEvent, ReceivedEvent, StopReason};
use core_api_client::generated as api;
use std::collections::{BTreeMap, VecDeque};

/// The most changed items the screen keeps.
pub const MAX_CHANGED_ITEMS: usize = 100;

/// What changed, so the facade can name the screens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Touched {
    pub live: bool,
    pub sync_status: bool,
}

#[derive(Debug)]
pub(crate) struct LiveState {
    channel: EventChannelState,
    scans: BTreeMap<String, ScanProgressView>,
    changed: VecDeque<ChangedItemView>,
    sync_pulls_wanted: u32,
    ignored: u32,
    rejected: u32,
    /// The channel has been open before, so the next open is a reconnect.
    was_connected: bool,
}

impl Default for LiveState {
    fn default() -> LiveState {
        LiveState {
            channel: EventChannelState::Offline,
            scans: BTreeMap::new(),
            changed: VecDeque::new(),
            sync_pulls_wanted: 0,
            ignored: 0,
            rejected: 0,
            was_connected: false,
        }
    }
}

fn clamp(n: u64) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn kind_name(kind: api::ItemKindView) -> &'static str {
    match kind {
        api::ItemKindView::Movie => "movie",
        api::ItemKindView::Show => "show",
        api::ItemKindView::Season => "season",
        api::ItemKindView::Episode => "episode",
        api::ItemKindView::Other => "other",
    }
}

/// The facade's state for a state of the core's own channel.
pub(crate) fn channel_state(state: &ChannelState) -> EventChannelState {
    match state {
        ChannelState::Connecting { attempt: 0 } => EventChannelState::Connecting,
        ChannelState::Connecting { .. } | ChannelState::Waiting { .. } => {
            EventChannelState::Reconnecting
        }
        ChannelState::Connected { .. } => EventChannelState::Connected,
        ChannelState::Stopped(StopReason::Closed) => EventChannelState::Offline,
        ChannelState::Stopped(StopReason::SignedOut) => EventChannelState::SignedOut,
        ChannelState::Stopped(StopReason::Replaced) => EventChannelState::Replaced,
        ChannelState::Stopped(StopReason::NotSignedIn) => EventChannelState::NotSignedIn,
        ChannelState::Stopped(StopReason::Forbidden | StopReason::Unsupported(_)) => {
            EventChannelState::Refused
        }
    }
}

impl LiveState {
    pub(crate) fn event(&mut self, event: &ReceivedEvent) -> Touched {
        let mut touched = Touched {
            live: true,
            sync_status: false,
        };
        match &event.event {
            LiveEvent::WatchStateChanged(_) => {
                self.sync_pulls_wanted = self.sync_pulls_wanted.saturating_add(1);
                touched.sync_status = true;
            }
            LiveEvent::ScanProgressed(scan) => {
                let state = match scan.state {
                    api::ScanStateView::Running => ScanStateView::Running,
                    api::ScanStateView::Finished => ScanStateView::Finished,
                    api::ScanStateView::Ended => ScanStateView::Ended,
                    api::ScanStateView::Other => ScanStateView::Unknown,
                };
                self.scans.insert(
                    scan.library_id.clone(),
                    ScanProgressView {
                        library_id: scan.library_id.clone(),
                        state,
                        files_seen: clamp(scan.files_seen),
                        files_done: clamp(scan.files_done),
                    },
                );
            }
            LiveEvent::ItemsChanged(items) => {
                for item in &items.items {
                    if self.changed.len() == MAX_CHANGED_ITEMS {
                        self.changed.pop_front();
                    }
                    self.changed.push_back(ChangedItemView {
                        library_id: items.library_id.clone(),
                        item_id: item.id.clone(),
                        kind: kind_name(item.kind).to_owned(),
                        parent_id: item.parent_id.clone(),
                        added: item.change == api::ItemChangeView::Added,
                    });
                }
            }
            LiveEvent::Unknown { .. } => self.ignored = self.ignored.saturating_add(1),
            // The connection's own messages show through the channel state, and a library's
            // change through the metadata cache (CORE-031).
            LiveEvent::Ready(_) | LiveEvent::Closing(_) | LiveEvent::LibraryChanged(_) => {
                touched.live = false
            }
        }
        touched
    }

    pub(crate) fn rejected(&mut self) -> Touched {
        self.rejected = self.rejected.saturating_add(1);
        Touched {
            live: true,
            sync_status: false,
        }
    }

    pub(crate) fn channel(&mut self, state: EventChannelState) -> Touched {
        let mut touched = Touched::default();
        if state == EventChannelState::Connected {
            if self.was_connected && self.channel != EventChannelState::Connected {
                // Anything sent while it was down is lost: fetch again.
                self.sync_pulls_wanted = self.sync_pulls_wanted.saturating_add(1);
                touched.sync_status = true;
            }
            self.was_connected = true;
        }
        if state != self.channel {
            self.channel = state;
            touched.live = true;
        }
        touched
    }

    pub(crate) fn view(&self) -> ViewState {
        ViewState::LiveEvents {
            channel: self.channel,
            scans: self.scans.values().cloned().collect(),
            changed_items: self.changed.iter().cloned().collect(),
            sync_pulls_wanted: self.sync_pulls_wanted,
            ignored_events: self.ignored,
            rejected_events: self.rejected,
        }
    }
}
