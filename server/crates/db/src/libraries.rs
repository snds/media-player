use sqlx::{Any, Transaction};

use crate::items::remove_if_empty;
use crate::jobs::JobRow;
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
            "{FOLDER_COLUMNS} WHERE library_id = $1 AND removed_at_ms IS NULL ORDER BY id ASC"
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
                 AND removed_at_ms IS NULL
             ORDER BY library_id ASC, id ASC"
        )))
        .bind(first_library_id)
        .bind(last_library_id)
        .fetch_all(&self.pool)
        .await?)
    }
}

/// What taking a folder out of a library did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderRemoval {
    /// It's out. Its files are flagged missing; these items held one of them.
    Removed {
        /// Films and episodes that lost a file, for the event channel.
        items: Vec<String>,
    },
    /// The library has no such folder, or it's already out.
    NotFound,
    /// It's the library's last folder. Delete the library instead.
    LastFolder,
}

/// What deleting a library did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletedLibrary {
    /// Profiles that had been granted it by name, so the event channel can tell them.
    pub granted_profiles: Vec<String>,
    /// Files whose film or episode can come back under its old ID (see `retired_files`).
    pub retired_files: u64,
}

/// Records what each file matching `filter` held, by fingerprint, so its item can come back under
/// the same ID if the file is found again (migration 0009). `filter` is a fixed column name.
async fn retire_files(
    tx: &mut Transaction<'static, Any>,
    column: &str,
    value: &str,
    now: i64,
) -> Result<u64, DbError> {
    debug_assert!(matches!(column, "library_id" | "folder_id"));
    // `now` is a number, so writing it into the SQL can't change what the SQL does.
    let done = sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO retired_files (fingerprint, size_bytes, item_id, item_kind, retired_at_ms)
         SELECT f.fingerprint, f.size_bytes, f.item_id, i.kind, {now}
         FROM media_files f JOIN items i ON i.id = f.item_id
         WHERE f.{column} = $1 AND f.fingerprint IS NOT NULL AND i.kind IN ('movie', 'episode')
         ON CONFLICT (fingerprint, size_bytes, item_id) DO NOTHING"
    )))
    .bind(value)
    .execute(&mut **tx)
    .await?;
    Ok(done.rows_affected())
}

impl Db {
    /// Renames a library. Returns whether it exists.
    pub async fn rename_library(&self, id: &str, name: &str) -> Result<bool, DbError> {
        let done = sqlx::query("UPDATE libraries SET name = $1 WHERE id = $2")
            .bind(name)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Changes what a library holds, and marks every file in it to be matched again by the next
    /// scan, since the type decides whether a file is a film or an episode. A film or episode the
    /// new type still reads the same keeps its ID, fields, locks and history; one that now reads as
    /// another kind gets a new item, and the old one goes once it holds no file. Returns whether the
    /// library exists.
    pub async fn change_library_type(&self, id: &str, content_type: &str) -> Result<bool, DbError> {
        let mut tx = self.pool.begin().await?;
        let done = sqlx::query("UPDATE libraries SET content_type = $1 WHERE id = $2")
            .bind(content_type)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        if done.rows_affected() != 1 {
            return Ok(false);
        }
        sqlx::query("UPDATE media_files SET match_signature = NULL WHERE library_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Adds a folder to a library. A path already in use by any library, in one it hasn't been
    /// taken out of, gives [`DbError::Conflict`]. A folder this library had and took out comes back,
    /// with its ID and its files, which the next scan finds again. One another library took out is
    /// cleared from that library first: its files are retired as a deleted library's are, and the
    /// items left with no file go. Returns the folder, and whether it came back.
    pub async fn add_library_folder(
        &self,
        library_id: &str,
        folder: &NewFolder,
    ) -> Result<(FolderRow, bool), DbError> {
        let now = now_ms();
        let mut tx = self.pool.begin().await?;
        // Writes first, so SQLite takes its write lock up front (see files.rs).
        sqlx::query("UPDATE libraries SET name = name WHERE id = $1")
            .bind(library_id)
            .execute(&mut *tx)
            .await?;
        let existing: Option<(String, String, Option<i64>)> = sqlx::query_as(
            "SELECT id, library_id, removed_at_ms FROM library_folders WHERE path = $1",
        )
        .bind(folder.path.as_str())
        .fetch_optional(&mut *tx)
        .await?;
        let (id, revived) = match existing {
            Some((_, _, None)) => return Err(DbError::Conflict),
            Some((id, owner, Some(_))) if owner == library_id => {
                sqlx::query(
                    "UPDATE library_folders SET removed_at_ms = NULL, detected_content_type = $1,
                         detected_confidence_pct = $2, is_mixed = $3
                     WHERE id = $4",
                )
                .bind(folder.detected_content_type.as_str())
                .bind(folder.detected_confidence_pct)
                .bind(i64::from(folder.is_mixed))
                .bind(id.as_str())
                .execute(&mut *tx)
                .await?;
                (id, true)
            }
            other => {
                if let Some((old, _, Some(_))) = other {
                    clear_removed_folder(&mut tx, &old, now).await?;
                }
                let id = new_id("fld");
                sqlx::query(
                    "INSERT INTO library_folders (id, library_id, path, detected_content_type,
                         detected_confidence_pct, is_mixed, created_at_ms)
                     VALUES ($1, $2, $3, $4, $5, $6, $7)",
                )
                .bind(id.as_str())
                .bind(library_id)
                .bind(folder.path.as_str())
                .bind(folder.detected_content_type.as_str())
                .bind(folder.detected_confidence_pct)
                .bind(i64::from(folder.is_mixed))
                .bind(now)
                .execute(&mut *tx)
                .await
                .map_err(map_unique)?;
                (id, false)
            }
        };
        let row = sqlx::query_as::<_, FolderRow>(sqlx::AssertSqlSafe(format!(
            "{FOLDER_COLUMNS} WHERE id = $1"
        )))
        .bind(id.as_str())
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok((row, revived))
    }

    /// Takes a folder out of its library. Its files are flagged missing, as if they'd been deleted
    /// from disk: their items stay, with their fields, locks and watch history, and a file that
    /// turns up in another folder of the library is recognised by its fingerprint and keeps its
    /// item. Scans and the watcher no longer read the folder. A library keeps at least one folder.
    pub async fn remove_library_folder(
        &self,
        library_id: &str,
        folder_id: &str,
    ) -> Result<FolderRemoval, DbError> {
        let now = now_ms();
        let mut tx = self.pool.begin().await?;
        let done = sqlx::query(
            "UPDATE library_folders SET removed_at_ms = $1
             WHERE id = $2 AND library_id = $3 AND removed_at_ms IS NULL",
        )
        .bind(now)
        .bind(folder_id)
        .bind(library_id)
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() != 1 {
            return Ok(FolderRemoval::NotFound);
        }
        let left: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM library_folders WHERE library_id = $1 AND removed_at_ms IS NULL",
        )
        .bind(library_id)
        .fetch_one(&mut *tx)
        .await?;
        if left == 0 {
            // Dropping the transaction undoes the change.
            return Ok(FolderRemoval::LastFolder);
        }
        let items: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT item_id FROM media_files
             WHERE folder_id = $1 AND missing_since_ms IS NULL AND item_id IS NOT NULL
             ORDER BY item_id",
        )
        .bind(folder_id)
        .fetch_all(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE media_files SET missing_since_ms = $1
             WHERE folder_id = $2 AND missing_since_ms IS NULL",
        )
        .bind(now)
        .bind(folder_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(FolderRemoval::Removed { items })
    }

    /// Deletes a library: its folders, its files' records, its items with their fields and locks,
    /// and its grants to profiles. Nothing on disk is touched. Watch history isn't deleted: it's
    /// kept by item ID, and each film's or episode's file is remembered by fingerprint, so if the
    /// same file is found again, in this library made anew or another, its item comes back under
    /// the old ID and its history with it. A file that was never fingerprinted, or that comes back
    /// changed, starts fresh. Scans still queued for it are dropped. `None` when there's no such
    /// library.
    pub async fn delete_library(&self, id: &str) -> Result<Option<DeletedLibrary>, DbError> {
        let now = now_ms();
        let mut tx = self.pool.begin().await?;
        let found = sqlx::query("UPDATE libraries SET name = name WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        if found.rows_affected() != 1 {
            return Ok(None);
        }
        let granted_profiles: Vec<String> = sqlx::query_scalar(
            "SELECT profile_id FROM profile_library_access WHERE library_id = $1 ORDER BY profile_id",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        let retired_files = retire_files(&mut tx, "library_id", id, now).await?;
        sqlx::query("DELETE FROM jobs WHERE dedup_key = $1 AND state = 'queued'")
            .bind(format!("scan:{id}"))
            .execute(&mut *tx)
            .await?;
        // Folders, files, tracks, items and their keys, fields, IDs and search documents, and the
        // grants, all go with it (ON DELETE CASCADE).
        sqlx::query("DELETE FROM libraries WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Some(DeletedLibrary {
            granted_profiles,
            retired_files,
        }))
    }

    /// How many films and shows each library whose ID falls in a range holds, for a page of
    /// libraries. Libraries with none aren't listed.
    pub async fn library_item_counts(
        &self,
        first_library_id: &str,
        last_library_id: &str,
    ) -> Result<Vec<(String, i64)>, DbError> {
        self.library_item_counts_rated(first_library_id, last_library_id, None)
            .await
    }

    /// The same, counting only the films and shows a profile with this ceiling may see (see
    /// [`ContentFilter::max_age`]), so a count never says how much is hidden.
    pub async fn library_item_counts_rated(
        &self,
        first_library_id: &str,
        last_library_id: &str,
        max_age: Option<i64>,
    ) -> Result<Vec<(String, i64)>, DbError> {
        let allowed = match max_age {
            Some(_) => format!(" AND {}", crate::items::item_allowed("i.id", "$3")),
            None => String::new(),
        };
        let mut query = sqlx::query_as::<_, (String, i64)>(sqlx::AssertSqlSafe(format!(
            "SELECT i.library_id, COUNT(*) FROM items i
             WHERE i.parent_id IS NULL AND i.library_id >= $1 AND i.library_id <= $2{allowed}
             GROUP BY i.library_id"
        )))
        .bind(first_library_id)
        .bind(last_library_id);
        if let Some(age) = max_age {
            query = query.bind(age);
        }
        Ok(query.fetch_all(&self.pool).await?)
    }

    /// A library's newest scan job, whatever its state.
    pub async fn last_scan(&self, library_id: &str) -> Result<Option<JobRow>, DbError> {
        Ok(sqlx::query_as::<_, JobRow>(sqlx::AssertSqlSafe(format!(
            "SELECT {} FROM jobs WHERE dedup_key = $1 ORDER BY created_at_ms DESC, id DESC LIMIT 1",
            crate::jobs::JOB_COLUMNS
        )))
        .bind(format!("scan:{library_id}"))
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Every folder in use, by any library, as `(path, library ID)`, for the folder browser to say
    /// which folders are taken. Folders taken out of their library aren't listed.
    pub async fn folders_in_use(&self) -> Result<Vec<(String, String)>, DbError> {
        Ok(sqlx::query_as::<_, (String, String)>(
            "SELECT path, library_id FROM library_folders WHERE removed_at_ms IS NULL ORDER BY path",
        )
        .fetch_all(&self.pool)
        .await?)
    }
}

/// Clears out a folder another library took out, so its path can be used again: its files are
/// retired, its row and its files' rows go, and the items left with no file go too.
async fn clear_removed_folder(
    tx: &mut Transaction<'static, Any>,
    folder_id: &str,
    now: i64,
) -> Result<(), DbError> {
    retire_files(tx, "folder_id", folder_id, now).await?;
    let held: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT item_id FROM media_files WHERE folder_id = $1 AND item_id IS NOT NULL
         UNION
         SELECT DISTINCT e.item_id FROM file_episodes e JOIN media_files f ON f.id = e.file_id
         WHERE f.folder_id = $2",
    )
    .bind(folder_id)
    .bind(folder_id)
    .fetch_all(&mut **tx)
    .await?;
    sqlx::query("DELETE FROM library_folders WHERE id = $1")
        .bind(folder_id)
        .execute(&mut **tx)
        .await?;
    for item_id in held {
        remove_if_empty(tx, &item_id).await?;
    }
    Ok(())
}
