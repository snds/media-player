//! The scenario simulator (CORE-036). Seeded, so a run replays exactly.
//!
//! - [`rng`]: the in-house random generator.
//! - [`oracle`]: a second, naive implementation of the rules, to check the real one.
//! - [`scenario`]: the matrix of scenarios, including deliberately wrong rules.
//! - [`world`]: runs one scenario, using the real engine, then judges it.
//! - [`attacks`]: small hand-written stories, each a single rule under attack.
//! - [`adapters`]: a fake for each surface adapter, and the contract suites a real one must
//!   pass (CORE-127, CORE-128).

pub mod adapters;
pub mod attacks;
pub mod oracle;
pub mod rng;
pub mod scenario;
pub mod world;
