// WEB-072 in the app: "Manage libraries". Only a sign-in the server lets manage libraries is offered it. It
// lists each library with its type and folders, scans one on "Scan now", shows that scan's line as the event
// channel reports it, reads its list again when the channel names a library it doesn't have, and opens "Add a
// library". Since SRV-040 it renames a library or changes its type, adds a folder (typed or browsed to) and
// takes one out, and deletes a library after asking, each in a dialog with its errors beside the control they
// are about; and \`library.changed\` and \`library.items_changed\` read the list again. The server is
// fakeFetch; the channel is a FakeSocket the test speaks for.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@solidjs/testing-library';
import { afterEach, describe, expect, it } from 'vitest';
import type { Library } from '@web/api';
import type { DeviceCaps } from '@web/capabilities';
import { FakeAdapter, type PlayerAdapter } from '@web/player';
import { App, type AppDeps } from './App';
import { fakeSockets, itemsChanged, libraryChanged, ready, scanProgress } from './fake-live';
import { cookieServer, discovery, films, item, json, problem, profile, rails, session } from './fake-server';

afterEach(cleanup);

const ORIGIN = 'http://127.0.0.1:8096';
const ADMIN = ['browse_libraries', 'manage_libraries'];
const filmsWithFolders: Library = {
  ...films,
  item_count: 120,
  last_scan: { id: 'job_0', kind: 'library.scan', state: 'succeeded', attempts: 1, created_at: '2026-11-08T11:00:00Z', finished_at: '2026-11-08T11:55:00Z' },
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

/** What the routes that change a library answer, unless a test says otherwise. */
type Answer = (body: unknown) => Response;

function setup(permissions: string[] = ADMIN) {
  const state: {
    libraries: Library[];
    listFails: boolean;
    scan: () => Response;
    patch: Answer;
    addFolder: Answer;
    takeOut: Answer;
    remove: Answer;
  } = {
    libraries: [filmsWithFolders, shows],
    listFails: false,
    scan: () => json(202, job),
    patch: (body) => {
      const updated = { ...filmsWithFolders, ...(body as object) };
      state.libraries = [updated, shows];
      return json(200, updated);
    },
    addFolder: (body) => {
      const path = (body as { path: string }).path;
      const updated = {
        ...filmsWithFolders,
        folders: [...filmsWithFolders.folders, { id: 'fld_9', path, detected_content_type: 'movies' as const, detected_confidence_pct: 90, is_mixed: false }],
      };
      state.libraries = [updated, shows];
      return json(201, updated);
    },
    takeOut: () => {
      const updated = { ...shows, folders: shows.folders.slice(1) };
      state.libraries = [filmsWithFolders, updated];
      return json(200, updated);
    },
    remove: () => {
      state.libraries = [shows];
      return new Response(null, { status: 204 });
    },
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
    'PATCH /api/v1/libraries/lib_1': (_request, body) => state.patch(body),
    'POST /api/v1/libraries/lib_1/folders': (_request, body) => state.addFolder(body),
    'DELETE /api/v1/libraries/lib_2/folders/fld_2': (_request, body) => state.takeOut(body),
    'DELETE /api/v1/libraries/lib_1': (_request, body) => state.remove(body),
    'GET /api/v1/admin/folders': (request) => {
      const path = new URL(request.url).searchParams.get('path');
      return path
        ? json(200, { path, folders: [], truncated: false })
        : json(200, { folders: [{ name: '/srv/more', path: '/srv/more' }, { name: '/mnt/media/films', path: '/mnt/media/films', library_id: 'lib_1' }], truncated: false });
    },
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
    now: () => Date.parse('2026-11-08T12:00:00Z'),
  };
  render(() => <App mode={{ form: 'desktop', theme: 'cinema', motion: 'full' }} deps={deps} />);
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
    expect(films_!.textContent).toContain('Films · 1 folder · 120 films');
    expect(films_!.textContent).toContain('Last scan finished 5 min ago.');
    expect(films_!.textContent).toContain('/mnt/media/films');
    expect(films_!.textContent).toContain('Looks like films (96% sure).');
    expect(shows_!.textContent).toContain('TV shows · 2 folders');
    expect(shows_!.textContent).toContain('Some of it looks like something else.');
    expect(shows_!.textContent).toContain("The server couldn't tell what this folder holds.");
    // No count from the server, so none is shown; never scanned, so it says so.
    expect(shows_!.textContent).not.toMatch(/\d+ shows/);
    expect(shows_!.textContent).toContain('Not scanned yet.');
    // Each library and each folder has its own actions, named for screen readers.
    for (const name of ['Rename or change type of Films', 'Add a folder to Films', 'Delete Films', 'Take out /mnt/media/films from Films']) {
      expect(screen.getByRole('button', { name })).toBeTruthy();
    }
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

const dialog = () => screen.getByRole('dialog');
const callsTo = (t: { calls: { method: string; path: string; body: unknown }[] }, method: string, path: string) =>
  t.calls.filter((c) => c.method === method && c.path === path);

describe('WEB-072: changing a library (SRV-040)', () => {
  it('renames a library: only the name is sent, the list and a polite line say so, and focus goes back to its button', async () => {
    const t = setup();
    await signIn();
    await openScreen();
    fireEvent.click(screen.getByRole('button', { name: 'Rename or change type of Films' }));
    const asked = await screen.findByRole('dialog');
    expect(within(asked).getByRole('heading', { name: 'Rename or change Films' })).toBeTruthy();
    const name = within(asked).getByLabelText('Name') as HTMLInputElement;
    await waitFor(() => expect(document.activeElement).toBe(name));
    expect(name.value).toBe('Films');
    expect((within(asked).getByLabelText('What it holds') as HTMLSelectElement).value).toBe('movies');
    fireEvent.input(name, { target: { value: '  Movies ' } });
    fireEvent.click(within(asked).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(callsTo(t, 'PATCH', '/api/v1/libraries/lib_1').map((c) => c.body)).toEqual([{ name: 'Movies' }]);
    expect((await screen.findByText('Renamed Films to Movies.')).getAttribute('role')).toBe('status');
    const button = screen.getByRole('button', { name: 'Rename or change type of Movies' });
    await waitFor(() => expect(document.activeElement).toBe(button));
  });

  it('says plainly that a new type matches every file again with a scan, and sends only the type', async () => {
    const t = setup();
    await signIn();
    await openScreen();
    fireEvent.click(screen.getByRole('button', { name: 'Rename or change type of Films' }));
    const type = within(await screen.findByRole('dialog')).getByLabelText('What it holds') as HTMLSelectElement;
    expect(description(type)).toContain('makes the server match every file in this library again, with a scan that starts at once');
    expect(description(type)).toContain("their old watch history isn't shown with them");
    // "Not worked out" is what detection says, not a choice.
    expect(within(type).getAllByRole('option').map((o) => o.textContent)).toEqual(['Films', 'TV shows', 'Music', 'Photos']);
    fireEvent.change(type, { target: { value: 'shows' } });
    fireEvent.click(within(dialog()).getByRole('button', { name: 'Save and scan again' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(callsTo(t, 'PATCH', '/api/v1/libraries/lib_1').map((c) => c.body)).toEqual([{ content_type: 'shows' }]);
    await screen.findByText('Films now holds tv shows. The server is matching every file in it again; progress shows under it.');
  });

  it('a missing or refused name is said beside the name field, with focus there; nothing changed sends nothing', async () => {
    const t = setup();
    await signIn();
    await openScreen();
    fireEvent.click(screen.getByRole('button', { name: 'Rename or change type of Films' }));
    const name = within(await screen.findByRole('dialog')).getByLabelText('Name') as HTMLInputElement;
    fireEvent.input(name, { target: { value: '   ' } });
    fireEvent.click(within(dialog()).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(name.getAttribute('aria-invalid')).toBe('true'));
    expect(description(name)).toContain('Give the library a name, such as Films.');
    expect(document.activeElement).toBe(name);
    expect(callsTo(t, 'PATCH', '/api/v1/libraries/lib_1')).toEqual([]);

    t.state.patch = () =>
      json(400, {
        type: 'urn:x',
        title: 'A field is invalid.',
        status: 400,
        code: 'REQUEST.INVALID',
        retryable: false,
        correlation_id: 'req_1',
        errors: [{ field: 'name', code: 'REQUEST.OUT_OF_RANGE' }],
      });
    fireEvent.input(name, { target: { value: 'A name the server finds too long' } });
    const save = within(dialog()).getByRole('button', { name: 'Save' });
    save.focus();
    fireEvent.click(save);
    await waitFor(() => expect(description(name)).toContain('Give the library a name of 1 to 200 characters.'));
    expect(document.activeElement).toBe(name);
    // Still open, with what was typed.
    expect(name.value).toBe('A name the server finds too long');

    fireEvent.input(name, { target: { value: 'Films' } });
    fireEvent.click(within(dialog()).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(callsTo(t, 'PATCH', '/api/v1/libraries/lib_1')).toHaveLength(1);
    expect(screen.getByText('Nothing changed in Films.')).toBeTruthy();
  });

  it('adds a folder browsed to on the server, and lists it', async () => {
    const t = setup();
    await signIn();
    await openScreen();
    fireEvent.click(screen.getByRole('button', { name: 'Add a folder to Films' }));
    const asked = await screen.findByRole('dialog');
    expect(within(asked).getByRole('heading', { name: 'Add a folder to Films' })).toBeTruthy();
    fireEvent.click(within(asked).getByRole('button', { name: "Browse the server's folders" }));
    const places = await within(asked).findByRole('list', { name: "Folders in The server's starting places" });
    // A folder already in a library is said so, by that library's name.
    const inUse = within(places).getByRole('button', { name: '/mnt/media/films' });
    expect(document.getElementById(inUse.getAttribute('aria-describedby')!)!.textContent).toBe('Already in Films');
    fireEvent.click(within(places).getByRole('button', { name: '/srv/more' }));
    fireEvent.click(await within(asked).findByRole('button', { name: 'Use /srv/more' }));
    expect((within(asked).getByLabelText('Folder on the server') as HTMLInputElement).value).toBe('/srv/more');
    fireEvent.click(within(asked).getByRole('button', { name: 'Add folder' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(callsTo(t, 'POST', '/api/v1/libraries/lib_1/folders').map((c) => c.body)).toEqual([{ path: '/srv/more' }]);
    await screen.findByText('Added /srv/more to Films. The server is scanning it now; progress shows under it.');
    expect(within(screen.getByRole('list', { name: 'Folders of Films' })).getByText('/srv/more')).toBeTruthy();
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Add a folder to Films' })));
  });

  it("a folder another library has is said beside the folder field, with focus there; an empty one isn't sent", async () => {
    const t = setup();
    t.state.addFolder = () => problem(409, 'LIBRARY.FOLDER_IN_USE', 'The folder already belongs to a library.');
    await signIn();
    await openScreen();
    fireEvent.click(screen.getByRole('button', { name: 'Add a folder to Films' }));
    const folder = within(await screen.findByRole('dialog')).getByLabelText('Folder on the server') as HTMLInputElement;
    fireEvent.click(within(dialog()).getByRole('button', { name: 'Add folder' }));
    await waitFor(() => expect(description(folder)).toContain("Type the folder's full path on the server, or browse to it."));
    expect(callsTo(t, 'POST', '/api/v1/libraries/lib_1/folders')).toEqual([]);
    fireEvent.input(folder, { target: { value: '/mnt/media/tv' } });
    fireEvent.click(within(dialog()).getByRole('button', { name: 'Add folder' }));
    await waitFor(() => expect(description(folder)).toContain('That folder already belongs to a library. Each folder can be in one library only.'));
    expect(folder.getAttribute('aria-invalid')).toBe('true');
    expect(document.activeElement).toBe(folder);
  });

  it('takes a folder out after asking, with Cancel focused, saying its items and watch history stay', async () => {
    const t = setup();
    await signIn();
    await openScreen();
    const opener = screen.getByRole('button', { name: 'Take out /mnt/media/tv from Shows' });
    opener.focus();
    fireEvent.click(opener);
    const asked = await screen.findByRole('dialog');
    expect(within(asked).getByRole('heading').textContent).toBe('Take /mnt/media/tv out of Shows?');
    await waitFor(() => expect(document.activeElement).toBe(within(asked).getByRole('button', { name: 'Cancel' })));
    expect(asked.textContent).toContain('Nothing on disk is touched.');
    expect(asked.textContent).toContain('their films and episodes stay, with their details and watch history');
    // Cancel sends nothing, and focus goes back to the button.
    fireEvent.click(within(asked).getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(opener));
    expect(callsTo(t, 'DELETE', '/api/v1/libraries/lib_2/folders/fld_2')).toEqual([]);

    fireEvent.click(opener);
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: 'Take it out' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(callsTo(t, 'DELETE', '/api/v1/libraries/lib_2/folders/fld_2')).toHaveLength(1);
    await screen.findByText('Took /mnt/media/tv out of Shows. Its films and episodes stay, with their watch history.');
    expect(screen.queryByRole('button', { name: 'Take out /mnt/media/tv from Shows' })).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Add a folder to Shows' })));
  });

  it("the last folder's refusal (409) is said in plain words beside Take it out, and the dialog stays", async () => {
    const t = setup();
    t.state.takeOut = () => problem(409, 'REQUEST.NOT_ALLOWED', 'That is not allowed.');
    await signIn();
    await openScreen();
    fireEvent.click(screen.getByRole('button', { name: 'Take out /mnt/media/tv from Shows' }));
    const takeOut = within(await screen.findByRole('dialog')).getByRole('button', { name: 'Take it out' });
    fireEvent.click(takeOut);
    const alert = await within(dialog()).findByRole('alert');
    expect(alert.textContent).toBe(
      "This is the library's only folder, and a library keeps at least one. Add another folder first, or delete the whole library instead.",
    );
    expect(description(takeOut)).toBe(alert.textContent);
    expect(screen.queryByText(/^Took /)).toBeNull();
    expect(callsTo(t, 'DELETE', '/api/v1/libraries/lib_2/folders/fld_2')).toHaveLength(1);
  });

  it('deletes a library after a confirmation that says what goes and that watch history is kept, with Cancel focused', async () => {
    const t = setup();
    await signIn();
    await openScreen();
    fireEvent.click(screen.getByRole('button', { name: 'Delete Films' }));
    const asked = await screen.findByRole('dialog');
    expect(within(asked).getByRole('heading').textContent).toBe('Delete Films?');
    await waitFor(() => expect(document.activeElement).toBe(within(asked).getByRole('button', { name: 'Cancel' })));
    // Worded from the route's description: what goes, that nothing on disk is touched, and what's kept.
    expect(asked.textContent).toContain('its films, shows and episodes, their details and locks');
    expect(asked.textContent).toContain('Nothing on disk is touched');
    expect(asked.textContent).toContain('Watch history is kept.');
    expect(asked.textContent).toContain('comes back with its watch history and its place in Continue watching');
    expect(asked.textContent).toContain("Details typed by hand and locks don't come back.");
    // Escape closes it, and nothing is sent.
    fireEvent.keyDown(within(asked).getByRole('button', { name: 'Cancel' }), { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(callsTo(t, 'DELETE', '/api/v1/libraries/lib_1')).toEqual([]);

    fireEvent.click(screen.getByRole('button', { name: 'Delete Films' }));
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: 'Delete library' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(callsTo(t, 'DELETE', '/api/v1/libraries/lib_1')).toHaveLength(1);
    await screen.findByText('Deleted Films. Its files are still on disk, and its watch history is kept.');
    expect(within(screen.getByRole('list', { name: 'Your libraries' })).queryByRole('heading', { name: 'Films' })).toBeNull();
    // Its button went with it, so focus goes to the screen's heading.
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('heading', { level: 1, name: 'Manage libraries' })));
  });

  it('a refused delete is said beside Delete library, and the library stays', async () => {
    const t = setup();
    t.state.remove = () => problem(500, 'INTERNAL', 'Something went wrong');
    await signIn();
    await openScreen();
    fireEvent.click(screen.getByRole('button', { name: 'Delete Films' }));
    const confirm = within(await screen.findByRole('dialog')).getByRole('button', { name: 'Delete library' });
    fireEvent.click(confirm);
    const alert = await within(dialog()).findByRole('alert');
    expect(alert.textContent).toBe("The server couldn't delete the library (500). Try again.");
    expect(description(confirm)).toBe(alert.textContent);
    expect(within(screen.getByRole('list', { name: 'Your libraries' })).getByRole('heading', { name: 'Films' })).toBeTruthy();
    expect(callsTo(t, 'DELETE', '/api/v1/libraries/lib_1')).toHaveLength(1);
  });
});

describe('WEB-072: the list follows library events', () => {
  async function live() {
    const t = setup();
    await signIn();
    await waitFor(() => expect(t.sockets.opened).toHaveLength(1));
    const socket = t.sockets.last();
    socket.send(ready());
    return { ...t, socket };
  }
  const reads = (t: { calls: { path: string }[] }) => t.calls.filter((c) => c.path.startsWith('/api/v1/libraries?')).length;

  it('library.changed reads the list again: a rename elsewhere shows, and focus stays where it was', async () => {
    const t = await live();
    await openScreen();
    const button = screen.getByRole('button', { name: 'Scan Shows now' });
    button.focus();
    const before = reads(t);
    t.state.libraries = [{ ...filmsWithFolders, name: 'Movies' }, shows];
    t.socket.send(libraryChanged('lib_1', 'updated'));
    await within(screen.getByRole('list', { name: 'Your libraries' })).findByRole('heading', { name: 'Movies' });
    expect(reads(t)).toBe(before + 1);
    // The same button, still on the page and still focused: rows are kept by ID, not drawn again.
    expect(button.isConnected).toBe(true);
    expect(document.activeElement).toBe(button);
  });

  it('library.changed for a deleted library takes it off the list', async () => {
    const t = await live();
    await openScreen();
    t.state.libraries = [shows];
    t.socket.send(libraryChanged('lib_1', 'deleted'));
    await waitFor(() => expect(within(screen.getByRole('list', { name: 'Your libraries' })).queryByRole('heading', { name: 'Films' })).toBeNull());
  });

  it('library.items_changed reads the list again, for its count', async () => {
    const t = await live();
    await openScreen();
    t.state.libraries = [{ ...filmsWithFolders, item_count: 121 }, shows];
    t.socket.send(itemsChanged('lib_1', [{ id: 'itm_9' }]));
    await screen.findByText('Films · 1 folder · 121 films');
  });

  it('Home reads its libraries again on library.changed, with no reload', async () => {
    const t = await live();
    const home = screen.getByRole('list', { name: 'Libraries' });
    expect(within(home).getByRole('button', { name: 'Films' })).toBeTruthy();
    t.state.libraries = [shows];
    t.socket.send(libraryChanged('lib_1', 'deleted'));
    await waitFor(() => expect(within(screen.getByRole('list', { name: 'Libraries' })).queryByRole('button', { name: 'Films' })).toBeNull());
    expect(within(screen.getByRole('list', { name: 'Libraries' })).getByRole('button', { name: 'Shows' })).toBeTruthy();
  });
});
