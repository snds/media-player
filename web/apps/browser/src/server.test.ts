import { describe, expect, it } from 'vitest';
import { ApiProblem } from '@web/api';
import type { DeviceCaps } from '@web/capabilities';
import { answer, clip, fakeFetch, json, problem } from './fake-server';
import { connect, fileName, listFiles, mediaRefFor, sayError, start, STILL_TESTING_TRIES } from './server';

const ORIGIN = 'http://127.0.0.1:8096';
const caps = { schema_version: 1, surface: 'web', engines: [] } as unknown as DeviceCaps;

describe('mediaRefFor', () => {
  it('gives hls.js urls.play, with the bearer token as a header', () => {
    expect(mediaRefFor(answer(), ORIGIN, 'mse', 'tok-1')).toEqual({
      url: `${ORIGIN}/media/sessions/ses_1/master.m3u8`,
      kind: 'hls',
      headers: { authorization: 'Bearer tok-1' },
    });
  });

  it('with the token as a function, the header follows each refresh: hls.js reads it at every request', () => {
    let token = 'tok-1';
    const ref = mediaRefFor(answer(), ORIGIN, 'mse', () => token);
    expect(Object.entries(ref.headers!)).toEqual([['authorization', 'Bearer tok-1']]);
    token = 'tok-2';
    expect(Object.entries(ref.headers!)).toEqual([['authorization', 'Bearer tok-2']]);
  });

  it('gives native HLS the signed link, since the element sends no header', () => {
    expect(mediaRefFor(answer(), ORIGIN, 'native-hls', 'tok-1')).toEqual({
      url: `${ORIGIN}/media/sessions/ses_1/master.m3u8?sig=mps_A.B.C`,
      kind: 'hls',
    });
  });

  it('gives a plain file the signed link too', () => {
    const file = answer({ urls: { ...answer().urls!, kind: 'file', play: '/media/files/f1', signed_play: '/media/files/f1?sig=x' } });
    expect(mediaRefFor(file, ORIGIN, 'mse', 'tok-1')).toEqual({ url: `${ORIGIN}/media/files/f1?sig=x`, kind: 'file' });
  });

  it('never puts the token in a URL', () => {
    for (const engine of ['mse', 'native-hls', 'html5']) {
      expect(mediaRefFor(answer(), ORIGIN, engine, 'tok-1').url).not.toContain('tok-1');
    }
  });

  it('refuses an answer that started nothing', () => {
    const nothing = answer({ status: 'unplayable', mode: null });
    delete (nothing as { urls?: unknown }).urls;
    expect(() => mediaRefFor(nothing, ORIGIN, 'mse', 'tok-1')).toThrow(/started nothing/);
  });
});

describe('start', () => {
  it('sends the report, and waits out a server still testing what it can do', async () => {
    let tries = 0;
    const { fetch, calls } = fakeFetch({
      'POST /api/v1/playback/sessions': () =>
        ++tries < 3 ? problem(503, 'PLAYBACK.STILL_TESTING', 'Still testing') : json(201, answer(), { location: '/api/v1/playback/sessions/ses_1' }),
    });
    const server = connect(ORIGIN, fetch);
    server.setToken('tok-1');
    const waits: number[] = [];
    const result = await start(server.client, 'file_1', caps, { sleep: async (ms) => void waits.push(ms) });
    expect(result.started).toBe(true);
    expect(waits).toEqual([1000, 1000]);
    expect(calls).toHaveLength(3);
    expect(calls[0]).toMatchObject({ authorization: 'Bearer tok-1', body: { file_id: 'file_1', capabilities: caps } });
  });

  it('gives up after a minute of tries', async () => {
    const { fetch, calls } = fakeFetch({ 'POST /api/v1/playback/sessions': () => problem(503, 'PLAYBACK.STILL_TESTING', 'Still testing') });
    const server = connect(ORIGIN, fetch);
    await expect(start(server.client, 'file_1', caps, { sleep: async () => {} })).rejects.toBeInstanceOf(ApiProblem);
    expect(calls).toHaveLength(STILL_TESTING_TRIES);
  });

  it("doesn't retry any other problem", async () => {
    const { fetch, calls } = fakeFetch({ 'POST /api/v1/playback/sessions': () => problem(503, 'PLAYBACK.FILE_SLOW', 'Slow') });
    const server = connect(ORIGIN, fetch);
    await expect(start(server.client, 'file_1', caps, { sleep: async () => {} })).rejects.toThrow('Slow');
    expect(calls).toHaveLength(1);
  });
});

describe('listFiles', () => {
  it('follows next_cursor to the last page', async () => {
    const { fetch, calls } = fakeFetch({
      'GET /api/v1/libraries/lib_1/files': (request) =>
        new URL(request.url).searchParams.get('cursor') === 'c2'
          ? json(200, { items: [{ ...clip, id: 'file_2' }], next_cursor: null })
          : json(200, { items: [clip], next_cursor: 'c2' }),
    });
    const files = await listFiles(connect(ORIGIN, fetch).client, 'lib_1');
    expect(files.map((f) => f.id)).toEqual(['file_1', 'file_2']);
    expect(calls.map((c) => c.path)).toEqual(['/api/v1/libraries/lib_1/files?limit=200', '/api/v1/libraries/lib_1/files?limit=200&cursor=c2']);
  });
});

describe('words for the screen', () => {
  it("shows a problem's title, never its detail for admins", () => {
    const error = new ApiProblem(401, { type: 'urn:x', status: 401, code: 'AUTH.BAD', title: 'Wrong username or password', detail: 'for admins only' } as never);
    expect(sayError(error)).toBe('Wrong username or password');
  });

  it("names a file without its folders", () => {
    expect(fileName(clip)).toBe('clip.mkv');
    expect(fileName({ relative_path: 'a\\b\\c.mp4' })).toBe('c.mp4');
  });

  it('names a file with no path, as anyone but an admin gets it, without making one up', () => {
    const noPath = { ...clip, relative_path: null };
    expect(fileName(noPath, 'The Quiet Hill')).toBe('The Quiet Hill');
    expect(fileName(noPath)).toBe('Video file (matroska, 0:06)');
    expect(fileName({ ...noPath, duration_ms: 5_400_000 })).toBe('Video file (matroska, 1:30:00)');
    expect(fileName({ relative_path: null, container: null, duration_ms: null })).toBe('Video file');
    expect(fileName({})).toBe('Video file');
  });
});
