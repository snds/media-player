//! What a converted stream must be, as a list of faults. `tests/dv_rewrite.rs` runs it on good output
//! and on deliberately wrong output. `examples/dv_check.rs` uses the same parts on a real file. Each
//! fault starts with the name of the check, so a negative control can say which check caught it.

// The tests and the example each use a different part of this file.
#![allow(dead_code)]

use std::path::Path;
use std::time::Duration;

use dolby_vision::rpu::dovi_rpu::DoviRpu;
use mp_transcode::FfmpegTools;
use mp_transcode::dv_remux::check_init;
use mp_transcode::ffmpeg::capture_for;
use mp_transcode::fmp4::{Init, segment_frames};
use sha2::{Digest, Sha256};
use tokio::io::AsyncReadExt;
use tokio::process::Command;

const LIMIT: Duration = Duration::from_secs(1800);

/// A frame, as a demuxer sees it, in decode order. Times in microseconds, rounded to a millisecond.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Packet {
    pub pts_ms: i64,
    pub dts_ms: Option<i64>,
    pub key: bool,
}

/// What came of walking a stream's NAL units.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Nals {
    /// Slices of layer 0, hashed in order. The picture.
    pub slices_sha256: String,
    pub slice_count: u64,
    pub enhancement: u64,
    /// Each frame's RPU, hashed, in order.
    pub rpu_sha256: Vec<[u8; 32]>,
    /// Frames seen. A frame's first slice says it's first.
    pub frames: u64,
    /// Each frame that counts: how many slices it has, and a hash of them. So a difference can be
    /// pinned to one frame, not just to the stream.
    pub per_frame: Vec<FrameSlices>,
    /// Frames left out as a run leaves them out, as their positions among all those seen.
    pub skipped: Vec<u64>,
    /// RPUs whose letterbox offsets (Dolby Vision level 5) changed when converted. Only counted when
    /// [`Walker::convert`] is set.
    pub level5_changed: u64,
}

/// One frame's slices.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FrameSlices {
    pub slices: u32,
    pub sha256: [u8; 32],
}

impl FrameSlices {
    /// For printing. Short, because it's only to tell frames apart.
    pub fn text(&self) -> String {
        let hex: String = self.sha256[..8]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        format!("{} slices, sha256 {hex}", self.slices)
    }
}

/// Walks NAL units, across any number of files.
#[derive(Default)]
pub struct Walker {
    slices: Sha256,
    nals: Nals,
    /// Leave out the RASL frames straight after the first frame, by the rule a run follows. Worked
    /// out here from the slices themselves, not from what the run says it did.
    pub skip_opening_rasl: bool,
    /// Stop when this many frames that count are whole. A frame's slices aren't all there until the
    /// next frame starts, so that's the moment to stop.
    pub stop_after: Option<u64>,
    /// The frame being read.
    frame: Option<(u32, Sha256)>,
    /// Past the opening frames.
    opening_over: bool,
    /// All the frames wanted are whole.
    full: bool,
    /// Hash each RPU as these options convert it, so a source's list can be compared with an output's.
    pub convert: Option<mp_dovi::Options>,
    /// Inside a frame that doesn't count.
    skipping: bool,
    counted: u64,
}

impl Walker {
    fn done(&self) -> bool {
        self.full
    }

    fn close_frame(&mut self) {
        if let Some((slices, hash)) = self.frame.take() {
            self.nals.per_frame.push(FrameSlices {
                slices,
                sha256: hash.finalize().into(),
            });
        }
    }

    fn nal(&mut self, nal: &[u8]) {
        if nal.len() < 3 {
            return;
        }
        let kind = (nal[0] >> 1) & 0x3f;
        let layer = ((nal[0] & 1) << 5) | (nal[1] >> 3);
        if kind <= 31 && layer == 0 {
            if nal[2] & 0x80 != 0 {
                self.close_frame();
                if self.stop_after.is_some_and(|n| self.counted >= n) {
                    self.full = true;
                    return;
                }
                self.nals.frames += 1;
                self.skipping = false;
                if self.nals.frames > 1 && !self.opening_over {
                    if self.skip_opening_rasl && matches!(kind, 8 | 9) {
                        self.skipping = true;
                        self.nals.skipped.push(self.nals.frames - 1);
                    } else if !matches!(kind, 6..=9) {
                        self.opening_over = true;
                    }
                }
                if !self.skipping {
                    self.counted += 1;
                    self.frame = Some((0, Sha256::new()));
                }
            }
            if !self.skipping {
                self.slices.update(nal);
                self.nals.slice_count += 1;
                if let Some((slices, hash)) = self.frame.as_mut() {
                    *slices += 1;
                    hash.update(nal);
                }
            }
        } else if self.skipping {
        } else if kind == 62 {
            let Some(options) = self.convert else {
                self.nals.rpu_sha256.push(Sha256::digest(nal).into());
                return;
            };
            let Ok(out) = mp_dovi::convert_rpu_nal(nal, options) else {
                self.nals.rpu_sha256.push([0; 32]);
                return;
            };
            self.nals.rpu_sha256.push(rpu_hash(&out));
            let level5 = |n: &[u8]| {
                DoviRpu::parse_unspec62_nalu(n).ok().and_then(|r| {
                    r.vdr_dm_data
                        .as_ref()
                        .and_then(|d| d.get_block(5).map(|b| format!("{b:?}")))
                })
            };
            if level5(nal) != level5(&out) {
                self.nals.level5_changed += 1;
            }
        } else if kind == 63 {
            self.nals.enhancement += 1;
        }
    }

    /// Reads one file's video through FFmpeg's Annex B filter. Reads as it goes, so a film fits.
    pub async fn walk(&mut self, tools: &FfmpegTools, file: &Path, input_args: &[&str]) {
        let mut child = annexb_reader(tools, file, input_args);
        let mut out = child.stdout.take().unwrap();
        let mut buf = Vec::with_capacity(4 * 1024 * 1024);
        loop {
            let read = out.read_buf(&mut buf).await.unwrap();
            let used = self.annexb(&buf, read == 0);
            buf.drain(..used);
            if read == 0 {
                break;
            }
            if self.done() {
                return;
            }
        }
        let status = child.wait().await.unwrap();
        assert!(status.success(), "ffmpeg couldn't read a file back");
    }

    /// What it found.
    pub fn finish(mut self) -> Nals {
        self.close_frame();
        self.nals.slices_sha256 = self
            .slices
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        self.nals
    }

    /// Handles every whole NAL unit in `data`, and says how many bytes that used.
    fn annexb(&mut self, data: &[u8], at_end: bool) -> usize {
        let starts = find_start_codes(data);
        let mut used = 0;
        for (i, &start) in starts.iter().enumerate() {
            let end = match starts.get(i + 1) {
                Some(next) => next - 3,
                None if at_end => data.len(),
                None => return used.max(start.saturating_sub(3)),
            };
            let mut nal = &data[start..end];
            while let [rest @ .., 0] = nal {
                nal = rest;
            }
            self.nal(nal);
            if self.done() {
                return data.len();
            }
            used = end;
        }
        if at_end { data.len() } else { used }
    }
}

/// FFmpeg, writing one file's video as Annex B on its stdout.
fn annexb_reader(tools: &FfmpegTools, file: &Path, input_args: &[&str]) -> tokio::process::Child {
    Command::new(&tools.ffmpeg)
        .args(["-hide_banner", "-nostdin", "-v", "error"])
        .args(input_args)
        .arg("-i")
        .arg(file)
        .args([
            "-map",
            "0:v:0",
            "-c",
            "copy",
            "-bsf:v",
            "hevc_mp4toannexb",
            "-f",
            "hevc",
            "pipe:1",
        ])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .unwrap()
}

fn millis(field: Option<&str>) -> Option<i64> {
    let value: f64 = field?.parse().ok()?;
    Some((value * 1000.0).round() as i64)
}

/// The video packets of a file, in the order they're stored. `extra` narrows it, as in
/// `-read_intervals`.
pub async fn video_packets(tools: &FfmpegTools, file: &Path, extra: &[&str]) -> Vec<Packet> {
    let path = file.to_string_lossy().into_owned();
    let mut args = vec!["-v", "error", "-select_streams", "v:0"];
    args.extend_from_slice(extra);
    args.extend_from_slice(&[
        "-show_entries",
        "packet=pts_time,dts_time,flags",
        "-of",
        "csv=p=0:nk=0",
        &path,
    ]);
    let run = capture_for(&tools.ffprobe, args, LIMIT).await.unwrap();
    assert!(run.success, "ffprobe failed on a file: {}", run.stderr);
    run.stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let field = |name: &str| {
                line.split(',')
                    .find_map(|f| f.strip_prefix(name))
                    .map(|v| v.trim_start_matches('='))
            };
            Packet {
                pts_ms: millis(field("pts_time")).expect("a packet with no time"),
                dts_ms: millis(field("dts_time")),
                key: field("flags").is_some_and(|f| f.starts_with('K')),
            }
        })
        .collect()
}

/// Walks one file from start to end.
pub async fn walk_nals(tools: &FfmpegTools, file: &Path, input_args: &[&str]) -> Nals {
    let mut walker = Walker::default();
    walker.walk(tools, file, input_args).await;
    walker.finish()
}

fn find_start_codes(data: &[u8]) -> Vec<usize> {
    let mut out = vec![];
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i + 2] > 1 {
            i += 3;
        } else if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            out.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    out
}

/// What [`walk_nals`] would say about a list of frames from `mp_dovi::read_video_packets`.
pub fn nals_of_packets(packets: &[&[u8]], length_size: usize) -> Nals {
    let mut walker = Walker::default();
    for packet in packets {
        for nal in mp_dovi::nal_units(packet, length_size) {
            let mut nal = nal.unwrap();
            while let [rest @ .., 0] = nal {
                nal = rest;
            }
            walker.nal(nal);
        }
    }
    walker.finish()
}

/// Hashes an RPU NAL unit the way a walk does.
pub fn rpu_hash(nal: &[u8]) -> [u8; 32] {
    let mut nal = nal;
    while let [rest @ .., 0] = nal {
        nal = rest;
    }
    Sha256::digest(nal).into()
}

/// One finished HLS run, read back from its folder.
pub struct Hls {
    pub init: Vec<u8>,
    /// Name and claimed length of each segment.
    pub segments: Vec<(String, f64)>,
    pub ended: bool,
}

pub fn read_hls(dir: &Path) -> Hls {
    let init = std::fs::read(dir.join("init.mp4")).unwrap_or_default();
    let playlist = std::fs::read_to_string(dir.join("run.m3u8")).unwrap_or_default();
    let mut segments = vec![];
    let mut claimed = None;
    for line in playlist.lines() {
        if let Some(d) = line.strip_prefix("#EXTINF:") {
            claimed = d.trim_end_matches(',').parse::<f64>().ok();
        } else if !line.starts_with('#') && !line.is_empty() {
            segments.push((line.to_owned(), claimed.take().unwrap_or(0.0)));
        }
    }
    Hls {
        init,
        segments,
        ended: playlist.contains("#EXT-X-ENDLIST"),
    }
}

/// Joins the run into one file, in `scratch`, the way a player's demuxer sees it.
pub fn join_hls(hls: &Hls, dir: &Path, scratch: &Path, name: &str) -> std::path::PathBuf {
    let mut all = hls.init.clone();
    for (segment, _) in &hls.segments {
        all.extend(std::fs::read(dir.join(segment)).unwrap());
    }
    let path = scratch.join(name);
    std::fs::write(&path, all).unwrap();
    path
}

/// Compares two lists of frames, one by one, and says exactly where they first differ.
pub fn frame_faults(source: &[FrameSlices], output: &[FrameSlices]) -> Vec<String> {
    let mut out = vec![];
    if source.len() != output.len() {
        out.push(format!(
            "base layer: {} frames against {}",
            source.len(),
            output.len()
        ));
    }
    if let Some((i, (a, b))) = source
        .iter()
        .zip(output)
        .enumerate()
        .find(|(_, (a, b))| a != b)
    {
        out.push(format!(
            "base layer: frame {i} was {} and came out {}",
            a.text(),
            b.text()
        ));
    }
    out
}

/// Each frame's show and decode times in milliseconds, from the boxes themselves. FFmpeg's MP4 reader
/// isn't used for times, because it moves them along by its own rule for negative offsets, and
/// players don't.
pub fn segment_times(init: &[u8], segment: &[u8]) -> Result<Vec<(i64, i64)>, String> {
    let info = Init::parse(init)?;
    let ms = |t: i64| (info.seconds(t) * 1000.0).round() as i64;
    Ok(segment_frames(&info, segment)?
        .iter()
        .map(|f| (ms(f.pts), ms(f.dts)))
        .collect())
}

/// Compares what came out with the source's packets, one by one. Empty means all good. `want_rpu`
/// is the hash each frame's RPU must have, where a known answer applies.
#[allow(clippy::too_many_arguments)]
pub async fn faults(
    tools: &FfmpegTools,
    run_dir: &Path,
    scratch: &Path,
    source_packets: &[Packet],
    source_slices: &Nals,
    want_rpu: Option<[u8; 32]>,
    frame_ms: i64,
) -> Vec<String> {
    let mut out = vec![];
    let hls = read_hls(run_dir);
    if !hls.ended {
        out.push("playlist: it has no end marker".to_owned());
    }
    if let Err(why) = check_init(&hls.init) {
        out.push(format!("dvvC: {why}"));
    }
    if !init_has_dvvc_in_the_right_box(&hls.init) {
        out.push("dvvC: it isn't inside the hvc1 sample entry".to_owned());
    }
    if hls.segments.len() < 2 {
        out.push(format!(
            "segments: {} segment, where the spike's failed pipe also made one",
            hls.segments.len()
        ));
    }
    let joined = join_hls(&hls, run_dir, scratch, "joined.mp4");
    let got = video_packets(tools, &joined, &[]).await;
    if got.len() != source_packets.len() {
        out.push(format!(
            "frames: {} went in and {} came out",
            source_packets.len(),
            got.len()
        ));
    }
    let mut frames = vec![];
    for (segment, _) in &hls.segments {
        let bytes = std::fs::read(run_dir.join(segment)).unwrap();
        match segment_times(&hls.init, &bytes) {
            Ok(f) => frames.extend(f),
            Err(why) => out.push(format!("segments: {segment}: {why}")),
        }
    }
    let times_differ = source_packets
        .iter()
        .zip(&frames)
        .enumerate()
        .find(|(_, (a, b))| a.pts_ms != b.0);
    if let Some((i, (a, b))) = times_differ {
        out.push(format!(
            "timestamps: packet {i} was {} ms and came out {} ms",
            a.pts_ms, b.0
        ));
    }
    if frames.windows(2).any(|w| w[1].1 <= w[0].1) {
        out.push("timestamps: decode times don't always go up".to_owned());
    }
    if let Some((i, (a, b))) = source_packets
        .iter()
        .zip(&got)
        .enumerate()
        .find(|(_, (a, b))| a.key != b.key)
    {
        out.push(format!(
            "keyframes: packet {i} was {} and came out {}",
            a.key, b.key
        ));
    }
    let nals = walk_nals(tools, &joined, &[]).await;
    if nals.slices_sha256 != source_slices.slices_sha256 {
        out.push(format!(
            "base layer: hash changed, {} slices went in and {} came out",
            source_slices.slice_count, nals.slice_count
        ));
    }
    out.extend(frame_faults(&source_slices.per_frame, &nals.per_frame));
    if nals.enhancement != 0 {
        out.push(format!(
            "enhancement layer: {} NAL units are still there",
            nals.enhancement
        ));
    }
    if nals.rpu_sha256.len() != got.len() {
        out.push(format!(
            "rpu: {} frames have {} RPUs",
            got.len(),
            nals.rpu_sha256.len()
        ));
    }
    if let Some(want) = want_rpu
        && let Some(i) = nals.rpu_sha256.iter().position(|h| *h != want)
    {
        out.push(format!("rpu: frame {i} doesn't match the known answer"));
    }
    // Each segment's claimed length against the frames really in it.
    let mut total = 0.0;
    for (segment, claimed) in &hls.segments {
        total += claimed;
        let bytes = std::fs::read(run_dir.join(segment)).unwrap();
        let packets = segment_times(&hls.init, &bytes).unwrap_or_default();
        let (Some(first), Some(last)) = (
            packets.iter().map(|p| p.0).min(),
            packets.iter().map(|p| p.0).max(),
        ) else {
            out.push(format!("segments: {segment} has no frames"));
            continue;
        };
        let opening = source_packets.iter().position(|p| p.pts_ms == packets[0].0);
        if !opening.is_some_and(|i| source_packets[i].key) {
            out.push(format!("segments: {segment} doesn't start on a keyframe"));
        }
        let real = (last - first + frame_ms) as f64 / 1000.0;
        if (real - claimed).abs() > 2.5 * frame_ms as f64 / 1000.0 {
            out.push(format!(
                "segments: {segment} claims {claimed:.3} s and holds {real:.3} s"
            ));
        }
    }
    if let (Some(first), Some(last)) = (
        source_packets.iter().map(|p| p.pts_ms).min(),
        source_packets.iter().map(|p| p.pts_ms).max(),
    ) {
        let real = (last - first + frame_ms) as f64 / 1000.0;
        if (real - total).abs() > 2.5 * frame_ms as f64 / 1000.0 {
            out.push(format!(
                "segments: they claim {total:.3} s in all, and the source has {real:.3} s"
            ));
        }
    }
    out
}

/// Walks the boxes to the sample entry, rather than finding four letters anywhere.
fn init_has_dvvc_in_the_right_box(init: &[u8]) -> bool {
    let inside = |data: &[u8], name: &[u8; 4], skip: usize| -> Option<Vec<u8>> {
        let mut rest = data.get(skip..)?;
        while rest.len() >= 8 {
            let size = u32::from_be_bytes(rest[..4].try_into().ok()?) as usize;
            if size < 8 || size > rest.len() {
                return None;
            }
            if &rest[4..8] == name {
                return Some(rest[8..size].to_vec());
            }
            rest = &rest[size..];
        }
        None
    };
    let found = (|| {
        let moov = inside(init, b"moov", 0)?;
        let trak = inside(&moov, b"trak", 0)?;
        let mdia = inside(&trak, b"mdia", 0)?;
        let minf = inside(&mdia, b"minf", 0)?;
        let stbl = inside(&minf, b"stbl", 0)?;
        let stsd = inside(&stbl, b"stsd", 0)?;
        // stsd: 4 version bytes, 4 count bytes. hvc1: 78 bytes of visual sample entry fields.
        let hvc1 = inside(&stsd, b"hvc1", 8)?;
        inside(&hvc1, b"dvvC", 78)
    })();
    found.is_some()
}

/// One plain HTTP GET, on a fresh connection, as a player's first request is. Status and body.
pub async fn http_get(addr: std::net::SocketAddr, path: &str) -> (u16, Vec<u8>) {
    use tokio::io::AsyncWriteExt;
    let mut socket = tokio::net::TcpStream::connect(addr).await.unwrap();
    socket
        .write_all(
            format!("GET {path} HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\r\n").as_bytes(),
        )
        .await
        .unwrap();
    let mut all = vec![];
    socket.read_to_end(&mut all).await.unwrap();
    let end = all
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("no end to the response's head");
    let head = String::from_utf8_lossy(&all[..end]).into_owned();
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .expect("no status");
    assert!(!head.to_ascii_lowercase().contains("chunked"), "{head}");
    (status, all[end + 4..].to_vec())
}

/// A source film's frames as a stream, for comparing a film a stretch at a time. It holds what's been
/// read and not yet asked for, which the pipe from FFmpeg keeps to a few megabytes, so a whole film fits.
pub struct SourceFrames {
    walker: Walker,
    child: tokio::process::Child,
    out: tokio::process::ChildStdout,
    buf: Vec<u8>,
    ended: bool,
}

impl SourceFrames {
    /// Starts reading from the film's start. Frames come out as a run from the start should write them:
    /// without its opening RASL frames, and with each RPU as the library converts it.
    pub fn open(tools: &FfmpegTools, film: &Path) -> SourceFrames {
        let walker = Walker {
            skip_opening_rasl: true,
            convert: Some(mp_dovi::Options::default()),
            ..Walker::default()
        };
        let mut child = annexb_reader(tools, film, &[]);
        let out = child.stdout.take().unwrap();
        SourceFrames {
            walker,
            child,
            out,
            buf: Vec::with_capacity(4 * 1024 * 1024),
            ended: false,
        }
    }

    /// The next `count` frames' slices and RPUs, or fewer if the film has run out.
    pub async fn take(&mut self, count: usize) -> (Vec<FrameSlices>, Vec<[u8; 32]>) {
        while !self.ended
            && (self.walker.nals.per_frame.len() < count
                || self.walker.nals.rpu_sha256.len() < count)
        {
            let read = self.out.read_buf(&mut self.buf).await.unwrap();
            let used = self.walker.annexb(&self.buf, read == 0);
            self.buf.drain(..used);
            if read == 0 {
                self.ended = true;
                self.walker.close_frame();
                let status = self.child.wait().await.unwrap();
                assert!(status.success(), "ffmpeg couldn't read the source");
            }
        }
        let nals = &mut self.walker.nals;
        let slices = count.min(nals.per_frame.len());
        let rpus = count.min(nals.rpu_sha256.len());
        (
            nals.per_frame.drain(..slices).collect(),
            nals.rpu_sha256.drain(..rpus).collect(),
        )
    }

    /// Conversions that changed letterbox offsets, so far.
    pub fn level5_changed(&self) -> u64 {
        self.walker.nals.level5_changed
    }

    /// Frames the source had left out by rule.
    pub fn left_out(&self) -> usize {
        self.walker.nals.skipped.len()
    }
}

/// What one written segment holds, read the way a player's demuxer sees it. `scratch` is overwritten.
pub async fn segment_nals(
    tools: &FfmpegTools,
    init: &[u8],
    segment: &[u8],
    scratch: &Path,
) -> Nals {
    std::fs::write(scratch, [init, segment].concat()).unwrap();
    walk_nals(tools, scratch, &[]).await
}

/// Compares a whole film with its source, one segment at a time. Faults start with the check's name,
/// and frame numbers count every frame written since the film's start. It keeps counts, and the first
/// few faults, so a fault that runs on to the end of a film doesn't fill memory.
pub struct FilmComparison {
    pub source: SourceFrames,
    /// Frames compared so far.
    pub frames: u64,
    /// Every frame or RPU that differed.
    pub differing: u64,
    /// Enhancement layer NAL units left in what was written.
    pub enhancement: u64,
    /// The first few faults.
    pub faults: Vec<String>,
}

impl FilmComparison {
    const KEPT: usize = 8;

    pub fn new(source: SourceFrames) -> FilmComparison {
        FilmComparison {
            source,
            frames: 0,
            differing: 0,
            enhancement: 0,
            faults: vec![],
        }
    }

    fn fault(&mut self, text: String) {
        self.differing += 1;
        if self.faults.len() < Self::KEPT {
            self.faults.push(text);
        }
    }

    /// The next segment.
    pub async fn segment(&mut self, written: Nals) {
        let count = written.per_frame.len();
        let (slices, rpus) = self.source.take(count).await;
        for (i, (want, got)) in slices.iter().zip(&written.per_frame).enumerate() {
            if want != got {
                let frame = self.frames + i as u64;
                self.fault(format!(
                    "base layer: frame {frame} was {} and came out {}",
                    want.text(),
                    got.text()
                ));
            }
        }
        if slices.len() != count {
            self.fault(format!(
                "frames: {count} written after frame {} and the source had {}",
                self.frames,
                slices.len()
            ));
        }
        if rpus.len() != written.rpu_sha256.len() {
            self.fault(format!(
                "rpu: {} after frame {} from the source and {} written",
                rpus.len(),
                self.frames,
                written.rpu_sha256.len()
            ));
        }
        for (i, (want, got)) in rpus.iter().zip(&written.rpu_sha256).enumerate() {
            if want != got {
                let frame = self.frames + i as u64;
                self.fault(format!(
                    "rpu: frame {frame} isn't the library's conversion of the source's"
                ));
            }
        }
        self.enhancement += written.enhancement;
        self.frames += count as u64;
    }

    /// The end of the film: the source has to be finished too.
    pub async fn finish(mut self) -> FilmComparison {
        let (left, _) = self.source.take(1).await;
        if !left.is_empty() {
            self.fault(format!(
                "frames: the source has more after the {} written",
                self.frames
            ));
        }
        if self.enhancement != 0 {
            self.fault(format!(
                "enhancement layer: {} NAL units left",
                self.enhancement
            ));
        }
        if self.source.level5_changed() != 0 {
            self.fault(format!(
                "rpu: conversion changed level 5 on {} frames",
                self.source.level5_changed()
            ));
        }
        self
    }
}
