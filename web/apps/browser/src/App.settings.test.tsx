// WEB-037 in the app: Settings for the profile signed in, kept on the server (SRV-294). Every control is
// labelled and reachable by keyboard, the preview follows each choice before saving, a wrong language code is
// said beside its field and gets focus, a ceiling above the profile's limit is refused beside Quality, a
// child's profile can change only how subtitles look, fields this app doesn't know survive a save, settings
// an older version kept on this browser move to the server once, and a save on another device shows here as
// it happens without moving focus. The server is fakeFetch with the settings route from fake-settings.ts.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import type { DeviceCaps } from '@web/capabilities';
import { FakeAdapter, type PlayerAdapter } from '@web/player';
import { App, type AppDeps } from './App';
import { fakeBroadcastBus, fakeSockets, ready, settingsChanged } from './fake-live';
import { cookieServer, discovery, films, item, json, profile, rails, session } from './fake-server';
import { fakeSettings, type FakeSettings } from './fake-settings';
import type { StorageLike } from './session';
import { LOCKED_MESSAGE } from './settings';

afterEach(cleanup);

const ORIGIN = 'http://127.0.0.1:8096';
const KEY = 'mp-settings:srv_1:usr_1:prf_1';

function memoryStorage(): StorageLike & { values: Map<string, string> } {
  const values = new Map<string, string>();
  return { values, getItem: (k) => values.get(k) ?? null, setItem: (k, v) => void values.set(k, v), removeItem: (k) => void values.delete(k) };
}

interface World {
  jar: { value?: string; keep?: string };
  memory: StorageLike & { values: Map<string, string> };
  settings: FakeSettings;
}

const newWorld = (settings = fakeSettings('prf_1')): World => ({ jar: {}, memory: memoryStorage(), settings });

/** One "page load": a new App on the same cookie jar, localStorage and server, as a reload is. */
function load(world: World, bound = profile(), live?: { sockets: ReturnType<typeof fakeSockets>; bus?: ReturnType<typeof fakeBroadcastBus> }) {
  const server = cookieServer(
    {
      'GET /.well-known/server': () => json(200, discovery),
      'GET /api/v1/auth/session': () => json(200, session(bound.id, 'usr_1', bound)),
      'GET /api/v1/users/usr_1/profiles': () => json(200, { items: [bound], next_cursor: null }),
      'GET /api/v1/libraries': () => json(200, { items: [films], next_cursor: null }),
      'GET /api/v1/home': () => json(200, rails({ recently_added: [item()] })),
      'POST /api/v1/events/tickets': () => json(201, { ticket: 'mpe_1', expires_at_ms: 1, url: '/api/v1/events?ticket=mpe_1' }),
      ...world.settings.routes,
    },
    world.jar,
  );
  const deps: AppDeps = {
    origin: ORIGIN,
    fetch: server.fetch,
    probe: async () => ({}) as DeviceCaps,
    createPlayer: () => new FakeAdapter({ durationMs: 6000 }) as PlayerAdapter,
    sleep: async () => {},
    memory: world.memory,
    ...(live
      ? { live: { openSocket: live.sockets.open, random: () => 0, ...(live.bus ? { broadcast: () => live.bus!.channel() } : {}) } }
      : {}),
  };
  render(() => <App mode={{ form: 'desktop', theme: 'cinema', motion: 'full' }} deps={deps} />);
  return server;
}

async function signIn(shared = false) {
  fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'owner' } });
  fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
  if (shared) fireEvent.click(screen.getByLabelText('This is a shared computer'));
  fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
  await screen.findByRole('list', { name: 'Recently added' });
}

async function openSettings(name = 'Sam') {
  fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
  const heading = await screen.findByRole('heading', { level: 1, name: `Settings for ${name}` });
  await screen.findByRole('button', { name: 'Save settings' });
  return heading;
}

const field = (label: string) => screen.getByLabelText(label) as HTMLSelectElement & HTMLInputElement;
const choose = (label: string, value: string) => fireEvent.change(field(label), { target: { value } });
const save = () => fireEvent.click(screen.getByRole('button', { name: 'Save settings' }));
const SAVED = 'Saved. Your other devices get them too.';
const sample = () => screen.getByTestId('subtitle-sample');
/** The text of the elements that describe a field, as a screen reader reads them. */
const description = (el: HTMLElement) =>
  (el.getAttribute('aria-describedby') ?? '')
    .split(' ')
    .map((id) => document.getElementById(id)?.textContent)
    .join(' | ');

describe('WEB-037: Settings, kept on the server', () => {
  it('opens from the account bar, says plainly they are kept on the server, and starts from its defaults', async () => {
    const world = newWorld();
    const server = load(world);
    await signIn();
    await openSettings();
    expect(screen.getByText(/kept on the server for this profile, so your other devices have them too/)).toBeTruthy();
    // The old screen's "only on this browser" wording is gone.
    expect(screen.queryByText(/kept on this browser/)).toBeNull();
    expect(screen.queryByText(/server can't store them/)).toBeNull();
    // The player draws subtitles now (WEB-055), so the screen no longer says it doesn't.
    expect(screen.queryByText(/doesn't draw subtitles of its own/)).toBeNull();
    expect(screen.getByText(/The player draws them in the style you choose here/)).toBeTruthy();
    expect(server.calls.some((c) => c.method === 'GET' && c.path === '/api/v1/profiles/prf_1/settings')).toBe(true);
    expect(field('Text size').value).toBe('medium');
    expect(field('Text colour').value).toBe('white');
    expect(field('Background').value).toBe('see-through');
    expect(field('Edge').value).toBe('none');
    expect(field('Position').value).toBe('bottom');
    expect(field('Quality').value).toBe('auto');
    expect(field('Audio language').value).toBe('');
    expect(field('Subtitle language').value).toBe('');
    // Its own button is hidden while it's open.
    expect(screen.queryByRole('button', { name: 'Settings' })).toBeNull();
  });

  it('labels every control and groups them under a named heading each', async () => {
    load(newWorld());
    await signIn();
    await openSettings();
    for (const name of ['Subtitles', 'Streaming quality', 'Languages']) expect(screen.getByRole('group', { name })).toBeTruthy();
    const form = screen.getByRole('button', { name: 'Save settings' }).closest('form')!;
    for (const control of form.querySelectorAll('select, input')) {
      const id = control.id;
      expect(document.querySelector(`label[for="${id}"]`)?.textContent, id).toBeTruthy();
    }
    expect(description(field('Background'))).toContain('stay readable over a bright picture');
    expect(screen.getByRole('figure', { name: /Preview/ })).toBeTruthy();
  });

  it('changes the preview with each choice, before anything is saved', async () => {
    const world = newWorld();
    load(world);
    await signIn();
    await openSettings();
    expect(sample().dataset['cueSize']).toBe('medium');
    // Drawn on the picture, which is dark in every look: Cinema's tokens (subtitle-style.css).
    expect(sample().closest('[data-theme]')?.getAttribute('data-theme')).toBe('cinema');
    choose('Text size', 'largest');
    choose('Text colour', 'yellow');
    choose('Background', 'solid');
    choose('Edge', 'outline');
    choose('Position', 'top');
    expect({ ...sample().dataset }).toEqual({
      testid: 'subtitle-sample',
      cueSize: 'largest',
      cueColour: 'yellow',
      cueBackground: 'solid',
      cueEdge: 'outline',
      cuePosition: 'top',
    });
    expect(world.settings.puts).toEqual([]);
  });

  it("saves to the server in its words, and a reload (or any device) reads them back; nothing goes to the browser's storage", async () => {
    const world = newWorld();
    load(world);
    await signIn();
    await openSettings();
    choose('Text size', 'large');
    choose('Edge', 'shadow');
    choose('Quality', '8000');
    choose('Audio language', 'ja');
    choose('Subtitle language', 'en');
    save();
    expect(await screen.findByText(SAVED)).toBeTruthy();
    expect(world.settings.puts).toEqual([
      {
        version: 1,
        subtitles: { size: 'large', colour: 'white', background: 'see_through', edge: 'shadow' },
        quality_cap_kbps: 8000,
        audio_language: 'ja',
        subtitle_language: 'en',
      },
    ]);
    expect([...world.memory.values.keys()].filter((k) => k.startsWith('mp-settings'))).toEqual([]);

    cleanup();
    // Another browser: a new cookie jar and localStorage, the same server.
    load({ ...newWorld(world.settings) });
    await signIn();
    await openSettings();
    expect(field('Text size').value).toBe('large');
    expect(field('Background').value).toBe('see-through');
    expect(field('Edge').value).toBe('shadow');
    expect(field('Quality').value).toBe('8000');
    expect(field('Audio language').value).toBe('ja');
    expect(field('Subtitle language').value).toBe('en');
    expect(sample().dataset['cueSize']).toBe('large');
  });

  it("names the profile's limit, and says beside Quality, focused, when the server refuses a ceiling above it (400)", async () => {
    const world = newWorld(fakeSettings('prf_1', { limitKbps: 4000 }));
    load(world, { ...profile(), max_bitrate_kbps: 4000 });
    await signIn();
    await openSettings();
    const quality = field('Quality');
    expect(description(quality)).toContain("The server limits this profile to 4 Mbps, so it can't be set higher.");
    choose('Quality', '8000');
    save();
    await waitFor(() => expect(quality.getAttribute('aria-invalid')).toBe('true'));
    expect(description(quality)).toContain("This profile can stream up to 4 Mbps, so its quality can't be set higher. Pick a lower one, or Automatic.");
    expect(document.activeElement).toBe(quality);
    expect(world.settings.stored).toBeUndefined();
    // A lower one saves, and the error goes.
    choose('Quality', '1500');
    expect(quality.getAttribute('aria-invalid')).toBeNull();
    save();
    await screen.findByText(SAVED);
    expect(world.settings.stored?.['quality_cap_kbps']).toBe(1500);
  });

  it("on a child's profile, disables quality and languages and says why; the subtitle style still saves", async () => {
    const kid = profile('prf_kid', 'Mia', true);
    const world = newWorld(fakeSettings('prf_kid', { child: true, stored: { quality_cap_kbps: 1500, audio_language: 'fr' } }));
    load(world, kid);
    await signIn();
    await openSettings('Mia');
    expect(screen.getByText(LOCKED_MESSAGE)).toBeTruthy();
    for (const label of ['Quality', 'Audio language', 'Subtitle language']) {
      expect(field(label).disabled, label).toBe(true);
      expect(description(field(label)), label).toContain('A grown-up sets this on a kids profile.');
    }
    for (const label of ['Text size', 'Text colour', 'Background', 'Edge']) expect(field(label).disabled, label).toBe(false);
    expect(field('Quality').value).toBe('1500');
    expect(field('Audio language').value).toBe('fr');
    choose('Text colour', 'yellow');
    save();
    expect(await screen.findByText(SAVED)).toBeTruthy();
    expect((world.settings.stored?.['subtitles'] as Record<string, unknown>)['colour']).toBe('yellow');
    // "Back to the defaults" resets only what's the child's.
    fireEvent.click(screen.getByRole('button', { name: 'Back to the defaults' }));
    expect(field('Text colour').value).toBe('white');
    expect(field('Quality').value).toBe('1500');
  });

  it("says why when the server locks a setting this app didn't know was locked (403)", async () => {
    // The session doesn't say it's a child's, but the server treats it as one.
    const world = newWorld(fakeSettings('prf_1', { child: true }));
    load(world);
    await signIn();
    await openSettings();
    choose('Quality', '4000');
    save();
    expect((await screen.findByRole('alert')).textContent).toBe(LOCKED_MESSAGE);
    expect(world.settings.stored).toBeUndefined();
  });

  it("keeps fields it doesn't know when saving", async () => {
    const world = newWorld(
      fakeSettings('prf_1', { stored: { version: 2, dialogue_boost: true, subtitles: { size: 'small', colour: 'white', background: 'none', edge: 'none', font: 'serif' } } }),
    );
    load(world);
    await signIn();
    await openSettings();
    expect(field('Text size').value).toBe('small');
    choose('Text size', 'large');
    save();
    await screen.findByText(SAVED);
    const sent = world.settings.puts[0] as Record<string, unknown>;
    expect(sent['version']).toBe(2);
    expect(sent['dialogue_boost']).toBe(true);
    expect(sent['subtitles']).toEqual({ size: 'large', colour: 'white', background: 'none', edge: 'none', font: 'serif' });
  });

  it('moves settings an older version kept on this browser to the server once, on the first open, then deletes them here', async () => {
    const world = newWorld();
    world.memory.setItem(KEY, JSON.stringify({ subtitles: { size: 'largest', background: 'see-through' }, quality: '1500', audioLanguage: 'nl', subtitleLanguage: '' }));
    load(world);
    await signIn();
    await openSettings();
    expect(field('Text size').value).toBe('largest');
    expect(field('Quality').value).toBe('1500');
    expect(field('Audio language').value).toBe('nl');
    expect(world.settings.puts).toHaveLength(1);
    expect(world.settings.stored?.['quality_cap_kbps']).toBe(1500);
    expect(world.memory.values.has(KEY)).toBe(false);

    // Opened again: nothing more is sent, and the server's copy is the one shown.
    fireEvent.click(screen.getByRole('button', { name: 'Back to Home' }));
    await screen.findByRole('list', { name: 'Recently added' });
    await openSettings();
    expect(world.settings.puts).toHaveLength(1);
  });

  it("on a shared computer, writes nothing to the browser's storage and never moves what's there", async () => {
    const world = newWorld();
    world.memory.setItem(KEY, JSON.stringify({ quality: '1500' }));
    load(world);
    await signIn(true);
    await openSettings();
    expect(screen.getByText(/Nothing about them is kept in this shared computer's browser/)).toBeTruthy();
    expect(field('Quality').value).toBe('auto');
    choose('Quality', '4000');
    save();
    await screen.findByText(SAVED);
    expect(world.settings.puts).toHaveLength(1);
    expect([...world.memory.values.keys()].filter((k) => k.startsWith('mp-settings'))).toEqual([KEY]);
    expect(world.memory.getItem(KEY)).toBe(JSON.stringify({ quality: '1500' }));
  });

  it('says so, with Try again, when the server cannot be reached', async () => {
    const world = newWorld();
    world.settings.offline = true;
    load(world);
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
    expect((await screen.findByRole('alert')).textContent).toContain("couldn't be reached");
    expect(screen.queryByRole('button', { name: 'Save settings' })).toBeNull();
    world.settings.offline = false;
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    await screen.findByRole('button', { name: 'Save settings' });
  });

  it('says what is wrong beside a language code field, ties it to the field and focuses it, then saves it tidied', async () => {
    const world = newWorld();
    load(world);
    await signIn();
    await openSettings();
    expect(screen.queryByLabelText('Audio language code')).toBeNull();
    choose('Audio language', 'other');
    const code = await screen.findByLabelText('Audio language code');
    save();
    await waitFor(() => expect(document.activeElement).toBe(code));
    expect(code.getAttribute('aria-invalid')).toBe('true');
    expect(description(code)).toContain('Type a language code');
    expect(world.settings.puts).toEqual([]);

    fireEvent.input(code, { target: { value: 'english' } });
    save();
    await waitFor(() => expect(description(code)).toContain("isn't a language code"));
    expect(world.settings.puts).toEqual([]);

    fireEvent.input(code, { target: { value: 'PT-br' } });
    save();
    expect(await screen.findByText(SAVED)).toBeTruthy();
    expect(code.getAttribute('aria-invalid')).toBeNull();
    expect((screen.getByLabelText('Audio language code') as HTMLInputElement).value).toBe('pt-BR');
    expect(world.settings.stored?.['audio_language']).toBe('pt-BR');
  });

  it('works from the keyboard: Tab reaches each control in order, typing and Enter save', async () => {
    const user = userEvent.setup();
    const world = newWorld();
    load(world);
    await signIn();
    await openSettings();
    const back = screen.getByRole('button', { name: 'Back to Home' });
    back.focus();
    const order = ['Text size', 'Text colour', 'Background', 'Edge', 'Position', 'Quality', 'Audio language', 'Subtitle language'];
    for (const label of order) {
      await user.tab();
      expect(document.activeElement, label).toBe(field(label));
    }
    // Arrow keys change a focused select in a real browser; here the change is made the same way the
    // browser reports it, and the code field then comes next in the tab order.
    choose('Subtitle language', 'other');
    await user.tab();
    expect(document.activeElement).toBe(field('Subtitle language code'));
    await user.keyboard('nl{Enter}');
    expect(await screen.findByText(SAVED)).toBeTruthy();
    expect(world.settings.stored?.['subtitle_language']).toBe('nl');
  });

  it('asks before leaving with changes not saved; Escape stays, and focus goes back to Back', async () => {
    const user = userEvent.setup();
    load(newWorld());
    await signIn();
    await openSettings();
    choose('Text colour', 'cyan');
    const back = screen.getByRole('button', { name: 'Back to Home' });
    back.focus();
    await user.keyboard('{Enter}');
    const dialog = await screen.findByRole('dialog', { name: 'Leave without saving?' });
    await waitFor(() => expect(document.activeElement).toBe(within(dialog).getByRole('button', { name: 'Stay' })));
    await user.keyboard('{Escape}');
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(back));
    expect(field('Text colour').value).toBe('cyan');

    fireEvent.click(back);
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: 'Leave without saving' }));
    await screen.findByRole('list', { name: 'Recently added' });
  });

  it('leaves at once when nothing has changed, and "Back to the defaults" only changes the form until saved', async () => {
    const world = newWorld(fakeSettings('prf_1', { stored: { quality_cap_kbps: 1500, subtitles: { size: 'small' } } }));
    load(world);
    await signIn();
    await openSettings();
    expect(field('Quality').value).toBe('1500');
    fireEvent.click(screen.getByRole('button', { name: 'Back to the defaults' }));
    expect(field('Quality').value).toBe('auto');
    expect(field('Text size').value).toBe('medium');
    expect(world.settings.stored?.['quality_cap_kbps']).toBe(1500);
    save();
    await screen.findByText(SAVED);
    expect(world.settings.stored?.['quality_cap_kbps']).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Back to Home' }));
    await screen.findByRole('list', { name: 'Recently added' });
    expect(screen.queryByRole('dialog')).toBeNull();
  });
});

describe('WEB-037: a save elsewhere shows here as it happens', () => {
  async function liveSettings() {
    const world = newWorld();
    const sockets = fakeSockets();
    const bus = fakeBroadcastBus();
    load(world, profile(), { sockets, bus });
    await signIn();
    await waitFor(() => expect(sockets.opened).toHaveLength(1));
    sockets.last().send(ready());
    await openSettings();
    return { world, sockets, bus };
  }

  it('reads them again on profile.settings_changed, without moving focus', async () => {
    const { world, sockets } = await liveSettings();
    const colour = field('Text colour');
    colour.focus();
    // Another device saves.
    world.settings.stored = { subtitles: { size: 'largest', colour: 'cyan', background: 'solid', edge: 'none' }, quality_cap_kbps: 4000 };
    sockets.last().send(settingsChanged('prf_1', 'dev_2'));
    await waitFor(() => expect(field('Text colour').value).toBe('cyan'));
    expect(field('Quality').value).toBe('4000');
    expect(sample().dataset['cueSize']).toBe('largest');
    expect(await screen.findByText('Updated with changes from another device.')).toBeTruthy();
    expect(document.activeElement).toBe(colour);
    // Another profile's save is none of this screen's business.
    world.settings.stored = { quality_cap_kbps: 1500 };
    sockets.last().send(settingsChanged('prf_2', 'dev_2'));
    await new Promise((r) => setTimeout(r, 20));
    expect(field('Quality').value).toBe('4000');
  });

  it('keeps changes not saved yet, and says another device changed them', async () => {
    const { world, sockets } = await liveSettings();
    choose('Text size', 'small');
    world.settings.stored = { subtitles: { size: 'largest', colour: 'cyan', background: 'solid', edge: 'none' } };
    sockets.last().send(settingsChanged('prf_1', 'dev_2'));
    expect(await screen.findByText(/just changed on another device. Saving keeps your changes instead/)).toBeTruthy();
    expect(field('Text size').value).toBe('small');
    expect(field('Text colour').value).toBe('white');
  });

  it("tells this device's other tabs after a save, since the server tells the saving device nothing", async () => {
    const { bus } = await liveSettings();
    const otherTab = bus.channel();
    const heard: unknown[] = [];
    otherTab.onmessage = (event) => heard.push(event.data);
    choose('Edge', 'outline');
    save();
    await screen.findByText(SAVED);
    await waitFor(() =>
      expect(heard).toContainEqual({
        device: 'dev_1',
        message: { kind: 'event', event: { type: 'profile.settings_changed', profileId: 'prf_1', byDeviceId: 'dev_1' } },
        fromTab: true,
      }),
    );
  });
});
