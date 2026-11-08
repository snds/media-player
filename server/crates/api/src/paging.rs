//! Cursor paging (style guide section 5). Cursors are opaque to clients and tied to the list that
//! made them. Every list pages in SQL.

use axum::http::StatusCode;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Deserialize;
use utoipa::IntoParams;

use crate::problem::ApiError;

const DEFAULT_LIMIT: i64 = 50;
const MAX_LIMIT: i64 = 200;

/// Paging parameters shared by every list route.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct PageQuery {
    /// Items per page. Default 50, maximum 200.
    #[param(minimum = 1, maximum = 200, example = 50)]
    pub limit: Option<i64>,
    /// `next_cursor` from the previous page. Leave out for the first page.
    pub cursor: Option<String>,
}

impl PageQuery {
    /// Checks the limit and reads the cursor, which must belong to `scope`. Returns the limit and
    /// the ID to continue after. Asking for too much is an error, so nothing is silently cut.
    pub fn resolve(&self, scope: &str) -> Result<(i64, Option<String>), ApiError> {
        let limit = self.limit.unwrap_or(DEFAULT_LIMIT);
        if !(1..=MAX_LIMIT).contains(&limit) {
            return Err(ApiError::invalid_field(
                "limit",
                "REQUEST.OUT_OF_RANGE",
                format!("`limit` must be from 1 to {MAX_LIMIT}."),
            ));
        }
        let after = self
            .cursor
            .as_deref()
            .map(|c| decode(c, scope))
            .transpose()?;
        Ok((limit, after))
    }
}

pub(crate) fn invalid_cursor() -> ApiError {
    ApiError::new(
        StatusCode::BAD_REQUEST,
        "PAGE.CURSOR_INVALID",
        "This page position is no longer valid. Start the list again.",
    )
}

fn decode(cursor: &str, scope: &str) -> Result<String, ApiError> {
    let bytes = URL_SAFE_NO_PAD
        .decode(cursor)
        .map_err(|_| invalid_cursor())?;
    let text = String::from_utf8(bytes).map_err(|_| invalid_cursor())?;
    let (cursor_scope, id) = text.split_once('|').ok_or_else(invalid_cursor)?;
    if cursor_scope != scope || id.is_empty() {
        return Err(invalid_cursor());
    }
    Ok(id.to_string())
}

/// Makes the next cursor, unless this was the last page.
pub(crate) fn next_cursor(
    scope: &str,
    last_id: Option<&str>,
    count: usize,
    limit: i64,
) -> Option<String> {
    let last_id = last_id?;
    (count as i64 == limit).then(|| URL_SAFE_NO_PAD.encode(format!("{scope}|{last_id}")))
}
