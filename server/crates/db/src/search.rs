//! Full-text search over films, shows and episodes (SRV-046).
//!
//! Each item has one search document in `item_search`: the words of its title, original title and
//! year, and each word of 4 or more letters with one letter left out. A search looks up
//! the same: its words, its last word as a prefix (so results come while typing), and each word with
//! one letter left out. Two words one typo apart, a wrong, missing, extra or swapped letter, always
//! share one of those forms, so one typo per word still finds the item. This is the "symmetric
//! delete" idea, and it needs nothing from the database beyond plain full-text search:
//!
//! - **SQLite:** an FTS5 table over `item_search`, kept in step by triggers, ranked by `bm25`.
//! - **Postgres:** a GIN index on `to_tsvector('simple', terms)`, ranked by `ts_rank`. The trigram
//!   extension (`pg_trgm`) would need `CREATE EXTENSION`, which a hosted database may refuse, so it
//!   isn't used.
//!
//! The database gives the best candidates the caller may see, with the [`ContentFilter`] in the same
//! SQL. Then [`score_item`] checks each against the search, the same way on both databases, and drops
//! the ones that only shared a common fragment. A search returns at most [`SEARCH_CANDIDATES`] items
//! of each kind. People and genres aren't stored yet, so they can't be searched.

use std::collections::BTreeSet;

use sqlx::{Any, Transaction};

use crate::files::prefixed;
use crate::items::{FilterSql, ITEM_COLUMNS, ItemRow};
use crate::libraries::ContentFilter;
use crate::{Db, DbError};

/// Words at least this long also match with one typo.
const TYPO_MIN_LETTERS: usize = 4;
/// Only the first this many words of a search count.
const MAX_QUERY_WORDS: usize = 8;
/// The most items of one kind a search returns.
pub const SEARCH_CANDIDATES: i64 = 500;
/// The lowest score that counts as a match: about half the words found.
const MIN_SCORE: f64 = 0.5;
/// Items whose documents are written per transaction while catching up.
const INDEX_BATCH: i64 = 500;

/// What a search looks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SearchKind {
    /// Films.
    Movie,
    /// Series.
    Show,
    /// Episodes.
    Episode,
}

impl SearchKind {
    /// The stored `items.kind`.
    pub fn as_str(self) -> &'static str {
        match self {
            SearchKind::Movie => "movie",
            SearchKind::Show => "show",
            SearchKind::Episode => "episode",
        }
    }
}

/// A search, split into the words that count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchQuery {
    words: Vec<String>,
}

/// Lower-case runs of letters and digits. Everything else separates words.
pub(crate) fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Whether a word gets one-letter-out forms: long enough, and not just a number such as a year.
fn takes_typos(word: &str) -> bool {
    word.chars().count() >= TYPO_MIN_LETTERS && word.chars().any(char::is_alphabetic)
}

/// The word with each letter left out in turn.
fn deletions(word: &str) -> Vec<String> {
    let chars: Vec<char> = word.chars().collect();
    (0..chars.len())
        .map(|skip| {
            chars
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != skip)
                .map(|(_, c)| *c)
                .collect()
        })
        .collect()
}

/// An item's search document: its words and their one-letter-out forms, each once. The sort title
/// is left out: it repeats the title, and after a person changes the title it can still hold the
/// old one.
pub(crate) fn document_terms(
    title: &str,
    original_title: Option<&str>,
    year: Option<i64>,
) -> String {
    let mut terms = BTreeSet::new();
    let year = year.map(|y| y.to_string());
    let texts = [Some(title), original_title, year.as_deref()];
    for word in texts.into_iter().flatten().flat_map(words) {
        if takes_typos(&word) {
            terms.extend(deletions(&word));
        }
        terms.insert(word);
    }
    terms.into_iter().collect::<Vec<_>>().join(" ")
}

impl SearchQuery {
    /// Reads a search. `None` when it has no letters or digits at all.
    pub fn parse(text: &str) -> Option<Self> {
        let mut words = words(text);
        words.truncate(MAX_QUERY_WORDS);
        (!words.is_empty()).then_some(Self { words })
    }

    /// The words that count, lower case.
    pub fn words(&self) -> &[String] {
        &self.words
    }

    /// Every form to look up, and whether it's a prefix. Only letters and digits, so nothing in
    /// them can change the meaning of the database's query syntax.
    fn lookups(&self) -> BTreeSet<(String, bool)> {
        let mut out = BTreeSet::new();
        let last = self.words.len() - 1;
        for (i, word) in self.words.iter().enumerate() {
            out.insert((word.clone(), i == last));
            if takes_typos(word) {
                out.extend(deletions(word).into_iter().map(|d| (d, false)));
            }
        }
        out
    }

    /// An FTS5 `MATCH` expression: any of the forms.
    fn fts5_match(&self) -> String {
        self.lookups()
            .into_iter()
            .map(|(term, prefix)| {
                if prefix {
                    format!("\"{term}\"*")
                } else {
                    format!("\"{term}\"")
                }
            })
            .collect::<Vec<_>>()
            .join(" OR ")
    }

    /// A Postgres `to_tsquery` expression: any of the forms.
    fn tsquery(&self) -> String {
        self.lookups()
            .into_iter()
            .map(|(term, prefix)| if prefix { format!("{term}:*") } else { term })
            .collect::<Vec<_>>()
            .join(" | ")
    }
}

/// Whether two different words are one typo apart: a letter wrong, missing, extra, or two
/// neighbours swapped.
fn one_typo_apart(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    match a.len().abs_diff(b.len()) {
        0 => {
            let diffs: Vec<usize> = (0..a.len()).filter(|&i| a[i] != b[i]).collect();
            match diffs.as_slice() {
                [_] => true,
                [i, j] => *j == i + 1 && a[*i] == b[*j] && a[*j] == b[*i],
                _ => false,
            }
        }
        1 => {
            let (long, short) = if a.len() > b.len() { (a, b) } else { (b, a) };
            let first = (0..short.len())
                .find(|&i| long[i] != short[i])
                .unwrap_or(short.len());
            long[first + 1..] == short[first..]
        }
        _ => false,
    }
}

/// How well an item fits a search, from 0 to 1, or 0 when it doesn't count as a match.
///
/// Each search word takes its best fit among the item's words: the same word scores 1, the start
/// of a word (for the last search word, still being typed) 0.9, and one typo away 0.75, for words of
/// 4 or more letters. The score is the average over the search words, and below 0.5 it's no match.
pub fn score_item(query: &SearchQuery, item: &ItemRow) -> f64 {
    let year = item.year.map(|y| y.to_string());
    let texts = [
        Some(item.title.as_str()),
        item.original_title.as_deref(),
        year.as_deref(),
    ];
    let item_words: BTreeSet<String> = texts.into_iter().flatten().flat_map(words).collect();
    let last = query.words.len() - 1;
    let total: f64 = query
        .words
        .iter()
        .enumerate()
        .map(|(i, word)| {
            item_words
                .iter()
                .map(|candidate| {
                    if candidate == word {
                        1.0
                    } else if i == last && candidate.starts_with(word.as_str()) {
                        0.9
                    } else if takes_typos(word)
                        && takes_typos(candidate)
                        && one_typo_apart(word, candidate)
                    {
                        0.75
                    } else {
                        0.0
                    }
                })
                .fold(0.0, f64::max)
        })
        .sum();
    let score = total / query.words.len() as f64;
    if score >= MIN_SCORE { score } else { 0.0 }
}

/// Writes or updates one item's search document, in the caller's transaction. Seasons have none:
/// a search finds the show or its episodes.
pub(crate) async fn refresh_search_doc(
    tx: &mut Transaction<'static, Any>,
    item_id: &str,
    sqlite: bool,
) -> Result<(), DbError> {
    #[derive(sqlx::FromRow)]
    struct Fields {
        kind: String,
        title: String,
        original_title: Option<String>,
        year: Option<i64>,
    }
    let fields = sqlx::query_as::<_, Fields>(
        "SELECT kind, title, original_title, year FROM items WHERE id = $1",
    )
    .bind(item_id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some(f) = fields else {
        return Ok(());
    };
    if f.kind == "season" {
        return Ok(());
    }
    let terms = document_terms(&f.title, f.original_title.as_deref(), f.year);
    // SQLite has one writer at a time, so the next free FTS5 row can't be taken twice. An
    // unchanged document isn't written, so the index isn't touched for nothing.
    let sql = if sqlite {
        "INSERT INTO item_search (item_id, terms, doc_id)
         VALUES ($1, $2, (SELECT COALESCE(MAX(doc_id), 0) + 1 FROM item_search))
         ON CONFLICT (item_id) DO UPDATE SET terms = excluded.terms
         WHERE item_search.terms <> excluded.terms"
    } else {
        "INSERT INTO item_search (item_id, terms) VALUES ($1, $2)
         ON CONFLICT (item_id) DO UPDATE SET terms = excluded.terms
         WHERE item_search.terms <> excluded.terms"
    };
    sqlx::query(sql)
        .bind(item_id)
        .bind(terms)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

impl Db {
    /// Makes the full-text index if it's missing. Run by [`Db::migrate`], after the migrations.
    pub(crate) async fn create_search_index(&self) -> Result<(), DbError> {
        let statements: &[&str] = if self.sqlite {
            &[
                "CREATE VIRTUAL TABLE IF NOT EXISTS item_search_fts USING fts5(
                     terms, content = 'item_search', content_rowid = 'doc_id',
                     tokenize = 'unicode61 remove_diacritics 0')",
                "CREATE TRIGGER IF NOT EXISTS item_search_added AFTER INSERT ON item_search BEGIN
                     INSERT INTO item_search_fts (rowid, terms) VALUES (new.doc_id, new.terms);
                 END",
                "CREATE TRIGGER IF NOT EXISTS item_search_removed AFTER DELETE ON item_search BEGIN
                     INSERT INTO item_search_fts (item_search_fts, rowid, terms)
                     VALUES ('delete', old.doc_id, old.terms);
                 END",
                "CREATE TRIGGER IF NOT EXISTS item_search_changed AFTER UPDATE ON item_search BEGIN
                     INSERT INTO item_search_fts (item_search_fts, rowid, terms)
                     VALUES ('delete', old.doc_id, old.terms);
                     INSERT INTO item_search_fts (rowid, terms) VALUES (new.doc_id, new.terms);
                 END",
            ]
        } else {
            &[
                "CREATE INDEX IF NOT EXISTS item_search_terms_idx ON item_search
                   USING GIN (to_tsvector('simple', terms))",
            ]
        };
        for statement in statements {
            sqlx::query(*statement).execute(&self.pool).await?;
        }
        Ok(())
    }

    /// Writes a search document for every film, show and episode that has none, such as items
    /// stored before search existed. Run by [`Db::migrate`]. Returns how many it wrote.
    pub async fn index_unsearchable_items(&self) -> Result<u64, DbError> {
        let mut written = 0;
        loop {
            let ids: Vec<String> = sqlx::query_scalar(
                "SELECT i.id FROM items i
                 WHERE i.kind <> 'season'
                   AND NOT EXISTS (SELECT 1 FROM item_search s WHERE s.item_id = i.id)
                 ORDER BY i.id LIMIT $1",
            )
            .bind(INDEX_BATCH)
            .fetch_all(&self.pool)
            .await?;
            if ids.is_empty() {
                return Ok(written);
            }
            let mut tx = self.pool.begin().await?;
            for id in &ids {
                refresh_search_doc(&mut tx, id, self.sqlite).await?;
            }
            tx.commit().await?;
            written += ids.len() as u64;
        }
    }

    /// Searches one kind of item, best first, keeping only what the filter lets this caller see.
    /// The filter is in the SQL, so the candidates are all ones the caller may see; [`score_item`]
    /// then drops weak ones. At most [`SEARCH_CANDIDATES`] items.
    pub async fn search_items(
        &self,
        query: &SearchQuery,
        kind: SearchKind,
        filter: ContentFilter<'_>,
    ) -> Result<Vec<ItemRow>, DbError> {
        let mut next = 3;
        let Some(scope) = FilterSql::new(filter, &mut next) else {
            return Ok(Vec::new());
        };
        let columns = prefixed(ITEM_COLUMNS, "i");
        let (sql, expression) = if self.sqlite {
            (
                // The full-text matches come first, in a step of their own, and `CROSS JOIN` keeps
                // SQLite from reordering the joins after it. Without both, a profile granted
                // libraries by name led SQLite to start from the grant, walk every item of each
                // library and test each against the index one at a time: 2 to 10 seconds for a
                // child's search on 50,000 items (SRV-046, `tests/search_speed.rs`).
                format!(
                    "WITH hits AS MATERIALIZED (
                         SELECT rowid AS doc_id, bm25(item_search_fts) AS rank
                         FROM item_search_fts WHERE item_search_fts MATCH $1)
                     SELECT {columns} FROM hits
                     CROSS JOIN item_search s ON s.doc_id = hits.doc_id
                     CROSS JOIN items i ON i.id = s.item_id{joins}
                     WHERE i.kind = $2{clauses}
                     ORDER BY hits.rank ASC, i.id ASC LIMIT ${next}",
                    joins = scope.joins,
                    clauses = scope.clauses,
                ),
                query.fts5_match(),
            )
        } else {
            (
                format!(
                    "SELECT {columns} FROM item_search s
                     JOIN items i ON i.id = s.item_id{joins}
                     WHERE to_tsvector('simple', s.terms) @@ to_tsquery('simple', $1)
                       AND i.kind = $2{clauses}
                     ORDER BY ts_rank(to_tsvector('simple', s.terms), to_tsquery('simple', $1))
                         DESC, i.id ASC
                     LIMIT ${next}",
                    joins = scope.joins,
                    clauses = scope.clauses,
                ),
                query.tsquery(),
            )
        };
        let rows = scope
            .bind(
                sqlx::query_as::<_, ItemRow>(sqlx::AssertSqlSafe(sql))
                    .bind(expression)
                    .bind(kind.as_str()),
            )
            .bind(SEARCH_CANDIDATES)
            .fetch_all(&self.pool)
            .await?;
        let mut scored: Vec<(f64, ItemRow)> = rows
            .into_iter()
            .map(|row| (score_item(query, &row), row))
            .filter(|(score, _)| *score > 0.0)
            .collect();
        scored.sort_by(|(sa, a), (sb, b)| {
            sb.total_cmp(sa)
                .then_with(|| a.sort_title.cmp(&b.sort_title))
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(scored.into_iter().map(|(_, row)| row).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(title: &str, original: Option<&str>, year: Option<i64>) -> ItemRow {
        ItemRow {
            id: "itm".into(),
            library_id: "lib".into(),
            kind: "movie".into(),
            parent_id: None,
            title: title.into(),
            sort_title: crate::sort_title_of(title),
            original_title: original.map(str::to_string),
            year,
            overview: None,
            season_number: None,
            episode_number: None,
            content_rating: None,
            rating_min_age: None,
            match_source: "nfo".into(),
            match_confidence_pct: 90,
            created_at_ms: 0,
            updated_at_ms: 0,
            air_date: None,
            file_episode_first: None,
            file_episode_last: None,
        }
    }

    fn score(search: &str, title: &str) -> f64 {
        score_item(
            &SearchQuery::parse(search).unwrap(),
            &item(title, None, None),
        )
    }

    #[test]
    fn words_are_lower_case_runs_of_letters_and_digits() {
        assert_eq!(
            words("The Quiet-Hill: 2 (1998)"),
            ["the", "quiet", "hill", "2", "1998"]
        );
        assert_eq!(words("Été à Paris"), ["été", "à", "paris"]);
        assert!(SearchQuery::parse(" -- !! ").is_none());
    }

    #[test]
    fn one_typo_means_one_letter_wrong_missing_extra_or_swapped() {
        assert!(one_typo_apart("quiet", "quiat"));
        assert!(one_typo_apart("quiet", "quet"));
        assert!(one_typo_apart("quiet", "quiett"));
        assert!(one_typo_apart("quiet", "qiuet"));
        assert!(!one_typo_apart("quiet", "qiute"));
        assert!(!one_typo_apart("quiet", "quiet tree"));
        assert!(!one_typo_apart("quiet", "qu"));
    }

    #[test]
    fn every_one_typo_pair_shares_a_looked_up_form() {
        let document = document_terms("Quiet", None, None);
        let stored: BTreeSet<&str> = document.split(' ').collect();
        for typo in ["quiat", "quet", "quiett", "qiuet", "uiet", "quieet"] {
            let query = SearchQuery::parse(&format!("{typo} x")).unwrap();
            let found = query
                .lookups()
                .iter()
                .any(|(term, _)| stored.contains(term.as_str()));
            assert!(found, "{typo} shares nothing with {document}");
        }
    }

    #[test]
    fn scores_reward_whole_words_then_prefixes_then_typos() {
        assert_eq!(score("quiet hill", "The Quiet Hill"), 1.0);
        assert!((score("quiet hi", "The Quiet Hill") - 0.95).abs() < 1e-9);
        assert!((score("qiuet hill", "The Quiet Hill") - 0.875).abs() < 1e-9);
        // A prefix only counts for the last word, which is still being typed.
        assert_eq!(score("qu hill", "The Quiet Hill"), 0.5);
        assert_eq!(score("hi", "The Quiet Hill"), 0.9);
        // A short word gets no typo allowance, and half the words is the least that counts.
        assert_eq!(score("hil", "The Quiet Hall"), 0.0);
        assert_eq!(score("owl tree river", "Owl"), 0.0);
        assert_eq!(score("owl tree", "Owl"), 0.5);
    }

    #[test]
    fn original_titles_and_years_are_searched_too() {
        let row = item("Summer in Paris", Some("Été à Paris"), Some(1998));
        let query = SearchQuery::parse("ete 1998").unwrap();
        // É isn't e, and a 3-letter word gets no typo allowance, so only the year counts.
        assert_eq!(score_item(&query, &row), 0.5);
        let query = SearchQuery::parse("été paris").unwrap();
        assert_eq!(score_item(&query, &row), 1.0);
    }

    #[test]
    fn lookups_are_only_letters_digits_and_the_syntax_this_module_adds() {
        let query = SearchQuery::parse("x\" OR 1=1 -- ; DROP TABLE items; owl*").unwrap();
        for (term, _) in query.lookups() {
            assert!(term.chars().all(char::is_alphanumeric), "{term}");
        }
        assert!(query.fts5_match().contains("\"owl\"*"));
        assert!(query.tsquery().contains("owl:*"));
    }
}
