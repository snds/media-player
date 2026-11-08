//! Search over films, shows and episodes (SRV-046).
//!
//! Results come grouped by kind. Each group is ranked best first and pages on its own: pass the
//! group's `kind` with its `next_cursor`. A search allows one typo per word of 4 or more letters,
//! and treats its last word as the start of a word, so results come while typing. Only what the
//! caller may see is ever a candidate: its libraries and rating ceiling are in the same SQL as the
//! search, so paging counts only visible items (SRV-036, SRV-291). At most 500 items of each kind.

use axum::Json;
use axum::extract::State;
use mp_db::{SearchKind, SearchQuery};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::AppState;
use crate::authn::Signed;
use crate::extract::ApiQuery;
use crate::paging::{PageQuery, invalid_cursor, next_cursor};
use crate::problem::{ApiError, Problem};
use crate::routes::items::{Item, item_view};

/// The longest search, in characters.
const MAX_QUERY_CHARS: usize = 200;

/// Which kind of item to search.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SearchKindParam {
    /// Films.
    Movie,
    /// Series.
    Show,
    /// Episodes.
    Episode,
}

impl SearchKindParam {
    fn db(self) -> SearchKind {
        match self {
            SearchKindParam::Movie => SearchKind::Movie,
            SearchKindParam::Show => SearchKind::Show,
            SearchKindParam::Episode => SearchKind::Episode,
        }
    }
}

/// What to search for.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct SearchParams {
    /// The search, up to 200 characters. Letters and digits count; everything else separates words.
    #[param(example = "quiet hil")]
    pub q: String,
    /// One kind only, for the next page of that group. Leave out for the first page of every group.
    #[param(inline)]
    pub kind: Option<SearchKindParam>,
}

/// One kind of result, best first.
#[derive(Debug, Default, Serialize, ToSchema)]
#[schema(example = json!({"items": [], "next_cursor": "c2VhcmNofG1vdmllfDUw"}))]
pub(crate) struct SearchGroup {
    /// This page.
    pub items: Vec<Item>,
    /// Pass this as `cursor`, with this group's `kind`, for its next page. Left out on the last page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// Search results, grouped by kind. With `kind`, only that group is filled.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"movies": {"items": []}, "shows": {"items": []}, "episodes": {"items": []}}))]
pub(crate) struct SearchResults {
    /// Films.
    pub movies: SearchGroup,
    /// Series.
    pub shows: SearchGroup,
    /// Episodes.
    pub episodes: SearchGroup,
}

/// Search films, shows and episodes.
///
/// Matches titles, original titles and years. One typo per word of 4 or more letters still matches,
/// and the last word matches the start of a word. Results are grouped by kind, best first, and only
/// include items the caller may see: its libraries, and its rating ceiling if it has one. Each group
/// pages on its own: pass its `kind` with its `next_cursor`. People and genres can't be searched yet.
#[utoipa::path(
    get,
    path = "/api/v1/search",
    operation_id = "search_items",
    tag = "libraries",
    security(("access_token" = [])),
    params(SearchParams, PageQuery),
    responses(
        (status = 200, description = "Results, grouped by kind", body = SearchResults),
        (status = 400, description = "No search, or a bad `limit`, `kind` or `cursor`", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that, or the profile is outside its time windows (`POLICY.OUTSIDE_TIME_WINDOW`)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn search_items(
    Signed(principal): Signed,
    State(state): State<AppState>,
    ApiQuery(params): ApiQuery<SearchParams>,
    ApiQuery(page): ApiQuery<PageQuery>,
) -> Result<Json<SearchResults>, ApiError> {
    let scope = principal.content_scope()?;
    if params.q.chars().count() > MAX_QUERY_CHARS {
        return Err(ApiError::invalid_field(
            "q",
            "REQUEST.OUT_OF_RANGE",
            format!("A search can be at most {MAX_QUERY_CHARS} characters."),
        ));
    }
    let query = SearchQuery::parse(&params.q).ok_or_else(|| {
        ApiError::invalid_field("q", "REQUEST.MISSING", "Type a word to search for.")
    })?;
    let words = query.words().join(" ");
    let cursor_scope = |kind: SearchKindParam| format!("search:{kind:?}:{words}");
    // A cursor belongs to one group's list, so without that group's `kind` the other groups
    // refuse it, and so does a different `kind`.
    let kinds = match params.kind {
        Some(kind) => vec![kind],
        None => vec![
            SearchKindParam::Movie,
            SearchKindParam::Show,
            SearchKindParam::Episode,
        ],
    };
    let mut results = SearchResults {
        movies: SearchGroup::default(),
        shows: SearchGroup::default(),
        episodes: SearchGroup::default(),
    };
    for kind in kinds {
        let scope_text = cursor_scope(kind);
        let (limit, after) = page.resolve(&scope_text)?;
        let start = match after {
            Some(offset) => offset.parse::<usize>().map_err(|_| invalid_cursor())?,
            None => 0,
        };
        let matches = state
            .db
            .search_items(&query, kind.db(), scope.filter())
            .await?;
        let end = matches.len().min(start.saturating_add(limit as usize));
        let more = end < matches.len();
        let items: Vec<Item> = matches
            .into_iter()
            .skip(start)
            .take(end.saturating_sub(start))
            .map(item_view)
            .collect();
        let cursor = more
            .then(|| next_cursor(&scope_text, Some(&end.to_string()), limit as usize, limit))
            .flatten();
        let group = SearchGroup {
            items,
            next_cursor: cursor,
        };
        match kind {
            SearchKindParam::Movie => results.movies = group,
            SearchKindParam::Show => results.shows = group,
            SearchKindParam::Episode => results.episodes = group,
        }
    }
    Ok(Json(results))
}
