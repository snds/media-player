// WEB-076: the overview's rules, without a DOM. The server is fakeFetch.
import { describe, expect, it } from 'vitest';
import { createApiClient } from '@web/api';
import {
  bytes,
  cacheUse,
  channelsName,
  codecName,
  filmTime,
  howLine,
  positionNow,
  progress,
  readSessions,
  resourceLines,
  sessionRow,
  shortId,
  summaryLine,
  type Resources,
} from './admin';
import { fakeFetch, json, problem, sessionSummary as summary } from './fake-server';

const ORIGIN = 'http://127.0.0.1:8096';
const clientFor = (routes: Parameters<typeof fakeFetch>[0]) => {
  const server = fakeFetch(routes);
  return { client: createApiClient({ baseUrl: ORIGIN, fetch: server.fetch, accessToken: () => 'tok' }), calls: server.calls };
};

const RES: Resources = {
  cpu_cores: 4,
  machine_cpu_percent: 61.5,
  server_cpu_percent: 2.1,
  ffmpeg_cpu_percent: 48,
  ffmpeg_processes: 2,
  gpus: [{ vendor: 'Apple', model: 'Apple M2', busy_percent: 12 }],
  read_at: '2026-11-08T10:00:00Z',
};

describe('readSessions', () => {
  it('reads every page, and takes the segment space and the machine from the first', async () => {
    let page = 0;
    const { client, calls } = clientFor({
      'GET /api/v1/admin/playback-sessions': () =>
        ++page === 1
          ? json(200, { items: [summary()], next_cursor: 'c2', segment_cache: { used_bytes: 10, max_bytes: 100, evicted_segments: 0 }, resources: RES })
          : json(200, {
              items: [summary({ id: 'ses_2' })],
              next_cursor: null,
              segment_cache: { used_bytes: 99, max_bytes: 100, evicted_segments: 0 },
              resources: { ...RES, cpu_cores: 99 },
            }),
    });
    const read = await readSessions(client);
    expect(read.sessions.map((s) => s.id)).toEqual(['ses_1', 'ses_2']);
    expect(read.cache?.used_bytes).toBe(10);
    expect(read.resources?.cpu_cores).toBe(4);
    expect(calls.map((c) => c.path)).toEqual(['/api/v1/admin/playback-sessions?limit=200', '/api/v1/admin/playback-sessions?limit=200&cursor=c2']);
  });

  it('has no segment space or machine when the server sends none, and throws the server refusal', async () => {
    const none = clientFor({ 'GET /api/v1/admin/playback-sessions': () => json(200, { items: [], next_cursor: null }) });
    const read = await readSessions(none.client);
    expect(read.cache).toBeUndefined();
    expect(read.resources).toBeUndefined();
    const refused = clientFor({ 'GET /api/v1/admin/playback-sessions': () => problem(403, 'AUTH.FORBIDDEN', "This account can't do that") });
    await expect(readSessions(refused.client)).rejects.toMatchObject({ status: 403 });
  });
});

describe('the session row: names from the session itself (SRV-292)', () => {
  it('shows the title, the profile and the device the server names', () => {
    const row = sessionRow(summary({ item_title: 'The Film', profile_name: 'Sam', device_name: 'Living room TV' }), 0, 0);
    expect(row).toMatchObject({ who: 'Sam', what: 'The Film', device: 'Living room TV', how: 'Direct play', converting: false });
  });

  it('names what the server leaves out by a short ID, never a guess', () => {
    const row = sessionRow(summary({ runs_ffmpeg: true, file_id: 'fil_01J9ABCDEF', device_id: 'dev_01J9ZZZZZZ', profile_id: 'prf_01J9QQQQQQ' }), 0, 0);
    expect(row).toMatchObject({ who: 'Profile …QQQQQQ', what: 'File …ABCDEF', device: 'Device …ZZZZZZ', converting: true });
    expect(sessionRow(summary({ file_id: null }), 0, 0).what).toBe('No file');
    expect(shortId('dev_1')).toBe('dev_1');
  });
});

describe('how far in', () => {
  it('writes film times', () => {
    expect(filmTime(0)).toBe('0:00');
    expect(filmTime(65_000)).toBe('1:05');
    expect(filmTime(754_000)).toBe('12:34');
    expect(filmTime(7_200_000)).toBe('2:00:00');
    expect(filmTime(3_723_999)).toBe('1:02:03');
  });

  it('counts on from the read while playing, stands still otherwise, and never passes the end', () => {
    const s = { position_ms: 754_000, duration_ms: 7_200_000 };
    expect(positionNow({ ...s, play_state: 'playing' }, 1000, 6000)).toBe(759_000);
    expect(positionNow({ ...s, play_state: 'paused' }, 1000, 6000)).toBe(754_000);
    expect(positionNow({ ...s, play_state: 'buffering' }, 1000, 6000)).toBe(754_000);
    expect(positionNow({ ...s, play_state: 'playing', position_ms: 7_199_000 }, 0, 60_000)).toBe(7_200_000);
    // A clock that went back never moves it backwards.
    expect(positionNow({ ...s, play_state: 'playing' }, 6000, 1000)).toBe(754_000);
  });

  it('says the time, the length and the state, with a bar; "not reported yet" when the player never said', () => {
    expect(progress({ position_ms: 754_000, duration_ms: 7_200_000, play_state: 'playing' }, 0, 0)).toEqual({
      text: '12:34 of 2:00:00. Playing',
      value: 754_000,
      max: 7_200_000,
    });
    expect(progress({ position_ms: 754_000, duration_ms: 7_200_000, play_state: 'paused' }, 0, 0).text).toBe('12:34 of 2:00:00. Paused');
    expect(progress({ position_ms: 754_000, duration_ms: 7_200_000, play_state: 'buffering' }, 0, 0).text).toBe('12:34 of 2:00:00. Loading');
    expect(progress({ position_ms: 0, duration_ms: 7_200_000, play_state: 'not_reported' }, 0, 0)).toEqual({
      text: 'Position not reported yet',
      value: undefined,
      max: undefined,
    });
    expect(progress({ position_ms: 65_000, duration_ms: null, play_state: 'playing' }, 0, 0)).toEqual({
      text: '1:05 in, length unknown. Playing',
      value: undefined,
      max: undefined,
    });
  });
});

describe('how it converts, in plain words', () => {
  const encode = (over: Record<string, unknown> = {}) => ({
    runs_ffmpeg: true,
    conversion: {
      container: 'hls' as const,
      video: { work: 'encode' as const, source_codec: 'hevc', target_codec: 'h264', width: 1920, height: 1080 },
      audio: { work: 'copy' as const, source_codec: 'aac', target_codec: 'aac' },
      encoder: { name: 'h264_videotoolbox', hardware: true, backend: 'video_toolbox' as const },
      speed: 2.3,
      ...over,
    },
  });

  it('says what it converts to, on what, and how fast', () => {
    expect(howLine(encode())).toBe('Converting video to H.264 on the graphics chip at 2.3× speed');
    expect(howLine(encode({ encoder: { name: 'libopenh264', hardware: false, backend: 'software' } }))).toBe(
      'Converting video to H.264 on the processor at 2.3× speed',
    );
    // FFmpeg rests once it's far enough ahead, and then reports no speed.
    expect(howLine(encode({ speed: null }))).toBe('Converting video to H.264 on the graphics chip');
    expect(howLine(encode({ speed: 0.8 }))).toBe('Converting video to H.264 on the graphics chip at 0.8× speed, too slow to keep up');
  });

  it('adds the sound when it is converted too, and names HDR and Dolby Vision work', () => {
    expect(howLine(encode({ audio: { work: 'encode', source_codec: 'truehd', target_codec: 'aac', channels: 2 } }))).toBe(
      'Converting video to H.264 on the graphics chip at 2.3× speed; sound to AAC stereo',
    );
    expect(howLine(encode({ video: { work: 'tone_map', source_codec: 'hevc', target_codec: 'h264' } }))).toBe(
      'Converting HDR video to standard H.264 on the graphics chip at 2.3× speed',
    );
    expect(howLine(encode({ video: { work: 'dolby_vision_rewrite', source_codec: 'hevc', target_codec: 'hevc' }, speed: null }))).toBe(
      'Rewriting Dolby Vision video for this player',
    );
  });

  it('says when only the sound is converted, or nothing at all', () => {
    expect(
      howLine({
        runs_ffmpeg: true,
        conversion: { container: 'hls', video: { work: 'copy' }, audio: { work: 'encode', source_codec: 'eac3', target_codec: 'aac', channels: 6 } },
      }),
    ).toBe('Converting sound to AAC 5.1; video sent as it is');
    expect(howLine({ runs_ffmpeg: true, conversion: { container: 'hls', video: { work: 'copy' }, audio: { work: 'copy' } } })).toBe(
      'Repackaging for streaming; nothing converted',
    );
    expect(howLine({ runs_ffmpeg: true, conversion: { container: 'matroska' } })).toBe('Repackaging; nothing converted');
    expect(howLine({ runs_ffmpeg: false, conversion: null })).toBe('Direct play');
    expect(howLine({ runs_ffmpeg: true, conversion: null })).toBe("Converting (the server didn't say how)");
  });

  it('names codecs and channels as people know them', () => {
    expect(['h264', 'hevc', 'av1', 'eac3', 'truehd', 'ac3', 'aac'].map(codecName)).toEqual([
      'H.264',
      'HEVC',
      'AV1',
      'Dolby Digital Plus',
      'Dolby TrueHD',
      'Dolby Digital',
      'AAC',
    ]);
    expect(codecName('prores')).toBe('PRORES');
    expect(codecName(null)).toBeUndefined();
    expect([1, 2, 6, 8, 4].map(channelsName)).toEqual(['mono', 'stereo', '5.1', '7.1', '4 channels']);
    expect(channelsName(null)).toBeUndefined();
  });
});

describe('the machine (SRV-293)', () => {
  it('says how busy the processor, the server and FFmpeg are, and each graphics chip that reports it', () => {
    expect(resourceLines(RES)).toEqual({
      cpuPercent: 61.5,
      cpu: 'Processor: 62% busy across 4 cores.',
      programs: 'This server itself: 2%. FFmpeg: 2 running, 48%.',
      gpus: ['Apple M2: 12% busy.'],
    });
  });

  it('says "not reported on this server" for graphics that give no figure, and when none are listed', () => {
    const intel = resourceLines({ ...RES, gpus: [{ vendor: 'Intel' }, { model: 'GeForce', vendor: 'NVIDIA', busy_percent: null }] });
    expect(intel?.gpus).toEqual(['Intel graphics: use not reported on this server.', 'GeForce: use not reported on this server.']);
    expect(resourceLines({ ...RES, gpus: [] })?.gpus).toEqual(['Graphics: not reported on this server.']);
  });

  it('says what is missing, and nothing at all when the server sent no reading', () => {
    const bare = resourceLines({ cpu_cores: 1, ffmpeg_processes: 0, gpus: [], read_at: 'x', machine_cpu_percent: null });
    expect(bare).toMatchObject({ cpuPercent: undefined, cpu: 'Processor (1 core): use not reported on this server.', programs: 'FFmpeg: not running.' });
    expect(resourceLines(undefined)).toBeUndefined();
  });
});

describe('the words', () => {
  it('sums up the sessions in one line', () => {
    expect(summaryLine([])).toBe('Nothing is playing.');
    expect(summaryLine([{ runs_ffmpeg: false }])).toBe('1 playing now, none converting.');
    expect(summaryLine([{ runs_ffmpeg: true }, { runs_ffmpeg: false }])).toBe('2 playing now, 1 converting.');
  });

  it('says how full the segment space is', () => {
    expect(bytes(512)).toBe('512 bytes');
    expect(bytes(734_003_200)).toBe('700 MB');
    expect(bytes(1536)).toBe('1.5 KB');
    expect(bytes(17_179_869_184)).toBe('16 GB');
    expect(cacheUse({ used_bytes: 734_003_200, max_bytes: 17_179_869_184, evicted_segments: 12 })).toEqual({
      line: '700 MB of 16 GB used (4%). 12 segments deleted to make room since the server started.',
      percent: 4,
    });
    expect(cacheUse({ used_bytes: 5, max_bytes: 0, evicted_segments: 1 }).line).toContain('1 segment deleted');
    expect(cacheUse({ used_bytes: 0, max_bytes: 10, evicted_segments: 0 }).line).toContain('None deleted');
  });
});
