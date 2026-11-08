//! The shared fake server, and timing that records instead of waiting.
//!
//! The loopback server lives in `core/sim/server` (CORE-090), so the client's tests and the
//! scenario harness use one fake, not two.

#![allow(dead_code, unused_imports)]

pub use core_sim_server::http::{FakeServer, Reply, Seen, closed_address, json, problem};

use core_api_client::retry::{Jitter, Sleeper};
use core_capabilities::{
    AudioOutputReport, AudioRoute, CAPS_SCHEMA_VERSION, DeviceCaps, DeviceClass, DeviceModel,
    DisplayCapsReport, DisplayMode, DisplaySource, DynamicRange, Fact, Provenance, SwitchPolicy,
    Tri,
};
use core_mediainfo::Rational;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Always picks the top of the range, so waits are predictable.
pub struct TopOfRange;

impl Jitter for TopOfRange {
    fn pick(&self, max_ms: u64) -> u64 {
        max_ms
    }
}

/// Writes each wait down instead of sleeping.
#[derive(Clone, Default)]
pub struct Waits(pub Arc<Mutex<Vec<Duration>>>);

impl Waits {
    pub fn taken(&self) -> Vec<Duration> {
        self.0.lock().unwrap().clone()
    }
}

impl Sleeper for Waits {
    fn sleep(&self, how_long: Duration) {
        self.0.lock().unwrap().push(how_long);
    }
}

/// A small, made-up capability report. Its content doesn't matter here, only that it
/// arrives in `core_capabilities::DeviceCaps` serde form.
pub fn caps() -> DeviceCaps {
    let mode = DisplayMode {
        width: 1920,
        height: 1080,
        refresh: Rational::new(60, 1),
        dynamic_range: DynamicRange::Sdr,
    };
    DeviceCaps {
        schema_version: CAPS_SCHEMA_VERSION,
        surface: "test".to_owned(),
        device_class: DeviceClass::App,
        model: DeviceModel::default(),
        engines: vec![],
        display: DisplayCapsReport {
            hdr_accepted: vec![],
            converts_hdr_for_sdr: Fact::not_checked(),
            current: mode,
            modes: vec![mode],
            switching: SwitchPolicy::None,
            peak_nits: None,
            source: DisplaySource::Unknown,
        },
        audio_out: AudioOutputReport {
            route: AudioRoute::Speaker,
            passthrough: vec![],
            pcm_max_channels: Fact::new(2, Tri::Yes, Provenance::Probe),
            spatial: Fact::not_claimed(),
            mat_available: Fact::not_claimed(),
            latency_ms: None,
        },
        quirks_applied: vec![],
        probed_at_ms: 1_000,
        caps_version: 1,
    }
}
