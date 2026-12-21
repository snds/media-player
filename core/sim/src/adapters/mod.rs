//! The surface adapter contract in `core/sim` (core/05 section 5, CORE-127, CORE-128).
//!
//! - [`fakes`]: one fake per adapter, built from the capabilities it should report. Each can be
//!   told to break a rule ([`fakes::Faults`]), so the suites are shown to catch it.
//! - [`contract`]: one suite per adapter. A real adapter, wrapped as the Rust trait, must come
//!   back with no [`contract::Violation`].

pub mod contract;
pub mod fakes;
