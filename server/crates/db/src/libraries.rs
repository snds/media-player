use crate::{Db, DbError, map_unique, new_id, now_ms};

/// One row of the `libraries` table.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct LibraryRow {
    pub id: String,
    pub name: String,
    pub content_type: String,
    pub created_at_ms: i64,
}

/// One row of the `library_folders` table.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct FolderRow {
    pub id: String,
    pub library_id: String,
    pub path: String,
    pub detected_content_type: String,
    pub detected_confidence_pct: i64,
    pub is_mixed: i64,
    pub created_at_ms: i64,
}

/// A library to create.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct NewLibrary {
    pub name: String,
    pub content_type: String,
    pub folders: Vec<NewFolder>,
}

/// A folder to create, with what detection found in it.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct NewFolder {
    pub path: String,
    pub detected_content_type: String,
    pub detected_confidence_pct: i64,
    pub is_mixed: bool,
}

/// Which libraries a query may return. `mp-auth` works this out from the caller's role and
/// profile, so the limit is part of the SQL and paging can't leak what's hidden (SRV-036).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryFilter<'a> {
    /// Every library.
    All,
    /// Only those granted to this profile.
    GrantedTo(&'a str),
    /// None at all.
    Nothing,
}

/// What a query on files or items may return: which libraries, and up to what age rating (SRV-036,
/// SRV-291). `mp-auth` works it out from the caller, so both limits are part of the SQL, and paging
/// counts only what the caller may see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentFilter<'a> {
    /// Which libraries.
    pub libraries: LibraryFilter<'a>,
    /// `Some(age)` keeps only items whose rating is known and allows this age, and files that hold
    /// such an item. An item with no known rating, and a file with no item, are left out: unknown
    /// isn't the same as suitable for everyone. An episode with no rating of its own takes its
    /// season's, then its show's, as [`crate::Db::file_rating`] does. `None` is no ceiling.
    pub max_age: Option<i64>,
}

impl<'a> From<LibraryFilter<'a>> for ContentFilter<'a> {
    /// Libraries only, with no ceiling.
    fn from(libraries: LibraryFilter<'a>) -> Self {
        Self {
            libraries,
            max_age: None,
        }
    }
}

const FOLDER_COLUMNS: &str = "SELECT id, library_id, path, detected_content_type, \
     detected_confidence_pct, is_mixed, created_at_ms FROM library_folders";

impl Db {
    /// Creates a library and its folders in one transaction. A folder already used by any
    /// library gives [`DbError::Conflict`].
    pub async fn create_library(&self, library: NewLibrary) -> Result<LibraryRow, DbError> {
        let id = new_id("lib");
        let now = now_ms();
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO libraries (id, name, content_type, created_at_ms)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(id.as_str())
        .bind(library.name.as_str())
        .bind(library.content_type.as_str())
        .bind(now)
        .execute(&mut *tx)
        .await?;
        for folder in &library.folders {
            sqlx::query(
                "INSERT INTO library_folders (id, library_id, path, detected_content_type,
                     detected_confidence_pct, is_mixed, created_at_ms)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(new_id("fld"))
            .bind(id.as_str())
            .bind(folder.path.as_str())
            .bind(folder.detected_content_type.as_str())
            .bind(folder.detected_confidence_pct)
            .bind(i64::from(folder.is_mixed))
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(map_unique)?;
        }
        tx.commit().await?;
        Ok(LibraryRow {
            id,
            name: library.name,
            content_type: library.content_type,
            created_at_ms: now,
        })
    }

    /// One library by ID.
    pub async fn library(&self, id: &str) -> Result<Option<LibraryRow>, DbError> {
        Ok(sqlx::query_as::<_, LibraryRow>(
            "SELECT id, name, content_type, created_at_ms FROM libraries WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// One library by ID, if the filter allows it.
    pub async fn library_filtered(
        &self,
        id: &str,
        filter: LibraryFilter<'_>,
    ) -> Result<Option<LibraryRow>, DbError> {
        match filter {
            LibraryFilter::All => self.library(id).await,
            LibraryFilter::Nothing => Ok(None),
            LibraryFilter::GrantedTo(profile_id) => Ok(sqlx::query_as::<_, LibraryRow>(
                "SELECT l.id, l.name, l.content_type, l.created_at_ms FROM libraries l
                 JOIN profile_library_access a ON a.library_id = l.id
                 WHERE l.id = $1 AND a.profile_id = $2",
            )
            .bind(id)
            .bind(profile_id)
            .fetch_optional(&self.pool)
            .await?),
        }
    }

    /// One page of libraries in ID order, starting after `after`, limited by the filter.
    pub async fn libraries_page(
        &self,
        filter: LibraryFilter<'_>,
        after: Option<&str>,
        limit: i64,
    ) -> Result<Vec<LibraryRow>, DbError> {
        let after = after.unwrap_or("");
        Ok(match filter {
            LibraryFilter::All => {
                sqlx::query_as::<_, LibraryRow>(
                    "SELECT id, name, content_type, created_at_ms FROM libraries
                     WHERE id > $1 ORDER BY id ASC LIMIT $2",
                )
                .bind(after)
                .bind(limit)
                .fetch_all(&self.pool)
                .await?
            }
            LibraryFilter::GrantedTo(profile_id) => {
                sqlx::query_as::<_, LibraryRow>(
                    "SELECT l.id, l.name, l.content_type, l.created_at_ms FROM libraries l
                     JOIN profile_library_access a ON a.library_id = l.id
                     WHERE a.profile_id = $1 AND l.id > $2 ORDER BY l.id ASC LIMIT $3",
                )
                .bind(profile_id)
                .bind(after)
                .bind(limit)
                .fetch_all(&self.pool)
                .await?
            }
            LibraryFilter::Nothing => Vec::new(),
        })
    }

    /// The folders of one library.
    pub async fn library_folders(&self, library_id: &str) -> Result<Vec<FolderRow>, DbError> {
        Ok(sqlx::query_as::<_, FolderRow>(sqlx::AssertSqlSafe(format!(
            "{FOLDER_COLUMNS} WHERE library_id = $1 ORDER BY id ASC"
        )))
        .bind(library_id)
        .fetch_all(&self.pool)
        .await?)
    }

    /// The folders of every library whose ID falls in a page's range, in one query.
    pub async fn folders_for_library_range(
        &self,
        first_library_id: &str,
        last_library_id: &str,
    ) -> Result<Vec<FolderRow>, DbError> {
        Ok(sqlx::query_as::<_, FolderRow>(sqlx::AssertSqlSafe(format!(
            "{FOLDER_COLUMNS} WHERE library_id >= $1 AND library_id <= $2
             ORDER BY library_id ASC, id ASC"
        )))
        .bind(first_library_id)
        .bind(last_library_id)
        .fetch_all(&self.pool)
        .await?)
    }
}
