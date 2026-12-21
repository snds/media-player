//! Fix match (SRV-055): find the item a file or item should be, preview a change, and apply it.
//!
//! Admin-only: every route needs `ManageLibraries`, as the other routes that change a library do.
//! Online lookup isn't here (SRV-051 waits on a licence question), so candidates come from this
//! server's own items, in the same library. The rules for watch history, locks and rescans are on
//! [`mp_db::Db::fix_match`]. An item the caller's profile can't reach, by library or by rating
//! ceiling, answers as one that doesn't exist.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use mp_db::{
    CandidateSearch, FixAction, FixMatch, FixMatchError, FixMatchOutcome, HandSet, HistoryChoice,
    ItemOutcome, ItemSnapshot, SearchQuery,
};
use mp_events::{Event, ItemChange};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::AppState;
use crate::authn::{ManageLibraries, Need};
use crate::extract::{ApiJson, ApiQuery};
use crate::problem::{ApiError, Problem};
use crate::routes::audit::record;
use crate::routes::items::{ExternalId, Item, ItemKindView, item_view, kind_view};

/// The most candidates one answer lists.
const MAX_CANDIDATES: usize = 20;
/// The most files one fix names.
const MAX_FILES: usize = 100;
/// The most IDs one fix sets.
const MAX_IDS: usize = 3;
const MAX_TITLE_CHARS: usize = 500;
const YEARS: std::ops::RangeInclusive<i64> = 1800..=2200;

/// Why an item is a candidate.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CandidateReason {
    /// It has an ID looked for.
    SameId,
    /// Its title fits the words looked for.
    TitleWords,
    /// It has the year looked for.
    SameYear,
}

/// An item a file or item might really be.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"item": {"id": "itm_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "library_id": "lib_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "kind": "movie", "title": "Harbor Light", "sort_title": "harbor light", "year": 2001, "match_source": "nfo", "match_confidence_pct": 95, "created_at": "2026-11-07T12:00:00Z", "updated_at": "2026-11-07T12:00:00Z"}, "reasons": ["title_words", "same_year"], "title_score_pct": 100, "file_count": 1}))]
pub(crate) struct MatchCandidate {
    /// The item.
    pub item: Item,
    /// Why it's listed, strongest first.
    pub reasons: Vec<CandidateReason>,
    /// How well its title fits the words looked for, 0 to 100.
    pub title_score_pct: i64,
    /// How many files it holds.
    pub file_count: i64,
}

/// What was looked for, as the server read it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"title": "Harbor Light", "year": 2001, "external_ids": [{"provider": "tmdb", "value": "900101", "is_locked": false}]}))]
pub(crate) struct CandidateSearchView {
    /// The title words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The year.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i64>,
    /// The IDs.
    pub external_ids: Vec<ExternalId>,
}

/// Candidates for an item or one of its files, best first.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"searched": {"title": "Harbor Light", "year": 2001, "external_ids": []}, "candidates": []}))]
pub(crate) struct MatchCandidateList {
    /// What was looked for.
    pub searched: CandidateSearchView,
    /// At most 20.
    pub candidates: Vec<MatchCandidate>,
}

/// What to look for. With none of `title`, `year` and `id`, the item's own title, year and IDs, or
/// with `file_id`, what that file's name says.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct CandidateQuery {
    /// Title words.
    pub title: Option<String>,
    /// The year.
    pub year: Option<i64>,
    /// An ID, as `tmdb:900101`, `tvdb:700001`, `imdb:tt9000101`, or just `tt9000101`.
    pub id: Option<String>,
    /// One of the item's own files, to look for what its name says.
    pub file_id: Option<String>,
}

/// What a fix does.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FixMatchActionView {
    /// Only set `title`, `year` or `external_ids` on this item.
    Edit,
    /// Make `file_ids` an item of their own, of the same kind in the same place.
    Split,
    /// Move `file_ids` to `target_item_id`, of the same kind in the same library.
    Move,
}

/// Which side of a split keeps the item's ID, and with it its watch history and locks.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WatchHistoryChoice {
    /// The files that stay keep the ID; the files split out become a new item with no history.
    Stays,
    /// The files split out keep the ID; the files that stay become the new item.
    Moves,
}

/// An ID to set.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"provider": "tmdb", "value": "900101"}))]
pub(crate) struct ExternalIdInput {
    /// `imdb`, `tmdb` or `tvdb`.
    pub provider: String,
    /// The ID: digits, or `tt` and digits for IMDb.
    pub value: String,
}

/// A fix to preview or apply.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"action": "split", "file_ids": ["file_01J9ZZZZZZZZZZZZZZZZZZZZZZ"], "watch_history": "stays", "title": "Harbor Light", "year": 2001}))]
pub(crate) struct FixMatchRequest {
    /// What to do.
    pub action: FixMatchActionView,
    /// For `split` and `move`: some of the item's own files, from its `files`.
    #[serde(default)]
    pub file_ids: Vec<String>,
    /// For `move`: the item the files belong to.
    pub target_item_id: Option<String>,
    /// For `split`: which side keeps the item's ID, watch history and locks. Required, because the
    /// server can't tell which file was watched.
    pub watch_history: Option<WatchHistoryChoice>,
    /// A title to set and lock. On the item the files end up in: the new item of a split that
    /// `stays`, this item for one that `moves`, the target of a move, this item for an edit.
    pub title: Option<String>,
    /// A year to set and lock, on the same item.
    pub year: Option<i64>,
    /// IDs to set and lock, on the same item, one per provider.
    #[serde(default)]
    pub external_ids: Vec<ExternalIdInput>,
}

/// An item as a fix sees it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"title": "Harbor Light", "year": 2001, "external_ids": [{"provider": "tmdb", "value": "900101", "is_locked": true}], "locked_fields": ["title", "year"], "file_ids": ["file_01J9ZZZZZZZZZZZZZZZZZZZZZZ"], "watch_history_profiles": 1}))]
pub(crate) struct MatchFacts {
    /// The display title.
    pub title: String,
    /// The year.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i64>,
    /// Its IDs, and whether each is locked.
    pub external_ids: Vec<ExternalId>,
    /// The fields no scan may change.
    pub locked_fields: Vec<String>,
    /// Its own files.
    pub file_ids: Vec<String>,
    /// How many profiles have watch history on this item's ID. History stays with the ID.
    pub watch_history_profiles: i64,
}

/// What a fix does to one item.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FixedItemOutcome {
    /// It's new.
    Created,
    /// It changed.
    Updated,
    /// It has no files left and goes. Only an item with no watch history can.
    Removed,
}

/// One item a fix touches.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"outcome": "created", "kind": "movie", "after": {"title": "Harbor Light", "year": 2001, "external_ids": [], "locked_fields": [], "file_ids": ["file_01J9ZZZZZZZZZZZZZZZZZZZZZZ"], "watch_history_profiles": 0}}))]
pub(crate) struct FixedItem {
    /// Its ID. Left out for a new item in a preview: it gets one when applied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// What happens to it.
    pub outcome: FixedItemOutcome,
    /// What it is.
    pub kind: ItemKindView,
    /// A season's show, or an episode's season.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// Before. Left out for a new item.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<MatchFacts>,
    /// After. Left out for an item that goes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<MatchFacts>,
}

/// A file that changes item.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"file_id": "file_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "relative_path": "Harbor Light (2001)/Harbor Light (2001).mkv", "from_item_id": "itm_01J9ZZZZZZZZZZZZZZZZZZZZZZ"}))]
pub(crate) struct MovedFile {
    /// The file.
    pub file_id: String,
    /// Its path inside its library folder.
    pub relative_path: String,
    /// The item it leaves.
    pub from_item_id: String,
    /// The item it joins. Left out in a preview when that's a new item.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_item_id: Option<String>,
}

/// What a fix did, or would do.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"applied": false, "items": [], "moved_files": [], "read_again": true}))]
pub(crate) struct FixMatchResult {
    /// False for a preview, which changes nothing.
    pub applied: bool,
    /// Every item it touches, this item first.
    pub items: Vec<FixedItem>,
    /// The files that change item.
    pub moved_files: Vec<MovedFile>,
    /// True when files are read again by a scan, so unlocked titles, years and IDs may change to
    /// what each item's own files say. What a person set is locked and stays.
    pub read_again: bool,
    /// The scan queued to read them, when applied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scan_job_id: Option<String>,
}

fn item_not_found() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "ITEM.NOT_FOUND",
        "That item doesn't exist.",
    )
}

/// Reads an ID as typed: `provider:value`, or an IMDb ID alone.
fn parse_id(provider: &str, value: &str) -> Option<(String, String)> {
    let provider = provider.trim().to_ascii_lowercase();
    let value = value.trim();
    let digits = |s: &str| !s.is_empty() && s.len() <= 12 && s.bytes().all(|b| b.is_ascii_digit());
    let fits = match provider.as_str() {
        "imdb" => value.strip_prefix("tt").is_some_and(digits),
        "tmdb" | "tvdb" => digits(value),
        _ => false,
    };
    fits.then(|| (provider, value.to_string()))
}

fn parse_typed_id(text: &str) -> Option<(String, String)> {
    match text.split_once(':') {
        Some((provider, value)) => parse_id(provider, value),
        None => parse_id("imdb", text),
    }
}

fn check_title(field: &str, title: &str) -> Result<String, ApiError> {
    let title = title.trim();
    if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
        return Err(ApiError::invalid_field(
            field,
            "REQUEST.OUT_OF_RANGE",
            format!("`{field}` must have between 1 and {MAX_TITLE_CHARS} characters."),
        ));
    }
    Ok(title.to_string())
}

fn check_year(year: i64) -> Result<i64, ApiError> {
    if !YEARS.contains(&year) {
        return Err(ApiError::invalid_field(
            "year",
            "REQUEST.OUT_OF_RANGE",
            "`year` must be between 1800 and 2200.",
        ));
    }
    Ok(year)
}

fn id_views(ids: &[(String, String)]) -> Vec<ExternalId> {
    ids.iter()
        .map(|(provider, value)| ExternalId {
            provider: provider.clone(),
            value: value.clone(),
            is_locked: false,
        })
        .collect()
}

/// List the items a file or item might really be.
///
/// Looks in this server's own items only: others of the same kind in the same library, with one of
/// the IDs, or a title that fits the words. With no `title`, `year` or `id`, it looks for the item's
/// own title, year and IDs, or with `file_id`, for what that file's name says, which is how a file
/// wrongly joined to an item finds the item it belongs to. Seasons have no candidates. Best first:
/// a shared ID, then how well the title fits, then the same year. Admins only.
#[utoipa::path(
    get,
    path = "/api/v1/items/{item_id}/match-candidates",
    operation_id = "list_match_candidates",
    tag = "libraries",
    security(("access_token" = [])),
    params(("item_id" = String, Path, description = "The item's ID"), CandidateQuery),
    responses(
        (status = 200, description = "The candidates", body = MatchCandidateList),
        (status = 400, description = "A query parameter is invalid", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such item", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn list_match_candidates(
    Need(principal, _): Need<ManageLibraries>,
    State(state): State<AppState>,
    Path(item_id): Path<String>,
    ApiQuery(query): ApiQuery<CandidateQuery>,
) -> Result<Json<MatchCandidateList>, ApiError> {
    let scope = principal.content_scope()?;
    let item = state
        .db
        .item_filtered(&item_id, scope.filter())
        .await?
        .ok_or_else(item_not_found)?;
    let mut title = query
        .title
        .as_deref()
        .map(|t| check_title("title", t))
        .transpose()?;
    let mut year = query.year.map(check_year).transpose()?;
    let mut ids = match query.id.as_deref() {
        Some(text) => vec![parse_typed_id(text).ok_or_else(|| {
            ApiError::invalid_field(
                "id",
                "REQUEST.INVALID",
                "`id` must be `tmdb:` or `tvdb:` and digits, or `imdb:tt` and digits.",
            )
        })?],
        None => Vec::new(),
    };
    if title.is_none() && year.is_none() && ids.is_empty() {
        match query.file_id.as_deref() {
            Some(file_id) => {
                let files = state.db.item_files(&item.id, 1000).await?;
                let file = files
                    .iter()
                    .find(|f| f.id == file_id && f.item_id.as_deref() == Some(item.id.as_str()))
                    .ok_or_else(|| {
                        ApiError::invalid_field(
                            "file_id",
                            "REQUEST.INVALID",
                            "`file_id` must be one of this item's own files.",
                        )
                    })?;
                let name = match mp_metadata::filename::parse_episode(&file.relative_path) {
                    Some(episode) if item.kind == "episode" => mp_metadata::filename::MovieName {
                        title: episode.title.unwrap_or(episode.show.title),
                        year: None,
                        ids: episode.ids,
                        ..Default::default()
                    },
                    _ => mp_metadata::filename::parse_movie(&file.relative_path),
                };
                title = (!name.title.trim().is_empty()).then_some(name.title);
                year = name.year;
                ids = name.ids;
            }
            None => {
                title = Some(item.title.clone());
                year = item.year;
                ids = state
                    .db
                    .item_external_ids(&item.id)
                    .await?
                    .into_iter()
                    .map(|e| (e.provider, e.value))
                    .collect();
            }
        }
    }
    let search = CandidateSearch {
        words: title.as_deref().and_then(SearchQuery::parse),
        year,
        external_ids: ids.clone(),
    };
    let found = state
        .db
        .match_candidates(&item, &search, scope.filter(), MAX_CANDIDATES)
        .await?;
    let candidates = found
        .into_iter()
        .map(|c| {
            let mut reasons = Vec::new();
            if c.same_id {
                reasons.push(CandidateReason::SameId);
            }
            if c.title_score > 0.0 {
                reasons.push(CandidateReason::TitleWords);
            }
            if c.same_year {
                reasons.push(CandidateReason::SameYear);
            }
            MatchCandidate {
                title_score_pct: (c.title_score * 100.0).round() as i64,
                file_count: c.file_count,
                item: item_view(c.item),
                reasons,
            }
        })
        .collect();
    Ok(Json(MatchCandidateList {
        searched: CandidateSearchView {
            title,
            year,
            external_ids: id_views(&ids),
        },
        candidates,
    }))
}

/// Checks a request and turns it into the fix to make.
fn read_request(request: FixMatchRequest) -> Result<FixMatch, ApiError> {
    let title = request
        .title
        .as_deref()
        .map(|t| check_title("title", t))
        .transpose()?;
    let year = request.year.map(check_year).transpose()?;
    if request.external_ids.len() > MAX_IDS {
        return Err(ApiError::invalid_field(
            "external_ids",
            "REQUEST.OUT_OF_RANGE",
            format!("Set at most {MAX_IDS} IDs at once."),
        ));
    }
    let mut external_ids: Vec<(String, String)> = Vec::new();
    for id in &request.external_ids {
        let parsed = parse_id(&id.provider, &id.value).ok_or_else(|| {
            ApiError::invalid_field(
                "external_ids",
                "REQUEST.INVALID",
                "Each ID's `provider` must be `imdb`, `tmdb` or `tvdb`, and its `value` digits, \
                 or `tt` and digits for IMDb.",
            )
        })?;
        if external_ids.iter().any(|(p, _)| *p == parsed.0) {
            return Err(ApiError::invalid_field(
                "external_ids",
                "REQUEST.INVALID",
                "Set one ID per provider.",
            ));
        }
        external_ids.push(parsed);
    }
    let set = HandSet {
        title,
        year,
        external_ids,
    };
    let files = |ids: Vec<String>| -> Result<Vec<String>, ApiError> {
        if ids.is_empty() {
            return Err(ApiError::invalid_field(
                "file_ids",
                "REQUEST.MISSING",
                "Name at least one of the item's files in `file_ids`.",
            ));
        }
        if ids.len() > MAX_FILES {
            return Err(ApiError::invalid_field(
                "file_ids",
                "REQUEST.OUT_OF_RANGE",
                format!("Name at most {MAX_FILES} files."),
            ));
        }
        Ok(ids)
    };
    let action = match request.action {
        FixMatchActionView::Edit => {
            if set.is_empty() {
                return Err(ApiError::invalid_field(
                    "title",
                    "REQUEST.MISSING",
                    "Give a `title`, `year` or `external_ids` to set.",
                ));
            }
            FixAction::Edit
        }
        FixMatchActionView::Split => {
            let history = match request.watch_history {
                Some(WatchHistoryChoice::Stays) => HistoryChoice::Stays,
                Some(WatchHistoryChoice::Moves) => HistoryChoice::Moves,
                None => {
                    return Err(ApiError::invalid_field(
                        "watch_history",
                        "REQUEST.MISSING",
                        "Say which side keeps the watch history: `stays` or `moves`.",
                    ));
                }
            };
            FixAction::Split {
                file_ids: files(request.file_ids)?,
                history,
            }
        }
        FixMatchActionView::Move => {
            let target_id = request.target_item_id.ok_or_else(|| {
                ApiError::invalid_field(
                    "target_item_id",
                    "REQUEST.MISSING",
                    "Give the `target_item_id` the files belong to.",
                )
            })?;
            FixAction::Move {
                file_ids: files(request.file_ids)?,
                target_id,
            }
        }
    };
    Ok(FixMatch { action, set })
}

fn fix_problem(error: FixMatchError) -> ApiError {
    match error {
        FixMatchError::ItemNotFound => item_not_found(),
        FixMatchError::TargetNotFound => ApiError::invalid_field(
            "target_item_id",
            "ITEM.NOT_FOUND",
            "The target item doesn't exist.",
        ),
        FixMatchError::TargetUnfit(why) => ApiError::invalid_field(
            "target_item_id",
            "REQUEST.INVALID",
            format!("The target item can't take these files: {why}."),
        ),
        FixMatchError::FileNotInItem(_) => ApiError::invalid_field(
            "file_ids",
            "REQUEST.INVALID",
            "Each of `file_ids` must be one of this item's own files, named once.",
        ),
        FixMatchError::SharedFile(_) => ApiError::new(
            StatusCode::CONFLICT,
            "ITEM.FILE_HOLDS_SEVERAL_EPISODES",
            "A file holding several episodes can't be split or moved yet.",
        ),
        FixMatchError::SplitsEverything => ApiError::new(
            StatusCode::CONFLICT,
            "ITEM.SPLIT_LEAVES_NO_FILES",
            "A split must leave the item at least one file. To change what the item is, set its title, year or IDs.",
        ),
        FixMatchError::HistoryWouldBeHidden { profiles } => ApiError::new(
            StatusCode::CONFLICT,
            "ITEM.MOVE_WOULD_HIDE_WATCH_HISTORY",
            "This would leave an item with watch history and no files.",
        )
        .with_param("profiles", profiles)
        .with_detail(format!(
            "{profiles} profile(s) have watch history on this item, and moving its last file would \
             hide it. Move the other item's files here instead, or set this item's title, year \
             and IDs."
        )),
        FixMatchError::Db(error) => error.into(),
    }
}

fn facts_view(snapshot: ItemSnapshot) -> MatchFacts {
    MatchFacts {
        title: snapshot.title,
        year: snapshot.year,
        external_ids: snapshot
            .external_ids
            .into_iter()
            .map(|(provider, value, is_locked)| ExternalId {
                provider,
                value,
                is_locked,
            })
            .collect(),
        locked_fields: snapshot.locked_fields,
        file_ids: snapshot.file_ids,
        watch_history_profiles: snapshot.watch_history_profiles,
    }
}

fn result_view(outcome: FixMatchOutcome, applied: bool, scan: Option<String>) -> FixMatchResult {
    // A preview's new item has a placeholder ID that's never stored, so it isn't shown.
    let placeholder: Option<String> = (!applied)
        .then(|| {
            outcome
                .items
                .iter()
                .find(|i| i.outcome == ItemOutcome::Created)
                .map(|i| i.id.clone())
        })
        .flatten();
    let shown = |id: String| (Some(&id) != placeholder.as_ref()).then_some(id);
    FixMatchResult {
        applied,
        items: outcome
            .items
            .into_iter()
            .map(|i| FixedItem {
                outcome: match i.outcome {
                    ItemOutcome::Created => FixedItemOutcome::Created,
                    ItemOutcome::Updated => FixedItemOutcome::Updated,
                    ItemOutcome::Removed => FixedItemOutcome::Removed,
                },
                kind: kind_view(&i.kind),
                id: shown(i.id),
                parent_id: i.parent_id,
                before: i.before.map(facts_view),
                after: i.after.map(facts_view),
            })
            .collect(),
        moved_files: outcome
            .moved_files
            .into_iter()
            .map(|f| MovedFile {
                file_id: f.file_id,
                relative_path: f.relative_path,
                from_item_id: f.from_item_id,
                to_item_id: shown(f.to_item_id),
            })
            .collect(),
        read_again: outcome.read_again,
        scan_job_id: scan,
    }
}

/// Checks the caller may reach the item, and the target of a move, then makes the fix.
/// What a fix did, for the audit log: the action and what it was given, then each item it touched
/// and each file that changed item.
fn fix_detail(fix: &FixMatch, outcome: &FixMatchOutcome, scan: Option<&str>) -> serde_json::Value {
    let mut detail = serde_json::json!({
        "library_id": outcome.library_id,
        "set": {
            "title": fix.set.title,
            "year": fix.set.year,
            "external_ids": fix.set.external_ids.iter()
                .map(|(provider, value)| serde_json::json!({"provider": provider, "value": value}))
                .collect::<Vec<_>>(),
        },
        "items": outcome.items.iter().map(|i| serde_json::json!({
            "id": i.id,
            "outcome": match i.outcome {
                ItemOutcome::Created => "created",
                ItemOutcome::Updated => "updated",
                ItemOutcome::Removed => "removed",
            },
        })).collect::<Vec<_>>(),
        "moved_files": outcome.moved_files.iter().map(|m| serde_json::json!({
            "file_id": m.file_id,
            "from_item_id": m.from_item_id,
            "to_item_id": m.to_item_id,
        })).collect::<Vec<_>>(),
        "scan_job_id": scan,
    });
    match &fix.action {
        FixAction::Edit => detail["action"] = "edit".into(),
        FixAction::Split { file_ids, history } => {
            detail["action"] = "split".into();
            detail["file_ids"] = serde_json::json!(file_ids);
            detail["watch_history"] = match history {
                HistoryChoice::Stays => "stays",
                HistoryChoice::Moves => "moves",
            }
            .into();
        }
        FixAction::Move {
            file_ids,
            target_id,
        } => {
            detail["action"] = "move".into();
            detail["file_ids"] = serde_json::json!(file_ids);
            detail["target_item_id"] = target_id.as_str().into();
        }
    }
    detail
}

async fn run(
    principal: &mp_auth::policy::Principal,
    state: &AppState,
    item_id: &str,
    request: FixMatchRequest,
    apply: bool,
) -> Result<(FixMatchOutcome, FixMatch), ApiError> {
    let fix = read_request(request)?;
    let scope = principal.content_scope()?;
    state
        .db
        .item_filtered(item_id, scope.filter())
        .await?
        .ok_or_else(item_not_found)?;
    if let FixAction::Move { target_id, .. } = &fix.action
        && state
            .db
            .item_filtered(target_id, scope.filter())
            .await?
            .is_none()
    {
        return Err(fix_problem(FixMatchError::TargetNotFound));
    }
    let outcome = state
        .db
        .fix_match(item_id, &fix, apply)
        .await
        .map_err(fix_problem)?;
    Ok((outcome, fix))
}

/// Preview a fix: what it would do to each item, its files and its watch history. Changes nothing.
///
/// Runs the very steps applying does and undoes them, so the answer is what applying would do now.
/// See `POST /api/v1/items/{item_id}/fix-match` for what each action does. Admins only.
#[utoipa::path(
    post,
    path = "/api/v1/items/{item_id}/fix-match/preview",
    operation_id = "preview_fix_match",
    tag = "libraries",
    security(("access_token" = [])),
    params(("item_id" = String, Path, description = "The item's ID")),
    request_body = FixMatchRequest,
    responses(
        (status = 200, description = "What the fix would do", body = FixMatchResult),
        (status = 400, description = "A field is invalid, a file isn't this item's, or the target can't take the files", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such item", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Not allowed. `code` says why: `ITEM.SPLIT_LEAVES_NO_FILES`, a split named every file; `ITEM.FILE_HOLDS_SEVERAL_EPISODES`, a file named holds several episodes; `ITEM.MOVE_WOULD_HIDE_WATCH_HISTORY`, a move would leave an item with watch history and no files, and `params.profiles` says how many profiles have it", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn preview_fix_match(
    Need(principal, _): Need<ManageLibraries>,
    State(state): State<AppState>,
    Path(item_id): Path<String>,
    ApiJson(request): ApiJson<FixMatchRequest>,
) -> Result<Json<FixMatchResult>, ApiError> {
    let (outcome, _) = run(&principal, &state, &item_id, request, false).await?;
    Ok(Json(result_view(outcome, false, None)))
}

/// Fix an item's match.
///
/// - `edit` sets `title`, `year` and `external_ids` on this item.
/// - `split` makes `file_ids` an item of their own, such as two films that were joined as one. The
///   server can't tell which file was watched, so `watch_history` says which side keeps the item's
///   ID, and with it its watch history and locks.
/// - `move` moves `file_ids` to `target_item_id`, as versions of it. The target's title, year and
///   IDs are locked as they are, so the moved files can't rename it. A move that would leave an
///   item with watch history and no files is refused; an item with no history and no files goes.
///
/// Whatever is set by hand is locked: no scan changes it. A file keeps the item it's given, so no
/// rescan joins what a split parted. Each item whose files changed is read again by a scan queued
/// at once, so its unlocked title, year and IDs come from its own files. Sends
/// `library.items_changed`. Admins only.
#[utoipa::path(
    post,
    path = "/api/v1/items/{item_id}/fix-match",
    operation_id = "apply_fix_match",
    tag = "libraries",
    security(("access_token" = [])),
    params(("item_id" = String, Path, description = "The item's ID")),
    request_body = FixMatchRequest,
    responses(
        (status = 200, description = "What the fix did", body = FixMatchResult),
        (status = 400, description = "A field is invalid, a file isn't this item's, or the target can't take the files", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such item", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Not allowed. `code` says why: `ITEM.SPLIT_LEAVES_NO_FILES`, a split named every file; `ITEM.FILE_HOLDS_SEVERAL_EPISODES`, a file named holds several episodes; `ITEM.MOVE_WOULD_HIDE_WATCH_HISTORY`, a move would leave an item with watch history and no files, and `params.profiles` says how many profiles have it", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn apply_fix_match(
    Need(principal, _): Need<ManageLibraries>,
    State(state): State<AppState>,
    Path(item_id): Path<String>,
    ApiJson(request): ApiJson<FixMatchRequest>,
) -> Result<Json<FixMatchResult>, ApiError> {
    let (outcome, fix) = run(&principal, &state, &item_id, request, true).await?;
    let scan = if outcome.read_again {
        Some(
            mp_scanner::enqueue_scan(&state.queue, &outcome.library_id)
                .await?
                .id,
        )
    } else {
        None
    };
    let changes: Vec<ItemChange> = outcome
        .items
        .iter()
        .filter(|i| i.outcome != ItemOutcome::Removed)
        .map(|i| ItemChange {
            item_id: i.id.clone(),
            kind: i.kind.clone(),
            parent_id: i.parent_id.clone(),
            added: i.outcome == ItemOutcome::Created,
        })
        .collect();
    if !changes.is_empty() {
        state.events.bus.publish(Event::ItemsChanged {
            library_id: outcome.library_id.clone(),
            items: changes,
        });
    }
    let action = match fix.action {
        FixAction::Edit => "edit",
        FixAction::Split { .. } => "split",
        FixAction::Move { .. } => "move",
    };
    record(
        &state,
        &principal,
        "item.match_fixed",
        Some(&item_id),
        fix_detail(&fix, &outcome, scan.as_deref()),
    )
    .await?;
    tracing::info!(
        %item_id,
        action,
        files = outcome.moved_files.len(),
        scan = scan.as_deref().unwrap_or(""),
        "match fixed by hand"
    );
    Ok(Json(result_view(outcome, true, scan)))
}
