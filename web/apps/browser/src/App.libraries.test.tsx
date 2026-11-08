// WEB-072 in the app: "Manage libraries". Only a sign-in the server lets manage libraries is offered it. It
// lists each library with its type and folders, scans one on "Scan now", shows that scan's line as the event
// channel reports it, reads its list again when the channel names a library it doesn't have, and opens "Add a
// library". The server is fakeFetch; the channel is a FakeSocket the test speaks for.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@solidjs/testing-library';
import { afterEach, describe, expect, it } from 'vitest';
import type { Library } from '@web/api';
import type { DeviceCaps } from '@web/capabilities';
import { FakeAdapter, type PlayerAdapter } from '@web/player';
import { App, type AppDeps } from './App';
import { fakeSockets, ready, scanProgress } from './fake-live';
import { cookieServer, discovery, films, item, json, problem, profile, rails, session } from './fake-server';

afterEach(cleanup);

const ORIGIN = 'http://127.0.0.1:8096';
const ADMIN = ['browse_libraries', 'manage_libraries'];
const filmsWithFolders: Library = {
  ...films,
  folders: [{ id: 'fld_1', path: '/mnt/media/films', detected_content_type: 'movies', detected_confidence_pct: 96, is_mixed: false }],
};
const shows: Library = {
  id: 'lib_2',
  name: 'Shows',
  content_type: 'shows',
  created_at: '2026-11-08T00:00:00Z',
  folders: [
    { id: 'fld_2', path: '/mnt/media/tv', detected_content_type: 'shows', detected_confidence_pct: 70, is_mixed: true },
    { id: 'fld_3', path: '/mnt/media/tv2', detected_content_type: 'unknown', detected_confidence_pct: 0, is_mixed: false },
  ],
};
const job = { id: 'job_1', kind: 'library.scan', state: 'queued', attempts: 0, created_at: '2026-11-08T00:00:00Z' };

function setup(permissions: string[] = ADMIN) {
  const state: { libraries: Library[]; listFails: boolean; scan: () => Response } = {
    libraries: [filmsWithFolders, shows],
    listFails: false,
    scan: () => json(202, job),
  };
  let tickets = 0;
  const server = cookieServer({
    'GET /.well-known/server': () => json(200, discovery),
    'GET /api/v1/auth/session': () => json(200, { ...session(), permissions }),
    'GET /api/v1/users/usr_1/profiles': () => json(200, { items: [profile()], next_cursor: null }),
    'GET /api/v1/libraries': () =>
      state.listFails ? problem(500, 'INTERNAL', 'Something went wrong') : json(200, { items: state.libraries, next_cursor: null }),
    'POST /api/v1/libraries/lib_1/scan': () => state.scan(),
    'POST /api/v1/libraries/lib_2/scan': () => json(202, job),
    'GET /api/v1/home': () => json(200, rails({ recently_added: [item()] })),
    'POST /api/v1/events/tickets': () => {
      const n = ++tickets;
      return json(201, { ticket: `mpe_${n}`, expires_at_ms: 1, url: `/api/v1/events?ticket=mpe_${n}` });
    },
  });
  const sockets = fakeSockets();
  const deps: AppDeps = {
    origin: ORIGIN,
    fetch: server.fetch,
    probe: async () => ({}) as DeviceCaps,
    createPlayer: () => new FakeAdapter({ durationMs: 6000 }) as PlayerAdapter,
    sleep: async () => {},
    live: { openSocket: sockets.open, random: () => 0 },
  };
  render(() => <App mode={{ form: 'desktop', theme: 'dark', motion: 'full' }} deps={deps} />);
  return { state, calls: server.calls, sockets };
}

async function signIn() {
  fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'owner' } });
  fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
  fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
  await screen.findByRole('list', { name: 'Recently added' });
}

async function openScreen() {
  fireEvent.click(screen.getByRole('button', { name: 'Manage libraries' }));
  await screen.findByRole('heading', { level: 1, name: 'Manage libraries' });
  return screen.findByRole('list', { name: 'Your libraries' });
}

/** The text of the elements that describe an element, as a screen reader reads them. */
const description = (el: HTMLElement) =>
  (el.getAttribute('aria-describedby') ?? '')
    .split(' ')
    .map((id) => document.getElementById(id)?.textContent)
    .join(' | ');

const scanCalls = (calls: { method: string; path: string }[]) => calls.filter((c) => c.method === 'POST' && c.path.endsWith('/scan'));

describe('WEB-072: Manage libraries', () => {
  it('is offered only to a sign-in the server lets manage libraries', async () => {
    setup(['browse_libraries', 'manage_playback']);
    await signIn();
    expect(screen.queryByRole('button', { name: 'Manage libraries' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Add a library' })).toBeNull();
  });

  it('lists each library with what it holds, its folders and what the server found in each, with the heading focused', async () => {
    setup();
    await signIn();
    const list = await openScreen();
    expect(document.activeElement).toBe(screen.getByRole('heading', { level: 1, name: 'Manage libraries' }));
    const [films_, shows_] = within(list).getAllByRole('listitem', { name: /^(Films|Shows)$/ });
    expect(films_!.textContent).toContain('Films · 1 folder');
    expect(films_!.textContent).toContain('/mnt/media/films');
    expect(films_!.textContent).toContain('Looks like films (96% sure).');
    expect(shows_!.textContent).toContain('TV shows · 2 folders');
    expect(shows_!.textContent).toContain('Some of it looks like something else.');
    expect(shows_!.textContent).toContain("The server couldn't tell what this folder holds.");
    // Says plainly what it can't do yet, rather than offering buttons the server would refuse.
    expect(screen.getByText(/Renaming a library, changing its folders or type, and removing it can't be done from here yet/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Rename|Remove|Delete/ })).toBeNull();
    // The account bar doesn't offer the screen that is already open.
    expect(screen.queryByRole('button', { name: 'Manage libraries' })).toBeNull();
  });

  it('Scan now posts that library’s scan, says so politely, and shows its live line from the event channel', async () => {
    const t = setup();
    await signIn();
    await waitFor(() => expect(t.sockets.opened).toHaveLength(1));
    const socket = t.sockets.last();
    socket.send(ready());
    await openScreen();
    fireEvent.click(screen.getByRole('button', { name: 'Scan Films now' }));
    await screen.findByText('Scanning Films now. Progress shows under it.');
    expect(screen.getByText('Scanning Films now. Progress shows under it.').getAttribute('role')).toBe('status');
    expect(scanCalls(t.calls).map((c) => c.path)).toEqual(['/api/v1/libraries/lib_1/scan']);

    const button = screen.getByRole('button', { name: 'Scan Films now' });
    socket.send(scanProgress('lib_1', 'running', 40, 12, 400));
    await waitFor(() => expect(description(button)).toBe('Checking Films: 12 of about 400 files'));
    const line = document.getElementById(button.getAttribute('aria-describedby')!)!;
    expect(line.getAttribute('aria-live')).toBe('polite');
    // Said once, beside the library: the general scan line is quiet on this screen.
    expect(within(screen.getByLabelText('Library scans')).queryByText(/Checking Films/)).toBeNull();
    socket.send(scanProgress('lib_1', 'finished', 400, 400, 400));
    await waitFor(() => expect(description(button)).toBe('Finished checking Films.'));
    // Shows' line is untouched.
    expect(description(screen.getByRole('button', { name: 'Scan Shows now' }))).toBe('');
  });

  it('a refused Scan now says why beside that library’s button, and nowhere else', async () => {
    const t = setup();
    t.state.scan = () => problem(404, 'NOT_FOUND', 'No such library');
    await signIn();
    await openScreen();
    const button = screen.getByRole('button', { name: 'Scan Films now' });
    fireEvent.click(button);
    await waitFor(() => expect(description(button)).toContain("This library isn't on the server any more."));
    expect(screen.getByRole('alert').textContent).toBe("This library isn't on the server any more. It may have been removed elsewhere.");
    expect(description(screen.getByRole('button', { name: 'Scan Shows now' }))).not.toContain('any more');
    expect(screen.queryByText(/^Scanning Films now/)).toBeNull();
    // Pressed again and accepted, the error goes.
    t.state.scan = () => json(202, job);
    fireEvent.click(button);
    await screen.findByText('Scanning Films now. Progress shows under it.');
    expect(description(button)).not.toContain('any more');
  });

  it('reads its list again when the channel names a library it does not have, and only then', async () => {
    const t = setup();
    await signIn();
    await waitFor(() => expect(t.sockets.opened).toHaveLength(1));
    const socket = t.sockets.last();
    socket.send(ready());
    await openScreen();
    const reads = () => t.calls.filter((c) => c.path.startsWith('/api/v1/libraries?')).length;
    const before = reads();
    socket.send(scanProgress('lib_1', 'running', 4, 1));
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(reads()).toBe(before);
    t.state.libraries = [filmsWithFolders, shows, { ...films, id: 'lib_3', name: 'Music', content_type: 'music' }];
    socket.send(scanProgress('lib_3', 'running', 4, 1));
    const list = screen.getByRole('list', { name: 'Your libraries' });
    await waitFor(() => expect(within(list).getByRole('heading', { level: 2, name: 'Music' })).toBeTruthy());
    expect(reads()).toBe(before + 1);
  });

  it("says Adding for a new library's first scan, and Checking for every scan after it ends", async () => {
    const t = setup();
    await signIn();
    await waitFor(() => expect(t.sockets.opened).toHaveLength(1));
    const socket = t.sockets.last();
    socket.send(ready());
    await openScreen();
    t.state.libraries = [filmsWithFolders, shows, { ...films, id: 'lib_3', name: 'Music', content_type: 'music' }];
    socket.send(scanProgress('lib_3', 'running', 4, 1));
    const button = await screen.findByRole('button', { name: 'Scan Music now' });
    await waitFor(() => expect(description(button)).toBe('Adding Music: 1 file so far'));
    socket.send(scanProgress('lib_3', 'finished', 4, 4, 4));
    await waitFor(() => expect(description(button)).toBe('Finished adding Music.'));
    socket.send(scanProgress('lib_3', 'running', 5, 2, 5));
    await waitFor(() => expect(description(button)).toBe('Checking Music: 2 of about 5 files'));
  });

  it('opens Add a library, whose Back returns here', async () => {
    const t = setup();
    await signIn();
    await openScreen();
    fireEvent.click(screen.getByRole('button', { name: 'Add a library' }));
    await screen.findByRole('heading', { level: 1, name: 'Add a library' });
    fireEvent.click(screen.getByRole('button', { name: 'Back to Manage libraries' }));
    await screen.findByRole('heading', { level: 1, name: 'Manage libraries' });
    expect(t.calls.some((c) => c.method === 'POST' && c.path === '/api/v1/libraries')).toBe(false);
  });

  it('says when the list cannot be read, with a way to try again', async () => {
    const t = setup();
    await signIn();
    t.state.listFails = true;
    fireEvent.click(screen.getByRole('button', { name: 'Manage libraries' }));
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toBe("The server couldn't list the libraries (500). Try again.");
    t.state.listFails = false;
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    await screen.findByRole('list', { name: 'Your libraries' });
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('with no libraries, says so and points to Add a library', async () => {
    const t = setup();
    t.state.libraries = [];
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Manage libraries' }));
    await screen.findByText(/^No libraries yet\./);
    expect(screen.getByRole('button', { name: 'Add a library' })).toBeTruthy();
  });
});
