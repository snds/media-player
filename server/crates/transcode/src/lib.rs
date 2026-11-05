//! Converts video: the FFmpeg supervisor, hardware detection, tone mapping and HLS transcode
//! sessions (SRV-070, SRV-071, the tone-map route for SRV-077, and the transcode half of SRV-074).
//!
//! The server only ever starts FFmpeg as a separate program, and it doesn't assume what that
//! program can do. [`SelfTest`] runs a real short encode on every encoder, so a broken driver gets
//! flagged, and [`SelfTest::abilities`] turns the results into the `ServerAbilities` the shared
//! decision engine plans with.
//!
//! The usual path: [`SelfTest::run`] at startup, `core_decision::decide` with those abilities, then
//! [`pipeline::Job::from_plan`] and [`session::Session::start`].
//!
//! What runs here was tested on one Mac with VideoToolbox and OpenH264. The Intel, NVIDIA, AMD and
//! Rockchip arguments are written from FFmpeg's public documentation and have never run. See
//! `spikes/server-transcode/RESULT.md`.

pub mod colour;
pub mod encoders;
pub mod ffmpeg;
pub mod http;
pub mod pipeline;
pub mod session;
pub mod supervisor;
pub mod tonemap;

pub use encoders::{Backend, EncoderInfo, EncoderResult, EncoderStatus, SelfTest};
pub use ffmpeg::{BuildInfo, FfmpegError, FfmpegTools, Licence};
pub use pipeline::{Job, PlanError};
pub use session::{Session, SessionConfig, SessionError, SessionManager};
pub use supervisor::{ProcessState, Supervised, SupervisorConfig};
