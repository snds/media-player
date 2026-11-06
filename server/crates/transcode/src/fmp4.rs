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

    #[test]
    fn a_box_running_past_its_parent_is_an_error() {
        let mut bad = make(b"moov", &[1, 2, 3]);
        bad[3] = 200;
        assert!(Init::parse(&bad).is_err());
        assert!(read_box_head(&[0, 0, 0, 0, b'm', b'd', b'a', b't']).is_err());
        assert!(read_box_head(&[0, 0]).unwrap().is_none());
    }
}
