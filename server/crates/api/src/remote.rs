//! Remote control between a household's own devices (SRV-023): who may control whom, and the
//! commands waiting for their target's answer. The routes are in `routes/remote.rs`.
//!
//! **Who may control what.** Only devices of the same account. A grown-up's profile, on a device a
//! person signed in on or paired, may control any device of its account, a child's too. A child's
//! profile, and a TV or kiosk with nobody signed in, may control only devices and sessions of its
//! own profile. Another account's devices and sessions look as if they don't exist, so a guest,
//! which is an account of its own, can't drive a household TV (threat model TOK-15). A tool's
//! token controls nothing.
//!
//! **What still applies on the target.** A command can't get round the target's own limits.
//! `play`, `seek` and a handoff are refused when the target's profile is outside its viewing hours
//! (SRV-037), or can't reach the file by library or rating ceiling (SRV-036, SRV-291): the target's
//! profile counts, not the sender's. `pause` and `stop` only end or hold playback, so they always
//! go through. The target starts nothing on the sender's word alone: a handoff tells it what to
//! start, and it starts it with `POST /api/v1/playback/sessions` as its own profile, where every
//! check runs again.
//!
//! **Acknowledgement.** A command goes over the target's event channel and the sender's request
//! waits, at most [`ANSWER_WAIT`], for the target's answer
//! (`POST /api/v1/remote/commands/{command_id}/answer`). So the sender learns in one request that
//! it was done, that the target said it couldn't, that nobody answered, or that the target isn't
//! connected at all. Waiting commands are kept in memory, at most [`MAX_WAITING`] in all and
//! [`MAX_WAITING_PER_DEVICE`] per sender, and each goes when its sender stops waiting, however
//! that happens.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::StatusCode;
use mp_auth::policy::{Principal, Role};
use tokio::sync::oneshot;

use crate::events::Events;
use crate::problem::ApiError;

/// How long a sender waits for its target's answer (working number). A target on the home network
/// answers in milliseconds; this is for one that's busy, or gone without closing its channel. It
/// sits inside J13's 3 s for a handoff.
pub const ANSWER_WAIT: Duration = Duration::from_secs(3);
/// Commands waiting at once, across the server. Each is small, but there must be a ceiling.
pub(crate) const MAX_WAITING: usize = 1024;
/// Commands one sender may have waiting at once.
pub(crate) const MAX_WAITING_PER_DEVICE: usize = 8;

/// What a target said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    /// It did it.
    Done,
    /// It couldn't.
    Failed,
}

struct Pending {
    target_device_id: String,
    from_device_id: String,
    answer: oneshot::Sender<Answer>,
}

/// Commands waiting for an answer.
pub(crate) struct Waiting {
    pending: Mutex<HashMap<String, Pending>>,
    wait_ms: AtomicU64,
}

impl Default for Waiting {
    fn default() -> Self {
        Self {
            pending: Mutex::default(),
            wait_ms: AtomicU64::new(ANSWER_WAIT.as_millis() as u64),
        }
    }
}

impl Waiting {
    fn pending(&self) -> std::sync::MutexGuard<'_, HashMap<String, Pending>> {
        self.pending.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// How long a sender waits.
    pub(crate) fn wait(&self) -> Duration {
        Duration::from_millis(self.wait_ms.load(Ordering::Relaxed))
    }

    pub(crate) fn set_wait(&self, wait: Duration) {
        self.wait_ms
            .store(wait.as_millis() as u64, Ordering::Relaxed);
    }

    /// Takes an answer for a command, from the device it was for. `false` if there's no such
    /// command waiting for this device: it was answered already, its sender stopped waiting, or it
    /// was for another device.
    pub(crate) fn answer(&self, command_id: &str, device_id: &str, answer: Answer) -> bool {
        let mut pending = self.pending();
        if pending
            .get(command_id)
            .is_none_or(|p| p.target_device_id != device_id)
        {
            return false;
        }
        let Some(found) = pending.remove(command_id) else {
            return false;
        };
        // The sender may have stopped waiting just now. The answer still counts as taken.
        let _ = found.answer.send(answer);
        true
    }

    /// How many are waiting, for tests.
    #[cfg(test)]
    fn len(&self) -> usize {
        self.pending().len()
    }
}

/// A command whose answer this sender is waiting for. Dropping it stops the wait.
pub(crate) struct Expected {
    events: Arc<Events>,
    /// The command's ID.
    pub command_id: String,
    receiver: oneshot::Receiver<Answer>,
}

impl Expected {
    /// Starts waiting for a command from one device to another. `None` when too many are waiting.
    pub(crate) fn new(
        events: &Arc<Events>,
        from_device_id: &str,
        target_device_id: &str,
    ) -> Option<Self> {
        let (sender, receiver) = oneshot::channel();
        let command_id = format!("cmd_{}", ulid::Ulid::generate());
        {
            let mut pending = events.commands.pending();
            let from_this_device = pending
                .values()
                .filter(|p| p.from_device_id == from_device_id)
                .count();
            if pending.len() >= MAX_WAITING || from_this_device >= MAX_WAITING_PER_DEVICE {
                return None;
            }
            pending.insert(
                command_id.clone(),
                Pending {
                    target_device_id: target_device_id.to_owned(),
                    from_device_id: from_device_id.to_owned(),
                    answer: sender,
                },
            );
        }
        Some(Self {
            events: events.clone(),
            command_id,
            receiver,
        })
    }

    /// The target's answer, or `None` if none came within `wait`.
    pub(crate) async fn answer(&mut self, wait: Duration) -> Option<Answer> {
        tokio::time::timeout(wait, &mut self.receiver)
            .await
            .ok()?
            .ok()
    }
}

impl Drop for Expected {
    fn drop(&mut self) {
        self.events.commands.pending().remove(&self.command_id);
    }
}

/// Why a device may not control another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// Another account's: to this caller it isn't there.
    Gone,
    /// The same account's, but not this caller's to control.
    NotAllowed,
}

/// Whether `sender` may control a device or session of this account and profile.
pub(crate) fn may_control(
    sender: &Principal,
    target_user_id: &str,
    target_profile_id: &str,
) -> Result<(), Refusal> {
    if target_user_id != sender.user_id {
        return Err(Refusal::Gone);
    }
    match sender.effective_role() {
        Role::Owner | Role::Admin | Role::Curator | Role::Member | Role::Guest => Ok(()),
        Role::Child | Role::Device if target_profile_id == sender.profile_id => Ok(()),
        Role::Child | Role::Device | Role::Automation => Err(Refusal::NotAllowed),
    }
}

/// The answer for a refusal.
pub(crate) fn refused(refusal: Refusal) -> ApiError {
    match refusal {
        Refusal::Gone => target_gone(),
        Refusal::NotAllowed => ApiError::new(
            StatusCode::FORBIDDEN,
            "REMOTE.NOT_ALLOWED",
            "This device can't control that one.",
        ),
    }
}

/// The session or device isn't there: it ended, was signed out, or belongs to another account.
pub(crate) fn target_gone() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "REMOTE.TARGET_GONE",
        "That device or session isn't there any more.",
    )
}

pub(crate) fn not_listening() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "REMOTE.TARGET_NOT_LISTENING",
        "That device isn't connected now. Open the app on it and try again.",
    )
    .retryable()
}

pub(crate) fn outside_time_window() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "REMOTE.TARGET_OUTSIDE_TIME_WINDOW",
        "That device's profile is outside its viewing hours.",
    )
}

pub(crate) fn cant_play() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "REMOTE.TARGET_CANT_PLAY",
        "That device's profile can't play this.",
    )
}

pub(crate) fn no_answer() -> ApiError {
    ApiError::new(
        StatusCode::GATEWAY_TIMEOUT,
        "REMOTE.NO_ANSWER",
        "That device didn't answer in time.",
    )
    .retryable()
}

pub(crate) fn failed() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "REMOTE.COMMAND_FAILED",
        "That device said it couldn't do it.",
    )
}

pub(crate) fn command_not_found() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "REMOTE.COMMAND_NOT_FOUND",
        "No command is waiting for this device's answer under that ID.",
    )
}

/// Too many commands waiting: one sender's, or the server's.
pub(crate) fn busy() -> ApiError {
    ApiError::new(
        StatusCode::TOO_MANY_REQUESTS,
        crate::rate_limit::RATE_LIMITED,
        "Too many commands are waiting for an answer. Wait a moment and try again.",
    )
    .with_retry_after(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::EventSettings;
    use mp_auth::policy::DeviceScope;

    fn principal(
        user: &str,
        profile: &str,
        role: Role,
        child: bool,
        scope: DeviceScope,
    ) -> Principal {
        Principal {
            user_id: user.into(),
            account_role: role,
            profile_id: profile.into(),
            profile_sync_id: 1,
            is_child_profile: child,
            rating_ceiling_age: child.then_some(10),
            all_libraries: !child,
            device_id: "dev".into(),
            device_scope: scope,
            fresh_auth_at_ms: None,
            outside_time_window: false,
            token_scopes: None,
        }
    }

    #[test]
    fn only_the_same_account_and_a_child_only_its_own_profile() {
        let full = DeviceScope::Full;
        let parent = principal("u1", "p1", Role::Member, false, full);
        assert_eq!(may_control(&parent, "u1", "p1"), Ok(()));
        assert_eq!(
            may_control(&parent, "u1", "kid"),
            Ok(()),
            "a parent pauses the kid's TV"
        );
        assert_eq!(may_control(&parent, "u2", "p9"), Err(Refusal::Gone));
        let guest = principal("g", "pg", Role::Guest, false, full);
        assert_eq!(may_control(&guest, "u1", "p1"), Err(Refusal::Gone));
        // A child's profile on a member's account: its own profile's devices only.
        let kid = principal("u1", "kid", Role::Member, true, DeviceScope::Viewing);
        assert_eq!(may_control(&kid, "u1", "kid"), Ok(()));
        assert_eq!(may_control(&kid, "u1", "p1"), Err(Refusal::NotAllowed));
        assert_eq!(may_control(&kid, "u2", "kid"), Err(Refusal::Gone));
        // A kiosk with nobody signed in is held the same way.
        let kiosk = principal("u1", "p1", Role::Owner, false, DeviceScope::Unattended);
        assert_eq!(may_control(&kiosk, "u1", "p1"), Ok(()));
        assert_eq!(may_control(&kiosk, "u1", "p2"), Err(Refusal::NotAllowed));
        let tool = principal("u1", "p1", Role::Automation, false, full);
        assert_eq!(may_control(&tool, "u1", "p1"), Err(Refusal::NotAllowed));
    }

    #[tokio::test]
    async fn an_answer_counts_only_from_its_target_and_once_and_waits_are_bounded() {
        let events = Arc::new(Events::new(EventSettings::default()));
        let mut expected = Expected::new(&events, "phone", "tv").unwrap();
        let id = expected.command_id.clone();
        assert!(
            !events.commands.answer(&id, "phone", Answer::Done),
            "not its target"
        );
        assert!(events.commands.answer(&id, "tv", Answer::Failed));
        assert!(
            !events.commands.answer(&id, "tv", Answer::Done),
            "answered already"
        );
        assert_eq!(
            expected.answer(Duration::from_secs(1)).await,
            Some(Answer::Failed)
        );
        drop(expected);
        assert_eq!(events.commands.len(), 0);

        // No answer: the wait ends, and dropping it forgets the command.
        let mut silent = Expected::new(&events, "phone", "tv").unwrap();
        assert_eq!(silent.answer(Duration::from_millis(20)).await, None);
        let id = silent.command_id.clone();
        drop(silent);
        assert!(!events.commands.answer(&id, "tv", Answer::Done));

        // One sender has a few waiting at most.
        let held: Vec<Expected> = (0..MAX_WAITING_PER_DEVICE)
            .map(|_| Expected::new(&events, "phone", "tv").unwrap())
            .collect();
        assert!(Expected::new(&events, "phone", "tv").is_none());
        assert!(Expected::new(&events, "laptop", "tv").is_some());
        drop(held);
        assert!(Expected::new(&events, "phone", "tv").is_some());
    }
}
