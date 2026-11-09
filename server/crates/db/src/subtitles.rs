//! Subtitle files beside a media file (SRV-100), and the titles of the subtitle tracks inside one.

use crate::{Db, DbError};

/// One subtitle file beside a media file, as a scan found it.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct SubtitleSidecar {
    /// Relative to the media file's library folder, parts joined with `/`.
    pub relative_path: String,
    /// `srt`, `ass` or `webvtt`.
    pub format: String,
    /// From the file's name, such as `en` or `pt-br`, if it named one.
    pub language: Option<String>,
    /// Shown only for parts in another language, such as signs.
    pub is_forced: bool,
    /// For people who are deaf or hard of hearing (SDH): sounds are described too.
    pub is_hearing_impaired: bool,
    /// As the scan found it.
    pub size_bytes: i64,
    /// As the scan found it.
    pub modified_at_ms: i64,
}

/// The same, as the database hands it back: flags as numbers.
#[derive(sqlx::FromRow)]
struct SidecarRow {
    relative_path: String,
    format: String,
    language: Option<String>,
    is_forced: i64,
    is_hearing_impaired: i64,
    size_bytes: i64,
    modified_at_ms: i64,
}

impl From<SidecarRow> for SubtitleSidecar {
    fn from(row: SidecarRow) -> Self {
        SubtitleSidecar {
            relative_path: row.relative_path,
            format: row.format,
            language: row.language,
            is_forced: row.is_forced != 0,
            is_hearing_impaired: row.is_hearing_impaired != 0,
            size_bytes: row.size_bytes,
            modified_at_ms: row.modified_at_ms,
        }
    }
}

impl Db {
    /// Makes a media file's subtitle files exactly these: new ones added, changed ones updated, and
    /// ones no longer there taken out, in one transaction. Returns whether anything changed.
    pub async fn replace_subtitle_sidecars(
        &self,
        file_id: &str,
        found: &[SubtitleSidecar],
    ) -> Result<bool, DbError> {
        let stored = self.subtitle_sidecars(file_id).await?;
        let mut wanted = found.to_vec();
        wanted.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
        wanted.dedup_by(|a, b| a.relative_path == b.relative_path);
        if stored == wanted {
            return Ok(false);
        }
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM subtitle_sidecars WHERE file_id = $1")
            .bind(file_id)
            .execute(&mut *tx)
            .await?;
        for sidecar in wanted {
            sqlx::query(
                "INSERT INTO subtitle_sidecars (file_id, relative_path, format, language, is_forced,
                     is_hearing_impaired, size_bytes, modified_at_ms)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(file_id)
            .bind(sidecar.relative_path)
            .bind(sidecar.format)
            .bind(sidecar.language)
            .bind(i64::from(sidecar.is_forced))
            .bind(i64::from(sidecar.is_hearing_impaired))
            .bind(sidecar.size_bytes)
            .bind(sidecar.modified_at_ms)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    /// A media file's subtitle files, in path order.
    pub async fn subtitle_sidecars(&self, file_id: &str) -> Result<Vec<SubtitleSidecar>, DbError> {
        let rows = sqlx::query_as::<_, SidecarRow>(
            "SELECT relative_path, format, language, is_forced, is_hearing_impaired, size_bytes,
                    modified_at_ms
             FROM subtitle_sidecars WHERE file_id = $1 ORDER BY relative_path ASC",
        )
        .bind(file_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(SubtitleSidecar::from).collect())
    }

    /// The titles of a media file's subtitle tracks, by stream index, as its last probe found them.
    /// Tracks with no title aren't listed.
    pub async fn subtitle_track_titles(
        &self,
        file_id: &str,
    ) -> Result<Vec<(i64, String)>, DbError> {
        Ok(sqlx::query_as::<_, (i64, String)>(
            "SELECT stream_index, title FROM media_streams
             WHERE file_id = $1 AND kind = 'subtitle' AND title IS NOT NULL
             ORDER BY stream_index ASC",
        )
        .bind(file_id)
        .fetch_all(&self.pool)
        .await?)
    }
}
