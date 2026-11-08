// Stand-in browsers for the probe's tests. Not exported from the package.
import type { ProbeEnv } from './probe';

export interface FakeBrowser {
  /** Codec strings (the part inside codecs="…") that decode, with the largest size and whether in hardware. */
  video: Record<string, { width: number; height: number; fps: number; hardware: boolean }>;
  audio: string[];
  /** Answers for canPlayType, by exact type. Missing means "". */
  canPlay: Record<string, '' | 'maybe' | 'probably'>;
  mse: boolean;
  mediaCapabilities: boolean;
  /** Rejects a made-up transferFunction, as a browser that reads the HDR fields does. */
  checksHdrFields: boolean;
  hdr: ('pq' | 'hlg' | 'smpteSt2094-40')[];
  media: Record<string, boolean>;
}

const codecOf = (contentType: string) => /codecs="([^"]+)"/.exec(contentType)?.[1] ?? '';

export function fakeEnv(b: FakeBrowser, extra: Partial<ProbeEnv> = {}): ProbeEnv & { asked: MediaDecodingConfiguration[] } {
  const asked: MediaDecodingConfiguration[] = [];
  const info = (supported: boolean, powerEfficient = false) =>
    ({ supported, smooth: supported, powerEfficient }) as MediaCapabilitiesDecodingInfo;
  const decodingInfo = async (config: MediaDecodingConfiguration) => {
    asked.push(config);
    if (config.video) {
      const v = config.video;
      const known = ['srgb', 'pq', 'hlg', undefined];
      if (b.checksHdrFields && !known.includes(v.transferFunction)) {
        throw new TypeError(`bad transferFunction ${String(v.transferFunction)}`);
      }
      const limit = b.video[codecOf(v.contentType)];
      if (!limit) return info(false);
      if (v.width > limit.width || v.height > limit.height || v.framerate > limit.fps) return info(false);
      if (b.checksHdrFields) {
        if (v.transferFunction === 'pq' && !b.hdr.includes('pq')) return info(false);
        if (v.transferFunction === 'hlg' && !b.hdr.includes('hlg')) return info(false);
        if (v.hdrMetadataType === 'smpteSt2094-40' && !b.hdr.includes('smpteSt2094-40')) return info(false);
      }
      return info(true, limit.hardware);
    }
    if (config.audio) return info(b.audio.includes(codecOf(config.audio.contentType)));
    return info(false);
  };
  const isTypeSupported = (type: string) => {
    const codecs = codecOf(type).split(',').map((c) => c.trim());
    return codecs.every((c) => c in b.video || b.audio.includes(c));
  };
  return {
    asked,
    canPlayType: (type) => b.canPlay[type] ?? '',
    isTypeSupported: b.mse ? isTypeSupported : undefined,
    decodingInfo: b.mediaCapabilities ? decodingInfo : undefined,
    matchMedia: (q) => ({ matches: b.media[q] ?? false }),
    screen: { width: 1512, height: 982, devicePixelRatio: 2 },
    refreshHz: 59.94,
    maxChannelCount: 2,
    outputLatencyMs: 12.4,
    now: () => 1_762_500_000_000,
    ...extra,
  };
}

const K4 = { width: 3840, height: 2160, fps: 60 };

/** Chromium as the browser-reach spike saw it: no AC-3, DTS or TrueHD, HDR10 decodes, an SDR screen. */
export function chromiumLike(extra: Partial<ProbeEnv> = {}) {
  return fakeEnv(
    {
      video: {
        'avc1.640033': { ...K4, hardware: true },
        'avc1.6E0033': { width: 1920, height: 1080, fps: 60, hardware: false },
        'hvc1.1.6.L153.B0': { ...K4, hardware: true },
        'hvc1.2.4.L153.B0': { ...K4, hardware: true },
        'av01.0.13M.08': { ...K4, hardware: true },
        'av01.0.13M.10': { ...K4, hardware: true },
        'vp09.00.51.08': { ...K4, hardware: true },
        'vp09.02.51.10': { ...K4, hardware: true },
        vp8: { width: 1920, height: 1080, fps: 60, hardware: false },
        'avc1.640028': { ...K4, hardware: true },
      },
      audio: ['mp4a.40.2', 'mp4a.6B', 'flac', 'opus', 'vorbis'],
      canPlay: {
        'video/mp4; codecs="avc1.640028, mp4a.40.2"': 'probably',
        'video/webm; codecs="vp9, opus"': 'probably',
      },
      mse: true,
      mediaCapabilities: true,
      checksHdrFields: true,
      hdr: ['pq', 'hlg'],
      media: { '(dynamic-range: standard)': true },
    },
    extra,
  );
}

/** Safari on a Mac with an HDR screen: native HLS it's sure of, Dolby Vision profile 5, MSE too. */
export function safariLike(extra: Partial<ProbeEnv> = {}) {
  return fakeEnv(
    {
      video: {
        'avc1.640033': { ...K4, hardware: true },
        'hvc1.1.6.L153.B0': { ...K4, hardware: true },
        'hvc1.2.4.L153.B0': { ...K4, hardware: true },
        'vp09.00.51.08': { ...K4, hardware: true },
        'vp09.02.51.10': { ...K4, hardware: true },
        'dvh1.05.06': { ...K4, hardware: true },
        'dvh1.08.06': { ...K4, hardware: true },
        'avc1.640028': { ...K4, hardware: true },
      },
      audio: ['mp4a.40.2', 'mp4a.6B', 'ac-3', 'ec-3', 'flac', 'opus', 'alac'],
      canPlay: {
        'application/vnd.apple.mpegurl; codecs="avc1.640028, mp4a.40.2"': 'probably',
        'video/mp4; codecs="avc1.640028, mp4a.40.2"': 'probably',
      },
      mse: true,
      mediaCapabilities: true,
      checksHdrFields: true,
      hdr: ['pq', 'hlg'],
      media: { '(dynamic-range: high)': true },
    },
    { maxChannelCount: 8, preferNativeHls: true, ...extra },
  );
}
