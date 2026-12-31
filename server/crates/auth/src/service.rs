//! Setup, password sign-in, tokens and devices.

use std::sync::Arc;

use mp_db::{
    Db, DbError, FirstDevice, NewAudit, NewDevice, NewProfile, NewToken, NewUser, ProfileRow,
    SessionRow, UserRow, now_ms,
};
use tokio::sync::{OnceCell, Semaphore};

use crate::media_links::MediaLinkKeys;
use crate::policy::{DeviceScope, Permission, Principal, Role};
use crate::secret::{
    ACCESS_PREFIX, REFRESH_PREFIX, hash_password, hash_token, new_token, verify_password,
};
use crate::time_windows::{self, ServerZone};
use crate::{AuthError, address_group, device_flow};

/// Access tokens last 15 minutes (working number). Revocation doesn't wait for this: each request
/// looks the token up (threat model T-6).
pub const ACCESS_TOKEN_LIFE_SECS: i64 = 15 * 60;
/// Refresh tokens last 90 days and renew on each use (working number).
pub const REFRESH_TOKEN_LIFE_SECS: i64 = 90 * 24 * 60 * 60;
/// How long a password check counts as fresh for risky actions (threat model T-2, working number).
pub const FRESH_CHECK_LIFE_MS: i64 = 10 * 60 * 1000;

const MINUTE_MS: i64 = 60 * 1000;
pub(crate) const THROTTLE_WINDOW_MS: i64 = 15 * MINUTE_MS;
pub(crate) const THROTTLE_LOCK_MS: i64 = 15 * MINUTE_MS;
/// SRV-032's number, counted per account and address together (threat model TOK-10).
const FAILURES_PER_ACCOUNT_AND_ADDRESS: i64 = 10;
/// An account-wide cap, so many addresses can't take unlimited guesses at one account. A botnet
/// could still use this to lock an account, and local recovery clears it (working number).
const FAILURES_PER_ACCOUNT: i64 = 50;
/// A cap per address, for one address trying many accounts (working number).
const FAILURES_PER_ADDRESS: i64 = 100;
const FAILURES_FOR_SETUP_CODE: i64 = 10;
/// A PIN has as few as 10,000 values, so it gets half SRV-032's count per profile and address, and a
/// cap per profile across every address (SRV-037, working numbers). Experience/05 S7 suggested 5.
pub(crate) const PIN_FAILURES_PER_PROFILE_AND_ADDRESS: i64 = 5;
pub(crate) const PIN_FAILURES_PER_PROFILE: i64 = 10;
pub(crate) const PIN_FAILURES_PER_ADDRESS: i64 = FAILURES_PER_ADDRESS;
/// At most this many password hashes run at once. Each takes 19 MiB, so this bounds memory use.
const CONCURRENT_HASHES: usize = 4;

const MIN_PASSWORD_CHARS: usize = 12;
const MAX_PASSWORD_BYTES: usize = 1024;
const MAX_USERNAME_CHARS: usize = 64;
const MAX_NAME_CHARS: usize = 100;

/// Tokens, returned once and never stored in this form.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct IssuedTokens {
    pub access_token: String,
    pub refresh_token: String,
    pub device_id: String,
    /// The number this device writes sync events under. The first one it was given.
    pub sync_device_id: i64,
    pub profile_id: String,
    pub profile_sync_id: i64,
}

/// What a device says about itself. Untrusted text.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct DeviceInfo {
    pub name: String,
    pub platform: String,
}

/// First-run owner creation.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct SetupRequest {
    pub username: String,
    pub password: String,
    pub display_name: Option<String>,
    pub device: DeviceInfo,
}

/// The sign-in operations. Cheap to clone.
#[derive(Clone)]
pub struct Auth {
    pub(crate) db: Db,
    hash_slots: Arc<Semaphore>,
    decoy_hash: Arc<OnceCell<String>>,
    media_links: Arc<MediaLinkKeys>,
    zone: ServerZone,
    pub(crate) ceremonies: Arc<crate::passkeys::Ceremonies>,
}

pub(crate) fn invalid(field: &'static str, code: &'static str, message: String) -> AuthError {
    AuthError::Invalid {
        field,
        code,
        message,
    }
}

pub(crate) fn clean_username(text: &str) -> Result<String, AuthError> {
    let name = text.trim().to_lowercase();
    let fine = !name.is_empty()
        && name.chars().count() <= MAX_USERNAME_CHARS
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '@'));
    if fine {
        Ok(name)
    } else {
        Err(invalid(
            "username",
            "REQUEST.OUT_OF_RANGE",
            format!(
                "`username` must have 1 to {MAX_USERNAME_CHARS} letters, digits or . _ - @ characters."
            ),
        ))
    }
}

pub(crate) fn clean_name(field: &'static str, text: &str) -> Result<String, AuthError> {
    let name: String = text.trim().chars().filter(|c| !c.is_control()).collect();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        return Err(invalid(
            field,
            "REQUEST.OUT_OF_RANGE",
            format!("`{field}` must have between 1 and {MAX_NAME_CHARS} characters."),
        ));
    }
    Ok(name)
}

pub(crate) fn check_new_password(password: &str, username: &str) -> Result<(), AuthError> {
    if password.chars().count() < MIN_PASSWORD_CHARS || password.len() > MAX_PASSWORD_BYTES {
        return Err(invalid(
            "password",
            "AUTH.PASSWORD_TOO_SHORT",
            format!("Passwords need at least {MIN_PASSWORD_CHARS} characters."),
        ));
    }
    if password.trim().to_lowercase() == username {
        return Err(invalid(
            "password",
            "AUTH.PASSWORD_IS_USERNAME",
            "A password can't be the same as the username.".to_string(),
        ));
    }
    Ok(())
}

pub(crate) fn clean_device(device: &DeviceInfo) -> Result<DeviceInfo, AuthError> {
    Ok(DeviceInfo {
        name: clean_name("device_name", &device.name)?,
        platform: clean_name("platform", &device.platform)?,
    })
}

/// A pair of new tokens, and what to store for them.
pub(crate) fn new_pair(now: i64) -> Result<(String, String, Vec<NewToken>), AuthError> {
    let access = new_token(ACCESS_PREFIX)?;
    let refresh = new_token(REFRESH_PREFIX)?;
    let stored = vec![
        NewToken {
            token_hash: hash_token(&access),
            kind: "access",
            expires_at_ms: now + ACCESS_TOKEN_LIFE_SECS * 1000,
        },
        NewToken {
            token_hash: hash_token(&refresh),
            kind: "refresh",
            expires_at_ms: now + REFRESH_TOKEN_LIFE_SECS * 1000,
        },
    ];
    Ok((access, refresh, stored))
}

fn acct_key(username: &str) -> String {
    format!("pw:acct:{username}")
}

fn pair_key(username: &str, address: &str) -> String {
    format!("pw:pair:{username}|{}", address_group(address))
}

fn addr_key(address: &str) -> String {
    format!("pw:addr:{}", address_group(address))
}

fn retry_after(until_ms: i64, now: i64) -> u64 {
    let ms = (until_ms - now).max(0) as u64;
    ms.div_ceil(1000).max(1)
}

impl Auth {
    /// Wraps a database.
    pub fn new(db: Db) -> Self {
        Self {
            db,
            hash_slots: Arc::new(Semaphore::new(CONCURRENT_HASHES)),
            decoy_hash: Arc::new(OnceCell::new()),
            media_links: Arc::new(MediaLinkKeys::new()),
            zone: ServerZone::system(),
            ceremonies: Arc::new(crate::passkeys::Ceremonies::new()),
        }
    }

    /// The time zone profile time windows are read in (SRV-037). The computer's own until the
    /// server's config sets `server.time_zone`. Every clone shares it.
    pub fn time_zone(&self) -> &ServerZone {
        &self.zone
    }

    /// The keys for signed media links (SRV-223). Every clone shares them.
    pub fn media_links(&self) -> &MediaLinkKeys {
        &self.media_links
    }

    /// The database, for the API's reads that a scope has already limited.
    pub fn db(&self) -> &Db {
        &self.db
    }

    async fn hash_slowly(&self, password: String) -> Result<String, AuthError> {
        let _slot = self
            .hash_slots
            .acquire()
            .await
            .map_err(|e| AuthError::Internal(e.to_string()))?;
        tokio::task::spawn_blocking(move || hash_password(&password))
            .await
            .map_err(|e| AuthError::Internal(e.to_string()))?
    }

    pub(crate) async fn verify_slowly(
        &self,
        password: String,
        stored: String,
    ) -> Result<bool, AuthError> {
        let _slot = self
            .hash_slots
            .acquire()
            .await
            .map_err(|e| AuthError::Internal(e.to_string()))?;
        tokio::task::spawn_blocking(move || verify_password(&password, &stored))
            .await
            .map_err(|e| AuthError::Internal(e.to_string()))
    }

    pub(crate) async fn hash_new_password(&self, password: &str) -> Result<String, AuthError> {
        self.hash_slowly(password.to_string()).await
    }

    /// A hash nobody's password matches. Checking against it means an unknown username takes as
    /// long as a known one, so timing doesn't reveal which usernames exist.
    async fn decoy(&self) -> Result<String, AuthError> {
        self.decoy_hash
            .get_or_try_init(|| async {
                let password = crate::secret::new_token("decoy")?;
                self.hash_slowly(password).await
            })
            .await
            .cloned()
    }

    /// Creates the owner, and signs them in on this device. The caller has checked the setup code.
    /// A second attempt fails, because the database allows one owner.
    pub async fn create_owner(&self, request: SetupRequest) -> Result<IssuedTokens, AuthError> {
        let username = clean_username(&request.username)?;
        check_new_password(&request.password, &username)?;
        let device = clean_device(&request.device)?;
        let display_name = match request.display_name.as_deref() {
            Some(name) => clean_name("display_name", name)?,
            None => username.clone(),
        };
        let password_hash = self.hash_slowly(request.password).await?;
        let now = now_ms();
        let (access_token, refresh_token, tokens) = new_pair(now)?;
        let created = self
            .db
            .create_user(
                NewUser {
                    username,
                    display_name: display_name.clone(),
                    role: Role::Owner.as_str().to_string(),
                    password_hash: Some(password_hash),
                    parent_user_id: None,
                },
                NewProfile {
                    name: display_name,
                    is_child: false,
                    rating_ceiling_age: None,
                    all_libraries: true,
                },
                Some(FirstDevice {
                    device: NewDevice {
                        name: device.name,
                        platform: device.platform,
                        scope: DeviceScope::Full.as_str().to_string(),
                        fresh_auth_at_ms: Some(now),
                    },
                    tokens,
                }),
            )
            .await
            .map_err(|e| match e {
                DbError::Conflict => AuthError::SetupDone,
                other => other.into(),
            })?;
        let (device_id, sync_device_id) = created
            .device
            .ok_or_else(|| AuthError::Internal("setup made no device".into()))?;
        self.db
            .audit(NewAudit {
                actor_user_id: Some(&created.user.id),
                actor_device_id: Some(&device_id),
                action: "setup.owner_created",
                target_id: Some(&created.user.id),
                detail_json: None,
            })
            .await?;
        Ok(IssuedTokens {
            access_token,
            refresh_token,
            device_id,
            sync_device_id,
            profile_id: created.profile.id,
            profile_sync_id: created.profile.sync_id,
        })
    }

    /// Refuses when any of these keys is locked.
    pub(crate) async fn check_locks(&self, keys: &[&str], now: i64) -> Result<(), AuthError> {
        for key in keys {
            if let Some(until) = self.db.throttle_locked_until(key, now).await? {
                return Err(AuthError::Locked {
                    retry_after_secs: retry_after(until, now),
                });
            }
        }
        Ok(())
    }

    /// Counts one failure against a simple per-key limit.
    pub(crate) async fn count_failure(
        &self,
        key: &str,
        max: i64,
        now: i64,
    ) -> Result<bool, AuthError> {
        Ok(self
            .db
            .throttle_record_failure(key, now, THROTTLE_WINDOW_MS, max, THROTTLE_LOCK_MS)
            .await?
            .newly_locked)
    }

    /// Whether a setup attempt from this address may go ahead. Call before checking the code.
    pub async fn check_setup_throttle(&self, address: &str) -> Result<(), AuthError> {
        let key = format!("setup:{}", address_group(address));
        self.check_locks(&[&key], now_ms()).await
    }

    /// Counts a wrong setup code from this address.
    pub async fn record_setup_failure(&self, address: &str) -> Result<(), AuthError> {
        let key = format!("setup:{}", address_group(address));
        self.count_failure(&key, FAILURES_FOR_SETUP_CODE, now_ms())
            .await?;
        Ok(())
    }

    /// Password sign-in.
    ///
    /// Failures count per account and address together, so someone elsewhere guessing badly can't
    /// lock the real owner out from their own address (threat model TOK-10). A locked pair stays
    /// locked even for the right password. `address` is the socket's peer, or the client a trusted
    /// proxy names, never a header anyone else sent (threat model RA-7). An IPv6 address counts as
    /// its /64 ([`address_group`], SRV-262).
    pub async fn sign_in_password(
        &self,
        username: &str,
        password: &str,
        address: &str,
        device: DeviceInfo,
        profile_id: Option<&str>,
    ) -> Result<IssuedTokens, AuthError> {
        let username = clean_username(username).map_err(|_| AuthError::BadCredentials)?;
        let device = clean_device(&device)?;
        if password.len() > MAX_PASSWORD_BYTES {
            return Err(AuthError::BadCredentials);
        }
        let now = now_ms();
        let pair = pair_key(&username, address);
        let account = acct_key(&username);
        let from_address = addr_key(address);
        self.check_locks(&[&pair, &account, &from_address], now)
            .await?;

        let user = self.db.user_by_username(&username).await?;
        let stored = match user.as_ref().and_then(|u| u.password_hash.clone()) {
            Some(hash) => hash,
            None => self.decoy().await?,
        };
        let matches = self.verify_slowly(password.to_string(), stored).await?;
        let usable = user
            .as_ref()
            .filter(|u| u.disabled_at_ms.is_none() && u.password_hash.is_some());
        let Some(user) = usable.filter(|_| matches) else {
            self.record_password_failure(&username, user.as_ref(), address, now)
                .await?;
            return Err(AuthError::BadCredentials);
        };
        // A success clears only this pair. Clearing the wider counters would let an attacker with
        // their own account reset them at will.
        self.db.throttle_clear(&pair).await?;

        let profile = self.profile_for_sign_in(user, profile_id).await?;
        let (access_token, refresh_token, tokens) = new_pair(now)?;
        let (device_id, sync_device_id) = self
            .db
            .create_device(
                &user.id,
                &profile.id,
                &NewDevice {
                    name: device.name,
                    platform: device.platform,
                    scope: DeviceScope::Full.as_str().to_string(),
                    fresh_auth_at_ms: Some(now),
                },
                &tokens,
            )
            .await?;
        Ok(IssuedTokens {
            access_token,
            refresh_token,
            device_id,
            sync_device_id,
            profile_id: profile.id,
            profile_sync_id: profile.sync_id,
        })
    }

    pub(crate) async fn profile_for_sign_in(
        &self,
        user: &UserRow,
        profile_id: Option<&str>,
    ) -> Result<ProfileRow, AuthError> {
        let profile = match profile_id {
            Some(id) => self.db.profile(id).await?.filter(|p| p.user_id == user.id),
            None => self.db.primary_profile(&user.id).await?,
        };
        profile.ok_or(AuthError::NotFound)
    }

    async fn record_password_failure(
        &self,
        username: &str,
        user: Option<&UserRow>,
        address: &str,
        now: i64,
    ) -> Result<(), AuthError> {
        let pair_locked = self
            .count_failure(
                &pair_key(username, address),
                FAILURES_PER_ACCOUNT_AND_ADDRESS,
                now,
            )
            .await?;
        let account_locked = self
            .count_failure(&acct_key(username), FAILURES_PER_ACCOUNT, now)
            .await?;
        self.count_failure(&addr_key(address), FAILURES_PER_ADDRESS, now)
            .await?;
        if let Some(user) = user.filter(|_| pair_locked || account_locked) {
            // SRV-032's "owner notified". No push or email exists yet, so this lands in the audit
            // log that owners and admins read. One entry per lock keeps it from becoming spam.
            let detail = serde_json::json!({"account_wide": account_locked}).to_string();
            self.db
                .audit(NewAudit {
                    action: "auth.locked_out",
                    target_id: Some(&user.id),
                    detail_json: Some(detail),
                    ..Default::default()
                })
                .await?;
            tracing::warn!(account_wide = account_locked, "a sign-in lockout started");
        }
        Ok(())
    }

    /// Resolves a bearer token to who is asking. Every request does this, so revoking a device or
    /// disabling a user takes effect on the very next request (SRV-035, threat model T-6).
    pub async fn authenticate(&self, token: &str) -> Result<Principal, AuthError> {
        if token.starts_with(crate::secret::SCOPED_PREFIX) {
            return self.authenticate_scoped(token).await;
        }
        if !token.starts_with(ACCESS_PREFIX) {
            return Err(AuthError::TokenInvalid);
        }
        let session = self
            .db
            .session_for_token(&hash_token(token))
            .await?
            .filter(|s| s.kind == "access")
            .ok_or(AuthError::TokenInvalid)?;
        let now = now_ms();
        if session.device_revoked_at_ms.is_some() || session.user_disabled_at_ms.is_some() {
            return Err(AuthError::TokenRevoked);
        }
        if session.expires_at_ms <= now {
            return Err(AuthError::TokenExpired);
        }
        if session.last_seen_at_ms < now - MINUTE_MS {
            // Only a nicety, so a busy database shouldn't fail the request.
            if let Err(error) = self.db.touch_device(&session.device_id, now).await {
                tracing::warn!(%error, "could not record when a device was last seen");
            }
        }
        self.principal_from(session)
    }

    /// Whether this device is still signed in and its account still enabled, with no token in hand.
    /// It's for a request that runs for hours, whose token has long expired by the end. Only signing
    /// out or disabling the account ends it, because a running request has no way to refresh.
    /// A device that isn't there any more isn't signed in.
    pub async fn device_is_signed_in(&self, device_id: &str) -> Result<bool, AuthError> {
        let Some(device) = self.db.device(device_id).await? else {
            return Ok(false);
        };
        if device.revoked_at_ms.is_some() {
            return Ok(false);
        }
        let user = self.db.user(&device.user_id).await?;
        Ok(user.is_some_and(|u| u.disabled_at_ms.is_none()))
    }

    /// Who a device is, with no token in hand, for a signed media link (SRV-223). It's looked up afresh
    /// each time, as a token is, so a device signed out, gone, or on a disabled account is
    /// [`AuthError::TokenRevoked`] on its very next request.
    pub async fn principal_for_device(&self, device_id: &str) -> Result<Principal, AuthError> {
        let session = self
            .db
            .session_for_device(device_id)
            .await?
            .ok_or(AuthError::TokenRevoked)?;
        if session.device_revoked_at_ms.is_some() || session.user_disabled_at_ms.is_some() {
            return Err(AuthError::TokenRevoked);
        }
        self.principal_from(session)
    }

    /// The caller a session row describes, with its time windows read now, in the server's zone.
    pub(crate) fn principal_from(&self, session: SessionRow) -> Result<Principal, AuthError> {
        let within = time_windows::allows(
            session.time_windows.as_deref(),
            jiff::Timestamp::now(),
            &self.zone.get(),
        );
        let mut principal = principal_from(session)?;
        principal.outside_time_window = !within;
        Ok(principal)
    }

    /// Swaps a refresh token for a new pair. A token that comes back after being used means two
    /// parties held it, so the device is revoked (threat model TOK-3, RFC 9700).
    pub async fn refresh(&self, refresh_token: &str) -> Result<IssuedTokens, AuthError> {
        if !refresh_token.starts_with(REFRESH_PREFIX) {
            return Err(AuthError::TokenInvalid);
        }
        let hash = hash_token(refresh_token);
        let session = self
            .db
            .session_for_token(&hash)
            .await?
            .filter(|s| s.kind == "refresh")
            .ok_or(AuthError::TokenInvalid)?;
        if session.device_revoked_at_ms.is_some() || session.user_disabled_at_ms.is_some() {
            return Err(AuthError::TokenRevoked);
        }
        let now = now_ms();
        if session.used_at_ms.is_some() {
            return self.refresh_reused(&session).await;
        }
        if session.expires_at_ms <= now {
            return Err(AuthError::TokenExpired);
        }
        let (access_token, new_refresh, tokens) = new_pair(now)?;
        let swapped = self
            .db
            .rotate_refresh_token(&hash, &session.device_id, &tokens)
            .await?;
        if !swapped {
            // Two uses raced, and this one lost. Treat it like any other reuse.
            return self.refresh_reused(&session).await;
        }
        let sync_ids = self.db.device_sync_ids(&session.device_id).await?;
        Ok(IssuedTokens {
            access_token,
            refresh_token: new_refresh,
            device_id: session.device_id,
            sync_device_id: sync_ids.first().copied().unwrap_or_default(),
            profile_id: session.profile_id,
            profile_sync_id: session.profile_sync_id,
        })
    }

    /// Signs out the device a refresh token belongs to, for a browser that holds only its refresh
    /// token, in a cookie (WEB-105). A token used already counts as reuse, exactly as in
    /// [`Auth::refresh`]: the device is revoked and the answer is [`AuthError::RefreshReused`]. A
    /// token past its expiry still signs its device out, since that only takes access away.
    pub async fn sign_out_with_refresh(&self, refresh_token: &str) -> Result<(), AuthError> {
        if !refresh_token.starts_with(REFRESH_PREFIX) {
            return Err(AuthError::TokenInvalid);
        }
        let session = self
            .db
            .session_for_token(&hash_token(refresh_token))
            .await?
            .filter(|s| s.kind == "refresh")
            .ok_or(AuthError::TokenInvalid)?;
        if session.device_revoked_at_ms.is_some() || session.user_disabled_at_ms.is_some() {
            return Err(AuthError::TokenRevoked);
        }
        if session.used_at_ms.is_some() {
            return self.refresh_reused(&session).await.map(|_| ());
        }
        self.db.revoke_device(&session.device_id).await?;
        self.db
            .audit(NewAudit {
                actor_user_id: Some(&session.user_id),
                actor_device_id: Some(&session.device_id),
                action: "device.revoked",
                target_id: Some(&session.device_id),
                detail_json: None,
            })
            .await?;
        Ok(())
    }

    async fn refresh_reused(&self, session: &SessionRow) -> Result<IssuedTokens, AuthError> {
        self.db.revoke_device(&session.device_id).await?;
        self.db
            .audit(NewAudit {
                actor_user_id: Some(&session.user_id),
                actor_device_id: Some(&session.device_id),
                action: "auth.refresh_reused",
                target_id: Some(&session.device_id),
                detail_json: None,
            })
            .await?;
        tracing::warn!("a used refresh token came back, so its device was revoked");
        Err(AuthError::RefreshReused)
    }

    /// Records a fresh password check for this device (threat model T-2).
    pub async fn confirm_password(
        &self,
        principal: &Principal,
        password: &str,
        address: &str,
    ) -> Result<(), AuthError> {
        principal.require(Permission::ChangeOwnPassword)?;
        self.check_own_password(principal, password, address)
            .await?;
        self.db
            .set_fresh_auth(&principal.device_id, now_ms())
            .await?;
        Ok(())
    }

    /// Checks the caller's own password, under the same limits as sign-in, so a stolen session
    /// can't be used to guess it.
    async fn check_own_password(
        &self,
        principal: &Principal,
        password: &str,
        address: &str,
    ) -> Result<(), AuthError> {
        let user = self
            .db
            .user(&principal.user_id)
            .await?
            .ok_or(AuthError::TokenRevoked)?;
        let now = now_ms();
        let pair = pair_key(&user.username, address);
        self.check_locks(&[&pair], now).await?;
        let stored = user
            .password_hash
            .clone()
            .ok_or(AuthError::BadCredentials)?;
        if password.len() > MAX_PASSWORD_BYTES
            || !self.verify_slowly(password.to_string(), stored).await?
        {
            self.record_password_failure(&user.username, Some(&user), address, now)
                .await?;
            return Err(AuthError::BadCredentials);
        }
        Ok(())
    }

    /// Changes the caller's own password, and signs out every other device of theirs.
    pub async fn change_password(
        &self,
        principal: &Principal,
        current: &str,
        new: &str,
        address: &str,
    ) -> Result<(), AuthError> {
        principal.require(Permission::ChangeOwnPassword)?;
        self.check_own_password(principal, current, address).await?;
        let user = self
            .db
            .user(&principal.user_id)
            .await?
            .ok_or(AuthError::TokenRevoked)?;
        check_new_password(new, &user.username)?;
        let hash = self.hash_slowly(new.to_string()).await?;
        self.db.set_password_hash(&user.id, &hash).await?;
        self.db
            .revoke_user_devices(&user.id, Some(&principal.device_id))
            .await?;
        self.db
            .audit(NewAudit {
                actor_user_id: Some(&user.id),
                actor_device_id: Some(&principal.device_id),
                action: "auth.password_changed",
                target_id: Some(&user.id),
                detail_json: None,
            })
            .await?;
        Ok(())
    }

    /// Revokes a device. Anyone with [`Permission::ManageOwnDevices`] may revoke their own, and
    /// any device may sign itself out. Devices of accounts the caller can't see give `NotFound`.
    pub async fn revoke_device(
        &self,
        principal: &Principal,
        device_id: &str,
    ) -> Result<(), AuthError> {
        let device = self
            .db
            .device(device_id)
            .await?
            .ok_or(AuthError::NotFound)?;
        let is_self = device.id == principal.device_id;
        let is_own = device.user_id == principal.user_id;
        let allowed = is_self
            || (is_own && principal.allows(Permission::ManageOwnDevices))
            || self.may_manage_owner_of(principal, &device.user_id).await?;
        if !allowed {
            return Err(AuthError::NotFound);
        }
        self.db.revoke_device(device_id).await?;
        self.db
            .audit(NewAudit {
                actor_user_id: Some(&principal.user_id),
                actor_device_id: Some(&principal.device_id),
                action: "device.revoked",
                target_id: Some(device_id),
                detail_json: None,
            })
            .await?;
        Ok(())
    }

    async fn may_manage_owner_of(
        &self,
        principal: &Principal,
        user_id: &str,
    ) -> Result<bool, AuthError> {
        if !principal.allows(Permission::ManageDevices) {
            return Ok(false);
        }
        let Some(target) = self.db.user(user_id).await? else {
            return Ok(false);
        };
        Ok(Role::parse(&target.role).is_some_and(|role| principal.may_manage(role)))
    }

    /// Local recovery, for when the owner can't sign in (the `recover-owner` command). It sets a
    /// new owner password, signs out all the owner's devices and clears their lockouts.
    ///
    /// It has no network route. Running it takes access to the server's data folder and config,
    /// with the server stopped. Whoever has that already controls the database.
    pub async fn recover_owner(&self, new_password: &str) -> Result<String, AuthError> {
        let owner = self.db.owner().await?.ok_or(AuthError::NotFound)?;
        check_new_password(new_password, &owner.username)?;
        let hash = self.hash_slowly(new_password.to_string()).await?;
        self.db.set_password_hash(&owner.id, &hash).await?;
        self.db.set_user_disabled(&owner.id, false).await?;
        self.db.revoke_user_devices(&owner.id, None).await?;
        self.db.throttle_clear(&acct_key(&owner.username)).await?;
        self.db
            .throttle_clear_prefix(&format!("pw:pair:{}|", owner.username))
            .await?;
        self.db
            .audit(NewAudit {
                action: "auth.owner_recovered",
                target_id: Some(&owner.id),
                ..Default::default()
            })
            .await?;
        Ok(owner.username)
    }

    /// Gives this device a new sync number, for when it lost its clock state.
    pub async fn new_sync_device_id(&self, principal: &Principal) -> Result<i64, AuthError> {
        principal.require(Permission::SyncOwnProfile)?;
        Ok(self.db.add_device_sync_id(&principal.device_id).await?)
    }

    /// Removes expired tokens, finished pairing codes and old counters. Returns how many rows went.
    pub async fn cleanup(&self) -> Result<u64, AuthError> {
        let now = now_ms();
        let tokens = self.db.delete_expired_tokens(now).await?;
        let codes = device_flow::remove_expired(&self.db, now).await?;
        let counters = self
            .db
            .delete_stale_throttles(now, now - THROTTLE_WINDOW_MS)
            .await?;
        Ok(tokens + codes + counters)
    }
}

fn principal_from(session: SessionRow) -> Result<Principal, AuthError> {
    let account_role = Role::parse(&session.role)
        .ok_or_else(|| AuthError::Internal("a stored role isn't one this build knows".into()))?;
    let device_scope = DeviceScope::parse(&session.device_scope)
        .ok_or_else(|| AuthError::Internal("a stored scope isn't one this build knows".into()))?;
    Ok(Principal {
        user_id: session.user_id,
        account_role,
        profile_id: session.profile_id,
        profile_sync_id: session.profile_sync_id,
        is_child_profile: session.is_child != 0,
        rating_ceiling_age: session.rating_ceiling_age,
        all_libraries: session.all_libraries != 0,
        device_id: session.device_id,
        device_scope,
        fresh_auth_at_ms: session.fresh_auth_at_ms,
        outside_time_window: false,
        token_scopes: None,
    })
}
