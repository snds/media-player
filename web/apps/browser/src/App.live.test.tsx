// WEB-012 in the app: the event channel's events refresh what's on screen, and what's saved, for the
// profile signed in now. The server is fakeFetch; the channel is a FakeSocket the test speaks for.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@solidjs/testing-library';
import { afterEach, describe, expect, it } from 'vitest';
import { IDBFactory } from 'fake-indexeddb';
import type { DeviceCaps } from '@web/capabilities';
import { openCache, type CacheStore } from '@web/data';
import { FakeAdapter, type PlayerAdapter } from '@web/player';
import { App, SCAN_DONE_SHOW_MS, endedMessage, type AppDeps } from './App';
import { cookieServer, detail, discovery, films, item, json, profile, rails, session, tokens } from './fake-server';
import { fakeBroadcastBus, fakeSockets, itemsChanged, ready, scanProgress, watchChanged, type FakeSocket } from './fake-live';
import { fakeLocks } from './fake-session';
import type { LocksLike } from './session';

afterEach(cleanup);

const ORIGIN = 'http://127.0.0.1:8096';
type Route = (request: Request, body: unknown) => Response | Promise<Response>;
const film2 = item({ id: 'itm_2', title: 'Second film', sort_title: 'second film' });

interface Options {
  routes?: Record<string, Route>;
  cache?: Promise<CacheStore>;
  locks?: LocksLike;
  bus?: ReturnType<typeof fakeBroadcastBus>;
  sockets?: ReturnType<typeof fakeSockets>;
  jar?: { value?: string; keep?: string };
  setTimer?: AppDeps['setTimer'];
}

/** A server whose answers the test can change as it goes, with the live channel wired to FakeSockets. */
function setup(options: Options = {}) {
  const state = { home: rails({ recently_added: [item()] }), items: [item()], detail: detail() };
  let tickets = 0;
  const server = cookieServer(
    {
      'GET /.well-known/server': () => json(200, discovery),
      'GET /api/v1/auth/session': () => json(200, session()),
      'GET /api/v1/users/usr_1/profiles': () => json(200, { items: [profile()], next_cursor: null }),
      'GET /api/v1/libraries': () => json(200, { items: [films], next_cursor: null }),
      'GET /api/v1/home': () => json(200, state.home),
      'GET /api/v1/libraries/lib_1/items': () => json(200, { items: state.items, next_cursor: null }),
      'GET /api/v1/items/itm_1': () => json(200, state.detail),
      'POST /api/v1/events/tickets': () => {
        const n = ++tickets;
        return json(201, { ticket: `mpe_${n}`, expires_at_ms: 1, url: `/api/v1/events?ticket=mpe_${n}` });
      },
      ...options.routes,
    },
    options.jar ?? {},
  );
  const sockets = options.sockets ?? fakeSockets();
  const deps: AppDeps = {
    origin: ORIGIN,
    fetch: server.fetch,
    probe: async () => ({}) as DeviceCaps,
    createPlayer: () => new FakeAdapter({ durationMs: 6000 }) as PlayerAdapter,
    sleep: async () => {},
    ...(options.cache ? { cache: options.cache } : {}),
    ...(options.locks ? { locks: options.locks } : {}),
    ...(options.setTimer ? { setTimer: options.setTimer } : {}),
    live: {
      openSocket: sockets.open,
      random: () => 0,
      ...(options.bus ? { broadcast: () => options.bus!.channel() } : {}),
    },
  };
  const view = render(() => <App mode={{ form: 'desktop', theme: 'cinema', motion: 'full' }} deps={deps} />);
  return { calls: server.calls, state, sockets, view, tickets: () => tickets, jar: server.jar };
}

async function signIn(shared = false, within_: HTMLElement = document.body) {
  const q = within(within_);
  fireEvent.input(await q.findByLabelText('Username'), { target: { value: 'owner' } });
  fireEvent.input(q.getByLabelText('Password'), { target: { value: 'a passphrase' } });
  if (shared) fireEvent.click(q.getByLabelText('This is a shared computer'));
  fireEvent.click(q.getByRole('button', { name: 'Sign in' }));
  await q.findByRole('list', { name: 'Recently added' });
}

/** Signs in and waits for the channel to open and say it's ready. */
async function connected(t: ReturnType<typeof setup>, shared = false): Promise<FakeSocket> {
  await signIn(shared);
  await waitFor(() => expect(t.sockets.opened).toHaveLength(1));
  const socket = t.sockets.last();
  socket.send(ready());
  return socket;
}

const count = (calls: { path: string }[], path: string) => calls.filter((c) => c.path === path).length;

describe('WEB-012: the event channel', () => {
  it('opens once signed in, with a one-time ticket in the URL and never the access token', async () => {
    const t = setup();
    await connected(t);
    expect(t.sockets.opened.map((s) => s.url)).toEqual(['ws://127.0.0.1:8096/api/v1/events?ticket=mpe_1']);
    const ticket = t.calls.find((c) => c.path === '/api/v1/events/tickets')!;
    expect(ticket).toMatchObject({ method: 'POST', authorization: 'Bearer tok-1' });
    expect(t.sockets.last().url).not.toMatch(/tok-|Bearer|mpr_/);
  });

  it('opens nothing before signing in', async () => {
    const t = setup();
    await screen.findByLabelText('Username');
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(t.tickets()).toBe(0);
    expect(t.sockets.opened).toHaveLength(0);
  });

  it("watch_state.changed: Home's rails are read again and show the progress from another device", async () => {
    const t = setup();
    const socket = await connected(t);
    expect(screen.queryByRole('list', { name: 'Continue watching' })).toBeNull();
    const before = count(t.calls, '/api/v1/home?per_rail=20');
    t.state.home = rails({ continue_watching: [{ item: item(), position_secs: 120, duration_ms: 6_000_000 }], recently_added: [item()] });
    socket.send(watchChanged('prf_1', 'dev_2'));
    const rail = await screen.findByRole('list', { name: 'Continue watching' });
    expect(within(rail).getByRole('button', { name: /^Clip film/ })).toBeTruthy();
    expect(count(t.calls, '/api/v1/home?per_rail=20')).toBe(before + 1);
  });

  it("ignores a watch_state.changed for another profile: nothing is read again", async () => {
    const t = setup();
    const socket = await connected(t);
    const before = t.calls.length;
    socket.send(watchChanged('prf_other', 'dev_2'));
    await new Promise((resolve) => setTimeout(resolve, 400));
    expect(t.calls.length).toBe(before);
  });

  it('gathers a burst of events into one read of each thing on screen', async () => {
    const t = setup();
    const socket = await connected(t);
    const before = count(t.calls, '/api/v1/home?per_rail=20');
    for (let i = 0; i < 10; i++) socket.send(watchChanged());
    for (let i = 0; i < 10; i++) socket.send(itemsChanged('lib_1', [{ id: `itm_n${i}` }]));
    await waitFor(() => expect(count(t.calls, '/api/v1/home?per_rail=20')).toBe(before + 1));
    await new Promise((resolve) => setTimeout(resolve, 400));
    expect(count(t.calls, '/api/v1/home?per_rail=20')).toBe(before + 1);
  });

  it('an event during a refresh waits for it: never two reads of the rails at once, and the later event still gets its read', async () => {
    let inFlight = 0;
    let most = 0;
    let release: (() => void) | undefined;
    // Reads are held only once the channel is open.
    let live = false;
    const t = setup({
      routes: {
        'GET /api/v1/home': async () => {
          inFlight++;
          most = Math.max(most, inFlight);
          if (live) await new Promise<void>((resolve) => (release = resolve));
          inFlight--;
          return json(200, rails({ recently_added: [item()] }));
        },
      },
    });
    const socket = await connected(t);
    live = true;
    const before = count(t.calls, '/api/v1/home?per_rail=20');
    socket.send(watchChanged());
    await waitFor(() => expect(release).toBeDefined());
    // Another event while that read is held.
    socket.send(watchChanged());
    await new Promise((resolve) => setTimeout(resolve, 400));
    expect(count(t.calls, '/api/v1/home?per_rail=20')).toBe(before + 1);
    live = false;
    release!();
    await waitFor(() => expect(count(t.calls, '/api/v1/home?per_rail=20')).toBe(before + 2));
    expect(most).toBe(1);
  });

  it('library.items_changed on the open library: the grid and Recently added show the new film, without leaving the screen', async () => {
    const t = setup();
    const socket = await connected(t);
    fireEvent.click(screen.getByRole('button', { name: 'Films' }));
    const grid = await screen.findByRole('list', { name: 'Films' });
    expect(within(grid).getAllByRole('button')).toHaveLength(1);
    t.state.items = [item(), film2];
    t.state.home = rails({ recently_added: [film2, item()] });
    const homeBefore = count(t.calls, '/api/v1/home?per_rail=20');
    socket.send(itemsChanged('lib_1', [{ id: 'itm_2' }]));
    await waitFor(() => expect(within(screen.getByRole('list', { name: 'Films' })).getAllByRole('button')).toHaveLength(2));
    expect(screen.getByRole('list', { name: 'Films' })).toBe(grid);
    expect(count(t.calls, '/api/v1/home?per_rail=20')).toBe(homeBefore + 1);
    // Back on Home, the rails already have it.
    fireEvent.click(screen.getByRole('button', { name: 'Back to Home' }));
    const recent = await screen.findByRole('list', { name: 'Recently added' });
    expect(within(recent).getByRole('button', { name: /^Second film/ })).toBeTruthy();
  });

  it("library.items_changed for another library doesn't read the open one again", async () => {
    const t = setup();
    const socket = await connected(t);
    fireEvent.click(screen.getByRole('button', { name: 'Films' }));
    await screen.findByRole('list', { name: 'Films' });
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    const before = count(t.calls, '/api/v1/libraries/lib_1/items?limit=200');
    socket.send(itemsChanged('lib_other', [{ id: 'itm_x' }]));
    await waitFor(() => expect(count(t.calls, '/api/v1/home?per_rail=20')).toBeGreaterThan(1));
    await new Promise((resolve) => setTimeout(resolve, 300));
    expect(count(t.calls, '/api/v1/libraries/lib_1/items?limit=200')).toBe(before);
  });

  it("library.items_changed naming the open item: its page is read again; one naming another item isn't", async () => {
    const t = setup();
    const socket = await connected(t);
    fireEvent.click(screen.getByRole('button', { name: 'Films' }));
    fireEvent.click(within(await screen.findByRole('list', { name: 'Films' })).getByRole('button', { name: /^Clip film/ }));
    await screen.findByRole('heading', { name: 'Clip film' });
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
    const reads = () => count(t.calls, '/api/v1/items/itm_1');
    const before = reads();
    socket.send(itemsChanged('lib_1', [{ id: 'itm_other' }]));
    await new Promise((resolve) => setTimeout(resolve, 400));
    expect(reads()).toBe(before);
    t.state.detail = detail(item({ title: 'Clip film, restored' }));
    socket.send(itemsChanged('lib_1', [{ id: 'itm_1', change: 'updated' }]));
    await screen.findByRole('heading', { name: 'Clip film, restored' });
    expect(reads()).toBe(before + 1);
  });

  it('library.scan_progressed: a quiet line says how the scan is going, and goes a while after it finishes', async () => {
    const t = setup();
    const socket = await connected(t);
    const scans = screen.getByLabelText('Library scans');
    expect(scans.getAttribute('aria-live')).toBe('polite');
    expect(scans.closest('[role="alert"]')).toBeNull();
    // Films was on Home already, so its scan checks it again rather than adding it.
    socket.send(scanProgress('lib_1', 'running', 1200, 300));
    await waitFor(() => expect(scans.textContent).toBe('Checking Films: 300 files so far'));
    socket.send(scanProgress('lib_1', 'running', 1200, 320, 4000));
    await waitFor(() => expect(scans.textContent).toBe('Checking Films: 320 of about 4,000 files'));
    socket.send(scanProgress('lib_1', 'finished', 4000, 4000, 4000));
    await waitFor(() => expect(scans.textContent).toBe('Finished checking Films.'));
    // Gone after SCAN_DONE_SHOW_MS; checked with a short version of the wait below.
    expect(SCAN_DONE_SHOW_MS).toBeGreaterThanOrEqual(3000);
  });

  it('a library added after Home loaded: its scan is "Adding", under its real name, read once', async () => {
    const t = setup({ routes: { 'GET /api/v1/libraries/lib_new': () => json(200, { ...films, id: 'lib_new', name: 'Home videos' }) } });
    const socket = await connected(t);
    const scans = screen.getByLabelText('Library scans');
    socket.send(scanProgress('lib_new', 'running', 10, 1));
    await waitFor(() => expect(scans.textContent).toBe('Adding Home videos: 1 file so far'));
    socket.send(scanProgress('lib_new', 'running', 10, 120, 4000));
    await waitFor(() => expect(scans.textContent).toBe('Adding Home videos: 120 of about 4,000 files'));
    socket.send(scanProgress('lib_new', 'finished', 4000, 4000, 4000));
    await waitFor(() => expect(scans.textContent).toBe('Finished adding Home videos.'));
    expect(count(t.calls, '/api/v1/libraries/lib_new')).toBe(1);
  });

  it('a library whose name cannot be read is still said to be added', async () => {
    const t = setup();
    const socket = await connected(t);
    const scans = screen.getByLabelText('Library scans');
    socket.send(scanProgress('lib_gone', 'running', 10, 3, 9));
    await waitFor(() => expect(scans.textContent).toBe('Adding a library: 3 of about 9 files'));
    await waitFor(() => expect(count(t.calls, '/api/v1/libraries/lib_gone')).toBe(1));
  });

  it('a finished scan line goes after SCAN_DONE_SHOW_MS', async () => {
    const timers: { fn: () => void; ms: number }[] = [];
    // Real timers for everything but the scan line's, which the test fires itself.
    const setTimer = (fn: () => void, ms: number) => {
      if (ms === SCAN_DONE_SHOW_MS) {
        timers.push({ fn, ms });
        return () => {};
      }
      const id = setTimeout(fn, ms);
      return () => clearTimeout(id);
    };
    const t = setup({ setTimer });
    const socket = await connected(t);
    socket.send(scanProgress('lib_1', 'ended', 3, 1));
    const scans = screen.getByLabelText('Library scans');
    await waitFor(() => expect(scans.textContent).toBe('Checking Films stopped early.'));
    expect(timers).toHaveLength(1);
    timers[0]!.fn();
    await waitFor(() => expect(scans.textContent).toBe(''));
  });

  it('4001: back to the sign-in form, saying so, and the channel is never opened again', async () => {
    const t = setup();
    const socket = await connected(t);
    socket.closeWith(4001);
    await screen.findByRole('heading', { name: 'Sign in' });
    expect(screen.getByRole('alert').textContent).toBe(endedMessage('revoked'));
    await new Promise((resolve) => setTimeout(resolve, 1200));
    expect(t.tickets()).toBe(1);
    expect(t.sockets.opened).toHaveLength(1);
  });

  it('a dropped connection is opened again with a new ticket, and the screens are read again', async () => {
    const t = setup();
    const socket = await connected(t);
    const before = count(t.calls, '/api/v1/home?per_rail=20');
    socket.drop();
    await waitFor(() => expect(t.sockets.opened).toHaveLength(2), { timeout: 2000 });
    expect(t.sockets.last().url).toContain('ticket=mpe_2');
    t.sockets.last().send(ready());
    await waitFor(() => expect(count(t.calls, '/api/v1/home?per_rail=20')).toBe(before + 1));
  });

  it('signing out closes the channel and lets the lock go', async () => {
    const locks = fakeLocks();
    const t = setup({ locks });
    const socket = await connected(t);
    expect(locks.held.has('mp-events:dev_1')).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Sign out' }));
    await screen.findByRole('heading', { name: 'Sign in' });
    expect(socket.closedByApp).toBe(1000);
    await waitFor(() => expect(locks.held.has('mp-events:dev_1')).toBe(false));
  });

  it("a profile switch's goodbye to the old device doesn't end the new sign-in; the new device gets its own channel", async () => {
    let signIns = 0;
    const t: ReturnType<typeof setup> = setup({
      routes: {
        // A child's profile with no PIN: leaving it takes the account password, which is a new sign-in.
        'GET /api/v1/auth/session': () => json(200, session('prf_1', 'usr_1', profile('prf_1', 'Sam', true))),
        // The second sign-in makes a new device, as the server does for a profile switch (WEB-036).
        'POST /api/v1/auth/password': () => {
          signIns++;
          const { refresh_token: _drop, ...rest } = tokens;
          void _drop;
          return json(200, { ...rest, access_token: `tok-s${signIns}`, device_id: `dev_${signIns}`, shared_computer: false });
        },
        // Signing the old device out closes its channel with 4001, as the server does.
        'POST /api/v1/auth/sign-out': () => {
          t.sockets.opened[0]?.closeWith(4001);
          return new Response(null, { status: 204 });
        },
      },
    });
    await connected(t);
    fireEvent.click(screen.getByRole('button', { name: 'Switch profile' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Use the account password' }));
    fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'owner' } });
    fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
    fireEvent.submit(screen.getByRole('button', { name: 'Continue' }).closest('form')!);
    // One profile: no picker, straight back to Home on the new device.
    await waitFor(() => expect(t.sockets.opened).toHaveLength(2));
    expect(signIns).toBe(2);
    // The old device's channel was closed with 4001 by that sign-out: ignored, and never opened again.
    await new Promise((resolve) => setTimeout(resolve, 100));
    expect(screen.queryByRole('heading', { name: 'Sign in' })).toBeNull();
    expect(screen.getByText('Watching as Sam')).toBeTruthy();
    expect(t.calls.filter((c) => c.path === '/api/v1/events/tickets').map((c) => c.authorization)).toEqual(['Bearer tok-s1', 'Bearer tok-s2']);
  });

  it('a switch with the profile route (SRV-037) closes the channel and opens a new one, which the server binds to the new profile', async () => {
    // The device stays the same; the server only picks a switch up on a channel at its next recheck, so
    // the app starts the channel again itself.
    let on = 'prf_1';
    // One profile at sign-in, so no picker then; Mia is there by the time Switch profile lists them.
    let withMia = false;
    const t = setup({
      routes: {
        'GET /api/v1/auth/session': () => json(200, session(on, 'usr_1', profile(on, on === 'prf_1' ? 'Sam' : 'Mia', on !== 'prf_1'))),
        'GET /api/v1/users/usr_1/profiles': () =>
          json(200, { items: [profile('prf_1', 'Sam'), ...(withMia ? [profile('prf_kids', 'Mia', true)] : [])], next_cursor: null }),
        'PUT /api/v1/auth/session/profile': (_request, body) => {
          on = (body as { profile_id: string }).profile_id;
          return json(200, session(on, 'usr_1', profile(on, 'Mia', true)));
        },
      },
    });
    const first = await connected(t);
    withMia = true;
    fireEvent.click(screen.getByRole('button', { name: 'Switch profile' }));
    fireEvent.click(await screen.findByRole('button', { name: /^Mia/ }));
    await screen.findByText('Watching as Mia');
    await waitFor(() => expect(t.sockets.opened).toHaveLength(2));
    expect(first.closedByApp).toBe(1000);
    expect(count(t.calls, '/api/v1/events/tickets')).toBe(2);
  });
});

describe('WEB-012 and WEB-105: on a shared computer, live refreshes write nothing to IndexedDB', () => {
  /** A cache on fake IndexedDB that counts its writes. */
  function countingCache() {
    let puts = 0;
    const cache = openCache({ indexedDB: new IDBFactory() }).then(
      (store): CacheStore => ({
        ...store,
        persistent: store.persistent,
        get: (s, k) => store.get(s, k),
        put: async (s, k, v) => {
          puts++;
          await store.put(s, k, v);
        },
        clearScope: (s) => store.clearScope(s),
        clearAll: () => store.clearAll(),
        close: () => store.close(),
      }),
    );
    return { cache, puts: () => puts };
  }

  it('shared: the event is acted on, and IndexedDB gets nothing', async () => {
    const { cache, puts } = countingCache();
    const t = setup({ cache });
    const socket = await connected(t, true);
    expect(puts()).toBe(0);
    t.state.home = rails({ continue_watching: [{ item: item(), position_secs: 120, duration_ms: 6_000_000 }], recently_added: [item()] });
    socket.send(watchChanged());
    await screen.findByRole('list', { name: 'Continue watching' });
    expect(puts()).toBe(0);
  });

  it('not shared: the same refresh is saved, as every read is', async () => {
    const { cache, puts } = countingCache();
    const t = setup({ cache });
    const socket = await connected(t);
    await waitFor(() => expect(puts()).toBeGreaterThan(0));
    const before = puts();
    t.state.home = rails({ continue_watching: [{ item: item(), position_secs: 120, duration_ms: 6_000_000 }], recently_added: [item()] });
    socket.send(watchChanged());
    await screen.findByRole('list', { name: 'Continue watching' });
    await waitFor(() => expect(puts()).toBe(before + 1));
  });
});

describe('WEB-012: two tabs share one connection', () => {
  it('only one tab opens the channel; an event reaches both; when the first closes, the second takes over and reads its screens again', async () => {
    const locks = fakeLocks();
    const bus = fakeBroadcastBus();
    const sockets = fakeSockets();
    const jar = {};
    const first = setup({ locks, bus, sockets, jar });
    await signIn(false, first.view.container);
    await waitFor(() => expect(sockets.opened).toHaveLength(1));
    sockets.last().send(ready());
    const second = setup({ locks, bus, sockets, jar });
    // Signed in from the shared cookie, like a new tab.
    await within(second.view.container).findByRole('list', { name: 'Recently added' });
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(sockets.opened).toHaveLength(1);

    const progress = rails({ continue_watching: [{ item: item(), position_secs: 120, duration_ms: 6_000_000 }], recently_added: [item()] });
    first.state.home = progress;
    second.state.home = progress;
    sockets.last().send(watchChanged());
    await within(first.view.container).findByRole('list', { name: 'Continue watching' });
    await within(second.view.container).findByRole('list', { name: 'Continue watching' });

    // The first tab closes: the second opens the device's channel itself, and reads its screens again.
    const homeReads = count(second.calls, '/api/v1/home?per_rail=20');
    first.view.unmount();
    await waitFor(() => expect(sockets.opened).toHaveLength(2));
    expect(sockets.opened[0]!.closedByApp).toBe(1000);
    sockets.last().send(ready());
    await waitFor(() => expect(count(second.calls, '/api/v1/home?per_rail=20')).toBe(homeReads + 1));
  });
});
