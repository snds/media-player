import { createRequire } from 'node:module';
import fs from 'node:fs';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@solidjs/testing-library';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { IDBFactory } from 'fake-indexeddb';
import type { DeviceCaps } from '@web/capabilities';
import { openCache, type CacheStore } from '@web/data';
import { FakeAdapter, type PlayerAdapter } from '@web/player';
import type { MediaFile } from '@web/api';
import { applyMode } from '@web/ui';
import { App, endedMessage, type AppDeps } from './App';
import { accessOnly, answer, clip, cookieServer, detail, discovery, films, item, json, problem, profile, rails, results, session } from './fake-server';
import { manualTime, memoryStorage } from './fake-session';

const css = fs.readFileSync(createRequire(import.meta.url).resolve('@web/tokens/tokens.css'), 'utf8');
const read = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

beforeAll(() => {
  const style = document.createElement('style');
  style.textContent = css;
  document.head.append(style);
});

afterEach(cleanup);

const ORIGIN = 'http://127.0.0.1:8096';
const report = { schema_version: 1, surface: 'web', engines: [{ engine: 'mse' }] } as unknown as DeviceCaps;

type Route = (request: Request) => Response | Promise<Response>;

/** The browser's cookie jar, shared between "reloads" by passing the same one. */
type Jar = { value?: string; keep?: string };

function setup(overrides: Record<string, Route> = {}, engine = 'mse', cache?: Promise<CacheStore>, extra: Partial<AppDeps> = {}, jar: Jar = {}) {
  const server = cookieServer({
    'GET /.well-known/server': () => json(200, discovery),
    'GET /api/v1/auth/session': () => json(200, session()),
    'GET /api/v1/users/usr_1/profiles': () => json(200, { items: [profile()], next_cursor: null }),
    'GET /api/v1/libraries': () => json(200, { items: [films], next_cursor: null }),
    'GET /api/v1/home': () => json(200, rails({ recently_added: [item()] })),
    'GET /api/v1/libraries/lib_1/items': () => json(200, { items: [item()], next_cursor: null }),
    'GET /api/v1/items/itm_1': () => json(200, detail()),
    'POST /api/v1/playback/sessions': () => json(201, answer(), { location: '/api/v1/playback/sessions/ses_1' }),
    'DELETE /api/v1/playback/sessions/ses_1': () => new Response(null, { status: 204 }),
    ...overrides,
  }, jar);
  const players: FakeAdapter[] = [];
  let probes = 0;
  const deps: AppDeps = {
    origin: ORIGIN,
    fetch: server.fetch,
    probe: async () => {
      probes++;
      return report;
    },
    createPlayer: () => {
      const player = new FakeAdapter({ durationMs: 6000 });
      // FakeAdapter calls itself `fake`. The app's choice of URL depends on the engine's name.
      Object.defineProperty(player, 'id', { value: engine });
      players.push(player);
      return player as PlayerAdapter;
    },
    sleep: async () => {},
    ...(cache ? { cache } : {}),
    ...extra,
  };
  render(() => <App mode={{ form: 'desktop', theme: 'cinema', motion: 'full' }} deps={deps} />);
  return { calls: server.calls, players, probes: () => probes, jar: server.jar };
}

/** Waits for the form (the app first asks the server whether this browser is signed in), then signs in. */
async function signIn(shared = false) {
  fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'owner' } });
  fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
  if (shared) fireEvent.click(screen.getByLabelText('This is a shared computer'));
  fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
}

/** The clip's card in the Films grid: its name for a screen reader starts with the title. */
const CLIP = /^Clip film, film/;

async function signInAndOpenClip() {
  await signIn();
  fireEvent.click(await screen.findByRole('button', { name: 'Films' }));
  const grid = await screen.findByRole('list', { name: 'Films' });
  fireEvent.click(within(grid).getByRole('button', { name: CLIP }));
  await screen.findByRole('heading', { name: 'Clip film' });
}

describe('browse to play', () => {
  it('signs in, then lists libraries with the token', async () => {
    const { calls } = setup();
    await signInAndOpenClip();
    // First the app asks whether this browser is already signed in: no cookie, so no.
    expect(calls[0]).toMatchObject({ method: 'POST', path: '/api/v1/auth/refresh', authorization: null, transport: 'cookie', body: undefined });
    expect(calls[1]).toMatchObject({
      method: 'POST',
      path: '/api/v1/auth/password',
      authorization: null,
      transport: 'cookie',
      body: { username: 'owner', password: 'a passphrase', device_name: 'Web browser', platform: 'web' },
    });
    const after = calls.slice(2);
    expect(after.map((c) => c.path).sort()).toEqual([
      '/.well-known/server',
      '/api/v1/auth/session',
      '/api/v1/home?per_rail=20',
      '/api/v1/items/itm_1',
      '/api/v1/libraries',
      // The items route, which every profile may read; not the admin-only file list.
      '/api/v1/libraries/lib_1/items?limit=200',
      // One profile: nobody is asked who's watching (WEB-036).
      '/api/v1/users/usr_1/profiles?limit=200',
    ]);
    for (const c of after) expect(c.authorization).toBe('Bearer tok-1');
  });

  it("shows the version's facts from the scan before Play", async () => {
    setup();
    await signInAndOpenClip();
    const facts = screen.getByText('Length').parentElement!.textContent;
    expect(facts).toContain('Under a minute');
    expect(facts).toContain('h264, 320 × 180');
    expect(facts).toContain('Unknown language, aac, stereo');
    expect(screen.getByText('2001 · US:G · Under a minute')).toBeTruthy();
  });

  it("sends the browser's report when Play is pressed, plays urls.play with the header, and explains the stream", async () => {
    const { calls, players, probes } = setup();
    await signInAndOpenClip();
    expect(probes()).toBe(0);
    fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    await screen.findByRole('region', { name: 'Stream details' });
    expect(screen.getByText('Direct stream')).toBeTruthy();
    const start = calls.find((c) => c.path === '/api/v1/playback/sessions')!;
    expect(start.body).toEqual({ file_id: 'file_1', capabilities: report });
    expect(probes()).toBe(1);
    await waitFor(() => expect(players[0]!.loaded).toHaveLength(1));
    expect(players[0]!.loaded[0]!.source).toEqual({
      url: `${ORIGIN}/media/sessions/ses_1/master.m3u8`,
      kind: 'hls',
      headers: { authorization: 'Bearer tok-1' },
    });
  });

  it('gives native HLS the signed link', async () => {
    const { players } = setup({}, 'native-hls');
    await signInAndOpenClip();
    fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    await waitFor(() => expect(players[0]?.loaded).toHaveLength(1));
    expect(players[0]!.loaded[0]!.source).toEqual({ url: `${ORIGIN}/media/sessions/ses_1/master.m3u8?sig=mps_A.B.C`, kind: 'hls' });
  });

  it('stops the session on the server when leaving the player', async () => {
    const { calls, players } = setup();
    await signInAndOpenClip();
    fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    await waitFor(() => expect(players[0]?.loaded).toHaveLength(1));
    fireEvent.click(screen.getByRole('button', { name: 'Stop and go back' }));
    await screen.findByRole('button', { name: 'Play' });
    await waitFor(() => expect(calls.some((c) => c.method === 'DELETE' && c.path === '/api/v1/playback/sessions/ses_1')).toBe(true));
  });

  it('tells the server where the player is (SRV-292), and on leaving sends the last position before ending the session', async () => {
    const { calls, players } = setup({ 'PUT /api/v1/playback/sessions/ses_1/progress': () => new Response(null, { status: 204 }) });
    await signInAndOpenClip();
    fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    await waitFor(() => expect(players[0]?.loaded).toHaveLength(1));
    const video = document.querySelector('video')!;
    const progress = () => calls.filter((c) => c.path === '/api/v1/playback/sessions/ses_1/progress');
    Object.defineProperty(video, 'currentTime', { value: 1.5, configurable: true });
    video.dispatchEvent(new Event('playing'));
    await waitFor(() => expect(progress()).toHaveLength(1));
    expect(progress()[0]).toMatchObject({ method: 'PUT', authorization: 'Bearer tok-1', body: { position_ms: 1500, state: 'playing' } });
    Object.defineProperty(video, 'currentTime', { value: 2.25, configurable: true });
    video.dispatchEvent(new Event('pause'));
    await waitFor(() => expect(progress()).toHaveLength(2));
    expect(progress()[1]!.body).toEqual({ position_ms: 2250, state: 'paused' });
    fireEvent.click(screen.getByRole('button', { name: 'Stop and go back' }));
    await waitFor(() => expect(calls.some((c) => c.method === 'DELETE')).toBe(true));
    expect(progress()).toHaveLength(3);
    expect(progress()[2]!.body).toEqual({ position_ms: 2250, state: 'paused' });
    // The last report before the session ends, not after.
    expect(calls.indexOf(progress()[2]!)).toBeLessThan(calls.findIndex((c) => c.method === 'DELETE'));
  });

  it("explains why nothing can play, and loads nothing", async () => {
    const unplayable = answer({ status: 'unplayable', mode: null, reasons: [{ code: 'VIDEO.NO_DECODER', severity: 'blocking', message: 'This browser has no way to show this picture.', params: {} }] });
    delete (unplayable as { urls?: unknown }).urls;
    const { players } = setup({ 'POST /api/v1/playback/sessions': () => json(200, unplayable) });
    await signInAndOpenClip();
    fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    await screen.findByText('This browser has no way to show this picture.');
    expect(screen.getByText("Can't play")).toBeTruthy();
    expect(players[0]!.loaded).toHaveLength(0);
  });

  it("shows a failed sign-in's title, and stays on the form", async () => {
    setup({ 'POST /api/v1/auth/password': () => problem(401, 'AUTH.INVALID_CREDENTIALS', 'Wrong username or password') });
    fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'owner' } });
    fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'nope nope nope' } });
    fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
    expect((await screen.findByRole('alert')).textContent).toBe('Wrong username or password');
    expect(screen.getByRole('heading', { name: 'Sign in' })).toBeTruthy();
  });

  it("can't play a version the scan couldn't read", async () => {
    setup({ 'GET /api/v1/items/itm_1': () => json(200, detail(item(), [{ ...clip, probe_status: 'failed' }])) });
    await signInAndOpenClip();
    expect((screen.getByRole('radio') as HTMLInputElement).disabled).toBe(true);
    expect(screen.queryByRole('button', { name: 'Play' })).toBeNull();
    expect(screen.getByText("This isn't available right now.")).toBeTruthy();
  });
});

/** An answer that waits until the test lets it go. */
function held(make: () => Response) {
  let release!: () => void;
  const gate = new Promise<void>((resolve) => (release = resolve));
  return { route: async () => (await gate, make()), release };
}

const libs = (...names: string[]) => json(200, { items: names.map((name, i) => ({ ...films, id: `lib_${i + 1}`, name })), next_cursor: null });

/** Signs in once with a fresh cache, so the libraries and the files of Films are saved, then leaves. */
async function primed(idb = new IDBFactory()) {
  const cache = openCache({ indexedDB: idb });
  setup({}, 'mse', cache);
  await signIn();
  fireEvent.click(await screen.findByRole('button', { name: 'Films' }));
  await screen.findByRole('button', { name: CLIP });
  await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
  cleanup();
  return { idb, store: await cache };
}

describe('cache first (WEB-011)', () => {
  it('shows the saved libraries before the server answers, then its answer', async () => {
    const { store } = await primed();
    const answer = held(() => libs('Films', 'Shows'));
    setup({ 'GET /api/v1/libraries': answer.route }, 'mse', Promise.resolve(store));
    await signIn();
    await screen.findByRole('button', { name: 'Films' });
    expect(screen.queryByRole('button', { name: 'Shows' })).toBeNull();
    expect(screen.getByRole('status').textContent).toContain('Showing what was saved');
    answer.release();
    await screen.findByRole('button', { name: 'Shows' });
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
  });

  it("shows a library's saved items before the server answers, and then their details", async () => {
    const { store } = await primed();
    const answer = held(() => json(200, { items: [item()], next_cursor: null }));
    setup({ 'GET /api/v1/libraries/lib_1/items': answer.route }, 'mse', Promise.resolve(store));
    await signIn();
    fireEvent.click(await screen.findByRole('button', { name: 'Films' }));
    const grid = await screen.findByRole('list', { name: 'Films' });
    expect(screen.getByRole('status').textContent).toContain('Showing what was saved');
    fireEvent.click(within(grid).getByRole('button', { name: CLIP }));
    await screen.findByRole('heading', { name: 'Clip film' });
    expect(screen.getByText('Length').parentElement!.textContent).toContain('h264, 320 × 180');
    answer.release();
  });

  it('keeps the saved list on screen when the server fails, and says so', async () => {
    const { store } = await primed();
    setup({ 'GET /api/v1/libraries': () => problem(503, 'SERVER.BUSY', 'The server is busy') }, 'mse', Promise.resolve(store));
    await signIn();
    expect((await screen.findByRole('alert')).textContent).toBe('The server is busy');
    expect(screen.getByRole('button', { name: 'Films' })).toBeTruthy();
  });

  it("never shows another profile's saved libraries", async () => {
    const { store } = await primed();
    const answer = held(() => libs('Kids'));
    setup(
      { 'GET /api/v1/auth/session': () => json(200, session('prf_kids')), 'GET /api/v1/libraries': answer.route },
      'mse',
      Promise.resolve(store),
    );
    await signIn();
    await waitFor(() => expect(screen.getByRole('status').textContent).toBe('Signing in…'));
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(screen.queryByRole('button', { name: 'Films' })).toBeNull();
    answer.release();
    await screen.findByRole('button', { name: 'Kids' });
  });

  it("a late answer for a screen already left doesn't pull the user back", async () => {
    const { store } = await primed();
    const answer = held(() => libs('Films', 'Shows'));
    setup({ 'GET /api/v1/libraries': answer.route }, 'mse', Promise.resolve(store));
    await signIn();
    fireEvent.click(await screen.findByRole('button', { name: 'Films' }));
    await screen.findByRole('button', { name: CLIP });
    answer.release();
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(screen.getByRole('button', { name: CLIP })).toBeTruthy();
    expect(screen.queryByRole('heading', { name: 'Libraries' })).toBeNull();
  });

  it('signing out tells the server, returns to the form, and deletes what was saved', async () => {
    const { store } = await primed();
    const { calls } = setup({}, 'mse', Promise.resolve(store));
    await signIn();
    await screen.findByRole('button', { name: 'Films' });
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    fireEvent.click(screen.getByRole('button', { name: 'Sign out' }));
    await screen.findByRole('heading', { name: 'Sign in' });
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    expect(calls.find((c) => c.path === '/api/v1/auth/sign-out')).toMatchObject({ method: 'POST', authorization: null, transport: 'cookie' });
    const scope = JSON.stringify(['srv_1', 'usr_1', 'prf_1']);
    expect(await store.get(scope, 'libraries')).toBeUndefined();
    expect(await store.get(scope, 'items:lib_1')).toBeUndefined();
    expect(await store.get(scope, 'home')).toBeUndefined();

    // Signing in again shows nothing saved: only the server's answer.
    cleanup();
    const answer = held(() => libs('Films'));
    setup({ 'GET /api/v1/libraries': answer.route }, 'mse', Promise.resolve(store));
    await signIn();
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(screen.queryByRole('button', { name: 'Films' })).toBeNull();
    answer.release();
    await screen.findByRole('button', { name: 'Films' });
  });
});

describe('stays signed in, with the refresh token in an HttpOnly cookie (WEB-105)', () => {
  const scope = JSON.stringify(['srv_1', 'usr_1', 'prf_1']);
  // No real timers left behind by a test: the refresh timer has its own tests in session.test.ts.
  const quiet = { setTimer: () => () => {} };

  /** Signs in with a fresh cache, waits for the libraries to be saved, then "reloads" with the same cookie jar. */
  async function signedInThenReload(jar: Jar = {}) {
    const { store } = await primed();
    setup({}, 'mse', Promise.resolve(store), quiet, jar);
    await signIn();
    await screen.findByRole('button', { name: 'Films' });
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    cleanup();
    return { store, jar };
  }

  it('a reload shows the saved libraries without the sign-in form, then the server answers with a new token', async () => {
    const { store, jar } = await signedInThenReload();
    const answer = held(() => libs('Films', 'Shows'));
    const { calls } = setup({ 'GET /api/v1/libraries': answer.route }, 'mse', Promise.resolve(store), quiet, jar);
    expect(screen.queryByLabelText('Username')).toBeNull();
    await screen.findByRole('button', { name: 'Films' });
    expect(screen.queryByLabelText('Username')).toBeNull();
    expect(screen.getByRole('status').textContent).toContain('Showing what was saved');
    answer.release();
    await screen.findByRole('button', { name: 'Shows' });
    // The cookie rides along with a bodiless refresh; then the app asks who this is, for the cache.
    expect(calls[0]).toMatchObject({ path: '/api/v1/auth/refresh', authorization: null, transport: 'cookie', body: undefined });
    expect(calls.map((c) => c.path).sort()).toEqual(['/.well-known/server', '/api/v1/auth/refresh', '/api/v1/auth/session', '/api/v1/home?per_rail=20', '/api/v1/libraries']);
    for (const c of calls.slice(1)) expect(c.authorization).toBe('Bearer tok-2');
    expect(jar.value).toBe('mpr_2');
    expect(await store.get(scope, 'libraries')).toBeTruthy();
  });

  it('the shared-computer choice asks for a cookie that ends when the browser closes', async () => {
    const { calls, jar } = setup({}, 'mse', undefined, quiet);
    await signIn(true);
    await screen.findByRole('button', { name: 'Films' });
    expect(calls.find((c) => c.path === '/api/v1/auth/password')).toMatchObject({ transport: 'session-cookie' });
    expect(jar.keep).toBe('session-cookie');
  });

  it('deletes a refresh token the old stopgap saved in this tab, and keeps nothing there', async () => {
    const storage = new Map<string, string>([['mp-session', JSON.stringify({ v: 1, refreshToken: 'mpr_old', deviceId: 'dev_1' })]]);
    const like = { getItem: (k: string) => storage.get(k) ?? null, setItem: (k: string, v: string) => void storage.set(k, v), removeItem: (k: string) => void storage.delete(k) };
    setup({}, 'mse', undefined, { storage: like, ...quiet });
    await signIn();
    await screen.findByRole('button', { name: 'Films' });
    expect(storage.size).toBe(0);
  });

  it('a revoked device goes back to the form, says why, and deletes that scope’s saved answers', async () => {
    const { store } = await primed();
    setup(
      { 'GET /api/v1/libraries/lib_1/items': () => problem(401, 'AUTH.TOKEN_REVOKED', 'This device was signed out') },
      'mse',
      Promise.resolve(store),
      quiet,
    );
    await signIn();
    fireEvent.click(await screen.findByRole('button', { name: 'Films' }));
    await screen.findByRole('heading', { name: 'Sign in' });
    expect(screen.getByRole('alert').textContent).toBe(endedMessage('revoked'));
    await waitFor(async () => expect(await store.get(scope, 'libraries')).toBeUndefined());
    // Once the failed call has finished too, the form still says why, not the call's own error.
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    expect(screen.getByRole('alert').textContent).toBe(endedMessage('revoked'));
  });

  it('a sign-in the server refuses after a reload shows the form, says why, and deletes every saved answer', async () => {
    const { store, jar } = await signedInThenReload();
    await store.put('["srv_1","usr_2","prf_2"]', 'libraries', ['someone else']);
    const { calls } = setup({ 'POST /api/v1/auth/refresh': () => problem(401, 'AUTH.TOKEN_EXPIRED', 'Expired') }, 'mse', Promise.resolve(store), quiet, jar);
    await screen.findByRole('heading', { name: 'Sign in' });
    expect((await screen.findByRole('alert')).textContent).toBe(endedMessage('ended'));
    // Nobody knows whose sign-in it was any more, so everything saved goes.
    await waitFor(async () => expect(await store.get(scope, 'libraries')).toBeUndefined());
    expect(await store.get('["srv_1","usr_2","prf_2"]', 'libraries')).toBeUndefined();
    expect(calls.some((c) => c.path === '/api/v1/libraries')).toBe(false);
  });

  it('with no cookie, the form shows with nothing to say and nothing deleted', async () => {
    const { store } = await primed();
    setup({}, 'mse', Promise.resolve(store), quiet);
    await screen.findByLabelText('Username');
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    expect(screen.queryByRole('alert')).toBeNull();
    expect(await store.get(scope, 'libraries')).toBeTruthy();
  });

  it('a server that is down after a reload offers to try again', async () => {
    const { store, jar } = await signedInThenReload();
    let down = true;
    setup(
      { 'POST /api/v1/auth/refresh': () => (down ? problem(503, 'SERVER.BUSY', 'The server is busy') : json(200, accessOnly(5))) },
      'mse',
      Promise.resolve(store),
      quiet,
      jar,
    );
    expect((await screen.findByRole('alert')).textContent).toBe('The server is busy');
    expect(screen.queryByRole('heading', { name: 'Sign in' })).toBeNull();
    down = false;
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    await screen.findByRole('heading', { name: 'Libraries' });
  });

  it('a refused cookie says to reload the page', async () => {
    setup({ 'POST /api/v1/auth/refresh': () => problem(403, 'AUTH.COOKIE_REFUSED', "This request can't use the sign-in cookie.") }, 'mse', undefined, quiet);
    expect((await screen.findByRole('alert')).textContent).toContain('Reload the page');
    expect(screen.queryByRole('heading', { name: 'Sign in' })).toBeNull();
  });

  it('signing out clears the cookie on the server, so a reload shows the form', async () => {
    const { store, jar } = await signedInThenReload();
    const { calls } = setup({}, 'mse', Promise.resolve(store), quiet, jar);
    await screen.findByRole('button', { name: 'Films' });
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    fireEvent.click(screen.getByRole('button', { name: 'Sign out' }));
    await screen.findByRole('heading', { name: 'Sign in' });
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    expect(calls.find((c) => c.path === '/api/v1/auth/sign-out')).toMatchObject({ authorization: null, transport: 'cookie' });
    expect(screen.queryByRole('alert')).toBeNull();
    expect(jar.value).toBeUndefined();
    cleanup();
    setup({}, 'mse', Promise.resolve(store), quiet, jar);
    await screen.findByRole('heading', { name: 'Sign in' });
  });
});

/** Sam's scope in the cache. */
const samScope = JSON.stringify(['srv_1', 'usr_1', 'prf_1']);

/** Every entry really in the cache's IndexedDB, read past the store. */
async function onDisk(idb: IDBFactory): Promise<{ scope: string; key: string }[]> {
  const db = await new Promise<IDBDatabase>((resolve, reject) => {
    const r = idb.open('mp-cache');
    r.onsuccess = () => resolve(r.result);
    r.onerror = () => reject(r.error);
  });
  if (!db.objectStoreNames.contains('entries')) {
    db.close();
    return [];
  }
  const all = await new Promise<unknown[]>((resolve) => {
    const r = db.transaction('entries').objectStore('entries').getAll();
    r.onsuccess = () => resolve(r.result);
  });
  db.close();
  return all as { scope: string; key: string }[];
}

describe("a shared computer keeps nothing on disk, on the server's word (WEB-105, WEB-011)", () => {
  const quiet = { setTimer: () => () => {} };
  const someoneElse = '["srv_1","usr_2","prf_2"]';
  const remembered = (userId = 'usr_1') => JSON.stringify({ username: 'owner', userId, profileId: 'prf_1' });

  it('a shared-computer sign-in deletes what was saved, saves nothing while browsing, and keeps answers in memory only', async () => {
    const { idb, store } = await primed();
    await store.put(someoneElse, 'libraries', ['someone else']);
    const memory = memoryStorage();
    memory.setItem('mp-last-profile', remembered('usr_2'));
    const answer = held(() => libs('Films', 'Shows'));
    let hold = false;
    setup({ 'GET /api/v1/libraries': () => (hold ? answer.route() : libs('Films')) }, 'mse', Promise.resolve(store), { ...quiet, memory });
    await signIn(true);
    fireEvent.click(await screen.findByRole('button', { name: 'Films' }));
    await screen.findByRole('button', { name: CLIP });
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    await waitFor(async () => expect(await onDisk(idb)).toEqual([]));
    expect(memory.map.size).toBe(0);
    // Back to Home: the libraries read a moment ago show at once, from this tab's memory.
    hold = true;
    fireEvent.click(screen.getByRole('button', { name: 'Back to Home' }));
    await screen.findByRole('button', { name: 'Films' });
    expect(screen.getByRole('status').textContent).toContain('Showing what was saved');
    answer.release();
    await screen.findByRole('button', { name: 'Shows' });
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    expect(await onDisk(idb)).toEqual([]);
  });

  it('a reload on a shared computer: the refresh answer alone says so, and nothing saved shows, stays or is remembered', async () => {
    const idb = new IDBFactory();
    const cache = openCache({ indexedDB: idb });
    const jar: Jar = {};
    setup({}, 'mse', cache, quiet, jar);
    await signIn(true);
    await screen.findByRole('button', { name: 'Films' });
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    cleanup();
    // As if something had been saved anyway, and a profile remembered: the reload deletes both.
    const store = await cache;
    await store.put(samScope, 'libraries', [{ ...films, name: 'Saved list' }]);
    const memory = memoryStorage();
    memory.setItem('mp-last-profile', remembered());
    const answer = held(() => libs('Films'));
    const { calls } = setup({ 'GET /api/v1/libraries': answer.route }, 'mse', Promise.resolve(store), { ...quiet, memory }, jar);
    await waitFor(() => expect(calls.some((c) => c.path === '/api/v1/libraries')).toBe(true));
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(screen.queryByRole('button', { name: 'Saved list' })).toBeNull();
    expect(screen.queryByLabelText('Username')).toBeNull();
    answer.release();
    await screen.findByRole('button', { name: 'Films' });
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    expect(await onDisk(idb)).toEqual([]);
    expect(memory.map.size).toBe(0);
  });

  it('an ordinary sign-in keeps using the cache, and a reload keeps the remembered profile', async () => {
    const { idb, store, jar } = await signedInThenReloadWith({});
    const memory = memoryStorage();
    memory.setItem('mp-last-profile', remembered());
    setup({}, 'mse', Promise.resolve(store), { ...quiet, memory }, jar);
    await screen.findByRole('button', { name: 'Films' });
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    expect((await onDisk(idb)).map((e) => e.key).sort()).toEqual(['home', 'items:lib_1', 'libraries']);
    expect(memory.getItem('mp-last-profile')).toBe(remembered());
  });

  it("the server's word beats the box: a sign-in it calls shared remembers nobody and saves nothing", async () => {
    const idb = new IDBFactory();
    const memory = memoryStorage();
    setup(
      { 'POST /api/v1/auth/password': () => json(200, { ...accessOnly(1), shared_computer: true }) },
      'mse',
      openCache({ indexedDB: idb }),
      { ...quiet, memory },
    );
    await signIn(false);
    await screen.findByRole('button', { name: 'Films' });
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    expect(memory.map.size).toBe(0);
    expect(await onDisk(idb)).toEqual([]);
  });

  it('a refresh that says shared, mid-session, deletes what was saved and saves nothing after', async () => {
    const time = manualTime();
    const idb = new IDBFactory();
    let refreshes = 0;
    setup(
      {
        'POST /api/v1/auth/refresh': () =>
          refreshes++ === 0 ? problem(401, 'AUTH.TOKEN_INVALID', 'Not signed in') : json(200, { ...accessOnly(2), shared_computer: true }),
      },
      'mse',
      openCache({ indexedDB: idb }),
      { now: time.now, setTimer: time.setTimer },
    );
    await signIn();
    await screen.findByRole('button', { name: 'Films' });
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    await waitFor(async () => expect((await onDisk(idb)).length).toBeGreaterThan(0));
    time.advance(900_000);
    await waitFor(() => expect(refreshes).toBe(2));
    await waitFor(async () => expect(await onDisk(idb)).toEqual([]));
    fireEvent.click(screen.getByRole('button', { name: 'Films' }));
    await screen.findByRole('button', { name: CLIP });
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    expect(await onDisk(idb)).toEqual([]);
  });

  it('Switch profile after a reload follows the server, not a guess from what this browser remembers', async () => {
    // An ordinary sign-in, then the remembered profile is lost (site data cleared, say) and the page reloads.
    const memory = memoryStorage();
    const jar: Jar = {};
    setup({}, 'mse', undefined, { ...quiet, memory }, jar);
    await signIn();
    await screen.findByRole('button', { name: 'Films' });
    await waitFor(() => expect(memory.getItem('mp-last-profile')).toBe(remembered()));
    cleanup();
    memory.map.clear();
    // A child's profile with no PIN, so Switch profile takes the account password: a new sign-in.
    const kids = { 'GET /api/v1/auth/session': () => json(200, session('prf_1', 'usr_1', profile('prf_1', 'Sam', true))) };
    const { calls } = setup(kids, 'mse', undefined, { ...quiet, memory }, jar);
    await screen.findByRole('button', { name: 'Films' });
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    fireEvent.click(screen.getByRole('button', { name: 'Switch profile' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Use the account password' }));
    fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'owner' } });
    fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
    fireEvent.click(screen.getByRole('button', { name: 'Continue' }));
    await screen.findByRole('heading', { name: 'Libraries' });
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    // Not a shared computer, as the server said: the sign-in keeps its long-lived cookie and is remembered.
    expect(calls.filter((c) => c.path === '/api/v1/auth/password').map((c) => c.transport)).toEqual(['cookie']);
    expect(memory.getItem('mp-last-profile')).toBe(remembered());
  });

  /** An ordinary sign-in with a fresh cache, then a "reload" with the same jar. */
  async function signedInThenReloadWith(jar: Jar) {
    const { idb, store } = await primed();
    setup({}, 'mse', Promise.resolve(store), quiet, jar);
    await signIn();
    await screen.findByRole('button', { name: 'Films' });
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    cleanup();
    return { idb, store, jar };
  }
});

describe('home, library and details on the items route (WEB-032, WEB-033, WEB-034)', () => {
  const show = item({ id: 'itm_show', kind: 'show', title: 'Hill Stories', sort_title: 'hill stories', year: 2019 });
  const season = item({ id: 'itm_s1', kind: 'season', title: 'Season 1', parent_id: 'itm_show', season_number: 1, year: null });
  const episode = item({ id: 'itm_e1', kind: 'episode', title: 'The Gate', parent_id: 'itm_s1', season_number: 1, episode_number: 2, year: null });
  const big: MediaFile = {
    ...clip,
    id: 'file_big',
    relative_path: null,
    edition: "Director's Cut",
    streams: [
      { stream_index: 0, kind: 'video', codec: 'hevc', width: 1920, height: 1080, is_default: true, is_forced: false },
      { stream_index: 1, kind: 'audio', codec: 'eac3', channels: 6, language: 'eng', is_default: true, is_forced: false },
      { stream_index: 2, kind: 'audio', codec: 'aac', channels: 2, language: 'fre', is_default: false, is_forced: false },
      { stream_index: 3, kind: 'subtitle', codec: 'subrip', language: 'eng', is_default: false, is_forced: true, title: 'Signs' },
    ],
  };
  // As someone who isn't an admin gets it: no path (SRV-291).
  const memberClip: MediaFile = { ...clip, relative_path: null };

  it('Home shows the rails in the core order, leaves out empty ones, and says the time left', async () => {
    setup({
      'GET /api/v1/home': () =>
        json(200, rails({ continue_watching: [{ item: item(), position_secs: 60, duration_ms: 46 * 60_000 }], recently_added: [show] })),
    });
    await signIn();
    await screen.findByRole('heading', { name: 'Continue watching' });
    const headings = screen.getAllByRole('heading', { level: 2 }).map((h) => h.textContent);
    expect(headings).toEqual(['Libraries', 'Continue watching', 'Recently added']);
    const cont = screen.getByRole('list', { name: 'Continue watching' });
    expect(within(cont).getByRole('button').getAttribute('aria-label')).toBe('Clip film, film, 2001, 45 min left, 1 of 1');
    expect(within(cont).getByRole('button').textContent).toContain('45 min left');
    // WEB-019: the shared card draws how far it's got (1 min of 46) as a bar; a card not started has none.
    const fill = within(cont).getByRole('button').querySelector<HTMLElement>('.ui-poster-card__progress-fill');
    expect(parseFloat(fill!.style.inlineSize)).toBeCloseTo(100 / 46, 3);
    const recent = screen.getByRole('list', { name: 'Recently added' });
    expect(within(recent).getByRole('button').querySelector('.ui-poster-card__progress')).toBeNull();
  });

  it('a rail card opens its details, and Back returns Home', async () => {
    setup();
    await signIn();
    const rail = await screen.findByRole('list', { name: 'Recently added' });
    fireEvent.click(within(rail).getByRole('button', { name: CLIP }));
    await screen.findByRole('heading', { name: 'Clip film' });
    fireEvent.click(screen.getByRole('button', { name: 'Back to Home' }));
    await screen.findByRole('heading', { name: 'Home' });
  });

  it('a show lists its seasons, a season its episodes, and an episode plays its own file', async () => {
    const epFile: MediaFile = { ...memberClip, id: 'file_ep', item_id: 'itm_e1' };
    const { calls } = setup({
      'GET /api/v1/libraries/lib_1/items': () => {
        const parent = new URL(`${ORIGIN}${calls.at(-1)!.path}`).searchParams.get('parent_id');
        const items = parent === 'itm_show' ? [season] : parent === 'itm_s1' ? [episode] : [show];
        return json(200, { items, next_cursor: null });
      },
      'GET /api/v1/items/itm_show': () => json(200, detail(show, [])),
      'GET /api/v1/items/itm_s1': () => json(200, detail(season, [])),
      'GET /api/v1/items/itm_e1': () => json(200, detail(episode, [epFile])),
    });
    await signIn();
    fireEvent.click(await screen.findByRole('button', { name: 'Films' }));
    fireEvent.click(await screen.findByRole('button', { name: /^Hill Stories, show, 2019/ }));
    await screen.findByRole('heading', { name: 'Hill Stories' });
    expect(screen.getByRole('heading', { name: 'Seasons' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Play' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: /^Season 1, season, 1 of 1/ }));
    await screen.findByRole('heading', { name: 'Season 1' });
    fireEvent.click(screen.getByRole('button', { name: 'The Gate, Season 1 Episode 2, 1 of 1' }));
    await screen.findByRole('heading', { name: 'S1 E2 · The Gate' });
    // Back goes up the way it came: season, then show.
    expect(screen.getByRole('button', { name: 'Back to Season 1' })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    await waitFor(() => expect(calls.some((c) => c.path === '/api/v1/playback/sessions')).toBe(true));
    expect(calls.find((c) => c.path === '/api/v1/playback/sessions')!.body).toMatchObject({ file_id: 'file_ep' });
    expect(calls.filter((c) => c.path.includes('parent_id')).map((c) => c.path)).toEqual([
      '/api/v1/libraries/lib_1/items?limit=200&parent_id=itm_show',
      '/api/v1/libraries/lib_1/items?limit=200&parent_id=itm_s1',
    ]);
    expect(calls.some((c) => c.path.includes('/files'))).toBe(false);
  });

  it('every version shows its picture, sound and subtitle languages before Play; the biggest is chosen, and another can be', async () => {
    const { calls } = setup({ 'GET /api/v1/items/itm_1': () => json(200, detail(item(), [memberClip, big])) });
    await signInAndOpenClip();
    const group = screen.getByRole('group', { name: 'Versions' });
    const radios = within(group).getAllByRole('radio') as HTMLInputElement[];
    expect(radios.map((r) => r.checked)).toEqual([false, true]);
    const text = group.textContent!;
    expect(text).toContain("Director's Cut");
    expect(text).toContain('hevc, 1920 × 1080');
    expect(text).toContain('English, eac3, 5.1; French, aac, stereo');
    expect(text).toContain('English, forced, Signs');
    // No path for someone who isn't an admin, and nothing made up to look like one.
    expect(text).not.toContain('.mkv');
    fireEvent.click(radios[0]!);
    expect(radios.map((r) => r.checked)).toEqual([true, false]);
    fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    await waitFor(() => expect(calls.some((c) => c.path === '/api/v1/playback/sessions')).toBe(true));
    expect(calls.find((c) => c.path === '/api/v1/playback/sessions')!.body).toMatchObject({ file_id: 'file_1' });
  });

  it('a version picked from the saved page that the fresh answer says is missing is not the one played', async () => {
    const idb = new IDBFactory();
    const store = await openCache({ indexedDB: idb });
    setup({ 'GET /api/v1/items/itm_1': () => json(200, detail(item(), [memberClip, big])) }, 'mse', Promise.resolve(store));
    await signInAndOpenClip();
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    cleanup();
    const answer = held(() => json(200, detail(item(), [{ ...memberClip, is_missing: true }, big])));
    const { calls } = setup({ 'GET /api/v1/items/itm_1': answer.route }, 'mse', Promise.resolve(store));
    await signInAndOpenClip();
    const radios = within(screen.getByRole('group', { name: 'Versions' })).getAllByRole('radio') as HTMLInputElement[];
    fireEvent.click(radios[0]!);
    answer.release();
    // The fresh answer draws the versions anew.
    const fresh = () => within(screen.getByRole('group', { name: 'Versions' })).getAllByRole('radio') as HTMLInputElement[];
    await waitFor(() => expect(fresh()[0]!.disabled).toBe(true));
    expect(fresh().map((r) => r.checked)).toEqual([false, true]);
    fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    await waitFor(() => expect(calls.some((c) => c.path === '/api/v1/playback/sessions')).toBe(true));
    expect(calls.find((c) => c.path === '/api/v1/playback/sessions')!.body).toMatchObject({ file_id: 'file_big' });
  });

  it('the library grid sorts by title, year or date added, and the A–Z jump moves focus', async () => {
    const a = item({ id: 'itm_a', title: 'An Apple', sort_title: 'apple', year: 1990, created_at: '2026-01-01T00:00:00Z' });
    const z = item({ id: 'itm_z', title: 'Zebra Days', sort_title: 'zebra days', year: 2020, created_at: '2026-03-01T00:00:00Z' });
    const m = item({ id: 'itm_m', title: 'Middle', sort_title: 'middle', year: null, created_at: '2026-02-01T00:00:00Z' });
    setup({ 'GET /api/v1/libraries/lib_1/items': () => json(200, { items: [z, m, a], next_cursor: null }) });
    await signIn();
    fireEvent.click(await screen.findByRole('button', { name: 'Films' }));
    await screen.findByRole('list', { name: 'Films' });
    const titles = () =>
      within(screen.getByRole('list', { name: 'Films' }))
        .getAllByRole('button')
        .map((b) => b.querySelector('.ui-poster-card__title')!.textContent);
    expect(titles()).toEqual(['An Apple', 'Middle', 'Zebra Days']);
    fireEvent.click(within(screen.getByRole('navigation', { name: 'Jump to letter' })).getByRole('button', { name: 'Jump to Z' }));
    expect(document.activeElement?.getAttribute('aria-label')).toBe('Zebra Days, film, 2020, 3 of 3');
    const sort = screen.getByLabelText('Sort by');
    fireEvent.change(sort, { target: { value: 'year' } });
    expect(titles()).toEqual(['Zebra Days', 'An Apple', 'Middle']);
    expect(screen.queryByRole('navigation', { name: 'Jump to letter' })).toBeNull();
    fireEvent.change(sort, { target: { value: 'added' } });
    expect(titles()).toEqual(['Zebra Days', 'Middle', 'An Apple']);
  });

  it('shows a long library from its first page, says how many have come, and grows as the rest arrives', async () => {
    const a = item({ id: 'itm_a', title: 'Apple', sort_title: 'apple' });
    const m = item({ id: 'itm_m', title: 'Middle', sort_title: 'middle' });
    const z = item({ id: 'itm_z', title: 'Zebra', sort_title: 'zebra' });
    const last = held(() => json(200, { items: [m], next_cursor: null }));
    const { calls } = setup({
      'GET /api/v1/libraries/lib_1/items': () =>
        calls.at(-1)!.path.includes('cursor=p2') ? last.route() : json(200, { items: [z, a], next_cursor: 'p2' }),
    });
    await signIn();
    fireEvent.click(await screen.findByRole('button', { name: 'Films' }));
    const grid = await screen.findByRole('list', { name: 'Films' });
    const labels = () => within(screen.getByRole('list', { name: 'Films' })).getAllByRole('button').map((b) => b.getAttribute('aria-label'));
    // The first page, sorted, while the second is held back; the total isn't known yet.
    expect(screen.getByText('Loading the library: 2 titles so far.')).toBeTruthy();
    expect(grid.getAttribute('aria-busy')).toBe('true');
    expect(labels()).toEqual(['Apple, film, 2001, 1 of 2 so far', 'Zebra, film, 2001, 2 of 2 so far']);
    // Focus on Zebra stays on Zebra when Middle arrives and sorts in above it.
    within(grid).getAllByRole('button')[1]!.focus();
    last.release();
    await waitFor(() => expect(screen.queryByText(/Loading the library/)).toBeNull());
    expect(labels()).toEqual(['Apple, film, 2001, 1 of 3', 'Middle, film, 2001, 2 of 3', 'Zebra, film, 2001, 3 of 3']);
    expect(document.activeElement?.getAttribute('aria-label')).toBe('Zebra, film, 2001, 3 of 3');
    expect(screen.getByRole('list', { name: 'Films' }).getAttribute('aria-busy')).toBeNull();
    expect(calls.filter((c) => c.path.startsWith('/api/v1/libraries/lib_1/items')).map((c) => c.path)).toEqual([
      '/api/v1/libraries/lib_1/items?limit=200',
      '/api/v1/libraries/lib_1/items?limit=200&cursor=p2',
    ]);
  });

  it("keeps a library's saved list on screen while a fresh one arrives page by page, then shows it whole", async () => {
    const { store } = await primed();
    const z = item({ id: 'itm_z', title: 'Zebra', sort_title: 'zebra' });
    const first = held(() => json(200, { items: [z], next_cursor: 'p2' }));
    const last = held(() => json(200, { items: [item({ id: 'itm_m', title: 'Middle', sort_title: 'middle' })], next_cursor: null }));
    const { calls } = setup(
      { 'GET /api/v1/libraries/lib_1/items': () => (calls.at(-1)!.path.includes('cursor=p2') ? last.route() : first.route()) },
      'mse',
      Promise.resolve(store),
    );
    await signIn();
    fireEvent.click(await screen.findByRole('button', { name: 'Films' }));
    await within(await screen.findByRole('list', { name: 'Films' })).findByRole('button', { name: CLIP });
    first.release();
    await waitFor(() => expect(calls.some((c) => c.path.includes('cursor=p2'))).toBe(true));
    // The first fresh page doesn't replace the saved list: only the whole answer does.
    expect(screen.queryByRole('button', { name: /^Zebra/ })).toBeNull();
    expect(screen.queryByText(/Loading the library/)).toBeNull();
    last.release();
    await screen.findByRole('button', { name: 'Middle, film, 2001, 1 of 2' });
    expect(screen.getByRole('button', { name: 'Zebra, film, 2001, 2 of 2' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: CLIP })).toBeNull();
  });

  it('a list of cards is one tab stop, and arrows, Home and End move along it', async () => {
    const items = ['A', 'B', 'C'].map((t) => item({ id: `itm_${t}`, title: t, sort_title: t.toLowerCase() }));
    setup({ 'GET /api/v1/home': () => json(200, rails({ recently_added: items })) });
    await signIn();
    const rail = await screen.findByRole('list', { name: 'Recently added' });
    const cards = within(rail).getAllByRole('button');
    expect(cards.map((c) => c.tabIndex)).toEqual([0, -1, -1]);
    cards[0]!.focus();
    fireEvent.keyDown(cards[0]!, { key: 'ArrowRight' });
    expect(document.activeElement).toBe(cards[1]);
    expect(cards.map((c) => c.tabIndex)).toEqual([-1, 0, -1]);
    fireEvent.keyDown(cards[1]!, { key: 'End' });
    expect(document.activeElement).toBe(cards[2]);
    fireEvent.keyDown(cards[2]!, { key: 'ArrowRight' });
    expect(document.activeElement).toBe(cards[2]);
    fireEvent.keyDown(cards[2]!, { key: 'Home' });
    expect(document.activeElement).toBe(cards[0]);
  });
});

describe('search in the account bar (WEB-035)', () => {
  const show = item({ id: 'itm_show', kind: 'show', title: 'Hill Stories', sort_title: 'hill stories', year: 2019 });
  const searches = (calls: { path: string }[]) => calls.filter((c) => c.path.startsWith('/api/v1/search')).map((c) => c.path);
  const field = () => screen.findByRole('combobox', { name: 'Search' }) as Promise<HTMLInputElement>;
  /** Waits for the polite line, the one a screen reader hears, to say `text`. The panel shows the same words. */
  const heard = (text: string) => waitFor(() => expect(document.getElementById('search-said')!.textContent).toBe(text));

  it('is not on the sign-in page', async () => {
    setup();
    await screen.findByLabelText('Username');
    expect(screen.queryByRole('combobox')).toBeNull();
  });

  it('groups results by kind, names each group with its count, says what landed, and opens a result', async () => {
    const { calls } = setup({ 'GET /api/v1/search': () => json(200, results([item()], [show])) });
    await signIn();
    const box = await field();
    fireEvent.input(box, { target: { value: 'cl' } });
    fireEvent.input(box, { target: { value: 'clip' } });
    const list = await screen.findByRole('listbox', { name: 'Search results' });
    await within(list).findByRole('group', { name: 'Shows, 1 result' });
    await waitFor(() => expect(within(list).queryByRole('option', { name: 'Clip film, film, 2001' })).toBeTruthy());
    expect(within(list).getByRole('group', { name: 'Films, 1 result' })).toBeTruthy();
    // The first letters at once, the rest after the pause; never one request per letter typed quickly.
    await waitFor(() => expect(searches(calls)).toEqual(['/api/v1/search?q=cl&limit=50', '/api/v1/search?q=clip&limit=50']));
    await heard('Films, 1 result. Shows, 1 result.');
    expect(box.getAttribute('aria-expanded')).toBe('true');
    fireEvent.click(within(list).getByRole('option', { name: 'Clip film, film, 2001' }));
    await screen.findByRole('heading', { name: 'Clip film' });
    expect(screen.queryByRole('listbox', { name: 'Search results' })).toBeNull();
  });

  it('works with the keyboard alone: "/" to the field, arrows through the results, Escape clears, Enter opens', async () => {
    setup({ 'GET /api/v1/search': () => json(200, results([item()], [show])) });
    await signIn();
    const box = await field();
    fireEvent.keyDown(document.body, { key: '/' });
    expect(document.activeElement).toBe(box);
    fireEvent.input(box, { target: { value: 'clip' } });
    const list = await screen.findByRole('listbox');
    await within(list).findByRole('option', { name: 'Hill Stories, show, 2019' });
    const options = within(list).getAllByRole('option');
    expect(options.map((o) => o.getAttribute('aria-selected'))).toEqual(['false', 'false']);
    fireEvent.keyDown(box, { key: 'ArrowDown' });
    expect(box.getAttribute('aria-activedescendant')).toBe(options[0]!.id);
    expect(options[0]!.getAttribute('aria-selected')).toBe('true');
    fireEvent.keyDown(box, { key: 'ArrowDown' });
    fireEvent.keyDown(box, { key: 'ArrowDown' });
    expect(box.getAttribute('aria-activedescendant')).toBe(options[1]!.id);
    fireEvent.keyDown(box, { key: 'ArrowUp' });
    expect(box.getAttribute('aria-activedescendant')).toBe(options[0]!.id);

    fireEvent.keyDown(box, { key: 'Escape' });
    expect(box.value).toBe('');
    expect(screen.queryByRole('option')).toBeNull();
    expect(document.activeElement).toBe(box);

    fireEvent.input(box, { target: { value: 'clip' } });
    await within(list).findByRole('option', { name: 'Clip film, film, 2001' });
    fireEvent.keyDown(box, { key: 'ArrowDown' });
    fireEvent.keyDown(box, { key: 'Enter' });
    await screen.findByRole('heading', { name: 'Clip film' });
  });

  it("a late answer to an older search never replaces a newer one, and nothing found says so in GP-5's words", async () => {
    const gates: (() => void)[] = [];
    setup({
      'GET /api/v1/search': async () => {
        const first = gates.length === 0;
        await new Promise<void>((resolve) => gates.push(resolve));
        return json(200, first ? results([item()]) : results());
      },
    });
    await signIn();
    const box = await field();
    fireEvent.input(box, { target: { value: 'clip' } });
    fireEvent.keyDown(box, { key: 'Enter' });
    fireEvent.input(box, { target: { value: 'xyz' } });
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(gates).toHaveLength(2));
    gates[1]!();
    await heard('Nothing called "xyz" in your library.');
    gates[0]!();
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(document.getElementById('search-said')!.textContent).toBe('Nothing called "xyz" in your library.');
    expect(screen.queryByRole('option')).toBeNull();
  });

  it('keeps the results on screen while the next search is on its way', async () => {
    let release: (() => void) | undefined;
    setup({
      'GET /api/v1/search': async (request) => {
        const q = new URL(request.url).searchParams.get('q');
        if (q === 'clip') return json(200, results([item()]));
        await new Promise<void>((resolve) => (release = resolve));
        return json(200, results([], [show]));
      },
    });
    await signIn();
    const box = await field();
    fireEvent.input(box, { target: { value: 'clip' } });
    fireEvent.keyDown(box, { key: 'Enter' });
    const list = await screen.findByRole('listbox');
    await within(list).findByRole('option', { name: 'Clip film, film, 2001' });
    fireEvent.input(box, { target: { value: 'hill' } });
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(release).toBeDefined());
    expect(list.getAttribute('aria-busy')).toBe('true');
    expect(within(list).getByRole('option', { name: 'Clip film, film, 2001' })).toBeTruthy();
    release!();
    await within(list).findByRole('option', { name: 'Hill Stories, show, 2019' });
    expect(within(list).queryByRole('option', { name: 'Clip film, film, 2001' })).toBeNull();
    expect(list.getAttribute('aria-busy')).toBe('false');
  });

  it('Show all opens one group in full, fetching its later pages, and Back returns to every group', async () => {
    const many = Array.from({ length: 50 }, (_, i) => item({ id: `itm_${i}`, title: `Film ${i}` }));
    const rest = Array.from({ length: 3 }, (_, i) => item({ id: `more_${i}`, title: `More ${i}` }));
    const { calls } = setup({
      'GET /api/v1/search': (request) =>
        new URL(request.url).searchParams.get('cursor')
          ? json(200, results(rest))
          : json(200, { ...results(many, [show]), movies: { items: many, next_cursor: 'c1' } }),
    });
    await signIn();
    const box = await field();
    fireEvent.input(box, { target: { value: 'film' } });
    const list = await screen.findByRole('listbox');
    const films = await within(list).findByRole('group', { name: 'Films, more than 50 results' });
    // Five in the grouped list, then Show all.
    expect(within(films).getAllByRole('option')).toHaveLength(6);
    fireEvent.click(within(films).getByRole('option', { name: 'Show all films' }));
    const all = await within(list).findByRole('group', { name: 'Films, 53 results' });
    expect(within(all).getAllByRole('option')).toHaveLength(54);
    expect(within(list).queryByRole('group', { name: /^Shows/ })).toBeNull();
    expect(searches(calls)).toContain('/api/v1/search?q=film&kind=movie&cursor=c1&limit=200');
    fireEvent.click(within(all).getByRole('option', { name: 'Back to all results' }));
    await within(list).findByRole('group', { name: 'Shows, 1 result' });
  });

  it('says plainly when the server fails, and when the browser is offline', async () => {
    const { calls } = setup({ 'GET /api/v1/search': () => problem(500, 'INTERNAL', 'Something went wrong') });
    await signIn();
    const box = await field();
    fireEvent.input(box, { target: { value: 'clip' } });
    await heard("Search didn't work: Something went wrong. Try again.");
    const before = searches(calls).length;
    Object.defineProperty(navigator, 'onLine', { value: false, configurable: true });
    try {
      fireEvent.input(box, { target: { value: 'clips' } });
      fireEvent.keyDown(box, { key: 'Enter' });
      await heard("You're offline. Search works again when you're back online.");
      expect(searches(calls)).toHaveLength(before);
    } finally {
      Object.defineProperty(navigator, 'onLine', { value: true, configurable: true });
    }
  });

  it('a search of only spaces or symbols goes nowhere', async () => {
    const { calls } = setup();
    await signIn();
    const box = await field();
    fireEvent.input(box, { target: { value: '  ?! ' } });
    fireEvent.keyDown(box, { key: 'Enter' });
    await new Promise((resolve) => setTimeout(resolve, 200));
    expect(searches(calls)).toEqual([]);
  });

  it('before anything is typed, says what can be searched', async () => {
    setup();
    await signIn();
    const box = await field();
    fireEvent.focus(box);
    await heard('Type a title or a year.');
  });
});

describe('DS-005: tokens.css switches Warm Cinema modes on data-theme, in a DOM', () => {
  afterEach(() => delete document.documentElement.dataset['theme']);

  it('is cinema with no data-theme (jsdom reports no light or contrast preference)', () => {
    delete document.documentElement.dataset['theme'];
    expect(read('--surface-0')).toBe('#15100C');
    expect(read('--ink')).toBe('#F3E9DC');
  });

  it('data-theme changes colours, and only colours and shadows', () => {
    applyMode({ form: 'desktop', theme: 'cinema', motion: 'full' });
    expect(read('--surface-0')).toBe('#15100C');
    expect(read('--accent-text')).toBe('#E0A458');
    const radius = read('--radius-md');
    applyMode({ form: 'desktop', theme: 'matinee', motion: 'full' });
    expect(read('--surface-0')).toBe('#FBF7F1');
    expect(read('--accent-text')).toBe('#84541D');
    expect(read('--shadow-1').replace(/,\s*/g, ', ')).toBe('0 1px 2px #2a1f170f, 0 1px 3px #2a1f171a');
    applyMode({ form: 'desktop', theme: 'projector', motion: 'full' });
    expect(read('--surface-0')).toBe('#0A0705');
    expect(read('--shadow-1')).toBe('none');
    expect(read('--radius-md')).toBe(radius);
    expect(radius).toBe('12px');
  });

  it('a container with its own data-theme draws in it', () => {
    applyMode({ form: 'desktop', theme: 'cinema', motion: 'full' });
    const box = document.createElement('div');
    box.dataset['theme'] = 'matinee';
    document.body.append(box);
    try {
      expect(getComputedStyle(box).getPropertyValue('--surface-0').trim()).toBe('#FBF7F1');
    } finally {
      box.remove();
    }
  });

  it('matinee set on TV draws cinema', () => {
    applyMode({ form: 'tv', theme: 'matinee', motion: 'full' });
    expect(read('--surface-0')).toBe('#15100C');
  });
});
