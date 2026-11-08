use crate::libraries::{ContentFilter, LibraryFilter};
use crate::{Db, DbError, map_unique, new_id};

/// Joins a file, aliased `f`, to its item and the item's parents, for [`FILE_RATING_AGE`].
pub(crate) const FILE_RATING_JOINS: &str = " LEFT JOIN items ri ON ri.id = f.item_id
     LEFT JOIN items rp ON rp.id = ri.parent_id
     LEFT JOIN items rg ON rg.id = rp.parent_id";

/// The youngest age a file's rating allows: its item's own, or else its season's, or its show's.
/// NULL for a file with no item or no known rating, and NULL is never `<=` anything, so a ceiling
/// leaves such a file out.
pub(crate) const FILE_RATING_AGE: &str =
    "COALESCE(ri.rating_min_age, rp.rating_min_age, rg.rating_min_age)";

/// A list of columns, each with this table alias in front.
pub(crate) fn prefixed(columns: &str, alias: &str) -> String {
    columns
        .split(',')
        .map(|c| format!("{alias}.{}", c.trim()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// What a scan needs to know to decide whether a file changed.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct FileState {
    pub id: String,
    pub size_bytes: i64,
    pub modified_at_ms: i64,
    pub probe_status: String,
    pub probe_error_code: Option<String>,
    /// Empty for a file scanned before fingerprints existed, or one that couldn't be read.
    pub fingerprint: Option<String>,
    /// The item this file belongs to, once matched.
    pub item_id: Option<String>,
    /// What the last match read. See [`crate::FileMatch::signature`].
    pub match_signature: Option<String>,
    /// The tags matching reads, as the last probe found them.
    pub embedded_tags_json: Option<String>,
}

/// A stored file with the same fingerprint as one a scan just found at a new path. If the old
/// path is gone, it's the same file, moved or renamed.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct MoveCandidate {
    pub id: String,
    pub folder_id: String,
    pub folder_path: String,
    pub relative_path: String,
    /// When its folder was taken out of the library, or 0 if it's still in. A file in a folder
    /// taken out counts as gone from its old path, whether or not it's still on disk there.
    pub folder_removed_at_ms: i64,
}

/// One stored file moving to a new path, as [`Db::relocate_file`] takes it.
#[derive(Debug, Clone, Copy)]
#[allow(missing_docs)]
pub struct FileMove<'a> {
    pub file_id: &'a str,
    pub from_folder_id: &'a str,
    pub from_relative_path: &'a str,
    pub to_folder_id: &'a str,
    pub to_relative_path: &'a str,
    pub modified_at_ms: i64,
    pub scan_id: &'a str,
}

/// The result of probing one file, ready to store.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct ProbedFile {
    pub library_id: String,
    pub folder_id: String,
    pub relative_path: String,
    pub size_bytes: i64,
    pub modified_at_ms: i64,
    pub scan_id: String,
    pub probed_at_ms: i64,
    /// A stable code when the probe failed, such as `timeout`. `None` means it worked.
    pub probe_error_code: Option<String>,
    /// The file's content fingerprint, if it could be read.
    pub fingerprint: Option<String>,
    /// The few embedded tags matching reads, as JSON, so a rescan can match without probing.
    pub embedded_tags_json: Option<String>,
    pub container: Option<String>,
    pub duration_ms: Option<i64>,
    pub bit_rate_kbps: Option<i64>,
    pub streams: Vec<NewStream>,
}

/// One track of a probed file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct NewStream {
    pub stream_index: i64,
    pub kind: String,
    pub codec: Option<String>,
    pub profile: Option<String>,
    pub language: Option<String>,
    pub title: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub channels: Option<i64>,
    pub sample_rate_hz: Option<i64>,
    pub bit_depth: Option<i64>,
    pub color_transfer: Option<String>,
    pub color_primaries: Option<String>,
    pub dv_profile: Option<i64>,
    pub dv_level: Option<i64>,
    pub is_default: bool,
    pub is_forced: bool,
}

/// One row of the `media_files` table.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct FileRow {
    pub id: String,
    pub folder_id: String,
    pub relative_path: String,
    pub size_bytes: i64,
    pub modified_at_ms: i64,
    pub probe_status: String,
    pub probe_error_code: Option<String>,
    pub container: Option<String>,
    pub duration_ms: Option<i64>,
    pub bit_rate_kbps: Option<i64>,
    pub missing_since_ms: Option<i64>,
    pub item_id: Option<String>,
    pub edition: Option<String>,
}

/// The columns of [`FileRow`], for queries on `media_files` with no alias.
pub(crate) const FILE_ROW_COLUMNS: &str = "id, folder_id, relative_path, size_bytes, \
     modified_at_ms, probe_status, probe_error_code, container, duration_ms, bit_rate_kbps, \
     missing_since_ms, item_id, edition";

/// One row of the `media_streams` table.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct StreamRow {
    pub file_id: String,
    pub stream_index: i64,
    pub kind: String,
    pub codec: Option<String>,
    pub profile: Option<String>,
    pub language: Option<String>,
    pub title: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub channels: Option<i64>,
    pub sample_rate_hz: Option<i64>,
    pub bit_depth: Option<i64>,
    pub color_transfer: Option<String>,
    pub color_primaries: Option<String>,
    pub dv_profile: Option<i64>,
    pub dv_level: Option<i64>,
    pub is_default: i64,
    pub is_forced: i64,
}

/// What playing one file needs to know about it, and the folder it lives in.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct PlayableFile {
    pub id: String,
    pub library_id: String,
    pub folder_path: String,
    pub relative_path: String,
    pub size_bytes: i64,
    pub modified_at_ms: i64,
    pub probe_status: String,
    pub container: Option<String>,
    pub missing_since_ms: Option<i64>,
    /// The item it was matched to, if any.
    pub item_id: Option<String>,
}

impl Db {
    /// One file, if the filter lets this caller reach it: its library, and its rating under a
    /// ceiling. A file that doesn't exist and one the caller can't reach come out the same, in SQL,
    /// so nothing above this can tell them apart.
    pub async fn playable_file<'a>(
        &self,
        file_id: &str,
        filter: impl Into<ContentFilter<'a>>,
    ) -> Result<Option<PlayableFile>, DbError> {
        let filter = filter.into();
        let granted = match filter.libraries {
            LibraryFilter::Nothing => return Ok(None),
            LibraryFilter::All => None,
            LibraryFilter::GrantedTo(profile_id) => Some(profile_id),
        };
        let mut sql = String::from(
            "SELECT f.id, f.library_id, d.path AS folder_path, f.relative_path,
                    f.size_bytes, f.modified_at_ms, f.probe_status, f.container, f.missing_since_ms,
                    f.item_id
             FROM media_files f
             JOIN library_folders d ON d.id = f.folder_id",
        );
        if granted.is_some() {
            sql.push_str(" JOIN profile_library_access a ON a.library_id = f.library_id");
        }
        if filter.max_age.is_some() {
            sql.push_str(FILE_RATING_JOINS);
        }
        sql.push_str(" WHERE f.id = $1");
        let mut next = 2;
        if granted.is_some() {
            sql.push_str(&format!(" AND a.profile_id = ${next}"));
            next += 1;
        }
        if filter.max_age.is_some() {
            sql.push_str(&format!(" AND {FILE_RATING_AGE} <= ${next}"));
        }
        let mut query = sqlx::query_as::<_, PlayableFile>(sqlx::AssertSqlSafe(sql)).bind(file_id);
        if let Some(profile_id) = granted {
            query = query.bind(profile_id);
        }
        if let Some(age) = filter.max_age {
            query = query.bind(age);
        }
        Ok(query.fetch_optional(&self.pool).await?)
    }

    /// The stored state of a file, if the scan has seen it before.
    pub async fn file_state(
        &self,
        folder_id: &str,
        relative_path: &str,
    ) -> Result<Option<FileState>, DbError> {
        Ok(sqlx::query_as::<_, FileState>(
            "SELECT id, size_bytes, modified_at_ms, probe_status, probe_error_code, fingerprint,
                    item_id, match_signature, embedded_tags_json
             FROM media_files WHERE folder_id = $1 AND relative_path = $2",
        )
        .bind(folder_id)
        .bind(relative_path)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Records that a scan saw an unchanged file.
    pub async fn mark_file_seen(&self, file_id: &str, scan_id: &str) -> Result<(), DbError> {
        sqlx::query(
            "UPDATE media_files SET last_seen_scan = $1, missing_since_ms = NULL WHERE id = $2",
        )
        .bind(scan_id)
        .bind(file_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Stores a probe result and its streams in one transaction. The file keeps its ID when it
    /// changes. Returns that ID.
    pub async fn upsert_probed_file(&self, file: ProbedFile) -> Result<String, DbError> {
        let status = if file.probe_error_code.is_some() {
            "failed"
        } else {
            "ok"
        };
        // The first statement writes, so SQLite takes its write lock up front and waits for it,
        // instead of failing when a read transaction tries to upgrade.
        let mut tx = self.pool.begin().await?;
        let id: String = sqlx::query_scalar(
            "INSERT INTO media_files (id, library_id, folder_id, relative_path, size_bytes,
                 modified_at_ms, probe_status, probe_error_code, container, duration_ms,
                 bit_rate_kbps, last_seen_scan, missing_since_ms, probed_at_ms, fingerprint,
                 embedded_tags_json)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, NULL, $13, $14, $15)
             ON CONFLICT (folder_id, relative_path) DO UPDATE SET
                 size_bytes = excluded.size_bytes,
                 modified_at_ms = excluded.modified_at_ms,
                 probe_status = excluded.probe_status,
                 probe_error_code = excluded.probe_error_code,
                 container = excluded.container,
                 duration_ms = excluded.duration_ms,
                 bit_rate_kbps = excluded.bit_rate_kbps,
                 last_seen_scan = excluded.last_seen_scan,
                 missing_since_ms = NULL,
                 probed_at_ms = excluded.probed_at_ms,
                 fingerprint = excluded.fingerprint,
                 embedded_tags_json = excluded.embedded_tags_json
             RETURNING id",
        )
        .bind(new_id("file"))
        .bind(file.library_id)
        .bind(file.folder_id)
        .bind(file.relative_path)
        .bind(file.size_bytes)
        .bind(file.modified_at_ms)
        .bind(status)
        .bind(file.probe_error_code)
        .bind(file.container)
        .bind(file.duration_ms)
        .bind(file.bit_rate_kbps)
        .bind(file.scan_id)
        .bind(file.probed_at_ms)
        .bind(file.fingerprint)
        .bind(file.embedded_tags_json)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM media_streams WHERE file_id = $1")
            .bind(id.as_str())
            .execute(&mut *tx)
            .await?;
        for s in file.streams {
            sqlx::query(
                "INSERT INTO media_streams (file_id, stream_index, kind, codec, profile, language,
                     title, width, height, channels, sample_rate_hz, bit_depth, color_transfer,
                     color_primaries, dv_profile, dv_level, is_default, is_forced)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16,
                         $17, $18)",
            )
            .bind(id.as_str())
            .bind(s.stream_index)
            .bind(s.kind)
            .bind(s.codec)
            .bind(s.profile)
            .bind(s.language)
            .bind(s.title)
            .bind(s.width)
            .bind(s.height)
            .bind(s.channels)
            .bind(s.sample_rate_hz)
            .bind(s.bit_depth)
            .bind(s.color_transfer)
            .bind(s.color_primaries)
            .bind(s.dv_profile)
            .bind(s.dv_level)
            .bind(i64::from(s.is_default))
            .bind(i64::from(s.is_forced))
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(id)
    }

    /// Stores a fingerprint for a file that has none yet, such as one scanned before fingerprints
    /// existed.
    pub async fn set_file_fingerprint(
        &self,
        file_id: &str,
        fingerprint: &str,
    ) -> Result<(), DbError> {
        sqlx::query("UPDATE media_files SET fingerprint = $1 WHERE id = $2")
            .bind(fingerprint)
            .bind(file_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Files in one library with this fingerprint and size, oldest first, at most `limit`. Only
    /// the same library counts, because who may see a file is decided per library.
    pub async fn move_candidates(
        &self,
        library_id: &str,
        fingerprint: &str,
        size_bytes: i64,
        limit: i64,
    ) -> Result<Vec<MoveCandidate>, DbError> {
        Ok(sqlx::query_as::<_, MoveCandidate>(
            "SELECT f.id, f.folder_id, d.path AS folder_path, f.relative_path,
                    COALESCE(d.removed_at_ms, 0) AS folder_removed_at_ms
             FROM media_files f
             JOIN library_folders d ON d.id = f.folder_id
             WHERE f.library_id = $1 AND f.fingerprint = $2 AND f.size_bytes = $3
             ORDER BY f.id ASC LIMIT $4",
        )
        .bind(library_id)
        .bind(fingerprint)
        .bind(size_bytes)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Moves a stored file to a new path, keeping its ID, its probe results and its streams.
    /// Only moves it if it is still at the old path, so two new paths can't both claim one file.
    /// Returns whether it moved. A file already stored at the new path means no move.
    pub async fn relocate_file(&self, change: FileMove<'_>) -> Result<bool, DbError> {
        let moved = sqlx::query(
            "UPDATE media_files
             SET folder_id = $1, relative_path = $2, modified_at_ms = $3, last_seen_scan = $4,
                 missing_since_ms = NULL
             WHERE id = $5 AND folder_id = $6 AND relative_path = $7",
        )
        .bind(change.to_folder_id)
        .bind(change.to_relative_path)
        .bind(change.modified_at_ms)
        .bind(change.scan_id)
        .bind(change.file_id)
        .bind(change.from_folder_id)
        .bind(change.from_relative_path)
        .execute(&self.pool)
        .await
        .map_err(map_unique);
        match moved {
            Ok(done) => Ok(done.rows_affected() == 1),
            Err(DbError::Conflict) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Flags files in a folder that this scan didn't see. Rows stay, so an unplugged disk can't
    /// erase a library. Returns how many files were newly flagged.
    pub async fn mark_files_missing(
        &self,
        folder_id: &str,
        scan_id: &str,
        now_ms: i64,
    ) -> Result<u64, DbError> {
        Ok(sqlx::query(
            "UPDATE media_files SET missing_since_ms = $1
             WHERE folder_id = $2 AND last_seen_scan <> $3 AND missing_since_ms IS NULL",
        )
        .bind(now_ms)
        .bind(folder_id)
        .bind(scan_id)
        .execute(&self.pool)
        .await?
        .rows_affected())
    }

    /// Flags the files a scan of part of a folder didn't see: the file at `under`, or any file
    /// below it when it's a folder. `under` is a stored relative path, joined with `/`. Files
    /// elsewhere in the folder are left alone, so watching one changed path can't flag the rest
    /// (SRV-042). Returns how many files were newly flagged, and their items, each once, so the
    /// scan can say they changed. Rows stay, and so does each item and its watch history.
    pub async fn mark_files_missing_under(
        &self,
        folder_id: &str,
        under: &str,
        scan_id: &str,
        now_ms: i64,
    ) -> Result<(u64, Vec<String>), DbError> {
        // Compared as text, not with LIKE, so a `%` or `_` in a name is only itself. The casts tell
        // Postgres the parameter's type where only a function sees it.
        let item_ids: Vec<Option<String>> = sqlx::query_scalar(
            "UPDATE media_files SET missing_since_ms = $1
             WHERE folder_id = $2 AND last_seen_scan <> $3 AND missing_since_ms IS NULL
               AND (relative_path = CAST($4 AS TEXT)
                    OR substr(relative_path, 1, length(CAST($4 AS TEXT)) + 1)
                       = CAST($4 AS TEXT) || '/')
             RETURNING item_id",
        )
        .bind(now_ms)
        .bind(folder_id)
        .bind(scan_id)
        .bind(under)
        .fetch_all(&self.pool)
        .await?;
        let flagged = item_ids.len() as u64;
        let mut items: Vec<String> = item_ids.into_iter().flatten().collect();
        items.sort();
        items.dedup();
        Ok((flagged, items))
    }

    /// The items of files in a folder that a scan didn't see and that are flagged as missing since
    /// `since_ms`, each once. A full scan uses it after [`Db::mark_files_missing`], to say which
    /// items lost a file.
    pub async fn items_missing_since(
        &self,
        folder_id: &str,
        since_ms: i64,
    ) -> Result<Vec<String>, DbError> {
        let item_ids: Vec<Option<String>> = sqlx::query_scalar(
            "SELECT DISTINCT item_id FROM media_files
             WHERE folder_id = $1 AND missing_since_ms = $2 AND item_id IS NOT NULL",
        )
        .bind(folder_id)
        .bind(since_ms)
        .fetch_all(&self.pool)
        .await?;
        Ok(item_ids.into_iter().flatten().collect())
    }

    /// One page of a library's files in ID order, starting after `after`.
    pub async fn files_page(
        &self,
        library_id: &str,
        after: Option<&str>,
        limit: i64,
    ) -> Result<Vec<FileRow>, DbError> {
        self.files_page_rated(library_id, after, limit, None).await
    }

    /// The same, keeping only files a profile with this ceiling may see (see
    /// [`ContentFilter::max_age`]). The ceiling is in the SQL, so a page is full and its cursor is
    /// the last file shown.
    pub async fn files_page_rated(
        &self,
        library_id: &str,
        after: Option<&str>,
        limit: i64,
        max_age: Option<i64>,
    ) -> Result<Vec<FileRow>, DbError> {
        let after = after.unwrap_or("");
        let columns = prefixed(FILE_ROW_COLUMNS, "f");
        Ok(match max_age {
            None => {
                sqlx::query_as::<_, FileRow>(sqlx::AssertSqlSafe(format!(
                    "SELECT {columns} FROM media_files f
                     WHERE f.library_id = $1 AND f.id > $2
                     ORDER BY f.id ASC LIMIT $3"
                )))
                .bind(library_id)
                .bind(after)
                .bind(limit)
                .fetch_all(&self.pool)
                .await?
            }
            Some(age) => {
                sqlx::query_as::<_, FileRow>(sqlx::AssertSqlSafe(format!(
                    "SELECT {columns} FROM media_files f {FILE_RATING_JOINS}
                     WHERE f.library_id = $1 AND f.id > $2 AND {FILE_RATING_AGE} <= $3
                     ORDER BY f.id ASC LIMIT $4"
                )))
                .bind(library_id)
                .bind(after)
                .bind(age)
                .bind(limit)
                .fetch_all(&self.pool)
                .await?
            }
        })
    }

    /// The streams of a library's files whose IDs fall in a page's range, in one query.
    pub async fn streams_for_file_range(
        &self,
        library_id: &str,
        first_file_id: &str,
        last_file_id: &str,
    ) -> Result<Vec<StreamRow>, DbError> {
        Ok(sqlx::query_as::<_, StreamRow>(
            "SELECT s.file_id, s.stream_index, s.kind, s.codec, s.profile, s.language, s.title,
                    s.width, s.height, s.channels, s.sample_rate_hz, s.bit_depth,
                    s.color_transfer, s.color_primaries, s.dv_profile, s.dv_level,
                    s.is_default, s.is_forced
             FROM media_streams s
             JOIN media_files f ON f.id = s.file_id
             WHERE f.library_id = $1 AND s.file_id >= $2 AND s.file_id <= $3
             ORDER BY s.file_id ASC, s.stream_index ASC",
        )
        .bind(library_id)
        .bind(first_file_id)
        .bind(last_file_id)
        .fetch_all(&self.pool)
        .await?)
    }

    /// How many files a library has, and how many of those have streams recorded.
    pub async fn library_file_counts(&self, library_id: &str) -> Result<(i64, i64), DbError> {
        let files: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM media_files WHERE library_id = $1")
                .bind(library_id)
                .fetch_one(&self.pool)
                .await?;
        let probed: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM media_files WHERE library_id = $1 AND probe_status = 'ok'",
        )
        .bind(library_id)
        .fetch_one(&self.pool)
        .await?;
        Ok((files, probed))
    }
}
