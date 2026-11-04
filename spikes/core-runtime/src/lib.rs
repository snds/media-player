//! Throwaway spike for CORE-095 and APL-003. Not product code.
pub mod model;
pub mod update;

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::*;
#[cfg(not(target_arch = "wasm32"))]
uniffi::setup_scaffolding!();

#[cfg(target_arch = "wasm32")]
mod wasm;

pub fn home_path(scenario: &str) -> String {
    format!("/api/home?scenario={scenario}")
}
pub fn remove_path(item_id: &str) -> String {
    format!("/api/continue-watching/{item_id}/remove")
}
