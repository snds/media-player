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

use crate::config::DoviConfig;
use crate::ebml::{self, Child, children, read_head, read_size, read_uint};
use crate::error::{ConvertError, FrameFault};
use crate::frame::{FrameRewriter, Mutant, Options, Stats, first_slice_type, is_leading, is_rasl};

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
pub(crate) const ID_TIMESTAMP: u32 = 0xE7;
pub(crate) const ID_POSITION: u32 = 0xA7;
pub(crate) const ID_PREV_SIZE: u32 = 0xAB;
pub(crate) const ID_SIMPLE_BLOCK: u32 = 0xA3;
pub(crate) const ID_BLOCK_GROUP: u32 = 0xA0;
pub(crate) const ID_BLOCK: u32 = 0xA1;

pub(crate) const TRACK_TYPE_VIDEO: u64 = 1;
pub(crate) const CODEC_HEVC: &[u8] = b"V_MPEGH/ISO/HEVC";
pub(crate) const FOURCC_DVCC: u64 = 0x6476_6343;
pub(crate) const FOURCC_DVVC: u64 = 0x6476_7643;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    /// Before the EBML header.
    Start,
    /// After the header, waiting for the Segment.
    BeforeSegment,
    /// Reading the Segment's children.
    InSegment,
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
    /// Still at the run's first keyframe and the leading frames straight after it.
    at_run_start: bool,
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
            at_run_start: true,
            peak: 0,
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
        self.frames.length_size = check_hevc_track(video[0].payload)?;
        let mut new_payload = Vec::with_capacity(payload.len());
        for child in children(payload) {
            let child = child?;
            match child.id {
                ID_CRC32 | ID_VOID => {}
                ID_TRACK_ENTRY if child.raw.as_ptr() == video[0].raw.as_ptr() => {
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
        for child in children(payload) {
            let child = child?;
            match child.id {
                ID_CRC32 | ID_VOID | ID_POSITION | ID_PREV_SIZE => {}
                ID_TIMESTAMP => {
                    cluster_time = read_uint(child.payload)?;
                    new.extend_from_slice(child.raw);
                }
                ID_SIMPLE_BLOCK => {
                    self.block(ID_SIMPLE_BLOCK, child, video, cluster_time, &mut new)?;
                }
                ID_BLOCK_GROUP => self.block_group(child, video, cluster_time, &mut new)?,
                _ => new.extend_from_slice(child.raw),
            }
        }
        ebml::write_element(out, ID_CLUSTER, &new);
        Ok(())
    }

    fn block_group(
        &mut self,
        group: Child<'_>,
        video: u64,
        cluster_time: u64,
        out: &mut Vec<u8>,
    ) -> Result<(), ConvertError> {
        let mut new = Vec::with_capacity(group.payload.len());
        let mut blocks = 0;
        for child in children(group.payload) {
            let child = child?;
            match child.id {
                ID_CRC32 | ID_VOID => {}
                ID_BLOCK => {
                    blocks += 1;
                    self.block(ID_BLOCK, child, video, cluster_time, &mut new)?;
                }
                _ => new.extend_from_slice(child.raw),
            }
        }
        if blocks != 1 {
            return Err(ConvertError::Malformed("a BlockGroup needs one Block"));
        }
        if !new.is_empty() {
            ebml::write_element(out, ID_BLOCK_GROUP, &new);
        }
        Ok(())
    }

    /// One block: converted if it's the video track's, copied as it is if not.
    fn block(
        &mut self,
        id: u32,
        block: Child<'_>,
        video: u64,
        cluster_time: u64,
        out: &mut Vec<u8>,
    ) -> Result<(), ConvertError> {
        let frame = self.frames.stats.frames;
        let at_frame = |fault: FrameFault| ConvertError::Frame { frame, fault };
        let (track, header_len) =
            read_size(block.payload)?.ok_or_else(|| at_frame(FrameFault::BadBlock))?;
        if track != Some(video) {
            out.extend_from_slice(block.raw);
            return Ok(());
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
        if self.at_run_start {
            let kind = first_slice_type(packet, self.frames.length_size);
            let first_frame = frame == 0 && self.frames.stats.undecodable_leading_dropped == 0;
            if !first_frame {
                if kind.is_some_and(is_rasl) {
                    self.frames.stats.undecodable_leading_dropped += 1;
                    return Ok(());
                }
                self.at_run_start = kind.is_some_and(is_leading);
            }
        }
        let options = self.frames.options;
        if options.wrong(Mutant::DropFrame) && frame == 5 {
            self.frames.stats.frames += 1;
            return Ok(());
        }
        let mut time = [time_high, time_low];
        if options.wrong(Mutant::ShiftTimestamps) {
            time = i16::from_be_bytes(time).wrapping_add(1).to_be_bytes();
        }
        if options.wrong(Mutant::CountTimestamps) {
            let counted = (frame as i64) * 42 - cluster_time as i64;
            time = (counted as i16).to_be_bytes();
        }
        self.frames.time_ms =
            cluster_time as i64 + i64::from(i16::from_be_bytes([time_high, time_low]));
        let mut new = Vec::with_capacity(block.payload.len());
        new.extend_from_slice(&block.payload[..header_len]);
        new.extend_from_slice(&time);
        new.push(flags);
        self.frames.rewrite(packet, &mut new).map_err(at_frame)?;
        ebml::write_element(out, id, &new);
        Ok(())
    }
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

/// Reads the length prefix width from an HEVC configuration record. Refuses one that carries
/// enhancement layer or RPU NAL units, because those would go on into the output.
fn hevc_length_size(hvcc: &[u8]) -> Result<usize, ConvertError> {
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
        if kind == 62 || kind == 63 {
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

fn is_dolby_vision_mapping(mapping: &[u8]) -> Result<bool, ConvertError> {
    for child in children(mapping) {
        let child = child?;
        if child.id == ID_MAPPING_TYPE {
            let kind = read_uint(child.payload)?;
            return Ok(kind == FOURCC_DVCC || kind == FOURCC_DVVC);
        }
    }
    Ok(false)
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
