import { describe, expect, it } from 'vitest';
import type { components } from '@web/api';
import { fakeFetch, json, problem, tokens } from './fake-server';
import { fakeLocks, manualTime, memoryStorage } from './fake-session';
import { OWNER_WAIT_MS, REFRESH_EARLY_MS, SessionKeeper, STORAGE_KEY, type EndReason, type KeeperOptions, type StorageLike } from './session';

const ORIGIN = 'http://127.0.0.1:8096';
const scope = { serverId: 'srv_1', userId: 'usr_1', profileId: 'prf_1' };

type Routes = Parameters<typeof fakeFetch>[0];

const pair = (n: number, overrides: Partial<components['schemas']['TokenSet']> = {}) => ({
  ...tokens,
  access_token: `tok-${n}`,
  refresh_token: `ref-${n}`,
  ...overrides,
});

/** A server whose refresh hands out tok-2/ref-2, tok-3/ref-3, … and counts the swaps. */
function serverWith(routes: Routes = {}) {
  let next = 2;
  const refreshes: string[] = [];
  const server = fakeFetch({
    'POST /api/v1/auth/password': () => json(200, pair(1)),
    'POST /api/v1/auth/refresh': (_r, body) => {
      refreshes.push((body as { refresh_token: string }).refresh_token);
      return json(200, pair(next++));
    },
    'POST /api/v1/auth/sign-out': () => new Response(null, { status: 204 }),
    'GET /api/v1/libraries': () => json(200, { items: [], next_cursor: null }),
    ...routes,
  });
  return { ...server, refreshes };
}

function keeper(server: { fetch: typeof fetch }, extra: Partial<KeeperOptions> = {}) {
  const ended: [EndReason, unknown][] = [];
  const k = new SessionKeeper({
    origin: ORIGIN,
    fetch: server.fetch,
    onEnded: (reason, s) => ended.push([reason, s]),
    ...extra,
  });
  return { k, ended };
}

const saved = (storage: StorageLike) => JSON.parse(storage.getItem(STORAGE_KEY) ?? 'null') as Record<string, unknown> | null;

describe('where the tokens live', () => {
  it('keeps the refresh token and device in this tab, and the access token only in memory', async () => {
    const storage = memoryStorage();
    const { k } = keeper(serverWith(), { storage });
    await k.signIn('owner', 'a passphrase');
    expect(saved(storage)).toEqual({ v: 1, refreshToken: 'ref-1', deviceId: 'dev_1' });
    expect(storage.getItem(STORAGE_KEY)).not.toContain('tok-1');
    expect(k.token()).toBe('tok-1');
  });

  it('refuses an answer with no refresh token, and keeps nothing from it', async () => {
    const storage = memoryStorage();
    const noRefresh: Partial<components['schemas']['TokenSet']> = pair(1);
    delete noRefresh.refresh_token;
    const { k } = keeper(serverWith({ 'POST /api/v1/auth/password': () => json(200, noRefresh) }), { storage });
    await expect(k.signIn('owner', 'a passphrase')).rejects.toThrow('no refresh token');
    expect(saved(storage)).toBeNull();
    expect(k.hasSaved()).toBe(false);
  });

  it('never puts a token in a URL', async () => {
    const time = manualTime();
    const server = serverWith();
    const { k } = keeper(server, { storage: memoryStorage(), ...time });
    await k.signIn('owner', 'a passphrase');
    await k.refresh();
    await k.client.GET('/api/v1/libraries');
    await k.signOut();
    for (const c of server.calls) expect(c.path).not.toMatch(/tok-|ref-/);
  });

  it('without storage, a reload has nothing to pick up', async () => {
    const server = serverWith();
    const { k } = keeper(server);
    await k.signIn('owner', 'a passphrase');
    const { k: reloaded } = keeper(server);
    expect(reloaded.hasSaved()).toBe(false);
    expect(await reloaded.resume()).toEqual({ result: 'none' });
  });

  it('ignores a saved value it does not recognise', async () => {
    const storage = memoryStorage();
    storage.setItem(STORAGE_KEY, '{"v":2,"refreshToken":"x","deviceId":"d"}');
    const server = serverWith();
    const { k } = keeper(server, { storage });
    expect(await k.resume()).toEqual({ result: 'none' });
    expect(server.refreshes).toEqual([]);
  });
});

describe('a reload keeps the sign-in', () => {
  it('swaps the saved refresh token for a new pair, and saves the new one at once', async () => {
    const storage = memoryStorage();
    const server = serverWith();
    const { k } = keeper(server, { storage });
    await k.signIn('owner', 'a passphrase');
    k.setScope(scope);

    const { k: reloaded } = keeper(server, { storage });
    expect(reloaded.hasSaved()).toBe(true);
    const outcome = await reloaded.resume();
    expect(outcome).toMatchObject({ result: 'resumed', tokens: { access_token: 'tok-2' } });
    expect(server.refreshes).toEqual(['ref-1']);
    expect(reloaded.token()).toBe('tok-2');
    // The scope comes through the swap, so the cache stays the same one.
    expect(saved(storage)).toEqual({ v: 1, refreshToken: 'ref-2', deviceId: 'dev_1', scope });
    expect(reloaded.scope).toEqual(scope);
  });

  it('keeps the scope through every refresh', async () => {
    const storage = memoryStorage();
    const { k } = keeper(serverWith(), { storage });
    await k.signIn('owner', 'a passphrase');
    k.setScope(scope);
    await k.refresh();
    await k.refresh();
    expect(saved(storage)).toMatchObject({ refreshToken: 'ref-3', scope });
  });

  it('a refused saved sign-in ends, deletes what was saved, and names the scope to clear, without onEnded', async () => {
    const storage = memoryStorage();
    storage.setItem(STORAGE_KEY, JSON.stringify({ v: 1, refreshToken: 'ref-old', deviceId: 'dev_1', scope }));
    const server = serverWith({ 'POST /api/v1/auth/refresh': () => problem(401, 'AUTH.TOKEN_REVOKED', 'Signed out') });
    const { k, ended } = keeper(server, { storage });
    expect(await k.resume()).toEqual({ result: 'ended', reason: 'revoked', scope });
    expect(storage.getItem(STORAGE_KEY)).toBeNull();
    expect(k.signedIn).toBe(false);
    expect(ended).toEqual([]);
  });

  it('an unknown or run-out refresh token ends too, as "ended"', async () => {
    for (const code of ['AUTH.TOKEN_INVALID', 'AUTH.TOKEN_EXPIRED']) {
      const storage = memoryStorage();
      storage.setItem(STORAGE_KEY, JSON.stringify({ v: 1, refreshToken: 'ref-old', deviceId: 'dev_1' }));
      const { k } = keeper(serverWith({ 'POST /api/v1/auth/refresh': () => problem(401, code, 'No') }), { storage });
      expect(await k.resume()).toEqual({ result: 'ended', reason: 'ended', scope: undefined });
    }
  });

  it('a server that is down or unreachable keeps the saved sign-in for a retry', async () => {
    const storage = memoryStorage();
    const value = JSON.stringify({ v: 1, refreshToken: 'ref-1', deviceId: 'dev_1' });
    storage.setItem(STORAGE_KEY, value);
    const locks = fakeLocks();
    const down = keeper(serverWith({ 'POST /api/v1/auth/refresh': () => problem(503, 'SERVER.BUSY', 'Busy') }), { storage, locks });
    await expect(down.k.resume()).rejects.toThrow('Busy');
    const offline = keeper({ fetch: (() => Promise.reject(new TypeError('Failed to fetch'))) as typeof fetch }, { storage, locks });
    await expect(offline.k.resume()).rejects.toThrow('Failed to fetch');
    expect(storage.getItem(STORAGE_KEY)).toBe(value);
    // And let go of the lock, so trying again works.
    await expect.poll(() => locks.held.size).toBe(0);
    expect(await keeper(serverWith(), { storage, locks }).k.resume()).toMatchObject({ result: 'resumed' });
  });
});

describe('a duplicated tab never reuses the refresh token', () => {
  it('drops a copy whose tab is still open, without touching the server', async () => {
    const locks = fakeLocks();
    const time = manualTime();
    const server = serverWith();
    const first = memoryStorage();
    const { k } = keeper(server, { storage: first, locks, ...time });
    await k.signIn('owner', 'a passphrase');
    expect(locks.held.has('mp-session:dev_1')).toBe(true);

    // Duplicating a tab copies its sessionStorage.
    const copy = memoryStorage();
    copy.setItem(STORAGE_KEY, first.getItem(STORAGE_KEY)!);
    const { k: twin } = keeper(server, { storage: copy, locks, ...time });
    const outcome = twin.resume();
    time.advance(OWNER_WAIT_MS);
    expect(await outcome).toEqual({ result: 'none' });
    expect(copy.getItem(STORAGE_KEY)).toBeNull();
    expect(first.getItem(STORAGE_KEY)).not.toBeNull();
    expect(server.refreshes).toEqual([]);
  });

  it('a reload waits for the page it replaces to let go, then resumes', async () => {
    const locks = fakeLocks();
    const time = manualTime();
    const storage = memoryStorage();
    const server = serverWith();
    const { k } = keeper(server, { storage, locks, ...time });
    await k.signIn('owner', 'a passphrase');
    const { k: reloaded } = keeper(server, { storage, locks, ...time });
    const outcome = reloaded.resume();
    // The old page goes away a moment later, and the browser lets go of its locks.
    time.advance(OWNER_WAIT_MS / 2);
    (k as unknown as { dropOwner(): void }).dropOwner();
    expect(await outcome).toMatchObject({ result: 'resumed' });
    expect(server.refreshes).toEqual(['ref-1']);
  });
});

describe('the access token is swapped before it runs out', () => {
  it('on a timer a minute before it expires', async () => {
    const time = manualTime();
    const server = serverWith();
    const { k } = keeper(server, { storage: memoryStorage(), ...time });
    await k.signIn('owner', 'a passphrase');
    expect(time.pending()).toEqual([900_000 - REFRESH_EARLY_MS]);
    time.advance(900_000 - REFRESH_EARLY_MS - 1);
    expect(server.refreshes).toEqual([]);
    time.advance(1);
    await expect.poll(() => k.token()).toBe('tok-2');
    expect(server.refreshes).toEqual(['ref-1']);
    // And the next one is set for the new token.
    expect(time.pending()).toEqual([900_000 - REFRESH_EARLY_MS]);
  });

  it('before a call, when the timer slept through it (a tab in the background)', async () => {
    let now = 0;
    const server = serverWith();
    const { k } = keeper(server, { now: () => now, setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    now = 900_000 - REFRESH_EARLY_MS;
    await k.client.GET('/api/v1/libraries');
    expect(server.refreshes).toEqual(['ref-1']);
    expect(server.calls.at(-1)).toMatchObject({ path: '/api/v1/libraries', authorization: 'Bearer tok-2' });
  });

  it('not while it still has more than a minute left', async () => {
    let now = 0;
    const server = serverWith();
    const { k } = keeper(server, { now: () => now, setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    now = 900_000 - REFRESH_EARLY_MS - 1;
    await k.client.GET('/api/v1/libraries');
    expect(server.refreshes).toEqual([]);
  });
});

describe('a 401 AUTH.TOKEN_EXPIRED', () => {
  const expiredFor = (stale: string, then: () => Response) => (request: Request) =>
    request.headers.get('authorization') === `Bearer ${stale}` ? problem(401, 'AUTH.TOKEN_EXPIRED', 'Expired') : then();

  it('swaps once and sends the call again, body and all, with the new token', async () => {
    const server = serverWith({
      'POST /api/v1/playback/sessions': expiredFor('tok-1', () => json(201, { ok: true })),
    });
    const { k } = keeper(server, { setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    const { response } = await k.client.POST('/api/v1/playback/sessions', { body: { file_id: 'file_1', capabilities: {} } });
    expect(response.status).toBe(201);
    const starts = server.calls.filter((c) => c.path === '/api/v1/playback/sessions');
    expect(starts.map((c) => c.authorization)).toEqual(['Bearer tok-1', 'Bearer tok-2']);
    expect(starts[1]!.body).toEqual({ file_id: 'file_1', capabilities: {} });
    expect(server.refreshes).toEqual(['ref-1']);
  });

  it('many calls failing at once share one swap', async () => {
    const server = serverWith({ 'GET /api/v1/libraries': expiredFor('tok-1', () => json(200, { items: [], next_cursor: null })) });
    const { k } = keeper(server, { setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    const answers = await Promise.all([1, 2, 3, 4, 5].map(() => k.client.GET('/api/v1/libraries')));
    expect(answers.map((a) => a.response.status)).toEqual([200, 200, 200, 200, 200]);
    expect(server.refreshes).toEqual(['ref-1']);
  });

  it('a call that comes back after another already swapped uses the new token, without a second swap', async () => {
    let release!: () => void;
    const gate = new Promise<void>((r) => (release = r));
    const server = serverWith({
      'GET /api/v1/libraries/slow/files': async (request) => {
        await gate;
        return expiredFor('tok-1', () => json(200, { items: [], next_cursor: null }))(request);
      },
      'GET /api/v1/libraries': expiredFor('tok-1', () => json(200, { items: [], next_cursor: null })),
    });
    const { k } = keeper(server, { setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    const slow = k.client.GET('/api/v1/libraries/{library_id}/files', { params: { path: { library_id: 'slow' } } });
    await k.client.GET('/api/v1/libraries');
    release();
    expect((await slow).response.status).toBe(200);
    expect(server.refreshes).toEqual(['ref-1']);
  });

  it('tries only once: a second 401 is the answer', async () => {
    const server = serverWith({ 'GET /api/v1/libraries': () => problem(401, 'AUTH.TOKEN_EXPIRED', 'Expired') });
    const { k } = keeper(server, { setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    const { response } = await k.client.GET('/api/v1/libraries');
    expect(response.status).toBe(401);
    expect(server.calls.filter((c) => c.path === '/api/v1/libraries')).toHaveLength(2);
    expect(server.refreshes).toEqual(['ref-1']);
  });

  it('other 401s are passed on as they are, with no swap', async () => {
    const server = serverWith({ 'GET /api/v1/libraries': () => problem(401, 'AUTH.TOKEN_INVALID', 'Unknown token') });
    const { k, ended } = keeper(server, { setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    expect((await k.client.GET('/api/v1/libraries')).response.status).toBe(401);
    expect(server.refreshes).toEqual([]);
    expect(ended).toEqual([]);
  });

  it('when the swap is refused, the sign-in ends and the 401 is the answer', async () => {
    const storage = memoryStorage();
    const server = serverWith({
      'GET /api/v1/libraries': () => problem(401, 'AUTH.TOKEN_EXPIRED', 'Expired'),
      'POST /api/v1/auth/refresh': () => problem(401, 'AUTH.TOKEN_REVOKED', 'Signed out'),
    });
    const { k, ended } = keeper(server, { storage, setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    k.setScope(scope);
    expect((await k.client.GET('/api/v1/libraries')).response.status).toBe(401);
    expect(ended).toEqual([['revoked', scope]]);
    expect(storage.getItem(STORAGE_KEY)).toBeNull();
  });
});

describe('a revoked device', () => {
  it('any call answered AUTH.TOKEN_REVOKED ends the sign-in once, naming the scope to clear', async () => {
    const storage = memoryStorage();
    const server = serverWith({ 'GET /api/v1/libraries': () => problem(401, 'AUTH.TOKEN_REVOKED', 'Signed out') });
    const { k, ended } = keeper(server, { storage, setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    k.setScope(scope);
    await Promise.all([k.client.GET('/api/v1/libraries'), k.client.GET('/api/v1/libraries')]);
    expect(ended).toEqual([['revoked', scope]]);
    expect(k.token()).toBeUndefined();
    expect(k.signedIn).toBe(false);
    expect(storage.getItem(STORAGE_KEY)).toBeNull();
    expect(server.refreshes).toEqual([]);
  });

  it('a refresh on the timer that is refused ends it too', async () => {
    const time = manualTime();
    const server = serverWith({ 'POST /api/v1/auth/refresh': () => problem(401, 'AUTH.TOKEN_REVOKED', 'Signed out') });
    const { k, ended } = keeper(server, { storage: memoryStorage(), ...time });
    await k.signIn('owner', 'a passphrase');
    time.advance(900_000);
    await expect.poll(() => ended.length).toBe(1);
    expect(ended[0]![0]).toBe('revoked');
  });

  it('a refresh that fails for a passing reason keeps the sign-in', async () => {
    const time = manualTime();
    const storage = memoryStorage();
    const server = serverWith({ 'POST /api/v1/auth/refresh': () => problem(503, 'SERVER.BUSY', 'Busy') });
    const { k, ended } = keeper(server, { storage, ...time });
    await k.signIn('owner', 'a passphrase');
    await expect(k.refresh()).rejects.toThrow('Busy');
    expect(ended).toEqual([]);
    expect(k.token()).toBe('tok-1');
    expect(saved(storage)).toMatchObject({ refreshToken: 'ref-1' });
  });
});

describe('signing out', () => {
  it('revokes on the server with the bearer token, then forgets everything here', async () => {
    const storage = memoryStorage();
    const locks = fakeLocks();
    const time = manualTime();
    const server = serverWith();
    const { k, ended } = keeper(server, { storage, locks, ...time });
    await k.signIn('owner', 'a passphrase');
    await k.signOut();
    expect(server.calls.at(-1)).toMatchObject({ method: 'POST', path: '/api/v1/auth/sign-out', authorization: 'Bearer tok-1' });
    expect(storage.getItem(STORAGE_KEY)).toBeNull();
    expect(k.token()).toBeUndefined();
    await expect.poll(() => locks.held.size).toBe(0);
    expect(time.pending()).toEqual([]);
    expect(ended).toEqual([]);
  });

  it('forgets here even when the server is unreachable or says the device is already revoked', async () => {
    for (const route of [() => Promise.reject(new TypeError('Failed to fetch')), () => problem(401, 'AUTH.TOKEN_REVOKED', 'Signed out')]) {
      const storage = memoryStorage();
      const { k, ended } = keeper(serverWith({ 'POST /api/v1/auth/sign-out': route as () => Response }), { storage, setTimer: () => () => {} });
      await k.signIn('owner', 'a passphrase');
      await k.signOut();
      expect(storage.getItem(STORAGE_KEY)).toBeNull();
      expect(ended).toEqual([]);
    }
  });

  it('a refresh answer that lands after signing out is dropped', async () => {
    let release!: () => void;
    const gate = new Promise<void>((r) => (release = r));
    const storage = memoryStorage();
    const server = serverWith({ 'POST /api/v1/auth/refresh': async () => (await gate, json(200, pair(9))) });
    const { k } = keeper(server, { storage, setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    const late = k.refresh();
    await k.signOut();
    release();
    await expect(late).rejects.toThrow();
    expect(k.token()).toBeUndefined();
    expect(storage.getItem(STORAGE_KEY)).toBeNull();
  });
});
