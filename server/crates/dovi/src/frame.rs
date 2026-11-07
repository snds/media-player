//! One frame: find its NAL units, rewrite the RPU, drop the enhancement layer, copy the rest.

use dolby_vision::rpu::ConversionMode;
use dolby_vision::rpu::dovi_rpu::DoviRpu;
use dolby_vision::rpu::rpu_data_nlq::DoviELType;

use crate::error::FrameFault;

/// HEVC NAL unit type upstream and Dolby use for the RPU.
const NAL_RPU: u8 = 62;
/// HEVC NAL unit type that wraps the enhancement layer.
const NAL_ENHANCEMENT: u8 = 63;
/// Types 0 to 31 hold slices of the picture.
const LAST_SLICE_TYPE: u8 = 31;

/// What happens to the mapping curves of a full enhancement layer (FEL) stream. Minimal enhancement
/// layer (MEL) streams come out the same either way. Which looks right on a real FEL film is
/// SRV-250, and only real samples on a real display can answer it, so this is one setting.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FelMapping {
    /// Keep the curves. `dovi_tool` calls this mode 5. It's upstream's expected `fel_to_81` output,
    /// and what the known-answer samples test.
    #[default]
    Keep,
    /// Flatten the curves. `dovi_tool` calls this mode 2.
    Flatten,
}

/// A deliberately wrong conversion. Tests turn these on to show that they catch each mistake. They
/// only do anything with the `rule-variants` feature, which no shipped build has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mutant {
    /// Enhancement layer NAL units stay in.
    KeepEnhancementLayer,
    /// The RPU stays profile 7.
    LeaveRpuAlone,
    /// FEL converts at the other mapping setting from the one asked for.
    WrongFelMapping,
    /// One bit of one frame's picture flips.
    FlipPictureBit,
    /// One bit flips in the picture of the frame showing at this time, in milliseconds. By time and
    /// not by count, because a count starts again with each run, and a film takes many runs.
    FlipPictureBitAt {
        /// The frame's show time.
        ms: i64,
    },
    /// Every video timestamp moves by a millisecond.
    ShiftTimestamps,
    /// Timestamps get counted up in decode order, as they'd be if raw HEVC had lost them.
    CountTimestamps,
    /// One frame goes missing.
    DropFrame,
    /// The Dolby Vision configuration stays profile 7.
    KeepConfig,
    /// A frame with no metadata goes through anyway.
    PassFramesWithoutRpu,
    /// This frame, counted from 0, loses every slice but its first.
    LoseSlices {
        /// Which frame.
        frame: u64,
    },
    /// One bit flips in every block of the other tracks at this time, in milliseconds. That's the
    /// sound, which is otherwise copied without being looked at.
    FlipOtherTrackBitAt {
        /// The block's time.
        ms: i64,
    },
    /// Every block of the other tracks at this time goes missing.
    DropOtherTrackBlockAt {
        /// The block's time.
        ms: i64,
    },
    /// Every block of the other tracks moves by a millisecond.
    ShiftOtherTrackTimestamps,
}

/// How to convert.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Options {
    /// See [`FelMapping`].
    pub fel_mapping: FelMapping,
    #[cfg(feature = "rule-variants")]
    mutant: Option<Mutant>,
}

impl Options {
    /// The same options, with this mapping setting.
    pub fn with_fel_mapping(self, fel_mapping: FelMapping) -> Options {
        Options {
            fel_mapping,
            ..self
        }
    }

    /// The same options, deliberately wrong.
    #[cfg(feature = "rule-variants")]
    pub fn with_mutant(self, mutant: Mutant) -> Options {
        Options {
            mutant: Some(mutant),
            ..self
        }
    }

    #[cfg(feature = "rule-variants")]
    pub(crate) fn wrong(self, mutant: Mutant) -> bool {
        self.mutant == Some(mutant)
    }

    #[cfg(not(feature = "rule-variants"))]
    pub(crate) fn wrong(self, _mutant: Mutant) -> bool {
        false
    }
}

/// What a conversion has done so far.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Stats {
    /// Video frames converted.
    pub frames: u64,
    /// Enhancement layer NAL units dropped.
    pub enhancement_nals_dropped: u64,
    /// Bytes those NAL units held.
    pub enhancement_bytes_dropped: u64,
    /// Frames whose metadata said FEL.
    pub fel_frames: u64,
    /// Frames whose metadata said MEL.
    pub mel_frames: u64,
    /// Frames left out at the very start of a run, because HEVC says they can't be shown there: the
    /// random access skipped leading (RASL) frames of the run's first keyframe.
    pub undecodable_leading_dropped: u64,
    /// The most the rewriter has held in memory at one time, in bytes.
    pub peak_buffered_bytes: u64,
    /// Blocks of other tracks copied, which is the sound.
    pub other_blocks: u64,
    /// Video frames read before a [`crate::StartGate`]'s keyframe and left out.
    pub frames_before_start: u64,
    /// Blocks of other tracks timed before a [`crate::StartGate`]'s first picture and left out.
    pub other_blocks_before_start: u64,
    /// The latest show time of any frame so far, in milliseconds.
    pub latest_frame_ms: Option<i64>,
}

/// Walks a frame's length-prefixed NAL units. Each item is one unit, or a fault if the lengths don't
/// add up. `length_size` is 1 to 4, from the track's HEVC configuration.
pub fn nal_units(
    packet: &[u8],
    length_size: usize,
) -> impl Iterator<Item = Result<&[u8], FrameFault>> {
    let mut rest = packet;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        if rest.len() < length_size {
            rest = &[];
            return Some(Err(FrameFault::BadNalLength));
        }
        let (head, tail) = rest.split_at(length_size);
        let len = head.iter().fold(0usize, |n, b| (n << 8) | usize::from(*b));
        if len < 2 || len > tail.len() {
            rest = &[];
            return Some(Err(FrameFault::BadNalLength));
        }
        let (nal, after) = tail.split_at(len);
        rest = after;
        Some(Ok(nal))
    })
}

fn nal_type(nal: &[u8]) -> u8 {
    (nal[0] >> 1) & 0x3f
}

/// The type of a frame's first slice, if it has one and the lengths add up so far.
pub(crate) fn first_slice_type(packet: &[u8], length_size: usize) -> Option<u8> {
    nal_units(packet, length_size)
        .map_while(Result::ok)
        .map(nal_type)
        .find(|kind| *kind <= LAST_SLICE_TYPE)
}

/// HEVC's RASL frames: leading frames that refer to pictures from before their keyframe.
pub(crate) fn is_rasl(slice_type: u8) -> bool {
    matches!(slice_type, 8 | 9)
}

/// HEVC's leading frames: RASL, and RADL, which can be decoded from the keyframe alone.
pub(crate) fn is_leading(slice_type: u8) -> bool {
    matches!(slice_type, 6..=9)
}

/// HEVC's random access pictures: where decoding can begin.
pub(crate) fn is_random_access(slice_type: u8) -> bool {
    matches!(slice_type, 16..=23)
}

fn nal_layer(nal: &[u8]) -> u8 {
    ((nal[0] & 1) << 5) | (nal[1] >> 3)
}

/// Converts one RPU NAL unit, header included, from profile 7 to profile 8.1.
pub fn convert_rpu_nal(nal: &[u8], options: Options) -> Result<Vec<u8>, FrameFault> {
    let (out, _) = convert_rpu(nal, options)?;
    Ok(out)
}

fn bad_rpu(e: impl std::fmt::Display) -> FrameFault {
    FrameFault::BadRpu(e.to_string())
}

fn convert_rpu(nal: &[u8], options: Options) -> Result<(Vec<u8>, Option<DoviELType>), FrameFault> {
    let mut rpu = DoviRpu::parse_unspec62_nalu(nal).map_err(bad_rpu)?;
    if rpu.dovi_profile != 7 {
        return Err(FrameFault::RpuProfile(rpu.dovi_profile));
    }
    let el_type = rpu.el_type.clone();
    if options.wrong(Mutant::LeaveRpuAlone) {
        return Ok((nal.to_vec(), el_type));
    }
    let flatten =
        (options.fel_mapping == FelMapping::Flatten) != options.wrong(Mutant::WrongFelMapping);
    let mode = if flatten {
        ConversionMode::To81
    } else {
        ConversionMode::To81MappingPreserved
    };
    rpu.convert_with_mode(mode).map_err(bad_rpu)?;
    if rpu.dovi_profile != 8 {
        return Err(FrameFault::NotConverted(rpu.dovi_profile));
    }
    let out = rpu.write_hevc_unspec62_nalu().map_err(bad_rpu)?;
    Ok((out, el_type))
}

/// Rewrites frames of one video track.
#[derive(Clone, Debug)]
pub(crate) struct FrameRewriter {
    pub(crate) length_size: usize,
    pub(crate) options: Options,
    pub(crate) stats: Stats,
    /// The show time of the frame in hand, in milliseconds. Only a deliberate fault looks at it.
    pub(crate) time_ms: i64,
}

impl FrameRewriter {
    /// Appends the converted frame to `out`. On an error, `out` may hold part of the frame, so the
    /// caller mustn't send it.
    pub(crate) fn rewrite(&mut self, packet: &[u8], out: &mut Vec<u8>) -> Result<(), FrameFault> {
        let mut rpus = 0u32;
        let mut slices = 0u32;
        let frame = self.stats.frames;
        let mut flipped = (!self.options.wrong(Mutant::FlipPictureBit) || frame != 5)
            && !self
                .options
                .wrong(Mutant::FlipPictureBitAt { ms: self.time_ms });
        let mut remaining = packet;
        for nal in nal_units(packet, self.length_size) {
            let nal = nal?;
            let whole = self.length_size + nal.len();
            let (prefixed, after) = remaining.split_at(whole);
            remaining = after;
            let kind = nal_type(nal);
            match kind {
                NAL_ENHANCEMENT if !self.options.wrong(Mutant::KeepEnhancementLayer) => {
                    self.stats.enhancement_nals_dropped += 1;
                    self.stats.enhancement_bytes_dropped += nal.len() as u64;
                }
                NAL_RPU => {
                    rpus += 1;
                    let (new, el_type) = convert_rpu(nal, self.options)?;
                    match el_type {
                        Some(DoviELType::FEL) => self.stats.fel_frames += 1,
                        Some(DoviELType::MEL) => self.stats.mel_frames += 1,
                        _ => {}
                    }
                    self.write_length(new.len(), out)?;
                    out.extend_from_slice(&new);
                }
                _ => {
                    if nal_layer(nal) != 0 {
                        return Err(FrameFault::OtherLayer(nal_layer(nal)));
                    }
                    if kind <= LAST_SLICE_TYPE {
                        slices += 1;
                        if slices > 1 && self.options.wrong(Mutant::LoseSlices { frame }) {
                            continue;
                        }
                    }
                    out.extend_from_slice(prefixed);
                    if !flipped && kind <= LAST_SLICE_TYPE {
                        if let Some(last) = out.last_mut() {
                            *last ^= 1;
                        }
                        flipped = true;
                    }
                }
            }
        }
        if slices == 0 {
            return Err(FrameFault::NoPicture);
        }
        match rpus {
            1 => {}
            0 if self.options.wrong(Mutant::PassFramesWithoutRpu) => {}
            0 => return Err(FrameFault::NoRpu),
            n => return Err(FrameFault::SeveralRpus(n)),
        }
        self.stats.frames += 1;
        Ok(())
    }

    fn write_length(&self, len: usize, out: &mut Vec<u8>) -> Result<(), FrameFault> {
        let bytes = (len as u64).to_be_bytes();
        let (high, low) = bytes.split_at(8 - self.length_size);
        // A rewritten RPU is smaller than the original, but a 1-byte length could still not fit one.
        if high.iter().any(|b| *b != 0) {
            return Err(FrameFault::BadNalLength);
        }
        out.extend_from_slice(low);
        Ok(())
    }
}
