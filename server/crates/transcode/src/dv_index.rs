//! A film's keyframes from disk, cached, and the segments to list from them (SRV-081, SRV-074).
//!
//! [`mp_dovi::index`] does the reading for HEVC in Matroska: quick, from the cue list, each cue checked.
//! That's every Dolby Vision film. A plain remux also meets H.264, and MP4, which that reader doesn't
//! know. For those, [`load_remux_index`] asks FFprobe for the track's packet list, which is FFmpeg's own
//! view of the file, the same one the run will have. It reads the whole file once, which on a slow disk
//! is minutes, and then it's cached like any other index.
//!
//! This adds the file, a cache, and the choice of where segments start, which is what the listed
//! playlist is made from and what a run's cutter is held to.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use std::time::Duration;

use mp_dovi::index::{CueProblem, IndexError, IndexSource, Keyframe, KeyframeIndex, ReadAt};
use serde::{Deserialize, Serialize};

use crate::ffmpeg::{FfmpegTools, capture_bounded};

/// How many threads check a film's cue list.
const INDEX_THREADS: usize = 8;
/// Bumped when what's cached changes meaning.
const CACHE_VERSION: u32 = 1;

struct FileAt(std::fs::File);

impl ReadAt for FileAt {
    fn read_at(&mut self, pos: u64, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.seek(SeekFrom::Start(pos))?;
        self.0.read(buf)
    }
}

/// How the index for a session was come by. For a report.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IndexOrigin {
    /// Read from the file just now.
    Read,
    /// Read from the cache.
    Cached,
}

#[derive(Serialize, Deserialize)]
struct Cached {
    version: u32,
    size: u64,
    modified_ms: u128,
    stream: u32,
    scanned: bool,
    /// From FFprobe's packet list. Missing in a cache written before there was such a thing.
    #[serde(default)]
    packets: bool,
    end_ms: i64,
    media_end: u64,
    default_duration_ns: Option<u64>,
    frames_in_tail: u32,
    /// pts, position, type, rasl, radl, earliest, earliest decodable.
    keyframes: Vec<(i64, u64, u8, u8, u8, i64, i64)>,
    /// Missing in a cache written before there were any.
    #[serde(default)]
    offsets: Option<DecodeOffsets>,
}

fn fingerprint(source: &Path) -> std::io::Result<(u64, u128)> {
    let meta = std::fs::metadata(source)?;
    let modified = meta
        .modified()?
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    Ok((meta.len(), modified))
}

/// FNV-1a, for a file name. The cache's contents are what get checked, not this, and it means no
/// film's name ends up in the cache folder.
fn name_hash(text: &[u8]) -> u64 {
    text.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Where a file's index would be cached.
pub fn cache_path(cache_dir: &Path, source: &Path, stream: u32) -> PathBuf {
    let key = format!("{}#{stream}", source.display());
    cache_dir.join(format!("{:016x}.json", name_hash(key.as_bytes())))
}

fn load_cached(path: &Path, source: &Path, stream: u32) -> Option<KeyframeIndex> {
    load_cached_with_offsets(path, source, stream).map(|(index, _)| index)
}

fn load_cached_with_offsets(
    path: &Path,
    source: &Path,
    stream: u32,
) -> Option<(KeyframeIndex, Option<DecodeOffsets>)> {
    let bytes = std::fs::read(path).ok()?;
    let cached: Cached = serde_json::from_slice(&bytes).ok()?;
    let (size, modified_ms) = fingerprint(source).ok()?;
    if cached.version != CACHE_VERSION
        || cached.size != size
        || cached.modified_ms != modified_ms
        || cached.stream != stream
        || cached.keyframes.is_empty()
    {
        return None;
    }
    let offsets = cached.offsets.clone();
    let index = KeyframeIndex {
        source: if cached.packets {
            IndexSource::Packets
        } else if cached.scanned {
            IndexSource::Scan
        } else {
            IndexSource::Cues
        },
        cue_problem: (cached.scanned && !cached.packets).then_some(CueProblem::Missing),
        keyframes: cached
            .keyframes
            .iter()
            .map(|k| Keyframe {
                pts_ms: k.0,
                position: k.1,
                nal_type: k.2,
                rasl: k.3,
                radl: k.4,
                earliest_ms: k.5,
                earliest_decodable_ms: k.6,
            })
            .collect(),
        end_ms: cached.end_ms,
        media_end: cached.media_end,
        default_duration_ns: cached.default_duration_ns,
        frames_in_tail: cached.frames_in_tail,
    };
    Some((index, offsets))
}

fn store_cached(
    path: &Path,
    source: &Path,
    stream: u32,
    index: &KeyframeIndex,
    offsets: Option<&DecodeOffsets>,
) {
    let Ok((size, modified_ms)) = fingerprint(source) else {
        return;
    };
    let cached = Cached {
        version: CACHE_VERSION,
        size,
        modified_ms,
        stream,
        scanned: index.source != IndexSource::Cues,
        packets: index.source == IndexSource::Packets,
        end_ms: index.end_ms,
        media_end: index.media_end,
        default_duration_ns: index.default_duration_ns,
        frames_in_tail: index.frames_in_tail,
        keyframes: index
            .keyframes
            .iter()
            .map(|k| {
                (
                    k.pts_ms,
                    k.position,
                    k.nal_type,
                    k.rasl,
                    k.radl,
                    k.earliest_ms,
                    k.earliest_decodable_ms,
                )
            })
            .collect(),
        offsets: offsets.cloned(),
    };
    // A cache that can't be written costs the next start some time, and nothing else.
    let Ok(bytes) = serde_json::to_vec(&cached) else {
        return;
    };
    if let Some(dir) = path.parent()
        && std::fs::create_dir_all(dir).is_ok()
    {
        let part = path.with_extension(format!("part-{}", ulid::Ulid::generate()));
        if std::fs::write(&part, bytes).is_ok() && std::fs::rename(&part, path).is_err() {
            let _ = std::fs::remove_file(&part);
        }
    }
}

/// A file's keyframes for one stream: from the cache if a previous read of this same file is there
/// (same length, same modified time), otherwise read now, and cached. Blocking: it reads a lot of
/// small pieces of a large file, so call it off the async workers.
pub fn load_index(
    source: &Path,
    stream: u32,
    cache_dir: Option<&Path>,
) -> Result<(KeyframeIndex, IndexOrigin), IndexError> {
    let cache = cache_dir.map(|dir| cache_path(dir, source, stream));
    if let Some(path) = &cache
        && let Some(index) = load_cached(path, source, stream)
    {
        return Ok((index, IndexOrigin::Cached));
    }
    let index = mp_dovi::index::read_keyframes(
        || Ok(FileAt(std::fs::File::open(source)?)),
        stream,
        INDEX_THREADS,
    )?;
    if let Some(path) = &cache {
        store_cached(path, source, stream, &index, None);
    }
    Ok((index, IndexOrigin::Read))
}

/// As [`load_index`], with no cue list and no cache: the whole file. To check the cue list.
pub fn scan_file(source: &Path, stream: u32) -> Result<KeyframeIndex, IndexError> {
    mp_dovi::index::scan_keyframes(FileAt(std::fs::File::open(source)?), stream)
}

/// How long FFprobe may take over one film's packet list. It reads the whole file.
const PROBE_LIMIT: Duration = Duration::from_secs(30 * 60);
/// The most text it may write. A packet's line is under 80 bytes, so this is over three million frames:
/// a day and a half at 24 a second.
const PROBE_MOST_BYTES: u64 = 256 * 1024 * 1024;

/// Each keyframe's composition offset in a source that stores decode times, as MP4 does: how long after
/// it decodes it shows. Matroska doesn't store them, and FFmpeg's guesses for it agree from run to run, so
/// there's nothing to hold a run to.
///
/// FFmpeg's MP4 writer starts each run's decode times so that its first frame decodes when it shows. When
/// one keyframe's offset differs from another's (FFmpeg itself writes an MP4 like that from Matroska: the
/// film's first keyframe gets a shorter one), two runs that start at those keyframes write different decode
/// times. The cutter uses these to put every run on the clock of a run from the very start.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct DecodeOffsets {
    /// Ticks, as `(numerator, denominator)` of a second.
    pub time_base: (i64, i64),
    /// Each keyframe's show time in milliseconds, and its show time less its decode time, in ticks. In
    /// show order.
    pub by_key: Vec<(i64, i64)>,
}

impl DecodeOffsets {
    /// How far to move a run's decode times, in the output's ticks, when the run's first keyframe shows at
    /// `first_ms`. `None` if that keyframe isn't known, or the move isn't a whole number of ticks.
    pub fn delta(&self, first_ms: i64, out_timescale: u64) -> Option<i64> {
        let opening = self.by_key.first()?.1;
        let here = self
            .by_key
            .iter()
            .find(|(ms, _)| *ms == first_ms)
            .map(|(_, offset)| *offset)?;
        let (num, den) = self.time_base;
        let scaled = i128::from(opening - here) * i128::from(num) * i128::from(out_timescale);
        (scaled % i128::from(den) == 0)
            .then(|| i64::try_from(scaled / i128::from(den)).ok())
            .flatten()
    }
}

/// A film's keyframes for a plain remux, with their decode offsets where the source stores them.
#[derive(Clone, PartialEq, Debug)]
pub struct RemuxIndex {
    /// Where segments can start.
    pub keyframes: KeyframeIndex,
    /// See [`DecodeOffsets`].
    pub decode_offsets: Option<DecodeOffsets>,
}

/// A film's keyframes for a plain remux: from the cache, or [`mp_dovi::index`] if it can read the file,
/// or else FFprobe's packet list. Cached either way. The text says why there's none.
pub async fn load_remux_index(
    tools: &FfmpegTools,
    source: &Path,
    stream: u32,
    cache_dir: Option<&Path>,
) -> Result<(RemuxIndex, IndexOrigin), String> {
    let cache = cache_dir.map(|dir| cache_path(dir, source, stream));
    let (from_cache, read) = {
        let (cache, source) = (cache.clone(), source.to_owned());
        tokio::task::spawn_blocking(move || {
            if let Some(path) = &cache
                && let Some(cached) = load_cached_with_offsets(path, &source, stream)
            {
                return (Some(cached), None);
            }
            let read = mp_dovi::index::read_keyframes(
                || Ok(FileAt(std::fs::File::open(&source)?)),
                stream,
                INDEX_THREADS,
            );
            (None, Some(read))
        })
        .await
        .map_err(|e| e.to_string())?
    };
    if let Some((keyframes, decode_offsets)) = from_cache {
        let index = RemuxIndex {
            keyframes,
            decode_offsets,
        };
        return Ok((index, IndexOrigin::Cached));
    }
    let index = match read {
        Some(Ok(keyframes)) => RemuxIndex {
            keyframes,
            decode_offsets: None,
        },
        // Not HEVC in Matroska, as a rule. Whatever it is, FFmpeg's own view is the one the run will have.
        Some(Err(why)) => {
            tracing::debug!(%why, "the Matroska keyframe reader can't read this, so asking FFprobe");
            probe_keyframes(tools, source, stream).await?
        }
        None => probe_keyframes(tools, source, stream).await?,
    };
    if let Some(path) = &cache {
        store_cached(
            path,
            source,
            stream,
            &index.keyframes,
            index.decode_offsets.as_ref(),
        );
    }
    Ok((index, IndexOrigin::Read))
}

/// One packet of a video track, as FFprobe lists it, in the track's own ticks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Packet {
    /// When it shows.
    pub pts: i64,
    /// When it decodes, if the file says. Matroska doesn't, and FFprobe's guesses for it aren't kept.
    pub dts: Option<i64>,
    /// How long it shows. 0 if FFprobe didn't say.
    pub duration: i64,
    /// Where it starts in the file, if FFprobe said.
    pub pos: Option<u64>,
    /// How many bytes.
    pub size: u64,
    /// Whether FFmpeg would start a fragment on it.
    pub key: bool,
}

/// Asks FFprobe for a track's packets, and makes an index of them. The file's own words never reach a log
/// from here: FFprobe's errors aren't kept.
pub async fn probe_keyframes(
    tools: &FfmpegTools,
    source: &Path,
    stream: u32,
) -> Result<RemuxIndex, String> {
    let mut args: Vec<std::ffi::OsString> = [
        "-v",
        "error",
        "-select_streams",
        &stream.to_string(),
        "-show_entries",
        "stream=codec_type,time_base:packet=pts,dts,duration,pos,size,flags:format=format_name",
        "-of",
        "compact=p=1:nk=0",
    ]
    .map(std::ffi::OsString::from)
    .into();
    args.push(source.into());
    let captured = capture_bounded(&tools.ffprobe, args, PROBE_LIMIT, PROBE_MOST_BYTES)
        .await
        .map_err(|e| format!("FFprobe couldn't list the packets: {e}"))?
        .ok_or("FFprobe's packet list is longer than any film's")?;
    if !captured.success {
        return Err("FFprobe couldn't read the file".into());
    }
    let (time_base, packets) = parse_packet_list(&captured.stdout)?;
    let keyframes = index_from_packets(&packets, time_base).map_err(|e| e.to_string())?;
    // Matroska stores no decode times. FFprobe's are its guesses, and a run makes its own.
    let matroska = captured
        .stdout
        .lines()
        .any(|l| l.starts_with("format|") && l.contains("matroska"));
    let decode_offsets = if matroska {
        None
    } else {
        decode_offsets(&packets, time_base)
    };
    Ok(RemuxIndex {
        keyframes,
        decode_offsets,
    })
}

/// Each keyframe's composition offset, if every packet has a decode time.
pub fn decode_offsets(packets: &[Packet], time_base: (i64, i64)) -> Option<DecodeOffsets> {
    let (num, den) = time_base;
    let ms = |t: i64| (t as f64 * num as f64 / den as f64 * 1000.0).round() as i64;
    let mut by_key = vec![];
    for p in packets {
        let dts = p.dts?;
        if p.key {
            by_key.push((ms(p.pts), p.pts - dts));
        }
    }
    Some(DecodeOffsets { time_base, by_key })
}

/// Reads FFprobe's compact output: the stream's time base, and its packets in file order.
pub fn parse_packet_list(text: &str) -> Result<((i64, i64), Vec<Packet>), String> {
    let mut time_base = None;
    let mut video = false;
    let mut packets = vec![];
    for line in text.lines() {
        let mut fields = line.split('|');
        let section = fields.next().unwrap_or("");
        let value = |name: &str| {
            line.split('|')
                .skip(1)
                .find_map(|f| f.strip_prefix(name)?.strip_prefix('='))
        };
        match section {
            "stream" => {
                video = value("codec_type") == Some("video");
                let tb = value("time_base").ok_or("the stream has no time base")?;
                let (num, den) = tb.split_once('/').ok_or("a time base isn't a fraction")?;
                let num: i64 = num.parse().map_err(|_| "a time base isn't a fraction")?;
                let den: i64 = den.parse().map_err(|_| "a time base isn't a fraction")?;
                if num <= 0 || den <= 0 {
                    return Err(format!("the time base is {num}/{den}"));
                }
                time_base = Some((num, den));
            }
            "packet" => {
                let number = |name: &str| value(name).and_then(|v| v.parse::<i64>().ok());
                let pts = number("pts").ok_or("a packet has no show time")?;
                packets.push(Packet {
                    pts,
                    dts: number("dts"),
                    duration: number("duration").unwrap_or(0).max(0),
                    pos: number("pos").and_then(|p| u64::try_from(p).ok()),
                    size: number("size")
                        .and_then(|s| u64::try_from(s).ok())
                        .unwrap_or(0),
                    key: value("flags").is_some_and(|f| f.starts_with('K')),
                });
            }
            _ => {}
        }
    }
    if !video {
        return Err("that stream isn't video".into());
    }
    let time_base = time_base.ok_or("FFprobe didn't describe the stream")?;
    Ok((time_base, packets))
}

/// An index from a track's packets in decode order. A keyframe's leading frames are the ones after it in
/// decode order that show before it. Without looking inside them there's no telling which of them need
/// pictures from before it, so all of them count as RASL frames: the playlist then never claims more
/// independence than there is.
pub fn index_from_packets(
    packets: &[Packet],
    (num, den): (i64, i64),
) -> Result<KeyframeIndex, IndexError> {
    // The same arithmetic as the cutter's, so a time comes out the same on both sides.
    let ms = |t: i64| (t as f64 * num as f64 / den as f64 * 1000.0).round() as i64;
    let mut keyframes = vec![];
    let mut tail = 0u32;
    for (at, p) in packets.iter().enumerate() {
        tail += 1;
        if !p.key {
            continue;
        }
        tail = 1;
        let leading: Vec<i64> = packets[at + 1..]
            .iter()
            .take_while(|q| !q.key)
            .filter(|q| q.pts < p.pts)
            .map(|q| ms(q.pts))
            .collect();
        let earliest = leading.iter().copied().fold(ms(p.pts), i64::min);
        keyframes.push(Keyframe {
            pts_ms: ms(p.pts),
            position: p.pos.unwrap_or(0),
            nal_type: 0,
            rasl: u8::try_from(leading.len()).unwrap_or(u8::MAX),
            radl: 0,
            earliest_ms: earliest,
            earliest_decodable_ms: earliest,
        });
    }
    // Keyframes show in decode order. One that doesn't would make a playlist that goes backwards.
    if keyframes.is_empty() || keyframes.windows(2).any(|w| w[1].pts_ms <= w[0].pts_ms) {
        return Err(IndexError::NoKeyframes);
    }
    let end_ms = packets
        .iter()
        .map(|p| ms(p.pts + p.duration))
        .max()
        .ok_or(IndexError::NoKeyframes)?;
    let media_end = packets
        .iter()
        .filter_map(|p| p.pos.map(|pos| pos + p.size))
        .max()
        .unwrap_or(0);
    Ok(KeyframeIndex {
        source: IndexSource::Packets,
        cue_problem: None,
        keyframes,
        end_ms,
        media_end,
        default_duration_ns: None,
        frames_in_tail: tail,
    })
}

/// Where segments may start.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Boundaries {
    /// Any keyframe, RASL frames or not.
    AnyKeyframe,
    /// Only keyframes with no RASL frames, however long that makes a segment.
    Clean,
}

/// One listed segment.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PlannedSegment {
    /// The keyframe it opens on. Next to the following segment's, that's its listed length.
    pub key_ms: i64,
    /// Its earliest show time, which is earlier than that if it has leading frames. A run has to
    /// write this, or the index is wrong.
    pub earliest_ms: i64,
    /// Where its keyframe is in the file.
    pub position: u64,
    /// RASL frames after its keyframe.
    pub rasl: u8,
}

/// The whole film's segments, decided before any are made.
#[derive(Clone, PartialEq, Debug)]
pub struct SegmentPlan {
    /// In order.
    pub segments: Vec<PlannedSegment>,
    /// When the last frame stops.
    pub end_ms: i64,
    media_end: u64,
}

impl SegmentPlan {
    /// Cuts a film at the keyframes allowed, starting a new segment at the first one at least
    /// `target_secs` on. Same index, same settings, same plan: nothing else goes in, so a run from any
    /// point agrees with it.
    pub fn new(index: &KeyframeIndex, target_secs: u32, boundaries: Boundaries) -> SegmentPlan {
        SegmentPlan::build(index, target_secs, boundaries, false)
    }

    /// As [`SegmentPlan::new`], for a run that copies every frame, as a plain remux does. A run from the
    /// very start then keeps the opening keyframe's leading frames too, so the first segment starts
    /// with them.
    pub fn for_copy(
        index: &KeyframeIndex,
        target_secs: u32,
        boundaries: Boundaries,
    ) -> SegmentPlan {
        SegmentPlan::build(index, target_secs, boundaries, true)
    }

    fn build(
        index: &KeyframeIndex,
        target_secs: u32,
        boundaries: Boundaries,
        keeps_opening: bool,
    ) -> SegmentPlan {
        let target = i64::from(target_secs) * 1000;
        let mut segments = vec![];
        let keys = &index.keyframes;
        let mut i = 0;
        while i < keys.len() {
            let key = &keys[i];
            // A run from the very start leaves out RASL frames there, so they aren't in this segment.
            let earliest_ms = if i == 0 && !keeps_opening {
                key.earliest_decodable_ms
            } else {
                key.earliest_ms
            };
            segments.push(PlannedSegment {
                key_ms: key.pts_ms,
                earliest_ms,
                position: key.position,
                rasl: key.rasl,
            });
            let far_enough = |k: &Keyframe| k.pts_ms - key.pts_ms >= target;
            let next = match boundaries {
                Boundaries::AnyKeyframe => keys[i + 1..].iter().position(far_enough),
                Boundaries::Clean => keys[i + 1..]
                    .iter()
                    .position(|k| far_enough(k) && k.rasl == 0),
            };
            match next {
                Some(at) => i += 1 + at,
                None => break,
            }
        }
        SegmentPlan {
            segments,
            end_ms: index.end_ms,
            media_end: index.media_end,
        }
    }

    /// One segment's listed length, in milliseconds: from its keyframe to the next one. These add up
    /// to the film.
    ///
    /// It's keyframe to keyframe and not first show time to first show time, because that's how
    /// AVPlayer reads a playlist. It puts the first frame stored in the segment you jump into, the
    /// keyframe, at that segment's place on the playlist's clock. Lengths measured any other way put
    /// its clock two frames out after jumping into a segment with RASL frames, against jumping into
    /// one without (measured, SRV-081). A segment's RASL frames show a little before its place, and
    /// that's as it should be: only a player coming from the segment before can get to them.
    pub fn length_ms(&self, n: usize) -> i64 {
        let next = self.segments.get(n + 1).map_or(self.end_ms, |s| s.key_ms);
        next - self.segments[n].key_ms
    }

    /// The segment a time falls in.
    pub fn segment_at(&self, ms: u64) -> u32 {
        let ms = i64::try_from(ms).unwrap_or(i64::MAX);
        let after = self.segments.partition_point(|s| s.key_ms <= ms);
        after.saturating_sub(1) as u32
    }

    /// True if every segment after the first opens on a keyframe with no RASL frames, which makes
    /// every one of them decodable from its own bytes.
    pub fn every_segment_independent(&self) -> bool {
        self.segments.iter().skip(1).all(|s| s.rasl == 0)
    }

    /// The longest listed length, rounded up to whole seconds, as a target duration must be.
    pub fn target_duration(&self) -> u32 {
        let longest = (0..self.segments.len())
            .map(|n| self.length_ms(n))
            .max()
            .unwrap_or(1000);
        (longest as f64 / 1000.0).ceil() as u32
    }

    /// The playlist's bitrate figures, in bits a second: the highest and the average, measured from
    /// where keyframes sit in the file. That counts every track the source has, including ones this
    /// route drops, so it's an upper bound. HLS asks for one.
    pub fn bandwidth(&self) -> (u64, u64) {
        let (mut peak, mut total_bytes, mut total_ms) = (0u64, 0u64, 0u64);
        for (n, s) in self.segments.iter().enumerate() {
            let end = self
                .segments
                .get(n + 1)
                .map_or(self.media_end, |next| next.position);
            let bytes = end.saturating_sub(s.position);
            let ms = self.length_ms(n).max(1) as u64;
            total_bytes += bytes;
            total_ms += ms;
            // A short segment's rate says little about what a player has to sustain.
            if ms >= 1000 {
                peak = peak.max(bytes * 8000 / ms);
            }
        }
        let average = total_bytes * 8000 / total_ms.max(1);
        (peak.max(average).max(1), average.max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(pts_ms: i64, rasl: u8) -> Keyframe {
        Keyframe {
            pts_ms,
            position: pts_ms as u64 * 1000,
            nal_type: if rasl > 0 { 21 } else { 19 },
            rasl,
            radl: 0,
            earliest_ms: pts_ms - i64::from(rasl) * 42,
            earliest_decodable_ms: pts_ms,
        }
    }

    fn index(keys: Vec<Keyframe>, end_ms: i64) -> KeyframeIndex {
        KeyframeIndex {
            source: IndexSource::Cues,
            cue_problem: None,
            keyframes: keys,
            end_ms,
            media_end: end_ms as u64 * 1000,
            default_duration_ns: Some(41_708_333),
            frames_in_tail: 5,
        }
    }

    fn film() -> KeyframeIndex {
        index(
            vec![
                key(84, 2),
                key(1000, 2),
                key(2200, 2),
                key(3000, 0),
                key(4100, 2),
                key(5000, 2),
                key(6000, 0),
                key(9000, 2),
            ],
            10_000,
        )
    }

    fn starts(plan: &SegmentPlan) -> Vec<i64> {
        plan.segments.iter().map(|s| s.key_ms).collect()
    }

    #[test]
    fn the_opening_segment_leaves_out_its_rasl_frames_and_no_other_does() {
        let plan = SegmentPlan::new(&film(), 2, Boundaries::AnyKeyframe);
        assert_eq!(plan.segments[0].earliest_ms, 84);
        assert_eq!(plan.segments[1].key_ms, 2200);
        assert_eq!(plan.segments[1].earliest_ms, 2200 - 84);
        assert_eq!(plan.segments[1].rasl, 2);
    }

    #[test]
    fn lengths_add_up_to_the_film_whatever_the_cuts() {
        for boundaries in [Boundaries::AnyKeyframe, Boundaries::Clean] {
            for target in [1, 2, 4, 100] {
                let plan = SegmentPlan::new(&film(), target, boundaries);
                let sum: i64 = (0..plan.segments.len()).map(|n| plan.length_ms(n)).sum();
                assert_eq!(sum, 10_000 - 84, "{boundaries:?} {target}");
                assert!((0..plan.segments.len()).all(|n| plan.length_ms(n) > 0));
            }
        }
    }

    /// Worked by hand. A cut needs 2000 ms from the last, keyframe to keyframe.
    #[test]
    fn each_policy_cuts_where_it_should() {
        let f = film();
        assert_eq!(
            starts(&SegmentPlan::new(&f, 2, Boundaries::AnyKeyframe)),
            vec![84, 2200, 5000, 9000]
        );
        let clean = SegmentPlan::new(&f, 2, Boundaries::Clean);
        assert_eq!(starts(&clean), vec![84, 3000, 6000]);
        assert!(clean.every_segment_independent());
        assert!(!SegmentPlan::new(&f, 2, Boundaries::AnyKeyframe).every_segment_independent());
    }

    #[test]
    fn a_time_finds_its_segment() {
        let plan = SegmentPlan::new(&film(), 2, Boundaries::AnyKeyframe);
        assert_eq!(plan.segment_at(0), 0);
        assert_eq!(plan.segment_at(2199), 0);
        assert_eq!(plan.segment_at(2200), 1);
        assert_eq!(plan.segment_at(9_999), 3);
        assert_eq!(plan.segment_at(u64::MAX), 3);
    }

    #[test]
    fn the_target_duration_holds_the_longest_segment() {
        let plan = SegmentPlan::new(&film(), 2, Boundaries::Clean);
        assert_eq!(plan.target_duration(), 4);
    }

    #[test]
    fn a_plan_for_a_copy_keeps_the_opening_leading_frames() {
        let mut keys = film().keyframes;
        keys[0].earliest_decodable_ms = keys[0].pts_ms;
        let f = index(keys, 10_000);
        assert_eq!(
            SegmentPlan::new(&f, 2, Boundaries::AnyKeyframe).segments[0].earliest_ms,
            84
        );
        assert_eq!(
            SegmentPlan::for_copy(&f, 2, Boundaries::AnyKeyframe).segments[0].earliest_ms,
            84 - 84
        );
    }

    /// FFprobe's words for a clip with B-frames: a keyframe, then one shown before it (a leading frame),
    /// at 1/1000. Worked by hand.
    #[test]
    fn a_packet_list_becomes_an_index() {
        let text = "stream|codec_type=video|time_base=1/1000\n\
            packet|pts=0|duration=41|size=900|pos=100|flags=K__\n\
            packet|pts=125|duration=41|size=40|pos=1000|flags=___\n\
            packet|pts=42|duration=41|size=40|pos=1040|flags=___\n\
            packet|pts=83|duration=41|size=40|pos=1080|flags=___\n\
            packet|pts=250|duration=41|size=800|pos=1120|flags=K__\n\
            packet|pts=209|duration=41|size=40|pos=1920|flags=___\n\
            packet|pts=167|duration=41|size=40|pos=1960|flags=___\n";
        let (tb, packets) = parse_packet_list(text).unwrap();
        assert_eq!(tb, (1, 1000));
        let index = index_from_packets(&packets, tb).unwrap();
        assert_eq!(index.source, IndexSource::Packets);
        let keys: Vec<(i64, u8, i64, u64)> = index
            .keyframes
            .iter()
            .map(|k| (k.pts_ms, k.rasl, k.earliest_ms, k.position))
            .collect();
        assert_eq!(keys, vec![(0, 0, 0, 100), (250, 2, 167, 1120)]);
        assert_eq!(index.end_ms, 291);
        assert_eq!(index.media_end, 2000);
        assert_eq!(index.frames_in_tail, 3);
        // No decode times, so no offsets.
        assert!(decode_offsets(&packets, tb).is_none());
        // Ticks that aren't milliseconds round as the cutter rounds them.
        let mp4 = "stream|codec_type=video|time_base=1/24000\npacket|pts=0|flags=K_\npacket|pts=23023|duration=1001|flags=K_\n";
        let (tb, packets) = parse_packet_list(mp4).unwrap();
        let index = index_from_packets(&packets, tb).unwrap();
        assert_eq!(index.keyframes[1].pts_ms, 959);
        assert_eq!(index.end_ms, 1001);
    }

    /// An MP4 that FFmpeg made from Matroska: the first keyframe decodes 1328 ticks before it shows, and
    /// the next 3344. A run that starts at the second moves its decode times back by the difference.
    #[test]
    fn decode_offsets_put_a_run_on_the_opening_runs_clock() {
        let text = "stream|codec_type=video|time_base=1/16000\n\
            packet|pts=0|dts=-1328|flags=K_\n\
            packet|pts=2672|dts=-672|flags=__\n\
            packet|pts=8016|dts=4672|flags=K_\n";
        let (tb, packets) = parse_packet_list(text).unwrap();
        let offsets = decode_offsets(&packets, tb).unwrap();
        assert_eq!(offsets.by_key, vec![(0, 1328), (501, 3344)]);
        assert_eq!(offsets.delta(0, 16000), Some(0));
        assert_eq!(offsets.delta(501, 16000), Some(-2016));
        assert_eq!(offsets.delta(501, 32000), Some(-4032));
        // Not a keyframe it knows, or not a whole tick.
        assert_eq!(offsets.delta(250, 16000), None);
        assert_eq!(offsets.delta(501, 1001), None);
    }

    #[test]
    fn a_packet_list_that_cant_be_cut_is_refused() {
        assert!(parse_packet_list("stream|codec_type=audio|time_base=1/48000\n").is_err());
        assert!(parse_packet_list("stream|codec_type=video|time_base=0/1\n").is_err());
        assert!(
            parse_packet_list(
                "stream|codec_type=video|time_base=1/1000\npacket|pts=N/A|flags=K_\n"
            )
            .is_err()
        );
        let none =
            parse_packet_list("stream|codec_type=video|time_base=1/1000\npacket|pts=0|flags=__\n")
                .unwrap();
        assert!(index_from_packets(&none.1, none.0).is_err());
        let backwards = parse_packet_list(
            "stream|codec_type=video|time_base=1/1000\npacket|pts=500|flags=K_\npacket|pts=0|flags=K_\n",
        )
        .unwrap();
        assert!(index_from_packets(&backwards.1, backwards.0).is_err());
    }

    #[test]
    fn a_cache_is_used_only_for_the_same_file() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("film.mkv");
        std::fs::write(
            &source,
            mp_dovi::synth::p7_clip(mp_dovi::synth::Layer::Mel, &[]).unwrap(),
        )
        .unwrap();
        let cache = dir.path().join("cache");
        let (first, origin) = load_index(&source, 0, Some(&cache)).unwrap();
        assert_eq!(origin, IndexOrigin::Read);
        let (again, origin) = load_index(&source, 0, Some(&cache)).unwrap();
        assert_eq!(origin, IndexOrigin::Cached);
        assert_eq!(first.keyframes, again.keyframes);
        assert_eq!(first.end_ms, again.end_ms);
        // A different length is a different file. So is a damaged cache.
        std::fs::write(
            &source,
            mp_dovi::synth::p7_clip_repeated(mp_dovi::synth::Layer::Mel, 2).unwrap(),
        )
        .unwrap();
        let (longer, origin) = load_index(&source, 0, Some(&cache)).unwrap();
        assert_eq!(origin, IndexOrigin::Read);
        assert_ne!(longer.keyframes.len(), first.keyframes.len());
        std::fs::write(cache_path(&cache, &source, 0), b"not json").unwrap();
        assert_eq!(
            load_index(&source, 0, Some(&cache)).unwrap().1,
            IndexOrigin::Read
        );
        // The film's name stays out of the cache folder, and out of the file.
        for entry in std::fs::read_dir(&cache).unwrap() {
            let entry = entry.unwrap();
            assert!(!entry.file_name().to_string_lossy().contains("film"));
            assert!(
                !std::fs::read_to_string(entry.path())
                    .unwrap()
                    .contains("film")
            );
        }
    }
}
