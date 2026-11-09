// WEB-039 (LAN part) in the app: "Devices asking to join". Only a sign-in the server lets manage devices
// sees it; approve asks for a profile and whether the device is unattended; turn away asks to confirm; the
// list is read again when the event channel says the queue changed, and a request is dropped at its
// expires_at on the test's clock.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import { createApiClient, type components } from '@web/api';
import type { DeviceCaps } from '@web/capabilities';
import { FakeAdapter, type PlayerAdapter } from '@web/player';
import { App, type AppDeps } from './App';
import { cookieServer, discovery, fakeFetch, films, item, json, pairingRequest, problem, profile, rails, session } from './fake-server';
import { fakeSockets } from './fake-live';
import { manualTime } from './fake-session';
import { PAIRING_TICK_MS } from './pairing';
import { PairingScreen } from './PairingScreen';

afterEach(cleanup);

const ORIGIN = 'http://127.0.0.1:8096';
const START = Date.parse('2026-11-08T12:00:00Z');
const ADMIN = ['browse_libraries', 'manage_users', 'manage_playback', 'manage_devices', 'approve_devices'];
type Queue = components['schemas']['PairingRequestList'];
type Route = (request: Request) => Response | Promise<Response>;

const account = (id: string, display_name: string, role: string) => ({
  id,
  username: display_name.toLowerCase(),
  display_name,
  role,
  is_disabled: false,
  has_password: true,
  created_at: '2026-11-07T00:00:00Z',
});

const pairingEvent = (requestId: string, change: string) =>
  ({ type: 'pairing.queue_changed', version: 1, id: 'evt_p', occurred_at_ms: 1, data: { pairing: { request_id: requestId, change } } });

function setup(permissions: string[] = ADMIN, routes: Record<string, Route> = {}) {
  const time = manualTime();
  let clock = START;
  const state: { queue: Queue | (() => Response) } = {
    queue: {
      items: [
        pairingRequest(),
        pairingRequest({ id: 'pair_2', device_name: 'Bedroom TV', platform: 'webos', model: null, address: '192.168.1.41', user_code: 'MNPQ-RSTV', same_name_count: 1, requested_at: '2026-11-08T11:59:40Z', expires_at: '2026-11-08T12:09:40Z' }),
      ],
      next_cursor: null,
    },
  };
  let tickets = 0;
  let ownReads = 0;
  const sockets = fakeSockets();
  const server = cookieServer({
    'GET /.well-known/server': () => json(200, discovery),
    'GET /api/v1/auth/session': () => json(200, { ...session(), permissions }),
    // One profile at sign-in, so no picker; the kids profile is added before the approve form reads them.
    'GET /api/v1/users/usr_1/profiles': () =>
      json(200, { items: ownReads++ === 0 ? [profile()] : [profile(), profile('prf_k', 'Little one', true)], next_cursor: null }),
    'GET /api/v1/users/usr_2/profiles': () => json(200, { items: [profile('prf_2', 'Alex', false, 'usr_2')], next_cursor: null }),
    'GET /api/v1/users': () =>
      json(200, { items: [account('usr_1', 'Owner', 'owner'), account('usr_2', 'Alex', 'member'), account('usr_9', 'Backup tool', 'automation')], next_cursor: null }),
    'GET /api/v1/libraries': () => json(200, { items: [films], next_cursor: null }),
    'GET /api/v1/home': () => json(200, rails({ recently_added: [item()] })),
    'GET /api/v1/pairing-requests': () => (typeof state.queue === 'function' ? state.queue() : json(200, state.queue)),
    'POST /api/v1/pairing-requests/pair_1/approve': () => new Response(null, { status: 204 }),
    'POST /api/v1/pairing-requests/pair_2/approve': () => new Response(null, { status: 204 }),
    'POST /api/v1/pairing-requests/pair_1/deny': () => new Response(null, { status: 204 }),
    'POST /api/v1/pairing-requests/pair_2/deny': () => new Response(null, { status: 204 }),
    'POST /api/v1/events/tickets': () => {
      const n = ++tickets;
      return json(201, { ticket: `mpe_${n}`, expires_at_ms: 1, url: `/api/v1/events?ticket=mpe_${n}` });
    },
    ...routes,
  });
  const deps: AppDeps = {
    origin: ORIGIN,
    fetch: server.fetch,
    probe: async () => ({}) as DeviceCaps,
    createPlayer: () => new FakeAdapter({ durationMs: 6000 }) as PlayerAdapter,
    sleep: async () => {},
    now: () => clock,
    setTimer: time.setTimer,
    live: { openSocket: sockets.open, random: () => 0 },
  };
  render(() => <App mode={{ form: 'desktop', theme: 'cinema', motion: 'full' }} deps={deps} />);
  const reads = () => server.calls.filter((c) => c.path.startsWith('/api/v1/pairing-requests?')).length;
  const posts = () => server.calls.filter((c) => c.method === 'POST' && c.path.startsWith('/api/v1/pairing-requests/'));
  const advance = (ms: number) => {
    clock += ms;
    time.advance(ms);
  };
  return { state, reads, posts, advance, time, sockets, calls: server.calls };
}

async function signIn() {
  fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'owner' } });
  fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
  fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
  await screen.findByRole('list', { name: 'Recently added' });
}

/** Signs in, opens the queue, and waits for its list. */
async function openQueue() {
  await signIn();
  fireEvent.click(screen.getByRole('button', { name: 'Devices asking to join' }));
  return screen.findByRole('list', { name: 'Devices asking to join' });
}

const names = (list: HTMLElement) => within(list).getAllByRole('heading', { level: 2 }).map((h) => h.textContent);
const statusLines = () => screen.getAllByRole('status').map((s) => s.textContent);

describe('WEB-039: who is offered the queue', () => {
  it('is offered only to a sign-in the server lets manage devices', async () => {
    setup(['browse_libraries', 'manage_playback']);
    await signIn();
    expect(screen.getByRole('button', { name: 'Server overview' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Devices asking to join' })).toBeNull();
  });

  it("sits next to Server overview in the account bar, as a real button, and isn't offered on its own screen", async () => {
    setup();
    await signIn();
    const bar = screen.getByRole('navigation', { name: 'Account' });
    const buttons = within(bar).getAllByRole('button').map((b) => b.textContent);
    expect(buttons.slice(0, 2)).toEqual(['Server overview', 'Devices asking to join']);
    const open = within(bar).getByRole('button', { name: 'Devices asking to join' });
    expect(open.getAttribute('type')).toBe('button');
    fireEvent.click(open);
    await screen.findByRole('heading', { level: 1, name: 'Devices asking to join' });
    expect(within(bar).queryByRole('button', { name: 'Devices asking to join' })).toBeNull();
  });

  it('shows the normal not-allowed screen when the server refuses, and reads nothing more', async () => {
    const t = setup();
    t.state.queue = () => problem(403, 'AUTH.FORBIDDEN', "This account can't do that");
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Devices asking to join' }));
    expect(await screen.findByRole('heading', { name: "You can't open this" })).toBeTruthy();
    await waitFor(() => expect(t.sockets.opened).toHaveLength(1));
    t.sockets.last().send(pairingEvent('pair_3', 'requested'));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(t.reads()).toBe(1);
  });
});

describe('WEB-039: the list', () => {
  it("shows each request's name, kind, model, address, how long ago, when it runs out and its code", async () => {
    setup();
    const list = await openQueue();
    expect(names(list)).toEqual(['Living Room TV', 'Bedroom TV']);
    const [first, second] = within(list).getAllByRole('listitem');
    const facts = (li: HTMLElement) => {
      const dts = [...li.querySelectorAll('dt')].map((d) => d.textContent);
      const dds = [...li.querySelectorAll('dd')].map((d) => d.textContent);
      return Object.fromEntries(dts.map((d, i) => [d, dds[i]]));
    };
    expect(facts(first!)).toMatchObject({ Kind: 'Apple TV', Model: 'Apple TV 4K', Address: '192.168.1.40', Asked: '2 min ago' });
    expect(facts(first!)['Runs out']).toMatch(/^in 8 min, at /);
    expect(facts(second!)).toMatchObject({ Kind: 'LG TV (webOS)', Model: 'Not given', Asked: 'just now' });
    expect(within(first!).getByText('BCDF-GHJK')).toBeTruthy();
    expect(within(second!).getByText('MNPQ-RSTV')).toBeTruthy();
    expect(statusLines()).toContain('2 devices are asking to join.');
  });

  it('warns only on a request whose name another device already uses, and gives the advice on each', async () => {
    setup();
    const list = await openQueue();
    const [first, second] = within(list).getAllByRole('listitem');
    expect(within(first!).queryByText(/Warning:/)).toBeNull();
    expect(second!.querySelector('.app__warning')?.textContent).toBe(
      'Warning: Another device already uses the name “Bedroom TV”. One of them may be pretending to be yours. Approve only if the code on the TV matches.',
    );
    expect(within(first!).getByText('Only approve a device you can see in front of you, showing this code.')).toBeTruthy();
  });

  it('reads every page of the queue', async () => {
    const t = setup(ADMIN, {
      'GET /api/v1/pairing-requests': (r) =>
        new URL(r.url).searchParams.get('cursor') === 'next'
          ? json(200, { items: [pairingRequest({ id: 'pair_2', device_name: 'Bedroom TV' })], next_cursor: null })
          : json(200, { items: [pairingRequest()], next_cursor: 'next' }),
    });
    const list = await openQueue();
    expect(names(list)).toEqual(['Living Room TV', 'Bedroom TV']);
    expect(t.calls.filter((c) => c.path.startsWith('/api/v1/pairing-requests?')).map((c) => c.path)).toEqual([
      '/api/v1/pairing-requests?limit=50',
      '/api/v1/pairing-requests?limit=50&cursor=next',
    ]);
  });

  it('says plainly when nobody is asking', async () => {
    const t = setup();
    t.state.queue = { items: [], next_cursor: null };
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Devices asking to join' }));
    await waitFor(() => expect(statusLines()).toContain('No devices are asking to join.'));
    expect(screen.queryByRole('list', { name: 'Devices asking to join' })).toBeNull();
  });
});

describe('WEB-039: approving', () => {
  it("asks which of the household's profiles the device gets, and whether it's unattended, then approves with them", async () => {
    const t = setup();
    const list = await openQueue();
    const approve = within(list).getByRole('button', { name: 'Approve Living Room TV, code BCDF-GHJK' });
    expect(approve.tagName).toBe('BUTTON');
    fireEvent.click(approve);
    const dialog = await screen.findByRole('dialog', { name: 'Approve “Living Room TV”?' });
    expect(within(dialog).getByText('BCDF-GHJK')).toBeTruthy();
    const select = within(dialog).getByLabelText('Profile it will use') as HTMLSelectElement;
    expect(document.activeElement).toBe(select);
    // Own profiles first, then each account the owner may bind; never an automation account.
    const groups = [...select.querySelectorAll('optgroup')].map((g) => [g.label, [...g.querySelectorAll('option')].map((o) => o.textContent)]);
    expect(groups).toEqual([
      ['Your profiles', ['Sam', 'Little one (kids)']],
      ['Alex', ['Alex']],
    ]);
    expect(t.calls.some((c) => c.path.startsWith('/api/v1/users/usr_9/'))).toBe(false);

    // Nothing is chosen for the admin: Approve without a profile asks for one and sends nothing.
    fireEvent.submit(select.form!);
    expect(within(dialog).getByRole('alert').textContent).toBe('Choose the profile this device will use.');
    expect(t.posts()).toHaveLength(0);

    fireEvent.change(select, { target: { value: 'prf_2' } });
    fireEvent.click(within(dialog).getByLabelText(/It plays with nobody signed in/));
    t.state.queue = { items: [pairingRequest({ id: 'pair_2', device_name: 'Bedroom TV', user_code: 'MNPQ-RSTV' })], next_cursor: null };
    fireEvent.click(within(dialog).getByRole('button', { name: 'Approve' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(t.posts().map((c) => [c.path, c.body])).toEqual([['/api/v1/pairing-requests/pair_1/approve', { profile_id: 'prf_2', is_unattended: true }]]);
    expect(statusLines()).toContain('Approved “Living Room TV”. It signs in at its next check, within a few seconds.');
    await waitFor(() => expect(names(screen.getByRole('list', { name: 'Devices asking to join' }))).toEqual(['Bedroom TV']));
    // Its button went with it, so focus lands on the screen's heading.
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('heading', { level: 1, name: 'Devices asking to join' })));
  });

  it('sends is_unattended false unless it is ticked', async () => {
    const t = setup();
    const list = await openQueue();
    fireEvent.click(within(list).getByRole('button', { name: /^Approve Living Room TV/ }));
    const dialog = await screen.findByRole('dialog');
    fireEvent.change(within(dialog).getByLabelText('Profile it will use'), { target: { value: 'prf_1' } });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Approve' }));
    await waitFor(() => expect(t.posts()).toHaveLength(1));
    expect(t.posts()[0]!.body).toEqual({ profile_id: 'prf_1', is_unattended: false });
  });

  it('Cancel and Escape close it, send nothing, and put focus back on the button that opened it', async () => {
    const t = setup();
    const list = await openQueue();
    const approve = within(list).getByRole('button', { name: /^Approve Living Room TV/ });
    fireEvent.click(approve);
    let dialog = await screen.findByRole('dialog');
    fireEvent.click(within(dialog).getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(approve));

    fireEvent.click(approve);
    dialog = await screen.findByRole('dialog');
    fireEvent.keyDown(within(dialog).getByLabelText('Profile it will use'), { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(approve));
    expect(t.posts()).toHaveLength(0);
    // The profiles were read once for both openings.
    expect(t.calls.filter((c) => c.path.startsWith('/api/v1/users/usr_1/profiles')).length).toBe(2); // one at sign-in, one for the form
  });

  it('a request answered elsewhere: says it is no longer waiting, and closes', async () => {
    const t = setup(ADMIN, { 'POST /api/v1/pairing-requests/pair_1/approve': () => problem(404, 'REQUEST.NOT_FOUND', "That doesn't exist.") });
    const list = await openQueue();
    fireEvent.click(within(list).getByRole('button', { name: /^Approve Living Room TV/ }));
    const dialog = await screen.findByRole('dialog');
    fireEvent.change(within(dialog).getByLabelText('Profile it will use'), { target: { value: 'prf_1' } });
    t.state.queue = { items: [], next_cursor: null };
    fireEvent.click(within(dialog).getByRole('button', { name: 'Approve' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(statusLines()).toContain('The request from “Living Room TV” is no longer waiting. It may have run out, or someone else answered it.');
  });

  it('a profile the server refuses: says so in the dialog, which stays open for another choice', async () => {
    setup(ADMIN, { 'POST /api/v1/pairing-requests/pair_1/approve': () => problem(404, 'REQUEST.NOT_FOUND', "That doesn't exist.") });
    const list = await openQueue();
    fireEvent.click(within(list).getByRole('button', { name: /^Approve Living Room TV/ }));
    const dialog = await screen.findByRole('dialog');
    fireEvent.change(within(dialog).getByLabelText('Profile it will use'), { target: { value: 'prf_2' } });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Approve' }));
    expect((await within(dialog).findByRole('alert')).textContent).toBe("The server wouldn't give this device that profile. Choose another one.");
    expect(screen.getByRole('dialog')).toBe(dialog);
  });

  it('a 403 on approving shows the not-allowed screen', async () => {
    setup(ADMIN, { 'POST /api/v1/pairing-requests/pair_1/approve': () => problem(403, 'AUTH.FORBIDDEN', 'No') });
    const list = await openQueue();
    fireEvent.click(within(list).getByRole('button', { name: /^Approve Living Room TV/ }));
    const dialog = await screen.findByRole('dialog');
    fireEvent.change(within(dialog).getByLabelText('Profile it will use'), { target: { value: 'prf_1' } });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Approve' }));
    expect(await screen.findByRole('heading', { name: "You can't open this" })).toBeTruthy();
    expect(screen.queryByRole('dialog')).toBeNull();
  });
});

describe('WEB-039: turning away', () => {
  it('asks first, with Cancel focused, then denies and drops the row', async () => {
    const t = setup();
    const list = await openQueue();
    fireEvent.click(within(list).getByRole('button', { name: 'Turn away Bedroom TV, code MNPQ-RSTV' }));
    const dialog = await screen.findByRole('dialog', { name: 'Turn away “Bedroom TV”?' });
    expect(document.activeElement).toBe(within(dialog).getByRole('button', { name: 'Cancel' }));
    // The same-name warning is repeated where the decision is made.
    expect(within(dialog).getByText(/Another device already uses the name “Bedroom TV”/)).toBeTruthy();
    expect(t.posts()).toHaveLength(0);
    t.state.queue = { items: [pairingRequest()], next_cursor: null };
    fireEvent.click(within(dialog).getByRole('button', { name: 'Turn away' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(t.posts().map((c) => [c.path, c.body])).toEqual([['/api/v1/pairing-requests/pair_2/deny', undefined]]);
    expect(names(screen.getByRole('list', { name: 'Devices asking to join' }))).toEqual(['Living Room TV']);
    expect(statusLines()).toContain('Turned away “Bedroom TV”. It can ask again.');
  });

  it('says a DEVICE problem in plain words', async () => {
    setup(ADMIN, { 'POST /api/v1/pairing-requests/pair_2/deny': () => problem(409, 'DEVICE.ACCESS_DENIED', 'Access denied') });
    const list = await openQueue();
    fireEvent.click(within(list).getByRole('button', { name: /^Turn away Bedroom TV/ }));
    const dialog = await screen.findByRole('dialog');
    fireEvent.click(within(dialog).getByRole('button', { name: 'Turn away' }));
    expect((await within(dialog).findByRole('alert')).textContent).toBe('That device was already turned away.');
  });
});

describe('WEB-039: live', () => {
  it('reads the list again when the event channel says the queue changed, and announces the new count', async () => {
    const t = setup();
    await openQueue();
    await waitFor(() => expect(t.sockets.opened).toHaveLength(1));
    expect(t.reads()).toBe(1);
    t.state.queue = {
      items: [pairingRequest(), pairingRequest({ id: 'pair_2', device_name: 'Bedroom TV' }), pairingRequest({ id: 'pair_3', device_name: 'Kitchen TV' })],
      next_cursor: null,
    };
    t.sockets.last().send(pairingEvent('pair_3', 'requested'));
    await waitFor(() => expect(names(screen.getByRole('list', { name: 'Devices asking to join' }))).toEqual(['Living Room TV', 'Bedroom TV', 'Kitchen TV']));
    expect(t.reads()).toBe(2);
    expect(statusLines()).toContain('3 devices are asking to join.');
  });

  it('a request answered elsewhere while its dialog is open: the dialog closes and says why', async () => {
    const t = setup();
    const list = await openQueue();
    await waitFor(() => expect(t.sockets.opened).toHaveLength(1));
    fireEvent.click(within(list).getByRole('button', { name: /^Turn away Living Room TV/ }));
    await screen.findByRole('dialog');
    t.state.queue = { items: [], next_cursor: null };
    t.sockets.last().send(pairingEvent('pair_1', 'approved'));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(statusLines()).toContain('The request from “Living Room TV” is no longer waiting. Someone may have answered it.');
  });

  it('drops a request at its expires_at on its own, with no event and no read, and says so', async () => {
    const t = setup();
    await openQueue();
    // Living Room TV runs out at 12:08:00, Bedroom TV at 12:09:40. The screen wakes at the sooner of the next
    // expiry and its 30-second tick for the times shown.
    // (The other timer is the sign-in's own refresh.)
    expect(t.time.pending()).toContain(PAIRING_TICK_MS);
    const timers = t.time.pending().length;
    for (let i = 0; i < 15; i++) t.advance(PAIRING_TICK_MS);
    // 12:07:30: both still there, and the times have moved on.
    let list = screen.getByRole('list', { name: 'Devices asking to join' });
    expect(names(list)).toEqual(['Living Room TV', 'Bedroom TV']);
    expect(within(list).getAllByText(/^in under a minute, at /)).toHaveLength(1);
    expect(within(list).getAllByText(/^in 3 min, at /)).toHaveLength(1);
    expect(within(list).getByText('9 min ago')).toBeTruthy();
    t.advance(PAIRING_TICK_MS - 1);
    expect(names(screen.getByRole('list', { name: 'Devices asking to join' }))).toEqual(['Living Room TV', 'Bedroom TV']);
    t.advance(1);
    await waitFor(() => expect(names(screen.getByRole('list', { name: 'Devices asking to join' }))).toEqual(['Bedroom TV']));
    expect(statusLines()).toContain('The request from “Living Room TV” ran out.');
    expect(statusLines()).toContain('1 device is asking to join.');
    expect(t.reads()).toBe(1);
    // Then the last one, at 12:09:40, and no timer after.
    t.advance(100_000);
    await waitFor(() => expect(statusLines()).toContain('No devices are asking to join.'));
    list = screen.queryByRole('list', { name: 'Devices asking to join' }) as HTMLElement;
    expect(list).toBeNull();
    expect(t.time.pending()).toHaveLength(timers - 1);
  });

  it('closes the dialog of a request that runs out while it is open', async () => {
    const t = setup();
    const list = await openQueue();
    fireEvent.click(within(list).getByRole('button', { name: /^Turn away Living Room TV/ }));
    await screen.findByRole('dialog');
    t.advance(8 * 60_000);
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(statusLines()).toContain('The request from “Living Room TV” ran out.');
  });

  it('leaving the screen stops its timer and its reads', async () => {
    const t = setup();
    await openQueue();
    await waitFor(() => expect(t.sockets.opened).toHaveLength(1));
    fireEvent.click(screen.getByRole('button', { name: 'Back to Home' }));
    await screen.findByRole('list', { name: 'Recently added' });
    t.sockets.last().send(pairingEvent('pair_3', 'requested'));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(t.reads()).toBe(1);
  });
});

describe('WEB-039: the queue reads at once when the event channel comes back', () => {
  it('reads again on a resync', async () => {
    const time = manualTime();
    const server = fakeFetch({ 'GET /api/v1/pairing-requests': () => json(200, { items: [], next_cursor: null }) });
    const client = createApiClient({ baseUrl: ORIGIN, fetch: server.fetch, accessToken: () => 'tok' });
    const [resync, setResync] = createSignal(0);
    render(() => <PairingScreen client={client} setTimer={time.setTimer} now={() => START} resync={resync} changes={() => 0} onBack={() => {}} />);
    await screen.findByText('No devices are asking to join.');
    expect(server.calls).toHaveLength(1);
    setResync(1);
    await waitFor(() => expect(server.calls).toHaveLength(2));
  });

  it('a burst of changes during a read costs one more read, not one each', async () => {
    const time = manualTime();
    let release: (() => void) | undefined;
    let n = 0;
    const server = fakeFetch({
      'GET /api/v1/pairing-requests': async () => {
        n++;
        if (n === 2) await new Promise<void>((resolve) => (release = resolve));
        return json(200, { items: [], next_cursor: null });
      },
    });
    const client = createApiClient({ baseUrl: ORIGIN, fetch: server.fetch, accessToken: () => 'tok' });
    const [changes, setChanges] = createSignal(0);
    render(() => <PairingScreen client={client} setTimer={time.setTimer} now={() => START} resync={() => 0} changes={changes} onBack={() => {}} />);
    await screen.findByText('No devices are asking to join.');
    setChanges(1);
    await waitFor(() => expect(release).toBeDefined());
    for (let i = 2; i < 6; i++) setChanges(i);
    release!();
    await waitFor(() => expect(server.calls).toHaveLength(3));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(server.calls).toHaveLength(3);
  });
});
