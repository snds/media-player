//! Items: films, shows, seasons and episodes, matched from local sources (SRV-050, SRV-045).
//!
//! Anyone who may browse libraries reads items, in the libraries they reach (SRV-036). A profile
//! with a `rating_ceiling_age` sees only items whose rating is known and allows that age, in lists
//! and by ID (SRV-291). An item above it, or with no known rating, answers just as one that doesn't
//! exist, and a list skips it in the SQL, so pages stay full and cursors stay right. An episode with
//! no rating of its own takes its season's, then its show's. Listing the children of a season or
//! show the caller can't see gives an empty list, as for a made-up parent. File paths in an item's
//! versions reach admins only.

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use mp_auth::policy::Permission;
use mp_db::{FieldSource, ItemKind, ItemRow, StreamRow};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::AppState;
use crate::authn::Signed;
use crate::extract::ApiQuery;
use crate::paging::{PageQuery, next_cursor};
use crate::problem::{ApiError, Problem};
use crate::routes::libraries::{MediaFile, media_file_view};
use crate::routes::rfc3339;

/// The most versions one item's answer lists.
const MAX_ITEM_FILES: i64 = 100;

/// What an item is.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ItemKindView {
    /// A film.
    Movie,
    /// A series.
    Show,
    /// One season of a series.
    Season,
    /// One episode.
    Episode,
}

/// Where a value came from, weakest first.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ItemFieldSource {
    /// The file or folder name.
    Filename,
    /// Tags inside the file.
    Tags,
    /// An NFO file beside it.
    Nfo,
    /// Set by a person.
    Manual,
}

impl From<FieldSource> for ItemFieldSource {
    fn from(source: FieldSource) -> Self {
        match source {
            FieldSource::Filename => Self::Filename,
            FieldSource::Tags => Self::Tags,
            FieldSource::Nfo => Self::Nfo,
            FieldSource::Manual => Self::Manual,
        }
    }
}

/// A film, show, season or episode.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"id": "itm_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "library_id": "lib_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "kind": "movie", "title": "The Quiet Hill", "sort_title": "quiet hill", "year": 1998, "content_rating": "PG-13", "rating_min_age": 13, "match_source": "nfo", "match_confidence_pct": 95, "created_at": "2026-11-07T12:00:00Z", "updated_at": "2026-11-07T12:00:00Z"}))]
pub(crate) struct Item {
    /// The item's ID. Stays the same when its files move or are renamed.
    pub id: String,
    /// The library it's in.
    pub library_id: String,
    /// What it is.
    pub kind: ItemKindView,
    /// A season's show, or an episode's season.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// The display title.
    pub title: String,
    /// The title to sort by.
    pub sort_title: String,
    /// The title in its own language.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_title: Option<String>,
    /// The year it came out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i64>,
    /// The summary.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overview: Option<String>,
    /// For a season or an episode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season_number: Option<i64>,
    /// For an episode. Left out for a daily show's episode, placed by `air_date`, unless an NFO
    /// file or tags gave the show's own numbering.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episode_number: Option<i64>,
    /// For an episode, the day it first aired, `YYYY-MM-DD`. A daily show's episodes sort and
    /// follow on by it. A season with no number and a year for a title, such as `2024`, groups a
    /// daily show's episodes by the year they aired.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub air_date: Option<String>,
    /// For an episode held in one file with others, the episodes that file holds, so a client can
    /// show "Episodes 3-4". Each has an item of its own, and all of them list the file. Playing
    /// the file starts at the first, and finishing it counts every one of them as watched.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episodes_in_file: Option<EpisodeRange>,
    /// The content rating as found, such as `PG-13` or `gb:15`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_rating: Option<String>,
    /// The youngest age the rating allows, 0 to 21. Left out when the rating is unknown, which
    /// doesn't mean suitable for everyone. An episode without one takes its show's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rating_min_age: Option<i64>,
    /// The strongest source that told the server which item this is.
    pub match_source: ItemFieldSource,
    /// How sure the match is, 0 to 100.
    pub match_confidence_pct: i64,
    /// When the item was made.
    pub created_at: String,
    /// When one of its fields last changed.
    pub updated_at: String,
}

/// The first and last episode numbers one file holds.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[schema(example = json!({"first": 3, "last": 4}))]
pub(crate) struct EpisodeRange {
    /// The first episode, where the file's playback starts.
    pub first: i64,
    /// The last episode.
    pub last: i64,
}

/// One page of items.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"items": [], "next_cursor": "aXRlbXN8aXRtXzAxSg"}))]
pub(crate) struct ItemList {
    /// This page.
    pub items: Vec<Item>,
    /// Pass this as `cursor` for the next page. Left out on the last page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// Where one field's value came from, and whether it's locked.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"field": "title", "source": "nfo", "is_locked": false}))]
pub(crate) struct ItemFieldState {
    /// `title`, `sort_title`, `original_title`, `year`, `overview` or `content_rating`. Clients
    /// must accept others.
    pub field: String,
    /// Where its value came from.
    pub source: ItemFieldSource,
    /// True when no scan may change it (SRV-054).
    pub is_locked: bool,
}

/// An ID in another catalogue. The server reads these from local files, or a person sets them
/// with fix match.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"provider": "tmdb", "value": "900001", "is_locked": false}))]
pub(crate) struct ExternalId {
    /// `imdb`, `tmdb` or `tvdb`. Clients must accept others.
    pub provider: String,
    /// The ID.
    pub value: String,
    /// True when a person set it, or kept it by moving a file into this item: no scan changes
    /// it (SRV-055).
    pub is_locked: bool,
}

/// An item, where its fields came from, and the files that hold it. The same fields as [`Item`],
/// and three more.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"id": "itm_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "library_id": "lib_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "kind": "movie", "title": "The Quiet Hill", "sort_title": "quiet hill", "year": 1998, "match_source": "nfo", "match_confidence_pct": 95, "created_at": "2026-11-07T12:00:00Z", "updated_at": "2026-11-07T12:00:00Z", "fields": [{"field": "title", "source": "nfo", "is_locked": false}], "external_ids": [{"provider": "tmdb", "value": "900001", "is_locked": false}], "files": []}))]
pub(crate) struct ItemDetail {
    /// The item's ID. Stays the same when its files move or are renamed.
    pub id: String,
    /// The library it's in.
    pub library_id: String,
    /// What it is.
    pub kind: ItemKindView,
    /// A season's show, or an episode's season.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// The display title.
    pub title: String,
    /// The title to sort by.
    pub sort_title: String,
    /// The title in its own language.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_title: Option<String>,
    /// The year it came out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i64>,
    /// The summary.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overview: Option<String>,
    /// For a season or an episode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season_number: Option<i64>,
    /// For an episode. Left out for a daily show's episode, placed by `air_date`, unless an NFO
    /// file or tags gave the show's own numbering.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episode_number: Option<i64>,
    /// For an episode, the day it first aired, `YYYY-MM-DD`. A daily show's episodes sort and
    /// follow on by it. A season with no number and a year for a title, such as `2024`, groups a
    /// daily show's episodes by the year they aired.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub air_date: Option<String>,
    /// For an episode held in one file with others, the episodes that file holds, so a client can
    /// show "Episodes 3-4". Each has an item of its own, and all of them list the file. Playing
    /// the file starts at the first, and finishing it counts every one of them as watched.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episodes_in_file: Option<EpisodeRange>,
    /// The content rating as found, such as `PG-13` or `gb:15`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_rating: Option<String>,
    /// The youngest age the rating allows, 0 to 21. Left out when the rating is unknown, which
    /// doesn't mean suitable for everyone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rating_min_age: Option<i64>,
    /// The strongest source that told the server which item this is.
    pub match_source: ItemFieldSource,
    /// How sure the match is, 0 to 100.
    pub match_confidence_pct: i64,
    /// When the item was made.
    pub created_at: String,
    /// When one of its fields last changed.
    pub updated_at: String,
    /// Where each field came from.
    pub fields: Vec<ItemFieldState>,
    /// IDs in other catalogues, from NFO files and names.
    pub external_ids: Vec<ExternalId>,
    /// Its versions: the files that hold it, at most 100. Shows and seasons hold none.
    pub files: Vec<MediaFile>,
}

/// Which items to list.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ItemListQuery {
    /// A show's or season's ID, for its seasons or episodes. Leave out for films and shows.
    pub parent_id: Option<String>,
}

pub(crate) fn kind_view(stored: &str) -> ItemKindView {
    match ItemKind::from_stored(stored) {
        Some(ItemKind::Show) => ItemKindView::Show,
        Some(ItemKind::Season) => ItemKindView::Season,
        Some(ItemKind::Episode) => ItemKindView::Episode,
        Some(ItemKind::Movie) | None => ItemKindView::Movie,
    }
}

pub(crate) fn item_view(row: ItemRow) -> Item {
    Item {
        kind: kind_view(&row.kind),
        match_source: FieldSource::from_stored(&row.match_source).into(),
        created_at: rfc3339(row.created_at_ms),
        updated_at: rfc3339(row.updated_at_ms),
        id: row.id,
        library_id: row.library_id,
        parent_id: row.parent_id,
        title: row.title,
        sort_title: row.sort_title,
        original_title: row.original_title,
        year: row.year,
        overview: row.overview,
        season_number: row.season_number,
        episode_number: row.episode_number,
        air_date: row.air_date,
        episodes_in_file: match (row.file_episode_first, row.file_episode_last) {
            (Some(first), Some(last)) => Some(EpisodeRange { first, last }),
            _ => None,
        },
        content_rating: row.content_rating,
        rating_min_age: row.rating_min_age,
        match_confidence_pct: row.match_confidence_pct,
    }
}

fn library_not_found() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "LIBRARY.NOT_FOUND",
        "That library doesn't exist.",
    )
}

fn item_not_found() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "ITEM.NOT_FOUND",
        "That item doesn't exist.",
    )
}

/// List a library's items, one page at a time.
///
/// With no `parent_id`, its films and shows. With a show's ID, its seasons, and with a season's,
/// its episodes. A scan makes and updates items. A profile with a rating ceiling sees only items
/// whose rating is known and allows its age. A library the caller can't reach gives 404.
#[utoipa::path(
    get,
    path = "/api/v1/libraries/{library_id}/items",
    operation_id = "list_library_items",
    tag = "libraries",
    security(("access_token" = [])),
    params(("library_id" = String, Path, description = "The library's ID"), PageQuery, ItemListQuery),
    responses(
        (status = 200, description = "One page of items", body = ItemList),
        (status = 400, description = "Bad `limit` or `cursor`", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that, or the profile is outside its time windows (`POLICY.OUTSIDE_TIME_WINDOW`)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such library", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn list_library_items(
    Signed(principal): Signed,
    State(state): State<AppState>,
    Path(library_id): Path<String>,
    ApiQuery(page): ApiQuery<PageQuery>,
    ApiQuery(query): ApiQuery<ItemListQuery>,
) -> Result<Json<ItemList>, ApiError> {
    let scope = principal.content_scope()?;
    state
        .db
        .library_filtered(&library_id, scope.libraries.filter())
        .await?
        .ok_or_else(library_not_found)?;
    let parent = query.parent_id.as_deref();
    // A cursor only works on the list that made it, parent and all.
    let cursor_scope = format!("items:{library_id}:{}", parent.unwrap_or(""));
    let (limit, after) = page.resolve(&cursor_scope)?;
    // Under a ceiling, a parent the caller can't see lists nothing, as one that doesn't exist does.
    if let Some(parent) = parent
        && scope.max_age.is_some()
        && state
            .db
            .item_filtered(parent, scope.filter())
            .await?
            .is_none()
    {
        return Ok(Json(ItemList {
            items: Vec::new(),
            next_cursor: None,
        }));
    }
    let rows = state
        .db
        .items_page_rated(&library_id, parent, after.as_deref(), limit, scope.max_age)
        .await?;
    let next_cursor = next_cursor(
        &cursor_scope,
        rows.last().map(|r| r.id.as_str()),
        rows.len(),
        limit,
    );
    let items = rows.into_iter().map(item_view).collect();
    Ok(Json(ItemList { items, next_cursor }))
}

/// Read one item, with where each field came from and the files that hold it.
///
/// A film or episode lists its versions, each with its tracks and edition. A show or season holds
/// no files: list its children with `parent_id`. A locked field is never changed by a scan. An item
/// the caller can't reach, by library or by rating ceiling, gives 404. File paths reach admins only.
#[utoipa::path(
    get,
    path = "/api/v1/items/{item_id}",
    operation_id = "get_item",
    tag = "libraries",
    security(("access_token" = [])),
    params(("item_id" = String, Path, description = "The item's ID")),
    responses(
        (status = 200, description = "The item", body = ItemDetail),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that, or the profile is outside its time windows (`POLICY.OUTSIDE_TIME_WINDOW`)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such item", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn get_item(
    Signed(principal): Signed,
    State(state): State<AppState>,
    Path(item_id): Path<String>,
) -> Result<Json<ItemDetail>, ApiError> {
    let scope = principal.content_scope()?;
    let row = state
        .db
        .item_filtered(&item_id, scope.filter())
        .await?
        .ok_or_else(item_not_found)?;
    let shows_paths = principal.allows(Permission::ManageLibraries);
    let fields = state
        .db
        .item_field_states(&row.id)
        .await?
        .into_iter()
        .map(|f| ItemFieldState {
            source: FieldSource::from_stored(&f.source).into(),
            is_locked: f.is_locked != 0,
            field: f.field,
        })
        .collect();
    let external_ids = state
        .db
        .item_external_ids(&row.id)
        .await?
        .into_iter()
        .map(|e| ExternalId {
            provider: e.provider,
            value: e.value,
            is_locked: e.is_locked != 0,
        })
        .collect();
    // Only the files this caller may play, so a file shared with an episode it can't see isn't named.
    let file_rows = state
        .db
        .item_files_rated(&row.id, MAX_ITEM_FILES, scope.max_age)
        .await?;
    let mut streams: HashMap<String, Vec<StreamRow>> = HashMap::new();
    if !file_rows.is_empty() {
        for stream in state.db.streams_for_item(&row.id).await? {
            streams
                .entry(stream.file_id.clone())
                .or_default()
                .push(stream);
        }
    }
    let files = file_rows
        .into_iter()
        .map(|f| {
            let own = streams.remove(&f.id).unwrap_or_default();
            let mut view = media_file_view(f, own);
            if !shows_paths {
                view.relative_path = None;
            }
            view
        })
        .collect();
    let item = item_view(row);
    Ok(Json(ItemDetail {
        id: item.id,
        library_id: item.library_id,
        kind: item.kind,
        parent_id: item.parent_id,
        title: item.title,
        sort_title: item.sort_title,
        original_title: item.original_title,
        year: item.year,
        overview: item.overview,
        season_number: item.season_number,
        episode_number: item.episode_number,
        air_date: item.air_date,
        episodes_in_file: item.episodes_in_file,
        content_rating: item.content_rating,
        rating_min_age: item.rating_min_age,
        match_source: item.match_source,
        match_confidence_pct: item.match_confidence_pct,
        created_at: item.created_at,
        updated_at: item.updated_at,
        fields,
        external_ids,
        files,
    }))
}
