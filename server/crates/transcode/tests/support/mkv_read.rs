//! A second Matroska reader, and what a stream must be, for checking the Matroska route (SRV-264). It's
//! written separately and shares nothing with `mp_dovi`'s reader, the rewriter, or FFmpeg, so a mistake
//! in any of those can't hide here. It reads as it goes, and holds a block at a time, so a film fits.
//!
//! The other thing here is a plain HTTP client that says whether a chunked response really ended: a
//! stream cut short has to look cut short.

// The tests and the example each use a different part of this file.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};

const EBML: u32 = 0x1A45_DFA3;
const SEGMENT: u32 = 0x1853_8067;
const SEEK_HEAD: u32 = 0x114D_9B74;
const INFO: u32 = 0x1549_A966;
const TRACKS: u32 = 0x1654_AE6B;
const CLUSTER: u32 = 0x1F43_B675;
const CUES: u32 = 0x1C53_BB6B;
const TAGS: u32 = 0x1254_C367;
const CHAPTERS: u32 = 0x1043_A770;
const ATTACHMENTS: u32 = 0x1941_A469;
const TOP_LEVEL: [u32; 7] = [SEEK_HEAD, INFO, TRACKS, CLUSTER, CUES, TAGS, CHAPTERS];

/// One block of one track.
#[derive(Clone, Debug)]
pub struct Block {
    pub track: u64,
    pub time_ms: i64,
    /// A SimpleBlock's keyframe flag. A block in a group has no flag, and this is false.
    pub key: bool,
    pub discardable: bool,
    pub lacing: u8,
    pub data: Vec<u8>,
}

/// One track's header, as far as these checks care.
#[derive(Clone, Debug, Default)]
pub struct Track {
    pub number: u64,
    pub kind: u64,
    pub codec: String,
    /// The four letters of each block mapping.
    pub mappings: Vec<String>,
    /// The Dolby Vision record, if there's a `dvcC` or `dvvC` mapping.
    pub dolby_record: Option<Vec<u8>>,
    pub name_of_mappings: Vec<String>,
    /// The codec's own configuration.
    pub private: Vec<u8>,
    /// The `Colour` element's values and its mastering display's, by element ID, as numbers.
    pub colour: Vec<(u32, String)>,
}

/// What a stream's layout says, up to where it's been read.
#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub segment_size_known: bool,
    /// Top-level elements met, each once, in order.
    pub top_level: Vec<u32>,
    pub info_has_duration: bool,
    pub tags_say_duration: bool,
    pub tracks: Vec<Track>,
    /// Bytes read when the first cluster began.
    pub bytes_before_clusters: Option<u64>,
    pub cluster_times_backwards: u32,
    /// BlockGroups with no Block in them, which mean nothing to a reader.
    pub groups_without_a_block: u32,
}

/// Reads blocks out of a Matroska stream, from its start or from a cluster partway through a file.
pub struct MkvReader<R> {
    r: R,
    pos: u64,
    started: bool,
    /// Inside a cluster: where it ends, if it says.
    cluster: Option<Option<u64>>,
    cluster_time: i64,
    last_cluster_time: i64,
    /// A head read while looking for the end of a cluster of unknown length.
    pending: Option<(u32, Option<u64>)>,
    pub layout: Layout,
    pending_blocks: VecDeque<Block>,
}

impl<R: Read> MkvReader<R> {
    pub fn new(r: R) -> MkvReader<R> {
        MkvReader {
            r,
            pos: 0,
            started: false,
            cluster: None,
            cluster_time: 0,
            last_cluster_time: i64::MIN,
            pending: None,
            layout: Layout::default(),
            pending_blocks: VecDeque::new(),
        }
    }

    /// For a reader already at a cluster's first byte, partway through a file.
    pub fn from_cluster(r: R) -> MkvReader<R> {
        MkvReader {
            started: true,
            ..MkvReader::new(r)
        }
    }

    fn byte(&mut self) -> Result<Option<u8>, String> {
        let mut one = [0u8];
        match self.r.read(&mut one) {
            Ok(0) => Ok(None),
            Ok(_) => {
                self.pos += 1;
                Ok(Some(one[0]))
            }
            Err(e) => Err(format!("read failed at byte {}: {e}", self.pos)),
        }
    }

    fn exact(&mut self, n: u64) -> Result<Vec<u8>, String> {
        let mut out = vec![];
        let got = (&mut self.r)
            .take(n)
            .read_to_end(&mut out)
            .map_err(|e| format!("read failed at byte {}: {e}", self.pos))?;
        self.pos += got as u64;
        if got as u64 != n {
            return Err(format!(
                "the stream ended at byte {}, partway through an element",
                self.pos
            ));
        }
        Ok(out)
    }

    fn skip(&mut self, n: u64) -> Result<(), String> {
        let got = std::io::copy(&mut (&mut self.r).take(n), &mut std::io::sink())
            .map_err(|e| format!("read failed at byte {}: {e}", self.pos))?;
        self.pos += got;
        if got != n {
            return Err(format!(
                "the stream ended at byte {}, partway through an element",
                self.pos
            ));
        }
        Ok(())
    }

    /// An element's ID and length. `None` at the very end of the data.
    fn head(&mut self) -> Result<Option<(u32, Option<u64>)>, String> {
        let Some(first) = self.byte()? else {
            return Ok(None);
        };
        let width = first.leading_zeros() + 1;
        if width > 4 {
            return Err(format!("no element ID at byte {}", self.pos));
        }
        let mut id = u32::from(first);
        for _ in 1..width {
            let b = self.byte()?.ok_or("the stream ended inside an ID")?;
            id = (id << 8) | u32::from(b);
        }
        let first = self.byte()?.ok_or("the stream ended inside a length")?;
        let width = first.leading_zeros() + 1;
        if width > 8 {
            return Err(format!("no element length at byte {}", self.pos));
        }
        let mut size = u64::from(first) & ((1u64 << (8 - width)) - 1);
        let mut all_ones = size == (1u64 << (8 - width)) - 1;
        for _ in 1..width {
            let b = self.byte()?.ok_or("the stream ended inside a length")?;
            all_ones &= b == 0xff;
            size = (size << 8) | u64::from(b);
        }
        Ok(Some((id, (!all_ones).then_some(size))))
    }

    fn note_top(&mut self, id: u32) {
        if !self.layout.top_level.contains(&id) {
            self.layout.top_level.push(id);
        }
    }

    /// The next block of any track. `None` when the stream has ended between elements.
    pub fn next_block(&mut self) -> Result<Option<Block>, String> {
        if !self.started {
            self.started = true;
            let (id, size) = self.head()?.ok_or("the stream is empty")?;
            if id != EBML {
                return Err(format!("it starts with {id:x}, not an EBML header"));
            }
            self.skip(size.ok_or("the EBML header has no length")?)?;
            let (id, size) = self.head()?.ok_or("no Segment")?;
            if id != SEGMENT {
                return Err(format!("{id:x} where a Segment should be"));
            }
            self.layout.segment_size_known = size.is_some();
        }
        loop {
            if let Some(block) = self.pending_blocks.pop_front() {
                return Ok(Some(block));
            }
            // At the end of a cluster that says how long it is?
            if let Some(Some(end)) = self.cluster
                && self.pos >= end
            {
                self.cluster = None;
            }
            let Some((id, size)) = self
                .pending
                .take()
                .map_or_else(|| self.head(), |h| Ok(Some(h)))?
            else {
                return Ok(None);
            };
            if self.cluster.is_some() {
                if self.cluster == Some(None) && TOP_LEVEL.contains(&id) {
                    self.cluster = None;
                    self.pending = Some((id, size));
                    continue;
                }
                let size = size.ok_or("an element in a cluster has no length")?;
                match id {
                    0xE7 => {
                        let bytes = self.exact(size)?;
                        self.cluster_time = big_endian(&bytes) as i64;
                        if self.cluster_time < self.last_cluster_time {
                            self.layout.cluster_times_backwards += 1;
                        }
                        self.last_cluster_time = self.cluster_time;
                    }
                    0xA3 => {
                        let bytes = self.exact(size)?;
                        self.pending_blocks
                            .push_back(parse_block(bytes, self.cluster_time, true)?);
                    }
                    0xA0 => {
                        let bytes = self.exact(size)?;
                        if !Kids(&bytes).any(|(inner, _)| inner == 0xA1) {
                            self.layout.groups_without_a_block += 1;
                        }
                        for (inner, payload) in Kids(&bytes) {
                            if inner == 0xA1 {
                                self.pending_blocks.push_back(parse_block(
                                    payload.to_vec(),
                                    self.cluster_time,
                                    false,
                                )?);
                            }
                        }
                    }
                    _ => self.skip(size)?,
                }
                continue;
            }
            self.note_top(id);
            match id {
                CLUSTER => {
                    if self.layout.bytes_before_clusters.is_none() {
                        self.layout.bytes_before_clusters = Some(self.pos);
                    }
                    self.cluster = Some(size.map(|s| self.pos + s));
                }
                INFO => {
                    let bytes = self.exact(size.ok_or("the Info has no length")?)?;
                    self.layout.info_has_duration = Kids(&bytes).any(|(k, _)| k == 0x4489);
                }
                TAGS => {
                    let bytes = self.exact(size.ok_or("the Tags have no length")?)?;
                    self.layout.tags_say_duration |= bytes.windows(8).any(|w| w == b"DURATION");
                }
                TRACKS => {
                    let bytes = self.exact(size.ok_or("the Tracks have no length")?)?;
                    self.layout.tracks = Kids(&bytes)
                        .filter(|(k, _)| *k == 0xAE)
                        .map(|(_, entry)| parse_track(entry))
                        .collect();
                }
                _ => self.skip(size.ok_or("a top-level element has no length")?)?,
            }
        }
    }

    /// What it's reading from.
    pub fn inner(&self) -> &R {
        &self.r
    }

    pub fn track_with_codec(&self, codec: &str) -> Option<u64> {
        self.layout
            .tracks
            .iter()
            .find(|t| t.codec == codec)
            .map(|t| t.number)
    }
}

fn big_endian(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0u64, |n, b| (n << 8) | u64::from(*b))
}

/// The elements inside a master element whose bytes are all here. Stops at anything malformed.
struct Kids<'a>(&'a [u8]);

impl<'a> Iterator for Kids<'a> {
    type Item = (u32, &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        let d = self.0;
        let first = *d.first()?;
        let id_width = first.leading_zeros() as usize + 1;
        let size_first = *d.get(id_width)?;
        let size_width = size_first.leading_zeros() as usize + 1;
        let head = id_width + size_width;
        let id = big_endian(d.get(..id_width)?) as u32;
        let raw = big_endian(d.get(id_width..head)?);
        let size = (raw & ((1u64 << (7 * size_width)) - 1)) as usize;
        let payload = d.get(head..head + size)?;
        self.0 = &d[head + size..];
        Some((id, payload))
    }
}

fn parse_track(entry: &[u8]) -> Track {
    let mut track = Track::default();
    for (id, payload) in Kids(entry) {
        match id {
            0xD7 => track.number = big_endian(payload),
            0x83 => track.kind = big_endian(payload),
            0x86 => track.codec = String::from_utf8_lossy(payload).into_owned(),
            0x63A2 => track.private = payload.to_vec(),
            0xE0 => {
                for (inner, colour) in Kids(payload) {
                    if inner == 0x55B0 {
                        track.colour = colour_values(colour);
                    }
                }
            }
            0x41E4 => {
                let mut kind = String::new();
                let mut data = None;
                for (inner, value) in Kids(payload) {
                    match inner {
                        0x41E7 => {
                            kind = String::from_utf8_lossy(&big_endian(value).to_be_bytes()[4..])
                                .into_owned();
                        }
                        0x41ED => data = Some(value.to_vec()),
                        0x41A4 => track
                            .name_of_mappings
                            .push(String::from_utf8_lossy(value).into_owned()),
                        _ => {}
                    }
                }
                if kind == "dvcC" || kind == "dvvC" {
                    track.dolby_record = data;
                }
                track.mappings.push(kind);
            }
            _ => {}
        }
    }
    track
}

/// A `Colour` element's values: unsigned numbers, and the mastering display's floats to five places.
fn colour_values(colour: &[u8]) -> Vec<(u32, String)> {
    let mut out = vec![];
    for (id, value) in Kids(colour) {
        if id == 0x55D0 {
            for (inner, float) in Kids(value) {
                let f = match float.len() {
                    4 => f64::from(f32::from_be_bytes(float.try_into().unwrap())),
                    8 => f64::from_be_bytes(float.try_into().unwrap()),
                    _ => f64::NAN,
                };
                out.push((inner, format!("{f:.5}")));
            }
        } else {
            out.push((id, big_endian(value).to_string()));
        }
    }
    out.sort();
    out
}

fn parse_block(bytes: Vec<u8>, cluster_time: i64, simple: bool) -> Result<Block, String> {
    let first = *bytes.first().ok_or("an empty block")?;
    let width = first.leading_zeros() as usize + 1;
    let track =
        big_endian(bytes.get(..width).ok_or("a block is too short")?) & ((1u64 << (7 * width)) - 1);
    let &[high, low, flags] = bytes.get(width..width + 3).ok_or("a block is too short")? else {
        return Err("a block is too short".into());
    };
    Ok(Block {
        track,
        time_ms: cluster_time + i64::from(i16::from_be_bytes([high, low])),
        key: simple && flags & 0x80 != 0,
        discardable: simple && flags & 0x01 != 0,
        lacing: flags & 0x06,
        data: bytes[width + 3..].to_vec(),
    })
}

/// The HEVC type of a frame's first slice, with NAL lengths this wide.
pub fn first_slice_kind(frame: &[u8], width: usize) -> Option<u8> {
    let mut rest = frame;
    while rest.len() > width {
        let len = big_endian(&rest[..width]) as usize;
        let nal = rest.get(width..width + len)?;
        let kind = (*nal.first()? >> 1) & 0x3f;
        if kind <= 31 {
            return Some(kind);
        }
        rest = &rest[width + len..];
    }
    None
}

/// What a source frame must become: the same NAL units in the same order, with the enhancement layer
/// gone and the RPU as the conversion library makes it. Worked out with its own walk of the lengths.
pub fn converted_frame(frame: &[u8], width: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(frame.len());
    let mut rest = frame;
    while !rest.is_empty() {
        let head = rest.get(..width).ok_or("a NAL length is cut short")?;
        let len = big_endian(head) as usize;
        let nal = rest
            .get(width..width + len)
            .ok_or("a NAL unit is cut short")?;
        match (nal[0] >> 1) & 0x3f {
            63 => {}
            62 => {
                let rpu = mp_dovi::convert_rpu_nal(nal, mp_dovi::Options::default())
                    .map_err(|e| format!("the source's RPU didn't convert: {e}"))?;
                out.extend_from_slice(&(rpu.len() as u32).to_be_bytes()[4 - width..]);
                out.extend_from_slice(&rpu);
            }
            _ => out.extend_from_slice(&rest[..width + len]),
        }
        rest = &rest[width + len..];
    }
    Ok(out)
}

/// Where a stream opens.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Opening {
    /// The film's start. Its opening RASL frames go, and nothing else.
    FilmStart,
    /// A keyframe: nothing before it, its RASL frames gone, and sound from this time.
    Keyframe { key_ms: i64, sound_from_ms: i64 },
}

/// One expected block.
pub struct Wanted {
    pub time_ms: i64,
    pub key: bool,
    /// The frame's own first slice says decoding can begin here. False for sound.
    pub random_access: bool,
    pub discardable: bool,
    pub lacing: u8,
    pub data: Vec<u8>,
}

/// A source film's picture and sound, as a stream opening at some point must carry them. It reads the
/// source directly, so FFmpeg's reading of the file isn't what the output is held to.
pub struct SourceStream<R> {
    reader: MkvReader<R>,
    video_track: u64,
    sound_track: Option<u64>,
    length_width: usize,
    opening: Opening,
    video: VecDeque<Wanted>,
    sound: VecDeque<Wanted>,
    /// Still before the opening keyframe.
    before_key: bool,
    /// Still in the opening frames, where RASL frames go.
    at_opening: bool,
    first_frame_seen: bool,
    /// A plain copy: frames as they are, with no conversion.
    copy: bool,
    /// H.264, where there's no RASL marking: everything after the opening that shows before it goes, and
    /// only the keyframe flag says where decoding can begin.
    avc: bool,
    opening_ms: Option<i64>,
    pub video_frames_read: u64,
    pub rasl_left_out: u64,
    pub video_before_opening: u64,
    /// Sound blocks with an earlier time than the opening's, read and left out.
    pub sound_before_opening: u64,
    /// True if nothing was read before the sound's opening, so a window started too late to tell.
    pub saw_sound_before_opening: bool,
    /// Sound blocks holding exactly one TrueHD access unit, and others.
    pub sound_one_unit: u64,
    pub sound_other: u64,
    /// Source order and time of the frame to watch, as a written frame's number: for a fault's prediction.
    pub watch_frame_ms: Option<i64>,
    pub watched_frame_number: Option<u64>,
    /// And the same for a sound packet.
    pub watch_sound_ms: Option<i64>,
    pub watched_sound_number: Option<u64>,
    sound_written: u64,
    frames_written: u64,
}

impl<R: Read> SourceStream<R> {
    /// `tracks` are the source's video track and sound track numbers, and `length_width` its NAL length
    /// width. The reader may start early: everything before the opening gets left out.
    pub fn new(
        reader: MkvReader<R>,
        video_track: u64,
        sound_track: Option<u64>,
        length_width: usize,
        opening: Opening,
    ) -> SourceStream<R> {
        SourceStream {
            reader,
            video_track,
            sound_track,
            length_width,
            opening,
            video: VecDeque::new(),
            sound: VecDeque::new(),
            before_key: matches!(opening, Opening::Keyframe { .. }),
            at_opening: true,
            first_frame_seen: false,
            copy: false,
            avc: false,
            opening_ms: None,
            video_frames_read: 0,
            rasl_left_out: 0,
            video_before_opening: 0,
            sound_before_opening: 0,
            saw_sound_before_opening: false,
            sound_one_unit: 0,
            sound_other: 0,
            watch_frame_ms: None,
            watched_frame_number: None,
            watch_sound_ms: None,
            watched_sound_number: None,
            sound_written: 0,
            frames_written: 0,
        }
    }

    /// As [`SourceStream::new`], for a plain copy (SRV-283): every frame as the source has it. `avc` for
    /// H.264, whose opening rule goes by time.
    pub fn copying(
        reader: MkvReader<R>,
        video_track: u64,
        sound_track: Option<u64>,
        length_width: usize,
        opening: Opening,
        avc: bool,
    ) -> SourceStream<R> {
        SourceStream {
            copy: true,
            avc,
            ..SourceStream::new(reader, video_track, sound_track, length_width, opening)
        }
    }

    /// Reads on until one more block for either track is queued. False at the source's end.
    fn pull(&mut self) -> Result<bool, String> {
        loop {
            let Some(block) = self.reader.next_block()? else {
                return Ok(false);
            };
            if block.track == self.video_track {
                if self.take_video(block)? {
                    return Ok(true);
                }
            } else if Some(block.track) == self.sound_track && self.take_sound(block) {
                return Ok(true);
            }
        }
    }

    fn take_video(&mut self, block: Block) -> Result<bool, String> {
        self.video_frames_read += 1;
        let kind = if self.avc {
            None
        } else {
            first_slice_kind(&block.data, self.length_width)
        };
        let random_access = if self.avc {
            block.key
        } else {
            kind.is_some_and(|k| (16..=23).contains(&k))
        };
        if let Opening::Keyframe { key_ms, .. } = self.opening
            && self.before_key
        {
            if block.time_ms != key_ms || !random_access {
                self.video_before_opening += 1;
                return Ok(false);
            }
            self.before_key = false;
        }
        // The first frame is the opening keyframe. RASL frames right after it go, and leading frames
        // of the other sort stay and don't end the opening. In H.264, whatever shows before it goes.
        if self.avc {
            match self.opening_ms {
                None => self.opening_ms = Some(block.time_ms),
                Some(opening) if self.at_opening && block.time_ms < opening => {
                    self.rasl_left_out += 1;
                    return Ok(false);
                }
                Some(_) => self.at_opening = false,
            }
        } else if self.first_frame_seen && self.at_opening {
            if kind.is_some_and(|k| matches!(k, 8 | 9)) {
                self.rasl_left_out += 1;
                return Ok(false);
            }
            if !kind.is_some_and(|k| (6..=9).contains(&k)) {
                self.at_opening = false;
            }
        }
        self.first_frame_seen = true;
        if self.watch_frame_ms == Some(block.time_ms) && self.watched_frame_number.is_none() {
            self.watched_frame_number = Some(self.frames_written);
        }
        self.frames_written += 1;
        self.video.push_back(Wanted {
            time_ms: block.time_ms,
            key: block.key,
            random_access,
            discardable: block.discardable,
            lacing: block.lacing,
            data: if self.copy {
                block.data
            } else {
                converted_frame(&block.data, self.length_width)?
            },
        });
        Ok(true)
    }

    fn take_sound(&mut self, block: Block) -> bool {
        if let Opening::Keyframe { sound_from_ms, .. } = self.opening
            && block.time_ms < sound_from_ms
        {
            self.sound_before_opening += 1;
            self.saw_sound_before_opening = true;
            return false;
        }
        if is_one_unit(&block.data) {
            self.sound_one_unit += 1;
        } else {
            self.sound_other += 1;
        }
        if self.watch_sound_ms == Some(block.time_ms) && self.watched_sound_number.is_none() {
            self.watched_sound_number = Some(self.sound_written);
        }
        self.sound_written += 1;
        self.sound.push_back(Wanted {
            time_ms: block.time_ms,
            key: block.key,
            random_access: false,
            discardable: block.discardable,
            lacing: block.lacing,
            data: block.data,
        });
        true
    }

    fn next_video(&mut self) -> Result<Option<Wanted>, String> {
        while self.video.is_empty() {
            if !self.pull()? {
                return Ok(None);
            }
        }
        Ok(self.video.pop_front())
    }

    fn next_sound(&mut self) -> Result<Option<Wanted>, String> {
        while self.sound.is_empty() {
            if !self.pull()? {
                return Ok(None);
            }
        }
        Ok(self.sound.pop_front())
    }
}

/// True if a block is one TrueHD access unit: its first word gives its length, in 16-bit words.
pub fn is_one_unit(block: &[u8]) -> bool {
    block.len() >= 2
        && (usize::from(block[0] & 0x0f) << 8 | usize::from(block[1])) * 2 == block.len()
}

/// True if a TrueHD access unit opens with a major sync, where a decoder can begin.
pub fn has_major_sync(block: &[u8]) -> bool {
    block.get(4..8) == Some(&[0xf8, 0x72, 0x6f, 0xba][..])
}

/// How one track's comparison went.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub compared: u64,
    pub differing: u64,
}

/// How a stream's comparison with its source went. Each fault starts with the name of the check, so a
/// negative control can say which check caught it.
#[derive(Clone, Debug, Default)]
pub struct Comparison {
    pub video: Tally,
    pub sound: Tally,
    pub faults: Vec<String>,
    pub first_video_ms: Option<i64>,
    pub first_sound_ms: Option<i64>,
    pub first_major_sync_ms: Option<i64>,
    /// The output's blocks holding exactly one access unit, and others.
    pub out_one_unit: u64,
    pub out_other: u64,
    /// The source says a frame may be discarded, and the output doesn't. FFmpeg's reader doesn't keep
    /// that flag. It's advice to a decoder under load, and nothing is decoded differently without it.
    pub discardable_flags_lost: u64,
    /// Frames the source doesn't flag as keyframes, the output does, and whose own slices say they're
    /// random access pictures. FFmpeg's reader works this out from the frame, and it's right. Only
    /// that's allowed: a flag on any other frame is a fault.
    pub key_flags_added: u64,
    /// Sound blocks that came out with an earlier time than the block before.
    pub sound_backwards: u64,
    /// Keyframes that came out with an earlier time than the keyframe before.
    pub keyframes_backwards: u64,
    pub source_left: Tally,
    /// The output stopped being readable, which is what a stream cut short looks like.
    pub read_error: Option<String>,
}

const MOST_FAULTS: usize = 24;

impl Comparison {
    fn fault(&mut self, text: String) {
        if self.faults.len() < MOST_FAULTS {
            self.faults.push(text);
        }
    }

    pub fn has(&self, check: &str) -> bool {
        self.faults
            .iter()
            .any(|f| f.starts_with(&format!("{check}:")))
    }
}

fn first_difference(a: &[u8], b: &[u8]) -> String {
    let at = a.iter().zip(b).position(|(x, y)| x != y);
    format!("{} bytes against {}, first at {at:?}", a.len(), b.len())
}

/// Reads `out` and holds every block to what the source says. `until_frames` stops after that many video
/// frames, for a stream that isn't read to its end: then nothing is said about how the two end.
///
/// Only a frame's picture and metadata, its time, and its keyframe and lacing flags are held. Which
/// cluster a block is in isn't, because that's for FFmpeg's writer to choose.
pub fn compare_stream<O: Read, S: Read>(
    out: &mut MkvReader<O>,
    source: &mut SourceStream<S>,
    until_frames: Option<u64>,
    mut on_block: impl FnMut(&Block),
) -> Comparison {
    let mut c = Comparison::default();
    let mut last_sound = i64::MIN;
    let mut last_key = i64::MIN;
    loop {
        if until_frames.is_some_and(|n| c.video.compared >= n) {
            return c;
        }
        let block = match out.next_block() {
            Ok(Some(block)) => block,
            Ok(None) => break,
            Err(e) => {
                c.read_error = Some(e.clone());
                c.fault(format!("stream: {e}"));
                return c;
            }
        };
        on_block(&block);
        let video = out
            .track_with_codec("V_MPEGH/ISO/HEVC")
            .or_else(|| out.track_with_codec("V_MPEG4/ISO/AVC"));
        let sound = out.track_with_codec("A_TRUEHD");
        if Some(block.track) == video {
            let n = c.video.compared;
            c.first_video_ms.get_or_insert(block.time_ms);
            let wanted = match source.next_video() {
                Ok(w) => w,
                Err(e) => {
                    c.fault(format!("source: {e}"));
                    return c;
                }
            };
            c.video.compared += 1;
            let Some(wanted) = wanted else {
                c.video.differing += 1;
                c.fault(format!(
                    "video: frame {n} at {} ms came out, and the source has no more",
                    block.time_ms
                ));
                continue;
            };
            let mut same = true;
            if wanted.data != block.data {
                same = false;
                c.fault(format!(
                    "video: frame {n} at {} ms differs: {}",
                    wanted.time_ms,
                    first_difference(&wanted.data, &block.data)
                ));
            }
            if wanted.time_ms != block.time_ms {
                same = false;
                c.fault(format!(
                    "timestamps: frame {n} was {} ms and came out {} ms",
                    wanted.time_ms, block.time_ms
                ));
            }
            let added = block.key && !wanted.key && wanted.random_access;
            if added {
                c.key_flags_added += 1;
            }
            if (wanted.key != block.key && !added) || wanted.lacing != block.lacing {
                same = false;
                c.fault(format!("flags: frame {n} at {} ms", wanted.time_ms));
            }
            if wanted.discardable && !block.discardable {
                c.discardable_flags_lost += 1;
            }
            if !same {
                c.video.differing += 1;
            }
            if block.key {
                if block.time_ms < last_key {
                    c.keyframes_backwards += 1;
                    c.fault(format!("order: keyframe at {} ms", block.time_ms));
                }
                last_key = block.time_ms;
            }
        } else if Some(block.track) == sound {
            let n = c.sound.compared;
            c.first_sound_ms.get_or_insert(block.time_ms);
            if has_major_sync(&block.data) && c.first_major_sync_ms.is_none() {
                c.first_major_sync_ms = Some(block.time_ms);
            }
            if is_one_unit(&block.data) {
                c.out_one_unit += 1;
            } else {
                c.out_other += 1;
            }
            if block.time_ms < last_sound {
                c.sound_backwards += 1;
                c.fault(format!(
                    "order: sound packet {n} at {} ms came after {last_sound} ms",
                    block.time_ms
                ));
            }
            last_sound = block.time_ms;
            let wanted = match source.next_sound() {
                Ok(w) => w,
                Err(e) => {
                    c.fault(format!("source: {e}"));
                    return c;
                }
            };
            c.sound.compared += 1;
            let Some(wanted) = wanted else {
                c.sound.differing += 1;
                c.fault(format!(
                    "sound: packet {n} at {} ms came out, and the source has no more",
                    block.time_ms
                ));
                continue;
            };
            let mut same = true;
            if wanted.data != block.data {
                same = false;
                c.fault(format!(
                    "sound: packet {n} at {} ms differs: {}",
                    wanted.time_ms,
                    first_difference(&wanted.data, &block.data)
                ));
            }
            if wanted.time_ms != block.time_ms {
                same = false;
                c.fault(format!(
                    "timestamps: sound packet {n} was {} ms and came out {} ms",
                    wanted.time_ms, block.time_ms
                ));
            }
            if wanted.key != block.key || wanted.lacing != block.lacing {
                same = false;
                c.fault(format!("flags: sound packet {n} at {} ms", wanted.time_ms));
            }
            if !same {
                c.sound.differing += 1;
            }
        } else {
            c.fault(format!(
                "tracks: a block of track {} came out, and only picture and sound should",
                block.track
            ));
        }
    }
    if out.layout.cluster_times_backwards > 0 {
        let n = out.layout.cluster_times_backwards;
        c.fault(format!("order: {n} clusters went back in time"));
    }
    // Whatever's left in the source wasn't sent.
    while let Ok(Some(_)) = source.next_video() {
        c.source_left.compared += 1;
    }
    while let Ok(Some(_)) = source.next_sound() {
        c.source_left.differing += 1;
    }
    if c.source_left.compared > 0 {
        c.fault(format!(
            "video: {} frames in the source didn't come out",
            c.source_left.compared
        ));
    }
    if c.source_left.differing > 0 {
        c.fault(format!(
            "sound: {} packets in the source didn't come out",
            c.source_left.differing
        ));
    }
    c
}

/// What's wrong with a stream's layout, for a player that has only the stream to go on, after a Dolby
/// Vision rewrite. Each starts with `header:`.
pub fn layout_faults(layout: &Layout) -> Vec<String> {
    let mut out = stream_layout_faults(layout);
    let mut fault = |text: &str| out.push(format!("header: {text}"));
    match layout.tracks.iter().find(|t| t.kind == 1) {
        None => {}
        Some(video) => {
            if video.mappings.iter().any(|m| m == "hvcE") {
                fault("the enhancement layer's configuration is still there");
            }
            if video.mappings.iter().any(|m| m == "dvcC") {
                fault("the track still says dvcC");
            }
            if !video.mappings.iter().any(|m| m == "dvvC") {
                fault("the track doesn't say dvvC");
            }
            match video.dolby_record.as_deref() {
                // Bytes 2 and 4: profile, then compatibility in the top four bits.
                Some(record) if record.len() >= 5 => {
                    let profile = record[2] >> 1;
                    let flags = record[3];
                    let compatibility = record[4] >> 4;
                    if profile != 8 || compatibility != 1 {
                        fault("the record isn't profile 8 with compatibility 1");
                    }
                    // rpu, el, bl, in the low three bits.
                    if flags & 0b111 != 0b101 {
                        fault(
                            "the record doesn't say RPU and base layer, without enhancement layer",
                        );
                    }
                }
                _ => fault("there's no Dolby Vision record"),
            }
        }
    }
    out
}

/// What's wrong with a plain copy's layout (SRV-283): what's wrong with any live stream's, and a video
/// track that doesn't say what the source's says, in its codec, its configuration, its block mappings
/// with their Dolby Vision record, and every colour value the source has. Each starts with `header:`.
pub fn copy_layout_faults(layout: &Layout, source: &Track) -> Vec<String> {
    let mut out = stream_layout_faults(layout);
    let mut fault = |text: String| out.push(format!("header: {text}"));
    let Some(video) = layout.tracks.iter().find(|t| t.kind == 1) else {
        return out;
    };
    if video.codec != source.codec {
        fault(format!(
            "the codec is {}, not {}",
            video.codec, source.codec
        ));
    }
    if video.private != source.private {
        fault("the codec's configuration changed".into());
    }
    if video.mappings != source.mappings {
        fault(format!(
            "the block mappings are {:?}, not {:?}",
            video.mappings, source.mappings
        ));
    }
    if video.dolby_record != source.dolby_record {
        fault("the Dolby Vision record changed".into());
    }
    for value in &source.colour {
        if !video.colour.contains(value) {
            fault(format!("colour element {:x} isn't {}", value.0, value.1));
        }
    }
    out
}

/// What's wrong with any live stream's layout: what it says that it can't know, and what a reader needs.
fn stream_layout_faults(layout: &Layout) -> Vec<String> {
    let mut out = vec![];
    let mut fault = |text: &str| out.push(format!("header: {text}"));
    if layout.segment_size_known {
        fault("the Segment says how long it is, and that can't be known");
    }
    if layout.info_has_duration {
        fault("the Info has a Duration, and that can't be known");
    }
    if layout.tags_say_duration {
        fault("the Tags have a DURATION, and that can't be known");
    }
    if layout.top_level.contains(&CUES) {
        fault("there's a cue list, with byte positions that can't be known");
    }
    if layout.top_level.contains(&SEEK_HEAD) {
        fault("there's a seek table, with byte positions that can't be known");
    }
    if layout.top_level.contains(&CHAPTERS) || layout.top_level.contains(&ATTACHMENTS) {
        fault("chapters or attachments went along");
    }
    if layout.bytes_before_clusters.is_none() {
        fault("there are no clusters");
    }
    if layout.groups_without_a_block > 0 {
        fault("a BlockGroup has no Block");
    }
    if layout.cluster_times_backwards > 0 {
        fault("a cluster's time goes back");
    }
    if !layout.tracks.iter().any(|t| t.kind == 1) {
        fault("there's no video track");
    }
    out
}

/// A response read off a socket as it comes.
pub struct HttpStream {
    r: BufReader<TcpStream>,
    pub status: u16,
    pub headers: Vec<(String, String)>,
    chunked: bool,
    chunk_left: u64,
    /// The final chunk came, so this response ended as it should.
    pub ended_whole: bool,
    /// The connection went before the final chunk.
    pub cut_short: bool,
    done: bool,
}

impl HttpStream {
    /// Sends a request, on a fresh connection, and reads up to the end of the response's head.
    pub fn request(
        addr: SocketAddr,
        method: &str,
        path: &str,
        extra: &[&str],
    ) -> std::io::Result<HttpStream> {
        Self::request_as(addr, method, path, extra, "HTTP/1.1")
    }

    pub fn request_as(
        addr: SocketAddr,
        method: &str,
        path: &str,
        extra: &[&str],
        version: &str,
    ) -> std::io::Result<HttpStream> {
        let mut socket = TcpStream::connect(addr)?;
        let mut text = format!("{method} {path} {version}\r\nHost: test\r\nConnection: close\r\n");
        for line in extra {
            text.push_str(line);
            text.push_str("\r\n");
        }
        text.push_str("\r\n");
        socket.write_all(text.as_bytes())?;
        let mut r = BufReader::with_capacity(256 * 1024, socket);
        let mut line = String::new();
        r.read_line(&mut line)?;
        let status = line
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let mut headers = vec![];
        loop {
            let mut line = String::new();
            if r.read_line(&mut line)? == 0 || line == "\r\n" {
                break;
            }
            if let Some((k, v)) = line.trim_end().split_once(':') {
                headers.push((k.to_ascii_lowercase(), v.trim().to_owned()));
            }
        }
        let chunked = headers
            .iter()
            .any(|(k, v)| k == "transfer-encoding" && v.contains("chunked"));
        Ok(HttpStream {
            r,
            status,
            headers,
            chunked,
            chunk_left: 0,
            ended_whole: false,
            cut_short: false,
            done: false,
        })
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// Reads everything left, as it stands when the connection ends.
    pub fn body(mut self) -> (Vec<u8>, HttpStream) {
        let mut all = vec![];
        let _ = self.read_to_end(&mut all);
        (all, self)
    }
}

impl Read for HttpStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.done {
            return Ok(0);
        }
        if !self.chunked {
            return match self.r.read(buf) {
                Ok(0) => {
                    self.done = true;
                    self.ended_whole = true;
                    Ok(0)
                }
                other => other,
            };
        }
        if self.chunk_left == 0 {
            let mut line = String::new();
            match self.r.read_line(&mut line) {
                Ok(0) | Err(_) => {
                    self.done = true;
                    self.cut_short = true;
                    return Ok(0);
                }
                Ok(_) => {}
            }
            if line.trim().is_empty() {
                // The line ending after a chunk's data.
                line.clear();
                match self.r.read_line(&mut line) {
                    Ok(0) | Err(_) => {
                        self.done = true;
                        self.cut_short = true;
                        return Ok(0);
                    }
                    Ok(_) => {}
                }
            }
            let Ok(size) = u64::from_str_radix(line.trim(), 16) else {
                self.done = true;
                self.cut_short = true;
                return Ok(0);
            };
            if size == 0 {
                self.done = true;
                self.ended_whole = true;
                return Ok(0);
            }
            self.chunk_left = size;
        }
        let want = buf.len().min(self.chunk_left as usize);
        match self.r.read(&mut buf[..want]) {
            Ok(0) | Err(_) => {
                self.done = true;
                self.cut_short = true;
                Ok(0)
            }
            Ok(n) => {
                self.chunk_left -= n as u64;
                Ok(n)
            }
        }
    }
}
