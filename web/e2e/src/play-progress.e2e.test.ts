// The web player tells the server where it is (SRV-292, CORE-060's rules in the browser), end to end: the
// real server, a clip FFmpeg makes, and the app itself in headless Chromium. The owner plays the clip and
// pauses it; the session list an admin reads then says `paused`, at a position inside the clip. Its own
// server and synthetic library, apart from the other e2e files'.
//
// Needs what browse-to-play.e2e.test.ts needs: the server binary, the LGPL FFmpeg and Playwright's Chromium.
//   pnpm --filter @web/e2e exec vitest run --config vitest.e2e.config.ts src/play-progress.e2e.test.ts
import { rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { chromium, type Browser, type Page } from 'playwright-core';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { ApiClient, components } from '@web/api';
import { startFront, type Front } from './front';
import { addLibrary, buildApp, claim, ffmpegTools, makeClip, OWNER, serverBinary, startServer, type RunningServer } from './server';

type Summary = components['schemas']['PlaybackSessionSummary'];

const FILM = 'E2E progress film';
const CLIP_SECONDS = 20;

let server: RunningServer;
let front: Front;
let browser: Browser;
let appDir: string;
let ownerClient: ApiClient;

beforeAll(async () => {
  const bin = serverBinary();
  const { ffmpeg, ffprobe } = ffmpegTools();
  appDir = await buildApp('mp-e2e-progress-');
  server = await startServer(bin, ffprobe, appDir);
  try {
    ownerClient = (await claim(server)).client;
    makeClip(ffmpeg, path.join(server.mediaDir, 'progress.mkv'), CLIP_SECONDS);
    writeFileSync(path.join(server.mediaDir, 'progress.nfo'), `<movie><title>${FILM}</title><mpaa>US:G</mpaa></movie>`);
    await addLibrary(ownerClient, 'Films', server.mediaDir);
    front = await startFront(server.origin);
    const executablePath = process.env['E2E_CHROMIUM'];
    browser = await chromium.launch({
      headless: true,
      args: ['--autoplay-policy=no-user-gesture-required'],
      ...(executablePath ? { executablePath } : {}),
    });
  } catch (error) {
    console.error(server.logs());
    throw error;
  }
});

afterAll(async () => {
  if (process.env['E2E_SERVER_LOG'] && server) writeFileSync(process.env['E2E_SERVER_LOG'], server.logs());
  await browser?.close();
  await front?.close();
  await server?.stop();
  if (appDir) rmSync(appDir, { recursive: true, force: true });
});

async function sessions(): Promise<Summary[]> {
  const { data, error } = await ownerClient.GET('/api/v1/admin/playback-sessions');
  if (!data) throw new Error(`Could not list sessions: ${JSON.stringify(error)}`);
  return data.items;
}

/** Waits until `find` gives something, and gives it. */
async function until<T>(find: () => Promise<T | undefined>, timeoutMs = 15_000): Promise<T> {
  const start = Date.now();
  for (;;) {
    const found = await find();
    if (found !== undefined) return found;
    if (Date.now() - start > timeoutMs) throw new Error(`Not seen within ${timeoutMs} ms`);
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
}

const progressPuts = () => front.seen.filter((s) => /^\/api\/v1\/playback\/sessions\/[^/]+\/progress$/.test(s.url)).length;

describe('the web player reports its progress to the real server', () => {
  let page: Page;

  it('playing shows as playing in the session list, then a pause as paused at a position inside the clip', async () => {
    page = await (await browser.newContext()).newPage();
    await page.goto(`${front.origin}/`);
    await page.getByLabel('Username').fill(OWNER.username);
    await page.getByLabel('Password').fill(OWNER.password);
    await page.getByRole('button', { name: 'Sign in' }).click();
    await page.getByRole('heading', { name: 'Libraries' }).waitFor();
    await page.getByRole('list', { name: 'Libraries' }).getByRole('button', { name: 'Films' }).click();
    await page.getByRole('list', { name: 'Films' }).getByRole('button', { name: new RegExp(`^${FILM}, film`) }).click();
    await page.getByRole('button', { name: 'Play' }).click();

    // Real pictures moving: the player says `playing` at once.
    const video = page.locator('video');
    await page.waitForFunction(() => {
      const v = document.querySelector('video');
      return !!v && !v.paused && v.currentTime > 1.5;
    }, undefined, { timeout: 30_000 });
    const playing = await until(async () => (await sessions()).find((s) => s.play_state === 'playing'));
    expect(playing.item_title).toBe(FILM);

    await video.evaluate((v: HTMLVideoElement) => v.pause());
    const pausedAt = await video.evaluate((v: HTMLVideoElement) => v.currentTime * 1000);
    const paused = await until(async () => (await sessions()).find((s) => s.id === playing.id && s.play_state === 'paused'));
    const duration = paused.duration_ms!;
    console.log(`Progress: paused at ${Math.round(pausedAt)} ms in the page, ${paused.position_ms} ms on the server, of ${duration} ms.`);
    expect(duration).toBeGreaterThan((CLIP_SECONDS - 1) * 1000);
    expect(paused.position_ms).toBeGreaterThan(1_000);
    expect(paused.position_ms).toBeLessThanOrEqual(duration);
    // The server holds what the player said, to the millisecond it was rounded to.
    expect(Math.abs(paused.position_ms - pausedAt)).toBeLessThan(2);
    expect(paused.position_reported_at).toBeTruthy();
  });

  it('while paused, the position on its own sends nothing more', async () => {
    const before = progressPuts();
    await new Promise((resolve) => setTimeout(resolve, 2_000));
    expect(progressPuts()).toBe(before);
  });

  it('leaving the player sends the last position, then ends the session', async () => {
    const before = progressPuts();
    await page.getByRole('button', { name: 'Stop and go back' }).click();
    await until(async () => ((await sessions()).length === 0 ? true : undefined));
    expect(progressPuts()).toBe(before + 1);
  });
});
