//! Users, profiles and library grants. Who may call these is decided in `mp-auth`.

use sqlx::{Any, Transaction};

use crate::tokens::{NewDevice, NewToken, insert_device, insert_tokens};
use crate::{Db, DbError, map_unique, new_id, now_ms};

/// One row of the `users` table.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct UserRow {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub role: String,
    pub password_hash: Option<String>,
    pub parent_user_id: Option<String>,
    pub disabled_at_ms: Option<i64>,
    pub created_at_ms: i64,
}

/// One row of the `profiles` table.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct ProfileRow {
    pub id: String,
    pub sync_id: i64,
    pub user_id: String,
    pub name: String,
    pub is_primary: i64,
    pub is_child: i64,
    pub rating_ceiling_age: Option<i64>,
    pub max_bitrate_kbps: Option<i64>,
    pub max_streams: Option<i64>,
    pub can_download: Option<i64>,
    pub is_remote_allowed: Option<i64>,
    pub all_libraries: i64,
    pub created_at_ms: i64,
    /// The PIN's hash (SRV-037). Never sent anywhere.
    pub pin_hash: Option<String>,
    /// When the profile may be used, in `mp-auth`'s stored form. `None` is no limit.
    pub time_windows: Option<String>,
}

/// A user to create.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct NewUser {
    pub username: String,
    pub display_name: String,
    pub role: String,
    pub password_hash: Option<String>,
    pub parent_user_id: Option<String>,
}

/// A profile to create.
#[derive(Debug, Clone, Default)]
#[allow(missing_docs)]
pub struct NewProfile {
    pub name: String,
    pub is_child: bool,
    pub rating_ceiling_age: Option<i64>,
    pub all_libraries: bool,
}

const USER_COLUMNS: &str = "SELECT id, username, display_name, role, password_hash, \
     parent_user_id, disabled_at_ms, created_at_ms FROM users";
const PROFILE_COLUMNS: &str = "SELECT id, sync_id, user_id, name, is_primary, is_child, \
     rating_ceiling_age, max_bitrate_kbps, max_streams, can_download, is_remote_allowed, \
     all_libraries, created_at_ms, pin_hash, time_windows FROM profiles";

/// Takes the next value of a counter. Being a write, this also takes SQLite's write lock.
pub(crate) async fn next_sync_id(
    tx: &mut Transaction<'_, Any>,
    counter: &str,
) -> Result<i64, DbError> {
    Ok(sqlx::query_scalar::<_, i64>(
        "UPDATE sync_id_counters SET next_value = next_value + 1 WHERE name = $1
         RETURNING next_value - 1",
    )
    .bind(counter)
    .fetch_one(&mut **tx)
    .await?)
}

async fn insert_profile(
    tx: &mut Transaction<'_, Any>,
    user_id: &str,
    profile: &NewProfile,
    is_primary: bool,
) -> Result<ProfileRow, DbError> {
    let sync_id = next_sync_id(tx, "profile").await?;
    let row = ProfileRow {
        id: new_id("prf"),
        sync_id,
        user_id: user_id.to_string(),
        name: profile.name.clone(),
        is_primary: i64::from(is_primary),
        is_child: i64::from(profile.is_child),
        rating_ceiling_age: profile.rating_ceiling_age,
        max_bitrate_kbps: None,
        max_streams: None,
        can_download: None,
        is_remote_allowed: None,
        all_libraries: i64::from(profile.all_libraries),
        created_at_ms: now_ms(),
        pin_hash: None,
        time_windows: None,
    };
    sqlx::query(
        "INSERT INTO profiles (id, sync_id, user_id, name, is_primary, is_child,
             rating_ceiling_age, all_libraries, created_at_ms)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(row.id.as_str())
    .bind(row.sync_id)
    .bind(row.user_id.as_str())
    .bind(row.name.as_str())
    .bind(row.is_primary)
    .bind(row.is_child)
    .bind(row.rating_ceiling_age)
    .bind(row.all_libraries)
    .bind(row.created_at_ms)
    .execute(&mut **tx)
    .await?;
    Ok(row)
}

/// A device to create along with a user, with its first tokens. Setup uses this, so the owner
/// never exists without a way in.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct FirstDevice {
    pub device: NewDevice,
    pub tokens: Vec<NewToken>,
}

/// What [`Db::create_user`] made.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct CreatedUser {
    pub user: UserRow,
    pub profile: ProfileRow,
    /// The first device's ID and sync ID, if one was asked for.
    pub device: Option<(String, i64)>,
}

impl Db {
    /// Creates a user and their primary profile in one transaction, with a first device if given.
    /// A taken username, or a second owner, gives [`DbError::Conflict`].
    pub async fn create_user(
        &self,
        user: NewUser,
        profile: NewProfile,
        first_device: Option<FirstDevice>,
    ) -> Result<CreatedUser, DbError> {
        let row = UserRow {
            id: new_id("usr"),
            username: user.username,
            display_name: user.display_name,
            role: user.role,
            password_hash: user.password_hash,
            parent_user_id: user.parent_user_id,
            disabled_at_ms: None,
            created_at_ms: now_ms(),
        };
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO users (id, username, display_name, role, password_hash, parent_user_id,
                 created_at_ms)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(row.id.as_str())
        .bind(row.username.as_str())
        .bind(row.display_name.as_str())
        .bind(row.role.as_str())
        .bind(row.password_hash.as_deref())
        .bind(row.parent_user_id.as_deref())
        .bind(row.created_at_ms)
        .execute(&mut *tx)
        .await
        .map_err(map_unique)?;
        let profile_row = insert_profile(&mut tx, &row.id, &profile, true).await?;
        let mut device = None;
        if let Some(first) = first_device {
            let created = insert_device(&mut tx, &row.id, &profile_row.id, &first.device).await?;
            insert_tokens(&mut tx, &created.0, &first.tokens).await?;
            device = Some(created);
        }
        tx.commit().await?;
        Ok(CreatedUser {
            user: row,
            profile: profile_row,
            device,
        })
    }

    /// Whether the owner exists. Until then, nearly every route is closed (threat model SET-1).
    pub async fn owner_exists(&self) -> Result<bool, DbError> {
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE role = 'owner'")
            .fetch_one(&self.pool)
            .await?;
        Ok(count > 0)
    }

    /// The owner, if there is one.
    pub async fn owner(&self) -> Result<Option<UserRow>, DbError> {
        Ok(sqlx::query_as::<_, UserRow>(sqlx::AssertSqlSafe(format!(
            "{USER_COLUMNS} WHERE role = 'owner'"
        )))
        .fetch_optional(&self.pool)
        .await?)
    }

    /// One user by ID.
    pub async fn user(&self, id: &str) -> Result<Option<UserRow>, DbError> {
        Ok(sqlx::query_as::<_, UserRow>(sqlx::AssertSqlSafe(format!(
            "{USER_COLUMNS} WHERE id = $1"
        )))
        .bind(id)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// One user by lowercased username.
    pub async fn user_by_username(&self, username: &str) -> Result<Option<UserRow>, DbError> {
        Ok(sqlx::query_as::<_, UserRow>(sqlx::AssertSqlSafe(format!(
            "{USER_COLUMNS} WHERE username = $1"
        )))
        .bind(username)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// One page of users in ID order.
    pub async fn users_page(
        &self,
        after: Option<&str>,
        limit: i64,
    ) -> Result<Vec<UserRow>, DbError> {
        Ok(sqlx::query_as::<_, UserRow>(sqlx::AssertSqlSafe(format!(
            "{USER_COLUMNS} WHERE id > $1 ORDER BY id ASC LIMIT $2"
        )))
        .bind(after.unwrap_or(""))
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Changes a user's role.
    pub async fn set_user_role(&self, id: &str, role: &str) -> Result<(), DbError> {
        sqlx::query("UPDATE users SET role = $1 WHERE id = $2")
            .bind(role)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(map_unique)?;
        Ok(())
    }

    /// Disables or re-enables a user. Their tokens stop working at the next request.
    pub async fn set_user_disabled(&self, id: &str, disabled: bool) -> Result<(), DbError> {
        sqlx::query("UPDATE users SET disabled_at_ms = $1 WHERE id = $2")
            .bind(disabled.then(now_ms))
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Replaces a user's password hash.
    pub async fn set_password_hash(&self, id: &str, hash: &str) -> Result<(), DbError> {
        sqlx::query("UPDATE users SET password_hash = $1 WHERE id = $2")
            .bind(hash)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Adds another profile to a user.
    pub async fn create_profile(
        &self,
        user_id: &str,
        profile: NewProfile,
    ) -> Result<ProfileRow, DbError> {
        let mut tx = self.pool.begin().await?;
        let row = insert_profile(&mut tx, user_id, &profile, false).await?;
        tx.commit().await?;
        Ok(row)
    }

    /// One profile by ID.
    pub async fn profile(&self, id: &str) -> Result<Option<ProfileRow>, DbError> {
        Ok(sqlx::query_as::<_, ProfileRow>(sqlx::AssertSqlSafe(format!(
            "{PROFILE_COLUMNS} WHERE id = $1"
        )))
        .bind(id)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// A user's primary profile.
    pub async fn primary_profile(&self, user_id: &str) -> Result<Option<ProfileRow>, DbError> {
        Ok(sqlx::query_as::<_, ProfileRow>(sqlx::AssertSqlSafe(format!(
            "{PROFILE_COLUMNS} WHERE user_id = $1 AND is_primary = 1"
        )))
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// One page of a user's profiles in ID order.
    pub async fn profiles_page(
        &self,
        user_id: &str,
        after: Option<&str>,
        limit: i64,
    ) -> Result<Vec<ProfileRow>, DbError> {
        Ok(sqlx::query_as::<_, ProfileRow>(sqlx::AssertSqlSafe(format!(
            "{PROFILE_COLUMNS} WHERE user_id = $1 AND id > $2 ORDER BY id ASC LIMIT $3"
        )))
        .bind(user_id)
        .bind(after.unwrap_or(""))
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Replaces which libraries a profile may reach. The profile and all grants change together.
    /// A library that doesn't exist gives a foreign key error, which surfaces as `Sqlx`.
    pub async fn set_library_access(
        &self,
        profile_id: &str,
        all_libraries: bool,
        library_ids: &[String],
    ) -> Result<(), DbError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("UPDATE profiles SET all_libraries = $1 WHERE id = $2")
            .bind(i64::from(all_libraries))
            .bind(profile_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM profile_library_access WHERE profile_id = $1")
            .bind(profile_id)
            .execute(&mut *tx)
            .await?;
        for library_id in library_ids {
            sqlx::query(
                "INSERT INTO profile_library_access (profile_id, library_id) VALUES ($1, $2)",
            )
            .bind(profile_id)
            .bind(library_id.as_str())
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Sets or clears a profile's PIN hash (SRV-037).
    pub async fn set_profile_pin(
        &self,
        profile_id: &str,
        pin_hash: Option<&str>,
    ) -> Result<(), DbError> {
        sqlx::query("UPDATE profiles SET pin_hash = $1 WHERE id = $2")
            .bind(pin_hash)
            .bind(profile_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Sets or clears a profile's time windows, in `mp-auth`'s stored form (SRV-037).
    pub async fn set_profile_time_windows(
        &self,
        profile_id: &str,
        stored: Option<&str>,
    ) -> Result<(), DbError> {
        sqlx::query("UPDATE profiles SET time_windows = $1 WHERE id = $2")
            .bind(stored)
            .bind(profile_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// A profile's personal settings document as stored (SRV-294), or `None` if never saved. A
    /// profile that doesn't exist is `None` too.
    pub async fn profile_settings(&self, profile_id: &str) -> Result<Option<String>, DbError> {
        Ok(sqlx::query_scalar::<_, Option<String>>(
            "SELECT settings_json FROM profiles WHERE id = $1",
        )
        .bind(profile_id)
        .fetch_optional(&self.pool)
        .await?
        .flatten())
    }

    /// Replaces a profile's personal settings document (SRV-294). The caller has checked it.
    pub async fn set_profile_settings(
        &self,
        profile_id: &str,
        settings_json: &str,
    ) -> Result<(), DbError> {
        sqlx::query("UPDATE profiles SET settings_json = $1 WHERE id = $2")
            .bind(settings_json)
            .bind(profile_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// The libraries granted to a profile by name, in ID order.
    pub async fn library_access(&self, profile_id: &str) -> Result<Vec<String>, DbError> {
        Ok(sqlx::query_scalar::<_, String>(
            "SELECT library_id FROM profile_library_access WHERE profile_id = $1
             ORDER BY library_id ASC",
        )
        .bind(profile_id)
        .fetch_all(&self.pool)
        .await?)
    }
}
