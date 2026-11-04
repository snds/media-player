//! Stand-in for core `search`: tokeniser, trigram index, typo-tolerant ranking.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Doc { pub id: u64, pub title: String, pub year: u16, pub kind: String, pub cast: Vec<String> }
#[derive(Default)]
pub struct Index { docs: Vec<Doc>, grams: BTreeMap<[u8; 3], Vec<u32>>, words: BTreeMap<String, Vec<u32>> }
#[derive(Clone, Debug, Serialize)]
pub struct Hit { pub id: u64, pub title: String, pub score: u32 }

pub fn fold(s: &str) -> String {
    #[cfg(feature = "full")]
    {
        use unicode_normalization::UnicodeNormalization;
        return s.nfkd().filter(|c| c.is_alphanumeric() || c.is_whitespace()).flat_map(char::to_lowercase).collect();
    }
    #[cfg(not(feature = "full"))]
    s.chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).flat_map(char::to_lowercase).collect()
}
fn lev(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let c = prev[j] + usize::from(ca != cb);
            cur.push(c.min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}
impl Index {
    pub fn add(&mut self, d: Doc) {
        let id = self.docs.len() as u32;
        let hay = fold(&format!("{} {}", d.title, d.cast.join(" ")));
        for w in hay.split_whitespace() {
            self.words.entry(w.to_owned()).or_default().push(id);
            let b = w.as_bytes();
            for t in b.windows(3) {
                let k = [t[0], t[1], t[2]];
                let e = self.grams.entry(k).or_default();
                if e.last() != Some(&id) { e.push(id); }
            }
        }
        self.docs.push(d);
    }
    pub fn len(&self) -> usize { self.docs.len() }
    pub fn query(&self, q: &str, limit: usize) -> Vec<Hit> {
        let q = fold(q);
        let mut scores: BTreeMap<u32, u32> = BTreeMap::new();
        for w in q.split_whitespace() {
            if let Some(ids) = self.words.get(w) { for i in ids { *scores.entry(*i).or_default() += 100; } }
            for (k, ids) in self.words.range(w.to_owned()..).take(32) {
                if k.starts_with(w) { for i in ids { *scores.entry(*i).or_default() += 40; } }
            }
            let b = w.as_bytes();
            let mut cand: BTreeMap<u32, u32> = BTreeMap::new();
            for t in b.windows(3) {
                if let Some(ids) = self.grams.get(&[t[0], t[1], t[2]]) { for i in ids.iter().take(2000) { *cand.entry(*i).or_default() += 1; } }
            }
            let need = (b.len().saturating_sub(2) / 2).max(1) as u32;
            for (i, c) in cand { if c >= need {
                let d = &self.docs[i as usize];
                let best = fold(&d.title).split_whitespace().map(|x| lev(x, w)).min().unwrap_or(99);
                if best <= 2 { *scores.entry(i).or_default() += 30 - best as u32 * 10 + c; }
            } }
        }
        let mut hits: Vec<Hit> = scores.into_iter().map(|(i, score)| Hit { id: self.docs[i as usize].id, title: self.docs[i as usize].title.clone(), score }).collect();
        hits.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.title.cmp(&b.title)));
        hits.truncate(limit);
        hits
    }
}
#[cfg(feature = "full")]
pub fn parse_query_filters(q: &str) -> (String, Vec<(String, String)>) {
    let re = regex::Regex::new(r"(?i)\b(year|kind|cast|hdr|codec):([\p{L}\p{N}._-]+)").unwrap();
    let mut filters = vec![];
    for c in re.captures_iter(q) { filters.push((c[1].to_lowercase(), c[2].to_owned())); }
    (re.replace_all(q, "").trim().to_owned(), filters)
}
