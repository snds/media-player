//! RFC 8628 device authorization: a TV shows a short code, and someone already signed in approves
//! it elsewhere (SRV-033). A QR code is just the verification URL with the code filled in.
//!
//! Threat model TOK-5: the person approving might have been sent someone else's code. So approval
//! binds one profile, gives no admin rights and is recorded, and the lookup gives the client what
//! it needs for "only approve a device you can see". Off-network warnings need a real network to
//! test, and are listed as open.

use mp_db::{DbError, NewAudit, NewDevice, NewDeviceCode, now_ms};

use crate::policy::{DeviceScope, Permission, Principal, Role};
use crate::secret::{
    DEVICE_CODE_PREFIX, display_user_code, hash_token, new_token, new_user_code,
    normalize_user_code,
};
use crate::service::{Auth, DeviceInfo, IssuedTokens, clean_name, new_pair};
use crate::{AuthError, DeviceCodeProblem, address_group};

/// Codes last 10 minutes (RFC 8628's example figure, and the threat model's "minutes-long life").
pub const CODE_LIFE_SECS: i64 = 10 * 60;
/// Poll every 5 seconds to begin with, which is RFC 8628's default.
pub const POLL_INTERVAL_SECS: i64 = 5;
const SLOW_DOWN_STEP_SECS: i64 = 5;
const MAX_PENDING_CODES: i64 = 200;
const STARTS_PER_ADDRESS: i64 = 30;
/// Wrong short codes allowed, per caller and per address. With about 34 bits in a short code and a
/// 10-minute life, this leaves guessing hopeless (threat model INV-1).
const WRONG_CODES_ALLOWED: i64 = 10;
const SHORT_CODE_TRIES: usize = 8;

/// What a device shows and keeps after starting.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct StartedDeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub expires_in_secs: i64,
    pub interval_secs: i64,
}

/// What the approving person sees. The name is whatever the device claimed.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct DeviceCodeLookup {
    pub device_name: String,
    pub platform: String,
    pub requested_at_ms: i64,
    pub expires_at_ms: i64,
}

/// How a poll ended, when it ended in tokens.
pub type PollOutcome = IssuedTokens;

pub(crate) async fn remove_expired(db: &mp_db::Db, now: i64) -> Result<u64, DbError> {
    db.delete_expired_device_codes(now).await
}

impl Auth {
    /// A device asks to pair. Open to anyone, so it is limited per address and overall.
    pub async fn start_device_code(
        &self,
        device: DeviceInfo,
        address: &str,
    ) -> Result<StartedDeviceCode, AuthError> {
        let name = clean_name("device_name", &device.name)?;
        let platform = clean_name("platform", &device.platform)?;
        let now = now_ms();
        let key = format!("devstart:{}", address_group(address));
        self.check_locks(&[&key], now).await?;
        self.count_failure(&key, STARTS_PER_ADDRESS, now).await?;
        remove_expired(&self.db, now).await?;
        if self.db.pending_device_code_count(now).await? >= MAX_PENDING_CODES {
            return Err(AuthError::DeviceCode(DeviceCodeProblem::TooManyPending));
        }
        let device_code = new_token(DEVICE_CODE_PREFIX)?;
        for _ in 0..SHORT_CODE_TRIES {
            let user_code = new_user_code()?;
            let stored = NewDeviceCode {
                device_code_hash: hash_token(&device_code),
                user_code: user_code.clone(),
                device_name: name.clone(),
                platform: platform.clone(),
                poll_interval_secs: POLL_INTERVAL_SECS,
                expires_at_ms: now + CODE_LIFE_SECS * 1000,
            };
            match self.db.insert_device_code(&stored).await {
                Ok(()) => {
                    return Ok(StartedDeviceCode {
                        device_code,
                        user_code: display_user_code(&user_code),
                        expires_in_secs: CODE_LIFE_SECS,
                        interval_secs: POLL_INTERVAL_SECS,
                    });
                }
                Err(DbError::Conflict) => {}
                Err(other) => return Err(other.into()),
            }
        }
        Err(AuthError::Internal(
            "could not find an unused short code".into(),
        ))
    }

    /// A device asks whether it has been approved. Approval gives tokens, exactly once.
    pub async fn poll_device_code(&self, device_code: &str) -> Result<PollOutcome, AuthError> {
        let expired = AuthError::DeviceCode(DeviceCodeProblem::Expired);
        if !device_code.starts_with(DEVICE_CODE_PREFIX) {
            return Err(expired);
        }
        let hash = hash_token(device_code);
        let Some(row) = self.db.device_code(&hash).await? else {
            return Err(expired);
        };
        let now = now_ms();
        if row.expires_at_ms <= now {
            return Err(expired);
        }
        let too_soon = row
            .last_poll_at_ms
            .is_some_and(|last| now - last < row.poll_interval_secs * 1000);
        let interval = if too_soon {
            row.poll_interval_secs + SLOW_DOWN_STEP_SECS
        } else {
            row.poll_interval_secs
        };
        self.db
            .record_device_code_poll(&hash, now, interval)
            .await?;
        if too_soon {
            return Err(AuthError::DeviceCode(DeviceCodeProblem::SlowDown));
        }
        match row.state.as_str() {
            "pending" => Err(AuthError::DeviceCode(
                DeviceCodeProblem::AuthorizationPending,
            )),
            "denied" => Err(AuthError::DeviceCode(DeviceCodeProblem::Denied)),
            "approved" => {
                if !self.db.consume_device_code(&hash).await? {
                    return Err(expired);
                }
                let profile_id = row.profile_id.ok_or_else(|| {
                    AuthError::Internal("an approved code names no profile".into())
                })?;
                let profile = self
                    .db
                    .profile(&profile_id)
                    .await?
                    .ok_or(AuthError::DeviceCode(DeviceCodeProblem::Expired))?;
                let (access_token, refresh_token, tokens) = new_pair(now)?;
                let (device_id, sync_device_id) = self
                    .db
                    .create_device(
                        &profile.user_id,
                        &profile.id,
                        &NewDevice {
                            name: row.device_name,
                            platform: row.platform,
                            scope: row
                                .scope
                                .unwrap_or_else(|| DeviceScope::Viewing.as_str().to_string()),
                            fresh_auth_at_ms: None,
                        },
                        &tokens,
                    )
                    .await?;
                self.db
                    .audit(NewAudit {
                        actor_user_id: row.approved_by_user_id.as_deref(),
                        action: "device.paired",
                        target_id: Some(&device_id),
                        ..Default::default()
                    })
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
            _ => Err(expired),
        }
    }

    /// Checks limits on short-code attempts, then finds the code. A wrong code counts against both
    /// the caller and the address.
    async fn find_pending(
        &self,
        principal: &Principal,
        typed_code: &str,
        address: &str,
    ) -> Result<mp_db::DeviceCodeRow, AuthError> {
        principal.require(Permission::ApproveDevices)?;
        let now = now_ms();
        let by_user = format!("devcode:user:{}", principal.user_id);
        let by_address = format!("devcode:addr:{}", address_group(address));
        self.check_locks(&[&by_user, &by_address], now).await?;
        let code = normalize_user_code(typed_code);
        match self.db.pending_device_code(&code, now).await? {
            Some(row) => Ok(row),
            None => {
                self.count_failure(&by_user, WRONG_CODES_ALLOWED, now)
                    .await?;
                self.count_failure(&by_address, WRONG_CODES_ALLOWED, now)
                    .await?;
                Err(AuthError::NotFound)
            }
        }
    }

    /// Shows what asked to pair, for a person to compare with the screen in front of them.
    pub async fn lookup_device_code(
        &self,
        principal: &Principal,
        typed_code: &str,
        address: &str,
    ) -> Result<DeviceCodeLookup, AuthError> {
        let row = self.find_pending(principal, typed_code, address).await?;
        Ok(DeviceCodeLookup {
            device_name: row.device_name,
            platform: row.platform,
            requested_at_ms: row.created_at_ms,
            expires_at_ms: row.expires_at_ms,
        })
    }

    /// Approves a pairing, binding the new device to one profile the caller may bind to.
    ///
    /// The device gets [`DeviceScope::Viewing`], or [`DeviceScope::Unattended`] if asked or if the
    /// account is R7. It never gets the approver's rights.
    pub async fn approve_device_code(
        &self,
        principal: &Principal,
        typed_code: &str,
        profile_id: &str,
        unattended: bool,
        address: &str,
    ) -> Result<(), AuthError> {
        let row = self.find_pending(principal, typed_code, address).await?;
        let profile = self
            .db
            .profile(profile_id)
            .await?
            .ok_or(AuthError::NotFound)?;
        let owner = self
            .db
            .user(&profile.user_id)
            .await?
            .ok_or(AuthError::NotFound)?;
        let role = Role::parse(&owner.role)
            .ok_or_else(|| AuthError::Internal("a stored role isn't known".into()))?;
        let is_parent = owner.parent_user_id.as_deref() == Some(principal.user_id.as_str())
            && principal.allows(Permission::ApproveDevices);
        if !is_parent && !principal.may_bind(&owner.id, role) {
            return Err(AuthError::NotFound);
        }
        if role == Role::Automation {
            return Err(AuthError::Forbidden);
        }
        let scope = if unattended || role == Role::Device {
            DeviceScope::Unattended
        } else {
            DeviceScope::Viewing
        };
        let approved = self
            .db
            .approve_device_code(
                &row.user_code,
                &principal.user_id,
                &profile.id,
                scope.as_str(),
                now_ms(),
            )
            .await?;
        if !approved {
            return Err(AuthError::NotFound);
        }
        self.db
            .audit(NewAudit {
                actor_user_id: Some(&principal.user_id),
                actor_device_id: Some(&principal.device_id),
                action: "device.pairing_approved",
                target_id: Some(&profile.id),
                detail_json: None,
            })
            .await?;
        Ok(())
    }

    /// Says no to a pairing.
    pub async fn deny_device_code(
        &self,
        principal: &Principal,
        typed_code: &str,
        address: &str,
    ) -> Result<(), AuthError> {
        let row = self.find_pending(principal, typed_code, address).await?;
        if !self.db.deny_device_code(&row.user_code, now_ms()).await? {
            return Err(AuthError::NotFound);
        }
        Ok(())
    }
}
