//! The stream rewriter: Matroska in, Matroska out, as the bytes arrive.
//!
//! It holds one top-level element at a time, so memory stays near the size of one cluster however
//! long the film is. [`MAX_ELEMENT_BYTES`] is the hard limit.
//!
//! Elements whose contents change get a new length. So the Segment goes out with "unknown length",
//! and the seek table and cue list go away, because their byte offsets would be wrong and a live
//! stream has no use for them. CRC-32 and padding elements go too. Everything else passes through
//! exactly as it came, which includes every block of every other track.
//!
//! One kind of frame gets left out, whole. A run can open on a keyframe that has RASL frames right
//! after it: frames that show before it and refer to pictures from before it. Those pictures aren't
//! in this stream, so HEVC says a decoder must not output these frames. That's true at the start of a
//! film as well as after a seek: real films open that way. Keeping them also breaks the times of what
//! follows, because they'd need decode times earlier than a stream's start allows. Later RASL frames
//! stay, because the pictures they need are there, and RADL frames stay anywhere.
//!
//! A stream can also open on a chosen keyframe, with a [`StartGate`]. Whatever the reader brought
//! before it goes, so that's the run's first frame, and the rule above applies there.
//!
//! **Copying instead (SRV-283).** [`StreamRewriter::copying`] does all of the above except the
//! conversion: every frame goes out with the bytes it came with, and the track's header is left as it
//! is, Dolby Vision configuration and colour included. That's the plain streamed Matroska route, for
//! H.264 and HEVC of any kind, HDR10 and profile 8 included. H.264 has no RASL marking, so there the
//! rule at a run's start is by time: frames after the opening keyframe that show before it all go,
//! whether or not they could have been decoded. That's the same view of them the keyframe index takes
//! for a file it can't look inside.

use crate::config::DoviConfig;
use crate::ebml::{self, Child, children, read_head, read_size, read_uint};
use crate::error::{ConvertError, FrameFault};
use crate::frame::{
    FrameRewriter, Mutant, Options, Stats, first_slice_type, is_leading, is_random_access, is_rasl,
};

/// The biggest top-level element the rewriter will hold. FFmpeg's writer closes a cluster at a few
/// megabytes, and a single frame of a Blu-ray film is far below this.
pub const MAX_ELEMENT_BYTES: u64 = 64 * 1024 * 1024;

pub(crate) const ID_EBML: u32 = 0x1A45_DFA3;
pub(crate) const ID_SEGMENT: u32 = 0x1853_8067;
pub(crate) const ID_SEEK_HEAD: u32 = 0x114D_9B74;
pub(crate) const ID_INFO: u32 = 0x1549_A966;
pub(crate) const ID_TRACKS: u32 = 0x1654_AE6B;
pub(crate) const ID_CLUSTER: u32 = 0x1F43_B675;
pub(crate) const ID_CUES: u32 = 0x1C53_BB6B;
pub(crate) const ID_VOID: u32 = 0xEC;
pub(crate) const ID_CRC32: u32 = 0xBF;
pub(crate) const ID_TRACK_ENTRY: u32 = 0xAE;
pub(crate) const ID_TRACK_NUMBER: u32 = 0xD7;
pub(crate) const ID_TRACK_TYPE: u32 = 0x83;
pub(crate) const ID_CODEC_ID: u32 = 0x86;
pub(crate) const ID_CODEC_PRIVATE: u32 = 0x63A2;
pub(crate) const ID_BLOCK_MAPPING: u32 = 0x41E4;
pub(crate) const ID_MAPPING_TYPE: u32 = 0x41E7;
pub(crate) const ID_MAPPING_DATA: u32 = 0x41ED;
pub(crate) const ID_DURATION: u32 = 0x4489;
pub(crate) const ID_TIMESTAMP: u32 = 0xE7;
pub(crate) const ID_POSITION: u32 = 0xA7;
pub(crate) const ID_PREV_SIZE: u32 = 0xAB;
pub(crate) const ID_SIMPLE_BLOCK: u32 = 0xA3;
pub(crate) const ID_BLOCK_GROUP: u32 = 0xA0;
pub(crate) const ID_BLOCK: u32 = 0xA1;

pub(crate) const TRACK_TYPE_VIDEO: u64 = 1;
pub(crate) const CODEC_HEVC: &[u8] = b"V_MPEGH/ISO/HEVC";
pub(crate) const CODEC_AVC: &[u8] = b"V_MPEG4/ISO/AVC";
/// A BlockGroup's ReferenceBlock. A group without one is a keyframe.
pub(crate) const ID_REFERENCE_BLOCK: u32 = 0xFB;
pub(crate) const FOURCC_DVCC: u64 = 0x6476_6343;
pub(crate) const FOURCC_DVVC: u64 = 0x6476_7643;
/// The enhancement layer's own HEVC configuration. Real films carry it next to `dvcC`.
pub(crate) const FOURCC_HVCE: u64 = 0x6876_6345;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    /// Before the EBML header.
    Start,
    /// After the header, waiting for the Segment.
    BeforeSegment,
    /// Reading the Segment's children.
    InSegment,
}

/// Where a stream opens, when that isn't where its reader started. A reader can only be pointed near a
/// keyframe, and what it brings first can be wrong: FFmpeg lands a keyframe early, and gives the first
/// packets of each track times of its own. So it starts earlier than this, and everything before this
/// goes, which leaves only packets it read in the ordinary way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StartGate {
    /// The keyframe to open on: the first frame through.
    pub key_ms: i64,
    /// Blocks of other tracks earlier than this go. It's when the first picture shows, so sound and
    /// picture begin together. Frames that show earlier than that are all RASL frames, which go by the
    /// run-start rule.
    pub sound_from_ms: i64,
}

/// What happens to the video track's frames.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Picture {
    /// Dolby Vision profile 7 to 8.1.
    Rewrite,
    /// Every frame as it came.
    Copy,
}

/// The video track's codec, as far as a run's start cares.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Codec {
    Hevc,
    Avc,
}

/// Converts a Matroska stream as it arrives. Feed it with [`StreamRewriter::push`], then call
/// [`StreamRewriter::finish`]. After an error, stop: what's already out is good, and nothing
/// unconverted follows it.
#[derive(Debug)]
pub struct StreamRewriter {
    buf: Vec<u8>,
    place: Place,
    video_track: Option<u64>,
    frames: FrameRewriter,
    picture: Picture,
    codec: Codec,
    /// Still at the run's first keyframe and the leading frames straight after it.
    at_run_start: bool,
    /// When the run's first frame shows, once it's out. H.264's rule at a run's start goes by it.
    opening_ms: Option<i64>,
    /// Still waiting for this keyframe.
    gate: Option<StartGate>,
    /// Blocks of other tracks earlier than this go, for the whole stream.
    sound_from_ms: Option<i64>,
    /// The time of the last cluster written.
    last_cluster_ms: u64,
    /// How much later the cluster in hand is written than it came, in milliseconds.
    cluster_moved_by: i16,
    peak: usize,
}

impl StreamRewriter {
    /// A rewriter for one stream.
    pub fn new(options: Options) -> StreamRewriter {
        StreamRewriter {
            buf: Vec::with_capacity(1024 * 1024),
            place: Place::Start,
            video_track: None,
            frames: FrameRewriter {
                length_size: 4,
                options,
                stats: Stats::default(),
                time_ms: 0,
            },
            picture: Picture::Rewrite,
            codec: Codec::Hevc,
            at_run_start: true,
            opening_ms: None,
            gate: None,
            sound_from_ms: None,
            last_cluster_ms: 0,
            cluster_moved_by: 0,
            peak: 0,
        }
    }

    /// A rewriter for a stream that opens on this keyframe.
    pub fn from_keyframe(options: Options, gate: StartGate) -> StreamRewriter {
        StreamRewriter {
            gate: Some(gate),
            sound_from_ms: Some(gate.sound_from_ms),
            ..StreamRewriter::new(options)
        }
    }

    /// A copier for one stream: everything a rewriter does but the conversion. The picture's bytes and
    /// the track's header go out as they came. H.264 or HEVC, with or without Dolby Vision. `options`
    /// only matter for a deliberately wrong copy, in a test.
    pub fn copying(options: Options) -> StreamRewriter {
        StreamRewriter {
            picture: Picture::Copy,
            ..StreamRewriter::new(options)
        }
    }

    /// A copier for a stream that opens on this keyframe.
    pub fn copying_from_keyframe(options: Options, gate: StartGate) -> StreamRewriter {
        StreamRewriter {
            picture: Picture::Copy,
            ..StreamRewriter::from_keyframe(options, gate)
        }
    }

    /// What it's done so far.
    pub fn stats(&self) -> Stats {
        Stats {
            peak_buffered_bytes: self.peak as u64,
            ..self.frames.stats
        }
    }

    /// Takes the next bytes of the stream, and appends whatever can now be sent to `out`.
    pub fn push(&mut self, input: &[u8], out: &mut Vec<u8>) -> Result<(), ConvertError> {
        self.buf.extend_from_slice(input);
        self.peak = self.peak.max(self.buf.len());
        // Taken out so that handling an element can borrow the rest of `self`.
        let buf = std::mem::take(&mut self.buf);
        let result = self.consume(&buf, out);
        self.buf = buf;
        let used = result?;
        self.buf.drain(..used);
        Ok(())
    }

    fn consume(&mut self, buf: &[u8], out: &mut Vec<u8>) -> Result<usize, ConvertError> {
        let mut pos = 0;
        loop {
            let data = &buf[pos..];
            let Some(head) = read_head(data)? else {
                return Ok(pos);
            };
            match self.place {
                Place::Start if head.id != ID_EBML => return Err(ConvertError::NotMatroska),
                Place::BeforeSegment if head.id == ID_SEGMENT => {
                    ebml::write_id(out, ID_SEGMENT);
                    out.extend_from_slice(&ebml::UNKNOWN_SIZE);
                    self.place = Place::InSegment;
                    pos += head.len;
                    continue;
                }
                Place::BeforeSegment => return Err(ConvertError::NotMatroska),
                _ => {}
            }
            let Some(size) = head.size else {
                return Err(ConvertError::UnknownSize(if head.id == ID_CLUSTER {
                    "a Cluster"
                } else {
                    "a top-level element"
                }));
            };
            if size > MAX_ELEMENT_BYTES {
                return Err(ConvertError::TooLarge(size));
            }
            let end = head.len + size as usize;
            if data.len() < end {
                return Ok(pos);
            }
            let raw = &data[..end];
            let payload = &data[head.len..end];
            match (self.place, head.id) {
                (Place::Start, _) => {
                    out.extend_from_slice(raw);
                    self.place = Place::BeforeSegment;
                }
                (_, ID_SEEK_HEAD | ID_CUES | ID_VOID | ID_CRC32) => {}
                (_, ID_TRACKS) => self.tracks(payload, out)?,
                (_, ID_CLUSTER) => self.cluster(payload, out)?,
                (_, ID_INFO) => info_without_duration(payload, out)?,
                _ => out.extend_from_slice(raw),
            }
            pos += end;
        }
    }

    /// Says the stream has ended. Stops with an error if it ended badly.
    pub fn finish(&mut self) -> Result<Stats, ConvertError> {
        if !self.buf.is_empty() {
            return Err(ConvertError::Truncated);
        }
        if self.place != Place::InSegment {
            return Err(ConvertError::NotMatroska);
        }
        if self.video_track.is_none() {
            return Err(ConvertError::NoTracks);
        }
        if self.frames.stats.frames == 0 {
            return Err(ConvertError::NoFrames);
        }
        Ok(self.stats())
    }

    fn tracks(&mut self, payload: &[u8], out: &mut Vec<u8>) -> Result<(), ConvertError> {
        let mut video = vec![];
        for child in children(payload) {
            let child = child?;
            if child.id == ID_TRACK_ENTRY
                && track_field(child.payload, ID_TRACK_TYPE)? == Some(TRACK_TYPE_VIDEO)
            {
                video.push(child);
            }
        }
        match video.len() {
            0 => return Err(ConvertError::NoVideoTrack),
            1 => {}
            n => return Err(ConvertError::SeveralVideoTracks(n)),
        }
        let number = track_field(video[0].payload, ID_TRACK_NUMBER)?
            .ok_or(ConvertError::Malformed("a track has no number"))?;
        match self.picture {
            Picture::Rewrite => self.frames.length_size = check_hevc_track(video[0].payload)?,
            Picture::Copy => {
                (self.codec, self.frames.length_size) = copied_track(video[0].payload)?;
            }
        }
        let mut new_payload = Vec::with_capacity(payload.len());
        for child in children(payload) {
            let child = child?;
            match child.id {
                ID_CRC32 | ID_VOID => {}
                // A copy keeps the track as it came, Dolby Vision configuration and colour included.
                ID_TRACK_ENTRY
                    if self.picture == Picture::Rewrite
                        && child.raw.as_ptr() == video[0].raw.as_ptr() =>
                {
                    let entry = self.converted_entry(child.payload)?;
                    ebml::write_element(&mut new_payload, ID_TRACK_ENTRY, &entry);
                }
                _ => new_payload.extend_from_slice(child.raw),
            }
        }
        ebml::write_element(out, ID_TRACKS, &new_payload);
        self.video_track = Some(number);
        Ok(())
    }

    fn converted_entry(&self, entry: &[u8]) -> Result<Vec<u8>, ConvertError> {
        let mut found = false;
        let mut out = Vec::with_capacity(entry.len());
        for child in children(entry) {
            let child = child?;
            match child.id {
                ID_CRC32 | ID_VOID => {}
                // The enhancement layer is gone, so its configuration can't stay.
                ID_BLOCK_MAPPING if mapping_type(child.payload)? == Some(FOURCC_HVCE) => {}
                ID_BLOCK_MAPPING if is_dolby_vision_mapping(child.payload)? => {
                    if found {
                        return Err(ConvertError::Malformed(
                            "a track has two Dolby Vision configurations",
                        ));
                    }
                    found = true;
                    let mapping = converted_mapping(child.payload, self.frames.options)?;
                    ebml::write_element(&mut out, ID_BLOCK_MAPPING, &mapping);
                }
                _ => out.extend_from_slice(child.raw),
            }
        }
        if !found {
            return Err(ConvertError::NoDolbyVision);
        }
        Ok(out)
    }

    fn cluster(&mut self, payload: &[u8], out: &mut Vec<u8>) -> Result<(), ConvertError> {
        let video = self.video_track.ok_or(ConvertError::NoTracks)?;
        let mut new = Vec::with_capacity(payload.len());
        let mut cluster_time = 0u64;
        let mut kept = false;
        for child in children(payload) {
            let child = child?;
            match child.id {
                ID_CRC32 | ID_VOID | ID_POSITION | ID_PREV_SIZE => {}
                ID_TIMESTAMP => {
                    cluster_time = read_uint(child.payload)?;
                    // Leaving out the frame a cluster opened with can leave its time behind the
                    // cluster before, because that frame showed before the keyframe. Every block's own
                    // time stays what it was: the cluster's just written later, and its blocks
                    // earlier relative to it.
                    let moved = self.last_cluster_ms.saturating_sub(cluster_time);
                    self.cluster_moved_by = i16::try_from(moved)
                        .map_err(|_| ConvertError::Malformed("a cluster's time goes far back"))?;
                    ebml::write_uint_element(&mut new, ID_TIMESTAMP, cluster_time + moved);
                }
                ID_SIMPLE_BLOCK => {
                    kept |=
                        self.block(ID_SIMPLE_BLOCK, child, video, cluster_time, None, &mut new)?;
                }
                ID_BLOCK_GROUP => kept |= self.block_group(child, video, cluster_time, &mut new)?,
                _ => new.extend_from_slice(child.raw),
            }
        }
        // Everything in it went before a stream's start. A cluster with no blocks says nothing.
        if kept {
            ebml::write_element(out, ID_CLUSTER, &new);
            self.last_cluster_ms = cluster_time + u64::from(self.cluster_moved_by.unsigned_abs());
        }
        Ok(())
    }

    fn block_group(
        &mut self,
        group: Child<'_>,
        video: u64,
        cluster_time: u64,
        out: &mut Vec<u8>,
    ) -> Result<bool, ConvertError> {
        let mut new = Vec::with_capacity(group.payload.len());
        let mut blocks = 0;
        let mut kept = false;
        let mut key = true;
        for child in children(group.payload) {
            key &= child?.id != ID_REFERENCE_BLOCK;
        }
        for child in children(group.payload) {
            let child = child?;
            match child.id {
                ID_CRC32 | ID_VOID => {}
                ID_BLOCK => {
                    blocks += 1;
                    kept = self.block(ID_BLOCK, child, video, cluster_time, Some(key), &mut new)?;
                }
                _ => new.extend_from_slice(child.raw),
            }
        }
        if blocks != 1 {
            return Err(ConvertError::Malformed("a BlockGroup needs one Block"));
        }
        // A frame left out takes its group with it: a group has no meaning without its block.
        if kept {
            ebml::write_element(out, ID_BLOCK_GROUP, &new);
        }
        Ok(kept)
    }

    /// A block of another track, which is the sound: copied as it is, or left out before a stream's
    /// start. Says whether it was kept. Nothing here looks inside it.
    fn other_track_block(
        &mut self,
        id: u32,
        block: Child<'_>,
        header_len: usize,
        cluster_time: u64,
        out: &mut Vec<u8>,
    ) -> Result<bool, ConvertError> {
        let frame = self.frames.stats.frames;
        let Some(&[time_high, time_low, ..]) = block.payload.get(header_len..header_len + 2) else {
            return Err(ConvertError::Frame {
                frame,
                fault: FrameFault::BadBlock,
            });
        };
        let time = cluster_time as i64 + i64::from(i16::from_be_bytes([time_high, time_low]));
        if self.sound_from_ms.is_some_and(|from| time < from) {
            self.frames.stats.other_blocks_before_start += 1;
            return Ok(false);
        }
        let options = self.frames.options;
        if options.wrong(Mutant::DropOtherTrackBlockAt { ms: time }) {
            return Ok(false);
        }
        self.frames.stats.other_blocks += 1;
        let flip = options.wrong(Mutant::FlipOtherTrackBitAt { ms: time });
        let shift = options.wrong(Mutant::ShiftOtherTrackTimestamps);
        if flip || shift || self.cluster_moved_by != 0 {
            let mut new = block.payload.to_vec();
            if flip && let Some(last) = new.last_mut() {
                *last ^= 1;
            }
            let mut relative = i16::from_be_bytes([time_high, time_low]);
            if shift {
                relative = relative.wrapping_add(1);
            }
            let relative =
                relative
                    .checked_sub(self.cluster_moved_by)
                    .ok_or(ConvertError::Malformed(
                        "a block is too far from its cluster",
                    ))?;
            new[header_len..header_len + 2].copy_from_slice(&relative.to_be_bytes());
            ebml::write_element(out, id, &new);
        } else {
            out.extend_from_slice(block.raw);
        }
        Ok(true)
    }

    /// One block: converted if it's the video track's, copied as it is if not. Says whether it was kept.
    /// `group_key` is a BlockGroup's own word on whether it's a keyframe. A SimpleBlock's is in its flags.
    fn block(
        &mut self,
        id: u32,
        block: Child<'_>,
        video: u64,
        cluster_time: u64,
        group_key: Option<bool>,
        out: &mut Vec<u8>,
    ) -> Result<bool, ConvertError> {
        let frame = self.frames.stats.frames;
        let at_frame = |fault: FrameFault| ConvertError::Frame { frame, fault };
        let (track, header_len) =
            read_size(block.payload)?.ok_or_else(|| at_frame(FrameFault::BadBlock))?;
        if track != Some(video) {
            return self.other_track_block(id, block, header_len, cluster_time, out);
        }
        let Some(rest) = block.payload.get(header_len..) else {
            return Err(at_frame(FrameFault::BadBlock));
        };
        let &[time_high, time_low, flags, ..] = rest else {
            return Err(at_frame(FrameFault::BadBlock));
        };
        if flags & 0b0110 != 0 {
            return Err(at_frame(FrameFault::Laced));
        }
        let packet = &rest[3..];
        let shows_at = cluster_time as i64 + i64::from(i16::from_be_bytes([time_high, time_low]));
        if let Some(gate) = self.gate {
            // HEVC says in its slices where decoding can begin. H.264 has only the container's flag,
            // which FFmpeg sets from the same packet flags the keyframe index was made from.
            let random_access = match self.codec {
                Codec::Hevc => {
                    first_slice_type(packet, self.frames.length_size).is_some_and(is_random_access)
                }
                Codec::Avc => group_key.unwrap_or(flags & 0x80 != 0),
            };
            if random_access && shows_at > gate.key_ms {
                return Err(ConvertError::MissedStart {
                    wanted_ms: gate.key_ms,
                    reached_ms: shows_at,
                });
            }
            if !random_access || shows_at < gate.key_ms {
                self.frames.stats.frames_before_start += 1;
                return Ok(false);
            }
            self.gate = None;
        }
        if self.at_run_start {
            match (self.codec, self.opening_ms) {
                (Codec::Hevc, _) => {
                    let kind = first_slice_type(packet, self.frames.length_size);
                    let first_frame =
                        frame == 0 && self.frames.stats.undecodable_leading_dropped == 0;
                    if !first_frame {
                        if kind.is_some_and(is_rasl) {
                            self.frames.stats.undecodable_leading_dropped += 1;
                            return Ok(false);
                        }
                        self.at_run_start = kind.is_some_and(is_leading);
                    }
                }
                // The opening keyframe itself.
                (Codec::Avc, None) => self.opening_ms = Some(shows_at),
                // What shows before it can't be told apart, so all of it goes.
                (Codec::Avc, Some(opening)) if shows_at < opening => {
                    self.frames.stats.undecodable_leading_dropped += 1;
                    return Ok(false);
                }
                (Codec::Avc, Some(_)) => self.at_run_start = false,
            }
        }
        let options = self.frames.options;
        if options.wrong(Mutant::DropFrame) && frame == 5 {
            self.frames.stats.frames += 1;
            return Ok(false);
        }
        let mut time = [time_high, time_low];
        if options.wrong(Mutant::ShiftTimestamps) {
            time = i16::from_be_bytes(time).wrapping_add(1).to_be_bytes();
        }
        if options.wrong(Mutant::CountTimestamps) {
            let counted = (frame as i64) * 42 - cluster_time as i64;
            time = (counted as i16).to_be_bytes();
        }
        let time = i16::from_be_bytes(time)
            .checked_sub(self.cluster_moved_by)
            .ok_or(ConvertError::Malformed(
                "a block is too far from its cluster",
            ))?
            .to_be_bytes();
        self.frames.time_ms = shows_at;
        let mut new = Vec::with_capacity(block.payload.len());
        new.extend_from_slice(&block.payload[..header_len]);
        new.extend_from_slice(&time);
        new.push(flags);
        match self.picture {
            Picture::Rewrite => self.frames.rewrite(packet, &mut new).map_err(at_frame)?,
            Picture::Copy => {
                new.extend_from_slice(packet);
                let flip = (options.wrong(Mutant::FlipPictureBit) && frame == 5)
                    || options.wrong(Mutant::FlipPictureBitAt { ms: shows_at });
                if flip && let Some(last) = new.last_mut() {
                    *last ^= 1;
                }
                self.frames.stats.frames += 1;
            }
        }
        ebml::write_element(out, id, &new);
        let latest = &mut self.frames.stats.latest_frame_ms;
        *latest = Some(latest.map_or(shows_at, |t| t.max(shows_at)));
        Ok(true)
    }
}

/// A stream's length isn't known when its header goes out, and a stream after a seek is shorter than
/// the film. So its header doesn't give one, even if what came in did.
fn info_without_duration(payload: &[u8], out: &mut Vec<u8>) -> Result<(), ConvertError> {
    let mut new = Vec::with_capacity(payload.len());
    for child in children(payload) {
        let child = child?;
        if child.id != ID_DURATION {
            new.extend_from_slice(child.raw);
        }
    }
    ebml::write_element(out, ID_INFO, &new);
    Ok(())
}

pub(crate) fn track_field(entry: &[u8], id: u32) -> Result<Option<u64>, ConvertError> {
    for child in children(entry) {
        let child = child?;
        if child.id == id {
            return read_uint(child.payload).map(Some);
        }
    }
    Ok(None)
}

/// Checks the video track is HEVC, and gets the width of its frames' NAL length prefixes.
pub(crate) fn check_hevc_track(entry: &[u8]) -> Result<usize, ConvertError> {
    let mut hvcc = None;
    let mut codec = None;
    for child in children(entry) {
        let child = child?;
        match child.id {
            ID_CODEC_ID => codec = Some(child.payload),
            ID_CODEC_PRIVATE => hvcc = Some(child.payload),
            _ => {}
        }
    }
    let codec = codec.ok_or(ConvertError::Malformed("a track has no codec"))?;
    if codec != CODEC_HEVC {
        return Err(ConvertError::NotHevc(
            String::from_utf8_lossy(codec).into_owned(),
        ));
    }
    let hvcc = hvcc.ok_or(ConvertError::BadHevcConfig("it's missing"))?;
    hevc_length_size(hvcc)
}

/// Checks a video track can be copied, and gets its codec and the width of its frames' NAL length
/// prefixes. Only H.264 and HEVC: the rule at a run's start has to know how to find a keyframe.
fn copied_track(entry: &[u8]) -> Result<(Codec, usize), ConvertError> {
    let mut private = None;
    let mut codec = None;
    for child in children(entry) {
        let child = child?;
        match child.id {
            ID_CODEC_ID => codec = Some(child.payload),
            ID_CODEC_PRIVATE => private = Some(child.payload),
            _ => {}
        }
    }
    let codec = codec.ok_or(ConvertError::Malformed("a track has no codec"))?;
    match codec {
        // Whatever Dolby Vision it holds goes along as it is.
        CODEC_HEVC => {
            let hvcc = private.ok_or(ConvertError::BadHevcConfig("it's missing"))?;
            Ok((Codec::Hevc, hevc_length_size_of(hvcc, false)?))
        }
        CODEC_AVC => {
            // configurationVersion 1, then profile, compatibility and level, then the width.
            match private {
                Some(&[1, _, _, _, size, ..]) if size & 3 != 2 => {
                    Ok((Codec::Avc, usize::from(size & 3) + 1))
                }
                _ => Err(ConvertError::Malformed(
                    "the track's H.264 configuration can't be read",
                )),
            }
        }
        other => Err(ConvertError::NotCopied(
            String::from_utf8_lossy(other).into_owned(),
        )),
    }
}

/// Reads the length prefix width from an HEVC configuration record. Refuses one that carries
/// enhancement layer or RPU NAL units, because those would go on into the output.
fn hevc_length_size(hvcc: &[u8]) -> Result<usize, ConvertError> {
    hevc_length_size_of(hvcc, true)
}

/// As [`hevc_length_size`]. A copy passes Dolby Vision NAL units on as they are, so it doesn't refuse
/// them.
fn hevc_length_size_of(hvcc: &[u8], refuse_dolby_vision: bool) -> Result<usize, ConvertError> {
    const SHORT: ConvertError = ConvertError::BadHevcConfig("it's cut short");
    if hvcc.len() < 23 {
        return Err(SHORT);
    }
    let length_size = usize::from(hvcc[21] & 3) + 1;
    if length_size == 3 {
        return Err(ConvertError::BadHevcConfig("its length size is invalid"));
    }
    let mut pos = 23;
    for _ in 0..hvcc[22] {
        let head = hvcc.get(pos..pos + 3).ok_or(SHORT)?;
        let kind = head[0] & 0x3f;
        if refuse_dolby_vision && (kind == 62 || kind == 63) {
            return Err(ConvertError::BadHevcConfig(
                "it carries Dolby Vision NAL units",
            ));
        }
        let count = u16::from_be_bytes([head[1], head[2]]);
        pos += 3;
        for _ in 0..count {
            let len = hvcc.get(pos..pos + 2).ok_or(SHORT)?;
            pos += 2 + usize::from(u16::from_be_bytes([len[0], len[1]]));
        }
        if pos > hvcc.len() {
            return Err(SHORT);
        }
    }
    Ok(length_size)
}

fn mapping_type(mapping: &[u8]) -> Result<Option<u64>, ConvertError> {
    for child in children(mapping) {
        let child = child?;
        if child.id == ID_MAPPING_TYPE {
            return read_uint(child.payload).map(Some);
        }
    }
    Ok(None)
}

fn is_dolby_vision_mapping(mapping: &[u8]) -> Result<bool, ConvertError> {
    let kind = mapping_type(mapping)?;
    Ok(kind == Some(FOURCC_DVCC) || kind == Some(FOURCC_DVVC))
}

fn converted_mapping(mapping: &[u8], options: Options) -> Result<Vec<u8>, ConvertError> {
    let mut record = None;
    for child in children(mapping) {
        let child = child?;
        if child.id == ID_MAPPING_DATA {
            record = Some(child.payload);
        }
    }
    let record = record.ok_or(ConvertError::BadDolbyVisionConfig)?;
    let config = DoviConfig::parse(record)?;
    if config.profile != 7 {
        return Err(ConvertError::WrongProfile(config.profile));
    }
    let new_record = DoviConfig::converted_record(record)?;
    let mut out = Vec::with_capacity(mapping.len());
    for child in children(mapping) {
        let child = child?;
        if options.wrong(Mutant::KeepConfig) {
            out.extend_from_slice(child.raw);
            continue;
        }
        match child.id {
            ID_MAPPING_TYPE => {
                ebml::write_uint_element(&mut out, ID_MAPPING_TYPE, FOURCC_DVVC);
            }
            ID_MAPPING_DATA => ebml::write_element(&mut out, ID_MAPPING_DATA, &new_record),
            _ => out.extend_from_slice(child.raw),
        }
    }
    Ok(out)
}

/// The video track of a whole Matroska file, read into memory. For tests and the self-test.
#[derive(Clone, Debug)]
pub struct VideoPackets {
    /// The video track's `TrackEntry` contents, unchanged.
    pub track_entry: Vec<u8>,
    /// Its HEVC configuration record.
    pub hvcc: Vec<u8>,
    /// NAL length prefix width.
    pub length_size: usize,
    /// In file order: time in milliseconds, whether it's a keyframe, and the frame's bytes.
    pub packets: Vec<(i64, bool, Vec<u8>)>,
}

/// Reads a whole Matroska file's video track. A Segment of unknown length runs to the end of the
/// data, which is how [`StreamRewriter`] writes one.
pub fn read_video_packets(file: &[u8]) -> Result<VideoPackets, ConvertError> {
    let mut rest = file;
    let head = read_head(rest)?.ok_or(ConvertError::NotMatroska)?;
    if head.id != ID_EBML {
        return Err(ConvertError::NotMatroska);
    }
    let end = head.len + head.size.ok_or(ConvertError::NotMatroska)? as usize;
    rest = rest.get(end..).ok_or(ConvertError::NotMatroska)?;
    let head = read_head(rest)?.ok_or(ConvertError::NotMatroska)?;
    if head.id != ID_SEGMENT {
        return Err(ConvertError::NotMatroska);
    }
    rest = &rest[head.len..];
    if let Some(size) = head.size {
        rest = rest.get(..size as usize).ok_or(ConvertError::Truncated)?;
    }
    let mut video: Option<(u64, Vec<u8>, Vec<u8>, usize)> = None;
    let mut packets = vec![];
    for child in children(rest) {
        let child = child?;
        match child.id {
            ID_TRACKS => {
                for entry in children(child.payload) {
                    let entry = entry?;
                    if entry.id == ID_TRACK_ENTRY
                        && track_field(entry.payload, ID_TRACK_TYPE)? == Some(TRACK_TYPE_VIDEO)
                    {
                        let number = track_field(entry.payload, ID_TRACK_NUMBER)?
                            .ok_or(ConvertError::Malformed("a track has no number"))?;
                        let length_size = check_hevc_track(entry.payload)?;
                        let hvcc = children(entry.payload)
                            .filter_map(Result::ok)
                            .find(|c| c.id == ID_CODEC_PRIVATE)
                            .map(|c| c.payload.to_vec())
                            .unwrap_or_default();
                        video = Some((number, entry.payload.to_vec(), hvcc, length_size));
                    }
                }
            }
            ID_CLUSTER => {
                let (number, ..) = video.as_ref().ok_or(ConvertError::NoTracks)?;
                let mut time = 0i64;
                for item in children(child.payload) {
                    let item = item?;
                    match item.id {
                        ID_TIMESTAMP => time = read_uint(item.payload)? as i64,
                        ID_SIMPLE_BLOCK => {
                            read_block(item.payload, *number, time, true, &mut packets)?;
                        }
                        ID_BLOCK_GROUP => {
                            for inner in children(item.payload) {
                                let inner = inner?;
                                if inner.id == ID_BLOCK {
                                    read_block(inner.payload, *number, time, false, &mut packets)?;
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    let (_, track_entry, hvcc, length_size) = video.ok_or(ConvertError::NoVideoTrack)?;
    Ok(VideoPackets {
        track_entry,
        hvcc,
        length_size,
        packets,
    })
}

/// One track's blocks from a whole Matroska file, read into memory: time in milliseconds, whether it
/// says it's a keyframe, and its bytes. For tests and the self-test. Segments and clusters must say
/// how long they are, except for a Segment of unknown length, which runs to the end of the data.
pub fn read_track_blocks(
    file: &[u8],
    track: u64,
) -> Result<Vec<(i64, bool, Vec<u8>)>, ConvertError> {
    let head = read_head(file)?.ok_or(ConvertError::NotMatroska)?;
    let end = head.len + head.size.ok_or(ConvertError::NotMatroska)? as usize;
    let rest = file.get(end..).ok_or(ConvertError::NotMatroska)?;
    let head = read_head(rest)?.ok_or(ConvertError::NotMatroska)?;
    if head.id != ID_SEGMENT {
        return Err(ConvertError::NotMatroska);
    }
    let mut packets = vec![];
    for child in children(&rest[head.len..]) {
        let child = child?;
        if child.id != ID_CLUSTER {
            continue;
        }
        let mut time = 0i64;
        for item in children(child.payload) {
            let item = item?;
            match item.id {
                ID_TIMESTAMP => time = read_uint(item.payload)? as i64,
                ID_SIMPLE_BLOCK => read_block(item.payload, track, time, true, &mut packets)?,
                ID_BLOCK_GROUP => {
                    for inner in children(item.payload) {
                        let inner = inner?;
                        if inner.id == ID_BLOCK {
                            read_block(inner.payload, track, time, false, &mut packets)?;
                        }
                    }
                }
                _ => {}
            }
        }
    }
    Ok(packets)
}

fn read_block(
    block: &[u8],
    video: u64,
    cluster_time: i64,
    simple: bool,
    packets: &mut Vec<(i64, bool, Vec<u8>)>,
) -> Result<(), ConvertError> {
    const BAD: ConvertError = ConvertError::Malformed("a block is too short");
    let (track, len) = read_size(block)?.ok_or(BAD)?;
    if track != Some(video) {
        return Ok(());
    }
    let rest = block.get(len..).ok_or(BAD)?;
    let &[high, low, flags, ..] = rest else {
        return Err(BAD);
    };
    let time = cluster_time + i64::from(i16::from_be_bytes([high, low]));
    packets.push((time, simple && flags & 0x80 != 0, rest[3..].to_vec()));
    Ok(())
}
