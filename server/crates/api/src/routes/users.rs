//! Accounts, profiles and what they can reach (SRV-030).

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{AppendHeaders, IntoResponse, Response};
use mp_auth::policy::Role;
use mp_auth::{AuthError, NewUserRequest, UserChange};
use mp_db::{ProfileRow, UserRow};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::AppState;
use crate::authn::{ManageUsers, Need, Signed};
use crate::extract::{ApiJson, ApiQuery};
use crate::paging::{PageQuery, next_cursor};
use crate::problem::{ApiError, Problem};
use crate::routes::rfc3339;

/// Roles R1 to R8. Clients must also accept values they don't know.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum UserRole {
    /// R1. One per server.
    Owner,
    /// R2.
    Admin,
    /// R3.
    Curator,
    /// R4.
    Member,
    /// R5.
    Guest,
    /// R6.
    Child,
    /// R7.
    Device,
    /// R8.
    Automation,
}

impl From<Role> for UserRole {
    fn from(role: Role) -> Self {
        match role {
            Role::Owner => UserRole::Owner,
            Role::Admin => UserRole::Admin,
            Role::Curator => UserRole::Curator,
            Role::Member => UserRole::Member,
            Role::Guest => UserRole::Guest,
            Role::Child => UserRole::Child,
            Role::Device => UserRole::Device,
            Role::Automation => UserRole::Automation,
        }
    }
}

impl From<UserRole> for Role {
    fn from(role: UserRole) -> Self {
        match role {
            UserRole::Owner => Role::Owner,
            UserRole::Admin => Role::Admin,
            UserRole::Curator => Role::Curator,
            UserRole::Member => Role::Member,
            UserRole::Guest => Role::Guest,
            UserRole::Child => Role::Child,
            UserRole::Device => Role::Device,
            UserRole::Automation => Role::Automation,
        }
    }
}

/// An account. Password hashes never appear.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "id": "usr_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "username": "sam",
    "display_name": "Sam",
    "role": "member",
    "is_disabled": false,
    "has_password": true,
    "created_at": "2026-11-04T12:00:00Z"
}))]
pub(crate) struct User {
    /// The account's ID.
    pub id: String,
    /// Sign-in name.
    pub username: String,
    /// The name people see.
    pub display_name: String,
    /// What the account may do.
    pub role: UserRole,
    /// A disabled account can't do anything, and its devices fail at their next request.
    pub is_disabled: bool,
    /// Whether it can sign in by password.
    pub has_password: bool,
    /// For a child: the parent account.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_user_id: Option<String>,
    /// When it was made.
    pub created_at: String,
}

fn user_view(row: UserRow) -> Result<User, ApiError> {
    let role = Role::parse(&row.role).ok_or_else(ApiError::internal)?;
    Ok(User {
        role: role.into(),
        is_disabled: row.disabled_at_ms.is_some(),
        has_password: row.password_hash.is_some(),
        created_at: rfc3339(row.created_at_ms),
        id: row.id,
        username: row.username,
        display_name: row.display_name,
        parent_user_id: row.parent_user_id,
    })
}

/// A profile: watch state and limits. Limits shown are those in force, after role defaults.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "id": "prf_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "sync_id": 2,
    "user_id": "usr_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "name": "Sam",
    "is_primary": true,
    "is_child": false,
    "all_libraries": true,
    "can_download": true,
    "is_remote_allowed": true,
    "has_pin": false,
    "max_streams": 2,
    "created_at": "2026-11-04T12:00:00Z"
}))]
pub(crate) struct Profile {
    /// The profile's ID.
    pub id: String,
    /// Its number in sync events.
    pub sync_id: i64,
    /// The account it sits under.
    pub user_id: String,
    /// The name people see.
    pub name: String,
    /// Whether it's the account's main profile.
    pub is_primary: bool,
    /// Whether it's a child's.
    pub is_child: bool,
    /// Highest age rating it can reach. Required on a child's profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rating_ceiling_age: Option<i64>,
    /// Whether it reaches every library, rather than those granted by name.
    pub all_libraries: bool,
    /// Streams at once, if limited.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_streams: Option<i64>,
    /// Top quality, if limited.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_bitrate_kbps: Option<i64>,
    /// Whether it can download.
    pub can_download: bool,
    /// Whether it can be used away from home.
    pub is_remote_allowed: bool,
    /// Whether it has a PIN (SRV-037). On a child's profile it's the PIN to leave it, and on anyone
    /// else's the PIN to switch into it. The PIN itself never comes back.
    pub has_pin: bool,
    /// When it may be used, in the server's time zone (`server.time_zone`). Left out when there's no
    /// limit. An empty list means never. Only a child's profile has these.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_windows: Option<Vec<TimeWindowView>>,
    /// When it was made.
    pub created_at: String,
}

/// A day of the week.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    const ALL: [Weekday; 7] = [
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
        Weekday::Saturday,
        Weekday::Sunday,
    ];

    fn name(self) -> &'static str {
        mp_auth::time_windows::DAY_NAMES[self as usize]
    }
}

/// When a profile may be used: on these days, from `from` up to `until`, on the server's clock in its
/// time zone. A window can't cross midnight, so one from 7 pm to 1 am is two windows.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[schema(example = json!({"days": ["saturday", "sunday"], "from": "08:00", "until": "19:30"}))]
pub(crate) struct TimeWindowView {
    /// The days it holds on. At least one.
    pub days: Vec<Weekday>,
    /// When it starts, as `HH:MM`, from `00:00`.
    pub from: String,
    /// When it ends, as `HH:MM`, after `from`, up to `24:00` for the day's end. This minute is outside.
    pub until: String,
}

fn window_views(stored: &str) -> Option<Vec<TimeWindowView>> {
    let windows = mp_auth::time_windows::from_stored(stored)?;
    Some(
        windows
            .iter()
            .map(|w| TimeWindowView {
                days: w
                    .days
                    .iter()
                    .map(|d| Weekday::ALL[usize::from(*d)])
                    .collect(),
                from: w.from_text(),
                until: w.until_text(),
            })
            .collect(),
    )
}

pub(crate) fn profile_view(row: &ProfileRow, account_role: Role) -> Profile {
    let role = if row.is_child != 0 {
        Role::Child
    } else {
        account_role
    };
    let defaults = role.default_limits();
    Profile {
        id: row.id.clone(),
        sync_id: row.sync_id,
        user_id: row.user_id.clone(),
        name: row.name.clone(),
        is_primary: row.is_primary != 0,
        is_child: row.is_child != 0,
        rating_ceiling_age: row.rating_ceiling_age,
        all_libraries: row.all_libraries != 0,
        max_streams: row.max_streams.or(defaults.max_streams),
        max_bitrate_kbps: row.max_bitrate_kbps.or(defaults.max_bitrate_kbps),
        can_download: row.can_download.map_or(defaults.can_download, |v| v != 0),
        is_remote_allowed: row
            .is_remote_allowed
            .map_or(defaults.is_remote_allowed, |v| v != 0),
        has_pin: row.pin_hash.is_some(),
        // Stored windows that can't be read block the profile, so they show as "never".
        time_windows: row
            .time_windows
            .as_deref()
            .map(|stored| window_views(stored).unwrap_or_default()),
        created_at: rfc3339(row.created_at_ms),
    }
}

/// One page of accounts.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"items": [], "next_cursor": "dXNlcnN8dXNyXzAxSg"}))]
pub(crate) struct UserList {
    /// The accounts.
    pub items: Vec<User>,
    /// Pass this as `cursor` for the next page. Left out on the last page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// List accounts, one page at a time.
///
/// Needs the right to manage users.
#[utoipa::path(
    get,
    path = "/api/v1/users",
    operation_id = "list_users",
    tag = "users",
    security(("access_token" = [])),
    params(PageQuery),
    responses(
        (status = 200, description = "One page of accounts", body = UserList),
        (status = 400, description = "Bad `limit` or `cursor`", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn list_users(
    _: Need<ManageUsers>,
    State(state): State<AppState>,
    ApiQuery(page): ApiQuery<PageQuery>,
) -> Result<Json<UserList>, ApiError> {
    const SCOPE: &str = "users";
    let (limit, after) = page.resolve(SCOPE)?;
    let rows = state.auth.db().users_page(after.as_deref(), limit).await?;
    let next_cursor = next_cursor(SCOPE, rows.last().map(|r| r.id.as_str()), rows.len(), limit);
    let items = rows.into_iter().map(user_view).collect::<Result<_, _>>()?;
    Ok(Json(UserList { items, next_cursor }))
}

/// A new account.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({
    "username": "alex",
    "display_name": "Alex",
    "role": "member",
    "password": "a long passphrase here"
}))]
pub(crate) struct CreateUserRequest {
    /// Sign-in name. Case doesn't matter.
    pub username: String,
    /// The name people see. Defaults to the username.
    pub display_name: Option<String>,
    /// Any role but owner. Only the owner may make an admin.
    pub role: UserRole,
    /// Needed for owner, admin, curator, member and guest. Refused for the others.
    pub password: Option<String>,
    /// For a child: the parent account.
    pub parent_user_id: Option<String>,
    /// Required for a child.
    pub rating_ceiling_age: Option<i64>,
}

/// Create an account.
///
/// Needs a password check from the last 10 minutes. Gives the account one profile.
#[utoipa::path(
    post,
    path = "/api/v1/users",
    operation_id = "create_user",
    tag = "users",
    security(("access_token" = [])),
    request_body = CreateUserRequest,
    responses(
        (status = 201, description = "Created", body = User, headers(("Location" = String, description = "Where to read it"))),
        (status = 400, description = "A field is invalid", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't give that role, or needs a fresh password check", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "That username is taken", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn create_user(
    Need(principal, _): Need<ManageUsers>,
    State(state): State<AppState>,
    ApiJson(request): ApiJson<CreateUserRequest>,
) -> Result<Response, ApiError> {
    let (user, _) = state
        .auth
        .create_user(
            &principal,
            NewUserRequest {
                username: request.username,
                display_name: request.display_name,
                role: request.role.into(),
                password: request.password,
                parent_user_id: request.parent_user_id,
                rating_ceiling_age: request.rating_ceiling_age,
            },
        )
        .await?;
    let location = format!("/api/v1/users/{}", user.id);
    Ok((
        StatusCode::CREATED,
        AppendHeaders([(header::LOCATION, location)]),
        Json(user_view(user)?),
    )
        .into_response())
}

/// Read one account.
///
/// Needs the right to manage users.
#[utoipa::path(
    get,
    path = "/api/v1/users/{user_id}",
    operation_id = "get_user",
    tag = "users",
    security(("access_token" = [])),
    params(("user_id" = String, Path, description = "The account's ID")),
    responses(
        (status = 200, description = "The account", body = User),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such account", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn get_user(
    _: Need<ManageUsers>,
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> Result<Json<User>, ApiError> {
    let row = state
        .auth
        .db()
        .user(&user_id)
        .await?
        .ok_or(AuthError::NotFound)?;
    Ok(Json(user_view(row)?))
}

/// A change to an account.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"is_disabled": true}))]
pub(crate) struct UpdateUserRequest {
    /// A new role. Only the owner can give or change admin, and nobody can give owner.
    pub role: Option<UserRole>,
    /// Whether the account is shut.
    pub is_disabled: Option<bool>,
}

/// Change an account's role, or disable it.
///
/// Needs a password check from the last 10 minutes. Applies at each device's next request.
#[utoipa::path(
    patch,
    path = "/api/v1/users/{user_id}",
    operation_id = "update_user",
    tag = "users",
    security(("access_token" = [])),
    params(("user_id" = String, Path, description = "The account's ID")),
    request_body = UpdateUserRequest,
    responses(
        (status = 200, description = "The account now", body = User),
        (status = 400, description = "A field is invalid", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't make that change", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such account", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn update_user(
    Need(principal, _): Need<ManageUsers>,
    State(state): State<AppState>,
    Path(user_id): Path<String>,
    ApiJson(request): ApiJson<UpdateUserRequest>,
) -> Result<Json<User>, ApiError> {
    let row = state
        .auth
        .change_user(
            &principal,
            &user_id,
            UserChange {
                role: request.role.map(Into::into),
                is_disabled: request.is_disabled,
            },
        )
        .await?;
    if request.is_disabled == Some(true) {
        state
            .events
            .bus
            .close_user(&user_id, None, mp_events::CloseReason::SignedOut);
    }
    Ok(Json(user_view(row)?))
}

/// One page of profiles.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"items": [], "next_cursor": "cHJvZmlsZXN8cHJmXzAxSg"}))]
pub(crate) struct ProfileList {
    /// The profiles.
    pub items: Vec<Profile>,
    /// Pass this as `cursor` for the next page. Left out on the last page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// List an account's profiles, one page at a time.
///
/// An account the caller has no say over gives 404.
#[utoipa::path(
    get,
    path = "/api/v1/users/{user_id}/profiles",
    operation_id = "list_user_profiles",
    tag = "users",
    security(("access_token" = [])),
    params(("user_id" = String, Path, description = "The account's ID"), PageQuery),
    responses(
        (status = 200, description = "One page of profiles", body = ProfileList),
        (status = 400, description = "Bad `limit` or `cursor`", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such account for this caller", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn list_user_profiles(
    Signed(principal): Signed,
    State(state): State<AppState>,
    Path(user_id): Path<String>,
    ApiQuery(page): ApiQuery<PageQuery>,
) -> Result<Json<ProfileList>, ApiError> {
    let scope = format!("profiles:{user_id}");
    let (limit, after) = page.resolve(&scope)?;
    let rows = state
        .auth
        .list_profiles(&principal, &user_id, after.as_deref(), limit)
        .await?;
    let role = state
        .auth
        .db()
        .user(&user_id)
        .await?
        .and_then(|u| Role::parse(&u.role))
        .ok_or_else(ApiError::internal)?;
    let next_cursor = next_cursor(
        &scope,
        rows.last().map(|r| r.id.as_str()),
        rows.len(),
        limit,
    );
    Ok(Json(ProfileList {
        items: rows.iter().map(|r| profile_view(r, role)).collect(),
        next_cursor,
    }))
}

/// A new profile.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"name": "Mia", "is_child": true, "rating_ceiling_age": 10}))]
pub(crate) struct CreateProfileRequest {
    /// The name people see.
    pub name: String,
    /// Whether it's a child's. A child profile acts as R6 whatever the account's role is.
    #[serde(default)]
    pub is_child: bool,
    /// Highest age rating. Required for a child.
    pub rating_ceiling_age: Option<i64>,
}

/// Add a profile to an account.
///
/// Its owner may, as may a parent or anyone who may manage that account. A child's new profile
/// reaches no library until one is granted by name.
#[utoipa::path(
    post,
    path = "/api/v1/users/{user_id}/profiles",
    operation_id = "create_user_profile",
    tag = "users",
    security(("access_token" = [])),
    params(("user_id" = String, Path, description = "The account's ID")),
    request_body = CreateProfileRequest,
    responses(
        (status = 201, description = "Created", body = Profile),
        (status = 400, description = "A field is invalid", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such account for this caller", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn create_user_profile(
    Signed(principal): Signed,
    State(state): State<AppState>,
    Path(user_id): Path<String>,
    ApiJson(request): ApiJson<CreateProfileRequest>,
) -> Result<(StatusCode, Json<Profile>), ApiError> {
    let row = state
        .auth
        .create_profile(
            &principal,
            &user_id,
            &request.name,
            request.is_child,
            request.rating_ceiling_age,
        )
        .await?;
    let role = state
        .auth
        .db()
        .user(&user_id)
        .await?
        .and_then(|u| Role::parse(&u.role))
        .ok_or_else(ApiError::internal)?;
    Ok((StatusCode::CREATED, Json(profile_view(&row, role))))
}

/// Which libraries a profile may reach.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(example = json!({"all_libraries": false, "library_ids": ["lib_01J9ZZZZZZZZZZZZZZZZZZZZZZ"]}))]
pub(crate) struct LibraryAccess {
    /// Every library. Refused for a child.
    pub all_libraries: bool,
    /// Those granted by name.
    pub library_ids: Vec<String>,
}

/// Replace which libraries a profile may reach.
///
/// What is sent replaces the whole list. The reply shows what the profile can reach afterwards.
#[utoipa::path(
    put,
    path = "/api/v1/profiles/{profile_id}/library-access",
    operation_id = "set_profile_library_access",
    tag = "users",
    security(("access_token" = [])),
    params(("profile_id" = String, Path, description = "The profile's ID")),
    request_body = LibraryAccess,
    responses(
        (status = 200, description = "What the profile can reach now", body = LibraryAccess),
        (status = 400, description = "A field is invalid", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such profile for this caller", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn set_profile_library_access(
    Signed(principal): Signed,
    State(state): State<AppState>,
    Path(profile_id): Path<String>,
    ApiJson(request): ApiJson<LibraryAccess>,
) -> Result<Json<LibraryAccess>, ApiError> {
    state
        .auth
        .set_library_access(
            &principal,
            &profile_id,
            request.all_libraries,
            &request.library_ids,
        )
        .await?;
    Ok(Json(LibraryAccess {
        all_libraries: request.all_libraries,
        library_ids: state.auth.db().library_access(&profile_id).await?,
    }))
}

/// A profile as answered, with the limits of its account's role.
async fn profile_answer(state: &AppState, row: ProfileRow) -> Result<Json<Profile>, ApiError> {
    let role = state
        .auth
        .db()
        .user(&row.user_id)
        .await?
        .and_then(|u| Role::parse(&u.role))
        .ok_or_else(ApiError::internal)?;
    Ok(Json(profile_view(&row, role)))
}

/// A profile's new PIN.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"pin": "4071"}))]
pub(crate) struct ProfilePinRequest {
    /// 4 to 8 digits. `null` takes the PIN away.
    pub pin: Option<String>,
}

/// Set or take away a profile's PIN.
///
/// On a child's profile it's the PIN to leave it, and a child's profile with no PIN can't be left from
/// its device without signing in again. On anyone else's profile it's the PIN to switch into it. The PIN
/// is kept only as a hash, like a password. Whoever may manage the profile may: its account's owner, a
/// parent, or an admin over that account. A child can't change its own. A new PIN clears the count of
/// wrong ones.
#[utoipa::path(
    put,
    path = "/api/v1/profiles/{profile_id}/pin",
    operation_id = "set_profile_pin",
    tag = "users",
    security(("access_token" = [])),
    params(("profile_id" = String, Path, description = "The profile's ID")),
    request_body = ProfilePinRequest,
    responses(
        (status = 200, description = "The profile now", body = Profile),
        (status = 400, description = "The PIN isn't 4 to 8 digits", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such profile for this caller", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn set_profile_pin(
    Signed(principal): Signed,
    State(state): State<AppState>,
    Path(profile_id): Path<String>,
    ApiJson(request): ApiJson<ProfilePinRequest>,
) -> Result<Json<Profile>, ApiError> {
    let row = state
        .auth
        .set_profile_pin(&principal, &profile_id, request.pin.as_deref())
        .await?;
    profile_answer(&state, row).await
}

/// A child's profile's new time windows.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"time_windows": [
    {"days": ["monday", "tuesday", "wednesday", "thursday", "friday"], "from": "15:30", "until": "19:00"},
    {"days": ["saturday", "sunday"], "from": "08:00", "until": "19:30"}
]}))]
pub(crate) struct TimeWindowsRequest {
    /// When it may be used. `null` takes the limit away, and an empty list means never. At most 28.
    pub time_windows: Option<Vec<TimeWindowView>>,
}

/// Set when a child's profile may be used.
///
/// Outside every window, the profile reaches no library, item, search, home or playback, and those
/// routes answer `403` with `POLICY.OUTSIDE_TIME_WINDOW`. A running session's media routes answer `404`
/// from its next request, as they do when a rating ceiling is lowered, and a long read is cut within 30
/// seconds. Its own sign-in, sync and switching profile with a PIN still work. Times are on the server's
/// clock in `server.time_zone`, never the device's. Whoever may manage the profile may set them.
#[utoipa::path(
    put,
    path = "/api/v1/profiles/{profile_id}/time-windows",
    operation_id = "set_profile_time_windows",
    tag = "users",
    security(("access_token" = [])),
    params(("profile_id" = String, Path, description = "The profile's ID")),
    request_body = TimeWindowsRequest,
    responses(
        (status = 200, description = "The profile now", body = Profile),
        (status = 400, description = "A window is invalid, or the profile isn't a child's", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such profile for this caller", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn set_profile_time_windows(
    Signed(principal): Signed,
    State(state): State<AppState>,
    Path(profile_id): Path<String>,
    ApiJson(request): ApiJson<TimeWindowsRequest>,
) -> Result<Json<Profile>, ApiError> {
    let windows = match &request.time_windows {
        Some(list) => Some(
            list.iter()
                .map(|w| {
                    let days: Vec<String> = w.days.iter().map(|d| d.name().to_owned()).collect();
                    mp_auth::TimeWindow::parse(&days, &w.from, &w.until)
                })
                .collect::<Result<Vec<_>, _>>()?,
        ),
        None => None,
    };
    let row = state
        .auth
        .set_time_windows(&principal, &profile_id, windows.as_deref())
        .await?;
    profile_answer(&state, row).await
}
