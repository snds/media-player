//! Converts video: the FFmpeg supervisor, hardware detection, tone mapping and HLS transcode
//! sessions (SRV-070, SRV-071, the tone-map route for SRV-077, and the transcode half of SRV-074),
//! and live Dolby Vision profile 7 to 8.1 during a remux ([`dv_remux`], SRV-249), as a whole-film
//! session with seek ([`dv_session`], SRV-081), or as one Matroska stream that keeps TrueHD
//! ([`dv_matroska`], SRV-264). The same whole-film session with no rewriter is the plain remux, with the
//! sound copied or converted ([`plain_remux`], SRV-074, SRV-079), and the same Matroska stream with no
//! rewriter is the plain copy that keeps TrueHD ([`plain_matroska`], SRV-283).
//!
//! The server only ever starts FFmpeg as a separate program, and it doesn't assume what that
//! program can do. [`SelfTest`] runs a real short encode on every encoder, so a broken driver gets
//! flagged, and [`SelfTest::abilities`] turns the results into the `ServerAbilities` the shared
//! decision engine plans with.
//!
//! The usual path: [`SelfTest::run`] at startup, `core_decision::decide` with those abilities, then
//! [`session::SessionManager::start_from_plan`], which picks the route the plan calls for.
//! `mp-api`'s `POST /api/v1/playback/sessions` is the real path through all that (SRV-060). It also knows
//! which plans `start_from_plan` has no route for.
//!
//! What runs here was tested on one Mac with VideoToolbox and OpenH264. The Intel, NVIDIA, AMD and
//! Rockchip arguments are written from FFmpeg's public documentation and have never run. See
//! `spikes/server-transcode/RESULT.md`.

pub mod cache;
pub mod colour;
pub mod dv_index;
pub mod dv_matroska;
pub mod dv_remux;
pub mod dv_session;
pub mod encoders;
pub mod ffmpeg;
pub mod fmp4;
pub mod http;
pub mod pipeline;
pub mod plain_matroska;
pub mod plain_remux;
pub mod session;
pub mod supervisor;
#[doc(hidden)]
pub mod testing;
pub mod tonemap;

pub use cache::{CacheLimits, CacheUsage, SegmentCache};
pub use dv_index::{Boundaries, SegmentPlan};
pub use dv_matroska::{
    DvMatroskaSession, LiveStream, MatroskaConfig, MatroskaRoute, MatroskaSession, StreamFailure,
    StreamStatus, StreamStopper,
};
pub use dv_remux::{DvJob, DvRemux, DvRemuxConfig, DvRemuxError};
pub use dv_session::{DvSession, DvSessionConfig, IndependentClaim, RemuxRoute, RemuxSession};
pub use encoders::{Backend, EncoderInfo, EncoderResult, EncoderStatus, SelfTest};
pub use ffmpeg::{BuildInfo, FfmpegError, FfmpegTools, Licence};
pub use pipeline::{Job, PlanError};
pub use plain_matroska::PlainMatroskaJob;
pub use plain_remux::PlainJob;
pub use session::{ActiveSession, PlanRoute, Session, SessionConfig, SessionError, SessionManager};
pub use supervisor::{EncodeProgress, ProcessState, Supervised, SupervisorConfig};
