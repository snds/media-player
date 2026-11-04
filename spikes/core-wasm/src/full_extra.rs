//! Stand-in for the parts only `full` carries: sync log with hybrid logical clock, downloads, SQLite.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Hlc { pub wall: u64, pub count: u32, pub node: u32 }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SyncKind { Progress { item: u64, ms: u64 }, Watched { item: u64, on: bool }, Rating { item: u64, v: u8 }, Setting { key: String, value: serde_json::Value } }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SyncEvent { pub at: Hlc, pub kind: SyncKind }
#[derive(Default)]
pub struct SyncLog { pub clock: Hlc, pub progress: BTreeMap<u64, (Hlc, u64)>, pub watched: BTreeMap<u64, (Hlc, bool)>, pub settings: BTreeMap<String, (Hlc, serde_json::Value)>, pub queue: VecDeque<SyncEvent> }
impl SyncLog {
    pub fn apply(&mut self, e: SyncEvent) {
        self.clock = self.clock.max(e.at);
        match &e.kind {
            SyncKind::Progress { item, ms } => { let s = self.progress.entry(*item).or_default(); if e.at >= s.0 { *s = (e.at, *ms); } }
            SyncKind::Watched { item, on } => { let s = self.watched.entry(*item).or_default(); if e.at >= s.0 { *s = (e.at, *on); } }
            SyncKind::Rating { .. } => {}
            SyncKind::Setting { key, value } => { let s = self.settings.entry(key.clone()).or_insert((Hlc::default(), serde_json::Value::Null)); if e.at >= s.0 { *s = (e.at, value.clone()); } }
        }
        self.queue.push_back(e);
        if self.queue.len() > 4096 { self.queue.pop_front(); }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum DownloadOp { Add { item: u64, size: u64 }, Progress { item: u64, done: u64 }, Fail { item: u64, why: String }, Remove { item: u64 } }
#[derive(Default)]
pub struct Downloads { pub q: BTreeMap<u64, (u64, u64, Option<String>)>, pub quota: u64 }
impl Downloads {
    pub fn apply(&mut self, op: DownloadOp) {
        match op {
            DownloadOp::Add { item, size } => { self.q.insert(item, (size, 0, None)); }
            DownloadOp::Progress { item, done } => { if let Some(e) = self.q.get_mut(&item) { e.1 = done; } }
            DownloadOp::Fail { item, why } => { if let Some(e) = self.q.get_mut(&item) { e.2 = Some(why); } }
            DownloadOp::Remove { item } => { self.q.remove(&item); }
        }
    }
}
/// Reaches into real SQLite so the linker keeps it. Returns the library version number.
pub fn sqlite_version() -> i32 { unsafe { sqlite_wasm_rs::sqlite3_libversion_number() } }
