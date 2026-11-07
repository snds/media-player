//! Reads just enough of a fragmented MP4 stream to cut it into HLS segments: where the boxes end, and
//! when each frame shows. Times come from the standard's arithmetic: the fragment's `tfdt`, plus the
//! durations so far, plus the frame's composition offset, less the edit list's start.

/// A box's type and contents.
type RawBox<'a> = (&'a [u8], &'a [u8]);

fn boxes(data: &[u8]) -> Result<Vec<RawBox<'_>>, String> {
    let mut out = vec![];
    let mut rest = data;
    while !rest.is_empty() {
        let Some(BoxHead { kind, head, total }) = read_box_head(rest)? else {
            return Err("a box runs past the end of its parent".into());
        };
        let Some(whole) = rest.get(..total) else {
            return Err("a box runs past the end of its parent".into());
        };
        out.push((kind, &whole[head..]));
        rest = &rest[total..];
    }
    Ok(out)
}

fn child<'a>(data: &'a [u8], name: &str) -> Result<&'a [u8], String> {
    boxes(data)?
        .into_iter()
        .find(|(kind, _)| *kind == name.as_bytes())
        .map(|(_, body)| body)
        .ok_or_else(|| format!("there's no {name} box"))
}

fn u32_at(body: &[u8], at: usize) -> Result<u32, String> {
    body.get(at..at + 4)
        .and_then(|b| b.try_into().ok())
        .map(u32::from_be_bytes)
        .ok_or_else(|| "a box is cut short".to_owned())
}

fn u64_at(body: &[u8], at: usize) -> Result<u64, String> {
    body.get(at..at + 8)
        .and_then(|b| b.try_into().ok())
        .map(u64::from_be_bytes)
        .ok_or_else(|| "a box is cut short".to_owned())
}

/// A box's type, its head's length and its whole length.
pub(crate) struct BoxHead<'a> {
    pub(crate) kind: &'a [u8],
    pub(crate) head: usize,
    pub(crate) total: usize,
}

/// Reads a box's head. `None` means not enough bytes yet.
pub(crate) fn read_box_head(data: &[u8]) -> Result<Option<BoxHead<'_>>, String> {
    if data.len() < 8 {
        return Ok(None);
    }
    let size = u64::from(u32_at(data, 0)?);
    let (head, total) = match size {
        // A box that runs to the end of the file can't happen in a stream we're still reading.
        0 => return Err("a box has no length".into()),
        1 => {
            if data.len() < 16 {
                return Ok(None);
            }
            (16, u64_at(data, 8)?)
        }
        n => (8, n),
    };
    if total < head as u64 {
        return Err("a box is shorter than its own head".into());
    }
    let total = usize::try_from(total).map_err(|_| "a box is too long".to_owned())?;
    Ok(Some(BoxHead {
        kind: &data[4..8],
        head,
        total,
    }))
}

/// What an init segment says about its video track.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Init {
    /// The video track's ID in fragments.
    pub track: u32,
    /// Ticks per second.
    pub timescale: u64,
    /// Sample duration when a fragment doesn't say.
    default_duration: u32,
    /// The edit list's start, in ticks. A player takes this off every time.
    media_time: i64,
}

impl Init {
    /// Reads `ftyp` and `moov`, or just `moov`.
    pub fn parse(init: &[u8]) -> Result<Init, String> {
        let moov = child(init, "moov")?;
        let mut video = None;
        for (kind, trak) in boxes(moov)? {
            if kind != b"trak" {
                continue;
            }
            let mdia = child(trak, "mdia")?;
            if child(mdia, "hdlr")?.get(8..12) == Some(b"vide".as_slice()) {
                if video.is_some() {
                    return Err("there's more than one video track".into());
                }
                video = Some(trak);
            }
        }
        let trak = video.ok_or("there's no video track")?;
        let tkhd = child(trak, "tkhd")?;
        let track = u32_at(tkhd, if tkhd.first() == Some(&1) { 20 } else { 12 })?;
        let mdhd = child(child(trak, "mdia")?, "mdhd")?;
        let timescale = u64::from(u32_at(
            mdhd,
            if mdhd.first() == Some(&1) { 20 } else { 12 },
        )?);
        if timescale == 0 {
            return Err("the track has no timescale".into());
        }
        let mut default_duration = 0;
        for (kind, trex) in boxes(child(moov, "mvex")?)? {
            if kind == b"trex" && u32_at(trex, 4)? == track {
                default_duration = u32_at(trex, 12)?;
            }
        }
        let mut media_time = 0;
        if let Ok(edts) = child(trak, "edts") {
            let elst = child(edts, "elst")?;
            if u32_at(elst, 4)? != 1 {
                return Err("the edit list has more than one entry".into());
            }
            media_time = if elst.first() == Some(&1) {
                u64_at(elst, 16)? as i64
            } else {
                i64::from(u32_at(elst, 12)? as i32)
            };
        }
        Ok(Init {
            track,
            timescale,
            default_duration,
            media_time,
        })
    }

    /// Ticks to seconds.
    pub fn seconds(&self, ticks: i64) -> f64 {
        ticks as f64 / self.timescale as f64
    }
}

/// One video frame's times, in the track's ticks, in the order it's stored.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Frame {
    /// When it shows.
    pub pts: i64,
    /// When it decodes.
    pub dts: i64,
    /// How long until the next frame decodes.
    pub duration: i64,
}

/// The video frames in one `moof` box's contents.
pub fn moof_frames(init: &Init, moof: &[u8]) -> Result<Vec<Frame>, String> {
    let mut out = vec![];
    for (kind, traf) in boxes(moof)? {
        if kind != b"traf" {
            continue;
        }
        let tfhd = child(traf, "tfhd")?;
        if u32_at(tfhd, 4)? != init.track {
            continue;
        }
        let tfdt = child(traf, "tfdt")?;
        let mut time = if tfdt.first() == Some(&1) {
            u64_at(tfdt, 4)? as i64
        } else {
            i64::from(u32_at(tfdt, 4)?)
        };
        let tfhd_flags = u32_at(tfhd, 0)? & 0xff_ffff;
        let mut at = 8;
        for (bit, width) in [(0x1, 8), (0x2, 4)] {
            if tfhd_flags & bit != 0 {
                at += width;
            }
        }
        let default_duration = if tfhd_flags & 0x8 != 0 {
            u32_at(tfhd, at)?
        } else {
            init.default_duration
        };
        for (kind, trun) in boxes(traf)? {
            if kind != b"trun" {
                continue;
            }
            let flags = u32_at(trun, 0)? & 0xff_ffff;
            let signed = trun.first() == Some(&1);
            let mut at = 8;
            for (bit, width) in [(0x1, 4), (0x4, 4)] {
                if flags & bit != 0 {
                    at += width;
                }
            }
            for _ in 0..u32_at(trun, 4)? {
                let mut duration = i64::from(default_duration);
                let mut offset = 0;
                if flags & 0x100 != 0 {
                    duration = i64::from(u32_at(trun, at)?);
                    at += 4;
                }
                for bit in [0x200, 0x400] {
                    if flags & bit != 0 {
                        at += 4;
                    }
                }
                if flags & 0x800 != 0 {
                    let raw = u32_at(trun, at)?;
                    offset = if signed {
                        i64::from(raw as i32)
                    } else {
                        i64::from(raw)
                    };
                    at += 4;
                }
                out.push(Frame {
                    pts: time + offset - init.media_time,
                    dts: time - init.media_time,
                    duration,
                });
                time += duration;
            }
        }
    }
    Ok(out)
}

/// Every video frame in a whole segment's bytes.
pub fn segment_frames(init: &Init, segment: &[u8]) -> Result<Vec<Frame>, String> {
    let mut out = vec![];
    for (kind, moof) in boxes(segment)? {
        if kind == b"moof" {
            out.extend(moof_frames(init, moof)?);
        }
    }
    Ok(out)
}

/// Gives a `moof` box, head included, a new sequence number. FFmpeg counts from 1 in each run, and this
/// is the one field of a fragment that depends on where its run started.
pub(crate) fn set_sequence_number(moof: &mut [u8], number: u32) -> Result<(), String> {
    let body = moof.get(8..).ok_or("a moof box is cut short")?;
    let Some(BoxHead { kind, head, total }) = read_box_head(body)? else {
        return Err("a moof box is cut short".into());
    };
    // mfhd: version and flags, then the number. FFmpeg writes it first, as the standard says to.
    if kind != b"mfhd" || total != head + 8 {
        return Err("a moof box doesn't start with its mfhd".into());
    }
    let at = 8 + head + 4;
    moof[at..at + 4].copy_from_slice(&number.to_be_bytes());
    Ok(())
}

/// Moves one track's decode times in a `moof` box, head included, by `delta` ticks, and leaves every show
/// time where it was: the `tfdt` goes up by `delta`, and each sample's composition offset down by it.
///
/// FFmpeg's MP4 writer starts a run's decode times so its first frame decodes when it shows. A source that
/// stores its own decode times, with one keyframe's offset unlike the rest, then gives each run a clock of
/// its own. This puts every run on one clock. A `trun` with no composition offsets can't be moved: that's
/// an error, because the show times would move with it.
pub(crate) fn shift_decode_times(moof: &mut [u8], track: u32, delta: i64) -> Result<(), String> {
    if delta == 0 {
        return Ok(());
    }
    for (start, end) in child_ranges(moof, 8)? {
        if &moof[start + 4..start + 8] == b"traf" {
            shift_traf(&mut moof[start..end], track, delta)?;
        }
    }
    Ok(())
}

/// Where each box starts and ends, inside `data` from `from`.
fn child_ranges(data: &[u8], from: usize) -> Result<Vec<(usize, usize)>, String> {
    let mut out = vec![];
    let mut at = from;
    while at < data.len() {
        let Some(BoxHead { total, .. }) = read_box_head(&data[at..])? else {
            return Err("a box runs past the end of its parent".into());
        };
        if at + total > data.len() || total < 8 {
            return Err("a box runs past the end of its parent".into());
        }
        out.push((at, at + total));
        at += total;
    }
    Ok(out)
}

fn shift_traf(traf: &mut [u8], track: u32, delta: i64) -> Result<(), String> {
    let children = child_ranges(traf, 8)?;
    let named = |traf: &[u8], name: &[u8]| {
        children
            .iter()
            .copied()
            .filter(|(s, _)| &traf[s + 4..s + 8] == name)
            .collect::<Vec<_>>()
    };
    let Some((tfhd, _)) = named(traf, b"tfhd").first().copied() else {
        return Err("there's no tfhd box".into());
    };
    if u32_at(traf, tfhd + 12)? != track {
        return Ok(());
    }
    let Some((tfdt, _)) = named(traf, b"tfdt").first().copied() else {
        return Err("there's no tfdt box".into());
    };
    let body = tfdt + 8;
    if traf[body] == 1 {
        let moved = (u64_at(traf, body + 4)? as i64)
            .checked_add(delta)
            .filter(|t| *t >= 0)
            .ok_or("a decode time would go below zero")?;
        traf[body + 4..body + 12].copy_from_slice(&(moved as u64).to_be_bytes());
    } else {
        let moved = u32::try_from(i64::from(u32_at(traf, body + 4)?) + delta)
            .map_err(|_| "a decode time doesn't fit its box")?;
        traf[body + 4..body + 8].copy_from_slice(&moved.to_be_bytes());
    }
    for (trun, _) in named(traf, b"trun") {
        let body = trun + 8;
        let flags = u32_at(traf, body)? & 0xff_ffff;
        if flags & 0x800 == 0 {
            return Err("a trun box has no composition offsets to move".into());
        }
        let signed = traf[body] == 1;
        let mut at = body + 8;
        for (bit, width) in [(0x1, 4), (0x4, 4)] {
            if flags & bit != 0 {
                at += width;
            }
        }
        let count = u32_at(traf, body + 4)?;
        let mut offsets = vec![];
        for _ in 0..count {
            for bit in [0x100, 0x200, 0x400] {
                if flags & bit != 0 {
                    at += 4;
                }
            }
            let raw = u32_at(traf, at)?;
            let old = if signed {
                i64::from(raw as i32)
            } else {
                i64::from(raw)
            };
            let new = i32::try_from(old - delta).map_err(|_| "a composition offset doesn't fit")?;
            offsets.push((at, new));
            at += 4;
        }
        // Version 1 reads the offsets as signed, which the moved ones may need.
        traf[body] = 1;
        for (at, new) in offsets {
            traf[at..at + 4].copy_from_slice(&new.to_be_bytes());
        }
    }
    Ok(())
}

/// What an init segment says a player needs to know, read from the bytes that were really written.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StreamFacts {
    /// Picture width.
    pub width: u32,
    /// Picture height.
    pub height: u32,
    /// The sample entry's four letters.
    pub video_entry: String,
    /// RFC 6381 string for the picture alone, from its `hvcC` or `avcC` box. Dolby Vision, if any, goes
    /// separately.
    pub video_codec: String,
    /// Dolby Vision profile and level, from its `dvvC` box, if it has one.
    pub dolby_vision: Option<(u8, u8)>,
    /// CICP transfer characteristic from a `colr` box, if it has one. 16 is PQ, 18 is HLG.
    pub transfer: Option<u16>,
    /// CICP colour primaries from the same box. 9 is BT.2020.
    pub primaries: Option<u16>,
    /// CICP matrix coefficients from the same box. 9 is BT.2020 non-constant.
    pub matrix: Option<u16>,
    /// It has an `mdcv` box: the mastering display's colours and brightness.
    pub mastering_display: bool,
    /// It has a `clli` box: the brightest pixel and frame.
    pub content_light: bool,
    /// RFC 6381 string for the sound, if there's a sound track.
    pub audio_codec: Option<String>,
}

impl StreamFacts {
    /// Reads `ftyp` and `moov`.
    pub fn parse(init: &[u8]) -> Result<StreamFacts, String> {
        let moov = child(init, "moov")?;
        let (mut video, mut audio) = (None, None);
        for (kind, trak) in boxes(moov)? {
            if kind != b"trak" {
                continue;
            }
            let mdia = child(trak, "mdia")?;
            let stbl = child(child(mdia, "minf")?, "stbl")?;
            let stsd = child(stbl, "stsd")?;
            let entries = stsd.get(8..).ok_or("an stsd box is cut short")?;
            let (entry_kind, entry) = boxes(entries)?
                .into_iter()
                .next()
                .ok_or("an stsd box has no sample entry")?;
            match child(mdia, "hdlr")?.get(8..12) {
                Some(b"vide") if video.is_none() => video = Some((entry_kind, entry)),
                Some(b"soun") if audio.is_none() => audio = Some((entry_kind, entry)),
                _ => {}
            }
        }
        let (entry_kind, entry) = video.ok_or("there's no video track")?;
        let width = u32::from(u16_at(entry, 24)?);
        let height = u32::from(u16_at(entry, 26)?);
        let inside = entry.get(78..).ok_or("a video sample entry is cut short")?;
        let video_codec = match entry_kind {
            b"hvc1" | b"hev1" => hevc_codec_string(entry_kind, child(inside, "hvcC")?)?,
            b"avc1" | b"avc3" => avc_codec_string(entry_kind, child(inside, "avcC")?)?,
            other => {
                return Err(format!(
                    "there's no codec string for {}",
                    String::from_utf8_lossy(other)
                ));
            }
        };
        let mut dolby_vision = None;
        if let Ok(dvvc) = child(inside, "dvvC") {
            let config = mp_dovi::DoviConfig::parse(dvvc).map_err(|e| e.to_string())?;
            dolby_vision = Some((config.profile, config.level));
        }
        let (mut primaries, mut transfer, mut matrix) = (None, None, None);
        if let Ok(colr) = child(inside, "colr")
            && colr.get(..4) == Some(b"nclx".as_slice())
        {
            primaries = Some(u16_at(colr, 4)?);
            transfer = Some(u16_at(colr, 6)?);
            matrix = Some(u16_at(colr, 8)?);
        }
        Ok(StreamFacts {
            width,
            height,
            video_entry: String::from_utf8_lossy(entry_kind).into_owned(),
            video_codec,
            dolby_vision,
            transfer,
            primaries,
            matrix,
            mastering_display: child(inside, "mdcv").is_ok(),
            content_light: child(inside, "clli").is_ok(),
            audio_codec: audio.map(|(k, e)| audio_codec_string(k, e)).transpose()?,
        })
    }
}

fn u16_at(body: &[u8], at: usize) -> Result<u16, String> {
    body.get(at..at + 2)
        .and_then(|b| b.try_into().ok())
        .map(u16::from_be_bytes)
        .ok_or_else(|| "a box is cut short".to_owned())
}

/// ISO 14496-15 annex E: the sample entry's name, then the profile, the compatibility flags in reverse bit
/// order, the tier and level, and the constraint bytes with zeros off the end.
fn hevc_codec_string(entry: &[u8], hvcc: &[u8]) -> Result<String, String> {
    let head = hvcc.get(..13).ok_or("an hvcC box is cut short")?;
    let space = match head[1] >> 6 {
        0 => "",
        1 => "A",
        2 => "B",
        _ => "C",
    };
    let idc = head[1] & 0x1f;
    let compat = u32::from_be_bytes([head[2], head[3], head[4], head[5]]).reverse_bits();
    let tier = if head[1] & 0x20 != 0 { 'H' } else { 'L' };
    let level = head[12];
    let name = String::from_utf8_lossy(entry);
    let mut out = format!("{name}.{space}{idc}.{compat:X}.{tier}{level}");
    let constraints = &head[6..12];
    let used = constraints
        .iter()
        .rposition(|b| *b != 0)
        .map_or(0, |last| last + 1);
    for byte in &constraints[..used] {
        out.push_str(&format!(".{byte:02X}"));
    }
    Ok(out)
}

/// RFC 6381 for H.264: the sample entry's name, then the profile, the constraint flags and the level from
/// the `avcC` box, two hex digits each.
fn avc_codec_string(entry: &[u8], avcc: &[u8]) -> Result<String, String> {
    let head = avcc.get(..4).ok_or("an avcC box is cut short")?;
    Ok(format!(
        "{}.{:02X}{:02X}{:02X}",
        String::from_utf8_lossy(entry),
        head[1],
        head[2],
        head[3]
    ))
}

fn audio_codec_string(kind: &[u8], entry: &[u8]) -> Result<String, String> {
    match kind {
        b"ac-3" => Ok("ac-3".into()),
        b"ec-3" => Ok("ec-3".into()),
        b"Opus" => Ok("opus".into()),
        b"fLaC" => Ok("flac".into()),
        b"alac" => Ok("alac".into()),
        b"mp4a" => {
            // Version 0 sound entry: 28 bytes, then its boxes.
            let inside = entry.get(28..).ok_or("a sound sample entry is cut short")?;
            let esds = child(inside, "esds")?;
            mp4a_string(esds)
        }
        other => Err(format!(
            "there's no codec string for {}",
            String::from_utf8_lossy(other)
        )),
    }
}

/// Finds the object type and the first five bits of the decoder config, in an `esds` box's nested
/// descriptors: 3, then 4 (object type first), then 5 (the config).
fn mp4a_string(esds: &[u8]) -> Result<String, String> {
    fn descriptor(data: &[u8]) -> Option<(u8, &[u8], &[u8])> {
        let tag = *data.first()?;
        let mut len = 0usize;
        let mut at = 1;
        loop {
            let b = *data.get(at)?;
            at += 1;
            len = (len << 7) | usize::from(b & 0x7f);
            if b & 0x80 == 0 {
                break;
            }
        }
        let body = data.get(at..at + len)?;
        Some((tag, body, &data[at + len..]))
    }
    const BAD: &str = "an esds box can't be read";
    let (tag, es, _) = descriptor(esds.get(4..).ok_or(BAD)?).ok_or(BAD)?;
    if tag != 3 {
        return Err(BAD.into());
    }
    let flags = *es.get(2).ok_or(BAD)?;
    let mut skip = 3;
    if flags & 0x80 != 0 {
        skip += 2;
    }
    if flags & 0x40 != 0 {
        skip += 1 + usize::from(*es.get(skip).ok_or(BAD)?);
    }
    if flags & 0x20 != 0 {
        skip += 2;
    }
    let (tag, config, _) = descriptor(es.get(skip..).ok_or(BAD)?).ok_or(BAD)?;
    if tag != 4 {
        return Err(BAD.into());
    }
    let object = *config.first().ok_or(BAD)?;
    if object != 0x40 {
        return Ok(format!("mp4a.{object:02x}"));
    }
    let (tag, specific, _) = descriptor(config.get(13..).ok_or(BAD)?).ok_or(BAD)?;
    if tag != 5 {
        return Err(BAD.into());
    }
    Ok(format!("mp4a.40.{}", specific.first().ok_or(BAD)? >> 3))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        out
    }

    fn init_bytes() -> Vec<u8> {
        let hdlr = make(b"hdlr", b"\0\0\0\0\0\0\0\0vide");
        let mut mdhd = vec![0u8; 24];
        mdhd[12..16].copy_from_slice(&16000u32.to_be_bytes());
        let mdia = [make(b"mdhd", &mdhd), hdlr].concat();
        let mut tkhd = vec![0u8; 84];
        tkhd[12..16].copy_from_slice(&7u32.to_be_bytes());
        let trak = [make(b"tkhd", &tkhd), make(b"mdia", &mdia)].concat();
        let mut trex = vec![0u8; 24];
        trex[4..8].copy_from_slice(&7u32.to_be_bytes());
        trex[12..16].copy_from_slice(&640u32.to_be_bytes());
        let moov = [make(b"trak", &trak), make(b"mvex", &make(b"trex", &trex))].concat();
        make(b"moov", &moov)
    }

    #[test]
    fn signed_offsets_give_the_right_show_times() {
        let init = Init::parse(&init_bytes()).unwrap();
        assert_eq!((init.track, init.timescale), (7, 16000));
        let tfhd = [&[0u8, 2, 0, 0][..], &7u32.to_be_bytes()].concat();
        let mut tfdt = vec![1, 0, 0, 0];
        tfdt.extend_from_slice(&1000u64.to_be_bytes());
        let mut trun = vec![1, 0, 8, 0];
        trun.extend_from_slice(&2u32.to_be_bytes());
        trun.extend_from_slice(&2000i32.to_be_bytes());
        trun.extend_from_slice(&(-640i32).to_be_bytes());
        let traf = [
            make(b"tfhd", &tfhd),
            make(b"tfdt", &tfdt),
            make(b"trun", &trun),
        ]
        .concat();
        let moof = make(b"moof", &make(b"traf", &traf));
        assert_eq!(
            segment_frames(&init, &moof).unwrap(),
            vec![
                Frame {
                    pts: 3000,
                    dts: 1000,
                    duration: 640
                },
                Frame {
                    pts: 1000,
                    dts: 1640,
                    duration: 640
                },
            ]
        );
    }

    /// The fragment from `signed_offsets_give_the_right_show_times`, moved: the same show times, decode
    /// times 500 ticks later.
    #[test]
    fn moving_decode_times_keeps_show_times() {
        let init = Init::parse(&init_bytes()).unwrap();
        let tfhd = [&[0u8, 2, 0, 0][..], &7u32.to_be_bytes()].concat();
        let mut tfdt = vec![1, 0, 0, 0];
        tfdt.extend_from_slice(&1000u64.to_be_bytes());
        // Version 0, unsigned offsets, as a writer may leave them.
        let mut trun = vec![0, 0, 8, 0];
        trun.extend_from_slice(&2u32.to_be_bytes());
        trun.extend_from_slice(&2000u32.to_be_bytes());
        trun.extend_from_slice(&0u32.to_be_bytes());
        let traf = [
            make(b"tfhd", &tfhd),
            make(b"tfdt", &tfdt),
            make(b"trun", &trun),
        ]
        .concat();
        let mfhd = make(b"mfhd", &[0, 0, 0, 0, 0, 0, 0, 1]);
        let mut moof = make(b"moof", &[mfhd, make(b"traf", &traf)].concat());
        let before = moof_frames(&init, &moof[8..]).unwrap();
        shift_decode_times(&mut moof, 7, 500).unwrap();
        let after = moof_frames(&init, &moof[8..]).unwrap();
        assert_eq!(
            before.iter().map(|f| f.pts).collect::<Vec<_>>(),
            after.iter().map(|f| f.pts).collect::<Vec<_>>()
        );
        assert!(before.iter().zip(&after).all(|(b, a)| a.dts == b.dts + 500));
        // Another track's fragment is left alone.
        let copy = moof.clone();
        shift_decode_times(&mut moof, 8, 500).unwrap();
        assert_eq!(moof, copy);
        // Below zero is refused.
        assert!(shift_decode_times(&mut moof, 7, -10_000).is_err());
    }

    #[test]
    fn a_box_running_past_its_parent_is_an_error() {
        let mut bad = make(b"moov", &[1, 2, 3]);
        bad[3] = 200;
        assert!(Init::parse(&bad).is_err());
        assert!(read_box_head(&[0, 0, 0, 0, b'm', b'd', b'a', b't']).is_err());
        assert!(read_box_head(&[0, 0]).unwrap().is_none());
    }

    /// Worked by hand from ISO 14496-15 annex E. Compatibility flag 2 alone is the byte 0x20, and bit-
    /// reversed across all four bytes it's 4. Flags 1 and 2 together are 0x60, which comes out as 6.
    #[test]
    fn hevc_codec_strings() {
        let mut hvcc = vec![1u8, 2, 0x20, 0, 0, 0, 0xb0, 0, 0, 0, 0, 0, 153];
        assert_eq!(
            hevc_codec_string(b"hvc1", &hvcc).unwrap(),
            "hvc1.2.4.L153.B0"
        );
        hvcc[1] = 0x22;
        assert_eq!(
            hevc_codec_string(b"hvc1", &hvcc).unwrap(),
            "hvc1.2.4.H153.B0"
        );
        hvcc[1] = 2;
        hvcc[2] = 0x60;
        assert_eq!(
            hevc_codec_string(b"hvc1", &hvcc).unwrap(),
            "hvc1.2.6.L153.B0"
        );
        hvcc[6] = 0;
        assert_eq!(hevc_codec_string(b"hvc1", &hvcc).unwrap(), "hvc1.2.6.L153");
        hvcc[7] = 0x10;
        assert_eq!(
            hevc_codec_string(b"hvc1", &hvcc).unwrap(),
            "hvc1.2.6.L153.00.10"
        );
        assert!(hevc_codec_string(b"hvc1", &[1, 2]).is_err());
    }

    #[test]
    fn avc_strings_come_from_the_config() {
        assert_eq!(
            avc_codec_string(b"avc1", &[1, 0x64, 0x00, 0x1f, 0xff]).unwrap(),
            "avc1.64001F"
        );
        assert_eq!(
            avc_codec_string(b"avc1", &[1, 0x42, 0xc0, 0x0d]).unwrap(),
            "avc1.42C00D"
        );
        assert!(avc_codec_string(b"avc1", &[1, 2]).is_err());
    }

    #[test]
    fn aac_strings_come_from_the_config() {
        // esds, version 0: ES descriptor, decoder config (object 0x40), decoder specific: AAC LC.
        let specific = [0x05, 2, 0x11, 0x90];
        let mut config = vec![0x04, (13 + specific.len()) as u8, 0x40];
        config.extend([0u8; 12]);
        config.extend(specific);
        let mut es = vec![0x03, (3 + config.len()) as u8, 0, 1, 0];
        es.extend(&config);
        let mut esds = vec![0u8; 4];
        esds.extend(&es);
        assert_eq!(mp4a_string(&esds).unwrap(), "mp4a.40.2");
        assert!(mp4a_string(&esds[..8]).is_err());
    }

    #[test]
    fn a_sequence_number_changes_and_nothing_else_does() {
        let mfhd = make(b"mfhd", &[0, 0, 0, 0, 0, 0, 0, 1]);
        let mut moof = make(b"moof", &[mfhd.clone(), make(b"traf", b"abc")].concat());
        let before = moof.clone();
        set_sequence_number(&mut moof, 0x0102_0304).unwrap();
        assert_eq!(&moof[20..24], &[1, 2, 3, 4]);
        assert_eq!(&moof[..20], &before[..20]);
        assert_eq!(&moof[24..], &before[24..]);
        let mut wrong = make(b"moof", &make(b"traf", b"abcdefgh"));
        assert!(set_sequence_number(&mut wrong, 1).is_err());
    }
}
