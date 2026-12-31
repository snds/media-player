//! Passkeys: WebAuthn registration and sign-in (SRV-031).
//!
//! The checks themselves are the `webauthn-rs` library's: the challenge, the origin, the relying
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
//!
//! **What we add to the library.** At a sign-in it doesn't refuse an answer given inside another
//! site's frame, only at a registration, so [`refuse_other_frames`] does for both. Its safe calls
//! also ask an authenticator for a passkey that needn't be findable without a username, and we need
//! one that is, so the options sent to the browser say `residentKey: "required"`. That is only a
//! request to the browser: nothing the library checks rests on it. And a sign-in with a username uses
//! the same library ceremony as one without, with the account's passkeys (or the made-up one) put in
//! the options and checked here at the finish. That way an account that doesn't exist goes through
//! the same steps as one that does.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit, Mac};
use mp_db::{NewAudit, NewDevice, NewPasskey, PasskeyRemoval, PasskeyRow, now_ms};
use sha2::Sha256;
use webauthn_rs::prelude::{
    AuthenticationResult, Credential, DiscoverableAuthentication, Passkey, PasskeyRegistration,
    PublicKeyCredential, RegisterPublicKeyCredential, Url, Uuid, Webauthn, WebauthnBuilder,
    WebauthnError,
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
    id: String,
    origin: String,
    webauthn: Webauthn,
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
        let parsed = Url::parse(url).map_err(|_| PasskeysUnavailable::NoPublicUrl)?;
        // The library takes only this origin: no subdomain of it, and no other port.
        let webauthn = WebauthnBuilder::new(host, &parsed)
            .and_then(|builder| builder.timeout(CEREMONY_LIFE).build())
            .map_err(|_| PasskeysUnavailable::NoPublicUrl)?;
        Ok(Self {
            id: host.to_owned(),
            origin: url.to_owned(),
            webauthn,
        })
    }

    /// The relying party ID: the host name.
    pub fn id(&self) -> &str {
        &self.id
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
        state: Box<PasskeyRegistration>,
    },
    SignIn {
        state: Box<DiscoverableAuthentication>,
        who: Who,
    },
}

/// Whose passkey may answer a sign-in.
enum Who {
    /// No username was given: any account's.
    Anyone,
    /// A username was given: this account's. `None` when that name has no passkeys.
    Only(Option<String>),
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

/// A short, stable name for why the library refused an answer.
fn refusal_reason(error: &WebauthnError) -> &'static str {
    match error {
        WebauthnError::InvalidRPOrigin => "origin_mismatch",
        WebauthnError::CredentialCrossOrigin => "cross_origin",
        WebauthnError::MismatchedChallenge => "challenge_mismatch",
        WebauthnError::InvalidRPIDHash => "rp_id_mismatch",
        WebauthnError::UserNotPresent => "user_not_present",
        WebauthnError::UserNotVerified => "user_not_verified",
        WebauthnError::AuthenticationFailure
        | WebauthnError::SignatureInvalid
        | WebauthnError::AttestationStatementSigInvalid => "bad_signature",
        WebauthnError::CredentialPossibleCompromise => "signature_counter",
        WebauthnError::CredentialNotFound => "wrong_passkey",
        _ => "invalid_response",
    }
}

/// Refuses an answer the browser says was given inside another site's frame. The signature covers this
/// part of the answer, so a page can't leave it out: the library's signature check would then fail.
fn refuse_other_frames(client_data_json: &[u8]) -> Result<(), WebauthnError> {
    let data: serde_json::Value =
        serde_json::from_slice(client_data_json).map_err(WebauthnError::ParseJSONFailure)?;
    let same_site = matches!(
        data.get("crossOrigin"),
        None | Some(serde_json::Value::Null | serde_json::Value::Bool(false))
    );
    if same_site && data.get("topOrigin").is_none_or(serde_json::Value::is_null) {
        Ok(())
    } else {
        Err(WebauthnError::CredentialCrossOrigin)
    }
}

/// The library's record of a passkey, as stored: its public key, counter and flags.
fn stored(row: &PasskeyRow) -> Result<Passkey, AuthError> {
    serde_json::from_str(&row.credential).map_err(|_| internal("stored passkey"))
}

fn to_store(passkey: &Passkey) -> Result<String, AuthError> {
    serde_json::to_string(passkey).map_err(|_| internal("passkey to store"))
}

/// Takes the `publicKey` options out of what the library would send. The rest is for the page to
/// decide, such as whether to offer passkeys through autofill.
fn public_key_options(message: impl serde::Serialize) -> Result<serde_json::Value, AuthError> {
    serde_json::to_value(message)
        .ok()
        .and_then(|mut value| value.get_mut("publicKey").map(serde_json::Value::take))
        .filter(serde_json::Value::is_object)
        .ok_or_else(|| internal("options as JSON"))
}

fn info_of(row: &PasskeyRow) -> PasskeyInfo {
    let is_synced = stored(row).is_ok_and(|passkey| Credential::from(passkey).backup_state);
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
            .filter_map(|row| Some(stored(row).ok()?.cred_id().clone()))
            .collect();
        let display_name = match user.display_name.trim() {
            "" => user.username.as_str(),
            name => name,
        };
        let (message, state) = rp
            .webauthn
            .start_passkey_registration(handle, &user.username, display_name, Some(exclude))
            .map_err(|_| internal("registration options"))?;
        let mut options = public_key_options(&message)?;
        // A passkey the browser can find by itself, for sign-in with no username.
        options["authenticatorSelection"]["residentKey"] = "required".into();
        options["authenticatorSelection"]["requireResidentKey"] = true.into();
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
        let registration: RegisterPublicKeyCredential = read_response(response)?;
        let passkey = refuse_other_frames(&registration.response.client_data_json)
            .and_then(|()| {
                rp.webauthn
                    .finish_passkey_registration(&registration, &state)
            })
            .map_err(|e| {
                tracing::info!(error = %e, "a passkey registration was refused");
                rejected(refusal_reason(&e))
            })?;
        let row = self
            .db
            .insert_passkey(NewPasskey {
                user_id: &principal.user_id,
                credential_id: &hex::encode(passkey.cred_id()),
                credential: &to_store(&passkey)?,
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
        let (message, state) = rp
            .webauthn
            .start_discoverable_authentication()
            .map_err(|_| internal("sign-in options"))?;
        let mut options = public_key_options(&message)?;
        let who = match username {
            None => Who::Anyone,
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
                let mut ids: Vec<Vec<u8>> = rows
                    .iter()
                    .filter_map(|row| hex::decode(&row.credential_id).ok())
                    .collect();
                let for_user = user.filter(|_| !ids.is_empty()).map(|u| u.id);
                if ids.is_empty() {
                    ids.push(self.ceremonies.decoy_for(&name));
                }
                // No hints of how to reach each one, real or made up, so the two look alike.
                options["allowCredentials"] = ids
                    .iter()
                    .map(|id| serde_json::json!({ "type": "public-key", "id": URL_SAFE_NO_PAD.encode(id) }))
                    .collect();
                Who::Only(for_user)
            }
        };
        let waiting = Waiting::SignIn {
            state: Box::new(state),
            who,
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
        let Waiting::SignIn { state, who } = waiting else {
            return Err(AuthError::PasskeyCeremonyUnknown);
        };
        let answer: PublicKeyCredential = read_response(response)?;

        // Find the passkey, and check it belongs to whoever is signing in. The library leaves this
        // part to its caller.
        if matches!(who, Who::Only(None)) {
            return Err(rejected("wrong_passkey"));
        }
        let row = self.stored_passkey(answer.get_credential_id()).await?;
        if matches!(&who, Who::Only(Some(user_id)) if *user_id != row.user_id) {
            return Err(rejected("wrong_passkey"));
        }
        match answer.get_user_unique_id() {
            Some(handle) => {
                let owner = self
                    .db
                    .user_for_passkey_handle(&hex::encode(handle))
                    .await?;
                if owner.as_deref() != Some(row.user_id.as_str()) {
                    return Err(rejected("wrong_passkey"));
                }
            }
            // With no username, only the handle says whose account this is, so it has to be there.
            None if matches!(who, Who::Anyone) => return Err(rejected("wrong_passkey")),
            None => {}
        }

        // Check the answer against it.
        let mut passkey = stored(&row)?;
        let verified = refuse_other_frames(&answer.response.client_data_json).and_then(|()| {
            rp.webauthn
                .finish_discoverable_authentication_v2(&answer, *state, &passkey)
        });
        let result = self.after_check(&row, verified).await?;
        passkey
            .update_credential(&result)
            .ok_or_else(|| internal("another passkey's result"))?;
        let new_credential = to_store(&passkey)?;

        let user = self
            .db
            .user(&row.user_id)
            .await?
            .filter(|u| u.disabled_at_ms.is_none())
            .ok_or_else(|| rejected("account_disabled"))?;
        let now = now_ms();
        let recorded = self
            .db
            .record_passkey_use(&row.id, &row.credential, &new_credential, now)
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
    async fn user_handle(&self, user_id: &str) -> Result<Uuid, AuthError> {
        let hex_handle = match self.db.passkey_user_handle(user_id).await? {
            Some(handle) => handle,
            None => {
                let mut fresh = [0u8; USER_LEN];
                getrandom::fill(&mut fresh).map_err(|_| internal("no randomness"))?;
                self.db
                    .ensure_passkey_user_handle(user_id, &hex::encode(fresh))
                    .await?
            }
        };
        let bytes: [u8; USER_LEN] = hex::decode(hex_handle)
            .ok()
            .and_then(|b| b.try_into().ok())
            .ok_or_else(|| internal("stored user handle"))?;
        Ok(Uuid::from_bytes(bytes))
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
        verified: Result<AuthenticationResult, WebauthnError>,
    ) -> Result<AuthenticationResult, AuthError> {
        let error = match verified {
            Ok(result) => return Ok(result),
            Err(error) => error,
        };
        let reason = refusal_reason(&error);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn waiting(rp: &RelyingParty) -> Waiting {
        let (_, state) = rp.webauthn.start_discoverable_authentication().unwrap();
        Waiting::SignIn {
            state: Box::new(state),
            who: Who::Anyone,
        }
    }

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
        let begin = || waiting(&rp);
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
        let id = ceremonies.insert(waiting(&rp), "g".into()).unwrap();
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
            let id = ceremonies.insert(waiting(&rp), format!("g{n}")).unwrap();
            first.get_or_insert(id);
        }
        assert_eq!(ceremonies.count(), MAX_PENDING);
        assert!(
            ceremonies.take(&first.unwrap(), "g0").is_err(),
            "the one nearest its end made room"
        );
    }
}
