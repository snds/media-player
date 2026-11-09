//! Fixing a match by hand (SRV-055): finding the items a file or item might belong to, and
//! splitting files out of an item, moving them to another, or setting an item's title, year and IDs.
//!
//! Online lookup isn't here (SRV-051 waits on a licence question), so "search" means this server's
//! own items: others in the same library, found by a shared ID or by title words.
//!
//! The rules, all in one transaction:
//!
//! - **A file keeps the item it's given.** A scan never moves a file to another item, so a rescan
//!   can't merge again what a person split (`kept_chain` in `items.rs`).
//! - **Watch history is kept by item ID**, and an event doesn't say which of an item's files was
//!   played. So no history is moved between IDs. Splitting asks which side keeps the ID, and with it
//!   the history and the locks: the files split out (`Moves`) or the files that stay (`Stays`). A
//!   move that would leave an item with history and no files is refused, rather than hiding it.
//! - **The items whose files changed are read again.** Their keys, unlocked IDs and the sources
//!   of their unlocked fields are cleared, and their files are marked to be matched again, so the
//!   next scan fills each item from its own files: a split film gets its own NFO file's title. What
//!   a person set stays: it's locked.
//! - **A move is a person saying "this file is that item"**, so that item's title, year and IDs are
//!   locked as they are, and the file's own name or NFO file can't rename it.
//!
//! A preview runs the same steps and rolls them back, so it can't say anything the apply wouldn't do.

use std::collections::{BTreeMap, HashMap};

use sqlx::{Any, Transaction};

use crate::items::{FieldValue, ITEM_COLUMNS, full_key, mark_field, remove_if_empty, write_field};
use crate::libraries::ContentFilter;
use crate::search::{SearchKind, SearchQuery, refresh_search_doc, score_item};
use crate::{
    Db, DbError, FieldSource, ItemField, ItemKind, ItemRow, new_id, now_ms, sort_title_of,
};

/// Who keeps an item's ID when some of its files are split out. The ID carries the item's watch
/// history and locks with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryChoice {
    /// The files that stay keep the ID; the files split out become a new item, with no history.
    Stays,
    /// The files split out keep the ID; the files that stay become the new item.
    Moves,
}

/// What a fix does to an item's files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FixAction {
    /// Only the values in [`HandSet`], on this item.
    Edit,
    /// These files become an item of their own, the same kind in the same place.
    Split {
        #[allow(missing_docs)]
        file_ids: Vec<String>,
        #[allow(missing_docs)]
        history: HistoryChoice,
    },
    /// These files move to another item of the same kind in the same library.
    Move {
        #[allow(missing_docs)]
        file_ids: Vec<String>,
        #[allow(missing_docs)]
        target_id: String,
    },
}

/// Values a person sets. Each is locked, so no scan changes it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HandSet {
    /// The title. The sort title follows it, unless the sort title is locked.
    pub title: Option<String>,
    #[allow(missing_docs)]
    pub year: Option<i64>,
    /// `(provider, value)`, such as `("tmdb", "900101")`.
    pub external_ids: Vec<(String, String)>,
}

impl HandSet {
    /// True when it sets nothing.
    pub fn is_empty(&self) -> bool {
        self.title.is_none() && self.year.is_none() && self.external_ids.is_empty()
    }
}

/// One fix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixMatch {
    #[allow(missing_docs)]
    pub action: FixAction,
    /// Set on the item the files end up in: the new item of a split that `Stays`, this item for a
    /// split that `Moves`, the target of a move, or this item for an edit.
    pub set: HandSet,
}

/// Why a fix can't be done.
#[derive(Debug, thiserror::Error)]
pub enum FixMatchError {
    /// The item doesn't exist.
    #[error("no such item")]
    ItemNotFound,
    /// The target of a move doesn't exist.
    #[error("no such target item")]
    TargetNotFound,
    /// The target of a move is this item, another kind, or in another library.
    #[error("the target can't take these files: {0}")]
    TargetUnfit(&'static str),
    /// A file named isn't one of the item's own files.
    #[error("file {0} isn't one of this item's files")]
    FileNotInItem(String),
    /// A file holds several episodes. Fixing those isn't supported yet.
    #[error("file {0} holds several episodes")]
    SharedFile(String),
    /// A split named every file of the item, which would leave it empty.
    #[error("a split must leave at least one file")]
    SplitsEverything,
    /// A move would leave an item with watch history and no files, hiding the history.
    #[error("{profiles} profiles have watch history on the item this would empty")]
    HistoryWouldBeHidden {
        /// How many profiles.
        profiles: i64,
    },
    #[allow(missing_docs)]
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<sqlx::Error> for FixMatchError {
    fn from(error: sqlx::Error) -> Self {
        Self::Db(error.into())
    }
}

/// An item as a fix sees it, before or after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemSnapshot {
    #[allow(missing_docs)]
    pub title: String,
    #[allow(missing_docs)]
    pub year: Option<i64>,
    /// `(provider, value, is_locked)`.
    pub external_ids: Vec<(String, String, bool)>,
    /// The fields no scan may change.
    pub locked_fields: Vec<String>,
    /// Its own files, in ID order.
    pub file_ids: Vec<String>,
    /// How many profiles have watch history on its ID.
    pub watch_history_profiles: i64,
}

/// What a fix did to an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemOutcome {
    /// It's new.
    Created,
    /// It changed.
    Updated,
    /// It had no files left and went. Its watch history, if it had any, would have stopped this.
    Removed,
}

/// One item a fix touched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixedItem {
    /// Its ID. For a new item in a preview, a placeholder.
    pub id: String,
    #[allow(missing_docs)]
    pub outcome: ItemOutcome,
    /// As stored: `movie`, `episode`, and so on.
    pub kind: String,
    #[allow(missing_docs)]
    pub parent_id: Option<String>,
    /// Empty for a new item.
    pub before: Option<ItemSnapshot>,
    /// Empty for an item that went.
    pub after: Option<ItemSnapshot>,
}

/// One file a fix moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovedFile {
    #[allow(missing_docs)]
    pub file_id: String,
    #[allow(missing_docs)]
    pub relative_path: String,
    #[allow(missing_docs)]
    pub from_item_id: String,
    #[allow(missing_docs)]
    pub to_item_id: String,
}

/// What a fix did, or would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixMatchOutcome {
    /// The library it was in.
    pub library_id: String,
    /// Every item it touched: this item first.
    pub items: Vec<FixedItem>,
    /// The files that changed item.
    pub moved_files: Vec<MovedFile>,
    /// True when files were marked to be read again, so a scan should run.
    pub read_again: bool,
}

/// An item that might be the right one for a file or item.
#[derive(Debug, Clone)]
pub struct MatchCandidate {
    #[allow(missing_docs)]
    pub item: ItemRow,
    /// It has one of the IDs looked for.
    pub same_id: bool,
    /// How well its title fits the words looked for, 0 to 1.
    pub title_score: f64,
    /// It has the year looked for.
    pub same_year: bool,
    /// How many files it holds.
    pub file_count: i64,
}

/// What to look for.
#[derive(Debug, Clone, Default)]
pub struct CandidateSearch {
    /// Title words.
    pub words: Option<SearchQuery>,
    #[allow(missing_docs)]
    pub year: Option<i64>,
    /// `(provider, value)`.
    pub external_ids: Vec<(String, String)>,
}

async fn item_in(tx: &mut Transaction<'static, Any>, id: &str) -> Result<Option<ItemRow>, DbError> {
    Ok(sqlx::query_as::<_, ItemRow>(sqlx::AssertSqlSafe(format!(
        "SELECT {ITEM_COLUMNS} FROM items WHERE id = $1"
    )))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?)
}

/// An item's own files, `(id, relative_path)`, in ID order.
async fn own_files(
    tx: &mut Transaction<'static, Any>,
    item_id: &str,
) -> Result<Vec<(String, String)>, DbError> {
    Ok(sqlx::query_as(
        "SELECT id, relative_path FROM media_files WHERE item_id = $1 ORDER BY id ASC",
    )
    .bind(item_id)
    .fetch_all(&mut **tx)
    .await?)
}

async fn history_profiles(
    tx: &mut Transaction<'static, Any>,
    item_id: &str,
) -> Result<i64, DbError> {
    Ok(
        sqlx::query_scalar("SELECT COUNT(*) FROM watch_states WHERE item_id = $1")
            .bind(item_id)
            .fetch_one(&mut **tx)
            .await?,
    )
}

async fn snapshot(
    tx: &mut Transaction<'static, Any>,
    id: &str,
) -> Result<Option<ItemSnapshot>, DbError> {
    let Some(row) = item_in(tx, id).await? else {
        return Ok(None);
    };
    let ids: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT provider, value, is_locked FROM item_external_ids WHERE item_id = $1
         ORDER BY provider",
    )
    .bind(id)
    .fetch_all(&mut **tx)
    .await?;
    let locked_fields: Vec<String> = sqlx::query_scalar(
        "SELECT field FROM item_fields WHERE item_id = $1 AND is_locked <> 0 ORDER BY field",
    )
    .bind(id)
    .fetch_all(&mut **tx)
    .await?;
    Ok(Some(ItemSnapshot {
        title: row.title,
        year: row.year,
        external_ids: ids
            .into_iter()
            .map(|(p, v, locked)| (p, v, locked != 0))
            .collect(),
        locked_fields,
        file_ids: own_files(tx, id).await?.into_iter().map(|f| f.0).collect(),
        watch_history_profiles: history_profiles(tx, id).await?,
    }))
}

/// Checks that every file named is one of the item's own files, once, and holds one episode.
async fn check_files(
    tx: &mut Transaction<'static, Any>,
    named: &[String],
    own: &[(String, String)],
) -> Result<(), FixMatchError> {
    for (index, file) in named.iter().enumerate() {
        if !own.iter().any(|(id, _)| id == file) || named[..index].contains(file) {
            return Err(FixMatchError::FileNotInItem(file.clone()));
        }
        let shared: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM file_episodes WHERE file_id = $1")
                .bind(file.as_str())
                .fetch_one(&mut **tx)
                .await?;
        if shared > 0 {
            return Err(FixMatchError::SharedFile(file.clone()));
        }
    }
    Ok(())
}

/// Lets the next scan fill an item from its files again: its keys go, its unlocked IDs go, its
/// unlocked fields count as read from a name (the weakest source), and its files are marked to be
/// matched again. Its values stay until then, and what's locked stays for good.
async fn read_again(tx: &mut Transaction<'static, Any>, item_id: &str) -> Result<(), DbError> {
    sqlx::query("DELETE FROM item_keys WHERE item_id = $1")
        .bind(item_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM item_external_ids WHERE item_id = $1 AND is_locked = 0")
        .bind(item_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("UPDATE item_fields SET source = $1 WHERE item_id = $2 AND is_locked = 0")
        .bind(FieldSource::Filename.as_str())
        .bind(item_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("UPDATE media_files SET match_signature = NULL WHERE item_id = $1")
        .bind(item_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Makes a copy of an item under a new ID, with no files, keys or IDs. Its fields count as read
/// from a name and aren't locked, so its files' next match fills them.
async fn copy_item(
    tx: &mut Transaction<'static, Any>,
    from: &str,
    id: &str,
    now: i64,
) -> Result<(), DbError> {
    // Read, then written with plain values: Postgres can't always tell a parameter's type in a
    // SELECT list.
    let Some(row) = item_in(tx, from).await? else {
        return Ok(());
    };
    sqlx::query(
        "INSERT INTO items (id, library_id, kind, parent_id, title, sort_title, original_title,
             year, overview, season_number, episode_number, content_rating, rating_min_age,
             match_source, match_confidence_pct, created_at_ms, updated_at_ms, added_at_ms,
             air_date)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17,
             $18, $19)",
    )
    .bind(id)
    .bind(row.library_id)
    .bind(row.kind)
    .bind(row.parent_id)
    .bind(row.title)
    .bind(row.sort_title)
    .bind(row.original_title)
    .bind(row.year)
    .bind(row.overview)
    .bind(row.season_number)
    .bind(row.episode_number)
    .bind(row.content_rating)
    .bind(row.rating_min_age)
    .bind(row.match_source)
    .bind(row.match_confidence_pct)
    .bind(now)
    .bind(now)
    .bind(now)
    .bind(row.air_date)
    .execute(&mut **tx)
    .await?;
    let fields: Vec<String> =
        sqlx::query_scalar("SELECT field FROM item_fields WHERE item_id = $1 ORDER BY field")
            .bind(from)
            .fetch_all(&mut **tx)
            .await?;
    for field in fields {
        sqlx::query(
            "INSERT INTO item_fields (item_id, field, source, is_locked, updated_at_ms)
             VALUES ($1, $2, $3, 0, $4)",
        )
        .bind(id)
        .bind(field)
        .bind(FieldSource::Filename.as_str())
        .bind(now)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// Locks an item's title and year as they are, and its IDs: a person said a file is this item, so
/// that file's own name or NFO file mustn't rename it.
async fn lock_identity(
    tx: &mut Transaction<'static, Any>,
    item: &ItemRow,
    now: i64,
) -> Result<(), DbError> {
    for field in [ItemField::Title, ItemField::SortTitle, ItemField::Year] {
        mark_field(tx, &item.id, field, FieldSource::Manual, true, now).await?;
    }
    sqlx::query("UPDATE item_external_ids SET is_locked = 1 WHERE item_id = $1")
        .bind(item.id.as_str())
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Sets what a person typed, and locks it. An ID also becomes a key, so the next file with that ID
/// joins this item.
async fn apply_hand_set(
    tx: &mut Transaction<'static, Any>,
    item: &ItemRow,
    set: &HandSet,
    now: i64,
) -> Result<(), DbError> {
    let id = item.id.as_str();
    if let Some(title) = &set.title {
        let locked: Vec<String> = sqlx::query_scalar(
            "SELECT field FROM item_fields WHERE item_id = $1 AND is_locked <> 0",
        )
        .bind(id)
        .fetch_all(&mut **tx)
        .await?;
        let is_locked = |f: ItemField| locked.iter().any(|l| l == f.as_str());
        // The sort title follows, unless someone set it apart from the title: locked while the
        // title wasn't.
        let sort_follows = !is_locked(ItemField::SortTitle) || is_locked(ItemField::Title);
        write_field(tx, id, ItemField::Title, FieldValue::Text(Some(title)), now).await?;
        mark_field(tx, id, ItemField::Title, FieldSource::Manual, true, now).await?;
        if sort_follows {
            let sort = sort_title_of(title);
            write_field(
                tx,
                id,
                ItemField::SortTitle,
                FieldValue::Text(Some(&sort)),
                now,
            )
            .await?;
            mark_field(tx, id, ItemField::SortTitle, FieldSource::Manual, true, now).await?;
        }
    }
    if let Some(year) = set.year {
        write_field(tx, id, ItemField::Year, FieldValue::Number(Some(year)), now).await?;
        mark_field(tx, id, ItemField::Year, FieldSource::Manual, true, now).await?;
    }
    let kind = ItemKind::from_stored(&item.kind).unwrap_or(ItemKind::Movie);
    for (provider, value) in &set.external_ids {
        sqlx::query(
            "INSERT INTO item_external_ids (item_id, provider, value, is_locked)
             VALUES ($1, $2, $3, 1)
             ON CONFLICT (item_id, provider) DO UPDATE SET value = excluded.value, is_locked = 1",
        )
        .bind(id)
        .bind(provider.as_str())
        .bind(value.as_str())
        .execute(&mut **tx)
        .await?;
        sqlx::query(
            "INSERT INTO item_keys (library_id, match_key, item_id) VALUES ($1, $2, $3)
             ON CONFLICT (library_id, match_key) DO UPDATE SET item_id = excluded.item_id",
        )
        .bind(item.library_id.as_str())
        .bind(full_key(
            kind,
            item.parent_id.as_deref(),
            &format!("id:{provider}:{value}"),
        ))
        .bind(id)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// Marks an item as matched by a person, sure.
async fn mark_manual(
    tx: &mut Transaction<'static, Any>,
    id: &str,
    now: i64,
) -> Result<(), DbError> {
    sqlx::query(
        "UPDATE items SET match_source = $1, match_confidence_pct = 100, updated_at_ms = $2
         WHERE id = $3",
    )
    .bind(FieldSource::Manual.as_str())
    .bind(now)
    .bind(id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn move_files(
    tx: &mut Transaction<'static, Any>,
    files: &[(String, String)],
    from: &str,
    to: &str,
    moved: &mut Vec<MovedFile>,
) -> Result<(), DbError> {
    for (file_id, relative_path) in files {
        sqlx::query("UPDATE media_files SET item_id = $1, match_signature = NULL WHERE id = $2")
            .bind(to)
            .bind(file_id.as_str())
            .execute(&mut **tx)
            .await?;
        moved.push(MovedFile {
            file_id: file_id.clone(),
            relative_path: relative_path.clone(),
            from_item_id: from.to_string(),
            to_item_id: to.to_string(),
        });
    }
    Ok(())
}

impl Db {
    /// Fixes an item's match, or with `apply` false, works out what that would do and changes
    /// nothing. See the module's notes for the rules. Whether the caller may reach the item and the
    /// target is the caller's to check first.
    pub async fn fix_match(
        &self,
        item_id: &str,
        fix: &FixMatch,
        apply: bool,
    ) -> Result<FixMatchOutcome, FixMatchError> {
        let mut tx = self.pool.begin().await?;
        // The first statement writes, so SQLite takes its write lock up front (see files.rs).
        sqlx::query("UPDATE items SET updated_at_ms = updated_at_ms WHERE id = $1")
            .bind(item_id)
            .execute(&mut *tx)
            .await?;
        let source = item_in(&mut tx, item_id)
            .await?
            .ok_or(FixMatchError::ItemNotFound)?;
        let now = now_ms();
        // Each touched item, in order, with how it looked before.
        let mut touched: Vec<(String, Option<ItemSnapshot>)> =
            vec![(source.id.clone(), snapshot(&mut tx, &source.id).await?)];
        let mut moved = Vec::new();
        let mut created: Option<String> = None;
        let mut read = false;
        let receiver = match &fix.action {
            FixAction::Edit => source.clone(),
            FixAction::Split { file_ids, history } => {
                let own = own_files(&mut tx, &source.id).await?;
                check_files(&mut tx, file_ids, &own).await?;
                if file_ids.len() >= own.len() {
                    return Err(FixMatchError::SplitsEverything);
                }
                let leaving: Vec<(String, String)> = own
                    .into_iter()
                    .filter(|(id, _)| file_ids.contains(id) == (*history == HistoryChoice::Stays))
                    .collect();
                let new = new_id("itm");
                copy_item(&mut tx, &source.id, &new, now).await?;
                move_files(&mut tx, &leaving, &source.id, &new, &mut moved).await?;
                read_again(&mut tx, &source.id).await?;
                read_again(&mut tx, &new).await?;
                touched.push((new.clone(), None));
                created = Some(new.clone());
                read = true;
                let receiver = match history {
                    HistoryChoice::Stays => new,
                    HistoryChoice::Moves => source.id.clone(),
                };
                item_in(&mut tx, &receiver)
                    .await?
                    .ok_or(FixMatchError::ItemNotFound)?
            }
            FixAction::Move {
                file_ids,
                target_id,
            } => {
                let target = item_in(&mut tx, target_id)
                    .await?
                    .ok_or(FixMatchError::TargetNotFound)?;
                if target.id == source.id {
                    return Err(FixMatchError::TargetUnfit("it's the same item"));
                }
                if target.library_id != source.library_id {
                    return Err(FixMatchError::TargetUnfit("it's in another library"));
                }
                if target.kind != source.kind {
                    return Err(FixMatchError::TargetUnfit("it's another kind of item"));
                }
                let own = own_files(&mut tx, &source.id).await?;
                check_files(&mut tx, file_ids, &own).await?;
                let (leaving, staying): (Vec<_>, Vec<_>) =
                    own.into_iter().partition(|(id, _)| file_ids.contains(id));
                if staying.is_empty() {
                    let profiles = history_profiles(&mut tx, &source.id).await?;
                    if profiles > 0 {
                        return Err(FixMatchError::HistoryWouldBeHidden { profiles });
                    }
                }
                touched.push((target.id.clone(), snapshot(&mut tx, &target.id).await?));
                lock_identity(&mut tx, &target, now).await?;
                move_files(&mut tx, &leaving, &source.id, &target.id, &mut moved).await?;
                if staying.is_empty() {
                    remove_if_empty(&mut tx, &source.id).await?;
                } else {
                    read_again(&mut tx, &source.id).await?;
                }
                mark_manual(&mut tx, &target.id, now).await?;
                read = true;
                target
            }
        };
        if !fix.set.is_empty() {
            apply_hand_set(&mut tx, &receiver, &fix.set, now).await?;
            mark_manual(&mut tx, &receiver.id, now).await?;
        }
        let mut items = Vec::with_capacity(touched.len());
        for (id, before) in touched {
            let exists = item_in(&mut tx, &id).await?;
            if exists.is_some() {
                refresh_search_doc(&mut tx, &id, self.sqlite).await?;
            }
            let after = snapshot(&mut tx, &id).await?;
            let outcome = match (&created, &after) {
                (Some(new), _) if *new == id => ItemOutcome::Created,
                (_, None) => ItemOutcome::Removed,
                _ => ItemOutcome::Updated,
            };
            let (kind, parent_id) = match exists {
                Some(row) => (row.kind, row.parent_id),
                None => (source.kind.clone(), source.parent_id.clone()),
            };
            items.push(FixedItem {
                id,
                outcome,
                kind,
                parent_id,
                before,
                after,
            });
        }
        let outcome = FixMatchOutcome {
            library_id: source.library_id.clone(),
            items,
            moved_files: moved,
            read_again: read,
        };
        if apply {
            tx.commit().await?;
        } else {
            tx.rollback().await?;
        }
        Ok(outcome)
    }

    /// Items that might be the right one for `item`, or for one of its files: others of the same
    /// kind in the same library that have one of the IDs, or whose titles fit the words, best first.
    /// At most `limit`. Only items the filter lets the caller reach. A season has none: seasons
    /// are placed by number.
    pub async fn match_candidates(
        &self,
        item: &ItemRow,
        search: &CandidateSearch,
        filter: ContentFilter<'_>,
        limit: usize,
    ) -> Result<Vec<MatchCandidate>, DbError> {
        let kind = match ItemKind::from_stored(&item.kind) {
            Some(ItemKind::Movie) => SearchKind::Movie,
            Some(ItemKind::Show) => SearchKind::Show,
            Some(ItemKind::Episode) => SearchKind::Episode,
            Some(ItemKind::Season) | None => return Ok(Vec::new()),
        };
        let mut found: BTreeMap<String, MatchCandidate> = BTreeMap::new();
        for (provider, value) in &search.external_ids {
            let ids: Vec<String> = sqlx::query_scalar(
                "SELECT i.id FROM items i JOIN item_external_ids e ON e.item_id = i.id
                 WHERE i.library_id = $1 AND i.kind = $2 AND i.id <> $3
                   AND e.provider = $4 AND e.value = $5
                 ORDER BY i.id ASC LIMIT 50",
            )
            .bind(item.library_id.as_str())
            .bind(item.kind.as_str())
            .bind(item.id.as_str())
            .bind(provider.as_str())
            .bind(value.as_str())
            .fetch_all(&self.pool)
            .await?;
            for id in ids {
                // The filter decides, in SQL, as everywhere else.
                if let Some(row) = self.item_filtered(&id, filter).await? {
                    found.entry(id).or_insert_with(|| candidate(row)).same_id = true;
                }
            }
        }
        if let Some(words) = &search.words {
            for row in self.search_items(words, kind, filter).await? {
                if row.library_id != item.library_id || row.id == item.id {
                    continue;
                }
                let score = score_item(words, &row);
                found
                    .entry(row.id.clone())
                    .or_insert_with(|| candidate(row))
                    .title_score = score;
            }
        }
        let mut list: Vec<MatchCandidate> = found.into_values().collect();
        for c in &mut list {
            c.same_year = search.year.is_some() && c.item.year == search.year;
        }
        list.sort_by(|a, b| {
            b.same_id
                .cmp(&a.same_id)
                .then_with(|| b.title_score.total_cmp(&a.title_score))
                .then_with(|| b.same_year.cmp(&a.same_year))
                .then_with(|| a.item.sort_title.cmp(&b.item.sort_title))
                .then_with(|| a.item.id.cmp(&b.item.id))
        });
        list.truncate(limit);
        let ids: Vec<&str> = list.iter().map(|c| c.item.id.as_str()).collect();
        let counts = self.file_counts(&ids).await?;
        for c in &mut list {
            c.file_count = counts.get(&c.item.id).copied().unwrap_or(0);
        }
        Ok(list)
    }

    async fn file_counts(&self, ids: &[&str]) -> Result<HashMap<String, i64>, DbError> {
        let mut out = HashMap::new();
        for id in ids {
            let count: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM media_files WHERE item_id = $1")
                    .bind(*id)
                    .fetch_one(&self.pool)
                    .await?;
            out.insert((*id).to_string(), count);
        }
        Ok(out)
    }
}

fn candidate(item: ItemRow) -> MatchCandidate {
    MatchCandidate {
        item,
        same_id: false,
        title_score: 0.0,
        same_year: false,
        file_count: 0,
    }
}
