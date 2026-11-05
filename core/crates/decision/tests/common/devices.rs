//! The device matrix for CORE-046. **None of this was measured on a real device.**
//!
//! Each profile carries one label:
//! - `documented`: each fact comes from a named section of research/surfaces/, read on 2026-11-04.
//!   Facts there are `Provenance::ModelTable`. Those sections often say "verify", so this means
//!   "written down somewhere", not "true". Facts the document doesn't settle use
//!   `Provenance::Default`, and `assumed_facts` counts them.
//! - `assumed`: made up by us to test a shape, such as "a stick with an SDR screen".
//!
//! The engines themselves are plans. `native-pipeline` and `inproc-remux` are unbuilt spikes.

use core_capabilities::*;
use core_mediainfo::{AudioCodec as A, Container as C, Rational, SubFormat as S, VideoCodec as V};

#[derive(Debug)]
pub struct Profile {
    pub id: &'static str,
    pub label: &'static str,
    pub source: &'static str,
    pub caps: DeviceCaps,
}

const DOC: Provenance = Provenance::ModelTable;
const GUESS: Provenance = Provenance::Default;

fn yes<T>(v: T) -> Fact<T> {
    Fact::new(v, Tri::Yes, DOC)
}
fn maybe<T>(v: T) -> Fact<T> {
    Fact::new(v, Tri::Unknown, DOC)
}
/// Our own working guess, with no document behind it.
fn guess<T>(v: T) -> Fact<T> {
    Fact::new(v, Tri::Yes, GUESS)
}
/// Nobody has tried this. Unverified, whether or not a document mentions it. Our own working guess.
fn untried_bool() -> Fact<bool> {
    Fact::new(true, Tri::Unknown, GUESS)
}
/// A document says this much is likely and says "verify", or implies it without testing.
fn doc_unverified_bool() -> Fact<bool> {
    Fact::new(true, Tri::Unknown, DOC)
}
fn no_bool() -> Fact<bool> {
    Fact::new(false, Tri::No, DOC)
}
fn yes_bool() -> Fact<bool> {
    Fact::new(true, Tri::Yes, DOC)
}

pub fn video_fact(codec: V, depth: u8, w: u32, h: u32, fps: u32) -> VideoDecodeFact {
    VideoDecodeFact {
        codec,
        max_bit_depth: depth,
        max_width: w,
        max_height: h,
        max_fps: fps,
        max_level: None,
        path: DecodePath::Hardware,
        state: Tri::Yes,
        source: DOC,
    }
}

fn containers(list: &[C]) -> Vec<Fact<C>> {
    list.iter().map(|c| yes(*c)).collect()
}
fn hdr(list: &[HdrFormat]) -> Vec<Fact<HdrFormat>> {
    list.iter().map(|c| yes(*c)).collect()
}
fn dvp(list: &[DvProfileCap]) -> Vec<Fact<DvProfileCap>> {
    list.iter().map(|c| yes(*c)).collect()
}
fn dec(list: &[A]) -> Vec<Fact<A>> {
    list.iter().map(|c| yes(*c)).collect()
}
fn subs(list: &[S]) -> Vec<Fact<S>> {
    list.iter().map(|c| yes(*c)).collect()
}
fn pass(list: &[Bitstream]) -> Vec<Fact<Bitstream>> {
    list.iter().map(|c| yes(*c)).collect()
}

fn engine(name: &str) -> EngineCaps {
    EngineCaps {
        engine: name.to_owned(),
        containers: vec![],
        matroska_stream: MatroskaStreamCaps::not_claimed(),
        refused_pairs: vec![],
        video: vec![],
        hdr_decode: vec![],
        dv_profiles: vec![],
        dv_containers: vec![],
        can_signal_dv: no_bool(),
        client_tone_map: vec![],
        client_hlg_to_pq: Fact::not_claimed(),
        client_primaries_to_709: Fact::not_claimed(),
        audio_decode: vec![],
        can_emit_mat: no_bool(),
        subtitle_render: vec![],
        max_bitrate_kbps: None,
    }
}

const R24: Rational = Rational::new(24000, 1001);
const R24I: Rational = Rational::new(24, 1);
const R25: Rational = Rational::new(25, 1);
const R30: Rational = Rational::new(30000, 1001);
const R50: Rational = Rational::new(50, 1);
const R59: Rational = Rational::new(60000, 1001);
const R60: Rational = Rational::new(60, 1);
const R119: Rational = Rational::new(120000, 1001);

fn mode(w: u32, h: u32, refresh: Rational) -> DisplayMode {
    DisplayMode {
        width: w,
        height: h,
        refresh,
        dynamic_range: DynamicRange::Sdr,
    }
}

fn tv_screen(accepted: &[HdrFormat], switching: SwitchPolicy) -> DisplayCapsReport {
    let modes = [R24, R24I, R25, R30, R50, R59, R60, R119]
        .map(|r| mode(3840, 2160, r))
        .to_vec();
    DisplayCapsReport {
        hdr_accepted: hdr(accepted),
        // Every profile, until device check D1 has passed on that platform. No document in
        // research/surfaces/ settles this, and the colour spike ran on no real screen.
        converts_hdr_for_sdr: Fact::not_checked(),
        current: mode(3840, 2160, R60),
        modes,
        switching,
        peak_nits: None,
        source: DisplaySource::HdmiEdid,
    }
}

fn audio_out(route: AudioRoute, passthrough: Vec<Fact<Bitstream>>, pcm: u8) -> AudioOutputReport {
    AudioOutputReport {
        route,
        passthrough,
        pcm_max_channels: yes(pcm),
        spatial: no_bool(),
        mat_available: no_bool(),
        latency_ms: None,
    }
}

fn caps(
    surface: &str,
    class: DeviceClass,
    engines: Vec<EngineCaps>,
    display: DisplayCapsReport,
    audio_out: AudioOutputReport,
) -> DeviceCaps {
    DeviceCaps {
        schema_version: CAPS_SCHEMA_VERSION,
        surface: surface.to_owned(),
        device_class: class,
        model: DeviceModel::default(),
        engines,
        display,
        audio_out,
        quirks_applied: vec![],
        probed_at_ms: 0,
        caps_version: 1,
    }
}

const K4: (u32, u32) = (3840, 2160);

fn apple_tv_video(e: &mut EngineCaps) {
    e.video = vec![
        video_fact(V::H264, 8, K4.0, K4.1, 60),
        video_fact(V::Hevc, 10, K4.0, K4.1, 60),
        video_fact(V::Vp9, 10, K4.0, K4.1, 60),
    ];
    e.hdr_decode = hdr(&[
        HdrFormat::Hdr10,
        HdrFormat::Hlg,
        HdrFormat::Hdr10Plus,
        HdrFormat::DolbyVision,
    ]);
    e.dv_profiles = dvp(&[DvProfileCap::P5, DvProfileCap::P8_1, DvProfileCap::P8_4]);
    e.can_signal_dv = yes_bool();
}

/// research/surfaces/apple.md 3.3, 3rd-generation hardware. Engines per core/02 section 5.2.
fn apple_tv() -> DeviceCaps {
    let native_audio = [A::Aac, A::Ac3, A::Eac3, A::Flac, A::Alac, A::Mp3, A::Pcm];
    let mut avplayer = engine("avplayer");
    apple_tv_video(&mut avplayer);
    avplayer.containers = containers(&[C::Mp4, C::FragmentedMp4Hls]);
    avplayer.audio_decode = dec(&native_audio);
    avplayer.can_emit_mat = yes_bool();
    avplayer.subtitle_render = subs(&[S::WebVtt, S::Cea608]);

    // Spike APL-132, unbuilt: the same stack, reading MKV.
    let mut inproc = engine("inproc-remux");
    apple_tv_video(&mut inproc);
    inproc.containers = vec![guess(C::Matroska), guess(C::Mp4)];
    inproc.audio_decode = dec(&native_audio);
    inproc.can_emit_mat = yes_bool();
    inproc.subtitle_render = subs(&[
        S::WebVtt,
        S::Cea608,
        S::Srt,
        S::Ass,
        S::MovText,
        S::Pgs,
        S::VobSub,
        S::Dvb,
    ]);

    // FFmpeg demux, compressed samples to the display layer. TrueHD and DTS decode here.
    let mut native = engine("native-pipeline");
    apple_tv_video(&mut native);
    native.containers = vec![guess(C::Matroska), guess(C::Mp4), guess(C::MpegTs)];
    native.dv_containers = vec![C::Matroska, C::Mp4];
    native.audio_decode = dec(&[
        A::Aac,
        A::Ac3,
        A::Eac3,
        A::Flac,
        A::Alac,
        A::Mp3,
        A::Pcm,
        A::TrueHd,
        A::Dts,
        A::DtsHdHra,
        A::DtsHdMa,
        A::Opus,
        A::Vorbis,
    ]);
    native.can_emit_mat = maybe(false); // "unconfirmed": APL-001.
    native.subtitle_render = subs(&[
        S::WebVtt,
        S::Cea608,
        S::Srt,
        S::Ass,
        S::MovText,
        S::Pgs,
        S::VobSub,
        S::Dvb,
    ]);

    // VC-1 and MPEG-2: mpv, SDR only (core/02 section 5.2).
    let mut mpv = engine("mpv");
    mpv.containers = vec![
        guess(C::Matroska),
        guess(C::Mp4),
        guess(C::MpegTs),
        guess(C::WebM),
    ];
    mpv.video = vec![
        video_fact(V::Mpeg2, 8, 1920, 1080, 60),
        video_fact(V::Vc1, 8, 1920, 1080, 60),
        video_fact(V::H264, 10, K4.0, K4.1, 60),
    ];
    mpv.audio_decode = native.audio_decode.clone();
    mpv.subtitle_render = native.subtitle_render.clone();

    let mut out = audio_out(AudioRoute::HdmiDirect, vec![], 8);
    out.mat_available = yes_bool();
    let screen = tv_screen(
        &[HdrFormat::Hdr10, HdrFormat::Hlg, HdrFormat::DolbyVision],
        SwitchPolicy::Allowed,
    );
    caps(
        "tvos",
        DeviceClass::App,
        vec![avplayer, inproc, native, mpv],
        screen,
        out,
    )
}

fn media3_on_android_tv(av1: bool) -> EngineCaps {
    let mut e = engine("media3");
    e.containers = containers(&[C::Matroska, C::WebM, C::Mp4, C::MpegTs, C::FragmentedMp4Hls]);
    e.video = vec![
        video_fact(V::H264, 8, K4.0, K4.1, 60),
        video_fact(V::Hevc, 10, K4.0, K4.1, 60),
        video_fact(V::Vp9, 10, K4.0, K4.1, 60),
    ];
    if av1 {
        e.video.push(video_fact(V::Av1, 10, K4.0, K4.1, 60));
    }
    e.hdr_decode = hdr(&[HdrFormat::Hdr10, HdrFormat::Hlg, HdrFormat::DolbyVision]);
    e.dv_profiles = dvp(&[DvProfileCap::P5, DvProfileCap::P8_1, DvProfileCap::P8_4]);
    e.can_signal_dv = yes_bool();
    // Nothing in google-amazon.md 3.3 covers a live Matroska stream, so nobody has tried `reads`.
    // Its "P5 and P8" and core/02 3.2's "MKV HEVC DV 8.1 on Shield" imply `dolby_vision`, and the
    // "(verify per lab device)" on TrueHD passthrough plus the spike's "TrueHD in fMP4 reads as 2
    // channels" leave `truehd` open. None of it ran on a device.
    e.matroska_stream = MatroskaStreamCaps {
        reads: untried_bool(),
        dolby_vision: doc_unverified_bool(),
        truehd: doc_unverified_bool(),
    };
    e.audio_decode = dec(&[
        A::Aac,
        A::Ac3,
        A::Eac3,
        A::Flac,
        A::Opus,
        A::Mp3,
        A::Pcm,
        A::Vorbis,
    ]);
    // The plan's libass and playback-subtitles renderers, for both engines.
    e.subtitle_render = vec![
        yes(S::Srt),
        yes(S::WebVtt),
        yes(S::Ttml),
        yes(S::Pgs),
        guess(S::Ass),
        guess(S::VobSub),
        guess(S::Dvb),
        guess(S::MovText),
    ];
    e
}

fn mpv_on_android() -> EngineCaps {
    let mut e = engine("mpv");
    e.containers = vec![
        guess(C::Matroska),
        guess(C::WebM),
        guess(C::Mp4),
        guess(C::MpegTs),
    ];
    e.video = vec![
        video_fact(V::H264, 10, 1920, 1080, 60),
        video_fact(V::Hevc, 10, 1920, 1080, 60),
        video_fact(V::Mpeg2, 8, 1920, 1080, 60),
        video_fact(V::Vc1, 8, 1920, 1080, 60),
    ];
    e.audio_decode = dec(&[
        A::Aac,
        A::Ac3,
        A::Eac3,
        A::Flac,
        A::Opus,
        A::Mp3,
        A::Pcm,
        A::Vorbis,
        A::TrueHd,
        A::Dts,
        A::DtsHdHra,
        A::DtsHdMa,
        A::Alac,
    ]);
    e.subtitle_render = subs(&[
        S::Srt,
        S::WebVtt,
        S::Ass,
        S::Pgs,
        S::VobSub,
        S::Dvb,
        S::MovText,
    ]);
    e
}

/// research/surfaces/google-amazon.md 3.3: Shield is P5 and P8, P7 base layer only, no AV1.
fn shield() -> DeviceCaps {
    let out = audio_out(
        AudioRoute::HdmiDirect,
        pass(&[
            Bitstream::Ac3,
            Bitstream::Eac3,
            Bitstream::Eac3Joc,
            Bitstream::Dts,
            Bitstream::DtsHdMa,
            Bitstream::TrueHd,
        ]),
        8,
    );
    let screen = tv_screen(
        &[HdrFormat::Hdr10, HdrFormat::Hlg, HdrFormat::DolbyVision],
        SwitchPolicy::Allowed,
    );
    caps(
        "android-tv",
        DeviceClass::App,
        vec![media3_on_android_tv(false), mpv_on_android()],
        screen,
        out,
    )
}

/// google-amazon.md 3.3 and 6.3: AV1 yes. Atmos usually arrives as E-AC-3 JOC. TrueHD "verify".
fn google_tv_streamer() -> DeviceCaps {
    let mut p = pass(&[Bitstream::Ac3, Bitstream::Eac3, Bitstream::Eac3Joc]);
    p.push(maybe(Bitstream::TrueHd));
    p.push(maybe(Bitstream::DtsHdMa));
    let out = audio_out(AudioRoute::HdmiEarc, p, 8);
    let screen = tv_screen(
        &[HdrFormat::Hdr10, HdrFormat::Hlg, HdrFormat::DolbyVision],
        SwitchPolicy::Allowed,
    );
    caps(
        "android-tv",
        DeviceClass::App,
        vec![media3_on_android_tv(true), mpv_on_android()],
        screen,
        out,
    )
}

/// google-amazon.md 6.3: Fire OS, MediaTek. Same split as the Streamer.
fn fire_tv_4k_max() -> DeviceCaps {
    let mut device = google_tv_streamer();
    device.surface = "fire-os".to_owned();
    device
}

/// research/surfaces/smart-tv.md 2.3 and section A.3. No app controls passthrough.
fn lg_c_2023() -> DeviceCaps {
    let mut e = engine("html5");
    e.containers = containers(&[C::Matroska, C::Mp4, C::MpegTs, C::FragmentedMp4Hls, C::WebM]);
    e.video = vec![
        video_fact(V::H264, 8, K4.0, K4.1, 60),
        video_fact(V::Hevc, 10, K4.0, K4.1, 60),
        video_fact(V::Vp9, 10, K4.0, K4.1, 60),
        video_fact(V::Av1, 10, K4.0, K4.1, 60),
    ];
    e.hdr_decode = hdr(&[HdrFormat::Hdr10, HdrFormat::Hlg, HdrFormat::DolbyVision]);
    e.dv_profiles = dvp(&[DvProfileCap::P5, DvProfileCap::P8_1, DvProfileCap::P8_4]);
    e.can_signal_dv = yes_bool();
    e.audio_decode = vec![
        yes(A::Aac),
        yes(A::Ac3),
        yes(A::Eac3),
        yes(A::Flac),
        yes(A::Mp3),
        maybe(A::Dts),
    ];
    // WebVTT is native. "Everything else ours": JASSUB and canvas, which may be slow.
    e.subtitle_render = vec![yes(S::WebVtt), guess(S::Ass), guess(S::Pgs)];
    let screen = tv_screen(
        &[HdrFormat::Hdr10, HdrFormat::Hlg, HdrFormat::DolbyVision],
        SwitchPolicy::None,
    );
    let p = vec![
        maybe(Bitstream::Ac3),
        maybe(Bitstream::Eac3),
        maybe(Bitstream::Eac3Joc),
        maybe(Bitstream::Dts),
    ];
    caps(
        "webos",
        DeviceClass::App,
        vec![e],
        screen,
        audio_out(AudioRoute::HdmiEarc, p, 6),
    )
}

/// smart-tv.md 1.3 and A.3: no DV, no DTS, HDR10+ yes, AVPlay for 4K.
fn samsung_2025() -> DeviceCaps {
    let mut avplay = engine("avplay");
    avplay.containers = containers(&[C::Matroska, C::Mp4, C::MpegTs, C::FragmentedMp4Hls]);
    avplay.video = vec![
        video_fact(V::H264, 8, K4.0, K4.1, 60),
        video_fact(V::Hevc, 10, K4.0, K4.1, 120),
        video_fact(V::Vp9, 10, K4.0, K4.1, 60),
        video_fact(V::Av1, 10, K4.0, K4.1, 120),
    ];
    avplay.hdr_decode = hdr(&[HdrFormat::Hdr10, HdrFormat::Hlg, HdrFormat::Hdr10Plus]);
    avplay.audio_decode = dec(&[
        A::Aac,
        A::Ac3,
        A::Eac3,
        A::Flac,
        A::Alac,
        A::Opus,
        A::Vorbis,
        A::Mp3,
    ]);
    avplay.subtitle_render = vec![
        yes(S::WebVtt),
        yes(S::Ttml),
        yes(S::Srt),
        guess(S::Ass),
        guess(S::Pgs),
    ];
    let mut html5 = avplay.clone();
    html5.engine = "html5".to_owned();
    html5.containers = containers(&[C::Mp4, C::FragmentedMp4Hls, C::WebM]);
    html5.video[0] = video_fact(V::H264, 8, 1920, 1080, 60);
    let screen = tv_screen(
        &[HdrFormat::Hdr10, HdrFormat::Hlg, HdrFormat::Hdr10Plus],
        SwitchPolicy::None,
    );
    let p = vec![
        maybe(Bitstream::Ac3),
        maybe(Bitstream::Eac3),
        maybe(Bitstream::Eac3Joc),
    ];
    caps(
        "tizen",
        DeviceClass::App,
        vec![avplay, html5],
        screen,
        audio_out(AudioRoute::HdmiEarc, p, 6),
    )
}

/// google-amazon.md 7.3: no DV anywhere, no TrueHD, DTS-HD by HDMI passthrough only.
fn vega() -> DeviceCaps {
    let mut url = engine("vega-url");
    url.containers = containers(&[C::Matroska, C::WebM, C::Mp4, C::MpegTs]);
    url.video = vec![
        video_fact(V::H264, 8, K4.0, K4.1, 60),
        video_fact(V::Hevc, 10, K4.0, K4.1, 60),
        video_fact(V::Vp9, 10, K4.0, K4.1, 60),
        video_fact(V::Av1, 10, K4.0, K4.1, 60),
        video_fact(V::Mpeg2, 8, 1920, 1080, 60),
    ];
    url.max_bitrate_kbps = Some(yes(35_000));
    url.hdr_decode = hdr(&[HdrFormat::Hdr10, HdrFormat::Hdr10Plus, HdrFormat::Hlg]);
    url.audio_decode = dec(&[
        A::Aac,
        A::Mp3,
        A::Opus,
        A::Flac,
        A::Vorbis,
        A::Pcm,
        A::Ac3,
        A::Eac3,
        A::Dts,
    ]);
    url.subtitle_render = vec![guess(S::WebVtt), guess(S::Ttml)];
    let mut mse = url.clone();
    mse.engine = "vega-mse".to_owned();
    mse.containers = containers(&[C::FragmentedMp4Hls, C::MpegTs]);
    let screen = tv_screen(
        &[HdrFormat::Hdr10, HdrFormat::Hlg, HdrFormat::Hdr10Plus],
        SwitchPolicy::None,
    );
    let p = vec![
        yes(Bitstream::DtsHdMa),
        maybe(Bitstream::Eac3),
        maybe(Bitstream::Eac3Joc),
    ];
    caps(
        "vega-os",
        DeviceClass::App,
        vec![url, mse],
        screen,
        audio_out(AudioRoute::HdmiEarc, p, 6),
    )
}

/// google-amazon.md 4.3: Chromecast with Google TV. "not listed (verify)" for HDR, so Unknown.
fn chromecast() -> DeviceCaps {
    let mut e = engine("cast");
    e.containers = containers(&[C::Mp4, C::WebM, C::MpegTs, C::FragmentedMp4Hls]);
    e.video = vec![
        video_fact(V::H264, 8, 1920, 1080, 60),
        video_fact(V::Hevc, 10, K4.0, K4.1, 60),
        video_fact(V::Vp9, 10, K4.0, K4.1, 60),
    ];
    e.hdr_decode = vec![maybe(HdrFormat::Hdr10), maybe(HdrFormat::Hlg)];
    e.dv_profiles = vec![maybe(DvProfileCap::P5)];
    e.audio_decode = vec![
        yes(A::Aac),
        yes(A::Opus),
        guess(A::Flac),
        guess(A::Mp3),
        yes(A::Ac3),
        yes(A::Eac3),
    ];
    e.subtitle_render = subs(&[S::WebVtt, S::Ttml, S::Cea608]);
    let mut screen = tv_screen(&[], SwitchPolicy::None);
    screen.hdr_accepted = vec![
        maybe(HdrFormat::Hdr10),
        maybe(HdrFormat::Hlg),
        maybe(HdrFormat::DolbyVision),
    ];
    let p = pass(&[Bitstream::Ac3, Bitstream::Eac3]);
    caps(
        "cast",
        DeviceClass::CastReceiver,
        vec![e],
        screen,
        audio_out(AudioRoute::CastReceiver, p, 6),
    )
}

/// core/02 2.4 and apple.md 7.1: URL hand-off to an Apple TV, HLS only.
fn airplay() -> DeviceCaps {
    let mut device = apple_tv();
    device.surface = "airplay".to_owned();
    device.device_class = DeviceClass::AirPlayReceiver;
    device.engines.truncate(1);
    device.engines[0]
        .containers
        .retain(|f| f.value == C::FragmentedMp4Hls);
    device.engines[0].subtitle_render = subs(&[S::WebVtt]);
    device
}

/// desktop-console-web-server.md 8.3: Chrome on Windows with HDR off, its default.
fn chrome_windows() -> DeviceCaps {
    let mut e = engine("mse");
    e.containers = containers(&[C::Mp4, C::WebM, C::FragmentedMp4Hls]);
    e.video = vec![
        video_fact(V::H264, 8, K4.0, K4.1, 60),
        video_fact(V::Vp9, 10, K4.0, K4.1, 60),
        video_fact(V::Av1, 10, K4.0, K4.1, 60),
        video_fact(V::Hevc, 10, K4.0, K4.1, 60),
    ];
    e.hdr_decode = hdr(&[HdrFormat::Hdr10, HdrFormat::Hlg]);
    e.audio_decode = dec(&[A::Aac, A::Flac, A::Opus, A::Mp3, A::Vorbis]);
    e.subtitle_render = vec![yes(S::WebVtt), guess(S::Ass), guess(S::Pgs)];
    let mut screen = tv_screen(&[], SwitchPolicy::None);
    screen.source = DisplaySource::OsReported;
    caps(
        "web",
        DeviceClass::App,
        vec![e],
        screen,
        audio_out(AudioRoute::Speaker, vec![], 2),
    )
}

/// desktop-console-web-server.md 8.3 and apple.md 1.3: Safari on iPhone, HLS.
fn safari_iphone() -> DeviceCaps {
    let mut e = engine("native-hls");
    e.containers = containers(&[C::Mp4, C::FragmentedMp4Hls]);
    e.video = vec![
        video_fact(V::H264, 8, K4.0, K4.1, 60),
        video_fact(V::Hevc, 10, K4.0, K4.1, 60),
        video_fact(V::Vp9, 10, K4.0, K4.1, 60),
    ];
    e.hdr_decode = hdr(&[HdrFormat::Hdr10, HdrFormat::Hlg, HdrFormat::DolbyVision]);
    e.dv_profiles = dvp(&[DvProfileCap::P5, DvProfileCap::P8_1, DvProfileCap::P8_4]);
    e.dv_containers = vec![C::FragmentedMp4Hls];
    e.can_signal_dv = yes_bool();
    e.audio_decode = dec(&[A::Aac, A::Ac3, A::Eac3, A::Flac, A::Alac, A::Mp3, A::Opus]);
    e.can_emit_mat = no_bool();
    e.subtitle_render = subs(&[S::WebVtt, S::Cea608]);
    let mut screen = tv_screen(
        &[HdrFormat::Hdr10, HdrFormat::Hlg, HdrFormat::DolbyVision],
        SwitchPolicy::None,
    );
    screen.source = DisplaySource::BuiltInPanel;
    let mut out = audio_out(AudioRoute::Speaker, vec![], 2);
    out.spatial = yes_bool();
    caps("web", DeviceClass::App, vec![e], screen, out)
}

/// apple.md 1.3: the iPhone app. TrueHD and DTS through FFmpeg in mpv.
fn iphone_app() -> DeviceCaps {
    let mut device = apple_tv();
    device.surface = "ios".to_owned();
    device.engines.retain(|e| e.engine != "inproc-remux");
    for e in &mut device.engines {
        e.can_emit_mat = no_bool();
    }
    device.display.switching = SwitchPolicy::None;
    device.display.source = DisplaySource::BuiltInPanel;
    device.audio_out = audio_out(AudioRoute::Speaker, vec![], 2);
    device.audio_out.spatial = yes_bool();
    device
}

/// google-amazon.md 1.3: a mid-range phone. HDR10 and HLG common, no DV licence, no AV1 hardware.
fn android_phone() -> DeviceCaps {
    let mut media3 = media3_on_android_tv(false);
    media3.hdr_decode = hdr(&[HdrFormat::Hdr10, HdrFormat::Hlg]);
    media3.dv_profiles = vec![];
    media3.can_signal_dv = no_bool();
    let mut screen = tv_screen(
        &[HdrFormat::Hdr10, HdrFormat::Hlg],
        SwitchPolicy::SeamlessOnly,
    );
    screen.source = DisplaySource::BuiltInPanel;
    caps(
        "android-mobile",
        DeviceClass::App,
        vec![media3, mpv_on_android()],
        screen,
        audio_out(AudioRoute::Speaker, vec![], 2),
    )
}

/// desktop-console-web-server.md 1.3: mpv with WASAPI to a receiver. "No general PC path outputs
/// Dolby Vision to a TV." The screen here has HDR off, Windows' default. libplacebo's tone mapping
/// of P5 is our assumption.
fn windows_mpv() -> DeviceCaps {
    let mut e = engine("mpv");
    e.containers = containers(&[C::Matroska, C::WebM, C::Mp4, C::MpegTs, C::Other]);
    e.video = vec![
        video_fact(V::H264, 10, 7680, 4320, 120),
        video_fact(V::Hevc, 12, 7680, 4320, 120),
        video_fact(V::Vp9, 10, 7680, 4320, 120),
        video_fact(V::Av1, 10, 7680, 4320, 120),
        video_fact(V::Mpeg2, 8, 7680, 4320, 60),
        video_fact(V::Vc1, 8, 7680, 4320, 60),
        video_fact(V::Mpeg4, 8, 7680, 4320, 60),
    ];
    e.hdr_decode = hdr(&[HdrFormat::Hdr10, HdrFormat::Hlg]);
    e.client_tone_map = vec![
        yes(ToneMapSource::Hdr10),
        yes(ToneMapSource::Hlg),
        guess(ToneMapSource::DvP5),
    ];
    e.audio_decode = dec(&[
        A::Aac,
        A::Ac3,
        A::Eac3,
        A::Flac,
        A::Opus,
        A::Vorbis,
        A::Mp3,
        A::Pcm,
        A::Alac,
        A::TrueHd,
        A::Dts,
        A::DtsHdHra,
        A::DtsHdMa,
    ]);
    e.subtitle_render = subs(&[
        S::Srt,
        S::WebVtt,
        S::Ass,
        S::Pgs,
        S::VobSub,
        S::Dvb,
        S::MovText,
        S::Ttml,
    ]);
    let screen = tv_screen(&[], SwitchPolicy::Allowed);
    let out = audio_out(
        AudioRoute::HdmiDirect,
        pass(&[
            Bitstream::Ac3,
            Bitstream::Eac3,
            Bitstream::Eac3Joc,
            Bitstream::Dts,
            Bitstream::DtsHdMa,
            Bitstream::TrueHd,
        ]),
        8,
    );
    caps("windows", DeviceClass::App, vec![e], screen, out)
}

/// Assumed: a 4K-decoding stick on an SDR TV, for the "SDR-only device" column of core/02 section
/// 6. It decodes 4K so that this column tests the screen and not the decoder's size limit.
fn sdr_stick() -> DeviceCaps {
    let mut e = engine("media3");
    e.containers = vec![
        guess(C::Matroska),
        guess(C::Mp4),
        guess(C::MpegTs),
        guess(C::FragmentedMp4Hls),
    ];
    e.video = vec![
        video_fact(V::H264, 8, K4.0, K4.1, 60),
        video_fact(V::Hevc, 10, K4.0, K4.1, 60),
    ];
    e.audio_decode = vec![
        guess(A::Aac),
        guess(A::Ac3),
        guess(A::Eac3),
        guess(A::Mp3),
        guess(A::Flac),
    ];
    e.subtitle_render = vec![
        guess(S::Srt),
        guess(S::WebVtt),
        guess(S::Ass),
        guess(S::Pgs),
    ];
    let mut screen = tv_screen(&[], SwitchPolicy::SeamlessOnly);
    screen.current = mode(1920, 1080, R60);
    screen.modes = [R24, R50, R60].map(|r| mode(1920, 1080, r)).to_vec();
    let out = audio_out(AudioRoute::HdmiDirect, vec![guess(Bitstream::Ac3)], 2);
    caps("android-tv", DeviceClass::App, vec![e], screen, out)
}

/// Assumed: nobody can tell anything. The rule 1 stress test.
fn unknown_everything() -> DeviceCaps {
    let mut e = engine("unknown-player");
    e.containers = vec![maybe(C::Matroska), maybe(C::Mp4), yes(C::FragmentedMp4Hls)];
    e.video = vec![
        VideoDecodeFact {
            state: Tri::Unknown,
            ..video_fact(V::H264, 8, K4.0, K4.1, 60)
        },
        VideoDecodeFact {
            state: Tri::Unknown,
            ..video_fact(V::Hevc, 10, K4.0, K4.1, 60)
        },
    ];
    e.hdr_decode = vec![
        maybe(HdrFormat::Hdr10),
        maybe(HdrFormat::Hlg),
        maybe(HdrFormat::DolbyVision),
    ];
    e.dv_profiles = vec![maybe(DvProfileCap::P5), maybe(DvProfileCap::P8_1)];
    e.can_signal_dv = maybe(false);
    e.audio_decode = vec![maybe(A::Aac), maybe(A::Eac3), yes(A::Ac3)];
    e.subtitle_render = vec![maybe(S::WebVtt), maybe(S::Srt), maybe(S::Pgs)];
    let mut screen = tv_screen(&[], SwitchPolicy::None);
    screen.hdr_accepted = vec![
        maybe(HdrFormat::Hdr10),
        maybe(HdrFormat::Hlg),
        maybe(HdrFormat::DolbyVision),
    ];
    let mut out = audio_out(
        AudioRoute::HdmiArc,
        vec![
            maybe(Bitstream::Eac3),
            maybe(Bitstream::TrueHd),
            maybe(Bitstream::Dts),
        ],
        6,
    );
    out.pcm_max_channels = maybe(6);
    caps("unknown", DeviceClass::App, vec![e], screen, out)
}

pub fn matrix() -> Vec<Profile> {
    let p = |id, label, source, caps| Profile {
        id,
        label,
        source,
        caps,
    };
    vec![
        p(
            "apple-tv-4k",
            "documented",
            "apple.md 3.3; core/02 5.2",
            apple_tv(),
        ),
        p(
            "airplay-apple-tv",
            "documented",
            "core/02 2.4; apple.md 7.1",
            airplay(),
        ),
        p("iphone-app", "documented", "apple.md 1.3", iphone_app()),
        p(
            "safari-iphone",
            "documented",
            "desktop-console-web-server.md 8.3",
            safari_iphone(),
        ),
        p("shield", "documented", "google-amazon.md 3.3", shield()),
        p(
            "google-tv-streamer",
            "documented",
            "google-amazon.md 3.3, 4.3",
            google_tv_streamer(),
        ),
        p(
            "fire-tv-4k-max",
            "documented",
            "google-amazon.md 6.3",
            fire_tv_4k_max(),
        ),
        p("vega-fire-tv", "documented", "google-amazon.md 7.3", vega()),
        p(
            "chromecast-gtv",
            "documented",
            "google-amazon.md 4.3; core/02 2.4",
            chromecast(),
        ),
        p(
            "android-phone",
            "documented",
            "google-amazon.md 1.3",
            android_phone(),
        ),
        p(
            "lg-c-2023",
            "documented",
            "smart-tv.md 2.3, A.3",
            lg_c_2023(),
        ),
        p(
            "samsung-2025",
            "documented",
            "smart-tv.md 1.3, A.3",
            samsung_2025(),
        ),
        p(
            "chrome-windows",
            "documented",
            "desktop-console-web-server.md 8.3",
            chrome_windows(),
        ),
        p(
            "windows-mpv",
            "documented",
            "desktop-console-web-server.md 1.3",
            windows_mpv(),
        ),
        p(
            "sdr-android-stick",
            "assumed",
            "none: made up for the SDR column of core/02 6",
            sdr_stick(),
        ),
        p(
            "unknown-everything",
            "assumed",
            "none: made up for core/02 2.2 rule 1",
            unknown_everything(),
        ),
    ]
}

pub fn device(id: &str) -> DeviceCaps {
    matrix()
        .into_iter()
        .find(|p| p.id == id)
        .unwrap_or_else(|| panic!("no device {id}"))
        .caps
}

/// A device from the matrix with something changed. `shield-…` starts from Shield, and so on.
pub fn device_with(id: &str, change: impl FnOnce(&mut DeviceCaps)) -> DeviceCaps {
    let base = matrix()
        .into_iter()
        .filter(|p| id.starts_with(p.id))
        .max_by_key(|p| p.id.len())
        .unwrap_or_else(|| panic!("no device for {id}"));
    let mut caps = base.caps;
    change(&mut caps);
    caps
}

/// How many facts in this profile rest on our own guess.
pub fn assumed_facts(caps: &DeviceCaps) -> usize {
    let guessed = |source: Provenance| usize::from(source == Provenance::Default);
    let mut count = 0;
    for e in &caps.engines {
        let stream = &e.matroska_stream;
        count += [&stream.reads, &stream.dolby_vision, &stream.truehd]
            .iter()
            .filter(|f| f.state != Tri::No)
            .map(|f| guessed(f.source))
            .sum::<usize>();
        count += e
            .containers
            .iter()
            .map(|f| guessed(f.source))
            .sum::<usize>();
        count += e
            .audio_decode
            .iter()
            .map(|f| guessed(f.source))
            .sum::<usize>();
        count += e
            .subtitle_render
            .iter()
            .map(|f| guessed(f.source))
            .sum::<usize>();
        count += e
            .client_tone_map
            .iter()
            .map(|f| guessed(f.source))
            .sum::<usize>();
        count += e.video.iter().map(|f| guessed(f.source)).sum::<usize>();
    }
    count
        + caps
            .audio_out
            .passthrough
            .iter()
            .map(|f| guessed(f.source))
            .sum::<usize>()
}
