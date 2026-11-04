//! Stand-in for core `mediainfo`: codec strings, HDR and Dolby Vision detection, container facts.
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Hash, PartialOrd, Ord)]
pub enum Container { Mp4, Mkv, Webm, MpegTs, Mov, Avi, FmP4Hls, Ogg, Flac, Mp3, Unknown }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Hash, PartialOrd, Ord)]
pub enum VideoCodec { H264, Hevc, Av1, Vp9, Vp8, Mpeg2, Mpeg4, Vc1, Unknown }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Hash, PartialOrd, Ord)]
pub enum AudioCodec { Aac, Mp3, Ac3, Eac3, Ac4, TrueHd, Dts, DtsHdMa, DtsX, Flac, Alac, Opus, Vorbis, Pcm, Unknown }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Hash, PartialOrd, Ord)]
pub enum SubFormat { Ass, Srt, WebVtt, Ttml, Pgs, VobSub, Dvb, Cea608, Unknown }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Hash, PartialOrd, Ord)]
pub enum HdrFormat { Sdr, Hdr10, Hdr10Plus, Hlg, DolbyVision }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DvInfo { pub profile: u8, pub level: u8, pub rpu: bool, pub el: bool, pub bl_compat: u8 }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rational { pub n: u32, pub d: u32 }
impl Rational {
    pub fn fps(&self) -> f64 { if self.d == 0 { 0.0 } else { self.n as f64 / self.d as f64 } }
    pub fn normalised(&self) -> Rational {
        fn gcd(a: u32, b: u32) -> u32 { if b == 0 { a } else { gcd(b, a % b) } }
        let g = gcd(self.n, self.d).max(1);
        Rational { n: self.n / g, d: self.d / g }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VideoStream {
    pub index: u32, pub codec: VideoCodec, pub profile: Option<String>, pub level: Option<f32>,
    pub width: u32, pub height: u32, pub bit_depth: u8, pub frame_rate: Rational, pub interlaced: bool,
    pub hdr: Vec<HdrFormat>, pub dv: Option<DvInfo>, pub bitrate: Option<u64>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioStream {
    pub index: u32, pub codec: AudioCodec, pub channels: u8, pub language: Option<String>, pub title: Option<String>,
    pub objects: bool, pub default: bool, pub commentary: bool, pub descriptive: bool, pub bitrate: Option<u64>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubStream {
    pub index: u32, pub format: SubFormat, pub language: Option<String>, pub title: Option<String>,
    pub forced: bool, pub default: bool, pub hearing_impaired: bool, pub external: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MediaFacts {
    pub container: Container, pub duration_ms: u64, pub bitrate: u64, pub size: u64,
    pub video: Vec<VideoStream>, pub audio: Vec<AudioStream>, pub subs: Vec<SubStream>,
    pub chapters: u32, pub faststart: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CodecString {
    pub video: Option<VideoCodec>, pub audio: Option<AudioCodec>, pub profile: Option<u32>,
    pub level: Option<f32>, pub bit_depth: Option<u8>, pub tier_high: bool, pub dv_profile: Option<u8>,
}

fn empty() -> CodecString {
    CodecString { video: None, audio: None, profile: None, level: None, bit_depth: None, tier_high: false, dv_profile: None }
}

/// RFC 6381 style codec strings, the ones `isTypeSupported` and manifests use.
pub fn parse_codec_string(s: &str) -> Result<CodecString, String> {
    let mut it = s.trim().split('.');
    let head = it.next().ok_or("empty")?.to_ascii_lowercase();
    let rest: Vec<&str> = it.collect();
    let mut c = empty();
    match head.as_str() {
        "avc1" | "avc3" => {
            c.video = Some(VideoCodec::H264);
            let hex = rest.first().ok_or("avc: no profile")?;
            if hex.len() != 6 { return Err(format!("avc: bad {hex}")); }
            let v = u32::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
            c.profile = Some(v >> 16);
            c.level = Some((v & 0xff) as f32 / 10.0);
            c.bit_depth = Some(if v >> 16 >= 110 { 10 } else { 8 });
        }
        "hvc1" | "hev1" => {
            c.video = Some(VideoCodec::Hevc);
            let p = rest.first().ok_or("hevc: no profile")?.trim_start_matches(|x: char| x.is_alphabetic());
            let profile: u32 = p.parse().map_err(|_| "hevc: profile")?;
            c.profile = Some(profile);
            c.bit_depth = Some(if profile == 2 { 10 } else { 8 });
            if let Some(t) = rest.get(2) {
                c.tier_high = t.starts_with('H') || t.starts_with('h');
                let l: f32 = t[1..].parse().map_err(|_| "hevc: level")?;
                c.level = Some(l / 30.0);
            }
        }
        "av01" => {
            c.video = Some(VideoCodec::Av1);
            c.profile = rest.first().and_then(|x| x.parse().ok());
            if let Some(l) = rest.get(1) {
                let lv: String = l.chars().take_while(|x| x.is_ascii_digit()).collect();
                let n: u32 = lv.parse().map_err(|_| "av1: level")?;
                c.level = Some(2.0 + (n >> 2) as f32 + (n & 3) as f32 / 10.0);
                c.tier_high = l.ends_with('H');
            }
            c.bit_depth = rest.get(2).and_then(|x| x.parse().ok());
        }
        "vp09" | "vp9" => {
            c.video = Some(VideoCodec::Vp9);
            c.profile = rest.first().and_then(|x| x.parse().ok());
            c.level = rest.get(1).and_then(|x| x.parse::<f32>().ok()).map(|x| x / 10.0);
            c.bit_depth = rest.get(2).and_then(|x| x.parse().ok());
        }
        "dvhe" | "dvh1" | "dvav" | "dva1" | "dav1" => {
            c.video = Some(match head.as_str() { "dvav" | "dva1" => VideoCodec::H264, "dav1" => VideoCodec::Av1, _ => VideoCodec::Hevc });
            c.dv_profile = rest.first().and_then(|x| x.parse().ok());
            c.level = rest.get(1).and_then(|x| x.parse().ok());
            c.bit_depth = Some(10);
        }
        "mp4a" => {
            match rest.first().copied() {
                Some("40") => c.audio = Some(AudioCodec::Aac),
                Some("69") | Some("6b") | Some("6B") => c.audio = Some(AudioCodec::Mp3),
                Some("a5") | Some("A5") => c.audio = Some(AudioCodec::Ac3),
                Some("a6") | Some("A6") => c.audio = Some(AudioCodec::Eac3),
                _ => return Err(format!("mp4a: {s}")),
            }
            c.profile = rest.get(1).and_then(|x| x.parse().ok());
        }
        "ac-3" => c.audio = Some(AudioCodec::Ac3),
        "ec-3" => c.audio = Some(AudioCodec::Eac3),
        "ac-4" => c.audio = Some(AudioCodec::Ac4),
        "opus" => c.audio = Some(AudioCodec::Opus),
        "flac" | "fla" => c.audio = Some(AudioCodec::Flac),
        "alac" => c.audio = Some(AudioCodec::Alac),
        "vorbis" => c.audio = Some(AudioCodec::Vorbis),
        "dtsc" | "dtse" => c.audio = Some(AudioCodec::Dts),
        "dtsh" | "dtsl" => c.audio = Some(AudioCodec::DtsHdMa),
        "dtsx" => c.audio = Some(AudioCodec::DtsX),
        _ => return Err(format!("unknown codec string: {s}")),
    }
    Ok(c)
}

pub fn to_codec_string(v: &VideoStream) -> String {
    let lvl = v.level.unwrap_or(4.0);
    if let Some(dv) = &v.dv {
        let head = match (v.codec, dv.profile) { (VideoCodec::Av1, _) => "dav1", (VideoCodec::H264, _) => "dva1", (_, 5) => "dvh1", _ => "dvhe" };
        return format!("{head}.{:02}.{:02}", dv.profile, dv.level);
    }
    match v.codec {
        VideoCodec::H264 => {
            let p: u32 = match v.profile.as_deref() { Some("Baseline") => 66, Some("Main") => 77, Some("High 10") => 110, _ => 100 };
            format!("avc1.{:02x}00{:02x}", p, (lvl * 10.0) as u32)
        }
        VideoCodec::Hevc => {
            let p = if v.bit_depth > 8 { 2 } else { 1 };
            format!("hvc1.{p}.4.L{}.B0", (lvl * 30.0) as u32)
        }
        VideoCodec::Av1 => format!("av01.0.{:02}M.{:02}", (((lvl - 2.0) as u32) << 2) + (((lvl * 10.0) as u32) % 10), v.bit_depth),
        VideoCodec::Vp9 => format!("vp09.{:02}.{:02}.{:02}", if v.bit_depth > 8 { 2 } else { 0 }, (lvl * 10.0) as u32, v.bit_depth),
        VideoCodec::Vp8 => "vp8".into(),
        VideoCodec::Mpeg2 => "mp2v".into(),
        VideoCodec::Mpeg4 => "mp4v.20.9".into(),
        VideoCodec::Vc1 => "vc-1".into(),
        VideoCodec::Unknown => "unknown".into(),
    }
}

fn parse_rate(s: &str) -> Rational {
    let mut p = s.split('/');
    let n = p.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    let d = p.next().and_then(|x| x.parse().ok()).unwrap_or(1);
    Rational { n, d }.normalised()
}
fn s<'a>(v: &'a Value, k: &str) -> Option<&'a str> { v.get(k).and_then(Value::as_str) }
fn u(v: &Value, k: &str) -> Option<u64> {
    v.get(k).and_then(|x| x.as_u64().or_else(|| x.as_str().and_then(|t| t.parse().ok())))
}
fn tag<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    let t = v.get("tags")?.as_object()?;
    t.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).and_then(|(_, x)| x.as_str())
}
fn disposition(v: &Value, k: &str) -> bool {
    v.get("disposition").and_then(|d| d.get(k)).and_then(Value::as_i64).unwrap_or(0) != 0
}

pub fn detect_hdr(stream: &Value) -> (Vec<HdrFormat>, Option<DvInfo>) {
    let mut out = vec![];
    let mut dv = None;
    let transfer = s(stream, "color_transfer").unwrap_or("");
    let primaries = s(stream, "color_primaries").unwrap_or("");
    let mut has_mastering = false;
    let mut has_plus = false;
    if let Some(list) = stream.get("side_data_list").and_then(Value::as_array) {
        for sd in list {
            match s(sd, "side_data_type").unwrap_or("") {
                "DOVI configuration record" => {
                    dv = Some(DvInfo {
                        profile: u(sd, "dv_profile").unwrap_or(0) as u8,
                        level: u(sd, "dv_level").unwrap_or(0) as u8,
                        rpu: u(sd, "rpu_present_flag").unwrap_or(0) == 1,
                        el: u(sd, "el_present_flag").unwrap_or(0) == 1,
                        bl_compat: u(sd, "dv_bl_signal_compatibility_id").unwrap_or(0) as u8,
                    });
                }
                "Mastering display metadata" | "Content light level metadata" => has_mastering = true,
                t if t.contains("HDR10+") || t.contains("SMPTE2094-40") => has_plus = true,
                _ => {}
            }
        }
    }
    if let Some(d) = &dv {
        out.push(HdrFormat::DolbyVision);
        match d.bl_compat { 1 | 6 => out.push(HdrFormat::Hdr10), 4 => out.push(HdrFormat::Hlg), _ => {} }
    }
    if has_plus { out.push(HdrFormat::Hdr10Plus); }
    match transfer {
        "smpte2084" => if !out.contains(&HdrFormat::Hdr10) { out.push(HdrFormat::Hdr10) },
        "arib-std-b67" => if !out.contains(&HdrFormat::Hlg) { out.push(HdrFormat::Hlg) },
        _ if has_mastering && primaries == "bt2020" => out.push(HdrFormat::Hdr10),
        _ => {}
    }
    if out.is_empty() { out.push(HdrFormat::Sdr); }
    (out, dv)
}

fn video_codec(n: &str) -> VideoCodec {
    match n { "h264" | "avc" => VideoCodec::H264, "hevc" | "h265" => VideoCodec::Hevc, "av1" => VideoCodec::Av1, "vp9" => VideoCodec::Vp9,
        "vp8" => VideoCodec::Vp8, "mpeg2video" => VideoCodec::Mpeg2, "mpeg4" => VideoCodec::Mpeg4, "vc1" | "wmv3" => VideoCodec::Vc1, _ => VideoCodec::Unknown }
}
fn audio_codec(n: &str, profile: &str) -> AudioCodec {
    match n {
        "aac" => AudioCodec::Aac, "mp3" => AudioCodec::Mp3, "ac3" => AudioCodec::Ac3, "eac3" => AudioCodec::Eac3, "ac4" => AudioCodec::Ac4,
        "truehd" | "mlp" => AudioCodec::TrueHd, "flac" => AudioCodec::Flac, "alac" => AudioCodec::Alac, "opus" => AudioCodec::Opus, "vorbis" => AudioCodec::Vorbis,
        "dts" => if profile.contains("DTS:X") { AudioCodec::DtsX } else if profile.contains("HD MA") { AudioCodec::DtsHdMa } else { AudioCodec::Dts },
        n if n.starts_with("pcm_") => AudioCodec::Pcm,
        _ => AudioCodec::Unknown,
    }
}
fn sub_format(n: &str) -> SubFormat {
    match n { "ass" | "ssa" => SubFormat::Ass, "subrip" | "srt" => SubFormat::Srt, "webvtt" => SubFormat::WebVtt, "ttml" => SubFormat::Ttml,
        "hdmv_pgs_subtitle" => SubFormat::Pgs, "dvd_subtitle" => SubFormat::VobSub, "dvb_subtitle" => SubFormat::Dvb, "eia_608" => SubFormat::Cea608, _ => SubFormat::Unknown }
}
fn container(fmt: &str) -> Container {
    for p in fmt.split(',') {
        match p { "matroska" => return Container::Mkv, "webm" => return Container::Webm, "mp4" | "m4v" => return Container::Mp4, "mov" => return Container::Mov,
            "mpegts" => return Container::MpegTs, "avi" => return Container::Avi, "hls" => return Container::FmP4Hls, "ogg" => return Container::Ogg, "flac" => return Container::Flac, "mp3" => return Container::Mp3, _ => {} }
    }
    Container::Unknown
}

/// Reads ffprobe-shaped JSON, the shape the server scanner already produces (SRV spikes).
pub fn from_probe(v: &Value) -> Result<MediaFacts, String> {
    let fmt = v.get("format").ok_or("no format")?;
    let mut m = MediaFacts {
        container: container(s(fmt, "format_name").unwrap_or("")),
        duration_ms: s(fmt, "duration").and_then(|d| d.parse::<f64>().ok()).map(|d| (d * 1000.0) as u64).unwrap_or(0),
        bitrate: u(fmt, "bit_rate").unwrap_or(0), size: u(fmt, "size").unwrap_or(0),
        video: vec![], audio: vec![], subs: vec![],
        chapters: v.get("chapters").and_then(Value::as_array).map(|c| c.len() as u32).unwrap_or(0), faststart: None,
    };
    for st in v.get("streams").and_then(Value::as_array).ok_or("no streams")? {
        let index = u(st, "index").unwrap_or(0) as u32;
        let name = s(st, "codec_name").unwrap_or("");
        let profile = s(st, "profile").unwrap_or("");
        match s(st, "codec_type").unwrap_or("") {
            "video" => {
                if disposition(st, "attached_pic") { continue; }
                let (hdr, dv) = detect_hdr(st);
                let pix = s(st, "pix_fmt").unwrap_or("");
                let bit_depth = if pix.contains("12") { 12 } else if pix.contains("10") { 10 } else { 8 };
                let raw_level = st.get("level").and_then(Value::as_i64).unwrap_or(0) as f32;
                let codec = video_codec(name);
                let level = match codec { VideoCodec::Hevc => Some(raw_level / 30.0), VideoCodec::H264 => Some(raw_level / 10.0), _ if raw_level > 0.0 => Some(raw_level), _ => None };
                m.video.push(VideoStream {
                    index, codec, profile: if profile.is_empty() { None } else { Some(profile.into()) }, level,
                    width: u(st, "width").unwrap_or(0) as u32, height: u(st, "height").unwrap_or(0) as u32, bit_depth,
                    frame_rate: parse_rate(s(st, "r_frame_rate").unwrap_or("0/1")),
                    interlaced: !matches!(s(st, "field_order").unwrap_or("progressive"), "progressive" | "unknown"),
                    hdr, dv, bitrate: u(st, "bit_rate"),
                });
            }
            "audio" => {
                let title = tag(st, "title").map(str::to_owned);
                let t = title.as_deref().unwrap_or("").to_ascii_lowercase();
                m.audio.push(AudioStream {
                    index, codec: audio_codec(name, profile), channels: u(st, "channels").unwrap_or(2) as u8,
                    language: tag(st, "language").map(str::to_owned),
                    objects: profile.contains("Atmos") || t.contains("atmos") || profile.contains("DTS:X"),
                    default: disposition(st, "default"),
                    commentary: disposition(st, "comment") || t.contains("commentary"),
                    descriptive: disposition(st, "visual_impaired") || t.contains("descriptive"),
                    title, bitrate: u(st, "bit_rate"),
                });
            }
            "subtitle" => m.subs.push(SubStream {
                index, format: sub_format(name), language: tag(st, "language").map(str::to_owned), title: tag(st, "title").map(str::to_owned),
                forced: disposition(st, "forced"), default: disposition(st, "default"), hearing_impaired: disposition(st, "hearing_impaired"), external: false,
            }),
            _ => {}
        }
    }
    Ok(m)
}

// ---- container sniffing on raw bytes ----
fn be32(b: &[u8], i: usize) -> Option<u32> { Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?)) }

#[derive(Debug, Default, Clone, Serialize)]
pub struct Sniff { pub container: Option<Container>, pub brands: Vec<String>, pub boxes: Vec<String>, pub mkv_tracks: u32, pub moov_before_mdat: Option<bool> }

pub fn sniff(b: &[u8]) -> Sniff {
    let mut out = Sniff::default();
    if b.len() >= 4 && b[..4] == [0x1a, 0x45, 0xdf, 0xa3] { sniff_ebml(b, &mut out); return out; }
    if b.len() >= 188 && b[0] == 0x47 && b.get(188) == Some(&0x47) { out.container = Some(Container::MpegTs); return out; }
    if b.get(4..8) == Some(b"ftyp") { sniff_mp4(b, &mut out, 0, b.len(), 0); }
    out
}
fn sniff_mp4(b: &[u8], o: &mut Sniff, start: usize, end: usize, depth: u8) {
    let mut p = start;
    while p + 8 <= end && depth < 6 {
        let Some(sz) = be32(b, p) else { return };
        let mut size = sz as u64;
        let name = String::from_utf8_lossy(&b[p + 4..p + 8]).into_owned();
        let mut hdr = 8;
        if size == 1 { let Some(hi) = be32(b, p + 8) else { return }; let Some(lo) = be32(b, p + 12) else { return }; size = ((hi as u64) << 32) | lo as u64; hdr = 16; }
        if size == 0 { size = (end - p) as u64; }
        if size < hdr as u64 { return; }
        let box_end = (p as u64 + size).min(end as u64) as usize;
        match name.as_str() {
            "ftyp" => {
                o.container = Some(Container::Mp4);
                let mut i = p + hdr;
                while i + 4 <= box_end { o.brands.push(String::from_utf8_lossy(&b[i..i + 4]).into_owned()); i += 4; if i == p + hdr + 4 { i += 4; } }
            }
            "moov" => { if o.moov_before_mdat.is_none() { o.moov_before_mdat = Some(true); } sniff_mp4(b, o, p + hdr, box_end, depth + 1); }
            "mdat" => { if o.moov_before_mdat.is_none() { o.moov_before_mdat = Some(false); } }
            "trak" | "mdia" | "minf" | "stbl" | "moof" | "traf" | "edts" | "udta" => sniff_mp4(b, o, p + hdr, box_end, depth + 1),
            _ => {}
        }
        o.boxes.push(name);
        p = box_end;
    }
}
fn vint(b: &[u8], p: usize, keep_marker: bool) -> Option<(u64, usize)> {
    let first = *b.get(p)?;
    if first == 0 { return None; }
    let len = first.leading_zeros() as usize + 1;
    let mut v = if keep_marker { first as u64 } else { (first as u64) & ((1u64 << (8 - len)) - 1) };
    for i in 1..len { v = (v << 8) | *b.get(p + i)? as u64; }
    Some((v, len))
}
fn sniff_ebml(b: &[u8], o: &mut Sniff) {
    o.container = Some(Container::Mkv);
    fn walk(b: &[u8], mut p: usize, end: usize, o: &mut Sniff, depth: u8) {
        while p < end && depth < 5 {
            let Some((id, il)) = vint(b, p, true) else { return };
            let Some((size, sl)) = vint(b, p + il, false) else { return };
            let body = p + il + sl;
            let unknown = size == (1u64 << (7 * sl)) - 1;
            let stop = if unknown { end } else { (body as u64 + size).min(end as u64) as usize };
            match id {
                0x1A45_DFA3 => walk(b, body, stop, o, depth + 1),
                0x4282 => { if b.get(body..stop) == Some(b"webm") { o.container = Some(Container::Webm); } }
                0x1853_8067 | 0x1654_AE6B => walk(b, body, stop, o, depth + 1),
                0xAE => o.mkv_tracks += 1,
                _ => {}
            }
            p = stop;
        }
    }
    walk(b, 0, b.len(), o, 0);
}
