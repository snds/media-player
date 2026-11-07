//! A Matroska file's keyframes, read without reading its pictures (SRV-081).
//!
//! A remux can only start a segment on one of the source's keyframes, so a whole film's playlist
//! needs to know where they all are before any video is made. There are two ways to find out:
//!
//! - **The cue list.** Most films have one, written for seeking. It's quick, but it's only a claim,
//!   so each cue gets checked against the block it points at: that block must be on the video track,
//!   marked as a keyframe, at the time the cue says, and really a random access picture. One that
//!   fails means the whole list isn't trusted.
//! - **A scan.** Every block's head in the file, in order. It skips the pictures but still touches the
//!   whole length of the file, so on a slow disk it's minutes. It's the fallback.
//!
//! Either way the first frames of each keyframe get a look, for HEVC's leading frames. A segment
//! that opens on a keyframe followed by RASL frames isn't independent: those frames need pictures from
//! the segment before. See [`Keyframe::rasl`].
//!
//! This crate does no I/O of its own: the caller hands over a [`ReadAt`]. That's what lets tests give it
//! a damaged file in memory, and count how much of the file it read.

use std::io;

use thiserror::Error;

use crate::ebml::{Head, children, read_head, read_size, read_uint};
use crate::error::ConvertError;
use crate::frame::{first_slice_type, is_leading, is_rasl};
use crate::matroska::{
    ID_BLOCK, ID_BLOCK_GROUP, ID_CLUSTER, ID_CUES, ID_EBML, ID_INFO, ID_SEEK_HEAD, ID_SEGMENT,
    ID_SIMPLE_BLOCK, ID_TIMESTAMP, ID_TRACK_ENTRY, ID_TRACK_NUMBER, ID_TRACK_TYPE, ID_TRACKS,
    TRACK_TYPE_VIDEO, check_hevc_track, track_field,
};

const ID_TIMESTAMP_SCALE: u32 = 0x2A_D7B1;
const ID_DEFAULT_DURATION: u32 = 0x23_E383;
const ID_SEEK: u32 = 0x4DBB;
const ID_SEEK_ID: u32 = 0x53AB;
const ID_SEEK_POSITION: u32 = 0x53AC;
const ID_CUE_POINT: u32 = 0xBB;
const ID_CUE_TIME: u32 = 0xB3;
const ID_CUE_TRACK_POSITIONS: u32 = 0xB7;
const ID_CUE_TRACK: u32 = 0xF7;
const ID_CUE_CLUSTER_POSITION: u32 = 0xF1;
const ID_CUE_RELATIVE_POSITION: u32 = 0xF0;
const ID_REFERENCE_BLOCK: u32 = 0xFB;

/// How much is read at a time. Most reads only want an element's head, or a frame's first NAL units.
const WINDOW: usize = 8 * 1024;
/// How far into a frame to look for its first slice before giving up on the frame. HDR10+ and other
/// SEI NAL units come before it, and they're small. A frame that needs more isn't a normal one.
const MOST_PEEK: usize = 4 * 1024 * 1024;
/// The most top-level metadata that gets read into memory: the track list, or the cue list.
const MOST_METADATA: u64 = 256 * 1024 * 1024;
/// A cue list with a hole wider than this isn't a cue list for seeking. It might only cue chapters.
pub const MOST_CUE_GAP_MS: i64 = 60_000;

/// Reads bytes from anywhere in a file.
pub trait ReadAt {
    /// Fills as much of `buf` as it can from `pos`, and says how much. 0 means past the end.
    fn read_at(&mut self, pos: u64, buf: &mut [u8]) -> io::Result<usize>;
}

impl ReadAt for &[u8] {
    fn read_at(&mut self, pos: u64, buf: &mut [u8]) -> io::Result<usize> {
        let Some(rest) = usize::try_from(pos).ok().and_then(|p| self.get(p..)) else {
            return Ok(0);
        };
        let n = rest.len().min(buf.len());
        buf[..n].copy_from_slice(&rest[..n]);
        Ok(n)
    }
}

/// Why there's no index.
#[derive(Debug, Error)]
pub enum IndexError {
    /// Reading the file failed.
    #[error("reading the file: {0}")]
    Io(#[from] io::Error),
    /// The file's structure is wrong.
    #[error(transparent)]
    Convert(#[from] ConvertError),
    /// Nothing usable came out of the file.
    #[error("the file has no keyframes it can be cut at")]
    NoKeyframes,
    /// The stream asked for isn't a video track.
    #[error("track {0} isn't a video track")]
    NotVideo(u32),
    /// The file's clock isn't one this can use.
    #[error("the file's time scale is {0}")]
    BadScale(u64),
}

/// Where an index came from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IndexSource {
    /// The file's cue list, each cue checked.
    Cues,
    /// A walk over every block in the file.
    Scan,
    /// FFmpeg's own list of the track's packets, read by the caller. This crate never makes one: it's
    /// how `mp-transcode` indexes what this crate can't read, such as H.264, or anything in MP4.
    Packets,
}

/// Why a cue list wasn't used. Only for saying so.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CueProblem {
    /// There isn't one, or it has no cues for the video track.
    Missing,
    /// Its times don't go up.
    OutOfOrder,
    /// This cue's position has no block on the video track at that time.
    NoBlock(u32),
    /// This cue points at a frame that isn't a keyframe.
    NotKey(u32),
    /// This cue's frame isn't a random access picture.
    NotRandomAccess(u32),
    /// Two neighbouring cues are this far apart.
    TooSparse(i64),
}

/// One place a stream can be entered, with the frames right after it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Keyframe {
    /// When it shows, in milliseconds.
    pub pts_ms: i64,
    /// Where its block starts in the file.
    pub position: u64,
    /// HEVC's NAL unit type for its first slice: 19 and 20 are IDR, 21 is CRA, 16 to 18 are BLA.
    pub nal_type: u8,
    /// RASL frames straight after it. They show before it, and refer to pictures from before it,
    /// so a decoder starting here can't make them.
    pub rasl: u8,
    /// RADL frames straight after it. They show before it, and need only it.
    pub radl: u8,
    /// The earliest show time among it and its leading frames.
    pub earliest_ms: i64,
    /// The same, without RASL frames, which a run leaves out if it opens here.
    pub earliest_decodable_ms: i64,
}

/// A video track's keyframes.
#[derive(Clone, PartialEq, Debug)]
pub struct KeyframeIndex {
    /// Where this came from.
    pub source: IndexSource,
    /// Why the cue list wasn't used, on a scan.
    pub cue_problem: Option<CueProblem>,
    /// In show order, which for keyframes is also decode order.
    pub keyframes: Vec<Keyframe>,
    /// When the last frame stops showing, in milliseconds.
    pub end_ms: i64,
    /// Where the media ends in the file.
    pub media_end: u64,
    /// The track's frame length from its header, in nanoseconds, if it says.
    pub default_duration_ns: Option<u64>,
    /// How many frames follow the last keyframe, itself included.
    pub frames_in_tail: u32,
}

/// Bytes from a [`ReadAt`], read in windows, so walking heads doesn't mean a read per head.
struct Window<R> {
    source: R,
    start: u64,
    data: Vec<u8>,
    reads: u64,
}

impl<R: ReadAt> Window<R> {
    fn new(source: R) -> Window<R> {
        Window {
            source,
            start: 0,
            data: vec![],
            reads: 0,
        }
    }

    /// At least `want` bytes from `pos`, if the file has that many, and perhaps more.
    fn at(&mut self, pos: u64, want: usize) -> io::Result<&[u8]> {
        let held = pos >= self.start && pos + want as u64 <= self.start + self.data.len() as u64;
        if !held {
            let size = want.max(WINDOW);
            self.data.resize(size, 0);
            let mut filled = 0;
            while filled < size {
                self.reads += 1;
                let n = self
                    .source
                    .read_at(pos + filled as u64, &mut self.data[filled..])?;
                if n == 0 {
                    break;
                }
                filled += n;
            }
            self.data.truncate(filled);
            self.start = pos;
        }
        let from = (pos - self.start) as usize;
        Ok(&self.data[from..])
    }

    fn head(&mut self, pos: u64) -> Result<Option<Head>, IndexError> {
        Ok(read_head(self.at(pos, 16)?)?)
    }

    /// A whole element's contents.
    fn body(&mut self, head: &Head, pos: u64) -> Result<Vec<u8>, IndexError> {
        let size = head
            .size
            .filter(|s| *s <= MOST_METADATA)
            .ok_or(ConvertError::Malformed(
                "a metadata element's size is unusable",
            ))?;
        let start = pos + head.len as u64;
        let data = self.at(start, size as usize)?;
        let body = data
            .get(..size as usize)
            .ok_or(ConvertError::Truncated)?
            .to_vec();
        Ok(body)
    }
}

/// What's known before reading any cluster.
struct Layout {
    /// Where the Segment's contents start. Every position in the file's metadata counts from here.
    data_start: u64,
    /// Where the Segment ends, if it says.
    data_end: Option<u64>,
    scale_ns: u64,
    track: u64,
    length_size: usize,
    default_duration_ns: Option<u64>,
    first_cluster: Option<u64>,
    cues: Option<u64>,
}

fn layout<R: ReadAt>(file: &mut Window<R>, stream: u32) -> Result<Layout, IndexError> {
    let not_matroska = || IndexError::Convert(ConvertError::NotMatroska);
    let ebml = file.head(0)?.ok_or_else(not_matroska)?;
    if ebml.id != ID_EBML {
        return Err(not_matroska());
    }
    let at = ebml.len as u64 + ebml.size.ok_or_else(not_matroska)?;
    let segment = file.head(at)?.ok_or_else(not_matroska)?;
    if segment.id != ID_SEGMENT {
        return Err(not_matroska());
    }
    let data_start = at + segment.len as u64;
    let data_end = segment.size.map(|s| data_start + s);
    let mut found = Layout {
        data_start,
        data_end,
        scale_ns: 1_000_000,
        track: 0,
        length_size: 4,
        default_duration_ns: None,
        first_cluster: None,
        cues: None,
    };
    let mut tracks_at = None;
    let mut info_at = None;
    let mut pos = data_start;
    while data_end.is_none_or(|end| pos < end) {
        let Some(head) = file.head(pos)? else { break };
        match head.id {
            ID_SEEK_HEAD => {
                let body = file.body(&head, pos)?;
                for seek in children(&body) {
                    let seek = seek?;
                    if seek.id != ID_SEEK {
                        continue;
                    }
                    let (mut id, mut position) = (0, 0);
                    for field in children(seek.payload) {
                        let field = field?;
                        match field.id {
                            ID_SEEK_ID => id = read_uint(field.payload)?,
                            ID_SEEK_POSITION => position = read_uint(field.payload)?,
                            _ => {}
                        }
                    }
                    let place = data_start + position;
                    match u32::try_from(id) {
                        Ok(ID_CUES) => found.cues = Some(place),
                        Ok(ID_TRACKS) => tracks_at = tracks_at.or(Some(place)),
                        Ok(ID_INFO) => info_at = info_at.or(Some(place)),
                        _ => {}
                    }
                }
            }
            ID_INFO => info_at = Some(pos),
            ID_TRACKS => tracks_at = Some(pos),
            ID_CUES => found.cues = Some(pos),
            ID_CLUSTER => {
                found.first_cluster = Some(pos);
                break;
            }
            _ => {}
        }
        let Some(size) = head.size else {
            return Err(ConvertError::UnknownSize("a top-level element").into());
        };
        pos += head.len as u64 + size;
    }
    if let Some(at) = info_at
        && let Some(head) = file.head(at)?
    {
        let body = file.body(&head, at)?;
        for field in children(&body) {
            let field = field?;
            if field.id == ID_TIMESTAMP_SCALE {
                found.scale_ns = read_uint(field.payload)?;
            }
        }
    }
    if found.scale_ns == 0 || found.scale_ns > 1_000_000_000 {
        return Err(IndexError::BadScale(found.scale_ns));
    }
    let at = tracks_at.ok_or(ConvertError::NoTracks)?;
    let head = file.head(at)?.ok_or(ConvertError::NoTracks)?;
    let body = file.body(&head, at)?;
    let entry = children(&body)
        .filter_map(Result::ok)
        .filter(|c| c.id == ID_TRACK_ENTRY)
        .nth(stream as usize)
        .ok_or(IndexError::NotVideo(stream))?;
    if track_field(entry.payload, ID_TRACK_TYPE)? != Some(TRACK_TYPE_VIDEO) {
        return Err(IndexError::NotVideo(stream));
    }
    found.track = track_field(entry.payload, ID_TRACK_NUMBER)?
        .ok_or(ConvertError::Malformed("a track has no number"))?;
    found.default_duration_ns = track_field(entry.payload, ID_DEFAULT_DURATION)?;
    found.length_size = check_hevc_track(entry.payload)?;
    Ok(found)
}

/// One block, as far as its head says.
#[derive(Clone, Copy, Debug)]
struct Block {
    track: u64,
    /// In the file's own time units.
    time: i64,
    key: bool,
    /// Where its frame's bytes start, and how many there are.
    data: u64,
    data_len: u64,
    /// Where this element starts, and where the next begins.
    start: u64,
    next: u64,
}

/// Walks blocks in file order, across clusters.
struct Walk {
    pos: u64,
    /// The end of the cluster being read, if it's known. `None` with a cluster open means "unknown
    /// length", which ends at the next top-level element.
    cluster_end: Option<u64>,
    in_cluster: bool,
    cluster_time: i64,
    data_end: Option<u64>,
}

impl Walk {
    fn from_cluster(pos: u64, data_end: Option<u64>) -> Walk {
        Walk {
            pos,
            cluster_end: None,
            in_cluster: false,
            cluster_time: 0,
            data_end,
        }
    }

    /// The next block, or `None` at the end of the file.
    fn next<R: ReadAt>(&mut self, file: &mut Window<R>) -> Result<Option<Block>, IndexError> {
        loop {
            if self.data_end.is_some_and(|end| self.pos >= end) {
                return Ok(None);
            }
            if self.in_cluster && self.cluster_end == Some(self.pos) {
                self.in_cluster = false;
            }
            let Some(head) = file.head(self.pos)? else {
                return Ok(None);
            };
            let start = self.pos;
            if head.id == ID_CLUSTER {
                self.in_cluster = true;
                self.pos += head.len as u64;
                self.cluster_end = head.size.map(|s| self.pos + s);
                continue;
            }
            let Some(size) = head.size else {
                return Err(ConvertError::UnknownSize("a child").into());
            };
            let body = start + head.len as u64;
            let next = body + size;
            self.pos = next;
            if !self.in_cluster {
                continue;
            }
            match head.id {
                ID_TIMESTAMP => {
                    let bytes = file.at(body, size as usize)?;
                    let bytes = bytes.get(..size as usize).ok_or(ConvertError::Truncated)?;
                    self.cluster_time = read_uint(bytes)? as i64;
                }
                ID_SIMPLE_BLOCK => {
                    let (track, time, flags, header) = block_head(file, body, size)?;
                    return Ok(Some(Block {
                        track,
                        time: self.cluster_time + time,
                        key: flags & 0x80 != 0,
                        data: body + header,
                        data_len: size.saturating_sub(header),
                        start,
                        next,
                    }));
                }
                ID_BLOCK_GROUP => {
                    if let Some(block) = self.group(file, start, body, next)? {
                        return Ok(Some(block));
                    }
                }
                _ => {}
            }
        }
    }

    /// A group's block. It's a keyframe if it refers to nothing.
    fn group<R: ReadAt>(
        &self,
        file: &mut Window<R>,
        start: u64,
        body: u64,
        next: u64,
    ) -> Result<Option<Block>, IndexError> {
        let mut pos = body;
        let mut found = None;
        let mut refers = false;
        while pos < next {
            let head = file.head(pos)?.ok_or(ConvertError::Truncated)?;
            let size = head.size.ok_or(ConvertError::UnknownSize("a child"))?;
            let inner = pos + head.len as u64;
            match head.id {
                ID_BLOCK => {
                    let (track, time, _, header) = block_head(file, inner, size)?;
                    found = Some((track, time, inner + header, size.saturating_sub(header)));
                }
                ID_REFERENCE_BLOCK => refers = true,
                _ => {}
            }
            pos = inner + size;
        }
        Ok(found.map(|(track, time, data, data_len)| Block {
            track,
            time: self.cluster_time + time,
            key: !refers,
            data,
            data_len,
            start,
            next,
        }))
    }
}

/// A block's track, its time relative to the cluster, its flags, and the length of all that.
fn block_head<R: ReadAt>(
    file: &mut Window<R>,
    at: u64,
    size: u64,
) -> Result<(u64, i64, u8, u64), IndexError> {
    const BAD: ConvertError = ConvertError::Malformed("a block is too short");
    let bytes = file.at(at, 16)?;
    let (track, len) = read_size(bytes)?.ok_or(BAD)?;
    let track = track.ok_or(BAD)?;
    let rest = bytes.get(len..).ok_or(BAD)?;
    let &[high, low, flags, ..] = rest else {
        return Err(BAD.into());
    };
    if size < len as u64 + 3 {
        return Err(BAD.into());
    }
    Ok((
        track,
        i64::from(i16::from_be_bytes([high, low])),
        flags,
        len as u64 + 3,
    ))
}

/// The type of a frame's first slice, looking only as far in as it takes.
fn slice_type<R: ReadAt>(
    file: &mut Window<R>,
    block: &Block,
    length_size: usize,
) -> Result<Option<u8>, IndexError> {
    let whole = usize::try_from(block.data_len).unwrap_or(usize::MAX);
    let mut peek = (WINDOW / 2).min(whole);
    loop {
        let bytes = file.at(block.data, peek)?;
        let bytes = &bytes[..peek.min(bytes.len())];
        let found = first_slice_type(bytes, length_size);
        if found.is_some() || peek >= whole.min(MOST_PEEK) {
            return Ok(found);
        }
        peek = (peek * 4).min(whole).min(MOST_PEEK);
    }
}

fn is_random_access(nal_type: u8) -> bool {
    (16..=23).contains(&nal_type)
}

/// Milliseconds, the way FFmpeg's Matroska reader gets there: nearest, in the file's time units.
fn to_ms(time: i64, scale_ns: u64) -> i64 {
    if scale_ns == 1_000_000 {
        return time;
    }
    let scale = i128::from(scale_ns);
    ((i128::from(time) * scale + 500_000) / 1_000_000) as i64
}

/// Counts the leading frames straight after a keyframe. `walk` is just past the keyframe's own block.
/// Says how many RASL and RADL frames, the earliest show time, and the earliest without the RASL ones.
fn leading<R: ReadAt>(
    file: &mut Window<R>,
    walk: &mut Walk,
    layout: &Layout,
    pts_ms: i64,
) -> Result<(u8, u8, i64, i64), IndexError> {
    let (mut rasl, mut radl, mut earliest, mut decodable) = (0u8, 0u8, pts_ms, pts_ms);
    while let Some(block) = walk.next(file)? {
        if block.track != layout.track {
            continue;
        }
        let Some(kind) = slice_type(file, &block, layout.length_size)? else {
            break;
        };
        if !is_leading(kind) {
            break;
        }
        let time = to_ms(block.time, layout.scale_ns);
        earliest = earliest.min(time);
        if is_rasl(kind) {
            rasl = rasl.saturating_add(1);
        } else {
            radl = radl.saturating_add(1);
            decodable = decodable.min(time);
        }
    }
    Ok((rasl, radl, earliest, decodable))
}

struct Cue {
    time: i64,
    cluster: u64,
    relative: Option<u64>,
}

fn read_cues<R: ReadAt>(
    file: &mut Window<R>,
    layout: &Layout,
) -> Result<Result<Vec<Cue>, CueProblem>, IndexError> {
    let Some(at) = layout.cues else {
        return Ok(Err(CueProblem::Missing));
    };
    let Some(head) = file.head(at)?.filter(|h| h.id == ID_CUES) else {
        return Ok(Err(CueProblem::Missing));
    };
    let body = file.body(&head, at)?;
    let mut out = vec![];
    for point in children(&body) {
        let point = point?;
        if point.id != ID_CUE_POINT {
            continue;
        }
        let mut time = None;
        let mut here = None;
        for field in children(point.payload) {
            let field = field?;
            match field.id {
                ID_CUE_TIME => time = Some(read_uint(field.payload)? as i64),
                ID_CUE_TRACK_POSITIONS => {
                    let (mut track, mut cluster, mut relative) = (None, None, None);
                    for inner in children(field.payload) {
                        let inner = inner?;
                        match inner.id {
                            ID_CUE_TRACK => track = Some(read_uint(inner.payload)?),
                            ID_CUE_CLUSTER_POSITION => cluster = Some(read_uint(inner.payload)?),
                            ID_CUE_RELATIVE_POSITION => relative = Some(read_uint(inner.payload)?),
                            _ => {}
                        }
                    }
                    if track == Some(layout.track)
                        && let Some(cluster) = cluster
                    {
                        here = Some((cluster, relative));
                    }
                }
                _ => {}
            }
        }
        if let (Some(time), Some((cluster, relative))) = (time, here) {
            out.push(Cue {
                time,
                cluster: layout.data_start + cluster,
                relative,
            });
        }
    }
    if out.is_empty() {
        return Ok(Err(CueProblem::Missing));
    }
    if out.windows(2).any(|w| w[1].time <= w[0].time) {
        return Ok(Err(CueProblem::OutOfOrder));
    }
    Ok(Ok(out))
}

/// A cue's own block, found through the cluster it names.
fn cue_block<R: ReadAt>(
    file: &mut Window<R>,
    layout: &Layout,
    cue: &Cue,
) -> Result<Option<(Walk, Block)>, IndexError> {
    let Some(head) = file.head(cue.cluster)? else {
        return Ok(None);
    };
    if head.id != ID_CLUSTER {
        return Ok(None);
    }
    let body = cue.cluster + head.len as u64;
    let mut walk = Walk {
        pos: body,
        cluster_end: head.size.map(|s| body + s),
        in_cluster: true,
        cluster_time: 0,
        data_end: layout.data_end,
    };
    // The cluster's own time comes first, so step to it, and then jump to the cue's block.
    let mut first = file.head(body)?;
    let mut at = body;
    while let Some(h) = first {
        let Some(size) = h.size else { break };
        if h.id == ID_TIMESTAMP {
            let bytes = file.at(at + h.len as u64, size as usize)?;
            let bytes = bytes.get(..size as usize).ok_or(ConvertError::Truncated)?;
            walk.cluster_time = read_uint(bytes)? as i64;
            break;
        }
        at += h.len as u64 + size;
        if walk.cluster_end.is_some_and(|end| at >= end) {
            break;
        }
        first = file.head(at)?;
    }
    if let Some(relative) = cue.relative {
        walk.pos = body + relative;
    } else {
        walk.pos = body;
    }
    while let Some(block) = walk.next(file)? {
        if block.track == layout.track && block.time >= cue.time {
            return Ok(Some((walk, block)));
        }
        if walk.cluster_end.is_some_and(|end| block.next > end) {
            break;
        }
    }
    Ok(None)
}

/// Checks and reads one run of cues. `first` is the first one's place in the whole list.
fn from_cues<R: ReadAt>(
    file: &mut Window<R>,
    layout: &Layout,
    cues: &[Cue],
    first: u32,
) -> Result<Result<Vec<Keyframe>, CueProblem>, IndexError> {
    let mut out = Vec::with_capacity(cues.len());
    for (n, cue) in cues.iter().enumerate() {
        let n = first + n as u32;
        let Some((mut walk, block)) = cue_block(file, layout, cue)? else {
            return Ok(Err(CueProblem::NoBlock(n)));
        };
        if block.time != cue.time {
            return Ok(Err(CueProblem::NoBlock(n)));
        }
        if !block.key {
            return Ok(Err(CueProblem::NotKey(n)));
        }
        let kind = slice_type(file, &block, layout.length_size)?;
        let Some(nal_type) = kind.filter(|k| is_random_access(*k)) else {
            return Ok(Err(CueProblem::NotRandomAccess(n)));
        };
        let pts_ms = to_ms(block.time, layout.scale_ns);
        let (rasl, radl, earliest_ms, earliest_decodable_ms) =
            leading(file, &mut walk, layout, pts_ms)?;
        out.push(Keyframe {
            pts_ms,
            position: block.start,
            nal_type,
            rasl,
            radl,
            earliest_ms,
            earliest_decodable_ms,
        });
    }
    Ok(Ok(out))
}

/// [`from_cues`] on several threads, each with its own handle on the file. A cue takes a few small
/// reads scattered through the file, and a solid state disk answers those about as fast as it's asked.
fn from_cues_together<R: ReadAt, F: Fn() -> io::Result<R> + Sync>(
    open: &F,
    layout: &Layout,
    cues: &[Cue],
    threads: usize,
) -> Result<Result<Vec<Keyframe>, CueProblem>, IndexError> {
    let share = cues.len().div_ceil(threads.max(1)).max(1);
    let results: Vec<_> = std::thread::scope(|scope| {
        let handles: Vec<_> = cues
            .chunks(share)
            .enumerate()
            .map(|(i, chunk)| {
                scope.spawn(move || {
                    let mut file = Window::new(open()?);
                    from_cues(&mut file, layout, chunk, (i * share) as u32)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|_| Err(ConvertError::Malformed("an index thread died").into()))
            })
            .collect()
    });
    let mut out = Vec::with_capacity(cues.len());
    for result in results {
        match result? {
            Ok(keys) => out.extend(keys),
            Err(problem) => return Ok(Err(problem)),
        }
    }
    if let Some(gap) = out
        .windows(2)
        .map(|w: &[Keyframe]| w[1].pts_ms - w[0].pts_ms)
        .find(|gap| *gap > MOST_CUE_GAP_MS)
    {
        return Ok(Err(CueProblem::TooSparse(gap)));
    }
    Ok(Ok(out))
}

fn scan<R: ReadAt>(
    file: &mut Window<R>,
    layout: &Layout,
    first_cluster: u64,
) -> Result<Vec<Keyframe>, IndexError> {
    let mut out = vec![];
    let mut walk = Walk::from_cluster(first_cluster, layout.data_end);
    let mut pending: Option<Block> = None;
    loop {
        let block = match pending.take() {
            Some(block) => block,
            None => match walk.next(file)? {
                Some(block) => block,
                None => break,
            },
        };
        if block.track != layout.track || !block.key {
            continue;
        }
        let Some(nal_type) = slice_type(file, &block, layout.length_size)? else {
            continue;
        };
        // Marked as a keyframe, but a decoder can't start here. It isn't a place to cut.
        if !is_random_access(nal_type) {
            continue;
        }
        let pts_ms = to_ms(block.time, layout.scale_ns);
        let (mut rasl, mut radl, mut earliest, mut decodable) = (0u8, 0u8, pts_ms, pts_ms);
        while let Some(after) = walk.next(file)? {
            if after.track != layout.track {
                continue;
            }
            let kind = slice_type(file, &after, layout.length_size)?;
            let Some(kind) = kind.filter(|k| is_leading(*k)) else {
                pending = Some(after);
                break;
            };
            let time = to_ms(after.time, layout.scale_ns);
            earliest = earliest.min(time);
            if is_rasl(kind) {
                rasl = rasl.saturating_add(1);
            } else {
                radl = radl.saturating_add(1);
                decodable = decodable.min(time);
            }
        }
        out.push(Keyframe {
            pts_ms,
            position: block.start,
            nal_type,
            rasl,
            radl,
            earliest_ms: earliest,
            earliest_decodable_ms: decodable,
        });
    }
    Ok(out)
}

/// When the last frame stops, walking from the last keyframe to the end. A frame's length comes from
/// the header, or else from the frames just walked.
fn film_end<R: ReadAt>(
    file: &mut Window<R>,
    layout: &Layout,
    last: &Keyframe,
) -> Result<(i64, u64, u32), IndexError> {
    let mut walk = Walk::from_cluster(last.position, layout.data_end);
    // A keyframe's position is its block, inside a cluster, so step back into a cluster's frame of
    // reference: its time comes from the block's own offset against the keyframe's known time.
    let head = file.head(last.position)?.ok_or(ConvertError::Truncated)?;
    walk.in_cluster = true;
    let mut times = vec![];
    let mut end = last.position;
    if head.id == ID_SIMPLE_BLOCK || head.id == ID_BLOCK_GROUP {
        let size = head.size.ok_or(ConvertError::UnknownSize("a child"))?;
        let body = last.position + head.len as u64;
        let relative = if head.id == ID_SIMPLE_BLOCK {
            block_head(file, body, size)?.1
        } else {
            walk.group(file, last.position, body, body + size)?
                .map_or(0, |b| b.time)
        };
        walk.cluster_time = reverse_ms(last.pts_ms, layout.scale_ns) - relative;
    }
    while let Some(block) = walk.next(file)? {
        end = block.next;
        if block.track == layout.track {
            times.push(to_ms(block.time, layout.scale_ns));
        }
    }
    times.sort_unstable();
    let frames = times.len() as u32;
    let frame_ms = match layout.default_duration_ns {
        Some(ns) if ns > 0 => (ns as f64 / 1e6).round() as i64,
        _ => {
            let (Some(first), Some(last)) = (times.first(), times.last()) else {
                return Err(IndexError::NoKeyframes);
            };
            if times.len() > 1 {
                ((last - first) as f64 / (times.len() - 1) as f64).round() as i64
            } else {
                0
            }
        }
    };
    let last_time = *times.last().ok_or(IndexError::NoKeyframes)?;
    Ok((last_time + frame_ms, end, frames))
}

fn reverse_ms(ms: i64, scale_ns: u64) -> i64 {
    if scale_ns == 1_000_000 {
        return ms;
    }
    ((i128::from(ms) * 1_000_000 + i128::from(scale_ns) / 2) / i128::from(scale_ns)) as i64
}

/// Reads a file's keyframes for the `stream`th track, counted as FFmpeg counts them, from its cue list
/// if that holds up, and from a scan if not. `open` gives a new handle on the file, and is called once
/// for each of `threads` that check cues, and once more for the rest.
pub fn read_keyframes<R, F>(
    open: F,
    stream: u32,
    threads: usize,
) -> Result<KeyframeIndex, IndexError>
where
    R: ReadAt,
    F: Fn() -> io::Result<R> + Sync,
{
    let mut file = Window::new(open()?);
    let layout = layout(&mut file, stream)?;
    let cued = match read_cues(&mut file, &layout)? {
        Ok(cues) => from_cues_together(&open, &layout, &cues, threads)?,
        Err(problem) => Err(problem),
    };
    finish(file, layout, cued)
}

/// As [`read_keyframes`], ignoring the cue list, to check one against the other.
pub fn scan_keyframes<R: ReadAt>(source: R, stream: u32) -> Result<KeyframeIndex, IndexError> {
    let mut file = Window::new(source);
    let layout = layout(&mut file, stream)?;
    finish(file, layout, Err(CueProblem::Missing))
}

fn finish<R: ReadAt>(
    mut file: Window<R>,
    layout: Layout,
    cued: Result<Vec<Keyframe>, CueProblem>,
) -> Result<KeyframeIndex, IndexError> {
    let (source_kind, cue_problem, keyframes) = match cued {
        Ok(keyframes) => (IndexSource::Cues, None, keyframes),
        Err(problem) => {
            let first = layout.first_cluster.ok_or(IndexError::NoKeyframes)?;
            (
                IndexSource::Scan,
                Some(problem),
                scan(&mut file, &layout, first)?,
            )
        }
    };
    let last = keyframes.last().ok_or(IndexError::NoKeyframes)?;
    let (end_ms, media_end, frames_in_tail) = film_end(&mut file, &layout, last)?;
    Ok(KeyframeIndex {
        source: source_kind,
        cue_problem,
        keyframes,
        end_ms,
        media_end,
        default_duration_ns: layout.default_duration_ns,
        frames_in_tail,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::{Layer, p7_clip};

    fn index_of(file: &[u8], stream: u32) -> Result<KeyframeIndex, IndexError> {
        read_keyframes(|| Ok(file), stream, 2)
    }

    #[test]
    fn a_file_with_no_cues_is_scanned_and_says_why() {
        let clip = p7_clip(Layer::Mel, &[]).unwrap();
        let index = index_of(&clip, 0).unwrap();
        assert_eq!(index.source, IndexSource::Scan);
        assert_eq!(index.cue_problem, Some(CueProblem::Missing));
        assert_eq!(index.keyframes.len(), 18);
        assert!(
            index
                .keyframes
                .windows(2)
                .all(|w| w[1].pts_ms > w[0].pts_ms)
        );
        assert!(
            index.end_ms > 8_900 && index.end_ms < 9_100,
            "{}",
            index.end_ms
        );
    }

    #[test]
    fn asking_for_a_track_that_isnt_video_is_refused() {
        let clip = crate::synth::p7_clip_with_other_track(Layer::Mel).unwrap();
        assert!(index_of(&clip, 0).is_ok());
        assert!(matches!(index_of(&clip, 1), Err(IndexError::NotVideo(1))));
        assert!(matches!(index_of(&clip, 2), Err(IndexError::NotVideo(2))));
    }

    #[test]
    fn nonsense_is_refused() {
        assert!(index_of(b"not a film at all, not even close", 0).is_err());
        assert!(index_of(b"", 0).is_err());
    }

    #[test]
    fn times_convert_from_a_scale_other_than_a_millisecond() {
        assert_eq!(to_ms(41, 1_000_000), 41);
        assert_eq!(to_ms(417, 100_000), 42);
        assert_eq!(reverse_ms(42, 100_000), 420);
    }
}
