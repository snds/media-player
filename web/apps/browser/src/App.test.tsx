import { createRequire } from 'node:module';
import fs from 'node:fs';
import { cleanup, fireEvent, render, screen, waitFor } from '@solidjs/testing-library';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import type { DeviceCaps } from '@web/capabilities';
import { FakeAdapter, type PlayerAdapter } from '@web/player';
import { applyMode } from '@web/ui';
import { App, type AppDeps } from './App';
import { answer, clip, fakeFetch, films, json, problem, tokens } from './fake-server';

const css = fs.readFileSync(createRequire(import.meta.url).resolve('@ds/tokens/tokens.css'), 'utf8');
const read = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

beforeAll(() => {
  const style = document.createElement('style');
  style.textContent = css;
  document.head.append(style);
});

afterEach(cleanup);

const ORIGIN = 'http://127.0.0.1:8096';
const report = { schema_version: 1, surface: 'web', engines: [{ engine: 'mse' }] } as unknown as DeviceCaps;

function setup(overrides: Partial<Record<string, () => Response>> = {}, engine = 'mse') {
  const server = fakeFetch({
    'POST /api/v1/auth/password': () => json(200, tokens),
    'GET /api/v1/libraries': () => json(200, { items: [films], next_cursor: null }),
    'GET /api/v1/libraries/lib_1/files': () => json(200, { items: [clip], next_cursor: null }),
    'POST /api/v1/playback/sessions': () => json(201, answer(), { location: '/api/v1/playback/sessions/ses_1' }),
    'DELETE /api/v1/playback/sessions/ses_1': () => new Response(null, { status: 204 }),
    ...overrides,
  });
  const players: FakeAdapter[] = [];
  let probes = 0;
  const deps: AppDeps = {
    origin: ORIGIN,
    fetch: server.fetch,
    probe: async () => {
      probes++;
      return report;
    },
    createPlayer: () => {
      const player = new FakeAdapter({ durationMs: 6000 });
      // FakeAdapter calls itself `fake`. The app's choice of URL depends on the engine's name.
      Object.defineProperty(player, 'id', { value: engine });
      players.push(player);
      return player as PlayerAdapter;
    },
    sleep: async () => {},
  };
  render(() => <App mode={{ form: 'desktop', theme: 'dark', motion: 'full' }} deps={deps} />);
  return { calls: server.calls, players, probes: () => probes };
}

async function signInAndOpenClip() {
  fireEvent.input(screen.getByLabelText('Username'), { target: { value: 'owner' } });
  fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
  fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
  fireEvent.click(await screen.findByRole('button', { name: 'Films' }));
  fireEvent.click(await screen.findByRole('button', { name: 'clip.mkv' }));
  await screen.findByRole('heading', { name: 'clip.mkv' });
}

describe('browse to play', () => {
  it('signs in, then lists libraries with the token', async () => {
    const { calls } = setup();
    await signInAndOpenClip();
    expect(calls[0]).toMatchObject({
      method: 'POST',
      path: '/api/v1/auth/password',
      authorization: null,
      body: { username: 'owner', password: 'a passphrase', device_name: 'Web browser', platform: 'web' },
    });
    expect(calls.slice(1).map((c) => c.authorization)).toEqual(['Bearer tok-1', 'Bearer tok-1']);
  });

  it("shows the file's facts from the scan", async () => {
    setup();
    await signInAndOpenClip();
    const facts = screen.getByText('Length').parentElement!.textContent;
    expect(facts).toContain('0 min 6 s');
    expect(facts).toContain('h264, 320 × 180');
    expect(facts).toContain('aac, 2 channels');
  });

  it("sends the browser's report when Play is pressed, plays urls.play with the header, and explains the stream", async () => {
    const { calls, players, probes } = setup();
    await signInAndOpenClip();
    expect(probes()).toBe(0);
    fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    await screen.findByRole('region', { name: 'Stream details' });
    expect(screen.getByText('Direct stream')).toBeTruthy();
    const start = calls.find((c) => c.path === '/api/v1/playback/sessions')!;
    expect(start.body).toEqual({ file_id: 'file_1', capabilities: report });
    expect(probes()).toBe(1);
    await waitFor(() => expect(players[0]!.loaded).toHaveLength(1));
    expect(players[0]!.loaded[0]!.source).toEqual({
      url: `${ORIGIN}/media/sessions/ses_1/master.m3u8`,
      kind: 'hls',
      headers: { authorization: 'Bearer tok-1' },
    });
  });

  it('gives native HLS the signed link', async () => {
    const { players } = setup({}, 'native-hls');
    await signInAndOpenClip();
    fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    await waitFor(() => expect(players[0]?.loaded).toHaveLength(1));
    expect(players[0]!.loaded[0]!.source).toEqual({ url: `${ORIGIN}/media/sessions/ses_1/master.m3u8?sig=mps_A.B.C`, kind: 'hls' });
  });

  it('stops the session on the server when leaving the player', async () => {
    const { calls, players } = setup();
    await signInAndOpenClip();
    fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    await waitFor(() => expect(players[0]?.loaded).toHaveLength(1));
    fireEvent.click(screen.getByRole('button', { name: 'Stop and go back' }));
    await screen.findByRole('button', { name: 'Play' });
    await waitFor(() => expect(calls.some((c) => c.method === 'DELETE' && c.path === '/api/v1/playback/sessions/ses_1')).toBe(true));
  });

  it("explains why nothing can play, and loads nothing", async () => {
    const unplayable = answer({ status: 'unplayable', mode: null, reasons: [{ code: 'VIDEO.NO_DECODER', severity: 'blocking', message: 'This browser has no way to show this picture.', params: {} }] });
    delete (unplayable as { urls?: unknown }).urls;
    const { players } = setup({ 'POST /api/v1/playback/sessions': () => json(200, unplayable) });
    await signInAndOpenClip();
    fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    await screen.findByText('This browser has no way to show this picture.');
    expect(screen.getByText("Can't play")).toBeTruthy();
    expect(players[0]!.loaded).toHaveLength(0);
  });

  it("shows a failed sign-in's title, and stays on the form", async () => {
    setup({ 'POST /api/v1/auth/password': () => problem(401, 'AUTH.INVALID_CREDENTIALS', 'Wrong username or password') });
    fireEvent.input(screen.getByLabelText('Username'), { target: { value: 'owner' } });
    fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'nope nope nope' } });
    fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
    expect((await screen.findByRole('alert')).textContent).toBe('Wrong username or password');
    expect(screen.getByRole('heading', { name: 'Sign in' })).toBeTruthy();
  });

  it("can't open a file the scan couldn't read", async () => {
    setup({ 'GET /api/v1/libraries/lib_1/files': () => json(200, { items: [{ ...clip, probe_status: 'failed' }], next_cursor: null }) });
    fireEvent.input(screen.getByLabelText('Username'), { target: { value: 'owner' } });
    fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
    fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Films' }));
    expect(((await screen.findByRole('button', { name: 'clip.mkv' })) as HTMLButtonElement).disabled).toBe(true);
  });
});

// jsdom applies the stylesheet's selectors but isn't a browser: no real browser has run this yet.
describe('tokens.css responds to the mode attributes in a DOM', () => {
  it('data-theme changes colours', () => {
    applyMode({ form: 'desktop', theme: 'dark', motion: 'full' });
    const dark = read('--color-surface-base');
    applyMode({ form: 'desktop', theme: 'light', motion: 'full' });
    expect(dark).toBe('#121212');
    expect(read('--color-surface-base')).toBe('#f5f5f5');
  });

  it('data-form changes sizes', () => {
    applyMode({ form: 'handheld', theme: 'dark', motion: 'full' });
    expect(read('--size-type-body')).toBe('1rem');
    applyMode({ form: 'tv', theme: 'dark', motion: 'full' });
    expect(read('--size-type-body')).toBe('1.875rem');
  });

  it('combined attributes beat single ones', () => {
    applyMode({ form: 'tv', theme: 'high-contrast', motion: 'full' });
    expect(read('--focus-ring-width')).toBe('8px');
    applyMode({ form: 'tv', theme: 'dark', motion: 'reduced' });
    expect(read('--motion-rail-distance')).toBe('0px');
  });

  it('light set directly on TV still shows dark values', () => {
    const root = document.documentElement;
    root.dataset['form'] = 'tv';
    root.dataset['theme'] = 'light';
    expect(read('--color-surface-base')).toBe('#121212');
  });
});
