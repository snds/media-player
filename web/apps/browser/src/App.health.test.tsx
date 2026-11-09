// SRV-048 on the web: the server health card on the admin overview. Only a sign-in the server lets manage the
// server sees it or reads the route. Calm for ok, not applicable, off and not checked; plain for a low limit;
// prominent for a refusal, with the fix to copy. It reads again on `server.health_changed`, with no reload,
// and keeps focus where it is.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createApiClient, type components } from '@web/api';
import type { DeviceCaps } from '@web/capabilities';
import { FakeAdapter, type PlayerAdapter } from '@web/player';
import { App, type AppDeps } from './App';
import { fakeSockets, healthChanged, ready } from './fake-live';
import { cookieServer, discovery, fakeFetch, films, item, json, problem, profile, rails, session } from './fake-server';
import { manualTime } from './fake-session';
import { HealthCard, type HealthEvent } from './HealthCard';

afterEach(cleanup);

const ORIGIN = 'http://127.0.0.1:8096';
type Watching = components['schemas']['FileWatchingHealth'];
const OWNER = ['browse_libraries', 'manage_playback', 'manage_server'];

const OK: Watching = {
  status: 'ok',
  summary: 'Linux allows 524,288 folder watches, and the libraries need about 11,375.',
  backend: 'inotify',
  max_user_watches: 524_288,
  max_user_instances: 128,
  folders: 9_100,
  watches_needed: 11_375,
  refused_folders: 0,
  in_container: false,
  reconcile: { every_secs: 900, covering: false },
};

const FIX = {
  on_host: true,
  file_path: '/etc/sysctl.d/60-media-server-inotify.conf',
  file_lines: ['fs.inotify.max_user_watches = 524288'],
  apply_command: 'sudo sysctl -p /etc/sysctl.d/60-media-server-inotify.conf',
  steps: [
    'This server runs in a container. The limit belongs to the host, the machine that runs Docker, and can’t be changed from inside the container. Do these steps on the host.',
    'Create the file /etc/sysctl.d/60-media-server-inotify.conf with this text: fs.inotify.max_user_watches = 524288',
    'Apply it now, with no restart, by running: sudo sysctl -p /etc/sysctl.d/60-media-server-inotify.conf. The file keeps it after a restart.',
    'The server sees the new limit within a minute and watches the folders it couldn’t. Until then, the full scan finds their changes.',
  ],
};

const REFUSED: Watching = {
  ...OK,
  status: 'refused',
  summary: 'Linux refused to watch 1 library folder, because its watch limit was reached. Changes there are found by the full scan every 15 minutes until it’s raised.',
  max_user_watches: 8_192,
  refused_folders: 1,
  refusal: 'watches',
  in_container: true,
  reconcile: { every_secs: 900, covering: true },
  fix: FIX,
};

const LOW: Watching = {
  ...OK,
  status: 'low',
  summary: 'Linux allows 8,192 folder watches, but the libraries need about 11,375, so some folders may not be watched.',
  max_user_watches: 8_192,
  fix: { ...FIX, on_host: false, steps: FIX.steps.slice(1) },
};

const card = () => screen.getByRole('region', { name: 'File watching' });
/** The card's polite line: where it stands and the server's summary. The first status in the card. */
const summary = () => within(card()).getAllByRole('status')[0]!;

function appSetup(permissions = OWNER) {
  const time = manualTime();
  const sockets = fakeSockets();
  let tickets = 0;
  const state: { health: Watching | (() => Response) } = { health: OK };
  const server = cookieServer({
    'GET /.well-known/server': () => json(200, discovery),
    'GET /api/v1/auth/session': () => json(200, { ...session(), permissions }),
    'GET /api/v1/users/usr_1/profiles': () => json(200, { items: [profile()], next_cursor: null }),
    'GET /api/v1/libraries': () => json(200, { items: [films], next_cursor: null }),
    'GET /api/v1/home': () => json(200, rails({ recently_added: [item()] })),
    'GET /api/v1/admin/playback-sessions': () => json(200, { items: [], next_cursor: null }),
    'GET /api/v1/admin/health': () => (typeof state.health === 'function' ? state.health() : json(200, { file_watching: state.health })),
    'POST /api/v1/events/tickets': () => {
      const n = ++tickets;
      return json(201, { ticket: `mpe_${n}`, expires_at_ms: 1, url: `/api/v1/events?ticket=mpe_${n}` });
    },
  });
  const deps: AppDeps = {
    origin: ORIGIN,
    fetch: server.fetch,
    probe: async () => ({}) as DeviceCaps,
    createPlayer: () => new FakeAdapter({ durationMs: 6000 }) as PlayerAdapter,
    sleep: async () => {},
    now: time.now,
    setTimer: time.setTimer,
    live: { openSocket: sockets.open, random: () => 0 },
  };
  render(() => <App mode={{ form: 'desktop', theme: 'cinema', motion: 'full' }} deps={deps} />);
  const reads = () => server.calls.filter((c) => c.path.startsWith('/api/v1/admin/health')).length;
  return { state, reads, sockets };
}

async function openOverview() {
  fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'owner' } });
  fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
  fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
  await screen.findByRole('list', { name: 'Recently added' });
  fireEvent.click(screen.getByRole('button', { name: 'Server overview' }));
  await screen.findByRole('heading', { level: 1, name: 'Server overview' });
}

describe('SRV-048: the health card in the app', () => {
  it('is shown only to a sign-in the server lets manage the server, and nobody else reads the route', async () => {
    const t = appSetup(['browse_libraries', 'manage_playback']);
    await openOverview();
    await screen.findByText('Nobody is playing anything.');
    expect(screen.queryByRole('region', { name: 'File watching' })).toBeNull();
    expect(t.reads()).toBe(0);
  });

  it('for the owner, comes first on the overview and is calm when all is well', async () => {
    const t = appSetup();
    await openOverview();
    await waitFor(() => expect(summary().textContent).toBe(`Working. ${OK.summary}`));
    expect(card().dataset['tone']).toBe('calm');
    expect(within(card()).getByText('Limit: 524,288 watches. Needed: about 11,375 for 9,100 folders.')).toBeTruthy();
    expect(within(card()).queryByRole('button')).toBeNull();
    expect(screen.getAllByRole('heading', { level: 2 }).map((h) => h.textContent)[0]).toBe('File watching');
    expect(t.reads()).toBe(1);
  });

  it('reads again on server.health_changed and shows the fix with no reload, keeping focus where it was', async () => {
    const t = appSetup();
    await openOverview();
    await waitFor(() => expect(t.sockets.opened).toHaveLength(1));
    const socket = t.sockets.last();
    socket.send(ready());
    await waitFor(() => expect(summary().textContent).toContain('Working.'));
    const back = screen.getByRole('button', { name: 'Back to Home' });
    back.focus();

    t.state.health = REFUSED;
    socket.send(healthChanged('refused'));
    await waitFor(() => expect(card().dataset['tone']).toBe('urgent'));
    expect(t.reads()).toBe(2);
    expect(summary().textContent).toBe(`Needs a fix: some folders aren’t watched. ${REFUSED.summary}`);
    expect(within(card()).getByRole('heading', { level: 3 }).textContent).toBe('How to fix it, on the host');
    expect(document.activeElement).toBe(back);

    // Focus on a copy button stays there while the status moves from refused to low and the fix is rewritten.
    const copyCommand = within(card()).getByRole('button', { name: 'Copy the command' });
    copyCommand.focus();
    t.state.health = LOW;
    socket.send(healthChanged('low'));
    await waitFor(() => expect(card().dataset['tone']).toBe('attention'));
    expect(within(card()).getByRole('heading', { level: 3 }).textContent).toBe('How to fix it');
    expect(within(card()).getByRole('button', { name: 'Copy the command' })).toBe(copyCommand);
    expect(document.activeElement).toBe(copyCommand);

    // Fixed: the fix goes, and focus that was in it goes to the card's heading rather than to nowhere.
    t.state.health = OK;
    socket.send(healthChanged('ok'));
    await waitFor(() => expect(card().dataset['tone']).toBe('calm'));
    expect(within(card()).queryByRole('button')).toBeNull();
    expect(document.activeElement).toBe(within(card()).getByRole('heading', { level: 2, name: 'File watching' }));
    expect(t.reads()).toBe(4);
  });

  it('hides itself, and stops reading, when the server refuses; the rest of the overview stays', async () => {
    const t = appSetup();
    t.state.health = () => problem(403, 'AUTH.FORBIDDEN', "This account can't do that");
    await openOverview();
    await waitFor(() => expect(t.reads()).toBe(1));
    await waitFor(() => expect(screen.queryByRole('region', { name: 'File watching' })).toBeNull());
    expect(screen.getByRole('heading', { level: 1, name: 'Server overview' })).toBeTruthy();
  });
});

describe('SRV-048: the health card on its own', () => {
  function cardSetup(first: Watching | (() => Response)) {
    const state = { health: first };
    const server = fakeFetch({
      'GET /api/v1/admin/health': () => (typeof state.health === 'function' ? state.health() : json(200, { file_watching: state.health })),
    });
    const client = createApiClient({ baseUrl: ORIGIN, fetch: server.fetch, accessToken: () => 'tok' });
    const [resync, setResync] = createSignal(0);
    const listeners = new Set<(e: HealthEvent) => void>();
    const onHealthEvent = (fn: (e: HealthEvent) => void) => {
      listeners.add(fn);
      return () => void listeners.delete(fn);
    };
    const say = (status: string) => listeners.forEach((fn) => fn({ type: 'server.health_changed', check: 'file_watching', status }));
    const copy = vi.fn<(text: string) => Promise<void>>(async () => {});
    const view = render(() => <HealthCard client={client} onHealthEvent={onHealthEvent} resync={resync} copy={copy} />);
    return { state, calls: server.calls, setResync, say, copy, listeners, view };
  }

  it.each([
    ['ok', 'Working.'],
    ['not_applicable', 'Nothing to check on this system.'],
    ['off', 'Turned off.'],
    ['not_checked', 'Not checked yet.'],
  ] as const)('%s is calm, with no fix and no buttons', async (status, state) => {
    const words = `The server's sentence for ${status}.`;
    cardSetup({ status, summary: words, backend: 'fsevents', refused_folders: 0, in_container: false });
    await waitFor(() => expect(summary().textContent).toBe(`${state} ${words}`));
    expect(card().dataset['tone']).toBe('calm');
    expect(within(card()).queryByRole('list')).toBeNull();
    expect(within(card()).queryByRole('button')).toBeNull();
    expect(within(card()).queryByRole('alert')).toBeNull();
  });

  it('low is plain, not alarming: the fix is there to follow, with no alert', async () => {
    cardSetup(LOW);
    await waitFor(() => expect(card().dataset['tone']).toBe('attention'));
    expect(summary().textContent).toBe(`Worth fixing: the limit is low. ${LOW.summary}`);
    expect(within(card()).queryByRole('alert')).toBeNull();
    expect(within(card()).getByRole('heading', { level: 3 }).textContent).toBe('How to fix it');
    expect(within(card()).getAllByRole('listitem')).toHaveLength(3);
  });

  it('refused is prominent, with every step in order and the file and command to copy', async () => {
    const t = cardSetup(REFUSED);
    await waitFor(() => expect(card().dataset['tone']).toBe('urgent'));
    expect(within(card()).getByText('Limit: 8,192 watches. Needed: about 11,375 for 9,100 folders. Not watched: 1 library folder.')).toBeTruthy();
    expect(within(card()).getAllByRole('listitem').map((li) => li.textContent)).toEqual(FIX.steps);
    // Each text sits in its own block, named by its label, as it will be pasted.
    const file = within(card()).getByLabelText(`The text for ${FIX.file_path}`);
    expect(file.tagName).toBe('PRE');
    expect(file.textContent).toBe('fs.inotify.max_user_watches = 524288');
    expect(within(card()).getByLabelText('The command that applies it now').textContent).toBe(FIX.apply_command);

    fireEvent.click(within(card()).getByRole('button', { name: "Copy the file's text" }));
    expect(t.copy).toHaveBeenLastCalledWith('fs.inotify.max_user_watches = 524288');
    await within(card()).findByText('Copied.');
    fireEvent.click(within(card()).getByRole('button', { name: 'Copy the command' }));
    expect(t.copy).toHaveBeenLastCalledWith(FIX.apply_command);
  });

  it('says so when the clipboard refuses, so the text can be copied by hand', async () => {
    const t = cardSetup(REFUSED);
    t.copy.mockRejectedValueOnce(new Error('denied'));
    fireEvent.click(await within(await screen.findByRole('region', { name: 'File watching' })).findByRole('button', { name: 'Copy the command' }));
    await within(card()).findByText("Couldn't copy. Select the text and copy it instead.");
  });

  it('keeps what it showed when a read fails, says so beside a Try again button, and recovers', async () => {
    const t = cardSetup(REFUSED);
    await waitFor(() => expect(card().dataset['tone']).toBe('urgent'));
    t.state.health = () => problem(503, 'SERVER.BUSY', 'Busy');
    t.say('low');
    expect((await within(card()).findByRole('alert')).textContent).toBe("Couldn't read the server's health checks.");
    expect(card().dataset['tone']).toBe('urgent');
    t.state.health = OK;
    fireEvent.click(within(card()).getByRole('button', { name: 'Try again' }));
    await waitFor(() => expect(card().dataset['tone']).toBe('calm'));
    expect(within(card()).queryByRole('alert')).toBeNull();
  });

  it('reads again when the event channel comes back after a gap, and stops listening when it closes', async () => {
    const t = cardSetup(OK);
    await waitFor(() => expect(t.calls).toHaveLength(1));
    t.state.health = REFUSED;
    t.setResync(1);
    await waitFor(() => expect(card().dataset['tone']).toBe('urgent'));
    expect(t.calls).toHaveLength(2);
    expect(t.listeners.size).toBe(1);
    t.view.unmount();
    expect(t.listeners.size).toBe(0);
  });
});
