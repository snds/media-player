//! Profile PINs, time windows, and switching a device to another profile (SRV-037).
//!
//! **What a PIN guards.** A child's profile's PIN is the PIN to leave it: a device on a child's profile
//! moves to another profile only with that PIN, and a child's profile with no PIN can't be left that way
//! at all (signing in again with a password still works). Anyone else's PIN is the PIN to switch into
//! that profile. Moving into a child's profile needs nothing. Leaving a child's profile for a profile
//! with its own PIN takes the child's PIN only: whoever set it is the grown-up the PIN stands for.
//!
//! **How a PIN is kept.** As an Argon2id hash, the same as a password ([`crate::secret`]), never the
//! digits. Wrong PINs count like wrong passwords (SRV-032, threat model TOK-10): per profile and address
//! together, per profile across every address, and per address, each locking for 15 minutes when full,
//! and a locked count refuses even the right PIN. The first lock of a profile is written to the audit
//! log, which is how its parent hears of it until push exists.

use mp_db::{NewAudit, ProfileRow, now_ms};

use crate::policy::{Permission, Principal};
use crate::service::{
    Auth, PIN_FAILURES_PER_ADDRESS, PIN_FAILURES_PER_PROFILE, PIN_FAILURES_PER_PROFILE_AND_ADDRESS,
    invalid,
};
use crate::time_windows::{self, TimeWindow};
use crate::{AuthError, address_group};

/// The fewest digits in a PIN.
pub const MIN_PIN_DIGITS: usize = 4;
/// The most digits in a PIN.
pub const MAX_PIN_DIGITS: usize = 8;

fn pin_pair_key(profile_id: &str, address: &str) -> String {
    format!("pin:pair:{profile_id}|{}", address_group(address))
}

fn pin_profile_key(profile_id: &str) -> String {
    format!("pin:prof:{profile_id}")
}

fn pin_addr_key(address: &str) -> String {
    format!("pin:addr:{}", address_group(address))
}

fn check_pin_shape(pin: &str) -> Result<(), AuthError> {
    let fine = (MIN_PIN_DIGITS..=MAX_PIN_DIGITS).contains(&pin.len())
        && pin.bytes().all(|b| b.is_ascii_digit());
    if fine {
        Ok(())
    } else {
        Err(invalid(
            "pin",
            "REQUEST.OUT_OF_RANGE",
            format!("A PIN is {MIN_PIN_DIGITS} to {MAX_PIN_DIGITS} digits, 0 to 9."),
        ))
    }
}

impl Auth {
    /// A profile the caller may manage, or `NotFound`: its own account's with the right permission, a
    /// child's account's for its parent, or any account the caller may manage.
    async fn managed_profile(
        &self,
        principal: &Principal,
        profile_id: &str,
    ) -> Result<ProfileRow, AuthError> {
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
        if !self.may_manage_profiles_of(principal, &owner).await? {
            return Err(AuthError::NotFound);
        }
        Ok(profile)
    }

    /// Sets a profile's PIN, or takes it away with `None`. A new PIN also clears the profile's count of
    /// wrong ones. A child can't change its own: its profile has no right to manage profiles.
    pub async fn set_profile_pin(
        &self,
        principal: &Principal,
        profile_id: &str,
        pin: Option<&str>,
    ) -> Result<ProfileRow, AuthError> {
        let profile = self.managed_profile(principal, profile_id).await?;
        let hash = match pin {
            Some(pin) => {
                check_pin_shape(pin)?;
                Some(self.hash_new_password(pin).await?)
            }
            None => None,
        };
        self.db
            .set_profile_pin(&profile.id, hash.as_deref())
            .await?;
        self.db
            .throttle_clear(&pin_profile_key(&profile.id))
            .await?;
        self.db
            .throttle_clear_prefix(&format!("pin:pair:{}|", profile.id))
            .await?;
        self.db
            .audit(NewAudit {
                actor_user_id: Some(&principal.user_id),
                actor_device_id: Some(&principal.device_id),
                action: "profile.pin_changed",
                target_id: Some(&profile.id),
                detail_json: Some(serde_json::json!({"has_pin": hash.is_some()}).to_string()),
            })
            .await?;
        self.db
            .profile(&profile.id)
            .await?
            .ok_or(AuthError::NotFound)
    }

    /// Sets when a child's profile may be used, or takes the limit away with `None`. `Some` of an empty
    /// list means never. Only a child's profile takes windows for now. Devices on the profile feel it at
    /// their next request, running playback included.
    pub async fn set_time_windows(
        &self,
        principal: &Principal,
        profile_id: &str,
        windows: Option<&[TimeWindow]>,
    ) -> Result<ProfileRow, AuthError> {
        let profile = self.managed_profile(principal, profile_id).await?;
        if profile.is_child == 0 {
            return Err(invalid(
                "time_windows",
                "REQUEST.NOT_ALLOWED",
                "Only a child's profile has time windows.".to_owned(),
            ));
        }
        let stored = match windows {
            Some(list) => {
                time_windows::check_list(list)?;
                Some(time_windows::to_stored(list))
            }
            None => None,
        };
        self.db
            .set_profile_time_windows(&profile.id, stored.as_deref())
            .await?;
        self.db
            .audit(NewAudit {
                actor_user_id: Some(&principal.user_id),
                actor_device_id: Some(&principal.device_id),
                action: "profile.time_windows_changed",
                target_id: Some(&profile.id),
                detail_json: Some(
                    serde_json::json!({"windows": windows.map(<[TimeWindow]>::len)}).to_string(),
                ),
            })
            .await?;
        self.db
            .profile(&profile.id)
            .await?
            .ok_or(AuthError::NotFound)
    }

    /// Moves this device to another profile of its account. See the module notes for which PIN it
    /// takes. A profile of another account, or none, is `NotFound`; a wrong or missing PIN is
    /// [`AuthError::WrongPin`]; a child's profile with no PIN is `Forbidden`. The device's tokens stay,
    /// and name the new profile from the next request, and its password check is forgotten.
    pub async fn switch_profile(
        &self,
        principal: &Principal,
        profile_id: &str,
        pin: Option<&str>,
        address: &str,
    ) -> Result<ProfileRow, AuthError> {
        principal.require(Permission::UseOwnSession)?;
        let target = self
            .db
            .profile(profile_id)
            .await?
            .filter(|p| p.user_id == principal.user_id)
            .ok_or(AuthError::NotFound)?;
        if target.id == principal.profile_id {
            return Ok(target);
        }
        let current = self
            .db
            .profile(&principal.profile_id)
            .await?
            .ok_or(AuthError::TokenRevoked)?;
        let guard = if current.is_child != 0 {
            if current.pin_hash.is_none() {
                return Err(AuthError::Forbidden);
            }
            Some(&current)
        } else if target.is_child == 0 && target.pin_hash.is_some() {
            // A child's own PIN is for leaving it, never for going in.
            Some(&target)
        } else {
            None
        };
        if let Some(guard) = guard {
            self.check_pin(principal, guard, pin, address).await?;
        }
        if !self
            .db
            .set_device_profile(&principal.device_id, &target.id)
            .await?
        {
            return Err(AuthError::TokenRevoked);
        }
        self.db
            .audit(NewAudit {
                actor_user_id: Some(&principal.user_id),
                actor_device_id: Some(&principal.device_id),
                action: "device.profile_switched",
                target_id: Some(&principal.device_id),
                detail_json: Some(
                    serde_json::json!({"from": current.id, "to": target.id}).to_string(),
                ),
            })
            .await?;
        Ok(target)
    }

    /// Checks a PIN against a profile's, under the lockouts in the module notes.
    async fn check_pin(
        &self,
        principal: &Principal,
        profile: &ProfileRow,
        pin: Option<&str>,
        address: &str,
    ) -> Result<(), AuthError> {
        let now = now_ms();
        let pair = pin_pair_key(&profile.id, address);
        let whole = pin_profile_key(&profile.id);
        let from_address = pin_addr_key(address);
        self.check_locks(&[&pair, &whole, &from_address], now)
            .await?;
        let stored = profile
            .pin_hash
            .clone()
            .ok_or_else(|| AuthError::Internal("checked a PIN on a profile without one".into()))?;
        // No PIN sent isn't a guess, so it isn't counted.
        let Some(pin) = pin else {
            return Err(AuthError::WrongPin);
        };
        let matches =
            pin.len() <= MAX_PIN_DIGITS && self.verify_slowly(pin.to_owned(), stored).await?;
        if matches {
            // As with passwords, a success clears only this pair.
            self.db.throttle_clear(&pair).await?;
            return Ok(());
        }
        let pair_locked = self
            .count_failure(&pair, PIN_FAILURES_PER_PROFILE_AND_ADDRESS, now)
            .await?;
        let profile_locked = self
            .count_failure(&whole, PIN_FAILURES_PER_PROFILE, now)
            .await?;
        self.count_failure(&from_address, PIN_FAILURES_PER_ADDRESS, now)
            .await?;
        if pair_locked || profile_locked {
            let detail = serde_json::json!({"profile_wide": profile_locked}).to_string();
            self.db
                .audit(NewAudit {
                    actor_user_id: Some(&principal.user_id),
                    actor_device_id: Some(&principal.device_id),
                    action: "profile.pin_locked_out",
                    target_id: Some(&profile.id),
                    detail_json: Some(detail),
                })
                .await?;
            tracing::warn!(profile_wide = profile_locked, "a PIN lockout started");
        }
        Err(AuthError::WrongPin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pin_is_four_to_eight_digits() {
        for good in ["0000", "1234", "12345678"] {
            assert!(check_pin_shape(good).is_ok(), "{good}");
        }
        for bad in ["", "123", "123456789", "12a4", "１２３４", " 1234", "-123"] {
            assert!(check_pin_shape(bad).is_err(), "{bad}");
        }
    }
}
