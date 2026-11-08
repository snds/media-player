//! Passkeys: WebAuthn registration and sign-in (SRV-031).
//!
//! The checks themselves are the `webauthn_rp` library's: the challenge, the origin, the relying
//! party ID's hash, user presence and verification, the signature, and the signature counter. This
//! module decides what they're checked against and keeps what's between a begin and its finish.
//!
//! **Where passkeys work.** A browser offers WebAuthn only in a secure context, and the relying party
//! ID must be a domain name, never an IP address. So the server needs `server.public_url`, and it
//! must be HTTPS on a name (`https://media.example.com`), or plain HTTP on `localhost` or a name
//! under `.localhost`, which browsers treat as secure. A plain IP address over HTTP or HTTPS, or plain
//! HTTP on any other name, turns passkeys off, and every passkey route says why
//! ([`PasskeysUnavailable`]). The relying party ID is the URL's host, and the one allowed origin is
//! the URL itself, port included. A cross-origin frame is refused.
//!
//! **Ceremonies.** A begin keeps the library's server state in memory under a random ceremony ID for
//! [`CEREMONY_LIFE`], and gives the browser the options to pass to `navigator.credentials`. A finish
//! takes the ceremony out before anything else, so it works once, whatever the result. A ceremony is
//! bound to whoever began it: a registration to the signed-in device, a sign-in to the address group
//! ([`address_group`]) it came from. A ceremony that's unknown, used, out of time, or finished by
//! someone else is [`AuthError::PasskeyCeremonyUnknown`]. At most [`MAX_PENDING`] wait at once, and
//! the one nearest its end makes room for a new one.
//!
//! **Sign-in.** With no username, the passkey names its account by the user handle stored with it
//! (a "discoverable" or username-less sign-in). With a username, the browser is offered only that
//! account's passkeys. An unknown username, or one with no passkeys, is offered a made-up one that
//! is the same for that name every time this server runs, so the answer doesn't say which usernames
//! exist. Passkey sign-in stays open while a password lockout is on (threat model TOK-10).
//!
//! **The counter.** Each sign-in stores the authenticator's signature counter. A counter that doesn't
//! go up when the stored one is above zero means the passkey may have been copied, so the sign-in is
//! refused and written to the audit log (WebAuthn section 6.1.1). Synced passkeys always send zero,
//! which is allowed. Two sign-ins racing on one counter value can't both count: the store is a
//! compare-and-swap.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use hmac::{Hmac, KeyInit, Mac};
use mp_db::{NewAudit, NewDevice, NewPasskey, PasskeyRemoval, PasskeyRow, now_ms};
use sha2::Sha256;
use webauthn_rp::bin::{Decode, Encode};
use webauthn_rp::request::auth::{
    AllowedCredential, AllowedCredentials, AuthenticationVerificationOptions,
    NonDiscoverableCredentialRequestOptions,
};
use webauthn_rp::request::register::{
    Nickname, PublicKeyCredentialUserEntity, RegistrationVerificationOptions, UserHandle16,
    Username,
};
use webauthn_rp::request::{AsciiDomain, Credentials, PublicKeyCredentialDescriptor, RpId};
use webauthn_rp::response::auth::error::AuthCeremonyErr;
use webauthn_rp::response::register::error::RegCeremonyErr;
use webauthn_rp::response::register::{CompressedPubKey, DynamicState, StaticState};
use webauthn_rp::response::{AuthTransports, Backup, CredentialId};
use webauthn_rp::{
    AuthenticatedCredential, DiscoverableAuthenticationServerState,
    DiscoverableCredentialRequestOptions, NonDiscoverableAuthenticationServerState,
    PublicKeyCredentialCreationOptions, RegistrationServerState,
};

use crate::policy::{DeviceScope, Permission, Principal};
use crate::secret::new_token;
use crate::service::{Auth, DeviceInfo, IssuedTokens, clean_device, clean_name, new_pair};
use crate::{AuthError, address_group};

/// How long a begun ceremony waits for its finish. The browser is told the same.
pub const CEREMONY_LIFE: Duration = Duration::from_secs(120);
/// The most passkeys one account may have.
pub const MAX_PASSKEYS_PER_ACCOUNT: usize = 20;
/// The most ceremonies waiting at once, which bounds their memory.
pub const MAX_PENDING: usize = 10_000;
/// Prefix of ceremony IDs.
const CEREMONY_PREFIX: &str = "mpk_";
/// Bytes in a user handle. Random, so it says nothing about the account.
const USER_LEN: usize = 16;

type StoredKey = CompressedPubKey<[u8; 32], [u8; 32], [u8; 48], Vec<u8>>;

/// Why passkeys are off on this server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasskeysUnavailable {
    /// `server.public_url` isn't set.
    NoPublicUrl,
    /// `server.public_url` is an IP address. A relying party ID must be a domain name.
    IpAddress,
    /// `server.public_url` is plain HTTP on a name other than `localhost`, which isn't a secure context.
    NotSecure,
}

impl PasskeysUnavailable {
    /// What an admin should do, in plain words.
    pub fn explain(self) -> &'static str {
        match self {
            PasskeysUnavailable::NoPublicUrl => {
                "Passkeys need `server.public_url`, the address people open this server at, such as https://media.example.com."
            }
            PasskeysUnavailable::IpAddress => {
                "Passkeys are tied to a name, and `server.public_url` is an IP address. Use an HTTPS address with a name, such as https://media.example.com, or http://localhost on this computer."
            }
            PasskeysUnavailable::NotSecure => {
                "Browsers allow passkeys only over HTTPS, or on http://localhost. Put the server behind HTTPS and set `server.public_url` to that address."
            }
        }
    }
}

/// Who passkeys are made for: a relying party ID and the one origin allowed to use it.
#[derive(Debug, Clone)]
pub struct RelyingParty {
    id: RpId,
    origin: String,
}

impl RelyingParty {
    /// Reads `server.public_url`, already checked and written as `scheme://host[:port]`.
    pub fn for_public_url(url: Option<&str>) -> Result<Self, PasskeysUnavailable> {
        let url = url.ok_or(PasskeysUnavailable::NoPublicUrl)?;
        let (scheme, authority) = url
            .split_once("://")
            .ok_or(PasskeysUnavailable::NoPublicUrl)?;
        if authority.starts_with('[') {
            return Err(PasskeysUnavailable::IpAddress);
        }
        let host = authority.split(':').next().unwrap_or_default();
        if host.parse::<std::net::Ipv4Addr>().is_ok() {
            return Err(PasskeysUnavailable::IpAddress);
        }
        let local = host == "localhost" || host.ends_with(".localhost");
        if scheme != "https" && !local {
            return Err(PasskeysUnavailable::NotSecure);
        }
        let domain =
            AsciiDomain::try_from(host.to_owned()).map_err(|_| PasskeysUnavailable::NoPublicUrl)?;
        Ok(Self {
            id: RpId::Domain(domain),
            origin: url.to_owned(),
        })
    }

    /// The relying party ID: the host name.
    pub fn id(&self) -> &str {
        match &self.id {
            RpId::Domain(domain) => domain.as_ref(),
            RpId::Url(url) => url.as_ref(),
        }
    }

    /// The only origin allowed to use these passkeys.
    pub fn origin(&self) -> &str {
        &self.origin
    }
}

/// A begun ceremony: its ID, and the options for the browser.
#[derive(Debug, Clone)]
pub struct StartedCeremony {
    /// Send it back with the finish.
    pub ceremony_id: String,
    /// The `publicKey` options, in the WebAuthn JSON form, for `PublicKeyCredential.parseCreationOptionsFromJSON`
    /// or `parseRequestOptionsFromJSON`.
    pub options: serde_json::Value,
}

/// One of an account's passkeys, as its owner sees it.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct PasskeyInfo {
    pub id: String,
    pub name: String,
    pub created_at_ms: i64,
    pub last_used_at_ms: Option<i64>,
    /// Whether the authenticator says it's backed up, so it syncs to the person's other devices.
    pub is_synced: bool,
}

/// What a finished sign-in gives: tokens, and which passkey did it.
#[derive(Debug, Clone)]
pub struct PasskeySignIn {
    /// The new device's tokens.
    pub tokens: IssuedTokens,
    /// The passkey used.
    pub passkey_id: String,
}

enum Waiting {
    Register {
        user_id: String,
        device_id: String,
        state: Box<RegistrationServerState<USER_LEN>>,
    },
    AnyAccount(DiscoverableAuthenticationServerState),
    /// A sign-in that named a username. `None` when that name has no passkeys.
    OneAccount(NonDiscoverableAuthenticationServerState, Option<String>),
}

struct Pending {
    waiting: Waiting,
    /// The device a registration is for, or the address group a sign-in came from.
    bound_to: String,
    ends: Instant,
}

/// The ceremonies waiting for a finish, and the key for made-up passkeys. Every clone of [`Auth`]
/// shares one.
pub(crate) struct Ceremonies {
    pending: Mutex<HashMap<String, Pending>>,
    decoy_key: [u8; 32],
}

impl Ceremonies {
    pub(crate) fn new() -> Self {
        let mut decoy_key = [0u8; 32];
        // Without randomness, made-up passkeys would be the same on every server. That gives away
        // only which usernames exist, so it isn't worth failing to start for.
        if let Err(error) = getrandom::fill(&mut decoy_key) {
            tracing::warn!(%error, "no randomness for made-up passkeys");
        }
        Self {
            pending: Mutex::new(HashMap::new()),
            decoy_key,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Pending>> {
        self.pending.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn insert(&self, waiting: Waiting, bound_to: String) -> Result<String, AuthError> {
        let id = new_token(CEREMONY_PREFIX)?;
        let now = Instant::now();
        let mut pending = self.lock();
        if pending.len() >= MAX_PENDING {
            pending.retain(|_, p| p.ends > now);
        }
        if pending.len() >= MAX_PENDING {
            let soonest = pending
                .iter()
                .min_by_key(|(_, p)| p.ends)
                .map(|(id, _)| id.clone());
            if let Some(soonest) = soonest {
                pending.remove(&soonest);
            }
        }
        pending.insert(
            id.clone(),
            Pending {
                waiting,
                bound_to,
                ends: now + CEREMONY_LIFE,
            },
        );
        Ok(id)
    }

    /// Takes a ceremony out, so it can't be finished twice. Refuses one out of time or begun by
    /// someone else, and that one is gone too.
    fn take(&self, id: &str, bound_to: &str) -> Result<Waiting, AuthError> {
        let pending = self
            .lock()
            .remove(id)
            .ok_or(AuthError::PasskeyCeremonyUnknown)?;
        if pending.bound_to != bound_to || pending.ends <= Instant::now() {
            return Err(AuthError::PasskeyCeremonyUnknown);
        }
        Ok(pending.waiting)
    }

    /// How many are waiting, for tests.
    pub(crate) fn count(&self) -> usize {
        self.lock().len()
    }

    /// A made-up credential ID for a username with no passkeys: the same each time for one name.
    fn decoy_for(&self, username: &str) -> Vec<u8> {
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(&self.decoy_key)
            .expect("HMAC takes a key of any length");
        mac.update(username.as_bytes());
        mac.finalize().into_bytes()[..16].to_vec()
    }
}

fn rejected(reason: &'static str) -> AuthError {
    AuthError::PasskeyRejected { reason }
}

fn internal(what: &str) -> AuthError {
    AuthError::Internal(format!("passkey: {what}"))
}

/// A short, stable name for why the library refused a registration.
fn registration_reason(error: &RegCeremonyErr) -> &'static str {
    match error {
        RegCeremonyErr::Timeout => "timeout",
        RegCeremonyErr::OriginMismatch => "origin_mismatch",
        RegCeremonyErr::CrossOrigin | RegCeremonyErr::TopOriginMismatch => "cross_origin",
        RegCeremonyErr::ChallengeMismatch => "challenge_mismatch",
        RegCeremonyErr::RpIdHashMismatch => "rp_id_mismatch",
        RegCeremonyErr::UserNotPresent => "user_not_present",
        RegCeremonyErr::UserNotVerified => "user_not_verified",
        RegCeremonyErr::AttestationSignature => "bad_signature",
        _ => "invalid_response",
    }
}

/// A short, stable name for why the library refused a sign-in.
fn sign_in_reason(error: &AuthCeremonyErr) -> &'static str {
    match error {
        AuthCeremonyErr::Timeout => "timeout",
        AuthCeremonyErr::OriginMismatch => "origin_mismatch",
        AuthCeremonyErr::CrossOrigin | AuthCeremonyErr::TopOriginMismatch => "cross_origin",
        AuthCeremonyErr::ChallengeMismatch => "challenge_mismatch",
        AuthCeremonyErr::RpIdHashMismatch => "rp_id_mismatch",
        AuthCeremonyErr::UserNotVerified => "user_not_verified",
        AuthCeremonyErr::AssertionSignature => "bad_signature",
        AuthCeremonyErr::SignatureCounter => "signature_counter",
        AuthCeremonyErr::UserHandleMismatch
        | AuthCeremonyErr::CredentialIdMismatch
        | AuthCeremonyErr::NoMatchingAllowedCredential
        | AuthCeremonyErr::MissingUserHandle => "wrong_passkey",
        _ => "invalid_response",
    }
}

fn verify_options() -> (
    RegistrationVerificationOptions<'static, 'static, String, String>,
    AuthenticationVerificationOptions<'static, 'static, String, String>,
) {
    (
        RegistrationVerificationOptions::default(),
        AuthenticationVerificationOptions::default(),
    )
}

fn transports_of(row: &PasskeyRow) -> AuthTransports {
    u8::try_from(row.transports)
        .ok()
        .and_then(|t| AuthTransports::decode(t).ok())
        .unwrap_or_else(no_transports)
}

fn no_transports() -> AuthTransports {
    AuthTransports::decode(0).unwrap_or_else(|_| unreachable!("0 is the empty set"))
}

fn sign_state_of(row: &PasskeyRow) -> Result<DynamicState, AuthError> {
    let bytes = hex::decode(&row.sign_state).map_err(|_| internal("stored state"))?;
    let bytes: [u8; 7] = bytes
        .try_into()
        .map_err(|_| internal("stored state length"))?;
    DynamicState::decode(bytes).map_err(|_| internal("stored state"))
}

fn encode_sign_state(state: DynamicState) -> String {
    match state.encode() {
        Ok(bytes) => hex::encode(bytes),
        Err(never) => match never {},
    }
}

fn info_of(row: &PasskeyRow) -> PasskeyInfo {
    let is_synced = sign_state_of(row)
        .map(|state| matches!(state.backup, Backup::Exists))
        .unwrap_or(false);
    PasskeyInfo {
        id: row.id.clone(),
        name: row.name.clone(),
        created_at_ms: row.created_at_ms,
        last_used_at_ms: row.last_used_at_ms,
        is_synced,
    }
}

/// Reads the browser's answer, which is the WebAuthn JSON form (`PublicKeyCredential.toJSON()`).
/// Unknown fields are ignored, and only what's needed is required.
fn read_response<T>(response: &serde_json::Value) -> Result<T, AuthError>
where
    T: serde::de::DeserializeOwned,
{
    serde_json::from_value(response.clone()).map_err(|_| rejected("unreadable_response"))
}

impl Auth {
    /// Starts adding a passkey to the caller's account. It needs a password or passkey check from
    /// the last 10 minutes on this device, as adding a way in is as risky as changing the password.
    pub async fn begin_passkey_registration(
        &self,
        rp: &RelyingParty,
        principal: &Principal,
    ) -> Result<StartedCeremony, AuthError> {
        principal.require(Permission::ManageOwnPasskeys)?;
        principal.require_fresh(now_ms())?;
        let user = self
            .db
            .user(&principal.user_id)
            .await?
            .ok_or(AuthError::TokenRevoked)?;
        let existing = self.db.passkeys_of(&user.id).await?;
        if existing.len() >= MAX_PASSKEYS_PER_ACCOUNT {
            return Err(AuthError::Invalid {
                field: "passkey",
                code: "REQUEST.OUT_OF_RANGE",
                message: format!(
                    "An account can have at most {MAX_PASSKEYS_PER_ACCOUNT} passkeys. Remove one first."
                ),
            });
        }
        let handle = self.user_handle(&user.id).await?;
        // Passkeys already on the account, so the browser doesn't make a second one on the same
        // authenticator.
        let exclude = existing
            .iter()
            .filter_map(|row| {
                let id = hex::decode(&row.credential_id).ok()?;
                Some(PublicKeyCredentialDescriptor {
                    id: CredentialId::decode(id).ok()?,
                    transports: transports_of(row),
                })
            })
            .collect();
        let username = Username::try_from(user.username.as_str()).ok();
        let nickname = Nickname::try_from(user.display_name.as_str()).ok();
        let entity = match username {
            Some(name) => PublicKeyCredentialUserEntity {
                name,
                id: &handle,
                display_name: nickname,
            },
            None => PublicKeyCredentialUserEntity::from(&handle),
        };
        let mut options = PublicKeyCredentialCreationOptions::passkey(&rp.id, entity, exclude);
        options.timeout = life_ms();
        let (state, client) = options
            .start_ceremony()
            .map_err(|_| internal("registration options"))?;
        let options = serde_json::to_value(&client).map_err(|_| internal("options as JSON"))?;
        let ceremony_id = self.ceremonies.insert(
            Waiting::Register {
                user_id: user.id,
                device_id: principal.device_id.clone(),
                state: Box::new(state),
            },
            principal.device_id.clone(),
        )?;
        Ok(StartedCeremony {
            ceremony_id,
            options,
        })
    }

    /// Finishes adding a passkey: checks the browser's answer and stores the passkey under `name`.
    pub async fn finish_passkey_registration(
        &self,
        rp: &RelyingParty,
        principal: &Principal,
        ceremony_id: &str,
        name: &str,
        response: &serde_json::Value,
    ) -> Result<PasskeyInfo, AuthError> {
        principal.require(Permission::ManageOwnPasskeys)?;
        let name = clean_name("name", name)?;
        let Waiting::Register {
            user_id,
            device_id,
            state,
        } = self.ceremonies.take(ceremony_id, &principal.device_id)?
        else {
            return Err(AuthError::PasskeyCeremonyUnknown);
        };
        if user_id != principal.user_id || device_id != principal.device_id {
            return Err(AuthError::PasskeyCeremonyUnknown);
        }
        principal.require_fresh(now_ms())?;
        let registration: webauthn_rp::response::register::ser_relaxed::RegistrationRelaxed =
            read_response(response)?;
        let registration = registration.0;
        let (mut options, _) = verify_options();
        let origins = [rp.origin.clone()];
        options.allowed_origins = &origins;
        let credential = state.verify(&rp.id, &registration, &options).map_err(|e| {
            tracing::info!(error = %e, "a passkey registration was refused");
            rejected(registration_reason(&e))
        })?;
        let (id, transports, _, public_key, sign_state, _) = credential.into_parts();
        let public_key = match public_key.encode() {
            Ok(bytes) => hex::encode(bytes),
            Err(never) => match never {},
        };
        let transports = match transports.encode() {
            Ok(bits) => i64::from(bits),
            Err(never) => match never {},
        };
        let row = self
            .db
            .insert_passkey(NewPasskey {
                user_id: &principal.user_id,
                credential_id: &hex::encode(id.as_ref()),
                public_key: &public_key,
                sign_state: &encode_sign_state(sign_state),
                transports,
                name: &name,
            })
            .await
            .map_err(|e| match e {
                mp_db::DbError::Conflict => rejected("already_registered"),
                other => other.into(),
            })?;
        self.db
            .audit(NewAudit {
                actor_user_id: Some(&principal.user_id),
                actor_device_id: Some(&principal.device_id),
                action: "passkey.registered",
                target_id: Some(&row.id),
                detail_json: None,
            })
            .await?;
        Ok(info_of(&row))
    }

    /// The caller's own passkeys, oldest first.
    pub async fn list_passkeys(
        &self,
        principal: &Principal,
    ) -> Result<Vec<PasskeyInfo>, AuthError> {
        principal.require(Permission::ManageOwnPasskeys)?;
        Ok(self
            .db
            .passkeys_of(&principal.user_id)
            .await?
            .iter()
            .map(info_of)
            .collect())
    }

    /// Removes one of the caller's own passkeys. Needs a fresh check, as registering does. Refused
    /// when it's the account's last way to sign in: no password and no other passkey.
    pub async fn remove_passkey(
        &self,
        principal: &Principal,
        passkey_id: &str,
    ) -> Result<(), AuthError> {
        principal.require(Permission::ManageOwnPasskeys)?;
        principal.require_fresh(now_ms())?;
        match self
            .db
            .remove_passkey_keeping_a_sign_in(&principal.user_id, passkey_id)
            .await?
        {
            PasskeyRemoval::Removed => {}
            PasskeyRemoval::NotFound => return Err(AuthError::NotFound),
            PasskeyRemoval::LastSignInMethod => return Err(AuthError::LastSignInMethod),
        }
        self.db
            .audit(NewAudit {
                actor_user_id: Some(&principal.user_id),
                actor_device_id: Some(&principal.device_id),
                action: "passkey.removed",
                target_id: Some(passkey_id),
                detail_json: None,
            })
            .await?;
        Ok(())
    }

    /// Starts a passkey sign-in. With no username, any passkey for this server may answer. With
    /// one, only that account's passkeys are offered, and the answer looks the same whether or not
    /// the account exists.
    pub async fn begin_passkey_sign_in(
        &self,
        rp: &RelyingParty,
        username: Option<&str>,
        address: &str,
    ) -> Result<StartedCeremony, AuthError> {
        let (waiting, options) = match username {
            None => {
                let mut options = DiscoverableCredentialRequestOptions::passkey(&rp.id);
                options.0.timeout = life_ms();
                let (state, client) = options
                    .start_ceremony()
                    .map_err(|_| internal("sign-in options"))?;
                let json = serde_json::to_value(&client).map_err(|_| internal("options"))?;
                (Waiting::AnyAccount(state), json)
            }
            Some(username) => {
                let name = username.trim().to_lowercase();
                let user = match crate::service::clean_username(&name) {
                    Ok(clean) => self.db.user_by_username(&clean).await?,
                    Err(_) => None,
                };
                let rows = match &user {
                    Some(user) => self.db.passkeys_of(&user.id).await?,
                    None => Vec::new(),
                };
                // Transports are left out, real or made up, so the two look alike.
                let mut ids: Vec<Vec<u8>> = rows
                    .iter()
                    .filter_map(|row| hex::decode(&row.credential_id).ok())
                    .collect();
                let for_user = (!ids.is_empty())
                    .then(|| user.as_ref().map(|u| u.id.clone()))
                    .flatten();
                if ids.is_empty() {
                    ids.push(self.ceremonies.decoy_for(&name));
                }
                let mut allowed = AllowedCredentials::with_capacity(ids.len());
                for id in ids {
                    let id = CredentialId::decode(id).map_err(|_| internal("credential ID"))?;
                    allowed.push(AllowedCredential::from(PublicKeyCredentialDescriptor {
                        id,
                        transports: no_transports(),
                    }));
                }
                let mut options =
                    NonDiscoverableCredentialRequestOptions::second_factor(&rp.id, allowed)
                        .map_err(|_| internal("sign-in options"))?;
                let passkey =
                    webauthn_rp::request::auth::PublicKeyCredentialRequestOptions::passkey(&rp.id);
                options.options().user_verification = passkey.user_verification;
                options.options().timeout = life_ms();
                let (state, client) = options
                    .start_ceremony()
                    .map_err(|_| internal("sign-in options"))?;
                let json = serde_json::to_value(&client).map_err(|_| internal("options"))?;
                (Waiting::OneAccount(state, for_user), json)
            }
        };
        let ceremony_id = self.ceremonies.insert(waiting, address_group(address))?;
        Ok(StartedCeremony {
            ceremony_id,
            options,
        })
    }

    /// Finishes a passkey sign-in: checks the answer, records the new counter, and makes a device
    /// the same way a password sign-in does.
    pub async fn finish_passkey_sign_in(
        &self,
        rp: &RelyingParty,
        ceremony_id: &str,
        response: &serde_json::Value,
        address: &str,
        device: DeviceInfo,
        profile_id: Option<&str>,
    ) -> Result<PasskeySignIn, AuthError> {
        let device = clean_device(&device)?;
        let waiting = self.ceremonies.take(ceremony_id, &address_group(address))?;
        let (_, mut options) = verify_options();
        let origins = [rp.origin.clone()];
        options.allowed_origins = &origins;

        // Find the passkey, check the answer against it, and keep the state it had.
        let (row, old_state, new_state) = match waiting {
            Waiting::Register { .. } => return Err(AuthError::PasskeyCeremonyUnknown),
            Waiting::AnyAccount(state) => {
                let answer: webauthn_rp::response::auth::ser_relaxed::DiscoverableAuthenticationRelaxed16 =
                    read_response(response)?;
                let answer = answer.0;
                let row = self.stored_passkey(answer.raw_id().as_ref()).await?;
                let handle = hex::encode(answer.response().user_handle().as_ref());
                let owner = self.db.user_for_passkey_handle(&handle).await?;
                if owner.as_deref() != Some(row.user_id.as_str()) {
                    return Err(rejected("wrong_passkey"));
                }
                let user_handle = self.user_handle(&row.user_id).await?;
                let old = sign_state_of(&row)?;
                let mut credential = AuthenticatedCredential::new(
                    answer.raw_id(),
                    &user_handle,
                    stored_key(&row)?,
                    old,
                )
                .map_err(|_| internal("stored passkey"))?;
                let verified = state.verify(&rp.id, &answer, &mut credential, &options);
                let new = self
                    .after_check(&row, verified.map(|_| credential.dynamic_state()))
                    .await?;
                (row, old, new)
            }
            Waiting::OneAccount(state, for_user) => {
                let answer: webauthn_rp::response::auth::ser_relaxed::NonDiscoverableAuthenticationRelaxed16 =
                    read_response(response)?;
                let answer = answer.0;
                let Some(for_user) = for_user else {
                    return Err(rejected("wrong_passkey"));
                };
                let row = self.stored_passkey(answer.raw_id().as_ref()).await?;
                if row.user_id != for_user {
                    return Err(rejected("wrong_passkey"));
                }
                let user_handle = self.user_handle(&row.user_id).await?;
                let old = sign_state_of(&row)?;
                let mut credential = AuthenticatedCredential::new(
                    answer.raw_id(),
                    &user_handle,
                    stored_key(&row)?,
                    old,
                )
                .map_err(|_| internal("stored passkey"))?;
                let verified = state.verify(&rp.id, &answer, &mut credential, &options);
                let new = self
                    .after_check(&row, verified.map(|_| credential.dynamic_state()))
                    .await?;
                (row, old, new)
            }
        };

        let user = self
            .db
            .user(&row.user_id)
            .await?
            .filter(|u| u.disabled_at_ms.is_none())
            .ok_or_else(|| rejected("account_disabled"))?;
        let now = now_ms();
        let recorded = self
            .db
            .record_passkey_use(
                &row.id,
                &encode_sign_state(old_state),
                &encode_sign_state(new_state),
                now,
            )
            .await?;
        if !recorded {
            // Another sign-in with this passkey got there first, with the same counter.
            return Err(rejected("signature_counter"));
        }
        let profile = self.profile_for_sign_in(&user, profile_id).await?;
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
        self.db
            .audit(NewAudit {
                actor_user_id: Some(&user.id),
                actor_device_id: Some(&device_id),
                action: "auth.passkey_signed_in",
                target_id: Some(&row.id),
                detail_json: None,
            })
            .await?;
        Ok(PasskeySignIn {
            tokens: IssuedTokens {
                access_token,
                refresh_token,
                device_id,
                sync_device_id,
                profile_id: profile.id,
                profile_sync_id: profile.sync_id,
            },
            passkey_id: row.id,
        })
    }

    /// How many ceremonies are waiting. For tests.
    pub fn pending_passkey_ceremonies(&self) -> usize {
        self.ceremonies.count()
    }

    /// The account's user handle, made the first time it's asked for.
    async fn user_handle(&self, user_id: &str) -> Result<UserHandle16, AuthError> {
        let hex_handle = match self.db.passkey_user_handle(user_id).await? {
            Some(handle) => handle,
            None => {
                let fresh = UserHandle16::new();
                self.db
                    .ensure_passkey_user_handle(user_id, &hex::encode(fresh.as_ref()))
                    .await?
            }
        };
        let bytes: [u8; USER_LEN] = hex::decode(hex_handle)
            .ok()
            .and_then(|b| b.try_into().ok())
            .ok_or_else(|| internal("stored user handle"))?;
        match UserHandle16::decode(bytes) {
            Ok(handle) => Ok(handle),
            Err(never) => match never {},
        }
    }

    async fn stored_passkey(&self, credential_id: &[u8]) -> Result<PasskeyRow, AuthError> {
        self.db
            .passkey_by_credential(&hex::encode(credential_id))
            .await?
            .ok_or_else(|| rejected("unknown_passkey"))
    }

    /// Writes a refused sign-in with a known passkey to the audit log, and passes a passed one on.
    async fn after_check(
        &self,
        row: &PasskeyRow,
        verified: Result<DynamicState, AuthCeremonyErr>,
    ) -> Result<DynamicState, AuthError> {
        let error = match verified {
            Ok(state) => return Ok(state),
            Err(error) => error,
        };
        let reason = sign_in_reason(&error);
        if reason == "signature_counter" {
            tracing::warn!(
                "a passkey's signature counter went backwards, so it may have been copied; the sign-in was refused"
            );
        } else {
            tracing::info!(%error, "a passkey sign-in was refused");
        }
        self.db
            .audit(NewAudit {
                actor_user_id: None,
                actor_device_id: None,
                action: "auth.passkey_refused",
                target_id: Some(&row.id),
                detail_json: Some(serde_json::json!({ "reason": reason }).to_string()),
            })
            .await?;
        Err(rejected(reason))
    }
}

fn stored_key(row: &PasskeyRow) -> Result<StaticState<StoredKey>, AuthError> {
    let bytes = hex::decode(&row.public_key).map_err(|_| internal("stored key"))?;
    StaticState::<StoredKey>::decode(bytes.as_slice()).map_err(|_| internal("stored key"))
}

fn life_ms() -> std::num::NonZeroU32 {
    std::num::NonZeroU32::new(CEREMONY_LIFE.as_millis() as u32)
        .unwrap_or_else(|| unreachable!("the life is above zero"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passkeys_need_a_name_over_https_or_localhost() {
        for (url, id, origin) in [
            (
                "https://media.example.com",
                "media.example.com",
                "https://media.example.com",
            ),
            (
                "https://media.example.com:8443",
                "media.example.com",
                "https://media.example.com:8443",
            ),
            (
                "http://localhost:8096",
                "localhost",
                "http://localhost:8096",
            ),
            ("http://tv.localhost", "tv.localhost", "http://tv.localhost"),
            ("https://localhost", "localhost", "https://localhost"),
        ] {
            let rp = RelyingParty::for_public_url(Some(url)).unwrap();
            assert_eq!((rp.id(), rp.origin()), (id, origin), "{url}");
        }
        for (url, why) in [
            (None, PasskeysUnavailable::NoPublicUrl),
            (
                Some("http://192.168.1.20:8096"),
                PasskeysUnavailable::IpAddress,
            ),
            (Some("https://192.168.1.20"), PasskeysUnavailable::IpAddress),
            (
                Some("https://[fd00::1]:8443"),
                PasskeysUnavailable::IpAddress,
            ),
            (Some("http://[::1]:8096"), PasskeysUnavailable::IpAddress),
            (
                Some("http://media.example.com"),
                PasskeysUnavailable::NotSecure,
            ),
            (
                Some("http://nas.local:8096"),
                PasskeysUnavailable::NotSecure,
            ),
        ] {
            assert_eq!(
                RelyingParty::for_public_url(url).unwrap_err(),
                why,
                "{url:?}"
            );
        }
    }

    #[test]
    fn a_made_up_passkey_is_the_same_for_one_name_and_different_for_another() {
        let ceremonies = Ceremonies::new();
        assert_eq!(ceremonies.decoy_for("sam"), ceremonies.decoy_for("sam"));
        assert_ne!(ceremonies.decoy_for("sam"), ceremonies.decoy_for("alex"));
        assert_eq!(ceremonies.decoy_for("sam").len(), 16);
        assert_ne!(
            Ceremonies::new().decoy_for("sam"),
            ceremonies.decoy_for("sam"),
            "each server run has its own key"
        );
    }

    #[test]
    fn a_ceremony_works_once_and_only_for_whoever_began_it() {
        let ceremonies = Ceremonies::new();
        let rp = RelyingParty::for_public_url(Some("https://media.example.com")).unwrap();
        let begin = || {
            let (state, _) = DiscoverableCredentialRequestOptions::passkey(&rp.id)
                .start_ceremony()
                .unwrap();
            Waiting::AnyAccount(state)
        };
        let id = ceremonies.insert(begin(), "group-a".into()).unwrap();
        assert!(id.starts_with(CEREMONY_PREFIX));
        assert!(ceremonies.take(&id, "group-a").is_ok());
        assert!(matches!(
            ceremonies.take(&id, "group-a"),
            Err(AuthError::PasskeyCeremonyUnknown)
        ));
        let id = ceremonies.insert(begin(), "group-a".into()).unwrap();
        assert!(matches!(
            ceremonies.take(&id, "group-b"),
            Err(AuthError::PasskeyCeremonyUnknown)
        ));
        assert!(
            matches!(
                ceremonies.take(&id, "group-a"),
                Err(AuthError::PasskeyCeremonyUnknown)
            ),
            "a wrong try uses it up"
        );
        assert_eq!(ceremonies.count(), 0);
    }

    #[test]
    fn a_ceremony_out_of_time_is_refused() {
        let ceremonies = Ceremonies::new();
        let rp = RelyingParty::for_public_url(Some("https://media.example.com")).unwrap();
        let (state, _) = DiscoverableCredentialRequestOptions::passkey(&rp.id)
            .start_ceremony()
            .unwrap();
        let id = ceremonies
            .insert(Waiting::AnyAccount(state), "g".into())
            .unwrap();
        ceremonies.lock().get_mut(&id).unwrap().ends = Instant::now();
        assert!(matches!(
            ceremonies.take(&id, "g"),
            Err(AuthError::PasskeyCeremonyUnknown)
        ));
    }

    #[test]
    fn memory_stays_bounded_when_many_ceremonies_wait() {
        let ceremonies = Ceremonies::new();
        let rp = RelyingParty::for_public_url(Some("https://media.example.com")).unwrap();
        let mut first = None;
        for n in 0..MAX_PENDING + 5 {
            let (state, _) = DiscoverableCredentialRequestOptions::passkey(&rp.id)
                .start_ceremony()
                .unwrap();
            let id = ceremonies
                .insert(Waiting::AnyAccount(state), format!("g{n}"))
                .unwrap();
            first.get_or_insert(id);
        }
        assert_eq!(ceremonies.count(), MAX_PENDING);
        assert!(
            ceremonies.take(&first.unwrap(), "g0").is_err(),
            "the one nearest its end made room"
        );
    }
}
