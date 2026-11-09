//! Scoped tokens for scripts, tools and plugins (SRV-221, threat model TOK-7 and PLG-9).
//!
//! A scoped token is a person's stand-in with less power. It acts for the account that made it, on one
//! of that account's profiles, and only within its scopes ([`TokenScope`]). So it never does more than
//! its scopes allow, and never more than its account and profile could: both are looked up again on
//! every request, so a lowered role, a disabled account, a ceiling or a time window counts at once.
//!
//! The secret starts with `mps_`, is shown once when it's made, and only its SHA-256 is kept. It can't
//! make tokens, reach sign-in, devices, accounts or settings, or get a person's token in any way.

use mp_db::{NewAudit, NewScopedToken, ScopedTokenRow, now_ms};

use crate::AuthError;
use crate::policy::{Permission, Principal, Role, TokenScope, TokenScopes};
use crate::secret::{SCOPED_PREFIX, hash_token, new_token};
use crate::service::{Auth, clean_name, invalid};

/// A new token lasts 90 days unless asked otherwise (working number; TOK-7 asks for a default expiry).
pub const SCOPED_TOKEN_DEFAULT_DAYS: i64 = 90;
/// And at most a year. There's no token that never ends.
pub const SCOPED_TOKEN_MAX_DAYS: i64 = 365;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// What to make. Names and scopes are as sent; they're checked here.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct ScopedTokenRequest {
    pub name: String,
    pub scopes: Vec<String>,
    /// A profile of the caller's own account. The caller's current profile when left out.
    pub profile_id: Option<String>,
    pub expires_in_days: Option<i64>,
}

/// A token just made: its secret, shown this once, and its row.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct IssuedScopedToken {
    pub secret: String,
    pub token: ScopedTokenRow,
}

fn scopes_from(names: &[String]) -> Result<TokenScopes, AuthError> {
    let known = || {
        TokenScope::ALL
            .iter()
            .map(|s| format!("`{}`", s.as_str()))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut scopes = Vec::with_capacity(names.len());
    for name in names {
        let scope = TokenScope::parse(name).ok_or_else(|| {
            invalid(
                "scopes",
                "REQUEST.INVALID",
                format!("`scopes` can only hold {}.", known()),
            )
        })?;
        scopes.push(scope);
    }
    TokenScopes::new(scopes).ok_or_else(|| {
        invalid(
            "scopes",
            "REQUEST.MISSING",
            format!("A token needs at least one scope: {}.", known()),
        )
    })
}

impl Auth {
    /// Makes a scoped token for the caller's own account. Only an owner or admin, signed in on a
    /// device of their own (not a paired TV, and not another scoped token), with a recent password
    /// check. Every scope must be one the account could use on the profile the token is bound to, so
    /// a token for a child's profile can't scan.
    pub async fn create_scoped_token(
        &self,
        principal: &Principal,
        request: ScopedTokenRequest,
    ) -> Result<IssuedScopedToken, AuthError> {
        principal.require(Permission::ManageScopedTokens)?;
        principal.require_fresh(now_ms())?;
        let name = clean_name("name", &request.name)?;
        let scopes = scopes_from(&request.scopes)?;
        let days = request.expires_in_days.unwrap_or(SCOPED_TOKEN_DEFAULT_DAYS);
        if !(1..=SCOPED_TOKEN_MAX_DAYS).contains(&days) {
            return Err(invalid(
                "expires_in_days",
                "REQUEST.OUT_OF_RANGE",
                format!("`expires_in_days` must be from 1 to {SCOPED_TOKEN_MAX_DAYS}."),
            ));
        }
        let profile_id = request
            .profile_id
            .unwrap_or_else(|| principal.profile_id.clone());
        let profile = self
            .db
            .profile(&profile_id)
            .await?
            .filter(|p| p.user_id == principal.user_id)
            .ok_or_else(|| {
                invalid(
                    "profile_id",
                    "REQUEST.NOT_FOUND",
                    "That isn't a profile of your account.".to_string(),
                )
            })?;
        // Who the token will be: this account on that profile. It may hold only what that caller has.
        let as_token = Principal {
            profile_id: profile.id.clone(),
            profile_sync_id: profile.sync_id,
            is_child_profile: profile.is_child != 0,
            rating_ceiling_age: profile.rating_ceiling_age,
            all_libraries: profile.all_libraries != 0,
            token_scopes: None,
            ..principal.clone()
        };
        let beyond = scopes
            .iter()
            .any(|scope| scope.grants().iter().any(|p| !as_token.allows(*p)));
        if beyond {
            return Err(AuthError::Forbidden);
        }
        let secret = new_token(SCOPED_PREFIX)?;
        let token = self
            .db
            .create_scoped_token(&NewScopedToken {
                token_hash: hash_token(&secret),
                name,
                scopes: scopes.stored(),
                user_id: principal.user_id.clone(),
                profile_id: profile.id,
                expires_at_ms: now_ms() + days * DAY_MS,
            })
            .await?;
        // Never the secret or its hash: only what it is and what it may do.
        let detail = serde_json::json!({
            "name": token.name,
            "scopes": scopes.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
            "profile_id": token.profile_id,
            "expires_in_days": days,
        });
        self.db
            .audit(NewAudit {
                actor_user_id: Some(&principal.user_id),
                actor_device_id: Some(&principal.device_id),
                action: "scoped_token.created",
                target_id: Some(&token.id),
                detail_json: Some(detail.to_string()),
            })
            .await?;
        Ok(IssuedScopedToken { secret, token })
    }

    /// One page of the caller's own account's scoped tokens, revoked and expired ones too.
    pub async fn scoped_tokens_page(
        &self,
        principal: &Principal,
        after: Option<&str>,
        limit: i64,
    ) -> Result<Vec<ScopedTokenRow>, AuthError> {
        principal.require(Permission::ManageOwnDevices)?;
        Ok(self
            .db
            .scoped_tokens_page(&principal.user_id, after, limit)
            .await?)
    }

    /// One scoped token the caller has a say over: their own account's, from a device of their own,
    /// or one of an account an owner or admin manages. Any other gives `NotFound`, as if it weren't
    /// there.
    pub async fn scoped_token(
        &self,
        principal: &Principal,
        token_id: &str,
    ) -> Result<ScopedTokenRow, AuthError> {
        let token = self
            .db
            .scoped_token(token_id)
            .await?
            .ok_or(AuthError::NotFound)?;
        let own =
            token.user_id == principal.user_id && principal.allows(Permission::ManageOwnDevices);
        if own {
            return Ok(token);
        }
        let managed = principal.allows(Permission::ManageScopedTokens)
            && self
                .db
                .user(&token.user_id)
                .await?
                .and_then(|user| Role::parse(&user.role))
                .is_some_and(|role| principal.may_manage(role));
        if managed {
            Ok(token)
        } else {
            Err(AuthError::NotFound)
        }
    }

    /// Revokes a scoped token the caller has a say over ([`Auth::scoped_token`]). Its next request
    /// fails. Revoking twice is fine, and logged once.
    pub async fn revoke_scoped_token(
        &self,
        principal: &Principal,
        token_id: &str,
    ) -> Result<(), AuthError> {
        let token = self.scoped_token(principal, token_id).await?;
        if self.db.revoke_scoped_token(token_id).await? {
            self.db
                .audit(NewAudit {
                    actor_user_id: Some(&principal.user_id),
                    actor_device_id: Some(&principal.device_id),
                    action: "scoped_token.revoked",
                    target_id: Some(token_id),
                    detail_json: Some(serde_json::json!({"name": token.name}).to_string()),
                })
                .await?;
        }
        Ok(())
    }

    /// Who a scoped token is, looked up afresh: its account and profile now, with its scopes.
    pub(crate) async fn authenticate_scoped(&self, token: &str) -> Result<Principal, AuthError> {
        let row = self
            .db
            .session_for_scoped_token(&hash_token(token))
            .await?
            .ok_or(AuthError::TokenInvalid)?;
        let now = now_ms();
        if row.revoked_at_ms.is_some() || row.user_disabled_at_ms.is_some() {
            return Err(AuthError::ScopedTokenRevoked);
        }
        if row.expires_at_ms <= now {
            return Err(AuthError::ScopedTokenExpired);
        }
        let scopes = TokenScopes::parse(&row.scopes).ok_or_else(|| {
            AuthError::Internal("a stored scope isn't one this build knows".into())
        })?;
        if row.last_used_at_ms.is_none_or(|at| at < now - 60_000) {
            // Only a nicety, so a busy database shouldn't fail the request.
            if let Err(error) = self.db.touch_scoped_token(&row.token_id, now).await {
                tracing::warn!(%error, "could not record when a scoped token was last used");
            }
        }
        let mut principal = self.principal_from(row.as_session())?;
        principal.token_scopes = Some(scopes);
        Ok(principal)
    }
}
