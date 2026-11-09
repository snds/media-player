//! Bulk metadata edit (SRV-056): set the same sort title, year or content rating on many items at
//! once, with a preview and an apply, as fix match has.
//!
//! Admin-only: both routes need `ManageLibraries`, as fix match does. Every field set is locked, so
//! no rescan changes it (SRV-054). One call names at most [`MAX_ITEMS`] items, and changes all of
//! them or none: an item the caller's profile can't reach, by library or by rating ceiling, is
//! refused as one that doesn't exist, and so is a rating above the caller's own ceiling. Genres
//! and tags aren't stored yet, so they can't be set.

use std::collections::HashSet;

use axum::Json;
use axum::extract::State;
use mp_db::{BulkEdit, BulkEditError, BulkEditedItem, BulkFacts};
use mp_events::{Event, ItemChange};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::AppState;
use crate::authn::{ManageLibraries, Need};
use crate::extract::ApiJson;
use crate::problem::{ApiError, Problem};
use crate::routes::audit::record;
use crate::routes::items::{ItemKindView, kind_view};

/// The most items one call may change.
pub(crate) const MAX_ITEMS: usize = 500;
const MAX_SORT_TITLE_CHARS: usize = 500;
const YEARS: std::ops::RangeInclusive<i64> = 1800..=2200;

/// The values to set on every item. Each one given is set and locked.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"year": 2001, "content_rating": "PG"}))]
pub(crate) struct BulkEditValues {
    /// The title to sort by, 1 to 500 characters. Stored in lower case, as sort titles are.
    pub sort_title: Option<String>,
    /// The year, 1800 to 2200.
    pub year: Option<i64>,
    /// A content rating, such as `PG-13` or `gb:15`. Under a rating ceiling, only a rating whose
    /// age is known and fits it.
    pub content_rating: Option<String>,
}

/// A bulk edit to preview or apply.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"item_ids": ["itm_01J9ZZZZZZZZZZZZZZZZZZZZZZ"], "set": {"content_rating": "PG"}}))]
pub(crate) struct BulkEditRequest {
    /// The items, each once, at most 500.
    pub item_ids: Vec<String>,
    /// What to set on each.
    #[serde(default)]
    pub set: BulkEditValues,
}

/// The fields a bulk edit can set, as one item has them.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"sort_title": "harbor light", "year": 2001, "content_rating": "PG", "rating_min_age": 10, "locked_fields": ["content_rating", "year"]}))]
pub(crate) struct BulkEditFacts {
    /// The title to sort by.
    pub sort_title: String,
    /// The year.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i64>,
    /// The content rating.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_rating: Option<String>,
    /// The youngest age the rating allows. Left out when the rating is unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rating_min_age: Option<i64>,
    /// The fields no scan may change.
    pub locked_fields: Vec<String>,
}

/// One item a bulk edit touches.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"id": "itm_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "library_id": "lib_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "kind": "movie", "title": "Harbor Light", "before": {"sort_title": "harbor light", "year": 2001, "locked_fields": []}, "after": {"sort_title": "harbor light", "year": 2001, "content_rating": "PG", "rating_min_age": 10, "locked_fields": ["content_rating"]}, "changed_fields": ["content_rating"]}))]
pub(crate) struct BulkEditedItemView {
    /// The item.
    pub id: String,
    /// Its library.
    pub library_id: String,
    /// What it is.
    pub kind: ItemKindView,
    /// A season's show, or an episode's season.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// Its display title, which a bulk edit doesn't change.
    pub title: String,
    /// Before.
    pub before: BulkEditFacts,
    /// After.
    pub after: BulkEditFacts,
    /// The fields whose value changes. Every field set is locked, changed or not.
    pub changed_fields: Vec<String>,
}

/// What a bulk edit did, or would do.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"applied": false, "changed_items": 1, "items": []}))]
pub(crate) struct BulkEditResult {
    /// False for a preview, which changes nothing.
    pub applied: bool,
    /// How many items have at least one value that changes.
    pub changed_items: usize,
    /// Every item named, in the order named.
    pub items: Vec<BulkEditedItemView>,
}

fn too_old_for_ceiling() -> ApiError {
    ApiError::invalid_field(
        "set.content_rating",
        "REQUEST.OUT_OF_RANGE",
        "That rating is above your profile's own rating ceiling.",
    )
}

/// Checks a request and turns it into the edit to make. `ceiling` is the caller's own.
fn read_request(
    request: BulkEditRequest,
    ceiling: Option<i64>,
) -> Result<(Vec<String>, BulkEdit), ApiError> {
    if request.item_ids.is_empty() {
        return Err(ApiError::invalid_field(
            "item_ids",
            "REQUEST.MISSING",
            "Name at least one item in `item_ids`.",
        ));
    }
    if request.item_ids.len() > MAX_ITEMS {
        return Err(ApiError::invalid_field(
            "item_ids",
            "REQUEST.OUT_OF_RANGE",
            format!("Name at most {MAX_ITEMS} items in one call."),
        ));
    }
    let mut seen = HashSet::new();
    if !request.item_ids.iter().all(|id| seen.insert(id.as_str())) {
        return Err(ApiError::invalid_field(
            "item_ids",
            "REQUEST.INVALID",
            "Name each item once.",
        ));
    }
    let values = request.set;
    let sort_title = match values.sort_title.as_deref().map(str::trim) {
        Some(t) if t.is_empty() || t.chars().count() > MAX_SORT_TITLE_CHARS => {
            return Err(ApiError::invalid_field(
                "set.sort_title",
                "REQUEST.OUT_OF_RANGE",
                format!("`sort_title` must have between 1 and {MAX_SORT_TITLE_CHARS} characters."),
            ));
        }
        Some(t) => Some(t.to_lowercase()),
        None => None,
    };
    if let Some(year) = values.year
        && !YEARS.contains(&year)
    {
        return Err(ApiError::invalid_field(
            "set.year",
            "REQUEST.OUT_OF_RANGE",
            "`year` must be between 1800 and 2200.",
        ));
    }
    let content_rating = match values.content_rating.as_deref() {
        Some(text) => {
            let rating = mp_metadata::rating::parse(text).ok_or_else(|| {
                ApiError::invalid_field(
                    "set.content_rating",
                    "REQUEST.INVALID",
                    "`content_rating` must be a rating, such as `PG-13`, in at most 40 characters.",
                )
            })?;
            // An admin held to a ceiling can't rate an item past it: unknown isn't suitable for
            // everyone, so a rating with no known age doesn't fit either.
            if let Some(max) = ceiling
                && rating.min_age.is_none_or(|age| age > max)
            {
                return Err(too_old_for_ceiling());
            }
            Some(rating)
        }
        None => None,
    };
    let edit = BulkEdit {
        sort_title,
        year: values.year,
        content_rating,
    };
    if edit.is_empty() {
        return Err(ApiError::invalid_field(
            "set",
            "REQUEST.MISSING",
            "Give a `sort_title`, `year` or `content_rating` to set.",
        ));
    }
    Ok((request.item_ids, edit))
}

fn facts_view(facts: BulkFacts) -> BulkEditFacts {
    BulkEditFacts {
        sort_title: facts.sort_title,
        year: facts.year,
        content_rating: facts.content_rating,
        rating_min_age: facts.rating_min_age,
        locked_fields: facts.locked_fields,
    }
}

fn result_view(items: Vec<BulkEditedItem>, applied: bool) -> BulkEditResult {
    BulkEditResult {
        applied,
        changed_items: items
            .iter()
            .filter(|i| !i.changed_fields.is_empty())
            .count(),
        items: items
            .into_iter()
            .map(|i| BulkEditedItemView {
                kind: kind_view(&i.kind),
                id: i.id,
                library_id: i.library_id,
                parent_id: i.parent_id,
                title: i.title,
                before: facts_view(i.before),
                after: facts_view(i.after),
                changed_fields: i
                    .changed_fields
                    .iter()
                    .map(|f| f.as_str().to_string())
                    .collect(),
            })
            .collect(),
    }
}

async fn run(
    principal: &mp_auth::policy::Principal,
    state: &AppState,
    request: BulkEditRequest,
    apply: bool,
) -> Result<(Vec<BulkEditedItem>, BulkEdit), ApiError> {
    let scope = principal.content_scope()?;
    let (ids, edit) = read_request(request, scope.max_age)?;
    let items = state
        .db
        .bulk_edit(&ids, &edit, scope.filter(), apply)
        .await
        .map_err(|error| match error {
            BulkEditError::ItemNotFound(_) => ApiError::invalid_field(
                "item_ids",
                "ITEM.NOT_FOUND",
                "One of the items doesn't exist. Nothing was changed.",
            ),
            BulkEditError::Db(error) => error.into(),
        })?;
    Ok((items, edit))
}

/// Preview a bulk edit: each item's values before and after, and which change. Changes nothing.
///
/// Runs the very steps applying does and undoes them, so the answer is what applying would do now.
/// See `POST /api/v1/items/bulk-edit` for the rules. Admins only.
#[utoipa::path(
    post,
    path = "/api/v1/items/bulk-edit/preview",
    operation_id = "preview_bulk_edit",
    tag = "libraries",
    security(("access_token" = [])),
    request_body = BulkEditRequest,
    responses(
        (status = 200, description = "What the edit would do", body = BulkEditResult),
        (status = 400, description = "A field is invalid, more than 500 items are named, a rating is above the caller's own ceiling, or an item doesn't exist (`errors[].code` is `ITEM.NOT_FOUND`)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn preview_bulk_edit(
    Need(principal, _): Need<ManageLibraries>,
    State(state): State<AppState>,
    ApiJson(request): ApiJson<BulkEditRequest>,
) -> Result<Json<BulkEditResult>, ApiError> {
    let (items, _) = run(&principal, &state, request, false).await?;
    Ok(Json(result_view(items, false)))
}

/// Set the same values on many items at once.
///
/// Sets `sort_title`, `year` or `content_rating` on every item in `item_ids`, at most 500, and
/// locks each field set, so no rescan changes it. A content rating set on a show or season is the
/// one its episodes take when they have none of their own. All or nothing: when one item doesn't
/// exist, or the caller's profile can't reach it by library or rating ceiling, nothing changes.
/// Under a rating ceiling, a rating above it is refused. Sends one `library.items_changed` for each
/// library whose items changed, and writes `item.bulk_edited` to the audit log, once per library.
/// Admins only.
#[utoipa::path(
    post,
    path = "/api/v1/items/bulk-edit",
    operation_id = "apply_bulk_edit",
    tag = "libraries",
    security(("access_token" = [])),
    request_body = BulkEditRequest,
    responses(
        (status = 200, description = "What the edit did", body = BulkEditResult),
        (status = 400, description = "A field is invalid, more than 500 items are named, a rating is above the caller's own ceiling, or an item doesn't exist (`errors[].code` is `ITEM.NOT_FOUND`)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn apply_bulk_edit(
    Need(principal, _): Need<ManageLibraries>,
    State(state): State<AppState>,
    ApiJson(request): ApiJson<BulkEditRequest>,
) -> Result<Json<BulkEditResult>, ApiError> {
    let (items, edit) = run(&principal, &state, request, true).await?;
    // Grouped by library, in the order each library is first named.
    let mut libraries: Vec<(&str, Vec<&BulkEditedItem>)> = Vec::new();
    for item in &items {
        match libraries.iter_mut().find(|(l, _)| *l == item.library_id) {
            Some((_, list)) => list.push(item),
            None => libraries.push((&item.library_id, vec![item])),
        }
    }
    let fields: Vec<&str> = edit.fields().iter().map(|f| f.as_str()).collect();
    for (library_id, in_library) in libraries {
        let changes: Vec<ItemChange> = in_library
            .iter()
            .filter(|i| !i.changed_fields.is_empty())
            .map(|i| ItemChange {
                item_id: i.id.clone(),
                kind: i.kind.clone(),
                parent_id: i.parent_id.clone(),
                added: false,
            })
            .collect();
        record(
            &state,
            &principal,
            "item.bulk_edited",
            Some(library_id),
            serde_json::json!({
                "fields": fields,
                "set": {
                    "sort_title": edit.sort_title,
                    "year": edit.year,
                    "content_rating": edit.content_rating.as_ref().map(|r| r.text.clone()),
                },
                "item_ids": in_library.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
                "changed_item_ids": changes.iter().map(|c| c.item_id.as_str()).collect::<Vec<_>>(),
            }),
        )
        .await?;
        if !changes.is_empty() {
            state.events.bus.publish(Event::ItemsChanged {
                library_id: library_id.to_string(),
                items: changes,
            });
        }
    }
    tracing::info!(
        items = items.len(),
        fields = fields.join(","),
        "items edited in bulk"
    );
    Ok(Json(result_view(items, true)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(ids: usize, set: BulkEditValues) -> BulkEditRequest {
        BulkEditRequest {
            item_ids: (0..ids).map(|n| format!("itm_{n}")).collect(),
            set,
        }
    }

    fn year() -> BulkEditValues {
        BulkEditValues {
            year: Some(2001),
            ..Default::default()
        }
    }

    #[test]
    fn at_most_the_cap_and_each_item_once() {
        assert!(read_request(request(MAX_ITEMS, year()), None).is_ok());
        let over = read_request(request(MAX_ITEMS + 1, year()), None).unwrap_err();
        assert_eq!(over.code(), "REQUEST.INVALID");
        assert_eq!(over.field_errors()[0].code, "REQUEST.OUT_OF_RANGE");
        let mut twice = request(2, year());
        twice.item_ids[1] = twice.item_ids[0].clone();
        assert_eq!(
            read_request(twice, None).unwrap_err().field_errors()[0].field,
            "item_ids"
        );
    }

    #[test]
    fn a_ceiling_refuses_a_rating_above_it_or_unknown() {
        let rating = |text: &str| BulkEditValues {
            content_rating: Some(text.into()),
            ..Default::default()
        };
        assert!(read_request(request(1, rating("PG")), Some(10)).is_ok());
        for text in ["PG-13", "R", "NR"] {
            let error = read_request(request(1, rating(text)), Some(10)).unwrap_err();
            assert_eq!(
                error.field_errors()[0].field,
                "set.content_rating",
                "{text}"
            );
        }
        assert!(read_request(request(1, rating("R")), None).is_ok());
    }
}
