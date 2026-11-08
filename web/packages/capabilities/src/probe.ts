// WEB-014: what this browser can play, as a DeviceCaps report for POST /api/v1/playback/sessions.
//
// Sources, combined as engineering/surfaces/web.md section 5 says:
// - MediaCapabilities.decodingInfo() for each codec, size and HDR form. The browser-reach spike found it
//   matched real playback on all 38 clips in Chromium, while canPlayType missed silent audio failures.
// - canPlayType() and MediaSource.isTypeSupported() for containers, and as a weaker fallback.
// - CSS (dynamic-range: high) for the screen.
//
// Rules from core/crates/capabilities: anything not listed means No, and a probe that couldn't tell lists
// Unknown. So a weak or unverifiable "yes" is written as Unknown, never Yes.
import {
  CAPS_SCHEMA_VERSION,
  fact,
  notChecked,
  notClaimed,
  type AudioCodec,
  type Container,
  type DeviceCaps,
  type DisplayCapsReport,
  type DvProfileCap,
  type EngineCaps,
  type Fact,
  type HdrFormat,
  type Rational,
  type Tri,
  type VideoCodec,
  type VideoDecodeFact,
} from './caps';

type CanPlay = '' | 'maybe' | 'probably';

/** Everything the probe asks of the browser, so tests can stand in for it. */
export interface ProbeEnv {
  canPlayType(type: string): CanPlay;
  /** `MediaSource.isTypeSupported`, or `ManagedMediaSource`'s. Absent with no MSE. */
  isTypeSupported?: ((type: string) => boolean) | undefined;
  decodingInfo?: ((config: MediaDecodingConfiguration) => Promise<MediaCapabilitiesDecodingInfo>) | undefined;
  matchMedia?: ((query: string) => { matches: boolean }) | undefined;
  /** CSS pixels and the device pixel ratio. */
  screen?: { width: number; height: number; devicePixelRatio: number } | undefined;
  /** Measured screen refresh in Hz, if known. */
  refreshHz?: number | undefined;
  /** `AudioContext.destination.maxChannelCount`. */
  maxChannelCount?: number | undefined;
  /** `AudioContext.outputLatency`, in milliseconds. */
  outputLatencyMs?: number | undefined;
  /** Put native HLS before hls.js. True in Safari, which plays Dolby Vision and AirPlay only that way. */
  preferNativeHls?: boolean | undefined;
  now(): number;
}

export interface ProbeOptions {
  /** Goes up whenever a re-probe changes something. */
  capsVersion?: number;
}

/** The two browser engines, named as in core/crates/decision's test devices. */
export const ENGINE_MSE = 'mse';
export const ENGINE_NATIVE_HLS = 'native-hls';
/** The plain element with a file URL, for a browser with neither MSE nor native HLS. */
export const ENGINE_HTML5 = 'html5';

type Kind = 'file' | 'media-source';

interface VideoCandidate {
  codec: VideoCodec;
  bitDepth: number;
  mime: string;
}

// Codec strings at a level that allows 4K60, so one string serves every size asked below.
const VIDEO: VideoCandidate[] = [
  { codec: 'H264', bitDepth: 10, mime: 'video/mp4; codecs="avc1.6E0033"' },
  { codec: 'H264', bitDepth: 8, mime: 'video/mp4; codecs="avc1.640033"' },
  { codec: 'Hevc', bitDepth: 10, mime: 'video/mp4; codecs="hvc1.2.4.L153.B0"' },
  { codec: 'Hevc', bitDepth: 8, mime: 'video/mp4; codecs="hvc1.1.6.L153.B0"' },
  { codec: 'Av1', bitDepth: 10, mime: 'video/mp4; codecs="av01.0.13M.10"' },
  { codec: 'Av1', bitDepth: 8, mime: 'video/mp4; codecs="av01.0.13M.08"' },
  { codec: 'Vp9', bitDepth: 10, mime: 'video/mp4; codecs="vp09.02.51.10"' },
  { codec: 'Vp9', bitDepth: 8, mime: 'video/mp4; codecs="vp09.00.51.08"' },
  { codec: 'Vp8', bitDepth: 8, mime: 'video/webm; codecs="vp8"' },
];

/** Largest first. The first size that decodes is the limit reported. */
const SIZES: [number, number, number][] = [
  [3840, 2160, 60],
  [3840, 2160, 30],
  [1920, 1080, 60],
  [1920, 1080, 30],
  [1280, 720, 30],
];

// Codec strings are case-sensitive: the spike saw `mp4a.6b` refused and `mp4a.6B` accepted.
const AUDIO: { codec: AudioCodec; mime: string; fileOnly?: boolean }[] = [
  { codec: 'Aac', mime: 'audio/mp4; codecs="mp4a.40.2"' },
  { codec: 'Mp3', mime: 'audio/mp4; codecs="mp4a.6B"' },
  { codec: 'Ac3', mime: 'audio/mp4; codecs="ac-3"' },
  { codec: 'Eac3', mime: 'audio/mp4; codecs="ec-3"' },
  { codec: 'Flac', mime: 'audio/mp4; codecs="flac"' },
  { codec: 'Opus', mime: 'audio/mp4; codecs="opus"' },
  { codec: 'Vorbis', mime: 'audio/webm; codecs="vorbis"' },
  { codec: 'Alac', mime: 'audio/mp4; codecs="alac"' },
  { codec: 'Dts', mime: 'audio/mp4; codecs="dtsc"' },
  { codec: 'TrueHd', mime: 'audio/mp4; codecs="mlpa"' },
  { codec: 'Pcm', mime: 'audio/wav; codecs="1"', fileOnly: true },
];

const HLS = 'application/vnd.apple.mpegurl; codecs="avc1.640028, mp4a.40.2"';
const MP4 = 'video/mp4; codecs="avc1.640028, mp4a.40.2"';
const WEBM = 'video/webm; codecs="vp9, opus"';

const fromCanPlay = (answer: CanPlay): Tri | null =>
  answer === 'probably' ? 'Yes' : answer === 'maybe' ? 'Unknown' : null;

async function decodes(
  env: ProbeEnv,
  config: MediaDecodingConfiguration,
): Promise<MediaCapabilitiesDecodingInfo | null> {
  if (!env.decodingInfo) return null;
  try {
    return await env.decodingInfo(config);
  } catch {
    // A codec string the browser can't parse, or a field it rejects, means it can't play that.
    return { supported: false, smooth: false, powerEfficient: false } as MediaCapabilitiesDecodingInfo;
  }
}

const videoConfig = (
  kind: Kind,
  mime: string,
  [width, height, framerate]: [number, number, number],
  extra: Partial<VideoConfiguration> = {},
): MediaDecodingConfiguration => ({
  type: kind,
  video: { contentType: mime, width, height, framerate, bitrate: 20_000_000, ...extra },
});

/** The weaker answer when MediaCapabilities is missing. */
function typeAnswer(env: ProbeEnv, kind: Kind, mime: string): Tri | null {
  if (kind === 'media-source') {
    if (!env.isTypeSupported) return null;
    return env.isTypeSupported(mime) ? 'Unknown' : null;
  }
  return fromCanPlay(env.canPlayType(mime)) === null ? null : 'Unknown';
}

async function probeVideo(env: ProbeEnv, kind: Kind): Promise<VideoDecodeFact[]> {
  const out: VideoDecodeFact[] = [];
  for (const candidate of VIDEO) {
    let found: VideoDecodeFact | null = null;
    if (env.decodingInfo) {
      for (const size of SIZES) {
        const info = await decodes(env, videoConfig(kind, candidate.mime, size));
        if (info?.supported) {
          found = videoFact(candidate, size, info.powerEfficient ? 'Hardware' : 'Software', 'Yes');
          break;
        }
      }
    } else {
      // Without MediaCapabilities there's no size limit to learn, so claim little and say Unknown.
      const state = typeAnswer(env, kind, candidate.mime);
      if (state) found = videoFact(candidate, [1920, 1080, 30], 'Software', state);
    }
    if (!found) continue;
    // A deeper fact for the same codec already covers this one, unless this goes bigger or faster, or
    // decodes in hardware where the deeper one doesn't (Chrome decodes H.264 10-bit only in software).
    const deeper = out.find((f) => f.codec === found.codec);
    const area = (f: VideoDecodeFact) => f.max_width * f.max_height * f.max_fps;
    if (deeper && area(deeper) >= area(found) && (deeper.path === 'Hardware' || found.path === 'Software')) {
      continue;
    }
    out.push(found);
  }
  return out;
}

function videoFact(
  c: VideoCandidate,
  [max_width, max_height, max_fps]: [number, number, number],
  path: VideoDecodeFact['path'],
  state: Tri,
): VideoDecodeFact {
  return {
    codec: c.codec,
    max_bit_depth: c.bitDepth,
    max_width,
    max_height,
    max_fps,
    max_level: null,
    path,
    state,
    source: 'Probe',
  };
}

/**
 * Whether the browser reads the HDR fields of a decoding query. WebIDL rejects an unknown enum value with a
 * TypeError, so a browser that checks `transferFunction` rejects a made-up one. One that resolves ignores the
 * field, and its "supported" says nothing about HDR.
 */
async function readsHdrFields(env: ProbeEnv, kind: Kind, mime: string): Promise<boolean> {
  if (!env.decodingInfo) return false;
  try {
    await env.decodingInfo(
      videoConfig(kind, mime, [1920, 1080, 30], { transferFunction: 'not-a-transfer' as TransferFunction }),
    );
    return false;
  } catch (error) {
    return error instanceof TypeError;
  }
}

const HDR_QUERIES: { format: HdrFormat; extra: Partial<VideoConfiguration> }[] = [
  { format: 'Hdr10', extra: { transferFunction: 'pq', colorGamut: 'rec2020', hdrMetadataType: 'smpteSt2086' } },
  { format: 'Hdr10Plus', extra: { transferFunction: 'pq', colorGamut: 'rec2020', hdrMetadataType: 'smpteSt2094-40' } },
  { format: 'Hlg', extra: { transferFunction: 'hlg', colorGamut: 'rec2020' } },
];

const DV = {
  p5: 'video/mp4; codecs="dvh1.05.06"',
  p8: 'video/mp4; codecs="dvh1.08.06"',
};

interface HdrResult {
  hdr_decode: Fact<HdrFormat>[];
  dv_profiles: Fact<DvProfileCap>[];
}

async function probeHdr(env: ProbeEnv, kind: Kind, video: VideoDecodeFact[]): Promise<HdrResult> {
  const hdr_decode: Fact<HdrFormat>[] = [];
  const dv_profiles: Fact<DvProfileCap>[] = [];
  const tenBit = VIDEO.find(
    (c) => c.bitDepth === 10 && c.codec !== 'H264' && video.some((f) => f.codec === c.codec && f.max_bit_depth >= 10 && f.state === 'Yes'),
  );
  if (tenBit) {
    const trusted = await readsHdrFields(env, kind, tenBit.mime);
    for (const { format, extra } of HDR_QUERIES) {
      const info = await decodes(env, videoConfig(kind, tenBit.mime, [1920, 1080, 30], extra));
      if (info?.supported) hdr_decode.push(fact(format, trusted ? 'Yes' : 'Unknown'));
    }
  }
  const p5 = await decodes(env, videoConfig(kind, DV.p5, [1920, 1080, 30]));
  const p8 = await decodes(env, videoConfig(kind, DV.p8, [1920, 1080, 30]));
  if (p5?.supported) dv_profiles.push(fact('P5', 'Yes'));
  // The codec string can't say which base layer a profile 8 stream has, so 8.1 and 8.4 stay Unknown.
  if (p8?.supported) dv_profiles.push(fact('P8_1', 'Unknown'), fact('P8_4', 'Unknown'));
  if (dv_profiles.length > 0) hdr_decode.push(fact('DolbyVision', p5?.supported ? 'Yes' : 'Unknown'));
  return { hdr_decode, dv_profiles };
}

async function probeAudio(env: ProbeEnv, kind: Kind): Promise<Fact<AudioCodec>[]> {
  const out: Fact<AudioCodec>[] = [];
  for (const { codec, mime, fileOnly } of AUDIO) {
    if (fileOnly && kind !== 'file') continue;
    if (env.decodingInfo) {
      const info = await decodes(env, {
        type: kind,
        audio: { contentType: mime, channels: '2', bitrate: 256_000, samplerate: 48_000 },
      });
      if (info?.supported) out.push(fact(codec, 'Yes'));
    } else {
      const state = typeAnswer(env, kind, mime);
      if (state) out.push(fact(codec, state));
    }
  }
  return out;
}

async function engine(
  env: ProbeEnv,
  name: string,
  kind: Kind,
  containers: Fact<Container>[],
): Promise<EngineCaps> {
  const video = await probeVideo(env, kind);
  const { hdr_decode, dv_profiles } = await probeHdr(env, kind, video);
  const dv = dv_profiles.length > 0;
  return {
    engine: name,
    containers,
    // MKV is always remuxed by the server for browsers (engineering/surfaces/web.md section 5).
    matroska_stream: { reads: notClaimed(), dolby_vision: notClaimed(), truehd: notClaimed() },
    refused_pairs: [],
    video,
    hdr_decode,
    dv_profiles,
    dv_containers: dv ? ['Mp4', 'FragmentedMp4Hls'] : [],
    can_signal_dv: dv ? notChecked() : notClaimed(),
    // DR-57: nothing counts as the device tone-mapping until device check D1 passes.
    client_tone_map: [],
    client_hlg_to_pq: notClaimed(),
    client_primaries_to_709: notClaimed(),
    audio_decode: await probeAudio(env, kind),
    can_emit_mat: notClaimed(),
    // Native text tracks. ASS and PGS come with WEB-055.
    subtitle_render: [fact('WebVtt', 'Yes')],
    max_bitrate_kbps: null,
  };
}

function directContainers(env: ProbeEnv): Fact<Container>[] {
  const out: Fact<Container>[] = [];
  const mp4 = fromCanPlay(env.canPlayType(MP4));
  if (mp4) out.push(fact('Mp4', mp4));
  const webm = fromCanPlay(env.canPlayType(WEBM));
  if (webm) out.push(fact('WebM', webm));
  return out;
}

const STANDARD_HZ = [24, 25, 30, 48, 50, 60, 72, 75, 90, 100, 120, 144, 165, 240];

/** The nearest standard rate to a measured one. With no measurement, 60 Hz, the common case. */
export function refreshFrom(hz: number | undefined): Rational {
  if (!hz || !Number.isFinite(hz) || hz <= 0) return { num: 60, den: 1 };
  const nearest = STANDARD_HZ.reduce((a, b) => (Math.abs(b - hz) < Math.abs(a - hz) ? b : a));
  return { num: nearest, den: 1 };
}

function probeDisplay(env: ProbeEnv): DisplayCapsReport {
  const query = (q: string) => env.matchMedia?.(q).matches ?? false;
  const high = query('(dynamic-range: high)') || query('(video-dynamic-range: high)');
  const standard = query('(dynamic-range: standard)');
  let hdr_accepted: Fact<HdrFormat>[];
  if (high) {
    // The query says the screen shows HDR. Which signal forms it takes isn't something a page can see.
    hdr_accepted = [fact('Hdr10', 'Yes'), fact('Hlg', 'Unknown'), fact('Hdr10Plus', 'Unknown'), fact('DolbyVision', 'Unknown')];
  } else if (standard) {
    hdr_accepted = [];
  } else {
    // Neither query matched, so this browser doesn't know them.
    hdr_accepted = [fact('Hdr10', 'Unknown', 'Default')];
  }
  const s = env.screen;
  const dpr = s?.devicePixelRatio || 1;
  const current = {
    width: Math.round((s?.width ?? 0) * dpr),
    height: Math.round((s?.height ?? 0) * dpr),
    refresh: refreshFrom(env.refreshHz),
    dynamic_range: high ? ('Hdr10' as const) : ('Sdr' as const),
  };
  return {
    hdr_accepted,
    converts_hdr_for_sdr: notChecked(),
    current,
    modes: [current],
    // A page can't change the display mode.
    switching: 'None',
    peak_nits: null,
    source: 'OsReported',
  };
}

/** Probe this browser. Every engine it has, most preferred first. */
export async function probeBrowser(env: ProbeEnv, options: ProbeOptions = {}): Promise<DeviceCaps> {
  const direct = directContainers(env);
  const engines: EngineCaps[] = [];

  const nativeHls = fromCanPlay(env.canPlayType(HLS));
  if (nativeHls) {
    engines.push(await engine(env, ENGINE_NATIVE_HLS, 'file', [fact('FragmentedMp4Hls', nativeHls), ...direct]));
  }
  if (env.isTypeSupported?.(MP4)) {
    const mse = await engine(env, ENGINE_MSE, 'media-source', [fact('FragmentedMp4Hls', 'Yes'), ...direct]);
    // hls.js goes first, as engineering/surfaces/web.md plans, except in Safari. Chromium 156 also says
    // "probably" to native HLS, so the answer alone can't tell Safari apart.
    if (env.preferNativeHls && nativeHls === 'Yes') engines.push(mse);
    else engines.unshift(mse);
  }
  if (engines.length === 0 && direct.length > 0) {
    // No HLS at all: the plain element still plays MP4 or WebM files as they are.
    engines.push(await engine(env, ENGINE_HTML5, 'file', direct));
  }

  const channels = env.maxChannelCount;
  return {
    schema_version: CAPS_SCHEMA_VERSION,
    surface: 'web',
    device_class: 'App',
    // The server never reads the model (SRV-218). Left empty so the report says less about the person.
    model: { make: '', model: '', os_version: '' },
    engines,
    display: probeDisplay(env),
    audio_out: {
      // A page can't see the audio route. Speaker is the cautious answer: it claims no passthrough.
      route: 'Speaker',
      // No browser passes compressed audio through (engineering/surfaces/web.md section 5).
      passthrough: [],
      pcm_max_channels:
        channels && channels > 0 ? fact(Math.min(channels, 255), 'Yes') : fact(2, 'Unknown', 'Default'),
      spatial: notChecked(),
      mat_available: notClaimed(),
      latency_ms:
        env.outputLatencyMs !== undefined && Number.isFinite(env.outputLatencyMs)
          ? Math.min(Math.round(env.outputLatencyMs), 65_535)
          : null,
    },
    quirks_applied: [],
    probed_at_ms: Math.max(0, Math.floor(env.now())),
    caps_version: options.capsVersion ?? 1,
  };
}
