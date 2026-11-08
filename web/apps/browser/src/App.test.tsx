import { createRequire } from 'node:module';
import fs from 'node:fs';
import { cleanup, fireEvent, render, screen, waitFor } from '@solidjs/testing-library';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { IDBFactory } from 'fake-indexeddb';
import type { DeviceCaps } from '@web/capabilities';
import { openCache, type CacheStore } from '@web/data';
import { FakeAdapter, type PlayerAdapter } from '@web/player';
import { applyMode } from '@web/ui';
import { App, endedMessage, type AppDeps } from './App';
import { accessOnly, answer, clip, cookieServer, discovery, films, json, problem, profile, session } from './fake-server';

const css = fs.readFileSync(createRequire(import.meta.url).resolve('@ds/tokens/tokens.css'), 'utf8');
const read = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

beforeAll(() => {
  const style = document.createElement('style');
  style.textContent = css;
  document.head.append(style);
});

afterEach(cleanup);

const ORIGIN = 'http://127.0.0.1:8096';
const report = { schema_version: 1, surface: 'web', engines: [{ engine: 'mse' }] } as unknown as DeviceCaps;

type Route = () => Response | Promise<Response>;

/** The browser's cookie jar, shared between "reloads" by passing the same one. */
type Jar = { value?: string; keep?: string };

function setup(overrides: Record<string, Route> = {}, engine = 'mse', cache?: Promise<CacheStore>, extra: Partial<AppDeps> = {}, jar: Jar = {}) {
  const server = cookieServer({
    'GET /.well-known/server': () => json(200, discovery),
    'GET /api/v1/auth/session': () => json(200, session()),
    'GET /api/v1/users/usr_1/profiles': () => json(200, { items: [profile()], next_cursor: null }),
    'GET /api/v1/libraries': () => json(200, { items: [films], next_cursor: null }),
    'GET /api/v1/libraries/lib_1/files': () => json(200, { items: [clip], next_cursor: null }),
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
  render(() => <App mode={{ form: 'desktop', theme: 'dark', motion: 'full' }} deps={deps} />);
  return { calls: server.calls, players, probes: () => probes, jar: server.jar };
}

/** Waits for the form (the app first asks the server whether this browser is signed in), then signs in. */
async function signIn(shared = false) {
  fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'owner' } });
  fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
  if (shared) fireEvent.click(screen.getByLabelText('This is a shared computer'));
  fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
}

async function signInAndOpenClip() {
  await signIn();
  fireEvent.click(await screen.findByRole('button', { name: 'Films' }));
  fireEvent.click(await screen.findByRole('button', { name: 'clip.mkv' }));
  await screen.findByRole('heading', { name: 'clip.mkv' });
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
      '/api/v1/libraries',
      '/api/v1/libraries/lib_1/files?limit=200',
      // One profile: nobody is asked who's watching (WEB-036).
      '/api/v1/users/usr_1/profiles?limit=200',
    ]);
    for (const c of after) expect(c.authorization).toBe('Bearer tok-1');
  });

  it("shows the file's facts from the scan", async () => {
    setup();
    await signInAndOpenClip();
    const facts = screen.getByText('Length').parentElement!.textContent;
    expect(facts).toContain('0 min 6 s');
    expect(facts).toContain('h264, 320 × 180');
    expect(facts).toContain('aac, 2 channels');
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

  it("can't open a file the scan couldn't read", async () => {
    setup({ 'GET /api/v1/libraries/lib_1/files': () => json(200, { items: [{ ...clip, probe_status: 'failed' }], next_cursor: null }) });
    fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'owner' } });
    fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
    fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Films' }));
    expect(((await screen.findByRole('button', { name: 'clip.mkv' })) as HTMLButtonElement).disabled).toBe(true);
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
  await screen.findByRole('button', { name: 'clip.mkv' });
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

  it("shows a library's saved files before the server answers, and their details", async () => {
    const { store } = await primed();
    const answer = held(() => json(200, { items: [clip], next_cursor: null }));
    setup({ 'GET /api/v1/libraries/lib_1/files': answer.route }, 'mse', Promise.resolve(store));
    await signIn();
    fireEvent.click(await screen.findByRole('button', { name: 'Films' }));
    fireEvent.click(await screen.findByRole('button', { name: 'clip.mkv' }));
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
    await screen.findByRole('button', { name: 'clip.mkv' });
    answer.release();
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(screen.getByRole('button', { name: 'clip.mkv' })).toBeTruthy();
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
    expect(await store.get(scope, 'files:lib_1')).toBeUndefined();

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
    expect(calls.map((c) => c.path).sort()).toEqual(['/.well-known/server', '/api/v1/auth/refresh', '/api/v1/auth/session', '/api/v1/libraries']);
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
      { 'GET /api/v1/libraries/lib_1/files': () => problem(401, 'AUTH.TOKEN_REVOKED', 'This device was signed out') },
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

describe('tokens.css responds to the mode attributes in a DOM', () => {
  it('data-theme changes colours', () => {
    applyMode({ form: 'desktop', theme: 'dark', motion: 'full' });
    const dark = read('--color-surface-base');
    applyMode({ form: 'desktop', theme: 'light', motion: 'full' });
    expect(dark).toBe('#121212');
    expect(read('--color-surface-base')).toBe('#f5f5f5');
  });

  it('data-form changes sizes', () => {
    applyMode({ form: 'handheld', theme: 'dark', motion: 'full' });
    expect(read('--size-type-body')).toBe('1rem');
    applyMode({ form: 'tv', theme: 'dark', motion: 'full' });
    expect(read('--size-type-body')).toBe('1.875rem');
  });

  it('combined attributes beat single ones', () => {
    applyMode({ form: 'tv', theme: 'high-contrast', motion: 'full' });
    expect(read('--focus-ring-width')).toBe('8px');
    applyMode({ form: 'tv', theme: 'dark', motion: 'reduced' });
    expect(read('--motion-rail-distance')).toBe('0px');
  });

  it('light set directly on TV still shows dark values', () => {
    const root = document.documentElement;
    root.dataset['form'] = 'tv';
    root.dataset['theme'] = 'light';
    expect(read('--color-surface-base')).toBe('#121212');
  });
});
