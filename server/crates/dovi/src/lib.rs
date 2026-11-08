//! Dolby Vision profile 7 to 8.1, one frame at a time, inside a Matroska stream (SRV-249).
//!
//! [`StreamRewriter`] takes the bytes of a Matroska stream as they arrive and gives back the same
//! stream, converted. For each frame of the video track it:
//!
//! - rewrites the RPU, the frame's Dolby Vision metadata, using the MIT `dolby_vision` library,
//! - drops the enhancement layer's NAL units, and
//! - leaves every other byte of the frame alone, picture included.
//!
//! Block timestamps aren't touched, because Matroska carries each frame's presentation time and
//! that's the whole reason for using it: raw HEVC has no timestamps, and B-frames mean they can't
//! be counted back. The track's Dolby Vision configuration goes from `dvcC` profile 7 to `dvvC`
//! profile 8, compatibility 1.
//!
//! A stream it can't convert stops with a [`ConvertError`]. Nothing unconverted gets passed along.
//!
//! [`StreamRewriter::copying`] is the same stream handling with no conversion at all, for H.264 and
//! HEVC of any kind (SRV-283): every frame and the track's header go out as they came, and only the
//! Segment, the seek table, the cue list, the length and a run's opening frames are dealt with.
//!
//! This crate does no I/O and starts no programs. `mp-transcode` puts it between two FFmpeg
//! processes. The library stays behind this interface so that it can be replaced (ADR SRV-005).

mod config;
mod ebml;
mod error;
mod frame;
pub mod index;
mod matroska;
pub mod synth;

pub use config::DoviConfig;
pub use error::{ConvertError, FrameFault};
pub use frame::{FelMapping, Mutant, Options, Stats, convert_rpu_nal, nal_units};
pub use matroska::{
    MAX_ELEMENT_BYTES, StartGate, StreamRewriter, VideoPackets, read_track_blocks,
    read_video_packets,
};
