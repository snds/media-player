//! The home screen's rails: continue watching, next up and recently added (SRV-047).
//!
//! Personal to the caller's profile, from its watch history as sync keeps it. Every rail holds
//! only items the caller may see: its libraries, and its rating ceiling if it has one, in the same
//! SQL. The definitions are in `mp-db`'s `home.rs`: continue watching needs at least 60 seconds of
//! progress and less than 90% played; next up is the episode after the last one finished in each
//! show; recently added is films and shows, a show counting again when it gets a new episode.

use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::AppState;
use crate::authn::Signed;
use crate::extract::ApiQuery;
use crate::problem::{ApiError, Problem};
use crate::routes::items::{Item, item_view};

const DEFAULT_RAIL_LIMIT: i64 = 20;
const MAX_RAIL_LIMIT: i64 = 50;

/// How long each rail may be.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct HomeQuery {
    /// The most items in each rail. Default 20, maximum 50.
    #[param(minimum = 1, maximum = 50, example = 20)]
    pub per_rail: Option<i64>,
}

/// An item to carry on with, and where.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"item": {"id": "itm_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "library_id": "lib_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "kind": "movie", "title": "The Quiet Hill", "sort_title": "quiet hill", "match_source": "nfo", "match_confidence_pct": 95, "created_at": "2026-11-07T12:00:00Z", "updated_at": "2026-11-07T12:00:00Z"}, "position_secs": 1520, "duration_ms": 6000000}))]
pub(crate) struct ContinueEntry {
    /// The film or episode.
    pub item: Item,
    /// Where to resume, in seconds.
    pub position_secs: i64,
    /// The length of its longest version, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<i64>,
}

/// The home screen's rails, each in its order.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"continue_watching": [], "next_up": [], "recently_added": []}))]
pub(crate) struct Home {
    /// Films and episodes started and not finished, the most recently played first. Started means
    /// at least 60 seconds in, finished means marked watched or at least 90% played. One removed
    /// from continue watching comes back when it's played again.
    pub continue_watching: Vec<ContinueEntry>,
    /// For each show, the episode after the one most recently finished, skipping specials. A show
    /// whose next episode is in `continue_watching` isn't repeated here. The most recently watched
    /// show first.
    pub next_up: Vec<Item>,
    /// Films and shows, the newest first. A show counts as new again when it gets an episode.
    pub recently_added: Vec<Item>,
}

/// The home screen's rails for the caller's profile.
///
/// Continue watching, next up and recently added, each at most `per_rail` long. Built from the
/// profile's watch history as devices sync it, and holding only items the caller may see: its
/// libraries, and its rating ceiling if it has one.
#[utoipa::path(
    get,
    path = "/api/v1/home",
    operation_id = "get_home",
    tag = "libraries",
    security(("access_token" = [])),
    params(HomeQuery),
    responses(
        (status = 200, description = "The rails", body = Home),
        (status = 400, description = "Bad `per_rail`", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account has no profile to watch with, or the profile is outside its time windows (`POLICY.OUTSIDE_TIME_WINDOW`)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn get_home(
    Signed(principal): Signed,
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<HomeQuery>,
) -> Result<Json<Home>, ApiError> {
    let profile = principal.profile_scope()?;
    let scope = principal.content_scope()?;
    let limit = query.per_rail.unwrap_or(DEFAULT_RAIL_LIMIT);
    if !(1..=MAX_RAIL_LIMIT).contains(&limit) {
        return Err(ApiError::invalid_field(
            "per_rail",
            "REQUEST.OUT_OF_RANGE",
            format!("`per_rail` must be from 1 to {MAX_RAIL_LIMIT}."),
        ));
    }
    let profile_id = profile.profile_sync_id();
    let continue_watching = state
        .db
        .continue_watching(profile_id, scope.filter(), limit)
        .await?
        .into_iter()
        .map(|row| ContinueEntry {
            item: item_view(row.item),
            position_secs: row.position_secs,
            duration_ms: row.duration_ms,
        })
        .collect();
    let next_up = state
        .db
        .next_up(profile_id, scope.filter(), limit)
        .await?
        .into_iter()
        .map(item_view)
        .collect();
    let recently_added = state
        .db
        .recently_added(scope.filter(), limit)
        .await?
        .into_iter()
        .map(item_view)
        .collect();
    Ok(Json(Home {
        continue_watching,
        next_up,
        recently_added,
    }))
}
