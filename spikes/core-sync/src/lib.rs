//! CORE-003 spike: a hybrid logical clock (HLC) event log with the per-field
//! merge rules from plans/02 §5.4 and engineering/core/03 §4.1, tested under a
//! seeded simulation of 3 devices and a server. Throwaway code.
pub mod attacks;
pub mod hlc;
pub mod merge;
pub mod rng;
pub mod sim;
