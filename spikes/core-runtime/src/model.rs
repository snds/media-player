//! The view-state: what is on the home screen, never how it looks (core/01 §4.2).
//! These types are the single definition. UniFFI derives Swift and Kotlin from them;
//! serde gives the browser the same shape as JSON.
use serde::{Deserialize, Serialize};

macro_rules! record {
    ($($item:item)*) => { $(
        #[cfg_attr(not(target_arch = "wasm32"), derive(uniffi::Record))]
        #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
        $item
    )* };
}
macro_rules! union {
    ($($item:item)*) => { $(
        #[cfg_attr(not(target_arch = "wasm32"), derive(uniffi::Enum))]
        #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
        $item
    )* };
}

union! {
    /// What the user or system asked for. Effect results are private `Msg`s, see update.rs.
    pub enum Action {
        Start,
        Refresh,
        OpenDetails { item_id: String },
        RemoveFromContinueWatching { item_id: String },
    }

    pub enum LoadStatus {
        Idle,
        Loading,
        Fresh,
        /// Screen-level errors live in view-state, not exceptions (core/01 §8.1).
        Failed { text: String, retryable: bool },
    }

    pub enum RailKind {
        ContinueWatching,
        RecentlyAdded,
        Library,
    }

    pub enum ScreenId {
        Home,
    }
}

record! {
    pub struct Progress {
        pub percent: u8,
        pub label: String,
    }

    pub struct CardModel {
        pub item_id: String,
        pub title: String,
        pub subtitle: Option<String>,
        pub art_color: String,
        pub progress: Option<Progress>,
        pub badges: Vec<String>,
        pub primary: Action,
        pub primary_label: String,
        pub context: Vec<Action>,
        pub a11y: String,
    }

    pub struct Rail {
        pub id: String,
        pub title: String,
        pub kind: RailKind,
        pub items: Vec<CardModel>,
    }

    pub struct ProfileChip {
        pub name: String,
        pub is_child: bool,
    }

    pub struct HomeState {
        pub status: LoadStatus,
        pub profile: Option<ProfileChip>,
        pub rails: Vec<Rail>,
        pub banner: Option<String>,
    }

    pub struct HomeSnapshot {
        pub version: u64,
        pub state: HomeState,
    }

    pub struct CoreConfig {
        pub server_url: String,
        /// "small" is the screen in the screenshots; "big" is 6 rails of 20 cards.
        pub scenario: String,
    }
}

// What the fake server sends. It is not the view-state: `update` turns one into the other.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireItem {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub year: u16,
    pub color: String,
    pub runtime_min: u32,
    #[serde(default)]
    pub watched_min: u32,
    #[serde(default)]
    pub last_watched: u64,
    #[serde(default)]
    pub added: u64,
    #[serde(default)]
    pub badges: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireHome {
    pub profile_name: String,
    pub is_child: bool,
    pub items: Vec<WireItem>,
    #[serde(default)]
    pub extra_rails: u32,
}
