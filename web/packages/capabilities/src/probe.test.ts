import { createApiClient, startPlayback } from '@web/api';
import { describe, expect, it } from 'vitest';
import type { DeviceCaps, EngineCaps } from './caps';
import { chromiumLike, fakeEnv, safariLike } from './fake-env';
import { ENGINE_HTML5, ENGINE_MSE, ENGINE_NATIVE_HLS, probeBrowser, refreshFrom } from './probe';

const engine = (caps: DeviceCaps, name: string): EngineCaps => {
  const found = caps.engines.find((e) => e.engine === name);
  if (!found) throw new Error(`no engine ${name}`);
  return found;
};
const states = <T>(facts: { value: T; state: string }[]) => Object.fromEntries(facts.map((f) => [f.value, f.state]));

describe('probeBrowser in a Chromium-like browser', () => {
  it('reports one MSE engine for the server, with the fixed web fields', async () => {
    const caps = await probeBrowser(chromiumLike());
    expect(caps.engines.map((e) => e.engine)).toEqual([ENGINE_MSE]);
    expect(caps).toMatchObject({
      schema_version: 3,
      surface: 'web',
      device_class: 'App',
      model: { make: '', model: '', os_version: '' },
      quirks_applied: [],
      probed_at_ms: 1_762_500_000_000,
      caps_version: 1,
    });
    expect(states(engine(caps, ENGINE_MSE).containers)).toEqual({ FragmentedMp4Hls: 'Yes', Mp4: 'Yes', WebM: 'Yes' });
  });

  it('never claims Matroska, which the server always remuxes for browsers', async () => {
    const e = engine(await probeBrowser(chromiumLike()), ENGINE_MSE);
    expect(e.containers.map((c) => c.value)).not.toContain('Matroska');
    expect(e.matroska_stream.reads.state).toBe('No');
  });

  it('finds each codec at its largest size, with the deepest bit depth', async () => {
    const e = engine(await probeBrowser(chromiumLike()), ENGINE_MSE);
    const byCodec = (codec: string) => e.video.filter((f) => f.codec === codec);
    // H.264 10-bit decodes only to 1080p in software, so 8-bit 4K stays listed as well.
    expect(byCodec('H264').map((f) => [f.max_bit_depth, f.max_width, f.max_fps, f.path])).toEqual([
      [10, 1920, 60, 'Software'],
      [8, 3840, 60, 'Hardware'],
    ]);
    // 10-bit HEVC covers 8-bit at the same size, so it's one fact.
    expect(byCodec('Hevc').map((f) => [f.max_bit_depth, f.max_width, f.max_height])).toEqual([[10, 3840, 2160]]);
    expect(byCodec('Vp8').map((f) => f.max_bit_depth)).toEqual([8]);
    expect(e.video.every((f) => f.state === 'Yes' && f.source === 'Probe' && f.max_level === null)).toBe(true);
    expect(byCodec('Mpeg2')).toEqual([]);
  });

  it('asks the MSE engine about media-source decoding', async () => {
    const env = chromiumLike();
    await probeBrowser(env);
    expect(env.asked.length).toBeGreaterThan(0);
    expect(env.asked.every((c) => c.type === 'media-source')).toBe(true);
  });

  it('leaves out audio that would play silently: AC-3, E-AC-3, DTS and TrueHD (WEB-113)', async () => {
    const e = engine(await probeBrowser(chromiumLike()), ENGINE_MSE);
    expect(e.audio_decode.map((f) => f.value)).toEqual(['Aac', 'Mp3', 'Flac', 'Opus', 'Vorbis']);
  });

  it('asks for MP3 with the upper-case codec string the browser accepts', async () => {
    const env = chromiumLike();
    await probeBrowser(env);
    const audio = env.asked.flatMap((c) => (c.audio ? [c.audio.contentType] : []));
    expect(audio).toContain('audio/mp4; codecs="mp4a.6B"');
    expect(audio).not.toContain('audio/mp4; codecs="mp4a.6b"');
  });

  it('reports HDR10 and HLG decode, but no HDR on an SDR screen', async () => {
    const caps = await probeBrowser(chromiumLike());
    const e = engine(caps, ENGINE_MSE);
    expect(states(e.hdr_decode)).toEqual({ Hdr10: 'Yes', Hlg: 'Yes' });
    expect(e.dv_profiles).toEqual([]);
    expect(e.can_signal_dv.state).toBe('No');
    expect(caps.display.hdr_accepted).toEqual([]);
    expect(caps.display.current.dynamic_range).toBe('Sdr');
  });

  it('claims no passthrough, no tone-mapping and no device conversion (DR-57)', async () => {
    const caps = await probeBrowser(chromiumLike());
    const e = engine(caps, ENGINE_MSE);
    expect(caps.audio_out.passthrough).toEqual([]);
    expect(caps.audio_out.route).toBe('Speaker');
    expect(e.client_tone_map).toEqual([]);
    expect(e.client_hlg_to_pq.state).toBe('No');
    expect(caps.display.converts_hdr_for_sdr).toEqual({ value: false, state: 'Unknown', source: 'Default' });
    expect(caps.audio_out.spatial.state).toBe('Unknown');
  });

  it('reads the screen in device pixels, with the refresh rounded to a standard rate', async () => {
    const caps = await probeBrowser(chromiumLike());
    expect(caps.display.current).toEqual({
      width: 3024,
      height: 1964,
      refresh: { num: 60, den: 1 },
      dynamic_range: 'Sdr',
    });
    expect(caps.display.switching).toBe('None');
    expect(caps.display.source).toBe('OsReported');
    expect(caps.audio_out.pcm_max_channels).toEqual({ value: 2, state: 'Yes', source: 'Probe' });
    expect(caps.audio_out.latency_ms).toBe(12);
  });

  it('serialises to JSON with nothing lost', async () => {
    const caps = await probeBrowser(chromiumLike());
    expect(JSON.parse(JSON.stringify(caps))).toEqual(caps);
  });
});

describe('probeBrowser in a Safari-like browser', () => {
  it('puts native HLS first in Safari, with MSE as the fallback', async () => {
    const caps = await probeBrowser(safariLike());
    expect(caps.engines.map((e) => e.engine)).toEqual([ENGINE_NATIVE_HLS, ENGINE_MSE]);
    expect(states(engine(caps, ENGINE_NATIVE_HLS).containers)).toEqual({ FragmentedMp4Hls: 'Yes', Mp4: 'Yes' });
  });

  it('reports Dolby Vision profile 5 as Yes, and profile 8 as Unknown', async () => {
    const e = engine(await probeBrowser(safariLike()), ENGINE_NATIVE_HLS);
    expect(states(e.dv_profiles)).toEqual({ P5: 'Yes', P8_1: 'Unknown', P8_4: 'Unknown' });
    expect(states(e.hdr_decode)).toMatchObject({ DolbyVision: 'Yes' });
    expect(e.dv_containers).toEqual(['Mp4', 'FragmentedMp4Hls']);
    // Whether the samples reach the screen as Dolby Vision is not something a page can check.
    expect(e.can_signal_dv.state).toBe('Unknown');
  });

  it('accepts HDR10 on an HDR screen, and leaves the other forms Unknown', async () => {
    const caps = await probeBrowser(safariLike());
    expect(states(caps.display.hdr_accepted)).toEqual({
      Hdr10: 'Yes',
      Hlg: 'Unknown',
      Hdr10Plus: 'Unknown',
      DolbyVision: 'Unknown',
    });
    expect(caps.display.current.dynamic_range).toBe('Hdr10');
    expect(caps.audio_out.pcm_max_channels.value).toBe(8);
  });

  it('asks the native engine about file decoding', async () => {
    const env = safariLike();
    const caps = await probeBrowser(env);
    expect(engine(caps, ENGINE_NATIVE_HLS).audio_decode.map((f) => f.value)).toContain('Ac3');
    expect(env.asked.some((c) => c.type === 'file')).toBe(true);
  });
});

describe('probeBrowser where the browser says less', () => {
  it('says Unknown, not Yes, for HDR when the browser ignores the HDR fields', async () => {
    const k4 = { width: 3840, height: 2160, fps: 60, hardware: true };
    // This browser says yes to every HDR form, because it never looks at the HDR fields.
    const ignoring = fakeEnv({
      video: { 'hvc1.2.4.L153.B0': k4, 'avc1.640028': k4 },
      audio: ['mp4a.40.2'],
      canPlay: {},
      mse: true,
      mediaCapabilities: true,
      checksHdrFields: false,
      hdr: [],
      media: {},
    });
    const e = engine(await probeBrowser(ignoring), ENGINE_MSE);
    expect(states(e.hdr_decode)).toEqual({ Hdr10: 'Unknown', Hdr10Plus: 'Unknown', Hlg: 'Unknown' });
  });

  it('without MediaCapabilities, lists what the type checks allow as Unknown, at 1080p', async () => {
    const caps = await probeBrowser(chromiumLike({ decodingInfo: undefined }));
    const e = engine(caps, ENGINE_MSE);
    expect(e.video.length).toBeGreaterThan(0);
    expect(e.video.every((f) => f.state === 'Unknown' && f.max_width === 1920)).toBe(true);
    expect(e.audio_decode.every((f) => f.state === 'Unknown')).toBe(true);
    expect(e.hdr_decode).toEqual([]);
  });

  it('puts hls.js first outside Safari, even where native HLS is a "probably", as in Chromium 156', async () => {
    const hls = (answer: 'maybe' | 'probably') =>
      chromiumLike({
        canPlayType: (type) =>
          type.startsWith('application/vnd.apple.mpegurl') ? answer : type.startsWith('video/mp4') ? 'probably' : '',
      });
    const sure = await probeBrowser(hls('probably'));
    expect(sure.engines.map((e) => e.engine)).toEqual([ENGINE_MSE, ENGINE_NATIVE_HLS]);
    expect(states(engine(sure, ENGINE_NATIVE_HLS).containers)).toMatchObject({ FragmentedMp4Hls: 'Yes' });
    const unsure = await probeBrowser(hls('maybe'));
    expect(unsure.engines.map((e) => e.engine)).toEqual([ENGINE_MSE, ENGINE_NATIVE_HLS]);
    expect(states(engine(unsure, ENGINE_NATIVE_HLS).containers)).toMatchObject({ FragmentedMp4Hls: 'Unknown' });
  });

  it('keeps hls.js first in Safari when native HLS is only a "maybe"', async () => {
    const env = safariLike({
      canPlayType: (type) =>
        type.startsWith('application/vnd.apple.mpegurl') ? 'maybe' : type.startsWith('video/mp4') ? 'probably' : '',
    });
    const caps = await probeBrowser(env);
    expect(caps.engines.map((e) => e.engine)).toEqual([ENGINE_MSE, ENGINE_NATIVE_HLS]);
  });

  it('keeps a hardware 8-bit fact next to a software 10-bit one of the same size', async () => {
    const k4 = { width: 3840, height: 2160, fps: 60 };
    const env = fakeEnv({
      video: {
        'avc1.6E0033': { ...k4, hardware: false },
        'avc1.640033': { ...k4, hardware: true },
        'avc1.640028': { ...k4, hardware: true },
      },
      audio: ['mp4a.40.2'],
      canPlay: {},
      mse: true,
      mediaCapabilities: true,
      checksHdrFields: true,
      hdr: [],
      media: {},
    });
    const e = engine(await probeBrowser(env), ENGINE_MSE);
    expect(e.video.map((f) => [f.max_bit_depth, f.path])).toEqual([
      [10, 'Software'],
      [8, 'Hardware'],
    ]);
  });

  it('falls back to the plain element when there is no MSE and no native HLS', async () => {
    const caps = await probeBrowser(chromiumLike({ isTypeSupported: undefined }));
    expect(caps.engines.map((e) => e.engine)).toEqual([ENGINE_HTML5]);
    expect(engine(caps, ENGINE_HTML5).containers.map((c) => c.value)).toEqual(['Mp4', 'WebM']);
  });

  it("says Unknown for the screen's HDR when the CSS query isn't known", async () => {
    const caps = await probeBrowser(chromiumLike({ matchMedia: undefined }));
    expect(caps.display.hdr_accepted).toEqual([{ value: 'Hdr10', state: 'Unknown', source: 'Default' }]);
  });

  it('says Unknown for channels it could not read', async () => {
    const caps = await probeBrowser(chromiumLike({ maxChannelCount: undefined, outputLatencyMs: undefined }));
    expect(caps.audio_out.pcm_max_channels).toEqual({ value: 2, state: 'Unknown', source: 'Default' });
    expect(caps.audio_out.latency_ms).toBeNull();
  });

  it('treats a query the browser throws on as "cannot play"', async () => {
    const throwing = chromiumLike({
      decodingInfo: async () => {
        throw new TypeError('bad codec string');
      },
    });
    const e = engine(await probeBrowser(throwing), ENGINE_MSE);
    expect(e.video).toEqual([]);
    expect(e.audio_decode).toEqual([]);
  });
});

describe('refreshFrom', () => {
  it('rounds to the nearest standard rate, and assumes 60 Hz without a measurement', () => {
    expect(refreshFrom(59.94)).toEqual({ num: 60, den: 1 });
    expect(refreshFrom(119.6)).toEqual({ num: 120, den: 1 });
    expect(refreshFrom(23.98)).toEqual({ num: 24, den: 1 });
    expect(refreshFrom(undefined)).toEqual({ num: 60, den: 1 });
    expect(refreshFrom(Number.NaN)).toEqual({ num: 60, den: 1 });
  });
});

describe('the report goes to the server at the start of playback (WEB-014)', () => {
  it('is the capabilities of POST /api/v1/playback/sessions', async () => {
    const caps = await probeBrowser(chromiumLike());
    const sent: unknown[] = [];
    const fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
      sent.push(await new Request(input, init).json());
      return new Response(
        JSON.stringify({ status: 'ready', plan: {}, reasons: [], alternatives: [], decision_rules_version: 1 }),
        { status: 201, headers: { 'content-type': 'application/json' } },
      );
    }) as typeof globalThis.fetch;
    const client = createApiClient({ baseUrl: 'http://127.0.0.1:1', fetch });
    const result = await startPlayback(client, { file_id: 'file_1', capabilities: { ...caps } });
    expect(result.started).toBe(true);
    expect(sent).toEqual([{ file_id: 'file_1', capabilities: JSON.parse(JSON.stringify(caps)) }]);
  });
});
