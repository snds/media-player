// WEB-054, WEB-055 in the app: the player shows the subtitle menu when the film offers subtitles, and only
// then; it fetches the chosen track with the sign-in; and the video wears the profile's saved style.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@solidjs/testing-library';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import type { DeviceCaps } from '@web/capabilities';
import { FakeAdapter, type PlayerAdapter } from '@web/player';
import { App, type AppDeps } from './App';
import { answer, cookieServer, detail, discovery, films, item, json, profile, rails, session } from './fake-server';
import { fakeSettings } from './fake-settings';
import { sub } from './fake-subtitles';

const ORIGIN = 'http://127.0.0.1:8096';
const report = { schema_version: 1, surface: 'web', engines: [{ engine: 'mse' }] } as unknown as DeviceCaps;
const VTT = 'WEBVTT\n\n00:00.000 --> 00:05.000\nHello there.\n';

// jsdom has no object URLs; the menu turns the WebVTT into one for the <track>.
const realCreate = URL.createObjectURL;
const realRevoke = URL.revokeObjectURL;
beforeAll(() => {
  URL.createObjectURL = () => 'blob:http://127.0.0.1:8096/vtt';
  URL.revokeObjectURL = () => {};
});
afterAll(() => {
  URL.createObjectURL = realCreate;
  URL.revokeObjectURL = realRevoke;
});
afterEach(cleanup);

function setup(subtitles: ReturnType<typeof sub>[]) {
  const settings = fakeSettings('prf_1', { stored: { subtitles: { size: 'small', colour: 'cyan' } } });
  const server = cookieServer({
    'GET /.well-known/server': () => json(200, discovery),
    'GET /api/v1/auth/session': () => json(200, session()),
    'GET /api/v1/users/usr_1/profiles': () => json(200, { items: [profile()], next_cursor: null }),
    'GET /api/v1/libraries': () => json(200, { items: [films], next_cursor: null }),
    'GET /api/v1/home': () => json(200, rails({ recently_added: [item()] })),
    'GET /api/v1/libraries/lib_1/items': () => json(200, { items: [item()], next_cursor: null }),
    'GET /api/v1/items/itm_1': () => json(200, detail()),
    'POST /api/v1/playback/sessions': () => json(201, answer({ subtitles }), { location: '/api/v1/playback/sessions/ses_1' }),
    'DELETE /api/v1/playback/sessions/ses_1': () => new Response(null, { status: 204 }),
    'GET /media/sessions/ses_1/subtitles/3.vtt': () => new Response(VTT, { status: 200, headers: { 'content-type': 'text/vtt' } }),
    ...settings.routes,
  });
  const deps: AppDeps = {
    origin: ORIGIN,
    fetch: server.fetch,
    probe: async () => report,
    createPlayer: () => {
      const player = new FakeAdapter({ durationMs: 6000 });
      Object.defineProperty(player, 'id', { value: 'mse' });
      return player as PlayerAdapter;
    },
    sleep: async () => {},
  };
  render(() => <App mode={{ form: 'desktop', theme: 'cinema', motion: 'full' }} deps={deps} />);
  return { calls: server.calls };
}

async function play() {
  fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'owner' } });
  fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
  fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
  fireEvent.click(await screen.findByRole('button', { name: 'Films' }));
  const grid = await screen.findByRole('list', { name: 'Films' });
  fireEvent.click(within(grid).getByRole('button', { name: /^Clip film, film/ }));
  fireEvent.click(await screen.findByRole('button', { name: 'Play' }));
  await screen.findByRole('region', { name: 'Stream details' });
}

describe('WEB-054, WEB-055: subtitles in the player', () => {
  it("shows the menu, fetches the server's pick with the sign-in, and puts the saved style on the video", async () => {
    const { calls } = setup([sub({ id: 3, beside: false, chosen: true, url: '/media/sessions/ses_1/subtitles/3.vtt' })]);
    await play();
    const menu = (await screen.findByLabelText('Subtitles')) as HTMLSelectElement;
    expect(menu.value).toBe('3');
    const video = document.querySelector('video')!;
    await waitFor(() => expect(video.querySelectorAll('track')).toHaveLength(1));
    const fetched = calls.find((c) => c.path === '/media/sessions/ses_1/subtitles/3.vtt')!;
    expect(fetched.authorization).toMatch(/^Bearer /);
    await waitFor(() => expect(video.dataset['cueSize']).toBe('small'));
    expect(video.dataset['cueColour']).toBe('cyan');
    expect(video.dataset['theme']).toBe('cinema');
  });

  it('shows no menu for a film with no subtitles', async () => {
    setup([]);
    await play();
    expect(screen.queryByLabelText('Subtitles')).toBeNull();
    expect(document.querySelector('video')!.dataset['cueSize']).toBeUndefined();
  });
});
