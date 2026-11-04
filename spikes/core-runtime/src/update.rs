//! The one `update`. Pure: no I/O, no clock, no platform code. Every surface runs this file.
use crate::model::*;

/// Everything `update` can receive: user intents plus effect results.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    User(Action),
    HomeFetched { generation: u64, result: Result<WireHome, String> },
    RemoveDone { item_id: String, result: Result<(), String> },
}

/// Work `update` asks for. The host runs it and feeds the result back as a `Msg`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    FetchHome { generation: u64 },
    PostRemove { item_id: String },
}

/// The whole app state: the view-state plus what the core must remember to build it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppState {
    pub home: HomeState,
    pub wire: Option<WireHome>,
    pub removed: Vec<String>,
    pub generation: u64,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            home: HomeState { status: LoadStatus::Idle, profile: None, rails: vec![], banner: None },
            wire: None,
            removed: vec![],
            generation: 0,
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

/// `update(msg, state) -> (state, effects)`.
pub fn update(msg: Msg, mut s: AppState) -> (AppState, Vec<Effect>) {
    let mut effects = vec![];
    match msg {
        Msg::User(Action::Start) | Msg::User(Action::Refresh) => {
            s.generation += 1;
            s.removed.clear();
            s.home.status = LoadStatus::Loading;
            s.home.banner = None;
            effects.push(Effect::FetchHome { generation: s.generation });
        }
        Msg::User(Action::OpenDetails { item_id }) => {
            let title = s
                .wire
                .as_ref()
                .and_then(|w| w.items.iter().find(|i| i.id == item_id))
                .map(|i| i.title.clone())
                .unwrap_or(item_id);
            s.home.banner = Some(format!("Opening {title}"));
        }
        Msg::User(Action::RemoveFromContinueWatching { item_id }) => {
            // Optimistic: the card leaves now, the server hears about it afterwards.
            s.removed.push(item_id.clone());
            s.home.rails = build_rails(s.wire.as_ref(), &s.removed);
            effects.push(Effect::PostRemove { item_id });
        }
        Msg::HomeFetched { generation, .. } if generation != s.generation => {
            // Latest wins: a slow answer to an old refresh is dropped (core/01 §6).
        }
        Msg::HomeFetched { result: Ok(wire), .. } => {
            s.home.status = LoadStatus::Fresh;
            s.home.profile = Some(ProfileChip { name: wire.profile_name.clone(), is_child: wire.is_child });
            s.wire = Some(wire);
            s.home.rails = build_rails(s.wire.as_ref(), &s.removed);
        }
        Msg::HomeFetched { result: Err(_), .. } => {
            s.home.status = LoadStatus::Failed { text: "Can't reach your server.".into(), retryable: true };
        }
        Msg::RemoveDone { result: Ok(()), .. } => {}
        Msg::RemoveDone { item_id, result: Err(_) } => {
            s.removed.retain(|i| *i != item_id);
            s.home.rails = build_rails(s.wire.as_ref(), &s.removed);
            s.home.banner = Some("Couldn't remove that. It's back in the list.".into());
        }
    }
    (s, effects)
}

fn build_rails(wire: Option<&WireHome>, removed: &[String]) -> Vec<Rail> {
    let Some(w) = wire else { return vec![] };

    // Continue Watching: started, not finished, not removed, latest first.
    let mut cw: Vec<&WireItem> = w
        .items
        .iter()
        .filter(|i| i.watched_min > 0 && i.watched_min * 100 < i.runtime_min * 95)
        .filter(|i| !removed.contains(&i.id))
        .collect();
    cw.sort_by(|a, b| b.last_watched.cmp(&a.last_watched).then(a.id.cmp(&b.id)));

    // Recently Added: never started, newest first.
    let mut fresh: Vec<&WireItem> = w.items.iter().filter(|i| i.watched_min == 0).collect();
    fresh.sort_by(|a, b| b.added.cmp(&a.added).then(a.id.cmp(&b.id)));

    let mut rails = vec![];
    if !cw.is_empty() {
        rails.push(rail("continue", "Continue Watching", RailKind::ContinueWatching, &cw));
    }
    if !fresh.is_empty() {
        rails.push(rail("recent", "Recently Added", RailKind::RecentlyAdded, &fresh));
    }
    // Only the "big" scenario has these. They measure the cost of a large snapshot.
    for n in 0..w.extra_rails {
        let all: Vec<&WireItem> = w.items.iter().collect();
        rails.push(rail(&format!("library-{n}"), &format!("Library {n}"), RailKind::Library, &all));
    }
    rails
}

fn rail(id: &str, title: &str, kind: RailKind, items: &[&WireItem]) -> Rail {
    let total = items.len();
    let items = items.iter().enumerate().map(|(n, i)| card(i, &kind, n + 1, total)).collect();
    Rail { id: id.into(), title: title.into(), kind, items }
}

fn card(i: &WireItem, kind: &RailKind, pos: usize, total: usize) -> CardModel {
    let started = i.watched_min > 0;
    let left = i.runtime_min.saturating_sub(i.watched_min);
    let progress = started.then(|| Progress {
        percent: (i.watched_min * 100 / i.runtime_min.max(1)) as u8,
        label: format!("{left} min left"),
    });
    let a11y = match started {
        true => format!("{}, {}, {}, {left} minutes left, {pos} of {total}", i.title, i.kind, i.year),
        false => format!("{}, {}, {}, {pos} of {total}", i.title, i.kind, i.year),
    };
    let context = match kind {
        RailKind::ContinueWatching => vec![Action::RemoveFromContinueWatching { item_id: i.id.clone() }],
        _ => vec![],
    };
    CardModel {
        item_id: i.id.clone(),
        title: i.title.clone(),
        subtitle: Some(format!("{} · {}", i.year, cap(&i.kind))),
        art_color: i.color.clone(),
        progress,
        badges: i.badges.clone(),
        primary: Action::OpenDetails { item_id: i.id.clone() },
        primary_label: if started { "Resume".into() } else { "Play".into() },
        context,
        a11y,
    }
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// The canonical bytes of a view-state. Equal digests mean byte-equal JSON.
pub fn canonical_json(h: &HomeState) -> String {
    serde_json::to_string(h).expect("view-state always serialises")
}

/// FNV-1a 64. Enough to compare one spike's snapshots; not a security hash.
pub fn digest(h: &HomeState) -> String {
    let mut x: u64 = 0xcbf29ce484222325;
    for b in canonical_json(h).as_bytes() {
        x ^= *b as u64;
        x = x.wrapping_mul(0x100000001b3);
    }
    format!("{x:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, watched: u32, last: u64, added: u64) -> WireItem {
        WireItem {
            id: id.into(),
            title: id.to_uppercase(),
            kind: "film".into(),
            year: 2021,
            color: "#123456".into(),
            runtime_min: 100,
            watched_min: watched,
            last_watched: last,
            added,
            badges: vec![],
        }
    }
    fn wire() -> WireHome {
        WireHome {
            profile_name: "Sean".into(),
            is_child: false,
            extra_rails: 0,
            items: vec![item("a", 10, 1, 1), item("b", 50, 9, 2), item("done", 99, 5, 3), item("new", 0, 0, 9)],
        }
    }
    fn loaded() -> AppState {
        let (s, fx) = update(Msg::User(Action::Start), AppState::new());
        assert_eq!(fx, vec![Effect::FetchHome { generation: 1 }]);
        assert_eq!(s.home.status, LoadStatus::Loading);
        update(Msg::HomeFetched { generation: 1, result: Ok(wire()) }, s).0
    }

    #[test]
    fn orders_continue_watching_and_hides_finished() {
        let s = loaded();
        let ids: Vec<_> = s.home.rails[0].items.iter().map(|c| c.item_id.as_str()).collect();
        assert_eq!(ids, ["b", "a"]);
        assert_eq!(s.home.rails[1].items[0].item_id, "new");
        assert_eq!(s.home.rails[0].items[0].a11y, "B, film, 2021, 50 minutes left, 1 of 2");
    }
    #[test]
    fn stale_answers_are_dropped() {
        let (s, _) = update(Msg::User(Action::Refresh), loaded());
        let before = s.clone();
        let (s, fx) = update(Msg::HomeFetched { generation: 1, result: Err("late".into()) }, s);
        assert_eq!(s, before);
        assert!(fx.is_empty());
    }
    #[test]
    fn remove_is_optimistic_and_rolls_back() {
        let item_id = "b".to_string();
        let (s, fx) = update(Msg::User(Action::RemoveFromContinueWatching { item_id: item_id.clone() }), loaded());
        assert_eq!(fx, vec![Effect::PostRemove { item_id: item_id.clone() }]);
        assert_eq!(s.home.rails[0].items.len(), 1);
        let (s, _) = update(Msg::RemoveDone { item_id, result: Err("x".into()) }, s);
        assert_eq!(s.home.rails[0].items.len(), 2);
        assert!(s.home.banner.is_some());
    }
    #[test]
    fn failure_is_view_state_not_an_exception() {
        let (s, _) = update(Msg::User(Action::Start), AppState::new());
        let (s, _) = update(Msg::HomeFetched { generation: 1, result: Err("refused".into()) }, s);
        assert!(matches!(s.home.status, LoadStatus::Failed { retryable: true, .. }));
    }
    #[test]
    fn update_is_deterministic() {
        assert_eq!(digest(&loaded().home), digest(&loaded().home));
    }
}
