//! Items: films, shows, seasons and episodes, and which files hold them (SRV-045, SRV-050).
//!
//! Matching itself lives in `mp-metadata`, which reads the files. This module stores what it
//! found, under two rules. A file keeps the item it has, so a moved or renamed file keeps its item
//! and everything keyed by the item (SRV-043). And a field only changes when it isn't locked and
//! the new value comes from a source at least as strong as the one it has (SRV-054).

use std::collections::HashMap;

use sqlx::any::AnyArguments;
use sqlx::query::QueryAs;
use sqlx::{Any, Transaction};

use crate::files::{FILE_ROW_COLUMNS, FileRow, StreamRow, prefixed};
use crate::libraries::{ContentFilter, LibraryFilter};
use crate::search::refresh_search_doc;
use crate::{Db, DbError, new_id, now_ms};

/// The rating ceiling as SQL (SRV-036, SRV-291). This is the one place the rule is written: every
/// query that returns, counts or plays an item or a file under a ceiling uses [`item_allowed`] or
/// [`file_allowed`], so no route can apply a different one.
///
/// An item, alone, fits a ceiling of `$n` when all of these hold:
///
/// - Its age is known and fits: its own rating, or else its season's, or else its show's.
/// - Its parent fits by the same rule, and so does its grandparent. So an episode is never seen
///   when its season or show isn't, even when the episode's own rating is lower: its title, its
///   show's ID and its search words would say the show is there. A show with no known rating
///   hides its episodes, whatever their own ratings (unknown isn't suitable for everyone).
///
/// It fits, in full, when it fits alone and so does every episode it shares a file with
/// (`S01E03-E04`): playing the file plays them all, so they're seen together or not at all.
fn item_fits_alone(item: &str, param: &str, tag: &str) -> String {
    format!(
        "EXISTS (SELECT 1 FROM items {tag}i
             LEFT JOIN items {tag}p ON {tag}p.id = {tag}i.parent_id
             LEFT JOIN items {tag}g ON {tag}g.id = {tag}p.parent_id
             WHERE {tag}i.id = {item}
               AND COALESCE({tag}i.rating_min_age, {tag}p.rating_min_age, {tag}g.rating_min_age) <= {param}
               AND ({tag}p.id IS NULL OR COALESCE({tag}p.rating_min_age, {tag}g.rating_min_age) <= {param})
               AND ({tag}g.id IS NULL OR {tag}g.rating_min_age <= {param}))"
    )
}

/// SQL that's true when item `{item}` fits the ceiling in parameter `{param}`, as
/// [`item_fits_alone`] explains: it, its parents, and every episode it shares a file with.
pub(crate) fn item_allowed(item: &str, param: &str) -> String {
    format!(
        "({alone} AND NOT EXISTS (SELECT 1 FROM file_episodes ca
             JOIN file_episodes cb ON cb.file_id = ca.file_id
             WHERE ca.item_id = {item} AND NOT {sibling}))",
        alone = item_fits_alone(item, param, "ra"),
        sibling = item_fits_alone("cb.item_id", param, "rb"),
    )
}

/// SQL that's true when file `{file}`, whose item is `{item}`, fits the ceiling in `{param}`: it
/// has an item, that item fits ([`item_allowed`]), and so does every episode the file holds. A
/// file with no item never fits a ceiling.
pub(crate) fn file_allowed(file: &str, item: &str, param: &str) -> String {
    format!(
        "({item} IS NOT NULL AND {allowed} AND NOT EXISTS (SELECT 1 FROM file_episodes cf
             WHERE cf.file_id = {file} AND NOT {held}))",
        allowed = item_allowed(item, param),
        held = item_fits_alone("cf.item_id", param, "rf"),
    )
}

/// A [`ContentFilter`] as SQL, for a query whose item is aliased `i`: the joins to add after the
/// `FROM`, the conditions to add to the `WHERE`, and the values to bind, in that order.
pub(crate) struct FilterSql {
    pub joins: String,
    pub clauses: String,
    profile: Option<String>,
    age: Option<i64>,
}

impl FilterSql {
    /// Builds it, numbering parameters from `next` and moving `next` on. `None` when the filter
    /// lets nothing through, so the caller can answer with nothing without asking the database.
    pub fn new(filter: ContentFilter<'_>, next: &mut usize) -> Option<Self> {
        let profile = match filter.libraries {
            LibraryFilter::Nothing => return None,
            LibraryFilter::All => None,
            LibraryFilter::GrantedTo(profile_id) => Some(profile_id.to_string()),
        };
        let (mut joins, mut clauses) = (String::new(), String::new());
        if profile.is_some() {
            joins.push_str(" JOIN profile_library_access a ON a.library_id = i.library_id");
            clauses.push_str(&format!(" AND a.profile_id = ${next}"));
            *next += 1;
        }
        if filter.max_age.is_some() {
            clauses.push_str(&format!(
                " AND {}",
                item_allowed("i.id", &format!("${next}"))
            ));
            *next += 1;
        }
        Some(Self {
            joins,
            clauses,
            profile,
            age: filter.max_age,
        })
    }

    /// Binds the values, in the order [`FilterSql::new`] numbered them.
    pub fn bind<'q, O>(
        &self,
        mut query: QueryAs<'q, Any, O, AnyArguments>,
    ) -> QueryAs<'q, Any, O, AnyArguments> {
        if let Some(profile) = &self.profile {
            query = query.bind(profile.clone());
        }
        if let Some(age) = self.age {
            query = query.bind(age);
        }
        query
    }
}

/// What an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemKind {
    /// A film.
    Movie,
    /// A series.
    Show,
    /// One season of a series.
    Season,
    /// One episode, in a season.
    Episode,
}

impl ItemKind {
    /// The stored form, the same as the API's.
    pub fn as_str(self) -> &'static str {
        match self {
            ItemKind::Movie => "movie",
            ItemKind::Show => "show",
            ItemKind::Season => "season",
            ItemKind::Episode => "episode",
        }
    }

    /// Reads the stored form.
    pub fn from_stored(text: &str) -> Option<Self> {
        Some(match text {
            "movie" => ItemKind::Movie,
            "show" => ItemKind::Show,
            "season" => ItemKind::Season,
            "episode" => ItemKind::Episode,
            _ => return None,
        })
    }
}

/// Where a value came from, weakest first. A scan only replaces a value with one from a source at
/// least as strong (plan 01 section 5.4: locks, then NFO, then tags, then the name).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FieldSource {
    /// Read from the file or folder name.
    Filename,
    /// Read from tags inside the file.
    Tags,
    /// Read from an NFO file beside it.
    Nfo,
    /// Set by a person. Always locked.
    Manual,
}

impl FieldSource {
    /// The stored form.
    pub fn as_str(self) -> &'static str {
        match self {
            FieldSource::Filename => "filename",
            FieldSource::Tags => "tags",
            FieldSource::Nfo => "nfo",
            FieldSource::Manual => "manual",
        }
    }

    /// Reads the stored form. Anything unknown counts as the weakest, so a newer server's value
    /// can be replaced rather than stuck.
    pub fn from_stored(text: &str) -> Self {
        match text {
            "tags" => FieldSource::Tags,
            "nfo" => FieldSource::Nfo,
            "manual" => FieldSource::Manual,
            _ => FieldSource::Filename,
        }
    }
}

/// The fields a scan fills and a person can lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemField {
    /// The display title.
    Title,
    /// The title to sort by.
    SortTitle,
    /// The title in its own language.
    OriginalTitle,
    /// The year it came out.
    Year,
    /// The summary.
    Overview,
    /// The content rating and the age it stands for, together.
    ContentRating,
}

impl ItemField {
    /// Every field, in a fixed order.
    pub const ALL: [ItemField; 6] = [
        ItemField::Title,
        ItemField::SortTitle,
        ItemField::OriginalTitle,
        ItemField::Year,
        ItemField::Overview,
        ItemField::ContentRating,
    ];

    /// The stored form, the same as the API's.
    pub fn as_str(self) -> &'static str {
        match self {
            ItemField::Title => "title",
            ItemField::SortTitle => "sort_title",
            ItemField::OriginalTitle => "original_title",
            ItemField::Year => "year",
            ItemField::Overview => "overview",
            ItemField::ContentRating => "content_rating",
        }
    }

    /// Reads the stored form.
    pub fn from_stored(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.as_str() == text)
    }
}

/// A value and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct Sourced<T> {
    pub value: T,
    pub source: FieldSource,
}

impl<T> Sourced<T> {
    /// A value from `source`.
    pub fn new(value: T, source: FieldSource) -> Self {
        Self { value, source }
    }
}

/// A content rating as found, and the youngest age it allows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentRating {
    /// As found, tidied, such as `PG-13` or `gb:15`.
    pub text: String,
    /// The youngest age it allows, 0 to 21. `None` when the rating isn't one the server knows,
    /// such as "Not Rated".
    pub min_age: Option<i64>,
}

/// What matching found for one item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemFacts {
    /// Keys to find the item by, strongest first: IDs, then title and year. For a season or an
    /// episode they are within its parent, so `s1` is season 1 of whichever show it's in. Never
    /// empty. A title key (`t:…`) after the first is the name's own reading: it finds only an item
    /// whose title and year no NFO file, tags or person set. No key finds an item that has another
    /// ID than `external_ids` in the same catalogue: same title and year, two films.
    pub keys: Vec<String>,
    /// IDs in other catalogues, as `(provider, value)`, such as `("tmdb", "123")`.
    pub external_ids: Vec<(String, String)>,
    /// The display title. Always known, if only from the name.
    pub title: Sourced<String>,
    #[allow(missing_docs)]
    pub sort_title: Option<Sourced<String>>,
    #[allow(missing_docs)]
    pub original_title: Option<Sourced<String>>,
    #[allow(missing_docs)]
    pub year: Option<Sourced<i64>>,
    #[allow(missing_docs)]
    pub overview: Option<Sourced<String>>,
    #[allow(missing_docs)]
    pub content_rating: Option<Sourced<ContentRating>>,
    /// For a season or an episode.
    pub season_number: Option<i64>,
    /// For an episode.
    pub episode_number: Option<i64>,
    /// For an episode: the day it first aired, as `YYYY-MM-DD`. A daily show's episodes have this
    /// and no numbers, unless an NFO file or tags give them.
    pub air_date: Option<String>,
    /// The strongest source that told us which item this is.
    pub match_source: FieldSource,
    /// How sure matching is, 0 to 100. Low ones are for the review queue (SRV-058).
    pub confidence_pct: i64,
}

/// Which items a file belongs to.
// One is built per file matched and handed straight to the database, so the size of the episode
// variant costs nothing worth a box.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchTarget {
    /// A film.
    Movie(ItemFacts),
    /// An episode, in a season, in a show.
    Episode {
        #[allow(missing_docs)]
        show: ItemFacts,
        #[allow(missing_docs)]
        season: ItemFacts,
        #[allow(missing_docs)]
        episode: ItemFacts,
        /// The other episodes the same file holds, after `episode`, in order, such as episode 2
        /// for `S01E01-E02`. Empty for a file that holds one. Each becomes an item of its own in
        /// the same season, and reaches the file through `file_episodes`; the file's own item,
        /// where its playback starts, is `episode`.
        also: Vec<ItemFacts>,
    },
}

/// One file's match, ready to store.
#[derive(Debug, Clone)]
pub struct FileMatch {
    #[allow(missing_docs)]
    pub file_id: String,
    #[allow(missing_docs)]
    pub library_id: String,
    /// What the match read: the sidecar files and their sizes and times. A rescan that finds the
    /// same signature, on a file that didn't change, doesn't match again.
    pub signature: String,
    /// Such as `Director's Cut`.
    pub edition: Option<String>,
    #[allow(missing_docs)]
    pub target: MatchTarget,
}

/// One item a stored match touched, for the event channel (SRV-022).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchedItem {
    /// The item.
    pub id: String,
    /// What it is.
    pub kind: ItemKind,
    /// Its show or season, if it has one.
    pub parent_id: Option<String>,
    /// This match made it.
    pub created: bool,
}

/// One row of the `items` table.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct ItemRow {
    pub id: String,
    pub library_id: String,
    pub kind: String,
    pub parent_id: Option<String>,
    pub title: String,
    pub sort_title: String,
    pub original_title: Option<String>,
    pub year: Option<i64>,
    pub overview: Option<String>,
    pub season_number: Option<i64>,
    pub episode_number: Option<i64>,
    pub content_rating: Option<String>,
    /// The youngest age the rating allows. A profile whose `rating_ceiling_age` is at least this
    /// may see it.
    pub rating_min_age: Option<i64>,
    pub match_source: String,
    pub match_confidence_pct: i64,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    /// For an episode, the day it first aired, `YYYY-MM-DD`.
    pub air_date: Option<String>,
    /// For an episode held in a file with others, the first and last episode numbers the file
    /// holds.
    pub file_episode_first: Option<i64>,
    #[allow(missing_docs)]
    pub file_episode_last: Option<i64>,
}

pub(crate) const ITEM_COLUMNS: &str = "id, library_id, kind, parent_id, title, sort_title, original_title, \
     year, overview, season_number, episode_number, content_rating, rating_min_age, \
     match_source, match_confidence_pct, created_at_ms, updated_at_ms, air_date, \
     file_episode_first, file_episode_last";

/// Where one field's value came from, and whether it's locked.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct ItemFieldRow {
    pub field: String,
    pub source: String,
    pub is_locked: i64,
}

/// One external ID of an item.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct ExternalIdRow {
    pub provider: String,
    pub value: String,
    /// A person set it, or kept it when moving a file here (SRV-055). No scan changes it.
    pub is_locked: i64,
}

/// A person's change to one field. It locks the field, so no scan changes it again.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum ItemEdit {
    Title(String),
    SortTitle(String),
    OriginalTitle(Option<String>),
    Year(Option<i64>),
    Overview(Option<String>),
    ContentRating(Option<ContentRating>),
}

impl ItemEdit {
    fn field(&self) -> ItemField {
        match self {
            ItemEdit::Title(_) => ItemField::Title,
            ItemEdit::SortTitle(_) => ItemField::SortTitle,
            ItemEdit::OriginalTitle(_) => ItemField::OriginalTitle,
            ItemEdit::Year(_) => ItemField::Year,
            ItemEdit::Overview(_) => ItemField::Overview,
            ItemEdit::ContentRating(_) => ItemField::ContentRating,
        }
    }
}

/// The rating that applies to a file: its item's own, or else its season's or show's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRating {
    /// The item the file belongs to. `None` for a file not matched to any.
    pub item_id: Option<String>,
    /// The youngest age allowed. `None` when no rating is known, which isn't the same as
    /// "suitable for all": a profile with a ceiling can't reach it (SRV-291).
    pub min_age: Option<i64>,
}

/// A field's stored state, as the merge rule needs it.
#[derive(Clone, Copy)]
struct FieldState {
    source: FieldSource,
    is_locked: bool,
}

/// A value of any field, as one write takes it.
pub(crate) enum FieldValue<'a> {
    Text(Option<&'a str>),
    Number(Option<i64>),
    Rating(Option<&'a ContentRating>),
}

pub(crate) fn full_key(kind: ItemKind, parent: Option<&str>, key: &str) -> String {
    format!("{}|{}|{key}", kind.as_str(), parent.unwrap_or(""))
}

/// A title-and-year key, as matching writes it (`t:<title>:<year>`), not an ID or a number.
fn is_title_key(key: &str) -> bool {
    key.starts_with("t:")
}

/// Whether an item's title or year came from something stronger than a file name: an NFO file,
/// tags, or a person (a lock).
async fn is_named_beyond_a_name(
    tx: &mut Transaction<'static, Any>,
    item_id: &str,
) -> Result<bool, DbError> {
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM item_fields
         WHERE item_id = $1 AND field IN ($2, $3) AND (source <> $4 OR is_locked <> 0)",
    )
    .bind(item_id)
    .bind(ItemField::Title.as_str())
    .bind(ItemField::Year.as_str())
    .bind(FieldSource::Filename.as_str())
    .fetch_one(&mut **tx)
    .await?;
    Ok(count > 0)
}

/// Whether an item already has an ID, in one of these catalogues, other than the one given here:
/// a sign the two are different films that share a title and year. The item's IDs are counted
/// whatever stored them (an NFO file, a name, later a person), so a file never joins an item named
/// apart by an ID.
async fn has_other_id(
    tx: &mut Transaction<'static, Any>,
    item_id: &str,
    ids: &[(String, String)],
) -> Result<bool, DbError> {
    for (provider, value) in ids {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM item_external_ids
             WHERE item_id = $1 AND provider = $2 AND value <> $3",
        )
        .bind(item_id)
        .bind(provider.as_str())
        .bind(value.as_str())
        .fetch_one(&mut **tx)
        .await?;
        if count > 0 {
            return Ok(true);
        }
    }
    Ok(false)
}

impl Db {
    /// Stores one file's match in one transaction, and returns the item the file now belongs to.
    ///
    /// A file that already belongs to an item keeps it, so a move or a rename can't lose what's
    /// keyed by the item. Its item's fields are brought up to date. A file with no item joins the
    /// first item any of its keys names, or a new one.
    pub async fn apply_file_match(&self, found: &FileMatch) -> Result<String, DbError> {
        let items = self.apply_file_match_items(found).await?;
        Ok(items[0].id.clone())
    }

    /// [`Db::apply_file_match`], returning every item it touched, the file's own first, then its
    /// season and show. Each says whether this match made it.
    pub async fn apply_file_match_items(
        &self,
        found: &FileMatch,
    ) -> Result<Vec<MatchedItem>, DbError> {
        let mut tx = self.pool.begin().await?;
        // The first statement writes, so SQLite takes its write lock up front (see files.rs).
        sqlx::query("UPDATE media_files SET match_signature = $1, edition = $2 WHERE id = $3")
            .bind(found.signature.as_str())
            .bind(found.edition.as_deref())
            .bind(found.file_id.as_str())
            .execute(&mut *tx)
            .await?;
        let current: Option<String> =
            sqlx::query_scalar("SELECT item_id FROM media_files WHERE id = $1")
                .bind(found.file_id.as_str())
                .fetch_optional(&mut *tx)
                .await?
                .flatten();
        let library = found.library_id.as_str();
        // Each item with its facts, kind, parent, and whether this match made it.
        let chain: Vec<(String, &ItemFacts, ItemKind, Option<String>, bool)> = match &found.target {
            MatchTarget::Movie(facts) => {
                let kept = match current.as_deref() {
                    Some(id) => kept_chain(&mut tx, id, &[ItemKind::Movie]).await?,
                    None => None,
                };
                let (id, created) = match kept {
                    Some(mut ids) => (ids.remove(0), false),
                    None => {
                        let reuse = retired_id(&mut tx, &found.file_id, ItemKind::Movie).await?;
                        resolve(&mut tx, library, ItemKind::Movie, None, facts, reuse).await?
                    }
                };
                vec![(id, facts, ItemKind::Movie, None, created)]
            }
            MatchTarget::Episode {
                show,
                season,
                episode,
                also,
            } => {
                let kinds = [ItemKind::Episode, ItemKind::Season, ItemKind::Show];
                let kept = match current.as_deref() {
                    Some(id) => kept_chain(&mut tx, id, &kinds).await?,
                    None => None,
                };
                let (episode_id, season_id, show_id, made) = match kept {
                    Some(ids) => (ids[0].clone(), ids[1].clone(), ids[2].clone(), [false; 3]),
                    None => {
                        let (show_id, show_made) =
                            resolve(&mut tx, library, ItemKind::Show, None, show, None).await?;
                        let (season_id, season_made) = resolve(
                            &mut tx,
                            library,
                            ItemKind::Season,
                            Some(&show_id),
                            season,
                            None,
                        )
                        .await?;
                        let reuse = retired_id(&mut tx, &found.file_id, ItemKind::Episode).await?;
                        let (episode_id, created) = resolve(
                            &mut tx,
                            library,
                            ItemKind::Episode,
                            Some(&season_id),
                            episode,
                            reuse,
                        )
                        .await?;
                        // A new episode makes its season and show recently added again.
                        if created {
                            sqlx::query(
                                "UPDATE items SET added_at_ms = $1 WHERE id = $2 OR id = $3",
                            )
                            .bind(now_ms())
                            .bind(season_id.as_str())
                            .bind(show_id.as_str())
                            .execute(&mut *tx)
                            .await?;
                        }
                        (
                            episode_id,
                            season_id,
                            show_id,
                            [created, season_made, show_made],
                        )
                    }
                };
                let mut chain = vec![
                    (
                        episode_id,
                        episode,
                        ItemKind::Episode,
                        Some(season_id.clone()),
                        made[0],
                    ),
                    (
                        season_id.clone(),
                        season,
                        ItemKind::Season,
                        Some(show_id.clone()),
                        made[1],
                    ),
                    (show_id.clone(), show, ItemKind::Show, None, made[2]),
                ];
                // The other episodes in the same file, each an item in the same season.
                for facts in also {
                    let (id, created) = resolve(
                        &mut tx,
                        library,
                        ItemKind::Episode,
                        Some(&season_id),
                        facts,
                        None,
                    )
                    .await?;
                    if created {
                        sqlx::query("UPDATE items SET added_at_ms = $1 WHERE id = $2 OR id = $3")
                            .bind(now_ms())
                            .bind(season_id.as_str())
                            .bind(show_id.as_str())
                            .execute(&mut *tx)
                            .await?;
                    }
                    chain.push((
                        id,
                        facts,
                        ItemKind::Episode,
                        Some(season_id.clone()),
                        created,
                    ));
                }
                chain
            }
        };
        let now = now_ms();
        for (item_id, facts, kind, parent, _) in &chain {
            // Every key this file gave now finds the item, so the next version of it joins.
            for key in &facts.keys {
                sqlx::query(
                    "INSERT INTO item_keys (library_id, match_key, item_id) VALUES ($1, $2, $3)
                     ON CONFLICT (library_id, match_key) DO NOTHING",
                )
                .bind(library)
                .bind(full_key(*kind, parent.as_deref(), key))
                .bind(item_id.as_str())
                .execute(&mut *tx)
                .await?;
            }
            update_fields(&mut tx, item_id, *kind, facts, now).await?;
            refresh_search_doc(&mut tx, item_id, self.sqlite).await?;
        }
        let leaf = chain[0].0.clone();
        sqlx::query("UPDATE media_files SET item_id = $1 WHERE id = $2")
            .bind(leaf.as_str())
            .bind(found.file_id.as_str())
            .execute(&mut *tx)
            .await?;
        // A file that left its item, because the library's type now reads it as another kind, leaves
        // nothing empty behind.
        let left = current.filter(|old| *old != leaf);
        // Which episodes the file holds, when it holds more than one: its own, then the others.
        let held: Vec<&str> = match &found.target {
            MatchTarget::Episode { also, .. } if !also.is_empty() => std::iter::once(leaf.as_str())
                .chain(chain[3..].iter().map(|c| c.0.as_str()))
                .collect(),
            _ => Vec::new(),
        };
        link_file_episodes(&mut tx, &found.file_id, &leaf, &held).await?;
        if let Some(old) = left {
            remove_if_empty(&mut tx, &old).await?;
        }
        tx.commit().await?;
        Ok(chain
            .into_iter()
            .map(|(id, _, kind, parent_id, created)| MatchedItem {
                id,
                kind,
                parent_id,
                created,
            })
            .collect())
    }

    /// Records that a file was looked at and belongs to no item, such as a trailer, so a rescan
    /// doesn't look again until something changes.
    pub async fn set_match_signature(&self, file_id: &str, signature: &str) -> Result<(), DbError> {
        sqlx::query("UPDATE media_files SET match_signature = $1 WHERE id = $2")
            .bind(signature)
            .bind(file_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// One item by ID.
    pub async fn item(&self, id: &str) -> Result<Option<ItemRow>, DbError> {
        Ok(sqlx::query_as::<_, ItemRow>(sqlx::AssertSqlSafe(format!(
            "SELECT {ITEM_COLUMNS} FROM items WHERE id = $1"
        )))
        .bind(id)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// One item by ID, if the filter lets this caller reach it: its library, and its rating under
    /// a ceiling (see [`ContentFilter::max_age`]). An item that doesn't exist and one the caller
    /// can't reach come out the same, in SQL.
    pub async fn item_filtered(
        &self,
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
            .fetch_optional(&self.pool)
            .await?)
    }

    /// One page of a library's items in ID order, starting after `after`. With no parent, the
    /// top level: films and shows. With a parent, its seasons or episodes.
    pub async fn items_page(
        &self,
        library_id: &str,
        parent_id: Option<&str>,
        after: Option<&str>,
        limit: i64,
    ) -> Result<Vec<ItemRow>, DbError> {
        self.items_page_rated(library_id, parent_id, after, limit, None)
            .await
    }

    /// The same, keeping only items a profile with this ceiling may see (see
    /// [`ContentFilter::max_age`]). The ceiling is in the SQL, so a page is full and its cursor is
    /// the last item shown. Whether the parent itself may be seen is the caller's to check.
    pub async fn items_page_rated(
        &self,
        library_id: &str,
        parent_id: Option<&str>,
        after: Option<&str>,
        limit: i64,
        max_age: Option<i64>,
    ) -> Result<Vec<ItemRow>, DbError> {
        let columns = prefixed(ITEM_COLUMNS, "i");
        let mut sql = format!("SELECT {columns} FROM items i");
        sql.push_str(" WHERE i.library_id = $1 AND i.id > $2");
        let mut next = 3;
        match parent_id {
            None => sql.push_str(" AND i.parent_id IS NULL"),
            Some(_) => {
                sql.push_str(&format!(" AND i.parent_id = ${next}"));
                next += 1;
            }
        }
        if max_age.is_some() {
            sql.push_str(&format!(
                " AND {}",
                item_allowed("i.id", &format!("${next}"))
            ));
            next += 1;
        }
        sql.push_str(&format!(" ORDER BY i.id ASC LIMIT ${next}"));
        let mut query = sqlx::query_as::<_, ItemRow>(sqlx::AssertSqlSafe(sql))
            .bind(library_id)
            .bind(after.unwrap_or(""));
        if let Some(parent) = parent_id {
            query = query.bind(parent);
        }
        if let Some(age) = max_age {
            query = query.bind(age);
        }
        Ok(query.bind(limit).fetch_all(&self.pool).await?)
    }

    /// How many items a library has, of every kind.
    pub async fn library_item_count(&self, library_id: &str) -> Result<i64, DbError> {
        Ok(
            sqlx::query_scalar("SELECT COUNT(*) FROM items WHERE library_id = $1")
                .bind(library_id)
                .fetch_one(&self.pool)
                .await?,
        )
    }

    /// The files that hold an item, its versions, in ID order. At most `limit`. An episode held in
    /// a file with others has that file too, though the file's own item is the first of them.
    pub async fn item_files(&self, item_id: &str, limit: i64) -> Result<Vec<FileRow>, DbError> {
        self.item_files_rated(item_id, limit, None).await
    }

    /// The same, keeping only files a profile with this ceiling may play (see
    /// [`ContentFilter::max_age`]), so an item's detail never names a file the caller can't reach.
    pub async fn item_files_rated(
        &self,
        item_id: &str,
        limit: i64,
        max_age: Option<i64>,
    ) -> Result<Vec<FileRow>, DbError> {
        let columns = prefixed(FILE_ROW_COLUMNS, "f");
        let mut sql = format!(
            "SELECT {columns} FROM media_files f
             WHERE (f.item_id = $1 OR f.id IN (SELECT file_id FROM file_episodes WHERE item_id = $2))"
        );
        let mut next = 3;
        if max_age.is_some() {
            sql.push_str(&format!(
                " AND {}",
                file_allowed("f.id", "f.item_id", &format!("${next}"))
            ));
            next += 1;
        }
        sql.push_str(&format!(" ORDER BY f.id ASC LIMIT ${next}"));
        let mut query = sqlx::query_as::<_, FileRow>(sqlx::AssertSqlSafe(sql))
            .bind(item_id)
            .bind(item_id);
        if let Some(age) = max_age {
            query = query.bind(age);
        }
        Ok(query.bind(limit).fetch_all(&self.pool).await?)
    }

    /// The tracks of every file an item holds, in one query.
    pub async fn streams_for_item(&self, item_id: &str) -> Result<Vec<StreamRow>, DbError> {
        Ok(sqlx::query_as::<_, StreamRow>(
            "SELECT s.file_id, s.stream_index, s.kind, s.codec, s.profile, s.language, s.title,
                    s.width, s.height, s.channels, s.sample_rate_hz, s.bit_depth,
                    s.color_transfer, s.color_primaries, s.dv_profile, s.dv_level,
                    s.is_default, s.is_forced
             FROM media_streams s
             JOIN media_files f ON f.id = s.file_id
             WHERE f.item_id = $1
                OR f.id IN (SELECT fe.file_id FROM file_episodes fe WHERE fe.item_id = $2)
             ORDER BY s.file_id ASC, s.stream_index ASC",
        )
        .bind(item_id)
        .bind(item_id)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Where each of an item's fields came from, and which are locked.
    pub async fn item_field_states(&self, item_id: &str) -> Result<Vec<ItemFieldRow>, DbError> {
        Ok(sqlx::query_as::<_, ItemFieldRow>(
            "SELECT field, source, is_locked FROM item_fields WHERE item_id = $1 ORDER BY field",
        )
        .bind(item_id)
        .fetch_all(&self.pool)
        .await?)
    }

    /// An item's IDs in other catalogues.
    pub async fn item_external_ids(&self, item_id: &str) -> Result<Vec<ExternalIdRow>, DbError> {
        Ok(sqlx::query_as::<_, ExternalIdRow>(
            "SELECT provider, value, is_locked FROM item_external_ids WHERE item_id = $1
             ORDER BY provider",
        )
        .bind(item_id)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Sets one field by hand and locks it (SRV-054). Returns whether the item exists. Fix match
    /// (SRV-055, [`Db::fix_match`]) sets title and year the same way.
    pub async fn lock_item_field(&self, item_id: &str, edit: &ItemEdit) -> Result<bool, DbError> {
        let mut tx = self.pool.begin().await?;
        let value = match edit {
            ItemEdit::Title(v) | ItemEdit::SortTitle(v) => FieldValue::Text(Some(v.as_str())),
            ItemEdit::OriginalTitle(v) | ItemEdit::Overview(v) => FieldValue::Text(v.as_deref()),
            ItemEdit::Year(v) => FieldValue::Number(*v),
            ItemEdit::ContentRating(v) => FieldValue::Rating(v.as_ref()),
        };
        let now = now_ms();
        if !write_field(&mut tx, item_id, edit.field(), value, now).await? {
            return Ok(false);
        }
        mark_field(
            &mut tx,
            item_id,
            edit.field(),
            FieldSource::Manual,
            true,
            now,
        )
        .await?;
        refresh_search_doc(&mut tx, item_id, self.sqlite).await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Unlocks a field, so the next scan that reads it may change it again.
    pub async fn unlock_item_field(&self, item_id: &str, field: ItemField) -> Result<(), DbError> {
        // The weakest source, so whatever the next scan reads replaces a person's value.
        sqlx::query(
            "UPDATE item_fields SET is_locked = 0, source = $1, updated_at_ms = $2
             WHERE item_id = $3 AND field = $4",
        )
        .bind(FieldSource::Filename.as_str())
        .bind(now_ms())
        .bind(item_id)
        .bind(field.as_str())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Moves daily-show episodes stored by match version `m2` to their air date. That version had
    /// nowhere to put a date, so `Show 2024-03-15` became season 2024, episode 315. Each such
    /// episode whose file's name holds that very date now gets `air_date = 2024-03-15` and no
    /// numbers, and its season, once none of its episodes has a number, becomes the year group
    /// `2024` with no number. Item IDs stay, so watch history and locks stay; a title or sort
    /// title someone locked, or that came from an NFO, isn't touched. The keys move too, so the
    /// next scan's new files find these items rather than make new ones. Returns how many
    /// episodes moved. Runs at every start, and finds nothing once done.
    pub async fn move_dated_episodes_to_air_dates(&self) -> Result<u64, DbError> {
        #[derive(sqlx::FromRow)]
        struct Row {
            id: String,
            parent_id: Option<String>,
            season_number: i64,
            episode_number: i64,
            relative_path: String,
        }
        let rows = sqlx::query_as::<_, Row>(
            "SELECT e.id, e.parent_id, e.season_number, e.episode_number, f.relative_path
             FROM items e JOIN media_files f ON f.item_id = e.id
             WHERE e.kind = 'episode' AND e.air_date IS NULL
               AND e.season_number >= 1900 AND e.season_number <= 2099
               AND e.episode_number >= 101 AND e.episode_number <= 1231
             ORDER BY e.id ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        if rows.is_empty() {
            return Ok(0);
        }
        let mut tx = self.pool.begin().await?;
        let now = now_ms();
        let mut moved: Vec<String> = Vec::new();
        let mut seasons: Vec<String> = Vec::new();
        for row in rows {
            let (year, month, day) = (
                row.season_number,
                row.episode_number / 100,
                row.episode_number % 100,
            );
            if moved.contains(&row.id)
                || !(1..=12).contains(&month)
                || !(1..=31).contains(&day)
                || !name_holds_date(&row.relative_path, year, month, day)
            {
                continue;
            }
            let date = format!("{year:04}-{month:02}-{day:02}");
            sqlx::query(
                "UPDATE items SET air_date = $1, season_number = NULL, episode_number = NULL,
                     updated_at_ms = $2
                 WHERE id = $3",
            )
            .bind(date.as_str())
            .bind(now)
            .bind(row.id.as_str())
            .execute(&mut *tx)
            .await?;
            if from_name_unlocked(&mut tx, &row.id, ItemField::SortTitle).await? {
                sqlx::query("UPDATE items SET sort_title = $1 WHERE id = $2")
                    .bind(date.as_str())
                    .bind(row.id.as_str())
                    .execute(&mut *tx)
                    .await?;
            }
            if let Some(season) = row.parent_id.as_deref() {
                let old = full_key(
                    ItemKind::Episode,
                    Some(season),
                    &format!("e:{}", row.episode_number),
                );
                let new = full_key(ItemKind::Episode, Some(season), &format!("d:{date}"));
                move_key(&mut tx, &row.id, &old, &new).await?;
                if !seasons.iter().any(|s| s == season) {
                    seasons.push(season.to_string());
                }
            }
            moved.push(row.id);
        }
        for season in &seasons {
            let row: Option<(Option<i64>, Option<String>, String)> = sqlx::query_as(
                "SELECT season_number, parent_id, title FROM items WHERE id = $1 AND kind = 'season'",
            )
            .bind(season.as_str())
            .fetch_optional(&mut *tx)
            .await?;
            let Some((Some(year), show, title)) = row else {
                continue;
            };
            let numbered: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM items
                 WHERE parent_id = $1 AND kind = 'episode' AND episode_number IS NOT NULL",
            )
            .bind(season.as_str())
            .fetch_one(&mut *tx)
            .await?;
            if !(1900..=2099).contains(&year) || numbered > 0 {
                continue;
            }
            sqlx::query("UPDATE items SET season_number = NULL, updated_at_ms = $1 WHERE id = $2")
                .bind(now)
                .bind(season.as_str())
                .execute(&mut *tx)
                .await?;
            let group = year.to_string();
            if title == format!("Season {year}")
                && from_name_unlocked(&mut tx, season, ItemField::Title).await?
            {
                sqlx::query("UPDATE items SET title = $1 WHERE id = $2")
                    .bind(group.as_str())
                    .bind(season.as_str())
                    .execute(&mut *tx)
                    .await?;
            }
            if from_name_unlocked(&mut tx, season, ItemField::SortTitle).await? {
                sqlx::query("UPDATE items SET sort_title = $1 WHERE id = $2")
                    .bind(group.as_str())
                    .bind(season.as_str())
                    .execute(&mut *tx)
                    .await?;
            }
            let old = full_key(ItemKind::Season, show.as_deref(), &format!("s:{year}"));
            let new = full_key(ItemKind::Season, show.as_deref(), &format!("y:{year}"));
            move_key(&mut tx, season, &old, &new).await?;
        }
        tx.commit().await?;
        Ok(moved.len() as u64)
    }

    /// The rating that applies to a file, for showing it (SRV-291). An episode with no rating of
    /// its own takes its season's, then its show's. Whether a ceiling lets a caller reach the
    /// file is decided in SQL by [`file_allowed`], which also looks at the parents and at the
    /// other episodes the file holds; this alone isn't that check.
    pub async fn file_rating(&self, file_id: &str) -> Result<Option<FileRating>, DbError> {
        #[derive(sqlx::FromRow)]
        struct Row {
            item_id: Option<String>,
            own: Option<i64>,
            parent: Option<i64>,
            grandparent: Option<i64>,
        }
        let row = sqlx::query_as::<_, Row>(
            "SELECT f.item_id, i.rating_min_age AS own, p.rating_min_age AS parent,
                    g.rating_min_age AS grandparent
             FROM media_files f
             LEFT JOIN items i ON i.id = f.item_id
             LEFT JOIN items p ON p.id = i.parent_id
             LEFT JOIN items g ON g.id = p.parent_id
             WHERE f.id = $1",
        )
        .bind(file_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| FileRating {
            item_id: r.item_id,
            min_age: r.own.or(r.parent).or(r.grandparent),
        }))
    }
}

/// The item a file already has, and its parents, if they are the kinds this match expects.
/// `kinds` runs from the file's own item upwards. A chain that doesn't fit, such as a film where
/// an episode is expected, gives `None`, and the file is matched afresh.
async fn kept_chain(
    tx: &mut Transaction<'static, Any>,
    item_id: &str,
    kinds: &[ItemKind],
) -> Result<Option<Vec<String>>, DbError> {
    let mut ids = Vec::with_capacity(kinds.len());
    let mut next = Some(item_id.to_string());
    for kind in kinds {
        let Some(id) = next.take() else {
            return Ok(None);
        };
        let row: Option<(String, Option<String>)> =
            sqlx::query_as("SELECT kind, parent_id FROM items WHERE id = $1")
                .bind(id.as_str())
                .fetch_optional(&mut **tx)
                .await?;
        match row {
            Some((stored, parent)) if stored == kind.as_str() => {
                ids.push(id);
                next = parent;
            }
            _ => return Ok(None),
        }
    }
    Ok(Some(ids))
}

/// Records which episodes a file holds, `held`, its own item first, or none when it holds one.
/// Then sets the "episodes 3-4" marker on every episode this touched, the ones it held before
/// included, from the files each is now in.
async fn link_file_episodes(
    tx: &mut Transaction<'static, Any>,
    file_id: &str,
    own: &str,
    held: &[&str],
) -> Result<(), DbError> {
    let before: Vec<String> =
        sqlx::query_scalar("SELECT item_id FROM file_episodes WHERE file_id = $1")
            .bind(file_id)
            .fetch_all(&mut **tx)
            .await?;
    if before.is_empty() && held.is_empty() {
        return Ok(());
    }
    sqlx::query("DELETE FROM file_episodes WHERE file_id = $1")
        .bind(file_id)
        .execute(&mut **tx)
        .await?;
    for item_id in held {
        sqlx::query(
            "INSERT INTO file_episodes (file_id, item_id) VALUES ($1, $2)
             ON CONFLICT (file_id, item_id) DO NOTHING",
        )
        .bind(file_id)
        .bind(*item_id)
        .execute(&mut **tx)
        .await?;
    }
    let mut touched: Vec<&str> = before.iter().map(String::as_str).collect();
    touched.extend(held.iter().copied());
    touched.push(own);
    touched.sort_unstable();
    touched.dedup();
    for item_id in touched {
        // Empty when the item is in no shared file any more.
        sqlx::query(
            "UPDATE items SET
                 file_episode_first = (SELECT MIN(o.episode_number) FROM file_episodes a
                     JOIN file_episodes b ON b.file_id = a.file_id
                     JOIN items o ON o.id = b.item_id WHERE a.item_id = $1),
                 file_episode_last = (SELECT MAX(o.episode_number) FROM file_episodes a
                     JOIN file_episodes b ON b.file_id = a.file_id
                     JOIN items o ON o.id = b.item_id WHERE a.item_id = $2)
             WHERE id = $3",
        )
        .bind(item_id)
        .bind(item_id)
        .bind(item_id)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// True when a field's value came from a name and isn't locked, so a change in how names are read
/// may replace it.
async fn from_name_unlocked(
    tx: &mut Transaction<'static, Any>,
    item_id: &str,
    field: ItemField,
) -> Result<bool, DbError> {
    let row: Option<(String, i64)> = sqlx::query_as(
        "SELECT source, is_locked FROM item_fields WHERE item_id = $1 AND field = $2",
    )
    .bind(item_id)
    .bind(field.as_str())
    .fetch_optional(&mut **tx)
    .await?;
    Ok(
        matches!(row, Some((source, 0)) if FieldSource::from_stored(&source) == FieldSource::Filename),
    )
}

/// Replaces one of an item's keys with another. A key some other item already has stays that
/// item's.
async fn move_key(
    tx: &mut Transaction<'static, Any>,
    item_id: &str,
    old: &str,
    new: &str,
) -> Result<(), DbError> {
    let library: Option<String> = sqlx::query_scalar("SELECT library_id FROM items WHERE id = $1")
        .bind(item_id)
        .fetch_optional(&mut **tx)
        .await?;
    let Some(library) = library else {
        return Ok(());
    };
    sqlx::query("DELETE FROM item_keys WHERE library_id = $1 AND match_key = $2 AND item_id = $3")
        .bind(library.as_str())
        .bind(old)
        .bind(item_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query(
        "INSERT INTO item_keys (library_id, match_key, item_id) VALUES ($1, $2, $3)
         ON CONFLICT (library_id, match_key) DO NOTHING",
    )
    .bind(library.as_str())
    .bind(new)
    .bind(item_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// True when a file's name holds this date, in any of the spellings match version `m2` read as a
/// daily show's episode: `2024-03-15`, `2024.03.15`, `2024_03_15` or `2024 03 15`.
fn name_holds_date(relative_path: &str, year: i64, month: i64, day: i64) -> bool {
    let name = relative_path.rsplit(['/', '\\']).next().unwrap_or("");
    let even: String = name
        .chars()
        .map(|c| if matches!(c, '.' | '_' | ' ') { '-' } else { c })
        .collect();
    even.contains(&format!("{year:04}-{month:02}-{day:02}"))
}

/// Finds the item one of these keys names, or makes one, under the ID `reuse` when given. Returns
/// its ID, and whether it's new.
async fn resolve(
    tx: &mut Transaction<'static, Any>,
    library_id: &str,
    kind: ItemKind,
    parent: Option<&str>,
    facts: &ItemFacts,
    reuse: Option<String>,
) -> Result<(String, bool), DbError> {
    let first_title = facts.keys.iter().position(|k| is_title_key(k));
    for (index, key) in facts.keys.iter().enumerate() {
        let found: Option<String> = sqlx::query_scalar(
            "SELECT item_id FROM item_keys WHERE library_id = $1 AND match_key = $2",
        )
        .bind(library_id)
        .bind(full_key(kind, parent, key))
        .fetch_optional(&mut **tx)
        .await?;
        let Some(id) = found else { continue };
        // A title key after the first is the name's own reading, kept so a version found by
        // its name alone joins an item an NFO renamed. This file's NFO or tags named it
        // otherwise, so the name finds an item only if nothing stronger than a name named that
        // one too. Two `clip.mkv` files whose NFO files name two films stay two films.
        let is_name_only = is_title_key(key) && first_title.is_some_and(|first| index > first);
        if is_name_only && is_named_beyond_a_name(tx, &id).await? {
            continue;
        }
        // Two films can share a title and a year (a remake, two films of one name). An ID is
        // stronger than any title, so a file whose IDs differ from the item's, for the same
        // catalogue, is another film, whichever key found it. An item or a file with no ID of
        // that catalogue isn't a conflict.
        if has_other_id(tx, &id, &facts.external_ids).await? {
            continue;
        }
        return Ok((id, false));
    }
    let id = reuse.unwrap_or_else(|| new_id("itm"));
    let now = now_ms();
    let title = facts.title.value.as_str();
    sqlx::query(
        "INSERT INTO items (id, library_id, kind, parent_id, title, sort_title, season_number,
             episode_number, match_source, match_confidence_pct, created_at_ms, updated_at_ms,
             added_at_ms)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
    )
    .bind(id.as_str())
    .bind(library_id)
    .bind(kind.as_str())
    .bind(parent)
    .bind(title)
    .bind(title)
    .bind(facts.season_number)
    .bind(facts.episode_number)
    .bind(facts.match_source.as_str())
    .bind(facts.confidence_pct)
    .bind(now)
    .bind(now)
    .bind(now)
    .execute(&mut **tx)
    .await?;
    // On Postgres another scan worker may have made the same item a moment ago. The first key
    // decides, and the loser's empty item goes.
    let first = full_key(kind, parent, &facts.keys[0]);
    sqlx::query(
        "INSERT INTO item_keys (library_id, match_key, item_id) VALUES ($1, $2, $3)
         ON CONFLICT (library_id, match_key) DO NOTHING",
    )
    .bind(library_id)
    .bind(first.as_str())
    .bind(id.as_str())
    .execute(&mut **tx)
    .await?;
    let winner: String = sqlx::query_scalar(
        "SELECT item_id FROM item_keys WHERE library_id = $1 AND match_key = $2",
    )
    .bind(library_id)
    .bind(first.as_str())
    .fetch_one(&mut **tx)
    .await?;
    let created = winner == id;
    if created {
        // A retired ID is back in use, so it can't come back a second time.
        sqlx::query("DELETE FROM retired_files WHERE item_id = $1")
            .bind(id.as_str())
            .execute(&mut **tx)
            .await?;
    } else {
        sqlx::query("DELETE FROM items WHERE id = $1")
            .bind(id.as_str())
            .execute(&mut **tx)
            .await?;
    }
    Ok((winner, created))
}

/// The ID a film or episode had when a file with this one's fingerprint and size was last in a
/// deleted library, if that ID is free. Its watch history, kept by ID, then belongs to it again.
async fn retired_id(
    tx: &mut Transaction<'static, Any>,
    file_id: &str,
    kind: ItemKind,
) -> Result<Option<String>, DbError> {
    Ok(sqlx::query_scalar(
        "SELECT r.item_id FROM retired_files r
         JOIN media_files f ON f.fingerprint = r.fingerprint AND f.size_bytes = r.size_bytes
         WHERE f.id = $1 AND r.item_kind = $2
           AND NOT EXISTS (SELECT 1 FROM items i WHERE i.id = r.item_id)
         ORDER BY r.retired_at_ms DESC, r.item_id ASC LIMIT 1",
    )
    .bind(file_id)
    .bind(kind.as_str())
    .fetch_optional(&mut **tx)
    .await?)
}

/// Deletes an item that no file holds and that has no children, then does the same for its parent,
/// and so on up. Called when a file leaves an item, so a film that a library's new type now reads as
/// an episode doesn't stay behind empty. Its watch history, kept by ID, isn't touched.
pub(crate) async fn remove_if_empty(
    tx: &mut Transaction<'static, Any>,
    item_id: &str,
) -> Result<(), DbError> {
    let mut next = Some(item_id.to_string());
    while let Some(id) = next.take() {
        let row: Option<(Option<String>, i64)> = sqlx::query_as(
            "SELECT parent_id,
                    (SELECT COUNT(*) FROM media_files f WHERE f.item_id = i.id)
                  + (SELECT COUNT(*) FROM file_episodes e WHERE e.item_id = i.id)
                  + (SELECT COUNT(*) FROM items c WHERE c.parent_id = i.id)
             FROM items i WHERE i.id = $1",
        )
        .bind(id.as_str())
        .fetch_optional(&mut **tx)
        .await?;
        let Some((parent, held)) = row else {
            return Ok(());
        };
        if held > 0 {
            return Ok(());
        }
        sqlx::query("DELETE FROM items WHERE id = $1")
            .bind(id.as_str())
            .execute(&mut **tx)
            .await?;
        next = parent;
    }
    Ok(())
}

/// Brings an item's fields up to date with what one file says, under the lock and source rules.
async fn update_fields(
    tx: &mut Transaction<'static, Any>,
    item_id: &str,
    kind: ItemKind,
    facts: &ItemFacts,
    now: i64,
) -> Result<(), DbError> {
    let rows = sqlx::query_as::<_, ItemFieldRow>(
        "SELECT field, source, is_locked FROM item_fields WHERE item_id = $1",
    )
    .bind(item_id)
    .fetch_all(&mut **tx)
    .await?;
    let states: HashMap<ItemField, FieldState> = rows
        .into_iter()
        .filter_map(|r| {
            Some((
                ItemField::from_stored(&r.field)?,
                FieldState {
                    source: FieldSource::from_stored(&r.source),
                    is_locked: r.is_locked != 0,
                },
            ))
        })
        .collect();
    let may_write = |field: ItemField, source: FieldSource| match states.get(&field) {
        Some(state) => !state.is_locked && source >= state.source,
        None => true,
    };
    fn text(v: &Sourced<String>) -> (FieldValue<'_>, FieldSource) {
        (FieldValue::Text(Some(v.value.as_str())), v.source)
    }
    let mut writes: Vec<(ItemField, FieldValue<'_>, FieldSource)> = Vec::new();
    let (value, source) = text(&facts.title);
    writes.push((ItemField::Title, value, source));
    // A sort title follows the title unless something gave one of its own.
    let sort = facts
        .sort_title
        .clone()
        .unwrap_or_else(|| Sourced::new(sort_title_of(&facts.title.value), facts.title.source));
    let sort_text = sort.value;
    writes.push((
        ItemField::SortTitle,
        FieldValue::Text(Some(sort_text.as_str())),
        sort.source,
    ));
    if let Some(v) = &facts.original_title {
        let (value, source) = text(v);
        writes.push((ItemField::OriginalTitle, value, source));
    }
    if let Some(v) = &facts.year {
        writes.push((ItemField::Year, FieldValue::Number(Some(v.value)), v.source));
    }
    if let Some(v) = &facts.overview {
        let (value, source) = text(v);
        writes.push((ItemField::Overview, value, source));
    }
    if let Some(v) = &facts.content_rating {
        writes.push((
            ItemField::ContentRating,
            FieldValue::Rating(Some(&v.value)),
            v.source,
        ));
    }
    let mut title_written = false;
    for (field, value, source) in writes {
        if !may_write(field, source) {
            continue;
        }
        write_field(tx, item_id, field, value, now).await?;
        mark_field(tx, item_id, field, source, false, now).await?;
        title_written |= field == ItemField::Title;
    }
    if title_written {
        sqlx::query("UPDATE items SET match_source = $1, match_confidence_pct = $2 WHERE id = $3")
            .bind(facts.match_source.as_str())
            .bind(facts.confidence_pct)
            .bind(item_id)
            .execute(&mut **tx)
            .await?;
    }
    // Numbers and the air date place a season or an episode. They aren't lockable fields, so the
    // latest read wins, an empty one too: a daily show's episode has a date and no numbers.
    if matches!(kind, ItemKind::Season | ItemKind::Episode) {
        sqlx::query(
            "UPDATE items SET season_number = $1, episode_number = $2, air_date = $3
             WHERE id = $4",
        )
        .bind(facts.season_number)
        .bind(facts.episode_number)
        .bind(facts.air_date.as_deref())
        .bind(item_id)
        .execute(&mut **tx)
        .await?;
    }
    // An ID a person set or kept stays (SRV-055).
    for (provider, value) in &facts.external_ids {
        sqlx::query(
            "INSERT INTO item_external_ids (item_id, provider, value) VALUES ($1, $2, $3)
             ON CONFLICT (item_id, provider) DO UPDATE SET value = excluded.value
             WHERE item_external_ids.is_locked = 0",
        )
        .bind(item_id)
        .bind(provider.as_str())
        .bind(value.as_str())
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// Writes one field's value. Returns whether the item exists.
pub(crate) async fn write_field(
    tx: &mut Transaction<'static, Any>,
    item_id: &str,
    field: ItemField,
    value: FieldValue<'_>,
    now: i64,
) -> Result<bool, DbError> {
    // Column names come from this fixed list, never from input.
    let sql = match field {
        ItemField::Title => "UPDATE items SET title = $1, updated_at_ms = $2 WHERE id = $3",
        ItemField::SortTitle => {
            "UPDATE items SET sort_title = $1, updated_at_ms = $2 WHERE id = $3"
        }
        ItemField::OriginalTitle => {
            "UPDATE items SET original_title = $1, updated_at_ms = $2 WHERE id = $3"
        }
        ItemField::Year => "UPDATE items SET year = $1, updated_at_ms = $2 WHERE id = $3",
        ItemField::Overview => "UPDATE items SET overview = $1, updated_at_ms = $2 WHERE id = $3",
        ItemField::ContentRating => {
            "UPDATE items SET content_rating = $1, rating_min_age = $2, updated_at_ms = $3
             WHERE id = $4"
        }
    };
    let query = sqlx::query(sql);
    let query = match value {
        FieldValue::Text(v) => query.bind(v.map(str::to_string)),
        FieldValue::Number(v) => query.bind(v),
        FieldValue::Rating(v) => query
            .bind(v.map(|r| r.text.clone()))
            .bind(v.and_then(|r| r.min_age)),
    };
    let done = query.bind(now).bind(item_id).execute(&mut **tx).await?;
    Ok(done.rows_affected() == 1)
}

pub(crate) async fn mark_field(
    tx: &mut Transaction<'static, Any>,
    item_id: &str,
    field: ItemField,
    source: FieldSource,
    is_locked: bool,
    now: i64,
) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO item_fields (item_id, field, source, is_locked, updated_at_ms)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (item_id, field) DO UPDATE SET
             source = excluded.source, is_locked = excluded.is_locked,
             updated_at_ms = excluded.updated_at_ms",
    )
    .bind(item_id)
    .bind(field.as_str())
    .bind(source.as_str())
    .bind(i64::from(is_locked))
    .bind(now)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// A title to sort by: lower case, with a leading English article moved out of the way.
pub fn sort_title_of(title: &str) -> String {
    let lower = title.trim().to_lowercase();
    for article in ["the ", "a ", "an "] {
        if let Some(rest) = lower.strip_prefix(article)
            && !rest.trim().is_empty()
        {
            return rest.trim().to_string();
        }
    }
    lower
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_rank_weakest_first() {
        assert!(FieldSource::Filename < FieldSource::Tags);
        assert!(FieldSource::Tags < FieldSource::Nfo);
        assert!(FieldSource::Nfo < FieldSource::Manual);
        for s in [
            FieldSource::Filename,
            FieldSource::Tags,
            FieldSource::Nfo,
            FieldSource::Manual,
        ] {
            assert_eq!(FieldSource::from_stored(s.as_str()), s);
        }
        assert_eq!(FieldSource::from_stored("future"), FieldSource::Filename);
    }

    #[test]
    fn stored_forms_round_trip() {
        for k in [
            ItemKind::Movie,
            ItemKind::Show,
            ItemKind::Season,
            ItemKind::Episode,
        ] {
            assert_eq!(ItemKind::from_stored(k.as_str()), Some(k));
        }
        for f in ItemField::ALL {
            assert_eq!(ItemField::from_stored(f.as_str()), Some(f));
        }
    }

    #[test]
    fn sort_titles_skip_a_leading_article() {
        assert_eq!(sort_title_of("The Quiet Hill"), "quiet hill");
        assert_eq!(sort_title_of("An Owl"), "owl");
        assert_eq!(sort_title_of("The"), "the");
        assert_eq!(sort_title_of("Theory"), "theory");
    }
}
