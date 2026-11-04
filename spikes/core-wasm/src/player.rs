//! Stand-in for core `player`: engine-agnostic state machine and on-screen control model.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PlayerState { Idle, Preparing { item: u64 }, Buffering { pos_ms: u64, pct: u8 }, Playing { pos_ms: u64 }, Paused { pos_ms: u64 }, Seeking { from_ms: u64, to_ms: u64 }, Ended, Failed { code: String, retries: u8 } }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PlayerEvent { Load { item: u64 }, Ready, Tick { pos_ms: u64 }, Stall, Resume, Pause, Play, SeekTo { ms: u64 }, SeekDone { ms: u64 }, Finished, Error { code: String }, Retry, Stop }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Osd { pub title: String, pub pos_ms: u64, pub dur_ms: u64, pub left: String, pub skip_intro: bool, pub skip_credits: bool, pub up_next: Option<u64>, pub chapter: Option<u32>, pub controls: Vec<String> }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Marker { pub kind: String, pub start_ms: u64, pub end_ms: u64 }

pub fn step(s: &PlayerState, e: &PlayerEvent) -> PlayerState {
    use PlayerEvent as E; use PlayerState as S;
    match (s, e) {
        (_, E::Stop) => S::Idle,
        (_, E::Load { item }) => S::Preparing { item: *item },
        (S::Preparing { .. }, E::Ready) => S::Playing { pos_ms: 0 },
        (S::Playing { pos_ms }, E::Tick { pos_ms: p }) => S::Playing { pos_ms: (*pos_ms).max(*p) },
        (S::Playing { pos_ms }, E::Stall) => S::Buffering { pos_ms: *pos_ms, pct: 0 },
        (S::Buffering { pos_ms, .. }, E::Resume) => S::Playing { pos_ms: *pos_ms },
        (S::Playing { pos_ms }, E::Pause) => S::Paused { pos_ms: *pos_ms },
        (S::Paused { pos_ms }, E::Play) => S::Playing { pos_ms: *pos_ms },
        (S::Playing { pos_ms } | S::Paused { pos_ms } | S::Buffering { pos_ms, .. }, E::SeekTo { ms }) => S::Seeking { from_ms: *pos_ms, to_ms: *ms },
        (S::Seeking { .. }, E::SeekDone { ms }) => S::Playing { pos_ms: *ms },
        (S::Playing { .. } | S::Buffering { .. }, E::Finished) => S::Ended,
        (S::Failed { code, retries }, E::Retry) if *retries < 3 => S::Failed { code: code.clone(), retries: retries + 1 },
        (S::Failed { .. }, E::Ready) => S::Playing { pos_ms: 0 },
        (_, E::Error { code }) => S::Failed { code: code.clone(), retries: 0 },
        (s, _) => s.clone(),
    }
}
pub fn osd(s: &PlayerState, title: &str, dur_ms: u64, markers: &[Marker], next: Option<u64>) -> Osd {
    let pos_ms = match s { PlayerState::Playing { pos_ms } | PlayerState::Paused { pos_ms } | PlayerState::Buffering { pos_ms, .. } => *pos_ms, PlayerState::Seeking { to_ms, .. } => *to_ms, _ => 0 };
    let in_m = |k: &str| markers.iter().any(|m| m.kind == k && pos_ms >= m.start_ms && pos_ms < m.end_ms);
    let credits = in_m("credits");
    let mut controls = vec!["play_pause".to_owned(), "seek".to_owned(), "audio".to_owned(), "subtitles".to_owned(), "details".to_owned()];
    if next.is_some() { controls.push("next".to_owned()); }
    Osd { title: title.to_owned(), pos_ms, dur_ms, left: format!("{} min left", dur_ms.saturating_sub(pos_ms) / 60_000), skip_intro: in_m("intro"), skip_credits: credits, up_next: if credits { next } else { None }, chapter: None, controls }
}
