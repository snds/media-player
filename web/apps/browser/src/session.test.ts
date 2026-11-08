import { describe, expect, it } from 'vitest';
import { accessOnly, cookieServer, json, problem, tokens } from './fake-server';
import { fakeLocks, manualTime, memoryStorage } from './fake-session';
import { CookieRefused, OLD_STORAGE_KEY, REFRESH_EARLY_MS, REFRESH_LOCK, SessionKeeper, type EndReason, type KeeperOptions } from './session';

const ORIGIN = 'http://127.0.0.1:8096';
const scope = { serverId: 'srv_1', userId: 'usr_1', profileId: 'prf_1' };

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

const refreshCalls = (server: ReturnType<typeof cookieServer>) => server.calls.filter((c) => c.path === '/api/v1/auth/refresh');

describe('where the tokens live', () => {
  it('asks for the refresh token as a cookie, keeps the access token only in memory, and stores nothing', async () => {
    const storage = memoryStorage();
    const server = cookieServer();
    const { k } = keeper(server, { storage });
    await k.signIn('owner', 'a passphrase');
    expect(server.calls[0]).toMatchObject({ path: '/api/v1/auth/password', transport: 'cookie', authorization: null });
    expect(server.jar).toEqual({ value: 'mpr_1', keep: 'cookie' });
    expect(k.token()).toBe('tok-1');
    expect(storage.map.size).toBe(0);
  });

  it('a shared computer asks for a cookie that ends when the browser closes', async () => {
    const server = cookieServer();
    const { k } = keeper(server);
    await k.signIn('owner', 'a passphrase', true);
    expect(server.calls[0]).toMatchObject({ transport: 'session-cookie' });
    expect(server.jar.keep).toBe('session-cookie');
  });

  it("deletes the old stopgap's saved refresh token as soon as it starts, and nothing else", () => {
    const storage = memoryStorage();
    storage.setItem(OLD_STORAGE_KEY, JSON.stringify({ v: 1, refreshToken: 'mpr_old', deviceId: 'dev_1' }));
    storage.setItem('other', 'kept');
    keeper(cookieServer(), { storage });
    expect(storage.getItem(OLD_STORAGE_KEY)).toBeNull();
    expect(storage.getItem('other')).toBe('kept');
  });

  it('refuses a sign-in answer that carries a refresh token, and keeps nothing from it', async () => {
    const server = cookieServer({ 'POST /api/v1/auth/password': () => json(200, tokens) });
    const { k } = keeper(server);
    await expect(k.signIn('owner', 'a passphrase')).rejects.toThrow('refresh token where this page can read it');
    expect(k.signedIn).toBe(false);
    expect(k.token()).toBeUndefined();
  });

  it('refuses a refresh answer that carries a refresh token too', async () => {
    const server = cookieServer({ 'POST /api/v1/auth/refresh': () => json(200, { ...tokens, access_token: 'tok-9' }) });
    const { k } = keeper(server, { setTimer: () => () => {} });
    await expect(k.resume()).rejects.toThrow('refresh token where this page can read it');
    expect(k.signedIn).toBe(false);
    expect(k.token()).toBeUndefined();
  });

  it('refreshes with the header and no body or bearer token, and never puts a token in a URL', async () => {
    const time = manualTime();
    const server = cookieServer({ 'GET /api/v1/libraries': () => json(200, { items: [], next_cursor: null }) });
    const { k } = keeper(server, time);
    await k.signIn('owner', 'a passphrase');
    await k.refresh();
    await k.client.GET('/api/v1/libraries');
    await k.signOut();
    expect(refreshCalls(server)).toEqual([{ method: 'POST', path: '/api/v1/auth/refresh', authorization: null, transport: 'cookie', body: undefined }]);
    for (const c of server.calls) expect(c.path).not.toMatch(/tok-|mpr_/);
  });
});

describe('a reload or a new tab picks the sign-in up from the cookie', () => {
  it('swaps the cookie for a new pair', async () => {
    const server = cookieServer();
    const { k } = keeper(server, { setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');

    const { k: reloaded } = keeper(server, { setTimer: () => () => {} });
    expect(reloaded.signedIn).toBe(false);
    expect(await reloaded.resume()).toMatchObject({ result: 'resumed', tokens: { access_token: 'tok-2' } });
    expect(server.refreshes).toEqual(['mpr_1']);
    expect(server.jar.value).toBe('mpr_2');
    expect(reloaded.token()).toBe('tok-2');
    expect(reloaded.signedIn).toBe(true);
  });

  it('with no cookie, there is nothing to pick up, and nothing to say', async () => {
    const server = cookieServer();
    const { k, ended } = keeper(server);
    expect(await k.resume()).toEqual({ result: 'none' });
    expect(k.signedIn).toBe(false);
    expect(ended).toEqual([]);
  });

  it('a revoked device ends, as "revoked", without onEnded', async () => {
    const server = cookieServer({ 'POST /api/v1/auth/refresh': () => problem(401, 'AUTH.TOKEN_REVOKED', 'Signed out') });
    const { k, ended } = keeper(server);
    expect(await k.resume()).toEqual({ result: 'ended', reason: 'revoked' });
    expect(k.signedIn).toBe(false);
    expect(ended).toEqual([]);
  });

  it('a run-out refresh token ends too, as "ended"', async () => {
    const server = cookieServer({ 'POST /api/v1/auth/refresh': () => problem(401, 'AUTH.TOKEN_EXPIRED', 'Run out') });
    expect(await keeper(server).k.resume()).toEqual({ result: 'ended', reason: 'ended' });
  });

  it('a server that is down or unreachable throws, for a retry', async () => {
    const down = keeper(cookieServer({ 'POST /api/v1/auth/refresh': () => problem(503, 'SERVER.BUSY', 'Busy') }));
    await expect(down.k.resume()).rejects.toThrow('Busy');
    expect(down.k.signedIn).toBe(false);
    const offline = keeper({ fetch: (() => Promise.reject(new TypeError('Failed to fetch'))) as typeof fetch });
    await expect(offline.k.resume()).rejects.toThrow('Failed to fetch');
    expect(down.ended).toEqual([]);
  });

  it('a refused cookie (AUTH.COOKIE_REFUSED) says to reload, and ends nothing', async () => {
    const server = cookieServer({ 'POST /api/v1/auth/refresh': () => problem(403, 'AUTH.COOKIE_REFUSED', "This request can't use the sign-in cookie.") });
    const { k, ended } = keeper(server);
    const failure = await k.resume().catch((e: unknown) => e);
    expect(failure).toBeInstanceOf(CookieRefused);
    expect(String(failure)).toContain('Reload the page');
    expect(ended).toEqual([]);
  });

  it('keeps the scope through every refresh, in memory', async () => {
    const server = cookieServer();
    const { k } = keeper(server, { setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    k.setScope(scope);
    await k.refresh();
    await k.refresh();
    expect(k.scope).toEqual(scope);
    expect(server.refreshes).toEqual(['mpr_1', 'mpr_2']);
  });
});

describe('tabs share one cookie, so no two ever swap it at once', () => {
  /** A refresh that takes a moment, and treats a cookie that comes back as theft, as the server does. */
  function slowServer() {
    const used = new Set<string>();
    const jar: { value?: string } = {};
    let next = 2;
    const server = cookieServer(
      {
        'POST /api/v1/auth/refresh': async () => {
          const sent = jar.value;
          await new Promise((resolve) => setTimeout(resolve, 5));
          if (!sent) return problem(401, 'AUTH.TOKEN_INVALID', 'No');
          if (used.has(sent)) return (delete jar.value, problem(401, 'AUTH.TOKEN_REVOKED', 'Reused'));
          used.add(sent);
          const n = next++;
          jar.value = `mpr_${n}`;
          return json(200, accessOnly(n));
        },
      },
      jar,
    );
    return { ...server, used };
  }

  it('two tabs starting together each get their own pair, one after the other', async () => {
    const server = slowServer();
    const locks = fakeLocks();
    const quiet = { setTimer: () => () => {}, locks };
    await keeper(server, quiet).k.signIn('owner', 'a passphrase');
    const [a, b] = [keeper(server, quiet).k, keeper(server, quiet).k];
    const outcomes = await Promise.all([a.resume(), b.resume()]);
    expect(outcomes.map((o) => o.result)).toEqual(['resumed', 'resumed']);
    expect([...server.used]).toEqual(['mpr_1', 'mpr_2']);
    expect(new Set([a.token(), b.token()]).size).toBe(2);
  });

  it('sign-in and sign-out wait for a swap running in another tab', async () => {
    const server = cookieServer();
    const locks = fakeLocks();
    const { k } = keeper(server, { setTimer: () => () => {}, locks });
    await k.signIn('owner', 'a passphrase');
    let release!: () => void;
    // Another tab holds the lock, mid-swap.
    void locks.request(REFRESH_LOCK, () => new Promise<void>((r) => (release = r)));
    const out = k.signOut();
    const signIn = keeper(server, { locks }).k.signIn('owner', 'a passphrase');
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(server.calls.map((c) => c.path)).toEqual(['/api/v1/auth/password']);
    release();
    await out;
    await signIn;
    expect(server.calls.map((c) => c.path)).toEqual(['/api/v1/auth/password', '/api/v1/auth/sign-out', '/api/v1/auth/password']);
  });
});

describe('the access token is swapped before it runs out', () => {
  it('on a timer a minute before it expires', async () => {
    const time = manualTime();
    const server = cookieServer();
    const { k } = keeper(server, time);
    await k.signIn('owner', 'a passphrase');
    expect(time.pending()).toEqual([900_000 - REFRESH_EARLY_MS]);
    time.advance(900_000 - REFRESH_EARLY_MS - 1);
    expect(server.refreshes).toEqual([]);
    time.advance(1);
    await expect.poll(() => k.token()).toBe('tok-2');
    expect(server.refreshes).toEqual(['mpr_1']);
    // And the next one is set for the new token.
    expect(time.pending()).toEqual([900_000 - REFRESH_EARLY_MS]);
  });

  it('before a call, when the timer slept through it (a tab in the background)', async () => {
    let now = 0;
    const server = cookieServer({ 'GET /api/v1/libraries': () => json(200, { items: [], next_cursor: null }) });
    const { k } = keeper(server, { now: () => now, setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    now = 900_000 - REFRESH_EARLY_MS;
    await k.client.GET('/api/v1/libraries');
    expect(server.refreshes).toEqual(['mpr_1']);
    expect(server.calls.at(-1)).toMatchObject({ path: '/api/v1/libraries', authorization: 'Bearer tok-2' });
  });

  it('not while it still has more than a minute left', async () => {
    let now = 0;
    const server = cookieServer({ 'GET /api/v1/libraries': () => json(200, { items: [], next_cursor: null }) });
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
    const server = cookieServer({
      'POST /api/v1/playback/sessions': expiredFor('tok-1', () => json(201, { ok: true })),
    });
    const { k } = keeper(server, { setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    const { response } = await k.client.POST('/api/v1/playback/sessions', { body: { file_id: 'file_1', capabilities: {} } });
    expect(response.status).toBe(201);
    const starts = server.calls.filter((c) => c.path === '/api/v1/playback/sessions');
    expect(starts.map((c) => c.authorization)).toEqual(['Bearer tok-1', 'Bearer tok-2']);
    expect(starts[1]!.body).toEqual({ file_id: 'file_1', capabilities: {} });
    expect(server.refreshes).toEqual(['mpr_1']);
  });

  it('AUTH.TOKEN_INVALID for its own token (another tab swapped the shared cookie) swaps too, and sends again', async () => {
    const server = cookieServer({
      'POST /api/v1/events/tickets': (request) =>
        request.headers.get('authorization') === 'Bearer tok-1' ? problem(401, 'AUTH.TOKEN_INVALID', 'Not signed in') : json(201, { ok: true }),
    });
    const { k, ended } = keeper(server, { setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    const { response } = await k.client.POST('/api/v1/events/tickets');
    expect(response.status).toBe(201);
    expect(server.calls.filter((c) => c.path === '/api/v1/events/tickets').map((c) => c.authorization)).toEqual(['Bearer tok-1', 'Bearer tok-2']);
    expect(server.refreshes).toEqual(['mpr_1']);
    expect(ended).toEqual([]);
  });

  it('many calls failing at once share one swap', async () => {
    const server = cookieServer({ 'GET /api/v1/libraries': expiredFor('tok-1', () => json(200, { items: [], next_cursor: null })) });
    const { k } = keeper(server, { setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    const answers = await Promise.all([1, 2, 3, 4, 5].map(() => k.client.GET('/api/v1/libraries')));
    expect(answers.map((a) => a.response.status)).toEqual([200, 200, 200, 200, 200]);
    expect(server.refreshes).toEqual(['mpr_1']);
  });

  it('a call that comes back after another already swapped uses the new token, without a second swap', async () => {
    let release!: () => void;
    const gate = new Promise<void>((r) => (release = r));
    const server = cookieServer({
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
    expect(server.refreshes).toEqual(['mpr_1']);
  });

  it('tries only once: a second 401 is the answer', async () => {
    const server = cookieServer({ 'GET /api/v1/libraries': () => problem(401, 'AUTH.TOKEN_EXPIRED', 'Expired') });
    const { k } = keeper(server, { setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    const { response } = await k.client.GET('/api/v1/libraries');
    expect(response.status).toBe(401);
    expect(server.calls.filter((c) => c.path === '/api/v1/libraries')).toHaveLength(2);
    expect(server.refreshes).toEqual(['mpr_1']);
  });

  it('other 401s are passed on as they are, with no swap', async () => {
    const server = cookieServer({ 'GET /api/v1/libraries': () => problem(401, 'AUTH.SOMETHING_ELSE', 'Some other refusal') });
    const { k, ended } = keeper(server, { setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    expect((await k.client.GET('/api/v1/libraries')).response.status).toBe(401);
    expect(server.refreshes).toEqual([]);
    expect(ended).toEqual([]);
  });

  it('when the swap is refused, the sign-in ends and the 401 is the answer', async () => {
    const server = cookieServer({
      'GET /api/v1/libraries': () => problem(401, 'AUTH.TOKEN_EXPIRED', 'Expired'),
      'POST /api/v1/auth/refresh': () => problem(401, 'AUTH.TOKEN_REVOKED', 'Signed out'),
    });
    const { k, ended } = keeper(server, { setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    k.setScope(scope);
    expect((await k.client.GET('/api/v1/libraries')).response.status).toBe(401);
    expect(ended).toEqual([['revoked', scope]]);
    expect(k.signedIn).toBe(false);
  });
});

describe('a revoked device', () => {
  it('any call answered AUTH.TOKEN_REVOKED ends the sign-in once, naming the scope to clear', async () => {
    const server = cookieServer({ 'GET /api/v1/libraries': () => problem(401, 'AUTH.TOKEN_REVOKED', 'Signed out') });
    const { k, ended } = keeper(server, { setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    k.setScope(scope);
    await Promise.all([k.client.GET('/api/v1/libraries'), k.client.GET('/api/v1/libraries')]);
    expect(ended).toEqual([['revoked', scope]]);
    expect(k.token()).toBeUndefined();
    expect(k.signedIn).toBe(false);
    expect(server.refreshes).toEqual([]);
  });

  it('a refresh on the timer that is refused ends it too', async () => {
    const time = manualTime();
    const server = cookieServer({ 'POST /api/v1/auth/refresh': () => problem(401, 'AUTH.TOKEN_REVOKED', 'Signed out') });
    const { k, ended } = keeper(server, time);
    await k.signIn('owner', 'a passphrase');
    time.advance(900_000);
    await expect.poll(() => ended.length).toBe(1);
    expect(ended[0]![0]).toBe('revoked');
  });

  it('a refresh that fails for a passing reason keeps the sign-in', async () => {
    const server = cookieServer({ 'POST /api/v1/auth/refresh': () => problem(503, 'SERVER.BUSY', 'Busy') });
    const { k, ended } = keeper(server, { setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    await expect(k.refresh()).rejects.toThrow('Busy');
    expect(ended).toEqual([]);
    expect(k.token()).toBe('tok-1');
    expect(k.signedIn).toBe(true);
  });
});

describe('signing out', () => {
  it('sends the header and no bearer token, so the server clears the cookie, then forgets everything here', async () => {
    const time = manualTime();
    const server = cookieServer();
    const { k, ended } = keeper(server, time);
    await k.signIn('owner', 'a passphrase');
    await k.signOut();
    expect(server.calls.at(-1)).toEqual({ method: 'POST', path: '/api/v1/auth/sign-out', authorization: null, transport: 'cookie', body: undefined });
    expect(server.jar.value).toBeUndefined();
    expect(k.token()).toBeUndefined();
    expect(k.signedIn).toBe(false);
    expect(time.pending()).toEqual([]);
    expect(ended).toEqual([]);
    expect(await keeper(server).k.resume()).toEqual({ result: 'none' });
  });

  it('forgets here even when the server is unreachable or says the device is already revoked', async () => {
    for (const route of [() => Promise.reject(new TypeError('Failed to fetch')), () => problem(401, 'AUTH.TOKEN_REVOKED', 'Signed out')]) {
      const { k, ended } = keeper(cookieServer({ 'POST /api/v1/auth/sign-out': route as () => Response }), { setTimer: () => () => {} });
      await k.signIn('owner', 'a passphrase');
      await k.signOut();
      expect(k.signedIn).toBe(false);
      expect(ended).toEqual([]);
    }
  });

  it('a refresh answer that lands after signing out is dropped', async () => {
    let release!: () => void;
    const gate = new Promise<void>((r) => (release = r));
    const server = cookieServer({ 'POST /api/v1/auth/refresh': async () => (await gate, json(200, accessOnly(9))) });
    const { k } = keeper(server, { setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    const late = k.refresh();
    await k.signOut();
    release();
    await expect(late).rejects.toThrow();
    expect(k.token()).toBeUndefined();
    expect(k.signedIn).toBe(false);
  });
});

describe('switching profile is a new sign-in (WEB-036)', () => {
  it('names the profile, then signs the old device out with its own bearer token, leaving the new cookie alone', async () => {
    const server = cookieServer();
    const { k, ended } = keeper(server, { setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    await k.signIn('owner', 'a passphrase', false, 'prf_kids');
    const [first, second, out] = server.calls;
    expect(first!.body).not.toHaveProperty('profile_id');
    expect(second).toMatchObject({ path: '/api/v1/auth/password', transport: 'cookie', body: expect.objectContaining({ profile_id: 'prf_kids' }) });
    // The old device's token, and no transport header: the server signs that device out and leaves the
    // cookie, which now holds the new device's refresh token.
    expect(out).toMatchObject({ path: '/api/v1/auth/sign-out', authorization: 'Bearer tok-1', transport: null });
    expect(server.calls).toHaveLength(3);
    expect(server.jar.value).toBe('mpr_2');
    expect(k.token()).toBe('tok-2');
    expect(ended).toEqual([]);
  });

  it('a first sign-in signs nobody out, and a failed switch keeps the old sign-in', async () => {
    let refuse = false;
    const server = cookieServer({
      'POST /api/v1/auth/password': () => (refuse ? problem(401, 'AUTH.BAD_CREDENTIALS', 'Wrong username or password') : json(200, accessOnly(1))),
    });
    const { k } = keeper(server, { setTimer: () => () => {} });
    await k.signIn('owner', 'a passphrase');
    expect(server.calls.some((c) => c.path === '/api/v1/auth/sign-out')).toBe(false);
    refuse = true;
    await expect(k.signIn('owner', 'wrong', false, 'prf_kids')).rejects.toThrow();
    expect(server.calls.some((c) => c.path === '/api/v1/auth/sign-out')).toBe(false);
    expect(k.token()).toBe('tok-1');
  });

  it('remembers how the cookie is kept, for the next switch in this tab', async () => {
    const { k } = keeper(cookieServer(), { setTimer: () => () => {} });
    expect(k.keep).toBeUndefined();
    await k.signIn('owner', 'a passphrase', true);
    expect(k.keep).toBe('session-cookie');
    await k.refresh();
    expect(k.keep).toBe('session-cookie');
  });
});

describe("the server's word on a shared computer (WEB-105)", () => {
  const quiet = { setTimer: () => () => {} };

  /** A keeper that counts each time it's told this is a shared-computer sign-in. */
  function counting(server: { fetch: typeof fetch }) {
    let told = 0;
    const { k } = keeper(server, { ...quiet, onSharedComputer: () => told++ });
    return { k, told: () => told };
  }

  it('a shared-computer sign-in says so, and says it again at every refresh', async () => {
    const server = cookieServer();
    const { k, told } = counting(server);
    await k.signIn('owner', 'a passphrase', true);
    expect(k.sharedComputer).toBe(true);
    expect(told()).toBe(1);
    await k.refresh();
    expect(k.sharedComputer).toBe(true);
    expect(told()).toBe(2);
  });

  it('an ordinary sign-in says it is not shared, and never calls the hook', async () => {
    const server = cookieServer();
    const { k, told } = counting(server);
    await k.signIn('owner', 'a passphrase');
    await k.refresh();
    expect(k.sharedComputer).toBe(false);
    expect(told()).toBe(0);
  });

  it('a reload knows from the refresh answer alone, though this tab never saw the form', async () => {
    const server = cookieServer();
    await keeper(server, quiet).k.signIn('owner', 'a passphrase', true);
    const { k, told } = counting(server);
    expect(k.sharedComputer).toBeUndefined();
    await k.resume();
    expect(k.keep).toBeUndefined();
    expect(k.sharedComputer).toBe(true);
    expect(told()).toBe(1);

    await keeper(server, quiet).k.signIn('owner', 'a passphrase');
    const ordinary = counting(server);
    await ordinary.k.resume();
    expect(ordinary.k.sharedComputer).toBe(false);
    expect(ordinary.told()).toBe(0);
  });

  it("the server's answer beats what this tab asked for", async () => {
    const server = cookieServer({ 'POST /api/v1/auth/password': () => json(200, { ...accessOnly(1), shared_computer: true }) });
    const { k, told } = counting(server);
    await k.signIn('owner', 'a passphrase', false);
    expect(k.sharedComputer).toBe(true);
    expect(told()).toBe(1);
  });

  it('a server from before the field: the box on the form decides here, and a reload does not know', async () => {
    const server = cookieServer({}, {}, { sharedFlag: false });
    const { k, told } = counting(server);
    await k.signIn('owner', 'a passphrase', true);
    expect(k.sharedComputer).toBe(true);
    expect(told()).toBe(1);
    const reloaded = counting(server);
    await reloaded.k.resume();
    expect(reloaded.k.sharedComputer).toBeUndefined();
    expect(reloaded.told()).toBe(0);
  });

  it('forgets the flag at sign-out', async () => {
    const server = cookieServer();
    const { k } = counting(server);
    await k.signIn('owner', 'a passphrase', true);
    await k.signOut();
    expect(k.sharedComputer).toBeUndefined();
  });
});
