// WEB-037 in the app: Settings for the profile signed in. Every control is labelled and reachable by keyboard,
// the preview follows each choice before saving, a wrong language code is said beside its field and gets
// focus, and saved settings come back after a reload, for that profile only. The server can't store them, so
// nothing about them goes to it; on a shared computer nothing is written to the browser's storage either.
// The server is fakeFetch.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import type { DeviceCaps } from '@web/capabilities';
import { FakeAdapter, type PlayerAdapter } from '@web/player';
import { App, type AppDeps } from './App';
import { cookieServer, discovery, films, item, json, profile, rails, session } from './fake-server';
import type { StorageLike } from './session';

afterEach(cleanup);

const ORIGIN = 'http://127.0.0.1:8096';
const KEY = 'mp-settings:srv_1:usr_1:prf_1';

function memoryStorage(): StorageLike & { values: Map<string, string> } {
  const values = new Map<string, string>();
  return { values, getItem: (k) => values.get(k) ?? null, setItem: (k, v) => void values.set(k, v), removeItem: (k) => void values.delete(k) };
}

/** One "page load": a new App on the same cookie jar and localStorage, as a reload is. */
function load(world: { jar: { value?: string; keep?: string }; memory: StorageLike }, bound = profile()) {
  const server = cookieServer(
    {
      'GET /.well-known/server': () => json(200, discovery),
      'GET /api/v1/auth/session': () => json(200, session(bound.id, 'usr_1', bound)),
      'GET /api/v1/users/usr_1/profiles': () => json(200, { items: [bound], next_cursor: null }),
      'GET /api/v1/libraries': () => json(200, { items: [films], next_cursor: null }),
      'GET /api/v1/home': () => json(200, rails({ recently_added: [item()] })),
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
  };
  render(() => <App mode={{ form: 'desktop', theme: 'dark', motion: 'full' }} deps={deps} />);
  return server;
}

const newWorld = () => ({ jar: {} as { value?: string; keep?: string }, memory: memoryStorage() });

async function signIn(shared = false) {
  fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'owner' } });
  fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
  if (shared) fireEvent.click(screen.getByLabelText('This is a shared computer'));
  fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
  await screen.findByRole('list', { name: 'Recently added' });
}

async function openSettings() {
  fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
  return screen.findByRole('heading', { level: 1, name: 'Settings for Sam' });
}

const field = (label: string) => screen.getByLabelText(label) as HTMLSelectElement & HTMLInputElement;
const choose = (label: string, value: string) => fireEvent.change(field(label), { target: { value } });
const save = () => fireEvent.click(screen.getByRole('button', { name: 'Save settings' }));
const sample = () => screen.getByTestId('subtitle-sample');
/** The text of the elements that describe a field, as a screen reader reads them. */
const description = (el: HTMLElement) =>
  (el.getAttribute('aria-describedby') ?? '')
    .split(' ')
    .map((id) => document.getElementById(id)?.textContent)
    .join(' | ');

describe('WEB-037: Settings', () => {
  it('opens from the account bar, says plainly where the settings are kept, and starts from the defaults', async () => {
    load(newWorld());
    await signIn();
    await openSettings();
    expect(screen.getByText(/kept on this browser, for this profile only/)).toBeTruthy();
    expect(screen.getByText(/server can't store them yet, so your other devices won't see them/)).toBeTruthy();
    expect(screen.getByText(/draws no subtitles of its own/)).toBeTruthy();
    expect(field('Text size').value).toBe('medium');
    expect(field('Text colour').value).toBe('white');
    expect(field('Background').value).toBe('see-through');
    expect(field('Edge').value).toBe('none');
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

  it("names the server's quality limit on this profile", async () => {
    load(newWorld(), { ...profile(), max_bitrate_kbps: 4000 });
    await signIn();
    await openSettings();
    expect(description(field('Quality'))).toContain('The server limits this profile to 4 Mbps');
  });

  it('changes the preview with each choice, before anything is saved', async () => {
    const world = newWorld();
    load(world);
    await signIn();
    await openSettings();
    expect(sample().style.fontSize).toBe('100%');
    choose('Text size', 'largest');
    choose('Text colour', 'yellow');
    choose('Background', 'solid');
    choose('Edge', 'outline');
    expect(sample().style.fontSize).toBe('200%');
    expect(sample().style.color).toBe('yellow');
    expect(sample().style.backgroundColor).toBe('black');
    expect(sample().style.textShadow).toContain('black');
    expect(world.memory.values.has(KEY)).toBe(false);
  });

  it('saves, says so, and gives the same settings back after a reload; the server hears nothing of them', async () => {
    const world = newWorld();
    const first = load(world);
    await signIn();
    await openSettings();
    choose('Text size', 'large');
    choose('Background', 'none');
    choose('Edge', 'shadow');
    choose('Quality', '8000');
    choose('Audio language', 'ja');
    choose('Subtitle language', 'en');
    save();
    expect(await screen.findByText('Saved on this browser.')).toBeTruthy();
    expect(JSON.parse(world.memory.values.get(KEY)!)).toEqual({
      subtitles: { size: 'large', colour: 'white', background: 'none', edge: 'shadow' },
      quality: '8000',
      audioLanguage: 'ja',
      subtitleLanguage: 'en',
    });
    // Only reads and sign-in: nothing was sent to store them.
    const writes = first.calls.filter((c) => c.method !== 'GET' && !c.path.startsWith('/api/v1/auth/'));
    expect(writes).toEqual([]);

    cleanup();
    load(world);
    // The cookie signs this browser straight back in, to Home.
    await screen.findByRole('list', { name: 'Recently added' });
    await openSettings();
    expect(field('Text size').value).toBe('large');
    expect(field('Background').value).toBe('none');
    expect(field('Edge').value).toBe('shadow');
    expect(field('Quality').value).toBe('8000');
    expect(field('Audio language').value).toBe('ja');
    expect(field('Subtitle language').value).toBe('en');
    expect(sample().style.fontSize).toBe('150%');
  });

  it("keeps each profile's settings apart", async () => {
    const world = newWorld();
    world.memory.setItem(KEY, JSON.stringify({ quality: '1500' }));
    load(world, profile('prf_2', 'Sam'));
    await signIn();
    await openSettings();
    // Another profile's saved quality isn't this one's.
    expect(field('Quality').value).toBe('auto');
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
    expect(world.memory.values.has(KEY)).toBe(false);

    fireEvent.input(code, { target: { value: 'english' } });
    save();
    await waitFor(() => expect(description(code)).toContain("isn't a language code"));
    expect(world.memory.values.has(KEY)).toBe(false);

    fireEvent.input(code, { target: { value: 'PT-br' } });
    save();
    expect(await screen.findByText('Saved on this browser.')).toBeTruthy();
    expect(code.getAttribute('aria-invalid')).toBeNull();
    expect((screen.getByLabelText('Audio language code') as HTMLInputElement).value).toBe('pt-BR');
    expect(JSON.parse(world.memory.values.get(KEY)!).audioLanguage).toBe('pt-BR');
  });

  it("says so beside the form when the browser won't store them", async () => {
    const world = newWorld();
    const refusing: StorageLike = {
      getItem: (k) => world.memory.getItem(k),
      setItem: (k, v) => {
        if (k.startsWith('mp-settings:')) throw new Error('QuotaExceededError');
        world.memory.setItem(k, v);
      },
      removeItem: (k) => world.memory.removeItem(k),
    };
    load({ jar: world.jar, memory: refusing });
    await signIn();
    await openSettings();
    choose('Quality', '4000');
    save();
    expect((await screen.findByRole('alert')).textContent).toContain("Your settings weren't saved.");
  });

  it('works from the keyboard: Tab reaches each control in order, typing and Enter save', async () => {
    const user = userEvent.setup();
    const world = newWorld();
    load(world);
    await signIn();
    await openSettings();
    const back = screen.getByRole('button', { name: 'Back to Home' });
    back.focus();
    const order = ['Text size', 'Text colour', 'Background', 'Edge', 'Quality', 'Audio language', 'Subtitle language'];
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
    expect(await screen.findByText('Saved on this browser.')).toBeTruthy();
    expect(JSON.parse(world.memory.values.get(KEY)!).subtitleLanguage).toBe('nl');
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
    const world = newWorld();
    world.memory.setItem(KEY, JSON.stringify({ quality: '1500', subtitles: { size: 'small' } }));
    load(world);
    await signIn();
    await openSettings();
    expect(field('Quality').value).toBe('1500');
    fireEvent.click(screen.getByRole('button', { name: 'Back to the defaults' }));
    expect(field('Quality').value).toBe('auto');
    expect(field('Text size').value).toBe('medium');
    expect(JSON.parse(world.memory.values.get(KEY)!).quality).toBe('1500');
    save();
    await screen.findByText('Saved on this browser.');
    fireEvent.click(screen.getByRole('button', { name: 'Back to Home' }));
    await screen.findByRole('list', { name: 'Recently added' });
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it("on a shared computer, keeps them only in this tab: nothing goes to the browser's storage, and a reload forgets them", async () => {
    const world = newWorld();
    load(world);
    await signIn(true);
    await openSettings();
    expect(screen.getByText(/kept only until this tab closes/)).toBeTruthy();
    choose('Quality', '1500');
    save();
    expect(await screen.findByText('Saved for as long as this tab stays open.')).toBeTruthy();
    expect([...world.memory.values.keys()].filter((k) => k.startsWith('mp-settings'))).toEqual([]);
    // Still there on coming back in this tab.
    fireEvent.click(screen.getByRole('button', { name: 'Back to Home' }));
    await screen.findByRole('list', { name: 'Recently added' });
    await openSettings();
    expect(field('Quality').value).toBe('1500');

    // Signing out in this tab forgets them too: the next person at a shared computer starts afresh.
    fireEvent.click(screen.getByRole('button', { name: 'Sign out' }));
    await waitFor(() => expect((screen.getByRole('button', { name: 'Sign in' }) as HTMLButtonElement).disabled).toBe(false));
    await signIn(true);
    await openSettings();
    expect(field('Quality').value).toBe('auto');
    choose('Quality', '1500');
    save();
    await screen.findByText('Saved for as long as this tab stays open.');

    cleanup();
    load(world);
    await screen.findByRole('list', { name: 'Recently added' });
    await openSettings();
    expect(field('Quality').value).toBe('auto');
  });
});
