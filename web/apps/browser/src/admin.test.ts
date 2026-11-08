// WEB-076: the overview's rules, without a DOM. The server is fakeFetch.
import { describe, expect, it } from 'vitest';
import { createApiClient } from '@web/api';
import { bytes, cacheUse, NameBook, NAMES_RETRY_MS, playingFor, readSessions, sessionRow, shortId, summaryLine } from './admin';
import { clip, fakeFetch, films, json, problem, sessionSummary as summary } from './fake-server';

const ORIGIN = 'http://127.0.0.1:8096';
const clientFor = (routes: Parameters<typeof fakeFetch>[0]) => {
  const server = fakeFetch(routes);
  return { client: createApiClient({ baseUrl: ORIGIN, fetch: server.fetch, accessToken: () => 'tok' }), calls: server.calls };
};

const user = (id: string, display_name: string) => ({
  id,
  username: display_name.toLowerCase(),
  display_name,
  role: 'member',
  is_disabled: false,
  has_password: true,
  created_at: '2026-11-07T00:00:00Z',
});
const device = (id: string, name: string, user_id = 'usr_1') => ({
  id,
  user_id,
  profile_id: 'prf_1',
  name,
  platform: 'tvos',
  device_access: 'full',
  last_seen_at: '2026-11-08T10:00:00Z',
  is_revoked: false,
  created_at: '2026-11-07T00:00:00Z',
});

describe('readSessions', () => {
  it('reads every page, and takes the segment space from the first', async () => {
    let page = 0;
    const { client, calls } = clientFor({
      'GET /api/v1/admin/playback-sessions': () =>
        ++page === 1
          ? json(200, { items: [summary()], next_cursor: 'c2', segment_cache: { used_bytes: 10, max_bytes: 100, evicted_segments: 0 } })
          : json(200, { items: [summary({ id: 'ses_2' })], next_cursor: null, segment_cache: { used_bytes: 99, max_bytes: 100, evicted_segments: 0 } }),
    });
    const read = await readSessions(client);
    expect(read.sessions.map((s) => s.id)).toEqual(['ses_1', 'ses_2']);
    expect(read.cache?.used_bytes).toBe(10);
    expect(calls.map((c) => c.path)).toEqual(['/api/v1/admin/playback-sessions?limit=200', '/api/v1/admin/playback-sessions?limit=200&cursor=c2']);
  });

  it('has no segment space when the server has no FFmpeg, and throws the server refusal', async () => {
    const none = clientFor({ 'GET /api/v1/admin/playback-sessions': () => json(200, { items: [], next_cursor: null }) });
    expect((await readSessions(none.client)).cache).toBeUndefined();
    const refused = clientFor({ 'GET /api/v1/admin/playback-sessions': () => problem(403, 'AUTH.FORBIDDEN', "This account can't do that") });
    await expect(readSessions(refused.client)).rejects.toMatchObject({ status: 403 });
  });
});

describe('NameBook', () => {
  const routes = () => ({
    'GET /api/v1/users': () => json(200, { items: [user('usr_1', 'Sam')], next_cursor: null }),
    'GET /api/v1/devices': () => json(200, { items: [device('dev_2', 'Living Room TV')], next_cursor: null }),
    'GET /api/v1/libraries': () => json(200, { items: [films], next_cursor: null }),
    'GET /api/v1/libraries/lib_1/files': () => json(200, { items: [clip], next_cursor: null }),
  });

  it("names a session's account, device and file, asking for everyone's devices", async () => {
    const { client, calls } = clientFor(routes());
    const book = new NameBook(client, () => 0);
    expect(await book.fill([summary()])).toBe(true);
    expect(sessionRow(summary(), book, 0)).toMatchObject({ who: 'Sam', device: 'Living Room TV', what: 'clip.mkv', how: 'Direct play' });
    expect(calls.find((c) => c.path.startsWith('/api/v1/devices'))?.path).toContain('everyone=true');
  });

  it('reads nothing when every name is known, and a missing one at most once every 30 s', async () => {
    let now = 0;
    const { client, calls } = clientFor(routes());
    const book = new NameBook(client, () => now);
    await book.fill([summary()]);
    const after = calls.length;
    await book.fill([summary()]);
    expect(calls.length).toBe(after);

    // A device the list didn't have: read once, then not again until NAMES_RETRY_MS has passed.
    const stranger = summary({ device_id: 'dev_9' });
    now = NAMES_RETRY_MS - 1;
    await book.fill([stranger]);
    expect(calls.length).toBe(after);
    now = NAMES_RETRY_MS;
    await book.fill([stranger]);
    expect(calls.length).toBe(after + 1);
    await book.fill([stranger]);
    expect(calls.length).toBe(after + 1);
  });

  it('leaves a kind the server refuses unknown, and the row shows a short ID', async () => {
    const { client } = clientFor({ ...routes(), 'GET /api/v1/users': () => problem(403, 'AUTH.FORBIDDEN', 'No') });
    const book = new NameBook(client, () => 0);
    await book.fill([summary({ user_id: 'usr_01J9ABCDEFGH' })]);
    expect(sessionRow(summary({ user_id: 'usr_01J9ABCDEFGH' }), book, 0).who).toBe('Account …CDEFGH');
  });
});

describe('the words', () => {
  it('names what is unknown by a short ID, and says how it plays', () => {
    const empty = { users: new Map(), devices: new Map(), files: new Map() };
    const row = sessionRow(summary({ runs_ffmpeg: true, file_id: null, device_id: 'dev_01J9ZZZZZZ' }), empty, Date.parse('2026-11-08T10:05:30Z'));
    expect(row).toEqual({ id: 'ses_1', who: 'Account usr_1', what: 'No file', device: 'Device …ZZZZZZ', how: 'Converting', playingFor: '5 min' });
    expect(shortId('dev_1')).toBe('dev_1');
  });

  it('says how long a session has played', () => {
    const at = Date.parse('2026-11-08T10:00:00Z');
    expect(playingFor('2026-11-08T10:00:00Z', at + 59_000)).toBe('under a minute');
    expect(playingFor('2026-11-08T10:00:00Z', at + 12 * 60_000)).toBe('12 min');
    expect(playingFor('2026-11-08T10:00:00Z', at + 65 * 60_000)).toBe('1 h 5 min');
    expect(playingFor('2026-11-08T10:00:00Z', at + 120 * 60_000)).toBe('2 h');
    expect(playingFor('not a time', at)).toBe('unknown');
  });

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
