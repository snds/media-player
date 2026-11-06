//! Synthetic profile 7 clips, for tests and the server's self-test. None of this runs on a real film.
//!
//! The method is the same as `spikes/server-media/scripts/srv-003-convert.sh`, in Rust so that it
//! needs no other tools: a real HEVC base layer, with each frame given upstream's sample RPU and an
//! enhancement layer. Here the enhancement layer is a copy of the frame's own slices, wrapped as
//! Dolby Vision enhancement data. A real profile 7 player wouldn't show a sensible picture from
//! this. It only tests the plumbing and the metadata.
//!
//! The base clip came from `fixtures/make-base-hevc.sh`, and upstream's samples are MIT-licensed:
//! `fixtures/upstream/SOURCE.txt` says where they came from.

use crate::config::DoviConfig;
use crate::ebml::{self, write_element, write_uint_element};
use crate::error::ConvertError;
use crate::frame::nal_units;
use crate::matroska::{
    FOURCC_DVCC, ID_BLOCK, ID_BLOCK_GROUP, ID_BLOCK_MAPPING, ID_CLUSTER, ID_EBML, ID_INFO,
    ID_MAPPING_DATA, ID_MAPPING_TYPE, ID_SEGMENT, ID_SIMPLE_BLOCK, ID_TIMESTAMP, ID_TRACK_ENTRY,
    ID_TRACK_NUMBER, ID_TRACK_TYPE, ID_TRACKS, VideoPackets, read_video_packets,
};

const BLOCK_DURATION: u32 = 0x9B;

/// 128x72, 10-bit HEVC, 9 seconds at 23.976, with B-frames and a keyframe every 1.5 s. Test pattern.
pub const BASE_CLIP: &[u8] = include_bytes!("../fixtures/base-hevc.mkv");
/// Upstream's FEL frame, profile 7.
pub const FEL_ORIG: &[u8] = include_bytes!("../fixtures/upstream/fel_orig.bin");
/// Upstream's expected profile 8.1 output for [`FEL_ORIG`], with the mapping curves kept.
pub const FEL_TO_81: &[u8] = include_bytes!("../fixtures/upstream/fel_to_81.bin");
/// Upstream's MEL frame, profile 7.
pub const MEL_ORIG: &[u8] = include_bytes!("../fixtures/upstream/mel_orig.bin");
/// Upstream's expected profile 8.1 output for [`MEL_ORIG`].
pub const MEL_TO_81: &[u8] = include_bytes!("../fixtures/upstream/mel_to_81.bin");
/// Upstream's profile 8 sample.
pub const PROFILE_8: &[u8] = include_bytes!("../fixtures/upstream/profile8.bin");
/// Upstream's profile 5 sample.
pub const PROFILE_5: &[u8] = include_bytes!("../fixtures/upstream/profile5.bin");
/// Upstream's profile 4 sample.
pub const PROFILE_4: &[u8] = include_bytes!("../fixtures/upstream/profile4.bin");

/// Turns one of upstream's sample files into an RPU NAL unit, by swapping its start code for the
/// two-byte NAL header.
pub fn rpu_nal(sample: &[u8]) -> Vec<u8> {
    let mut out = vec![0x7c, 0x01];
    out.extend_from_slice(&sample[4..]);
    out
}

/// Which kind of profile 7.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layer {
    /// Minimal enhancement layer.
    Mel,
    /// Full enhancement layer.
    Fel,
}

impl Layer {
    /// The sample frame's metadata.
    pub fn sample(self) -> &'static [u8] {
        match self {
            Layer::Mel => MEL_ORIG,
            Layer::Fel => FEL_ORIG,
        }
    }

    /// What it must become.
    pub fn known_answer(self) -> &'static [u8] {
        match self {
            Layer::Mel => MEL_TO_81,
            Layer::Fel => FEL_TO_81,
        }
    }
}

/// Something wrong with a clip, so a test can check it's refused. Frame numbers count from 0.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// This frame has no RPU.
    NoRpu(usize),
    /// This frame's RPU has one byte changed, so its CRC check fails.
    BrokenRpu(usize),
    /// This frame's RPU is this other sample, such as another profile.
    OtherRpu(usize, &'static [u8]),
    /// This frame has two RPUs.
    TwoRpus(usize),
    /// This frame's block says it's laced.
    Laced(usize),
    /// This frame has a NAL length running past its end.
    BadNalLength(usize),
    /// This frame has an extra NAL unit in another HEVC layer.
    OtherLayer(usize),
    /// The track has no Dolby Vision configuration.
    NoConfig,
    /// The track's Dolby Vision configuration says this profile.
    ConfigProfile(u8),
}

/// A clip's Matroska file, whole.
pub fn p7_clip(layer: Layer, faults: &[Fault]) -> Result<Vec<u8>, ConvertError> {
    p7_clip_from(&read_video_packets(BASE_CLIP)?, layer, faults, false)
}

/// As [`p7_clip`], with a second track of small fake audio blocks between the frames.
pub fn p7_clip_with_other_track(layer: Layer) -> Result<Vec<u8>, ConvertError> {
    p7_clip_from(&read_video_packets(BASE_CLIP)?, layer, &[], true)
}

/// As [`p7_clip`], with the clip's frames repeated this many times one after another, for a test that
/// needs more bytes than a pipe holds.
pub fn p7_clip_repeated(layer: Layer, times: usize) -> Result<Vec<u8>, ConvertError> {
    let base = read_video_packets(BASE_CLIP)?;
    let last = base.packets.iter().map(|p| p.0).max().unwrap_or(0);
    // One frame on from the last, at this clip's rate.
    let span = last + 42;
    let mut long = base.clone();
    long.packets = (0..times as i64)
        .flat_map(|n| {
            base.packets
                .iter()
                .map(move |(t, key, data)| (t + n * span, *key, data.clone()))
        })
        .collect();
    p7_clip_from(&long, layer, &[], false)
}

/// As [`p7_clip`], from any other HEVC Matroska file, for measuring speed at a real bitrate.
pub fn p7_clip_from_file(base_file: &[u8], layer: Layer) -> Result<Vec<u8>, ConvertError> {
    p7_clip_from(&read_video_packets(base_file)?, layer, &[], false)
}

/// As [`p7_clip`], with Matroska's colour tags on the track, numbered as in CICP, the way a real film's
/// are. 9, 16, 9 is BT.2020 with PQ. The picture itself doesn't change.
pub fn p7_clip_with_colour(
    layer: Layer,
    primaries: u64,
    transfer: u64,
    matrix: u64,
) -> Result<Vec<u8>, ConvertError> {
    const ID_VIDEO: u32 = 0xE0;
    const ID_COLOUR: u32 = 0x55B0;
    let mut base = read_video_packets(BASE_CLIP)?;
    let mut colour = vec![];
    write_uint_element(&mut colour, 0x55B1, matrix);
    write_uint_element(&mut colour, 0x55BA, transfer);
    write_uint_element(&mut colour, 0x55BB, primaries);
    let mut entry = vec![];
    let mut found = false;
    for child in ebml::children(&base.track_entry) {
        let child = child?;
        if child.id != ID_VIDEO {
            entry.extend_from_slice(child.raw);
            continue;
        }
        found = true;
        let mut video = vec![];
        for inner in ebml::children(child.payload) {
            let inner = inner?;
            if inner.id != ID_COLOUR {
                video.extend_from_slice(inner.raw);
            }
        }
        write_element(&mut video, ID_COLOUR, &colour);
        write_element(&mut entry, ID_VIDEO, &video);
    }
    if !found {
        return Err(ConvertError::Malformed("the base clip's track isn't video"));
    }
    base.track_entry = entry;
    p7_clip_from(&base, layer, &[], false)
}

/// As [`p7_clip`], with each frame in a BlockGroup, next to a BlockDuration, instead of a SimpleBlock.
/// FFmpeg writes this shape when a frame has extra data with it, such as HDR10+.
pub fn p7_clip_in_block_groups(layer: Layer) -> Result<Vec<u8>, ConvertError> {
    let clip = p7_clip(layer, &[])?;
    let mut out = vec![];
    let head = |d: &[u8]| ebml::read_head(d).and_then(|h| h.ok_or(ConvertError::Truncated));
    let first = head(&clip)?;
    let header_end = first.len + first.size.unwrap_or(0) as usize;
    out.extend_from_slice(&clip[..header_end]);
    let segment = head(&clip[header_end..])?;
    let mut new_segment = vec![];
    for child in ebml::children(&clip[header_end + segment.len..]) {
        let child = child?;
        if child.id != ID_CLUSTER {
            new_segment.extend_from_slice(child.raw);
            continue;
        }
        let mut cluster = vec![];
        for item in ebml::children(child.payload) {
            let item = item?;
            if item.id != ID_SIMPLE_BLOCK {
                cluster.extend_from_slice(item.raw);
                continue;
            }
            let mut group = vec![];
            write_element(&mut group, ID_BLOCK, item.payload);
            write_uint_element(&mut group, BLOCK_DURATION, 42);
            write_element(&mut cluster, ID_BLOCK_GROUP, &group);
        }
        write_element(&mut new_segment, ID_CLUSTER, &cluster);
    }
    ebml::write_id(&mut out, ID_SEGMENT);
    ebml::write_size(&mut out, new_segment.len() as u64);
    out.extend_from_slice(&new_segment);
    Ok(out)
}

/// As [`p7_clip`], opening at this frame, as a run after a seek does.
pub fn p7_clip_from_frame(layer: Layer, first: usize) -> Result<Vec<u8>, ConvertError> {
    let mut base = read_video_packets(BASE_CLIP)?;
    base.packets.drain(..first);
    p7_clip_from(&base, layer, &[], false)
}

/// As [`p7_clip`], with each frame in this many slices. Only the first has the original's content: the
/// others are its copy, marked as not first, each with a different last byte. They can't be decoded,
/// and nothing here decodes them. Real Blu-ray films have several slices a frame.
pub fn p7_clip_multi_slice(layer: Layer, slices: u8) -> Result<Vec<u8>, ConvertError> {
    let mut base = read_video_packets(BASE_CLIP)?;
    let size = base.length_size;
    for (_, _, packet) in &mut base.packets {
        let mut new = vec![];
        for nal in nal_units(packet, size) {
            let nal = nal.map_err(|fault| ConvertError::Frame { frame: 0, fault })?;
            let write = |out: &mut Vec<u8>, nal: &[u8]| {
                out.extend_from_slice(&(nal.len() as u32).to_be_bytes()[4 - size..]);
                out.extend_from_slice(nal);
            };
            write(&mut new, nal);
            if (nal[0] >> 1) & 0x3f <= 31 {
                for n in 1..slices {
                    let mut more = nal.to_vec();
                    more[2] &= 0x7f;
                    more.push(n);
                    write(&mut new, &more);
                }
            }
        }
        *packet = new;
    }
    p7_clip_from(&base, layer, &[], false)
}

/// As [`p7_clip_from_frame`], with the leading frames straight after that first frame marked RADL
/// instead of RASL. RADL frames can be decoded from the keyframe alone.
pub fn p7_clip_from_frame_with_radl(layer: Layer, first: usize) -> Result<Vec<u8>, ConvertError> {
    let mut base = read_video_packets(BASE_CLIP)?;
    base.packets.drain(..first);
    let opening = base.packets[0].0;
    let size = base.length_size;
    for (time, _, packet) in base.packets.iter_mut().skip(1) {
        if *time >= opening {
            break;
        }
        let mut at = 0;
        while at + size < packet.len() {
            let len = packet[at..at + size]
                .iter()
                .fold(0usize, |n, b| (n << 8) | usize::from(*b));
            // Type 6, RADL_N, with the header's other bits as they were.
            packet[at + size] = (packet[at + size] & 0x81) | (6 << 1);
            at += size + len;
        }
    }
    p7_clip_from(&base, layer, &[], false)
}

/// The block of the fake audio track that goes with frame `n`, for checking it arrives unchanged.
pub fn other_track_payload(n: usize) -> Vec<u8> {
    (0..64).map(|i| (i as u8) ^ (n as u8)).collect()
}

fn frame_with_layers(
    base: &VideoPackets,
    packet: &[u8],
    frame: usize,
    layer: Layer,
    faults: &[Fault],
) -> Result<Vec<u8>, ConvertError> {
    let size = base.length_size;
    let write_nal = |out: &mut Vec<u8>, nal: &[u8]| {
        out.extend_from_slice(&(nal.len() as u32).to_be_bytes()[4 - size..]);
        out.extend_from_slice(nal);
    };
    let mut out = packet.to_vec();
    for nal in nal_units(packet, size) {
        let nal = nal.map_err(|fault| ConvertError::Frame {
            frame: frame as u64,
            fault,
        })?;
        if (nal[0] >> 1) & 0x3f <= 31 {
            let mut wrapped = vec![0x7e, 0x01];
            wrapped.extend_from_slice(nal);
            write_nal(&mut out, &wrapped);
        }
    }
    let mut sample = rpu_nal(layer.sample());
    let mut with_rpu = true;
    for fault in faults {
        match *fault {
            Fault::NoRpu(n) if n == frame => with_rpu = false,
            Fault::BrokenRpu(n) if n == frame => {
                let middle = sample.len() / 2;
                sample[middle] ^= 0x10;
            }
            Fault::OtherRpu(n, other) if n == frame => sample = rpu_nal(other),
            Fault::TwoRpus(n) if n == frame => {
                let extra = sample.clone();
                write_nal(&mut out, &extra);
            }
            Fault::OtherLayer(n) if n == frame => {
                // nuh_layer_id 1 on a suffix SEI, which isn't a type the rewriter treats specially.
                write_nal(&mut out, &[0x4e, 0x09, 0x00, 0x80]);
            }
            _ => {}
        }
    }
    if with_rpu {
        write_nal(&mut out, &sample);
    }
    if faults.contains(&Fault::BadNalLength(frame)) {
        out.extend_from_slice(&[0, 0, 0xff, 0xff, 1, 2]);
    }
    Ok(out)
}

fn p7_clip_from(
    base: &VideoPackets,
    layer: Layer,
    faults: &[Fault],
    other_track: bool,
) -> Result<Vec<u8>, ConvertError> {
    let mut entry = base.track_entry.clone();
    let config_profile = faults.iter().find_map(|f| match f {
        Fault::ConfigProfile(p) => Some(*p),
        _ => None,
    });
    if !faults.contains(&Fault::NoConfig) {
        let mut record = DoviConfig::profile7_record(6);
        if let Some(profile) = config_profile {
            record[2] = (profile << 1) | (record[2] & 1);
        }
        let mut mapping = vec![];
        write_uint_element(&mut mapping, ID_MAPPING_TYPE, FOURCC_DVCC);
        write_element(&mut mapping, ID_MAPPING_DATA, &record);
        write_element(&mut entry, ID_BLOCK_MAPPING, &mapping);
    }
    let mut tracks = vec![];
    write_element(&mut tracks, ID_TRACK_ENTRY, &entry);
    if other_track {
        let mut audio = vec![];
        write_uint_element(&mut audio, ID_TRACK_NUMBER, 2);
        write_uint_element(&mut audio, ID_TRACK_TYPE, 2);
        write_element(&mut audio, 0x86, b"A_FAKE");
        write_element(&mut tracks, ID_TRACK_ENTRY, &audio);
    }

    let mut segment = vec![];
    // TimestampScale 1 ms, and the writing application's name, which Matroska requires.
    let mut info = vec![];
    write_uint_element(&mut info, 0x2AD7B1, 1_000_000);
    write_element(&mut info, 0x4D80, b"mp-dovi synth");
    write_element(&mut info, 0x5741, b"mp-dovi synth");
    write_element(&mut segment, ID_INFO, &info);
    write_element(&mut segment, ID_TRACKS, &tracks);

    let mut cluster = vec![];
    let mut cluster_time = 0i64;
    for (n, (time, key, packet)) in base.packets.iter().enumerate() {
        if *key || n == 0 {
            if !cluster.is_empty() {
                write_element(&mut segment, ID_CLUSTER, &cluster);
            }
            cluster.clear();
            cluster_time = *time;
            write_uint_element(&mut cluster, ID_TIMESTAMP, cluster_time as u64);
        }
        let mut block = vec![0x81];
        block.extend_from_slice(&((time - cluster_time) as i16).to_be_bytes());
        let laced = faults.contains(&Fault::Laced(n));
        block.push(u8::from(*key) << 7 | if laced { 0b0010 } else { 0 });
        block.extend_from_slice(&frame_with_layers(base, packet, n, layer, faults)?);
        write_element(&mut cluster, ID_SIMPLE_BLOCK, &block);
        if other_track {
            let mut audio = vec![0x82];
            audio.extend_from_slice(&((time - cluster_time) as i16).to_be_bytes());
            audio.push(0x80);
            audio.extend_from_slice(&other_track_payload(n));
            write_element(&mut cluster, ID_SIMPLE_BLOCK, &audio);
        }
    }
    write_element(&mut segment, ID_CLUSTER, &cluster);

    let mut header = vec![];
    write_uint_element(&mut header, 0x4286, 1);
    write_uint_element(&mut header, 0x42F7, 1);
    write_uint_element(&mut header, 0x42F2, 4);
    write_uint_element(&mut header, 0x42F3, 8);
    write_element(&mut header, 0x4282, b"matroska");
    write_uint_element(&mut header, 0x4287, 4);
    write_uint_element(&mut header, 0x4285, 2);
    let mut file = vec![];
    write_element(&mut file, ID_EBML, &header);
    ebml::write_id(&mut file, ID_SEGMENT);
    ebml::write_size(&mut file, segment.len() as u64);
    file.extend_from_slice(&segment);
    Ok(file)
}
