// WEB-072 in the app: "Add a library". Only a sign-in the server lets manage libraries is offered it. Each
// error sits under its field, tied to it, and the field gets focus; once added, Home shows the new library
// and says so politely. The server is fakeFetch.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@solidjs/testing-library';
import { afterEach, describe, expect, it } from 'vitest';
import type { Library } from '@web/api';
import type { DeviceCaps } from '@web/capabilities';
import { FakeAdapter, type PlayerAdapter } from '@web/player';
import { App, type AppDeps } from './App';
import { cookieServer, discovery, films, item, json, problem, profile, rails, session } from './fake-server';

afterEach(cleanup);

const ORIGIN = 'http://127.0.0.1:8096';
const ADMIN = ['browse_libraries', 'manage_libraries'];
const shows: Library = { id: 'lib_2', name: 'Shows', content_type: 'shows', created_at: '2026-11-08T00:00:00Z', folders: [] };

function setup(permissions: string[] = ADMIN) {
  const state: { libraries: Library[]; create: (body: unknown) => Response } = {
    libraries: [films],
    create: () => {
      state.libraries = [films, shows];
      return json(201, shows);
    },
  };
  const server = cookieServer({
    'GET /.well-known/server': () => json(200, discovery),
    'GET /api/v1/auth/session': () => json(200, { ...session(), permissions }),
    'GET /api/v1/users/usr_1/profiles': () => json(200, { items: [profile()], next_cursor: null }),
    'GET /api/v1/libraries': () => json(200, { items: state.libraries, next_cursor: null }),
    'POST /api/v1/libraries': (_request, body) => state.create(body),
    'GET /api/v1/home': () => json(200, rails({ recently_added: [item()] })),
  });
  const deps: AppDeps = {
    origin: ORIGIN,
    fetch: server.fetch,
    probe: async () => ({}) as DeviceCaps,
    createPlayer: () => new FakeAdapter({ durationMs: 6000 }) as PlayerAdapter,
    sleep: async () => {},
  };
  render(() => <App mode={{ form: 'desktop', theme: 'cinema', motion: 'full' }} deps={deps} />);
  return { state, calls: server.calls };
}

async function signIn() {
  fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'owner' } });
  fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
  fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
  await screen.findByRole('list', { name: 'Recently added' });
}

/** Through Manage libraries, the one place libraries are managed. */
async function openForm() {
  fireEvent.click(screen.getByRole('button', { name: 'Manage libraries' }));
  await screen.findByRole('heading', { level: 1, name: 'Manage libraries' });
  fireEvent.click(screen.getByRole('button', { name: 'Add a library' }));
  await screen.findByRole('heading', { level: 1, name: 'Add a library' });
}

const fill = (name: string, folder: string, type = '') => {
  fireEvent.input(screen.getByLabelText('Name'), { target: { value: name } });
  fireEvent.input(screen.getByLabelText('Folder on the server'), { target: { value: folder } });
  fireEvent.change(screen.getByLabelText('What it holds'), { target: { value: type } });
};
const submit = () => fireEvent.click(screen.getByRole('button', { name: 'Add library' }));
/** The text of the elements that describe a field, as a screen reader reads them. */
const description = (field: HTMLElement) =>
  (field.getAttribute('aria-describedby') ?? '')
    .split(' ')
    .map((id) => document.getElementById(id)?.textContent)
    .join(' | ');

describe('WEB-072: Add a library', () => {
  it('is offered only to a sign-in the server lets manage libraries', async () => {
    setup(['browse_libraries', 'manage_playback']);
    await signIn();
    expect(screen.queryByRole('button', { name: 'Manage libraries' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Add a library' })).toBeNull();
  });

  it('has labelled fields, says the path can be typed or browsed to, and lets the server detect the type unless one is picked', async () => {
    setup();
    await signIn();
    await openForm();
    expect(description(screen.getByLabelText('Folder on the server'))).toMatch(/Type it, or browse the server's folders\./);
    expect(screen.getByRole('button', { name: "Browse the server's folders" }).getAttribute('aria-expanded')).toBe('false');
    const type = screen.getByLabelText('What it holds') as HTMLSelectElement;
    expect(type.value).toBe('');
    expect(within(type).getAllByRole('option').map((o) => o.textContent)).toEqual([
      'Let the server work it out from the files',
      'Films',
      'TV shows',
      'Music',
      'Photos',
    ]);
    // Add a library is offered only on Manage libraries, not in the account bar.
    expect(screen.queryByRole('button', { name: 'Add a library' })).toBeNull();
  });

  it('asks for a name and a folder before asking the server, with focus on the first field missing', async () => {
    const t = setup();
    await signIn();
    await openForm();
    fill('', '');
    submit();
    const name = screen.getByLabelText('Name');
    await waitFor(() => expect(document.activeElement).toBe(name));
    expect(name.getAttribute('aria-invalid')).toBe('true');
    expect(description(name)).toContain('Give the library a name, such as Films.');
    expect(description(screen.getByLabelText('Folder on the server'))).toContain("Type the folder's full path");
    expect(t.calls.some((c) => c.method === 'POST' && c.path === '/api/v1/libraries')).toBe(false);
  });

  it("says plainly when the server can't find or read the folder, beside the folder, with focus there", async () => {
    const t = setup();
    t.state.create = () =>
      json(400, {
        type: 'urn:x',
        title: "The folder doesn't exist or can't be read.",
        status: 400,
        code: 'REQUEST.INVALID',
        retryable: false,
        correlation_id: 'req_1',
        errors: [{ field: 'folders[0]', code: 'LIBRARY.FOLDER_UNREADABLE' }],
      });
    await signIn();
    await openForm();
    fill('Films', '/mnt/nowhere');
    submit();
    const folder = screen.getByLabelText('Folder on the server');
    await waitFor(() => expect(folder.getAttribute('aria-invalid')).toBe('true'));
    expect(document.activeElement).toBe(folder);
    expect(description(folder)).toContain("The server can't find that folder, or isn't allowed to read it.");
    expect(screen.getByLabelText('Name').getAttribute('aria-invalid')).toBeNull();
    // Still on the form, with what was typed.
    expect((folder as HTMLInputElement).value).toBe('/mnt/nowhere');
  });

  it('says when the folder already belongs to a library', async () => {
    const t = setup();
    t.state.create = () => problem(409, 'LIBRARY.FOLDER_IN_USE', 'One of these folders already belongs to a library.');
    await signIn();
    await openForm();
    fill('Films again', '/mnt/media/films');
    submit();
    const folder = screen.getByLabelText('Folder on the server');
    await waitFor(() => expect(description(folder)).toContain('That folder already belongs to a library.'));
  });

  it('adds it and goes Home, where the new library is listed and a polite line says its items are on their way', async () => {
    const t = setup();
    await signIn();
    await openForm();
    fill('Shows', '/mnt/media/tv', 'shows');
    submit();
    const libraries = await screen.findByRole('list', { name: 'Libraries' });
    await waitFor(() => expect(within(libraries).getByRole('button', { name: 'Shows' })).toBeTruthy());
    const added = await screen.findByText('Added Shows. Its films and shows appear here as the server finds them.');
    expect(added.getAttribute('role')).toBe('status');
    expect(t.calls.find((c) => c.method === 'POST' && c.path === '/api/v1/libraries')!.body).toEqual({
      name: 'Shows',
      folders: ['/mnt/media/tv'],
      content_type: 'shows',
    });
    // The line goes at the next move.
    await openForm();
    expect(screen.queryByText(/^Added Shows/)).toBeNull();
  });

  it('Back to Manage libraries leaves without adding anything', async () => {
    const t = setup();
    await signIn();
    await openForm();
    fireEvent.click(screen.getByRole('button', { name: 'Back to Manage libraries' }));
    await screen.findByRole('heading', { level: 1, name: 'Manage libraries' });
    expect(t.calls.some((c) => c.method === 'POST' && c.path === '/api/v1/libraries')).toBe(false);
  });
});
