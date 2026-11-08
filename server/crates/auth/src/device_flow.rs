//! RFC 8628 device authorization: a TV shows a short code, and someone already signed in approves
//! it elsewhere (SRV-033). A QR code is just the verification URL with the code filled in.
//!
//! Threat model TOK-5: the person approving might have been sent someone else's code. So approval
//! binds one profile, gives no admin rights and is recorded, and the lookup gives the client what
//! it needs for "only approve a device you can see". Off-network warnings need a real network to
//! test, and are listed as open.
//!
//! **Asking on the local network (SRV-039).** A device that found the server with mDNS can ask to pair
//! without anyone typing its code. Underneath it's the same device code, marked `lan`, with a public
//! request ID, the model it claims and the address it asked from. Admins see these in a queue, and
//! approving one runs the same steps as approving a typed code, so the device polls for its tokens in
//! the same way. Threat model INV-9: the device's screen still shows its short code, and the queue
//! shows it too, beside how many others already go by the same name. The API only accepts these from
//! local addresses, and limits them per address and in all.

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
/// Requests waiting in the admin queue at once, so a flood can't bury the real TV (INV-9).
pub const MAX_QUEUED_REQUESTS: i64 = 20;
/// Requests waiting from one address at once.
pub const MAX_QUEUED_PER_ADDRESS: i64 = 3;
/// The prefix of a queued request's public ID.
pub const REQUEST_ID_PREFIX: &str = "pair";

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

/// A request from the local network, once queued.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct StartedLanRequest {
    pub request_id: String,
    pub started: StartedDeviceCode,
}

/// One request in the admin queue. Nothing in it lets anyone pair: the device keeps its secret.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct QueuedRequest {
    pub request_id: String,
    pub device_name: String,
    pub platform: String,
    pub model: Option<String>,
    pub address: String,
    /// The short code the device shows, so the admin can check it's the screen in front of them.
    pub user_code: String,
    pub requested_at_ms: i64,
    pub expires_at_ms: i64,
    /// Devices signed in, and other requests waiting, that go by the same name.
    pub same_name_count: i64,
}

/// What a decision on a code changed in the admin queue: the request's ID, if it was queued.
pub type QueueChange = Option<String>;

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
        self.store_code(name, platform, None, address, now_ms())
            .await
    }

    /// A device on the local network asks to pair and waits in the admin queue (SRV-039). The caller
    /// checks the address is local. On top of the limits for any code, the queue holds at most
    /// [`MAX_QUEUED_PER_ADDRESS`] from one address (an IPv6 /64 counts as one) and [`MAX_QUEUED_REQUESTS`] in all.
    pub async fn start_lan_request(
        &self,
        device: DeviceInfo,
        model: Option<&str>,
        address: &str,
    ) -> Result<StartedLanRequest, AuthError> {
        let name = clean_name("device_name", &device.name)?;
        let platform = clean_name("platform", &device.platform)?;
        let model = model
            .filter(|m| !m.trim().is_empty())
            .map(|m| clean_name("model", m))
            .transpose()?;
        let now = now_ms();
        // Counted per address group, like every other limit per address (SRV-262).
        let group = address_group(address);
        remove_expired(&self.db, now).await?;
        let full = self.db.pending_lan_request_count(None, now).await? >= MAX_QUEUED_REQUESTS
            || self.db.pending_lan_request_count(Some(&group), now).await?
                >= MAX_QUEUED_PER_ADDRESS;
        if full {
            return Err(AuthError::DeviceCode(DeviceCodeProblem::TooManyPending));
        }
        let request_id = mp_db::new_id(REQUEST_ID_PREFIX);
        let lan = mp_db::LanRequest {
            request_id: request_id.clone(),
            model,
            requester_address: address.to_string(),
            requester_group: group,
        };
        let started = self
            .store_code(name, platform, Some(lan), address, now)
            .await?;
        Ok(StartedLanRequest {
            request_id,
            started,
        })
    }

    async fn store_code(
        &self,
        name: String,
        platform: String,
        lan: Option<mp_db::LanRequest>,
        address: &str,
        now: i64,
    ) -> Result<StartedDeviceCode, AuthError> {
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
                lan: lan.clone(),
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
    /// account is R7. It never gets the approver's rights. Returns the queued request this was, if any.
    pub async fn approve_device_code(
        &self,
        principal: &Principal,
        typed_code: &str,
        profile_id: &str,
        unattended: bool,
        address: &str,
    ) -> Result<QueueChange, AuthError> {
        let row = self.find_pending(principal, typed_code, address).await?;
        self.approve_row(principal, row, profile_id, unattended)
            .await
    }

    /// Approves a code however it was found: the one place that decides which profile and scope a
    /// paired device gets.
    async fn approve_row(
        &self,
        principal: &Principal,
        row: mp_db::DeviceCodeRow,
        profile_id: &str,
        unattended: bool,
    ) -> Result<QueueChange, AuthError> {
        principal.require(Permission::ApproveDevices)?;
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
        Ok(row.request_id)
    }

    /// Says no to a pairing. Returns the queued request this was, if any.
    pub async fn deny_device_code(
        &self,
        principal: &Principal,
        typed_code: &str,
        address: &str,
    ) -> Result<QueueChange, AuthError> {
        let row = self.find_pending(principal, typed_code, address).await?;
        self.deny_row(row).await
    }

    async fn deny_row(&self, row: mp_db::DeviceCodeRow) -> Result<QueueChange, AuthError> {
        if !self.db.deny_device_code(&row.user_code, now_ms()).await? {
            return Err(AuthError::NotFound);
        }
        Ok(row.request_id)
    }

    /// One page of the admin queue, oldest first. Only for accounts that manage every device.
    pub async fn lan_queue(
        &self,
        principal: &Principal,
        after: Option<&str>,
        limit: i64,
    ) -> Result<Vec<QueuedRequest>, AuthError> {
        principal.require(Permission::ManageDevices)?;
        let now = now_ms();
        let rows = self.db.pending_lan_requests_page(after, limit, now).await?;
        let mut queue = Vec::with_capacity(rows.len());
        for row in rows {
            let request_id = row.request_id.unwrap_or_default();
            let same_name_count = self
                .db
                .devices_named(&row.device_name, &request_id, now)
                .await?;
            queue.push(QueuedRequest {
                request_id,
                user_code: display_user_code(&row.user_code),
                device_name: row.device_name,
                platform: row.platform,
                model: row.model,
                address: row.requester_address.unwrap_or_default(),
                requested_at_ms: row.created_at_ms,
                expires_at_ms: row.expires_at_ms,
                same_name_count,
            });
        }
        Ok(queue)
    }

    /// A queued request still waiting, for an admin. Anything else is [`AuthError::NotFound`].
    async fn queued(
        &self,
        principal: &Principal,
        request_id: &str,
    ) -> Result<mp_db::DeviceCodeRow, AuthError> {
        principal.require(Permission::ManageDevices)?;
        self.db
            .pending_lan_request(request_id, now_ms())
            .await?
            .ok_or(AuthError::NotFound)
    }

    /// Approves a request from the admin queue, the same way as a typed code.
    pub async fn approve_lan_request(
        &self,
        principal: &Principal,
        request_id: &str,
        profile_id: &str,
        unattended: bool,
    ) -> Result<(), AuthError> {
        let row = self.queued(principal, request_id).await?;
        self.approve_row(principal, row, profile_id, unattended)
            .await?;
        Ok(())
    }

    /// Says no to a request from the admin queue. The device gets nothing.
    pub async fn deny_lan_request(
        &self,
        principal: &Principal,
        request_id: &str,
    ) -> Result<(), AuthError> {
        let row = self.queued(principal, request_id).await?;
        self.deny_row(row).await?;
        Ok(())
    }
}
