//! Managing accounts and profiles. Every operation checks the policy itself.

use mp_db::{NewAudit, NewProfile, NewUser, ProfileRow, UserRow, now_ms};

use crate::AuthError;
use crate::policy::{Permission, Principal, Role};
use crate::service::{Auth, check_new_password, clean_name, clean_username, invalid};

/// An account to create.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct NewUserRequest {
    pub username: String,
    pub display_name: Option<String>,
    pub role: Role,
    /// Needed for roles that use one, refused for those that don't.
    pub password: Option<String>,
    /// For R6: a parent account.
    pub parent_user_id: Option<String>,
    /// For R6: required.
    pub rating_ceiling_age: Option<i64>,
}

/// A change to an account.
#[derive(Debug, Clone, Default)]
#[allow(missing_docs)]
pub struct UserChange {
    pub role: Option<Role>,
    pub is_disabled: Option<bool>,
}

fn check_ceiling(age: Option<i64>, required: bool) -> Result<(), AuthError> {
    match age {
        None if required => Err(invalid(
            "rating_ceiling_age",
            "REQUEST.MISSING",
            "A child profile needs a rating ceiling.".to_string(),
        )),
        Some(age) if !(0..=21).contains(&age) => Err(invalid(
            "rating_ceiling_age",
            "REQUEST.OUT_OF_RANGE",
            "`rating_ceiling_age` must be from 0 to 21.".to_string(),
        )),
        _ => Ok(()),
    }
}

impl Auth {
    /// Creates an account with any role but owner. The caller needs a recent password check, and
    /// may only give roles below their own.
    pub async fn create_user(
        &self,
        principal: &Principal,
        request: NewUserRequest,
    ) -> Result<(UserRow, ProfileRow), AuthError> {
        principal.require(Permission::ManageUsers)?;
        principal.require_fresh(now_ms())?;
        if !principal.may_manage(request.role) {
            return Err(AuthError::Forbidden);
        }
        let username = clean_username(&request.username)?;
        let display_name = match request.display_name.as_deref() {
            Some(name) => clean_name("display_name", name)?,
            None => username.clone(),
        };
        let is_child = request.role == Role::Child;
        check_ceiling(request.rating_ceiling_age, is_child)?;
        let password_hash = match (request.role.uses_password(), request.password.as_deref()) {
            (true, Some(password)) => {
                check_new_password(password, &username)?;
                Some(self.hash_new_password(password).await?)
            }
            (true, None) => {
                return Err(invalid(
                    "password",
                    "REQUEST.MISSING",
                    "This role signs in with a password, so it needs one.".to_string(),
                ));
            }
            (false, Some(_)) => {
                return Err(invalid(
                    "password",
                    "REQUEST.NOT_ALLOWED",
                    "This role doesn't sign in with a password.".to_string(),
                ));
            }
            (false, None) => None,
        };
        if let Some(parent) = request.parent_user_id.as_deref() {
            self.db.user(parent).await?.ok_or_else(|| {
                invalid(
                    "parent_user_id",
                    "USER.NOT_FOUND",
                    "That parent account doesn't exist.".to_string(),
                )
            })?;
        }
        let created = self
            .db
            .create_user(
                NewUser {
                    username,
                    display_name: display_name.clone(),
                    role: request.role.as_str().to_string(),
                    password_hash,
                    parent_user_id: request.parent_user_id,
                },
                NewProfile {
                    name: display_name,
                    is_child,
                    rating_ceiling_age: request.rating_ceiling_age,
                    all_libraries: request.role.default_all_libraries(),
                },
                None,
            )
            .await
            .map_err(|e| match e {
                mp_db::DbError::Conflict => AuthError::UsernameTaken,
                other => other.into(),
            })?;
        self.db
            .audit(NewAudit {
                actor_user_id: Some(&principal.user_id),
                actor_device_id: Some(&principal.device_id),
                action: "user.created",
                target_id: Some(&created.user.id),
                detail_json: Some(serde_json::json!({"role": request.role.as_str()}).to_string()),
            })
            .await?;
        Ok((created.user, created.profile))
    }

    /// Changes an account's role or disables it. Its devices feel this at their next request.
    pub async fn change_user(
        &self,
        principal: &Principal,
        user_id: &str,
        change: UserChange,
    ) -> Result<UserRow, AuthError> {
        principal.require(Permission::ManageUsers)?;
        principal.require_fresh(now_ms())?;
        let target = self.db.user(user_id).await?.ok_or(AuthError::NotFound)?;
        let current = Role::parse(&target.role)
            .ok_or_else(|| AuthError::Internal("a stored role isn't known".into()))?;
        if !principal.may_manage(current) {
            return Err(AuthError::Forbidden);
        }
        if let Some(role) = change.role {
            if !principal.may_manage(role) {
                return Err(AuthError::Forbidden);
            }
            // A child's account needs a child's profile and ceiling, which a role change can't
            // supply, and it can't shed them either.
            if (role == Role::Child) != (current == Role::Child) {
                return Err(invalid(
                    "role",
                    "USER.ROLE_NEEDS_DIFFERENT_SIGN_IN",
                    "A child's account can't change to or from another role.".to_string(),
                ));
            }
            // A role that signs in by password needs one, and one that doesn't must not keep one.
            if role.uses_password() != target.password_hash.is_some() {
                return Err(invalid(
                    "role",
                    "USER.ROLE_NEEDS_DIFFERENT_SIGN_IN",
                    "This account's way of signing in doesn't fit that role.".to_string(),
                ));
            }
            self.db.set_user_role(user_id, role.as_str()).await?;
        }
        if let Some(disabled) = change.is_disabled {
            self.db.set_user_disabled(user_id, disabled).await?;
        }
        self.db
            .audit(NewAudit {
                actor_user_id: Some(&principal.user_id),
                actor_device_id: Some(&principal.device_id),
                action: "user.changed",
                target_id: Some(user_id),
                detail_json: Some(
                    serde_json::json!({
                        "role": change.role.map(Role::as_str),
                        "is_disabled": change.is_disabled,
                    })
                    .to_string(),
                ),
            })
            .await?;
        self.db.user(user_id).await?.ok_or(AuthError::NotFound)
    }

    /// Whether this caller may manage this account's profiles: its owner with the right
    /// permission, a parent, or someone who may manage that account.
    pub(crate) async fn may_manage_profiles_of(
        &self,
        principal: &Principal,
        target: &UserRow,
    ) -> Result<bool, AuthError> {
        let is_self = target.id == principal.user_id;
        let is_parent = target.parent_user_id.as_deref() == Some(principal.user_id.as_str());
        if (is_self || is_parent) && principal.allows(Permission::ManageOwnProfiles) {
            return Ok(true);
        }
        Ok(Role::parse(&target.role).is_some_and(|role| principal.may_manage(role)))
    }

    /// Adds a profile. Someone who can't see the account gets `NotFound`.
    pub async fn create_profile(
        &self,
        principal: &Principal,
        user_id: &str,
        name: &str,
        is_child: bool,
        rating_ceiling_age: Option<i64>,
    ) -> Result<ProfileRow, AuthError> {
        let target = self.db.user(user_id).await?.ok_or(AuthError::NotFound)?;
        if !self.may_manage_profiles_of(principal, &target).await? {
            return Err(AuthError::NotFound);
        }
        let name = clean_name("name", name)?;
        check_ceiling(rating_ceiling_age, is_child)?;
        let role = Role::parse(&target.role)
            .ok_or_else(|| AuthError::Internal("a stored role isn't known".into()))?;
        let profile = self
            .db
            .create_profile(
                user_id,
                NewProfile {
                    name,
                    is_child,
                    rating_ceiling_age,
                    all_libraries: !is_child && role.default_all_libraries(),
                },
            )
            .await?;
        self.db
            .audit(NewAudit {
                actor_user_id: Some(&principal.user_id),
                actor_device_id: Some(&principal.device_id),
                action: "profile.created",
                target_id: Some(&profile.id),
                detail_json: None,
            })
            .await?;
        Ok(profile)
    }

    /// One page of an account's profiles.
    pub async fn list_profiles(
        &self,
        principal: &Principal,
        user_id: &str,
        after: Option<&str>,
        limit: i64,
    ) -> Result<Vec<ProfileRow>, AuthError> {
        let target = self.db.user(user_id).await?.ok_or(AuthError::NotFound)?;
        let is_self = target.id == principal.user_id;
        if !(is_self && principal.allows(Permission::UseOwnSession)
            || self.may_manage_profiles_of(principal, &target).await?)
        {
            return Err(AuthError::NotFound);
        }
        // A child or a paired device sees only the profile it is bound to.
        if is_self && !principal.allows(Permission::ManageOwnProfiles) {
            let own = self.db.profile(&principal.profile_id).await?;
            return Ok(own
                .into_iter()
                .filter(|p| after.is_none_or(|a| p.id.as_str() > a))
                .collect());
        }
        Ok(self.db.profiles_page(user_id, after, limit).await?)
    }

    /// Replaces which libraries a profile may reach. Giving a child profile "all" is refused. It was
    /// refused while items had no ratings, and SRV-291 left it so: the ceiling would now hold, but
    /// opening it is a separate choice.
    pub async fn set_library_access(
        &self,
        principal: &Principal,
        profile_id: &str,
        all_libraries: bool,
        library_ids: &[String],
    ) -> Result<(), AuthError> {
        let profile = self
            .db
            .profile(profile_id)
            .await?
            .ok_or(AuthError::NotFound)?;
        let target = self
            .db
            .user(&profile.user_id)
            .await?
            .ok_or(AuthError::NotFound)?;
        if !self.may_manage_profiles_of(principal, &target).await? {
            return Err(AuthError::NotFound);
        }
        if all_libraries && profile.is_child != 0 {
            return Err(invalid(
                "all_libraries",
                "POLICY.CHILD_NEEDS_NAMED_LIBRARIES",
                "A child profile has to be given libraries by name.".to_string(),
            ));
        }
        for id in library_ids {
            if self.db.library(id).await?.is_none() {
                return Err(invalid(
                    "library_ids",
                    "LIBRARY.NOT_FOUND",
                    "One of those libraries doesn't exist.".to_string(),
                ));
            }
        }
        self.db
            .set_library_access(profile_id, all_libraries, library_ids)
            .await?;
        self.db
            .audit(NewAudit {
                actor_user_id: Some(&principal.user_id),
                actor_device_id: Some(&principal.device_id),
                action: "profile.library_access_changed",
                target_id: Some(profile_id),
                detail_json: None,
            })
            .await?;
        Ok(())
    }
}

/// How much of a profile's personal settings (SRV-294) a caller may change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsAccess {
    /// All of them.
    All,
    /// Only how subtitles look: a child on its own profile. Everything else on a child's profile
    /// (the quality ceiling, the languages, anything a newer app adds) is set by whoever manages the
    /// profile, so to the child it's locked.
    SubtitleStyleOnly,
}

/// A profile whose settings a caller may reach, and how far.
#[derive(Debug, Clone)]
pub struct SettingsTarget {
    /// The profile.
    pub profile: ProfileRow,
    /// The role of the account it belongs to, for its default limits.
    pub account_role: Role,
    /// What the caller may change.
    pub access: SettingsAccess,
}

impl Auth {
    /// Whether this caller may read (`write` false) or change a profile's personal settings, and how
    /// far. Its own profile, from any device on it: reading needs nothing more than being signed in,
    /// and changing needs the right to sync its own profile, which a tool's token lacks. A child gets
    /// [`SettingsAccess::SubtitleStyleOnly`]. Any other profile needs the right to manage it: its own
    /// account's other profiles with a full sign-in, a child's account's for its parent, or an
    /// account an owner or admin manages. Everything else, and a profile that doesn't exist, is
    /// `NotFound`, so a refusal doesn't say the profile is there.
    pub async fn settings_target(
        &self,
        principal: &Principal,
        profile_id: &str,
        write: bool,
    ) -> Result<SettingsTarget, AuthError> {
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
        let account_role = Role::parse(&owner.role)
            .ok_or_else(|| AuthError::Internal("a stored role isn't known".into()))?;
        let needed = if write {
            Permission::SyncOwnProfile
        } else {
            Permission::UseOwnSession
        };
        let access = if profile.id == principal.profile_id && principal.allows(needed) {
            if principal.is_child_profile {
                SettingsAccess::SubtitleStyleOnly
            } else {
                SettingsAccess::All
            }
        } else if self.may_manage_profiles_of(principal, &owner).await? {
            SettingsAccess::All
        } else {
            return Err(AuthError::NotFound);
        };
        Ok(SettingsTarget {
            profile,
            account_role,
            access,
        })
    }
}
