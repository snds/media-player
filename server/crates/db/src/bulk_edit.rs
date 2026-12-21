//! Editing many items at once (SRV-056): the same sort title, year or content rating on each.
//!
//! The rules, all in one transaction:
//!
//! - **Every field set is locked**, as any value a person sets is (SRV-054), so no rescan changes it.
//! - **All or nothing.** When one item named doesn't exist, or the caller's filter can't reach it
//!   (its library, or its rating under a ceiling), nothing changes, and the caller learns only that
//!   one of the items isn't there.
//! - **A preview runs the same steps and rolls them back**, so it can't say anything the apply
//!   wouldn't do.
//!
//! Genres and tags aren't stored yet, so they can't be edited.

use sqlx::{Any, Transaction};

use crate::files::prefixed;
use crate::items::{FieldValue, FilterSql, ITEM_COLUMNS, mark_field, write_field};
use crate::libraries::ContentFilter;
use crate::search::refresh_search_doc;
use crate::{ContentRating, Db, DbError, FieldSource, ItemField, ItemRow, now_ms};

/// The values to set on every item. Each one given is set and locked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BulkEdit {
    /// The title to sort by.
    pub sort_title: Option<String>,
    #[allow(missing_docs)]
    pub year: Option<i64>,
    /// The content rating, and the age it stands for.
    pub content_rating: Option<ContentRating>,
}

impl BulkEdit {
    /// True when it sets nothing.
    pub fn is_empty(&self) -> bool {
        self.sort_title.is_none() && self.year.is_none() && self.content_rating.is_none()
    }

    /// The fields it sets, in a fixed order.
    pub fn fields(&self) -> Vec<ItemField> {
        let mut out = Vec::new();
        if self.sort_title.is_some() {
            out.push(ItemField::SortTitle);
        }
        if self.year.is_some() {
            out.push(ItemField::Year);
        }
        if self.content_rating.is_some() {
            out.push(ItemField::ContentRating);
        }
        out
    }
}

/// The fields a bulk edit can set, as one item has them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkFacts {
    #[allow(missing_docs)]
    pub sort_title: String,
    #[allow(missing_docs)]
    pub year: Option<i64>,
    #[allow(missing_docs)]
    pub content_rating: Option<String>,
    /// The youngest age the rating allows, when known.
    pub rating_min_age: Option<i64>,
    /// The fields no scan may change, by name, in name order.
    pub locked_fields: Vec<String>,
}

/// One item a bulk edit touches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkEditedItem {
    #[allow(missing_docs)]
    pub id: String,
    #[allow(missing_docs)]
    pub library_id: String,
    #[allow(missing_docs)]
    pub kind: String,
    #[allow(missing_docs)]
    pub parent_id: Option<String>,
    /// The display title, which a bulk edit never changes.
    pub title: String,
    #[allow(missing_docs)]
    pub before: BulkFacts,
    #[allow(missing_docs)]
    pub after: BulkFacts,
    /// The fields whose value changed. Every field set is locked, changed or not.
    pub changed_fields: Vec<ItemField>,
}

/// Why a bulk edit didn't happen.
#[derive(Debug, thiserror::Error)]
pub enum BulkEditError {
    /// An item doesn't exist, or the caller can't reach it. Nothing changed.
    #[error("item {0} doesn't exist")]
    ItemNotFound(String),
    #[allow(missing_docs)]
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<sqlx::Error> for BulkEditError {
    fn from(error: sqlx::Error) -> Self {
        Self::Db(error.into())
    }
}

/// The item, if the filter lets the caller reach it.
async fn reachable(
    tx: &mut Transaction<'static, Any>,
    id: &str,
    filter: ContentFilter<'_>,
) -> Result<Option<ItemRow>, DbError> {
    let mut next = 2;
    let Some(scope) = FilterSql::new(filter, &mut next) else {
        return Ok(None);
    };
    let columns = prefixed(ITEM_COLUMNS, "i");
    let sql = format!(
        "SELECT {columns} FROM items i{joins} WHERE i.id = $1{clauses}",
        joins = scope.joins,
        clauses = scope.clauses,
    );
    Ok(scope
        .bind(sqlx::query_as::<_, ItemRow>(sqlx::AssertSqlSafe(sql)).bind(id))
        .fetch_optional(&mut **tx)
        .await?)
}

async fn item_row(tx: &mut Transaction<'static, Any>, id: &str) -> Result<ItemRow, DbError> {
    Ok(sqlx::query_as::<_, ItemRow>(sqlx::AssertSqlSafe(format!(
        "SELECT {ITEM_COLUMNS} FROM items WHERE id = $1"
    )))
    .bind(id)
    .fetch_one(&mut **tx)
    .await?)
}

async fn facts(tx: &mut Transaction<'static, Any>, row: &ItemRow) -> Result<BulkFacts, DbError> {
    let locked_fields: Vec<String> = sqlx::query_scalar(
        "SELECT field FROM item_fields WHERE item_id = $1 AND is_locked <> 0 ORDER BY field",
    )
    .bind(row.id.as_str())
    .fetch_all(&mut **tx)
    .await?;
    Ok(BulkFacts {
        sort_title: row.sort_title.clone(),
        year: row.year,
        content_rating: row.content_rating.clone(),
        rating_min_age: row.rating_min_age,
        locked_fields,
    })
}

impl Db {
    /// Sets the same values on every item named, and locks each field set, or with `apply` false,
    /// works out what that would do and changes nothing. Items come back in the order named. An
    /// item named twice is the caller's to refuse. See the module's notes for the rules.
    pub async fn bulk_edit(
        &self,
        item_ids: &[String],
        edit: &BulkEdit,
        filter: ContentFilter<'_>,
        apply: bool,
    ) -> Result<Vec<BulkEditedItem>, BulkEditError> {
        let mut tx = self.pool.begin().await?;
        // The first statement writes, so SQLite takes its write lock up front (see files.rs).
        sqlx::query("UPDATE items SET updated_at_ms = updated_at_ms WHERE id = $1")
            .bind(item_ids.first().map_or("", String::as_str))
            .execute(&mut *tx)
            .await?;
        let mut rows = Vec::with_capacity(item_ids.len());
        for id in item_ids {
            match reachable(&mut tx, id, filter).await? {
                Some(row) => rows.push(row),
                None => return Err(BulkEditError::ItemNotFound(id.clone())),
            }
        }
        let now = now_ms();
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let before = facts(&mut tx, &row).await?;
            for field in edit.fields() {
                let value = match field {
                    ItemField::SortTitle => FieldValue::Text(edit.sort_title.as_deref()),
                    ItemField::Year => FieldValue::Number(edit.year),
                    _ => FieldValue::Rating(edit.content_rating.as_ref()),
                };
                write_field(&mut tx, &row.id, field, value, now).await?;
                mark_field(&mut tx, &row.id, field, FieldSource::Manual, true, now).await?;
            }
            refresh_search_doc(&mut tx, &row.id, self.sqlite).await?;
            let changed = item_row(&mut tx, &row.id).await?;
            let after = facts(&mut tx, &changed).await?;
            let changed_fields = edit
                .fields()
                .into_iter()
                .filter(|field| match field {
                    ItemField::SortTitle => before.sort_title != after.sort_title,
                    ItemField::Year => before.year != after.year,
                    _ => {
                        (&before.content_rating, before.rating_min_age)
                            != (&after.content_rating, after.rating_min_age)
                    }
                })
                .collect();
            out.push(BulkEditedItem {
                id: row.id,
                library_id: row.library_id,
                kind: row.kind,
                parent_id: row.parent_id,
                title: row.title,
                before,
                after,
                changed_fields,
            });
        }
        if apply {
            tx.commit().await?;
        } else {
            tx.rollback().await?;
        }
        Ok(out)
    }
}
