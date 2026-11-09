//! Libraries, folders, scans and scanned files (SRV-040, SRV-041). Paths appear in these
//! responses because every route here is admin-only (style guide section 3).

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{AppendHeaders, IntoResponse, Response};
use mp_auth::policy::Permission;
use mp_db::{
    DbError, FileRow, FolderRemoval, FolderRow, LibraryRow, NewFolder, NewLibrary, StreamRow,
};
use mp_events::{Event, ItemChange, LibraryChange};
use mp_library::browse::{BrowseError, browse, usable_roots};
use mp_library::{ContentType, DETECTION_SAMPLE, FolderError, inspect_folder, overall_type};
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::{IntoParams, ToSchema};

use crate::AppState;
use crate::authn::{ManageLibraries, Need, ScanLibraries, Signed};
use crate::extract::{ApiJson, ApiQuery};
use crate::paging::{PageQuery, next_cursor};
use crate::problem::{ApiError, Problem};
use crate::routes::audit::record;
use crate::routes::jobs::Job;
use crate::routes::rfc3339;

const MAX_NAME_CHARS: usize = 200;
const MAX_FOLDERS: usize = 100;

/// What a library or folder holds.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LibraryContentType {
    /// Films.
    Movies,
    /// Series.
    Shows,
    /// Audio.
    Music,
    /// Still pictures.
    Photos,
    /// Nothing recognisable yet.
    Unknown,
}

impl From<ContentType> for LibraryContentType {
    fn from(kind: ContentType) -> Self {
        match kind {
            ContentType::Movies => Self::Movies,
            ContentType::Shows => Self::Shows,
            ContentType::Music => Self::Music,
            ContentType::Photos => Self::Photos,
            ContentType::Unknown => Self::Unknown,
        }
    }
}

impl From<LibraryContentType> for ContentType {
    fn from(kind: LibraryContentType) -> Self {
        match kind {
            LibraryContentType::Movies => Self::Movies,
            LibraryContentType::Shows => Self::Shows,
            LibraryContentType::Music => Self::Music,
            LibraryContentType::Photos => Self::Photos,
            LibraryContentType::Unknown => Self::Unknown,
        }
    }
}

fn stored_type(text: &str) -> LibraryContentType {
    ContentType::from_stored(text).into()
}

/// A request to create a library.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"name": "Films", "folders": ["/mnt/media/films"]}))]
pub(crate) struct CreateLibraryRequest {
    /// The display name.
    pub name: String,
    /// Full paths of the folders on the server. A folder belongs to one library only.
    pub folders: Vec<String>,
    /// The library's type. Left out, it comes from what's detected in the folders.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_type: Option<LibraryContentType>,
}

/// A folder in a library, with what detection found.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"id": "fld_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "path": "/mnt/media/films", "detected_content_type": "movies", "detected_confidence_pct": 96, "is_mixed": false}))]
pub(crate) struct LibraryFolder {
    /// The folder's ID.
    pub id: String,
    /// Its real path on the server. Admins only.
    pub path: String,
    /// What it seems to hold.
    pub detected_content_type: LibraryContentType,
    /// How sure detection is, 0 to 100.
    pub detected_confidence_pct: i64,
    /// True when a sizeable part doesn't fit the detected type.
    pub is_mixed: bool,
}

/// A library.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"id": "lib_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "name": "Films", "content_type": "movies", "created_at": "2026-11-04T12:00:00Z", "folders": [], "item_count": 120}))]
pub(crate) struct Library {
    /// The library's ID.
    pub id: String,
    /// The display name.
    pub name: String,
    /// What it holds.
    pub content_type: LibraryContentType,
    /// When it was created.
    pub created_at: String,
    /// Its folders. Admins only: empty for anyone else.
    pub folders: Vec<LibraryFolder>,
    /// How many films and shows it holds, the same as its item list with no `parent_id`. Admins
    /// only: left out for anyone else.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_count: Option<i64>,
    /// Its newest scan, whatever its state: queued, running or ended. Left out for a library that
    /// has never been scanned, and for anyone but admins. Follow a running one with
    /// `library.scan_progressed` on the event channel.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_scan: Option<Job>,
}

/// One page of libraries.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"items": [], "next_cursor": "bGlicmFyaWVzfGxpYl8wMUo"}))]
pub(crate) struct LibraryList {
    /// This page.
    pub items: Vec<Library>,
    /// Pass this as `cursor` for the next page. Left out on the last page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// One track of a file.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"stream_index": 0, "kind": "video", "codec": "hevc", "width": 3840, "height": 2160, "bit_depth": 10, "color_transfer": "smpte2084", "dv_profile": 8, "dv_level": 6, "is_default": true, "is_forced": false}))]
pub(crate) struct MediaStream {
    /// Its position in the file.
    pub stream_index: i64,
    /// `video`, `audio`, `subtitle` or another kind. Clients must accept unknown kinds.
    pub kind: String,
    /// The codec name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    /// The codec profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Language tag as found in the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// Track title as found in the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Picture width in pixels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<i64>,
    /// Picture height in pixels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<i64>,
    /// Audio channels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channels: Option<i64>,
    /// Audio sample rate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample_rate_hz: Option<i64>,
    /// Bits per sample.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bit_depth: Option<i64>,
    /// Transfer function, such as `smpte2084` for PQ.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_transfer: Option<String>,
    /// Colour primaries.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_primaries: Option<String>,
    /// Dolby Vision profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dv_profile: Option<i64>,
    /// Dolby Vision level.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dv_level: Option<i64>,
    /// Flagged as the default track.
    pub is_default: bool,
    /// Flagged as forced.
    pub is_forced: bool,
}

impl From<StreamRow> for MediaStream {
    fn from(s: StreamRow) -> Self {
        MediaStream {
            stream_index: s.stream_index,
            kind: s.kind,
            codec: s.codec,
            profile: s.profile,
            language: s.language,
            title: s.title,
            width: s.width,
            height: s.height,
            channels: s.channels,
            sample_rate_hz: s.sample_rate_hz,
            bit_depth: s.bit_depth,
            color_transfer: s.color_transfer,
            color_primaries: s.color_primaries,
            dv_profile: s.dv_profile,
            dv_level: s.dv_level,
            is_default: s.is_default != 0,
            is_forced: s.is_forced != 0,
        }
    }
}

/// Whether a file could be read.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ProbeStatus {
    /// Read successfully.
    Ok,
    /// Could not be read. `probe_error_code` says why.
    Failed,
}

/// A file found by a scan.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"id": "file_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "folder_id": "fld_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "relative_path": "Film (2001)/Film (2001).mkv", "size_bytes": 1048576, "modified_at": "2026-11-04T12:00:00Z", "probe_status": "ok", "container": "matroska,webm", "duration_ms": 60000, "is_missing": false, "streams": []}))]
pub(crate) struct MediaFile {
    /// The file's ID. Stays the same when the file's contents change.
    pub id: String,
    /// The folder it's in.
    pub folder_id: String,
    /// Its path within that folder, always with `/`. Admins only: left out for anyone else.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relative_path: Option<String>,
    /// Size on disk.
    pub size_bytes: i64,
    /// Last change on disk.
    pub modified_at: String,
    /// Whether it could be read.
    pub probe_status: ProbeStatus,
    /// Why it couldn't be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub probe_error_code: Option<String>,
    /// Container format names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    /// Running time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<i64>,
    /// Overall bit rate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bit_rate_kbps: Option<i64>,
    /// True when the last full scan didn't find it on disk.
    pub is_missing: bool,
    /// The item it holds, once matched. Left out for files no item claims, such as trailers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_id: Option<String>,
    /// The edition this version is, such as `Director's Cut`, from `{edition-...}` in its name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edition: Option<String>,
    /// Its tracks.
    pub streams: Vec<MediaStream>,
}

/// A stored file and its tracks, as the API shows them.
pub(crate) fn media_file_view(row: FileRow, streams: Vec<StreamRow>) -> MediaFile {
    MediaFile {
        is_missing: row.missing_since_ms.is_some(),
        probe_status: if row.probe_status == "ok" {
            ProbeStatus::Ok
        } else {
            ProbeStatus::Failed
        },
        modified_at: rfc3339(row.modified_at_ms),
        id: row.id,
        folder_id: row.folder_id,
        relative_path: Some(row.relative_path),
        size_bytes: row.size_bytes,
        probe_error_code: row.probe_error_code,
        container: row.container,
        duration_ms: row.duration_ms,
        bit_rate_kbps: row.bit_rate_kbps,
        item_id: row.item_id,
        edition: row.edition,
        streams: streams.into_iter().map(Into::into).collect(),
    }
}

/// One page of a library's files.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"items": [], "next_cursor": "ZmlsZXN8ZmlsZV8wMUo"}))]
pub(crate) struct MediaFileList {
    /// This page.
    pub items: Vec<MediaFile>,
    /// Pass this as `cursor` for the next page. Left out on the last page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

fn folder_view(row: FolderRow) -> LibraryFolder {
    LibraryFolder {
        id: row.id,
        path: row.path,
        detected_content_type: stored_type(&row.detected_content_type),
        detected_confidence_pct: row.detected_confidence_pct,
        is_mixed: row.is_mixed != 0,
    }
}

fn library_view(row: LibraryRow, folders: Vec<FolderRow>) -> Library {
    Library {
        content_type: stored_type(&row.content_type),
        created_at: rfc3339(row.created_at_ms),
        id: row.id,
        name: row.name,
        folders: folders.into_iter().map(folder_view).collect(),
        item_count: None,
        last_scan: None,
    }
}

/// One library as an admin sees it: its folders, how many items it holds and its newest scan.
/// An admin whose own profile has a rating ceiling counts only what that ceiling lets them see.
async fn admin_library_view(
    state: &AppState,
    row: LibraryRow,
    max_age: Option<i64>,
) -> Result<Library, ApiError> {
    let folders = state.db.library_folders(&row.id).await?;
    let count = state
        .db
        .library_item_counts_rated(&row.id, &row.id, max_age)
        .await?
        .first()
        .map_or(0, |(_, n)| *n);
    let last_scan = state.db.last_scan(&row.id).await?.map(Job::from);
    let mut view = library_view(row, folders);
    view.item_count = Some(count);
    view.last_scan = last_scan;
    Ok(view)
}

fn not_found() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "LIBRARY.NOT_FOUND",
        "That library doesn't exist.",
    )
}

/// List the libraries this profile can reach, one page at a time.
///
/// Admins also get each library's folders and what detection found in them.
#[utoipa::path(
    get,
    path = "/api/v1/libraries",
    operation_id = "list_libraries",
    tag = "libraries",
    security(("access_token" = [])),
    params(PageQuery),
    responses(
        (status = 200, description = "One page of libraries", body = LibraryList),
        (status = 400, description = "Bad `limit` or `cursor`", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that, or the profile is outside its time windows (`POLICY.OUTSIDE_TIME_WINDOW`)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn list_libraries(
    Signed(principal): Signed,
    State(state): State<AppState>,
    ApiQuery(page): ApiQuery<PageQuery>,
) -> Result<Json<LibraryList>, ApiError> {
    const SCOPE: &str = "libraries";
    let (limit, after) = page.resolve(SCOPE)?;
    let scope = principal.library_scope()?;
    let rows = state
        .db
        .libraries_page(scope.filter(), after.as_deref(), limit)
        .await?;
    let mut folders: HashMap<String, Vec<FolderRow>> = HashMap::new();
    let mut counts: HashMap<String, i64> = HashMap::new();
    let is_admin = principal.allows(Permission::ManageLibraries);
    // File paths, counts and scans reach admins only (style guide section 3).
    if let (Some(first), Some(last), true) = (rows.first(), rows.last(), is_admin) {
        for folder in state
            .db
            .folders_for_library_range(&first.id, &last.id)
            .await?
        {
            folders
                .entry(folder.library_id.clone())
                .or_default()
                .push(folder);
        }
        counts.extend(
            state
                .db
                .library_item_counts_rated(&first.id, &last.id, principal.rating_ceiling())
                .await?,
        );
    }
    let next_cursor = next_cursor(SCOPE, rows.last().map(|r| r.id.as_str()), rows.len(), limit);
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let own = folders.remove(&row.id).unwrap_or_default();
        let last_scan = if is_admin {
            state.db.last_scan(&row.id).await?.map(Job::from)
        } else {
            None
        };
        let count = is_admin.then(|| counts.get(&row.id).copied().unwrap_or(0));
        let mut view = library_view(row, own);
        view.item_count = count;
        view.last_scan = last_scan;
        items.push(view);
    }
    Ok(Json(LibraryList { items, next_cursor }))
}

fn folder_problem(error: FolderError, index: usize) -> ApiError {
    let code = match error {
        FolderError::NotAbsolute => "LIBRARY.FOLDER_NOT_ABSOLUTE",
        FolderError::Unreadable => "LIBRARY.FOLDER_UNREADABLE",
        FolderError::NotAFolder => "LIBRARY.NOT_A_FOLDER",
        FolderError::NotUnicode => "LIBRARY.FOLDER_NOT_UNICODE",
    };
    let mut text = error.to_string();
    if let Some(first) = text.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    ApiError::invalid_field(&format!("folders[{index}]"), code, format!("{text}."))
}

/// Create a library.
///
/// Reads a sample of each folder to detect its type, then queues the library's first scan, so its
/// items start to appear at once. Follow the scan with `library.scan_progressed` and
/// `library.items_changed` on the event channel, or with `POST /api/v1/libraries/{library_id}/scan`,
/// which returns the scan already queued or running.
#[utoipa::path(
    post,
    path = "/api/v1/libraries",
    operation_id = "create_library",
    tag = "libraries",
    security(("access_token" = [])),
    request_body = CreateLibraryRequest,
    responses(
        (status = 201, description = "Created", body = Library, headers(("Location" = String, description = "Where to read it"))),
        (status = 400, description = "A field is invalid; the problem names it", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "A folder already belongs to a library", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn create_library(
    Need(principal, _): Need<ManageLibraries>,
    State(state): State<AppState>,
    ApiJson(request): ApiJson<CreateLibraryRequest>,
) -> Result<Response, ApiError> {
    let name = request.name.trim().to_string();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        return Err(ApiError::invalid_field(
            "name",
            "REQUEST.OUT_OF_RANGE",
            format!("`name` must have between 1 and {MAX_NAME_CHARS} characters."),
        ));
    }
    if request.folders.is_empty() || request.folders.len() > MAX_FOLDERS {
        return Err(ApiError::invalid_field(
            "folders",
            "REQUEST.OUT_OF_RANGE",
            format!("`folders` must list between 1 and {MAX_FOLDERS} folders."),
        ));
    }
    let folders = request.folders;
    let inspected = tokio::task::spawn_blocking(move || {
        folders
            .iter()
            .enumerate()
            .map(|(i, path)| {
                inspect_folder(path, DETECTION_SAMPLE).map_err(|e| folder_problem(e, i))
            })
            .collect::<Result<Vec<_>, ApiError>>()
    })
    .await
    .map_err(|_| ApiError::internal())??;

    let detections: Vec<_> = inspected.iter().map(|f| f.detection.clone()).collect();
    let content_type = request
        .content_type
        .map_or_else(|| overall_type(&detections), Into::into);
    let new_folders = inspected
        .into_iter()
        .map(|f| NewFolder {
            path: f.path,
            detected_content_type: f.detection.content_type.as_str().to_string(),
            detected_confidence_pct: i64::from(f.detection.confidence_pct),
            is_mixed: f.detection.is_mixed,
        })
        .collect();
    let row = state
        .db
        .create_library(NewLibrary {
            name,
            content_type: content_type.as_str().to_string(),
            folders: new_folders,
        })
        .await
        .map_err(|error| match error {
            DbError::Conflict => ApiError::new(
                StatusCode::CONFLICT,
                "LIBRARY.FOLDER_IN_USE",
                "One of these folders already belongs to a library.",
            ),
            other => other.into(),
        })?;
    // The first scan starts now, not when someone remembers to ask (SRV-044, journey J1 step 4).
    // Its items are stored and announced as it goes, so the first ones show within seconds.
    let scan = mp_scanner::enqueue_scan(&state.queue, &row.id).await?;
    let folders = state.db.library_folders(&row.id).await?;
    record(
        &state,
        &principal,
        "library.created",
        Some(&row.id),
        json!({
            "name": row.name,
            "content_type": row.content_type,
            "folders": folders.iter().map(|f| &f.path).collect::<Vec<_>>(),
            "scan_job_id": scan.id,
        }),
    )
    .await?;
    tracing::info!(library_id = %row.id, job_id = %scan.id, "library created, first scan queued");
    publish(&state, &row.id, LibraryChange::Created, Vec::new());
    let location = format!("/api/v1/libraries/{}", row.id);
    let body = admin_library_view(&state, row, principal.rating_ceiling()).await?;
    Ok((
        StatusCode::CREATED,
        AppendHeaders([(header::LOCATION, location)]),
        Json(body),
    )
        .into_response())
}

/// Read one library this profile can reach.
///
/// Admins also get its folders and what detection found in them. A library the caller can't reach
/// gives 404, the same as one that doesn't exist.
#[utoipa::path(
    get,
    path = "/api/v1/libraries/{library_id}",
    operation_id = "get_library",
    tag = "libraries",
    security(("access_token" = [])),
    params(("library_id" = String, Path, description = "The library's ID")),
    responses(
        (status = 200, description = "The library", body = Library),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that, or the profile is outside its time windows (`POLICY.OUTSIDE_TIME_WINDOW`)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such library", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn get_library(
    Signed(principal): Signed,
    State(state): State<AppState>,
    Path(library_id): Path<String>,
) -> Result<Json<Library>, ApiError> {
    let scope = principal.library_scope()?;
    let row = state
        .db
        .library_filtered(&library_id, scope.filter())
        .await?
        .ok_or_else(not_found)?;
    if principal.allows(Permission::ManageLibraries) {
        return Ok(Json(
            admin_library_view(&state, row, principal.rating_ceiling()).await?,
        ));
    }
    Ok(Json(library_view(row, Vec::new())))
}

/// Start scanning a library.
///
/// If a scan is already queued or running, returns that job.
#[utoipa::path(
    post,
    path = "/api/v1/libraries/{library_id}/scan",
    operation_id = "start_library_scan",
    tag = "libraries",
    security(("access_token" = [])),
    params(("library_id" = String, Path, description = "The library's ID")),
    responses(
        (status = 202, description = "Queued. Read the job for progress", body = Job, headers(("Location" = String, description = "Where to read the job"))),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such library", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn start_library_scan(
    Need(principal, _): Need<ScanLibraries>,
    State(state): State<AppState>,
    Path(library_id): Path<String>,
) -> Result<Response, ApiError> {
    state.db.library(&library_id).await?.ok_or_else(not_found)?;
    let row = mp_scanner::enqueue_scan(&state.queue, &library_id).await?;
    // A scan already queued or running is returned as it is; the request is still logged, with it.
    record(
        &state,
        &principal,
        "library.scan_requested",
        Some(&library_id),
        json!({"job_id": row.id}),
    )
    .await?;
    let location = format!("/api/v1/jobs/{}", row.id);
    let body: Job = row.into();
    Ok((
        StatusCode::ACCEPTED,
        AppendHeaders([(header::LOCATION, location)]),
        Json(body),
    )
        .into_response())
}

/// List the files a scan found in a library, one page at a time.
///
/// Each file comes with its tracks. Files no longer on disk stay listed, with `is_missing` set. An admin
/// whose own profile has a rating ceiling sees only the files that ceiling allows.
#[utoipa::path(
    get,
    path = "/api/v1/libraries/{library_id}/files",
    operation_id = "list_library_files",
    tag = "libraries",
    security(("access_token" = [])),
    params(("library_id" = String, Path, description = "The library's ID"), PageQuery),
    responses(
        (status = 200, description = "One page of files", body = MediaFileList),
        (status = 400, description = "Bad `limit` or `cursor`", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such library", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn list_library_files(
    Need(principal, _): Need<ManageLibraries>,
    State(state): State<AppState>,
    Path(library_id): Path<String>,
    ApiQuery(page): ApiQuery<PageQuery>,
) -> Result<Json<MediaFileList>, ApiError> {
    state.db.library(&library_id).await?.ok_or_else(not_found)?;
    let scope = format!("files:{library_id}");
    let (limit, after) = page.resolve(&scope)?;
    // An admin's own profile can carry a ceiling too, and it holds here as everywhere (SRV-291).
    let rows = state
        .db
        .files_page_rated(
            &library_id,
            after.as_deref(),
            limit,
            principal.rating_ceiling(),
        )
        .await?;
    let mut streams: HashMap<String, Vec<StreamRow>> = HashMap::new();
    if let (Some(first), Some(last)) = (rows.first(), rows.last()) {
        for stream in state
            .db
            .streams_for_file_range(&library_id, &first.id, &last.id)
            .await?
        {
            streams
                .entry(stream.file_id.clone())
                .or_default()
                .push(stream);
        }
    }
    let next_cursor = next_cursor(
        &scope,
        rows.last().map(|r| r.id.as_str()),
        rows.len(),
        limit,
    );
    let items = rows
        .into_iter()
        .map(|row: FileRow| {
            let own = streams.remove(&row.id).unwrap_or_default();
            media_file_view(row, own)
        })
        .collect();
    Ok(Json(MediaFileList { items, next_cursor }))
}

/// Tells the event channel a library changed.
fn publish(state: &AppState, library_id: &str, change: LibraryChange, granted: Vec<String>) {
    state.events.bus.publish(Event::LibraryChanged {
        library_id: library_id.to_string(),
        change,
        granted_profiles: granted,
    });
}

fn path_problem(error: FolderError) -> ApiError {
    let code = match error {
        FolderError::NotAbsolute => "LIBRARY.FOLDER_NOT_ABSOLUTE",
        FolderError::Unreadable => "LIBRARY.FOLDER_UNREADABLE",
        FolderError::NotAFolder => "LIBRARY.NOT_A_FOLDER",
        FolderError::NotUnicode => "LIBRARY.FOLDER_NOT_UNICODE",
    };
    let mut text = error.to_string();
    if let Some(first) = text.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    ApiError::invalid_field("path", code, format!("{text}."))
}

fn folder_in_use() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "LIBRARY.FOLDER_IN_USE",
        "That folder already belongs to a library.",
    )
}

/// Changes to a library. Leave out what stays the same.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"name": "Films", "content_type": "movies"}))]
pub(crate) struct UpdateLibraryRequest {
    /// A new display name.
    pub name: Option<String>,
    /// A new type. Every file is matched again under it, by a scan that starts at once.
    pub content_type: Option<LibraryContentType>,
}

/// Rename a library, or change its type.
///
/// A new name takes effect at once. A new type changes how each file is read, as a film or as an
/// episode, so every file in the library is matched again, by a scan queued at once (follow it with
/// `last_scan` or `library.scan_progressed`). A film or episode the new type reads the same way keeps
/// its ID, its fields and locks, and its watch history. One that now reads as another kind becomes a
/// new item, and the old one is deleted once no file holds it; its watch history stays on the server
/// but isn't shown with the new item. Sends `library.changed` with `updated`.
#[utoipa::path(
    patch,
    path = "/api/v1/libraries/{library_id}",
    operation_id = "update_library",
    tag = "libraries",
    security(("access_token" = [])),
    params(("library_id" = String, Path, description = "The library's ID")),
    request_body = UpdateLibraryRequest,
    responses(
        (status = 200, description = "The library as it is now", body = Library),
        (status = 400, description = "A field is invalid, or there's nothing to change", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such library", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn update_library(
    Need(principal, _): Need<ManageLibraries>,
    State(state): State<AppState>,
    Path(library_id): Path<String>,
    ApiJson(request): ApiJson<UpdateLibraryRequest>,
) -> Result<Json<Library>, ApiError> {
    let name = match request.name.as_deref().map(str::trim) {
        Some(name) if name.is_empty() || name.chars().count() > MAX_NAME_CHARS => {
            return Err(ApiError::invalid_field(
                "name",
                "REQUEST.OUT_OF_RANGE",
                format!("`name` must have between 1 and {MAX_NAME_CHARS} characters."),
            ));
        }
        other => other.map(str::to_string),
    };
    if name.is_none() && request.content_type.is_none() {
        return Err(ApiError::invalid_field(
            "name",
            "REQUEST.MISSING",
            "Give a new `name` or `content_type`.",
        ));
    }
    let row = state.db.library(&library_id).await?.ok_or_else(not_found)?;
    let mut detail = serde_json::Map::new();
    if let Some(name) = &name {
        state.db.rename_library(&library_id, name).await?;
        detail.insert("name".into(), json!({"from": row.name, "to": name}));
    }
    if let Some(kind) = request.content_type {
        let new_type = ContentType::from(kind).as_str();
        if new_type != row.content_type {
            state.db.change_library_type(&library_id, new_type).await?;
            let scan = mp_scanner::enqueue_scan(&state.queue, &library_id).await?;
            tracing::info!(%library_id, job_id = %scan.id, "library type changed, files to be matched again");
            detail.insert(
                "content_type".into(),
                json!({"from": row.content_type, "to": new_type}),
            );
            detail.insert("scan_job_id".into(), json!(scan.id));
        }
    }
    record(
        &state,
        &principal,
        "library.changed",
        Some(&library_id),
        serde_json::Value::Object(detail),
    )
    .await?;
    publish(&state, &library_id, LibraryChange::Updated, Vec::new());
    let row = state.db.library(&library_id).await?.ok_or_else(not_found)?;
    Ok(Json(
        admin_library_view(&state, row, principal.rating_ceiling()).await?,
    ))
}

/// A folder to add to a library.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"path": "/mnt/media/more films"}))]
pub(crate) struct AddFolderRequest {
    /// The folder's full path on the server, as `GET /api/v1/admin/folders` shows it.
    pub path: String,
}

/// Add a folder to a library.
///
/// Reads a sample of it to detect its type, as creating a library does, then queues a scan, so its
/// items start to appear at once. A folder this library had and took out comes back with its files,
/// which keep their items and watch history. A folder another library took out is cleared from that
/// library first, as if that library had been deleted, so watch history follows its films and
/// episodes here when their files are found. Sends `library.changed` with `folders_changed`.
#[utoipa::path(
    post,
    path = "/api/v1/libraries/{library_id}/folders",
    operation_id = "add_library_folder",
    tag = "libraries",
    security(("access_token" = [])),
    params(("library_id" = String, Path, description = "The library's ID")),
    request_body = AddFolderRequest,
    responses(
        (status = 201, description = "Added. The library as it is now", body = Library, headers(("Location" = String, description = "Where to read the library"))),
        (status = 400, description = "The path is invalid; the problem says why", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such library", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The folder already belongs to a library", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn add_library_folder(
    Need(principal, _): Need<ManageLibraries>,
    State(state): State<AppState>,
    Path(library_id): Path<String>,
    ApiJson(request): ApiJson<AddFolderRequest>,
) -> Result<Response, ApiError> {
    state.db.library(&library_id).await?.ok_or_else(not_found)?;
    if state.db.library_folders(&library_id).await?.len() >= MAX_FOLDERS {
        return Err(ApiError::invalid_field(
            "path",
            "REQUEST.OUT_OF_RANGE",
            format!("A library has at most {MAX_FOLDERS} folders."),
        ));
    }
    let path = request.path;
    let inspected = tokio::task::spawn_blocking(move || inspect_folder(&path, DETECTION_SAMPLE))
        .await
        .map_err(|_| ApiError::internal())?
        .map_err(path_problem)?;
    let folder = NewFolder {
        path: inspected.path,
        detected_content_type: inspected.detection.content_type.as_str().to_string(),
        detected_confidence_pct: i64::from(inspected.detection.confidence_pct),
        is_mixed: inspected.detection.is_mixed,
    };
    let (added, revived) = state
        .db
        .add_library_folder(&library_id, &folder)
        .await
        .map_err(|error| match error {
            DbError::Conflict => folder_in_use(),
            other => other.into(),
        })?;
    let scan = mp_scanner::enqueue_scan(&state.queue, &library_id).await?;
    record(
        &state,
        &principal,
        "library.folder_added",
        Some(&library_id),
        json!({
            "folder_id": added.id,
            "path": added.path,
            "revived": revived,
            "scan_job_id": scan.id,
        }),
    )
    .await?;
    tracing::info!(%library_id, folder_id = %added.id, revived, job_id = %scan.id, "folder added, scan queued");
    publish(
        &state,
        &library_id,
        LibraryChange::FoldersChanged,
        Vec::new(),
    );
    let row = state.db.library(&library_id).await?.ok_or_else(not_found)?;
    let body = admin_library_view(&state, row, principal.rating_ceiling()).await?;
    Ok((
        StatusCode::CREATED,
        AppendHeaders([(header::LOCATION, format!("/api/v1/libraries/{library_id}"))]),
        Json(body),
    )
        .into_response())
}

/// Take a folder out of a library.
///
/// Nothing on disk is touched. The folder's files are treated as if they'd been deleted: they're
/// flagged missing (`is_missing`), and their films and episodes stay, with their details, locks and
/// watch history, though they can't be played. If those files show up in another folder of this
/// library, a scan recognises them by fingerprint and they keep their items. Adding the folder back
/// brings its files back. Scans and the folder watcher stop reading it. A library keeps at least one
/// folder: to remove the last, delete the library. Sends `library.changed` with `folders_changed`,
/// and `library.items_changed` for the items that lost a file.
#[utoipa::path(
    delete,
    path = "/api/v1/libraries/{library_id}/folders/{folder_id}",
    operation_id = "remove_library_folder",
    tag = "libraries",
    security(("access_token" = [])),
    params(
        ("library_id" = String, Path, description = "The library's ID"),
        ("folder_id" = String, Path, description = "The folder's ID"),
    ),
    responses(
        (status = 200, description = "Taken out. The library as it is now", body = Library),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such library, or no such folder in it", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "It's the library's last folder: `REQUEST.NOT_ALLOWED`", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn remove_library_folder(
    Need(principal, _): Need<ManageLibraries>,
    State(state): State<AppState>,
    Path((library_id, folder_id)): Path<(String, String)>,
) -> Result<Json<Library>, ApiError> {
    state.db.library(&library_id).await?.ok_or_else(not_found)?;
    let path = state
        .db
        .library_folders(&library_id)
        .await?
        .into_iter()
        .find(|f| f.id == folder_id)
        .map(|f| f.path);
    let items = match state
        .db
        .remove_library_folder(&library_id, &folder_id)
        .await?
    {
        FolderRemoval::Removed { items } => items,
        FolderRemoval::NotFound => {
            return Err(ApiError::new(
                StatusCode::NOT_FOUND,
                "LIBRARY.NOT_FOUND",
                "That folder isn't in this library.",
            ));
        }
        FolderRemoval::LastFolder => {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "REQUEST.NOT_ALLOWED",
                "A library keeps at least one folder. Delete the library instead.",
            ));
        }
    };
    record(
        &state,
        &principal,
        "library.folder_removed",
        Some(&library_id),
        json!({"folder_id": folder_id, "path": path, "items_without_a_file": items.len()}),
    )
    .await?;
    tracing::info!(%library_id, %folder_id, items = items.len(), "folder taken out of its library");
    publish(
        &state,
        &library_id,
        LibraryChange::FoldersChanged,
        Vec::new(),
    );
    let mut changes = Vec::new();
    for item_id in items {
        if let Some(item) = state.db.item(&item_id).await? {
            changes.push(ItemChange {
                item_id: item.id,
                kind: item.kind,
                parent_id: item.parent_id,
                added: false,
            });
        }
    }
    if !changes.is_empty() {
        state.events.bus.publish(Event::ItemsChanged {
            library_id: library_id.clone(),
            items: changes,
        });
    }
    let row = state.db.library(&library_id).await?.ok_or_else(not_found)?;
    Ok(Json(
        admin_library_view(&state, row, principal.rating_ceiling()).await?,
    ))
}

/// Delete a library.
///
/// Nothing on disk is touched. The library goes, with its folders, the server's record of its files
/// and their tracks, its films, shows, seasons and episodes with their details and locks, and every
/// profile's access to it. Scans of it still waiting are dropped. **Watch history is kept**: if the
/// same files are added again, to a new library or another one, each film and episode whose file is
/// recognised by its fingerprint comes back under its old ID, with its watch history and place in
/// Continue watching. Files the server never fingerprinted, or that changed since, come back as new.
/// Details typed by hand and locks don't come back. Sends `library.changed` with `deleted`.
#[utoipa::path(
    delete,
    path = "/api/v1/libraries/{library_id}",
    operation_id = "delete_library",
    tag = "libraries",
    security(("access_token" = [])),
    params(("library_id" = String, Path, description = "The library's ID")),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such library", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn delete_library(
    Need(principal, _): Need<ManageLibraries>,
    State(state): State<AppState>,
    Path(library_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let before = state.db.library(&library_id).await?;
    let deleted = state
        .db
        .delete_library(&library_id)
        .await?
        .ok_or_else(not_found)?;
    record(
        &state,
        &principal,
        "library.deleted",
        Some(&library_id),
        json!({
            "name": before.as_ref().map(|l| &l.name),
            "content_type": before.as_ref().map(|l| &l.content_type),
            "retired_files": deleted.retired_files,
        }),
    )
    .await?;
    tracing::info!(%library_id, retired_files = deleted.retired_files, "library deleted");
    publish(
        &state,
        &library_id,
        LibraryChange::Deleted,
        deleted.granted_profiles,
    );
    Ok(StatusCode::NO_CONTENT)
}

/// Which folder to list.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct BrowseQuery {
    /// A folder's full path, as an earlier answer gave it. Leave out for the starting places.
    pub path: Option<String>,
}

/// One folder on the server.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"name": "Films", "path": "/mnt/media/Films", "library_id": "lib_01J9ZZZZZZZZZZZZZZZZZZZZZZ"}))]
pub(crate) struct ServerFolder {
    /// Its name, or for a starting place its full path.
    pub name: String,
    /// Its full path, with links resolved. Give it to `path` here to go in, or to a library.
    pub path: String,
    /// The library it already belongs to, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub library_id: Option<String>,
}

/// The folders in one folder on the server.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"path": "/mnt/media", "parent": "/mnt", "folders": [{"name": "Films", "path": "/mnt/media/Films"}], "truncated": false}))]
pub(crate) struct ServerFolderList {
    /// The folder listed. Left out for the starting places.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The folder above, to go up. Left out at a starting place, where up is the starting places.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Its subfolders, by name. Files aren't listed.
    pub folders: Vec<ServerFolder>,
    /// True when there were more than 2,000 and the rest aren't listed. Type the path instead.
    pub truncated: bool,
}

/// Browse the server's folders, to pick one for a library.
///
/// Lists the subfolders of `path`, or with no `path` the starting places: the `library.browse_roots`
/// setting, or if that's empty the system's usual places for media (`/mnt`, `/media` and `/srv` on
/// Linux, `/Volumes` on macOS, every drive but the system's on Windows, and the Movies, Videos,
/// Music, Pictures and Media folders in the server account's home). Nothing outside them is listed,
/// and a path outside them, as written or once its links are resolved, is refused with
/// `REQUEST.NOT_ALLOWED` whether or not it exists. Only folders are listed, never files, and hidden
/// ones aren't. Each says which library it already belongs to. The setting can only be changed in
/// the config file, not through this API. Admins only.
#[utoipa::path(
    get,
    path = "/api/v1/admin/folders",
    operation_id = "browse_server_folders",
    tag = "libraries",
    security(("access_token" = [])),
    params(BrowseQuery),
    responses(
        (status = 200, description = "The folders", body = ServerFolderList),
        (status = 400, description = "The path is outside the starting places, isn't a full path, or isn't a readable folder; the problem says which", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn browse_server_folders(
    _: Need<ManageLibraries>,
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<BrowseQuery>,
) -> Result<Json<ServerFolderList>, ApiError> {
    let configured = state.config.get().browse_roots.clone();
    let listing = tokio::task::spawn_blocking(move || {
        let roots = usable_roots(&configured);
        browse(&roots, query.path.as_deref())
    })
    .await
    .map_err(|_| ApiError::internal())?
    .map_err(|error| {
        let code = match error {
            BrowseError::NotAbsolute => "LIBRARY.FOLDER_NOT_ABSOLUTE",
            BrowseError::OutsideRoots => "REQUEST.NOT_ALLOWED",
            BrowseError::Unreadable => "LIBRARY.FOLDER_UNREADABLE",
            BrowseError::NotAFolder => "LIBRARY.NOT_A_FOLDER",
            BrowseError::NotUnicode => "LIBRARY.FOLDER_NOT_UNICODE",
        };
        let mut text = error.to_string();
        if let Some(first) = text.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        ApiError::invalid_field("path", code, format!("{text}."))
    })?;
    let in_use: HashMap<String, String> = state.db.folders_in_use().await?.into_iter().collect();
    let folders = listing
        .folders
        .into_iter()
        .map(|entry| ServerFolder {
            library_id: in_use.get(&entry.path).cloned(),
            name: entry.name,
            path: entry.path,
        })
        .collect();
    Ok(Json(ServerFolderList {
        path: listing.path,
        parent: listing.parent,
        folders,
        truncated: listing.truncated,
    }))
}
