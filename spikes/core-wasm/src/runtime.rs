//! Stand-in for core `runtime`: action, update, effects; versioned change events.
use crate::capabilities::*;
use crate::decision;
use crate::i18n::I18n;
use crate::mediainfo::*;
use crate::player::{self, Marker, PlayerEvent, PlayerState};
use crate::screens::{self, *};
use crate::search::{Doc, Index};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "t")]
pub enum Action {
    AppForegrounded, AppBackgrounded, NetworkChanged { remote: bool }, DisplayChanged { hdr: bool },
    Screen { screen: String, action: Value }, Navigate { route: Route }, Back, DeepLink { url: String },
    LoadLibrary { items: Vec<Doc> }, Search { q: String }, Player { event: PlayerEvent }, Decide { media: Value },
    #[cfg(feature = "full")] SyncEvent { ev: crate::full_extra::SyncEvent },
    #[cfg(feature = "full")] Download { op: crate::full_extra::DownloadOp },
}
pub struct Core {
    pub st: Screens, pub versions: BTreeMap<String, u64>, pub routes: Vec<Route>, pub index: Index, pub player: PlayerState, pub markers: Vec<Marker>,
    pub caps: DeviceCaps, pub policy: decision::Policy, pub i18n: I18n, pub effects: VecDeque<String>, pub kv: BTreeMap<String, String>, pub last_plan: Option<decision::PlaybackPlan>,
    pub log: VecDeque<String>,
    #[cfg(feature = "full")] pub sync: crate::full_extra::SyncLog,
    #[cfg(feature = "full")] pub downloads: crate::full_extra::Downloads,
}
fn bump(v: &mut BTreeMap<String, u64>, k: &str) { *v.entry(k.to_owned()).or_default() += 1; }

impl Core {
    pub fn new(cfg: &Value) -> Self {
        let surface = match cfg.get("surface").and_then(Value::as_str).unwrap_or("webos") { "tizen" => SurfaceId::Tizen, "vega" => SurfaceId::Vega, _ => SurfaceId::Webos };
        let year = cfg.get("year").and_then(Value::as_u64).unwrap_or(2021) as u16;
        let model = cfg.get("model").and_then(Value::as_str).unwrap_or("unknown");
        Core {
            st: Screens::default(), versions: BTreeMap::new(), routes: vec![Route::Home], index: Index::default(), player: PlayerState::Idle, markers: vec![],
            caps: model_table(surface, year, model), policy: decision::Policy::default(), i18n: I18n::new(), effects: VecDeque::new(), kv: BTreeMap::new(), last_plan: None, log: VecDeque::new(),
            #[cfg(feature = "full")] sync: Default::default(), #[cfg(feature = "full")] downloads: Default::default(),
        }
    }
    pub fn dispatch(&mut self, a: Action) -> Result<(), String> {
        if self.log.len() >= 256 { self.log.pop_front(); }
        self.log.push_back(format!("{:?}", std::mem::discriminant(&a)));
        match a {
            Action::AppForegrounded => { self.effects.push_back("sync:pull".into()); bump(&mut self.versions, "home"); }
            Action::AppBackgrounded => self.effects.push_back("store:flush".into()),
            Action::NetworkChanged { remote } => { self.caps.network.remote = remote; self.caps.caps_version += 1; }
            Action::DisplayChanged { hdr } => { self.caps.display.current.range = if hdr { HdrFormat::Hdr10 } else { HdrFormat::Sdr }; self.caps.caps_version += 1; }
            Action::Screen { screen, action } => {
                for e in screens::dispatch_screen(&screen, action, &mut self.st)? { self.effects.push_back(e); }
                bump(&mut self.versions, &screen);
            }
            Action::Navigate { route } => { self.routes.push(route); if self.routes.len() > 64 { self.routes.remove(0); } bump(&mut self.versions, "nav"); }
            Action::Back => { if self.routes.len() > 1 { self.routes.pop(); } bump(&mut self.versions, "nav"); }
            Action::DeepLink { url } => { let r = parse_deep_link(&url).ok_or_else(|| format!("bad link {url}"))?; self.routes.push(r); bump(&mut self.versions, "nav"); }
            Action::LoadLibrary { items } => { for d in items { self.index.add(d); } bump(&mut self.versions, "find"); }
            Action::Search { q } => {
                let hits = self.index.query(&q, 30);
                self.st.find.query = q;
                self.st.find.facets = BTreeMap::from([("hits".to_owned(), hits.len() as u32)]);
                self.st.find.popular = hits.into_iter().map(|h| Card { item: h.id, title: h.title.clone(), subtitle: None, art: Art::default(), progress: None, badges: vec![], primary: Intent::Navigate { route: Route::Details { item: h.id } }, context: vec![], a11y: h.title }).collect();
                bump(&mut self.versions, "find");
            }
            Action::Player { event } => {
                self.player = player::step(&self.player, &event);
                let o = player::osd(&self.player, "Now playing", 7_200_000, &self.markers, Some(1));
                self.st.player_ui.pos_ms = o.pos_ms; self.st.player_ui.dur_ms = o.dur_ms; self.st.player_ui.skip = if o.skip_intro { Some("intro".to_owned()) } else { None };
                bump(&mut self.versions, "player_ui");
            }
            Action::Decide { media } => {
                let m = from_probe(&media)?;
                let plan = decision::decide(&self.caps, &m, &self.policy, &decision::UserChoice { item_url: "https://srv/item".into(), preferred_langs: vec!["en".into()], sub_langs: vec!["en".into()], ..Default::default() })?;
                self.st.details.tracks = plan.reasons.iter().map(|r| format!("{:?}", r.code)).collect();
                self.last_plan = Some(plan);
                bump(&mut self.versions, "details");
            }
            #[cfg(feature = "full")]
            Action::SyncEvent { ev } => { self.sync.apply(ev); bump(&mut self.versions, "home"); }
            #[cfg(feature = "full")]
            Action::Download { op } => { self.downloads.apply(op); bump(&mut self.versions, "downloads"); }
        }
        Ok(())
    }
    pub fn snapshot(&self, screen: &str) -> Result<String, String> {
        match screen {
            "nav" => serde_json::to_string(&self.routes).map_err(|e| e.to_string()),
            "versions" => serde_json::to_string(&self.versions).map_err(|e| e.to_string()),
            "plan" => serde_json::to_string(&self.last_plan).map_err(|e| e.to_string()),
            "player" => serde_json::to_string(&self.player).map_err(|e| e.to_string()),
            s => screens::snapshot_screen(s, &self.st),
        }
    }
    pub fn stats(&self) -> Value { json!({"docs": self.index.len(), "screens": SCREEN_NAMES.len(), "versions": self.versions.len(), "effects": self.effects.len()}) }
}
