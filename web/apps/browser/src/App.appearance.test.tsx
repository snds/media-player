// DS-005 in the app: the profile's appearance (Automatic, Cinema, Matinee or Projector), chosen in Settings
// and kept on the server with its other settings as `appearance` (SRV-294 keeps fields it doesn't know). It
// is drawn as soon as the profile is chosen, on every device of it, and follows a save on another device.
import { cleanup, fireEvent, render, screen, waitFor } from '@solidjs/testing-library';
import { afterEach, describe, expect, it } from 'vitest';
import type { DeviceCaps } from '@web/capabilities';
import { FakeAdapter, type PlayerAdapter } from '@web/player';
import { themeKeeper } from '@web/ui';
import { App, type AppDeps } from './App';
import { fakeSockets, ready, settingsChanged } from './fake-live';
import { cookieServer, discovery, films, item, json, profile, rails, session } from './fake-server';
import { fakeSettings, type FakeSettings } from './fake-settings';

const ORIGIN = 'http://127.0.0.1:8096';
const root = document.documentElement;

afterEach(() => {
  cleanup();
  delete root.dataset['theme'];
  delete root.dataset['themeChoice'];
});

/** A system whose light and contrast settings the test sets. */
function system(...on: string[]) {
  const matching = new Set(on);
  return (q: string) => ({ matches: matching.has(q), addEventListener: () => {} });
}

function load(settings: FakeSettings, opts: { light?: boolean; sockets?: ReturnType<typeof fakeSockets>; bound?: ReturnType<typeof profile> } = {}) {
  const bound = opts.bound ?? profile();
  const server = cookieServer({
    'GET /.well-known/server': () => json(200, discovery),
    'GET /api/v1/auth/session': () => json(200, session(bound.id, 'usr_1', bound)),
    'GET /api/v1/users/usr_1/profiles': () => json(200, { items: [bound], next_cursor: null }),
    'GET /api/v1/libraries': () => json(200, { items: [films], next_cursor: null }),
    'GET /api/v1/home': () => json(200, rails({ recently_added: [item()] })),
    'POST /api/v1/events/tickets': () => json(201, { ticket: 'mpe_1', expires_at_ms: 1, url: '/api/v1/events?ticket=mpe_1' }),
    ...settings.routes,
  });
  const deps: AppDeps = {
    origin: ORIGIN,
    fetch: server.fetch,
    probe: async () => ({}) as DeviceCaps,
    createPlayer: () => new FakeAdapter({ durationMs: 6000 }) as PlayerAdapter,
    sleep: async () => {},
    ...(opts.sockets ? { live: { openSocket: opts.sockets.open, random: () => 0 } } : {}),
  };
  const theme = themeKeeper('desktop', root, system(...(opts.light ? ['(prefers-color-scheme: light)'] : [])));
  render(() => <App mode={{ form: 'desktop', theme: 'cinema', motion: 'full' }} deps={deps} theme={theme} />);
  return server;
}

async function signIn() {
  fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'owner' } });
  fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
  fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
  await screen.findByRole('list', { name: 'Recently added' });
}

const look = () => screen.getByLabelText('Look') as HTMLSelectElement;

describe('DS-005: the appearance a profile chose', () => {
  it('follows the device until signed in, then draws what the profile chose', async () => {
    load(fakeSettings('prf_1', { stored: { appearance: 'projector' } }), { light: true });
    // Before sign-in: Automatic, and this device is set to light.
    expect(root.dataset['theme']).toBe('matinee');
    await signIn();
    await waitFor(() => expect(root.dataset['theme']).toBe('projector'));
    expect(root.dataset['themeChoice']).toBe('projector');
  });

  it("stays on Automatic for a profile that never chose, following the device's own setting", async () => {
    load(fakeSettings('prf_1'), { light: true });
    await signIn();
    await new Promise((r) => setTimeout(r, 20));
    expect(root.dataset['themeChoice']).toBe('auto');
    expect(root.dataset['theme']).toBe('matinee');
  });

  it('is chosen in Settings, from four labelled choices, saved to the server, and drawn on save', async () => {
    const settings = fakeSettings('prf_1');
    load(settings);
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
    await screen.findByRole('button', { name: 'Save settings' });
    expect([...look().options].map((o) => o.value)).toEqual(['auto', 'cinema', 'matinee', 'projector']);
    expect(look().value).toBe('auto');
    expect(screen.getByRole('group', { name: 'Appearance' })).toBeTruthy();
    fireEvent.change(look(), { target: { value: 'matinee' } });
    // Not drawn until saved, like every other setting here.
    expect(root.dataset['theme']).toBe('cinema');
    fireEvent.click(screen.getByRole('button', { name: 'Save settings' }));
    await waitFor(() => expect(root.dataset['theme']).toBe('matinee'));
    expect((settings.puts.at(-1) as Record<string, unknown>)['appearance']).toBe('matinee');
    expect(settings.stored?.['appearance']).toBe('matinee');
  });

  it('is locked on a kids profile, like quality: a grown-up sets it', async () => {
    const kid = profile('prf_kid', 'Pip', true);
    const settings = fakeSettings('prf_kid', { child: true, stored: { appearance: 'cinema' } });
    load(settings, { bound: kid });
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
    await screen.findByRole('button', { name: 'Save settings' });
    expect(look().disabled).toBe(true);
    expect(look().value).toBe('cinema');
  });

  it("keeps the new profile's look when the old profile's read answers after a switch", async () => {
    // Sam (prf_1) at sign-in; Alex (prf_2) is listed by the time Switch profile asks.
    let on = 'prf_1';
    let withAlex = false;
    let answerSam: (r: Response) => void = () => {};
    const samRead = new Promise<Response>((resolve) => (answerSam = resolve));
    const server = cookieServer({
      'GET /.well-known/server': () => json(200, discovery),
      'GET /api/v1/auth/session': () => json(200, session(on, 'usr_1', profile(on, on === 'prf_1' ? 'Sam' : 'Alex'))),
      'GET /api/v1/users/usr_1/profiles': () =>
        json(200, { items: [profile('prf_1', 'Sam'), ...(withAlex ? [profile('prf_2', 'Alex')] : [])], next_cursor: null }),
      'PUT /api/v1/auth/session/profile': (_request, body) => {
        on = (body as { profile_id: string }).profile_id;
        return json(200, session(on, 'usr_1', profile(on, 'Alex')));
      },
      'GET /api/v1/libraries': () => json(200, { items: [films], next_cursor: null }),
      'GET /api/v1/home': () => json(200, rails({ recently_added: [item()] })),
      // Sam's read is held open until the test answers it.
      'GET /api/v1/profiles/prf_1/settings': () => samRead,
      'GET /api/v1/profiles/prf_2/settings': () => json(200, { version: 1, appearance: 'matinee' }),
    });
    const deps: AppDeps = {
      origin: ORIGIN,
      fetch: server.fetch,
      probe: async () => ({}) as DeviceCaps,
      createPlayer: () => new FakeAdapter({ durationMs: 6000 }) as PlayerAdapter,
      sleep: async () => {},
    };
    const theme = themeKeeper('desktop', root, system());
    render(() => <App mode={{ form: 'desktop', theme: 'cinema', motion: 'full' }} deps={deps} theme={theme} />);
    await signIn();
    await waitFor(() => expect(server.calls.some((c) => c.path === '/api/v1/profiles/prf_1/settings')).toBe(true));

    withAlex = true;
    fireEvent.click(screen.getByRole('button', { name: 'Switch profile' }));
    fireEvent.click(await screen.findByRole('button', { name: /^Alex/ }));
    await screen.findByText('Watching as Alex');
    await waitFor(() => expect(root.dataset['theme']).toBe('matinee'));

    // Sam's read answers late, with Sam's own choice: Alex's look stays.
    answerSam(json(200, { version: 1, appearance: 'projector' }));
    await new Promise((r) => setTimeout(r, 20));
    expect(root.dataset['theme']).toBe('matinee');
    expect(root.dataset['themeChoice']).toBe('matinee');
  });

  it('follows a save on another device of the profile', async () => {
    const settings = fakeSettings('prf_1');
    const sockets = fakeSockets();
    load(settings, { sockets });
    await signIn();
    await waitFor(() => expect(sockets.opened).toHaveLength(1));
    sockets.last().send(ready());
    expect(root.dataset['theme']).toBe('cinema');
    settings.stored = { appearance: 'projector' };
    sockets.last().send(settingsChanged('prf_1', 'dev_2'));
    await waitFor(() => expect(root.dataset['theme']).toBe('projector'));
    // Another profile's save changes nothing here.
    settings.stored = { appearance: 'matinee' };
    sockets.last().send(settingsChanged('prf_2', 'dev_2'));
    await new Promise((r) => setTimeout(r, 20));
    expect(root.dataset['theme']).toBe('projector');
  });
});
