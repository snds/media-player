//! Who each playback session belongs to (SRV-273).
//!
//! Being signed in isn't enough to reach a session. It belongs to one account and profile, recorded when
//! it's registered, and reads go only to that account and profile, on any of their devices. To anyone
//! else it doesn't exist, so an ID reveals nothing. A session that was never registered can't be reached
//! at all, and neither can anything on a server with no FFmpeg.
//!
//! Sessions can't be started through the API yet. That's SRV-060, which calls [`Playback::manager`] to
//! start one and [`Playback::register_session`] to give it its owner.
//!
//! Owners are kept in memory, like the sessions themselves. A restart loses both.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mp_auth::policy::Principal;
use mp_transcode::SessionManager;

/// How often a running Matroska stream checks that its device is still signed in. SRV-035 gives a
/// revoked device 60 seconds, and two checks fit in that (working number).
pub const STREAM_RECHECK_EVERY: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq)]
struct Owner {
    user_id: String,
    profile_id: String,
}

/// Why a session couldn't be given an owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegisterError {
    /// The manager has no session with that ID.
    NoSuchSession,
    /// It has an owner already, and an owner can't be replaced.
    AlreadyOwned,
}

/// Playback sessions, and who each one belongs to.
pub struct Playback {
    manager: Option<Arc<SessionManager>>,
    owners: Mutex<HashMap<String, Owner>>,
    stream_recheck: Duration,
}

impl Playback {
    /// For a server that can run FFmpeg.
    pub fn new(manager: Arc<SessionManager>) -> Self {
        Self {
            manager: Some(manager),
            owners: Mutex::default(),
            stream_recheck: STREAM_RECHECK_EVERY,
        }
    }

    /// For a server with no usable FFmpeg. Every session answers as if it doesn't exist.
    pub fn without_ffmpeg() -> Self {
        Self {
            manager: None,
            owners: Mutex::default(),
            stream_recheck: STREAM_RECHECK_EVERY,
        }
    }

    /// With this time between a running stream's checks, so a test takes seconds and not minutes.
    pub fn with_stream_recheck(mut self, every: Duration) -> Self {
        self.stream_recheck = every;
        self
    }

    /// The sessions, for starting one. `None` on a server with no usable FFmpeg.
    pub fn manager(&self) -> Option<&Arc<SessionManager>> {
        self.manager.as_ref()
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
        let mut owners = self
            .owners
            .lock()
            .map_err(|_| RegisterError::AlreadyOwned)?;
        if owners.contains_key(session_id) {
            return Err(RegisterError::AlreadyOwned);
        }
        owners.insert(
            session_id.to_owned(),
            Owner {
                user_id: owner.user_id.clone(),
                profile_id: owner.profile_id.clone(),
            },
        );
        Ok(())
    }

    /// The manager, if this caller may reach this session. Being refused and there being no session
    /// come out the same, on purpose.
    pub(crate) fn reachable_by(
        &self,
        session_id: &str,
        caller: &Principal,
    ) -> Option<Arc<SessionManager>> {
        let manager = self.manager.as_ref()?;
        let owners = self.owners.lock().ok()?;
        let owner = owners.get(session_id)?;
        (owner.user_id == caller.user_id && owner.profile_id == caller.profile_id)
            .then(|| manager.clone())
    }

    pub(crate) fn stream_recheck(&self) -> Duration {
        self.stream_recheck
    }

    /// Forgets the owners of sessions that have gone.
    pub(crate) fn forget_gone(&self) {
        let Some(manager) = &self.manager else { return };
        if let Ok(mut owners) = self.owners.lock() {
            owners.retain(|id, _| manager.get(id).is_some());
        }
    }

    /// Stops sessions idle for longer than `limit`. Returns how many.
    pub async fn reap_idle(&self, limit: Duration) -> usize {
        let Some(manager) = &self.manager else {
            return 0;
        };
        let reaped = manager.reap_idle(limit).await;
        self.forget_gone();
        reaped
    }

    /// Stops everything, for shutdown. Running streams end as incomplete responses.
    pub async fn stop_all(&self) {
        if let Some(manager) = &self.manager {
            manager.stop_all().await;
        }
        self.forget_gone();
    }
}
