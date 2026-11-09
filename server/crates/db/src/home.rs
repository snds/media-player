//! Home rails: continue watching, next up and recently added (SRV-047).
//!
//! Each profile's watch state per item is kept in `watch_states` by every sync push (see
//! `mp-sync`), as `core-sync`'s merge rules give it. The rails read that and `items`, with the
//! caller's [`ContentFilter`] in the same SQL, so nothing above a rating ceiling or outside the
//! caller's libraries is ever a candidate.
//!
//! The definitions:
//!
//! - **Finished:** marked watched, or played to at least [`FINISHED_PCT`]% of its longest version,
//!   when the length is known. A file holding several episodes (`S01E03-E04`) is one play: when
//!   any of its episodes is finished, every episode in that file counts as finished, so next up
//!   carries on after the file's last episode. The file's playback starts at its first episode,
//!   so progress part way through belongs to whichever episode the client played it as.
//! - **Continue watching:** films and episodes with progress newer than any "remove from continue
//!   watching", at least [`CONTINUE_MIN_SECS`] seconds in, and not finished. Newest progress first.
//! - **Next up:** for each show, starting from its most recently finished episode, the next episode
//!   in season and episode order that isn't finished. Specials (season 0) are skipped. A daily
//!   show's episodes, which have an air date and no number, go in air date order instead. A show whose
//!   next episode is already in continue watching shows nothing here, since it's in that rail.
//!   Shows with the newest activity first.
//! - **Recently added:** films and shows, newest first. A show counts as added again when it gets a
//!   new episode.

use std::collections::HashSet;

use crate::files::prefixed;
use crate::items::{FilterSql, ITEM_COLUMNS, ItemRow};
use crate::libraries::ContentFilter;
use crate::{Db, DbError};

/// Less progress than this, in seconds, isn't worth continuing.
pub const CONTINUE_MIN_SECS: i64 = 60;
/// Played this far through, in percent of its length, counts as finished.
pub const FINISHED_PCT: i64 = 90;
/// Next up looks at most this many shows, most recently watched first.
const NEXT_UP_SHOWS_LOOKED_AT: i64 = 200;

/// One profile's watch state for one item, as the merge rules give it.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct WatchState {
    /// Where to resume, in seconds.
    pub position_secs: i64,
    /// Marked watched, 1, or not, 0.
    pub is_watched: i64,
    /// 1 when it has progress newer than its last removal from continue watching.
    pub in_continue: i64,
    /// Plays counted.
    pub plays: i64,
    /// The time of the progress that counts, if any.
    pub last_progress_ms: Option<i64>,
    /// The time of the newest event of any kind.
    pub last_activity_ms: i64,
}

/// An item in continue watching, with where to resume.
#[derive(Debug, Clone)]
pub struct ContinueRow {
    #[allow(missing_docs)]
    pub item: ItemRow,
    /// Where to resume, in seconds.
    pub position_secs: i64,
    /// The length of its longest version, if known.
    pub duration_ms: Option<i64>,
}

/// The length of item `{item}`'s longest version, 0 when unknown. A file an episode shares with
/// others counts as one of its versions.
fn longest(item: &str) -> String {
    format!(
        "COALESCE((SELECT MAX(f.duration_ms) FROM media_files f WHERE f.item_id = {item}
             OR f.id IN (SELECT fe.file_id FROM file_episodes fe WHERE fe.item_id = {item})), 0)"
    )
}

/// SQL that's true when another episode in a file that item `{item}` shares is finished for
/// profile `{profile}`. A file holding several episodes is one play, so finishing it finishes
/// them all.
///
/// The watch state is looked up in an inner `EXISTS`, only for the episodes the item shares a
/// file with. As one join, SQLite started from the profile's watch states and read all of them for
/// every episode a rail looked at: next up took 70 to 140 ms for the heaviest profile
/// on 50,000 items (SRV-047, `tests/search_speed.rs`).
fn finished_with_file(profile: &str, item: &str) -> String {
    format!(
        "EXISTS (SELECT 1 FROM file_episodes sa
             JOIN file_episodes sb ON sb.file_id = sa.file_id AND sb.item_id <> sa.item_id
             WHERE sa.item_id = {item}
               AND EXISTS (SELECT 1 FROM watch_states ws
                   WHERE ws.profile_sync_id = {profile} AND ws.item_id = sb.item_id
                     AND {finished}))",
        finished = finished("ws", "ws.item_id"),
    )
}

/// SQL that's true when watch state `{w}` of item `{item}` is finished.
fn finished(w: &str, item: &str) -> String {
    let length = longest(item);
    format!(
        "({w}.is_watched = 1 OR ({length} > 0 AND {w}.position_secs * 100000 >= {length} * {FINISHED_PCT}))"
    )
}

impl Db {
    /// Continue watching for one profile, newest progress first, at most `limit`.
    pub async fn continue_watching(
        &self,
        profile_sync_id: i64,
        filter: ContentFilter<'_>,
        limit: i64,
    ) -> Result<Vec<ContinueRow>, DbError> {
        #[derive(sqlx::FromRow)]
        struct Row {
            #[sqlx(flatten)]
            item: ItemRow,
            position_secs: i64,
            duration_ms: i64,
        }
        let mut next = 3;
        let Some(scope) = FilterSql::new(filter, &mut next) else {
            return Ok(Vec::new());
        };
        let columns = prefixed(ITEM_COLUMNS, "i");
        let sql = format!(
            "SELECT {columns}, w.position_secs, {length} AS duration_ms
             FROM watch_states w
             JOIN items i ON i.id = w.item_id{joins}
             WHERE w.profile_sync_id = $1 AND w.in_continue = 1 AND w.position_secs >= $2
               AND i.kind IN ('movie', 'episode') AND NOT {finished}
               AND NOT {with_file}{clauses}
             ORDER BY w.last_progress_ms DESC, i.id ASC
             LIMIT ${next}",
            length = longest("i.id"),
            finished = finished("w", "i.id"),
            with_file = finished_with_file("$1", "i.id"),
            joins = scope.joins,
            clauses = scope.clauses,
        );
        let rows = scope
            .bind(
                sqlx::query_as::<_, Row>(sqlx::AssertSqlSafe(sql))
                    .bind(profile_sync_id)
                    .bind(CONTINUE_MIN_SECS),
            )
            .bind(limit)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows
            .into_iter()
            .map(|r| ContinueRow {
                item: r.item,
                position_secs: r.position_secs,
                duration_ms: (r.duration_ms > 0).then_some(r.duration_ms),
            })
            .collect())
    }

    /// Next up for one profile: at most `limit` episodes, one per show, the show watched most
    /// recently first.
    pub async fn next_up(
        &self,
        profile_sync_id: i64,
        filter: ContentFilter<'_>,
        limit: i64,
    ) -> Result<Vec<ItemRow>, DbError> {
        #[derive(sqlx::FromRow)]
        struct Anchor {
            show_id: String,
            season_number: i64,
            episode_number: Option<i64>,
            air_date: Option<String>,
        }
        // The finished episodes, newest first. Each show's first one is where it carries on from.
        // The other episodes in its file count as finished too, so they're passed over below.
        let anchors = sqlx::query_as::<_, Anchor>(sqlx::AssertSqlSafe(format!(
            "SELECT se.parent_id AS show_id,
                    COALESCE(e.season_number, se.season_number, 0) AS season_number,
                    e.episode_number,
                    e.air_date
             FROM watch_states w
             JOIN items e ON e.id = w.item_id
             JOIN items se ON se.id = e.parent_id
             WHERE w.profile_sync_id = $1 AND e.kind = 'episode' AND se.parent_id IS NOT NULL
               AND {finished}
             ORDER BY w.last_activity_ms DESC, e.id ASC
             LIMIT $2",
            finished = finished("w", "e.id"),
        )))
        .bind(profile_sync_id)
        .bind(NEXT_UP_SHOWS_LOOKED_AT)
        .fetch_all(&self.pool)
        .await?;

        let columns = prefixed(ITEM_COLUMNS, "i");
        let not_finished = format!(
            "(w.item_id IS NULL OR NOT {finished}) AND NOT {with_file}",
            finished = finished("w", "i.id"),
            with_file = finished_with_file("$1", "i.id"),
        );
        // Numbered episodes: the first after the anchor, in season and episode order, that isn't
        // finished, and whether it's in progress.
        let mut next = 6;
        let Some(numbered_scope) = FilterSql::new(filter, &mut next) else {
            return Ok(Vec::new());
        };
        let season = "COALESCE(i.season_number, se.season_number, 0)";
        let episode = "COALESCE(i.episode_number, 0)";
        let numbered_sql = format!(
            "SELECT {columns}, COALESCE(w.in_continue, 0) AS in_continue,
                    COALESCE(w.position_secs, 0) AS position_secs
             FROM items i
             JOIN items se ON se.id = i.parent_id
             LEFT JOIN watch_states w ON w.profile_sync_id = $1 AND w.item_id = i.id{joins}
             WHERE se.parent_id = $2 AND i.kind = 'episode' AND {season} >= 1
               AND ({season} > $3 OR ({season} = $4 AND {episode} > $5))
               AND {not_finished}{clauses}
             ORDER BY {season} ASC, {episode} ASC, i.id ASC
             LIMIT 1",
            joins = numbered_scope.joins,
            clauses = numbered_scope.clauses,
        );
        // A daily show's episodes, which have an air date and no number: the first aired after
        // the anchor that isn't finished.
        let mut next = 4;
        let Some(dated_scope) = FilterSql::new(filter, &mut next) else {
            return Ok(Vec::new());
        };
        let dated_sql = format!(
            "SELECT {columns}, COALESCE(w.in_continue, 0) AS in_continue,
                    COALESCE(w.position_secs, 0) AS position_secs
             FROM items i
             JOIN items se ON se.id = i.parent_id
             LEFT JOIN watch_states w ON w.profile_sync_id = $1 AND w.item_id = i.id{joins}
             WHERE se.parent_id = $2 AND i.kind = 'episode' AND i.episode_number IS NULL
               AND i.air_date > $3
               AND {not_finished}{clauses}
             ORDER BY i.air_date ASC, i.id ASC
             LIMIT 1",
            joins = dated_scope.joins,
            clauses = dated_scope.clauses,
        );
        #[derive(sqlx::FromRow)]
        struct Candidate {
            #[sqlx(flatten)]
            item: ItemRow,
            in_continue: i64,
            position_secs: i64,
        }
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for anchor in anchors {
            if out.len() as i64 >= limit {
                break;
            }
            if !seen.insert(anchor.show_id.clone()) {
                continue;
            }
            let found = match (anchor.episode_number, anchor.air_date.as_deref()) {
                (None, Some(aired)) => {
                    dated_scope
                        .bind(
                            sqlx::query_as::<_, Candidate>(sqlx::AssertSqlSafe(dated_sql.as_str()))
                                .bind(profile_sync_id)
                                .bind(anchor.show_id.as_str())
                                .bind(aired),
                        )
                        .fetch_optional(&self.pool)
                        .await?
                }
                (number, _) => {
                    numbered_scope
                        .bind(
                            sqlx::query_as::<_, Candidate>(sqlx::AssertSqlSafe(
                                numbered_sql.as_str(),
                            ))
                            .bind(profile_sync_id)
                            .bind(anchor.show_id.as_str())
                            .bind(anchor.season_number)
                            .bind(anchor.season_number)
                            .bind(number.unwrap_or(0)),
                        )
                        .fetch_optional(&self.pool)
                        .await?
                }
            };
            match found {
                Some(c) if c.in_continue == 1 && c.position_secs >= CONTINUE_MIN_SECS => {}
                Some(c) => out.push(c.item),
                None => {}
            }
        }
        Ok(out)
    }

    /// Films and shows, most recently added first, at most `limit`.
    pub async fn recently_added(
        &self,
        filter: ContentFilter<'_>,
        limit: i64,
    ) -> Result<Vec<ItemRow>, DbError> {
        let mut next = 1;
        let Some(scope) = FilterSql::new(filter, &mut next) else {
            return Ok(Vec::new());
        };
        let columns = prefixed(ITEM_COLUMNS, "i");
        let sql = format!(
            "SELECT {columns} FROM items i{joins}
             WHERE i.parent_id IS NULL{clauses}
             ORDER BY i.added_at_ms DESC, i.id DESC
             LIMIT ${next}",
            joins = scope.joins,
            clauses = scope.clauses,
        );
        Ok(scope
            .bind(sqlx::query_as::<_, ItemRow>(sqlx::AssertSqlSafe(sql)))
            .bind(limit)
            .fetch_all(&self.pool)
            .await?)
    }

    /// One profile's watch state for one item, if it has any.
    pub async fn watch_state(
        &self,
        profile_sync_id: i64,
        item_id: &str,
    ) -> Result<Option<WatchState>, DbError> {
        Ok(sqlx::query_as::<_, WatchState>(
            "SELECT position_secs, is_watched, in_continue, plays, last_progress_ms,
                    last_activity_ms
             FROM watch_states WHERE profile_sync_id = $1 AND item_id = $2",
        )
        .bind(profile_sync_id)
        .bind(item_id)
        .fetch_optional(&self.pool)
        .await?)
    }
}
