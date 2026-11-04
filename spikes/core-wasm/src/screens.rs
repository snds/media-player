//! Stand-in for core `screens`, `nav`, `flags`, `profiles`, `errors` and `media-browse`.
//! A macro stamps out one view-state and reducer per golden-path screen. It models generated
//! serde and match code, not product behaviour. Each screen gets its own monomorphised serde code.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Art { pub poster: Option<String>, pub backdrop: Option<String>, pub logo: Option<String>, pub colour: Option<u32> }
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Msg { pub key: String, pub args: BTreeMap<String, Value> }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Intent { Navigate { route: Route }, Back, Play { item: u64, from_ms: Option<u64> }, Dispatch { action: String } }
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Route { Home, Library { id: u32 }, Details { item: u64 }, Season { show: u64, n: u16 }, Person { id: u64 }, Search { q: Option<String> }, Player { session: u64 }, Settings { section: String }, Profiles, Pairing, Downloads, Diagnostics { session: Option<u64> }, Music { sub: String } }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Card { pub item: u64, pub title: String, pub subtitle: Option<Msg>, pub art: Art, pub progress: Option<f32>, pub badges: Vec<String>, pub primary: Intent, pub context: Vec<String>, pub a11y: String }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rail { pub id: String, pub title: Msg, pub kind: String, pub items: Vec<Card>, pub more: Option<Intent> }
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub enum LoadStatus { #[default] Fresh, Cached { age_s: u32 }, Offline, Error { code: String, retryable: bool } }

pub fn parse_deep_link(url: &str) -> Option<Route> {
    let path = url.split("://").nth(1).map(|x| x.split_once('/').map(|t| t.1).unwrap_or("")).unwrap_or(url.trim_start_matches('/'));
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let mut seg = path.split('/');
    let q: BTreeMap<&str, &str> = query.split('&').filter_map(|p| p.split_once('=')).collect();
    match (seg.next()?, seg.next()) {
        ("", _) | ("home", _) => Some(Route::Home),
        ("item", Some(id)) => Some(Route::Details { item: id.parse().ok()? }),
        ("play", Some(id)) => { let _t = q.get("t"); Some(Route::Player { session: id.parse().ok()? }) }
        ("search", _) => Some(Route::Search { q: q.get("q").map(|s| (*s).to_owned()) }),
        ("settings", s) => Some(Route::Settings { section: s.unwrap_or("general").to_owned() }),
        ("pair", _) => Some(Route::Pairing),
        ("downloads", _) => Some(Route::Downloads),
        ("library", Some(id)) => Some(Route::Library { id: id.parse().ok()? }),
        _ => None,
    }
}

macro_rules! screens {
    ($($m:ident $state:ident $action:ident { $($f:ident : $t:ty),* $(,)? })*) => {
        $(
        pub mod $m {
            use super::*;
            #[derive(Clone, Debug, Serialize, Deserialize, Default)]
            pub struct $state { pub status: LoadStatus, pub version: u64, pub title: Msg, pub rails: Vec<Rail>, $(pub $f: $t,)* }
            #[derive(Clone, Debug, Serialize, Deserialize)]
            pub enum $action { Open { id: Option<u64> }, Loaded { data: Value }, Failed { code: String, retryable: bool }, Refresh, Select { index: u32 }, SetFilter { name: String, value: String }, Clear, Toggle { name: String } }
            pub fn update(s: &mut $state, a: $action) -> Vec<String> {
                s.version += 1;
                match a {
                    $action::Open { id } => { s.status = LoadStatus::Cached { age_s: 0 }; vec![format!("{}:fetch:{}", stringify!($m), id.unwrap_or(0))] }
                    $action::Loaded { data } => {
                        match serde_json::from_value::<$state>(data) {
                            Ok(mut n) => { n.version = s.version; n.status = LoadStatus::Fresh; *s = n; vec![] }
                            Err(e) => { s.status = LoadStatus::Error { code: format!("DATA.DECODE {e}"), retryable: false }; vec![] }
                        }
                    }
                    $action::Failed { code, retryable } => { s.status = LoadStatus::Error { code, retryable }; if retryable { vec![format!("{}:retry", stringify!($m))] } else { vec![] } }
                    $action::Refresh => vec![format!("{}:refresh", stringify!($m))],
                    $action::Select { index } => { if (index as usize) < s.rails.len() { s.rails.rotate_left(index as usize); } vec![] }
                    $action::SetFilter { name, value } => vec![format!("{}:filter:{}={}", stringify!($m), name, value)],
                    $action::Clear => { s.rails.clear(); vec![] }
                    $action::Toggle { name } => vec![format!("{}:toggle:{}", stringify!($m), name)],
                }
            }
        }
        )*
        pub fn dispatch_screen(screen: &str, action: Value, st: &mut Screens) -> Result<Vec<String>, String> {
            match screen {
                $(stringify!($m) => Ok($m::update(&mut st.$m, serde_json::from_value(action).map_err(|e| e.to_string())?)),)*
                _ => Err(format!("unknown screen {screen}")),
            }
        }
        pub fn snapshot_screen(screen: &str, st: &Screens) -> Result<String, String> {
            match screen {
                $(stringify!($m) => serde_json::to_string(&st.$m).map_err(|e| e.to_string()),)*
                _ => Err(format!("unknown screen {screen}")),
            }
        }
        #[derive(Default)]
        pub struct Screens { $(pub $m: $m::$state,)* }
        pub const SCREEN_NAMES: &[&str] = &[$(stringify!($m)),*];
    };
}

screens! {
    home HomeState HomeAction { profile: Option<String>, banner: Option<Msg>, continue_row: Vec<Card> }
    onboarding OnboardingState OnboardingAction { servers: Vec<String>, permission: Option<bool>, step: u8, hint: Option<Msg> }
    pairing PairingState PairingAction { code: String, qr: String, expires_s: u32, attempts: u8 }
    profiles ProfilesState ProfilesAction { names: Vec<String>, ask_on_launch: bool, pin_needed: bool, child: Vec<bool> }
    library LibraryState LibraryAction { sort: String, filters: BTreeMap<String, String>, total: u64, page: u32 }
    find FindState FindAction { query: String, recents: Vec<String>, popular: Vec<Card>, facets: BTreeMap<String, u32> }
    details DetailsState DetailsAction { item: u64, overview: String, versions: Vec<String>, tracks: Vec<String>, primary: Option<Msg>, cast: Vec<String>, hint: Option<Msg> }
    season SeasonState SeasonAction { show: u64, number: u16, episodes: Vec<Card>, watched: Vec<u64> }
    person PersonState PersonAction { name: String, roles: Vec<Card>, born: Option<u16> }
    player_ui PlayerUiState PlayerUiAction { pos_ms: u64, dur_ms: u64, audio: Vec<String>, subs: Vec<String>, chapters: Vec<u64>, skip: Option<String>, details: BTreeMap<String, String> }
    finish FinishState FinishAction { next: Option<Card>, countdown_s: u8, rate: bool, return_to: Option<Route> }
    handoff HandoffState HandoffAction { from_device: String, pos_ms: u64, accept: Option<bool>, targets: Vec<String> }
    remote RemoteState RemoteAction { targets: Vec<String>, connected: Option<String>, latency_ms: Option<u16> }
    music MusicState MusicAction { queue: Vec<Card>, shuffle: bool, repeat: u8, now: Option<u64>, gapless: bool }
    kids KidsState KidsAction { ceiling: Option<String>, libraries: Vec<u32>, windows: Vec<(u16, u16)>, locked: bool }
    settings SettingsState SettingsAction { schema: BTreeMap<String, Value>, values: BTreeMap<String, Value>, scope: String, dirty: Vec<String> }
    diagnostics DiagnosticsState DiagnosticsAction { timeline: Vec<(u64, String)>, caps_dump: Option<Value>, classifier: Option<String> }
    media_browse MediaBrowseState MediaBrowseAction { tree: BTreeMap<String, Vec<u64>>, now_playing: Option<u64>, recent: Vec<Card> }
    errors ErrorsState ErrorsAction { code: String, severity: u8, retryable: bool, user: Msg, admin: Option<Msg>, fix: Option<String>, correlation: String }
    flags FlagsState FlagsAction { build: Vec<String>, surface: BTreeMap<String, bool>, server: BTreeMap<String, bool>, kill: Vec<String> }
}
