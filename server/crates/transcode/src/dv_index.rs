//! A film's keyframes from disk, cached, and the segments to list from them (SRV-081).
//!
//! [`mp_dovi::index`] does the reading. This adds the file, a cache, and the choice of where segments
//! start, which is what the listed playlist is made from and what a run's cutter is held to.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use mp_dovi::index::{CueProblem, IndexError, IndexSource, Keyframe, KeyframeIndex, ReadAt};
use serde::{Deserialize, Serialize};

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
    end_ms: i64,
    media_end: u64,
    default_duration_ns: Option<u64>,
    frames_in_tail: u32,
    /// pts, position, type, rasl, radl, earliest, earliest decodable.
    keyframes: Vec<(i64, u64, u8, u8, u8, i64, i64)>,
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
    Some(KeyframeIndex {
        source: if cached.scanned {
            IndexSource::Scan
        } else {
            IndexSource::Cues
        },
        cue_problem: cached.scanned.then_some(CueProblem::Missing),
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
    })
}

fn store_cached(path: &Path, source: &Path, stream: u32, index: &KeyframeIndex) {
    let Ok((size, modified_ms)) = fingerprint(source) else {
        return;
    };
    let cached = Cached {
        version: CACHE_VERSION,
        size,
        modified_ms,
        stream,
        scanned: index.source == IndexSource::Scan,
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
        store_cached(path, source, stream, &index);
    }
    Ok((index, IndexOrigin::Read))
}

/// As [`load_index`], with no cue list and no cache: the whole file. To check the cue list.
pub fn scan_file(source: &Path, stream: u32) -> Result<KeyframeIndex, IndexError> {
    mp_dovi::index::scan_keyframes(FileAt(std::fs::File::open(source)?), stream)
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
        let target = i64::from(target_secs) * 1000;
        let mut segments = vec![];
        let keys = &index.keyframes;
        let mut i = 0;
        while i < keys.len() {
            let key = &keys[i];
            // A run from the very start leaves out RASL frames there, so they aren't in this segment.
            let earliest_ms = if i == 0 {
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
