// WEB-017: the walk test on every screen of the browser app (plan 03 §5.5). On each screen, from every
// element that can take focus, every arrow is pressed, and focus must still be on something after each.
// jsdom lays nothing out, so this checks the rules that don't need a layout: reading order, the rails'
// own keys, traps, and the "never lost" guard. Norigin's geometry is checked in the focus package's tests
// with places given, and in a real browser by web/e2e/src/focus-walk.e2e.test.ts.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import type { DeviceCaps } from '@web/capabilities';
import { walkFocus } from '@web/focus/walk';
import { FakeAdapter, type PlayerAdapter } from '@web/player';
import { App, type AppDeps } from './App';
import { cookieServer, detail, discovery, films, item, json, profile, rails, session } from './fake-server';
import { fakeSettings } from './fake-settings';

afterEach(cleanup);

const EVERYTHING = [
  'browse_libraries',
  'manage_libraries',
  'manage_users',
  'manage_playback',
  'manage_devices',
  'approve_devices',
  'manage_server',
  'manage_own_profiles',
  'use_own_session',
];

const show = item({ id: 'itm_show', kind: 'show', title: 'Harbour show', sort_title: 'harbour show' });
const season = item({ id: 'itm_s1', kind: 'season', title: 'Season 1', sort_title: 'season 1', parent_id: 'itm_show' });
const films2 = [item(), item({ id: 'itm_2', title: 'Second film', sort_title: 'second film' }), show];

function setup(profiles = [profile()]) {
  const settings = fakeSettings('prf_1');
  const server = cookieServer({
    'GET /.well-known/server': () => json(200, discovery),
    'GET /api/v1/auth/session': () => json(200, { ...session(), permissions: EVERYTHING }),
    'GET /api/v1/users/usr_1/profiles': () => json(200, { items: profiles, next_cursor: null }),
    'GET /api/v1/users': () => json(200, { items: [], next_cursor: null }),
    'GET /api/v1/libraries': () => json(200, { items: [films, { ...films, id: 'lib_2', name: 'Shows', content_type: 'shows' }], next_cursor: null }),
    'GET /api/v1/home': () => json(200, rails({ recently_added: films2, continue_watching: [] })),
    'GET /api/v1/libraries/lib_1/items': (request) =>
      json(200, { items: new URL(request.url).searchParams.get('parent_id') === 'itm_show' ? [season] : films2, next_cursor: null }),
    'GET /api/v1/items/itm_1': () => json(200, detail()),
    'GET /api/v1/items/itm_show': () => json(200, detail(show, [])),
    'GET /api/v1/admin/playback-sessions': () => json(200, { items: [], next_cursor: null }),
    'GET /api/v1/admin/health': () => json(200, { file_watching: { status: 'ok' } }),
    'GET /api/v1/pairing-requests': () => json(200, { items: [], next_cursor: null }),
    ...settings.routes,
  });
  const deps: AppDeps = {
    origin: 'http://127.0.0.1:8096',
    fetch: server.fetch,
    probe: async () => ({}) as DeviceCaps,
    createPlayer: () => new FakeAdapter({ durationMs: 6000 }) as PlayerAdapter,
    sleep: async () => {},
  };
  render(() => <App mode={{ form: 'desktop', theme: 'cinema', motion: 'full' }} deps={deps} />);
}

async function signIn() {
  fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'owner' } });
  fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
  fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
  await screen.findByRole('heading', { level: 1, name: 'Home' });
}

/** Walks the screen now showing, and says what it found: at least `least` places, none lost. */
async function walk(least: number) {
  const result = await walkFocus(userEvent.setup());
  expect(result.lost).toEqual([]);
  expect(result.elements).toBeGreaterThanOrEqual(least);
}

/** Opens a screen from the account bar, and waits for its heading. */
async function open(button: string, heading: RegExp | string) {
  fireEvent.click(screen.getByRole('button', { name: button }));
  await screen.findByRole('heading', { level: 1, name: heading });
}

describe('WEB-017: focus is never lost, on every screen', () => {
  it('Sign in', async () => {
    setup();
    await screen.findByLabelText('Username');
    await walk(3);
  });

  it('Who is watching', async () => {
    setup([profile(), profile('prf_2', 'Alex')]);
    fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'owner' } });
    fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
    fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
    await screen.findByRole('heading', { level: 1, name: /who.s watching/i });
    await walk(2);
  });

  it('Home, with its rails', async () => {
    setup();
    await signIn();
    await screen.findByRole('list', { name: 'Recently added' });
    await walk(8);
  });

  it('A library, its grid and the A–Z jump', async () => {
    setup();
    await signIn();
    fireEvent.click(within(await screen.findByRole('list', { name: 'Libraries' })).getByRole('button', { name: 'Films' }));
    await screen.findByRole('heading', { level: 1, name: 'Films' });
    await screen.findByRole('list', { name: 'Films' });
    await walk(6);
  });

  it('A library, when a filter takes the focused card away: the card now in its place', async () => {
    setup();
    await signIn();
    fireEvent.click(within(await screen.findByRole('list', { name: 'Libraries' })).getByRole('button', { name: 'Films' }));
    const grid = await screen.findByRole('list', { name: 'Films' });
    // By title: Clip film, Harbour show, Second film. The show is second.
    within(grid).getByRole('button', { name: /^Harbour show/ }).focus();
    fireEvent.change(screen.getByLabelText('Show'), { target: { value: 'movie' } });
    await waitFor(() => expect(document.activeElement?.getAttribute('aria-label')).toMatch(/^Second film/));
  });

  it("A film's details", async () => {
    setup();
    await signIn();
    fireEvent.click(within(await screen.findByRole('list', { name: 'Recently added' })).getByRole('button', { name: /^Clip film/ }));
    await screen.findByRole('heading', { level: 1, name: 'Clip film' });
    await walk(4);
  });

  it("A show's details, with its seasons", async () => {
    setup();
    await signIn();
    fireEvent.click(within(await screen.findByRole('list', { name: 'Recently added' })).getByRole('button', { name: /^Harbour show/ }));
    await screen.findByRole('heading', { level: 1, name: 'Harbour show' });
    await waitFor(() => expect(screen.getByRole('button', { name: /Season 1/ })).toBeTruthy());
    await walk(3);
  });

  it('Settings', async () => {
    setup();
    await signIn();
    await open('Settings', /Settings/);
    await walk(5);
  });

  it('Manage libraries, and its Delete dialog', async () => {
    setup();
    await signIn();
    await open('Manage libraries', /libraries/i);
    await walk(5);
    fireEvent.click(screen.getAllByRole('button', { name: /^Delete/ })[0]!);
    const dialog = await screen.findByRole('dialog');
    await walk(2);
    // The walk never left the dialog.
    expect(dialog.contains(document.activeElement)).toBe(true);
  });

  it('Add a library', async () => {
    setup();
    await signIn();
    await open('Manage libraries', /libraries/i);
    await open('Add a library', /Add a library/);
    await walk(3);
  });

  it('Server overview', async () => {
    setup();
    await signIn();
    await open('Server overview', /overview/i);
    await walk(3);
  });

  it('Devices asking to join', async () => {
    setup();
    await signIn();
    await open('Devices asking to join', /Devices/);
    await walk(3);
  });

  it('Pair a device', async () => {
    setup();
    await signIn();
    await open('Pair a device', /Pair/);
    await walk(3);
  });

  it('Profiles and PINs', async () => {
    setup();
    await signIn();
    await open('Profiles and PINs', /Profiles/);
    await walk(3);
  });
});
