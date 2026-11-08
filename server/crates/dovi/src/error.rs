//! Why a stream can't be converted. Written to be read by whoever is looking at a failed playback.

use thiserror::Error;

/// Why the conversion stopped. Retrying the same stream gives the same answer.
#[derive(Clone, PartialEq, Eq, Debug, Error)]
pub enum ConvertError {
    /// The bytes aren't a Matroska stream.
    #[error("this isn't a Matroska stream")]
    NotMatroska,
    /// A Matroska element's structure is wrong.
    #[error("broken Matroska stream: {0}")]
    Malformed(&'static str),
    /// The stream ended partway through an element.
    #[error("the stream ended partway through an element")]
    Truncated,
    /// One element is bigger than the rewriter will hold in memory.
    #[error("a Matroska element of {0} bytes is too big to hold in memory")]
    TooLarge(u64),
    /// An element we have to rewrite doesn't say how long it is.
    #[error("a Matroska element we have to rewrite has no length ({0})")]
    UnknownSize(&'static str),
    /// A frame arrived before the track list.
    #[error("video arrived before the track list")]
    NoTracks,
    /// No video track.
    #[error("the stream has no video track")]
    NoVideoTrack,
    /// More than one video track, and we can't tell which to convert.
    #[error("the stream has {0} video tracks, and only one can be converted")]
    SeveralVideoTracks(usize),
    /// Dolby Vision here means HEVC.
    #[error("the video track is {0}, and only HEVC can be converted")]
    NotHevc(String),
    /// A copy only takes H.264 and HEVC, because only for those does it know where a keyframe is.
    #[error("the video track is {0}, and only H.264 and HEVC can be copied")]
    NotCopied(String),
    /// The HEVC configuration record can't be read.
    #[error("the track's HEVC configuration can't be read: {0}")]
    BadHevcConfig(&'static str),
    /// The track doesn't say it's Dolby Vision.
    #[error("the video track has no Dolby Vision configuration")]
    NoDolbyVision,
    /// The configuration record can't be read.
    #[error("the track's Dolby Vision configuration can't be read")]
    BadDolbyVisionConfig,
    /// Only profile 7 converts.
    #[error("the track says Dolby Vision profile {0}, and only profile 7 can be converted")]
    WrongProfile(u8),
    /// Nothing to convert: no frames came through.
    #[error("the stream ended with no video frames")]
    NoFrames,
    /// A stream asked to open on one keyframe went past it, so the index and the file disagree.
    #[error(
        "the stream should open on the keyframe at {wanted_ms} ms, and reached one at {reached_ms} ms"
    )]
    MissedStart {
        /// The keyframe asked for.
        wanted_ms: i64,
        /// The keyframe found after it.
        reached_ms: i64,
    },
    /// One frame can't be converted, so nothing after it gets sent either.
    #[error("frame {frame} can't be converted: {fault}")]
    Frame {
        /// Counted from 0, in the order frames arrive.
        frame: u64,
        /// What's wrong with it.
        fault: FrameFault,
    },
}

/// What's wrong with one frame.
#[derive(Clone, PartialEq, Eq, Debug, Error)]
pub enum FrameFault {
    /// The frame's NAL unit lengths don't add up.
    #[error("its NAL unit lengths don't fit the frame")]
    BadNalLength,
    /// Laced blocks hold several frames, which isn't how video gets stored.
    #[error("it's stored with lacing, which video shouldn't use")]
    Laced,
    /// The block's header is cut short.
    #[error("its block header is too short")]
    BadBlock,
    /// It has no picture, so it isn't a frame we understand.
    #[error("it has no picture data")]
    NoPicture,
    /// It has no RPU. Sending it on would give a profile 8 stream with a frame that lacks metadata.
    #[error("it has no Dolby Vision metadata")]
    NoRpu,
    /// More than one RPU, and only one can apply.
    #[error("it has {0} sets of Dolby Vision metadata")]
    SeveralRpus(u32),
    /// A NAL unit outside the base layer that isn't wrapped as Dolby Vision enhancement data.
    #[error("it has picture data in HEVC layer {0}, which isn't a layout we can separate")]
    OtherLayer(u8),
    /// The library couldn't read or write the metadata. Includes a failed CRC check.
    #[error("its Dolby Vision metadata can't be read: {0}")]
    BadRpu(String),
    /// The metadata isn't profile 7, whatever the track says.
    #[error("its Dolby Vision metadata says profile {0}, and only profile 7 can be converted")]
    RpuProfile(u8),
    /// The result wasn't profile 8.
    #[error("converting its metadata gave profile {0}, not 8")]
    NotConverted(u8),
}
