// SRV-044, end to end: an admin adds a folder of a few hundred files, and the first of them shows on an
// open Home in headless Chromium well inside 30 s, while the first scan is still going. Its own server and
// a synthetic library: one short test pattern made by FFmpeg, copied under made-up names. No real films.
//
// The web app has no "add a library" screen yet, so the folder is added through the API, as that screen
// would add it. Nothing else asks for a scan: adding the library starts it.
//
// Needs what browse-to-play.e2e.test.ts needs: the server binary, the LGPL FFmpeg and Playwright's Chromium.
//   pnpm --filter @web/e2e exec vitest run --config vitest.e2e.config.ts src/first-scan.e2e.test.ts
import { spawnSync } from 'node:child_process';
import { appendFileSync, copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, type Browser } from 'playwright-core';
import { build } from 'vite';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { ApiClient } from '@web/api';
import { startFront, type Front } from './front';
import { claim, ffmpegTools, OWNER, serverBinary, startServer, type RunningServer } from './server';

const here = path.dirname(fileURLToPath(import.meta.url));
const appRoot = path.resolve(here, '../../apps/browser');

/** How many files the folder holds. */
const FILES = 300;
/** Every title starts with this. Made up. */
const PREFIX = 'E2E Synthetic Film';
/** The acceptance line of SRV-044. */
const LIMIT_MS = 30_000;

let server: RunningServer;
let front: Front;
let browser: Browser;
let appDir: string;
let ownerClient: ApiClient;
let folder: string;

/**
 * Three seconds of FFmpeg's test pattern and a tone, with no title tag, so each copy is named by its file
 * name alone. Each copy gets a few bytes of its own at the end, so no two have the same fingerprint.
 */
function makeFolder(ffmpeg: string, into: string): void {
  const clip = path.join(path.dirname(into), 'pattern.mkv');
  const run = spawnSync(
    ffmpeg,
    [
      '-hide_banner', '-nostdin', '-v', 'error', '-y',
      '-filter_complex', 'testsrc2=s=160x90:r=24:d=3,format=yuv420p[v];sine=frequency=440:duration=3[a]',
      '-map', '[v]', '-map', '[a]',
      '-c:v', 'libopenh264', '-b:v', '200k', '-g', '24',
      '-c:a', 'aac', '-b:a', '64k', '-ac', '2', '-ar', '48000',
      clip,
    ],
    { encoding: 'utf8', timeout: 60_000 },
  );
  if (run.status !== 0) throw new Error(`FFmpeg could not make the clip: ${run.stderr || run.error?.message}`);
  for (let n = 0; n < FILES; n++) {
    const shelf = path.join(into, `Shelf ${String(n % 10).padStart(2, '0')}`);
    mkdirSync(shelf, { recursive: true });
    const file = path.join(shelf, `${PREFIX} ${String(n).padStart(3, '0')} (2001).mkv`);
    copyFileSync(clip, file);
    appendFileSync(file, `e2e-${n}`);
  }
  rmSync(clip);
}

beforeAll(async () => {
  const bin = serverBinary();
  const { ffmpeg, ffprobe } = ffmpegTools();
  // One probe at a time, as on a small home server that is busy: a slower scan than this Mac's default,
  // so the first item has to show while most of the folder is still to come.
  server = await startServer(bin, ffprobe, { MP_SERVER_SCAN__PROBE_WORKERS: '1' });
  try {
    ownerClient = (await claim(server)).client;
    folder = path.join(path.dirname(server.mediaDir), 'first-scan');
    makeFolder(ffmpeg, folder);
    appDir = mkdtempSync(path.join(tmpdir(), 'mp-e2e-first-scan-'));
    await build({ root: appRoot, configFile: path.join(appRoot, 'vite.config.ts'), logLevel: 'silent', build: { outDir: appDir, emptyOutDir: true } });
    front = await startFront(server.origin, appDir, {});
    const executablePath = process.env['E2E_CHROMIUM'];
    browser = await chromium.launch({ headless: true, ...(executablePath ? { executablePath } : {}) });
  } catch (error) {
    console.error(server.logs());
    throw error;
  }
});

afterAll(async () => {
  // E2E_SERVER_LOG names a file for the server's log, for diagnosing a failure.
  if (process.env['E2E_SERVER_LOG'] && server) writeFileSync(process.env['E2E_SERVER_LOG'], server.logs());
  await browser?.close();
  await front?.close();
  await server?.stop();
  if (appDir) rmSync(appDir, { recursive: true, force: true });
});

interface Frame {
  at: number;
  type: string;
  data: { scan?: { state: string; files_seen: number; files_done: number; files_expected?: number | null }; items?: { items: unknown[] } };
}

describe('SRV-044: items appear live during the first scan', () => {
  it(`adding a folder of ${FILES} files shows its first item on an open Home in under 30 s, before the scan ends`, async () => {
    const context = await browser.newContext();
    const page = await context.newPage();
    const frames: Frame[] = [];
    page.on('websocket', (ws) => {
      ws.on('framereceived', (frame) => {
        const text = typeof frame.payload === 'string' ? frame.payload : frame.payload.toString('utf8');
        frames.push({ at: Date.now(), ...(JSON.parse(text) as Omit<Frame, 'at'>) });
      });
    });
    await page.goto(`${front.origin}/`);
    await page.getByLabel('Username').fill(OWNER.username);
    await page.getByLabel('Password').fill(OWNER.password);
    await page.getByRole('button', { name: 'Sign in' }).click();
    await page.getByRole('heading', { name: 'Libraries' }).waitFor();
    await expect.poll(() => frames.some((f) => f.type === 'connection.ready'), { timeout: 10_000 }).toBe(true);
    // An empty server: nothing to show yet.
    expect(await page.getByRole('button', { name: new RegExp(`^${PREFIX}`) }).count()).toBe(0);

    // Add the folder. Only that: no scan is asked for.
    const added = Date.now();
    const created = await ownerClient.POST('/api/v1/libraries', { body: { name: 'First scan', folders: [folder] } });
    if (!created.data) throw new Error(`Could not create the library: ${JSON.stringify(created.error)}`);
    const libraryId = created.data.id;

    // The first item through the items API, polled the way a client without the channel would.
    const apiSeen = (async () => {
      for (;;) {
        const page1 = await ownerClient.GET('/api/v1/libraries/{library_id}/items', { params: { path: { library_id: libraryId }, query: { limit: 1 } } });
        if ((page1.data?.items.length ?? 0) > 0) return Date.now();
        if (Date.now() - added > LIMIT_MS) throw new Error('No item through the API within 30 s');
        await new Promise((resolve) => setTimeout(resolve, 50));
      }
    })();
    // Awaited below; this stops it counting as unhandled if the screen check fails first.
    apiSeen.catch(() => {});

    // The first item on the open Home, with no reload.
    const recent = page.getByRole('list', { name: 'Recently added' });
    await recent.getByRole('button', { name: new RegExp(`^${PREFIX}`) }).first().waitFor({ timeout: LIMIT_MS });
    const onScreen = Date.now();
    const apiAt = await apiSeen;

    const firstItems = frames.find((f) => f.type === 'library.items_changed' && f.at >= added);
    expect(firstItems).toBeTruthy();
    // How far the scan had got when the first item showed: the last count the page had heard by then.
    const before = frames.filter((f) => f.type === 'library.scan_progressed' && f.at <= onScreen).at(-1);

    // Wait for the scan to end, for the totals.
    await expect.poll(() => frames.some((f) => f.type === 'library.scan_progressed' && f.data.scan?.state !== 'running'), { timeout: 120_000 }).toBe(true);
    const finished = frames.find((f) => f.type === 'library.scan_progressed' && f.data.scan?.state !== 'running')!;
    const running = frames.filter((f) => f.type === 'library.scan_progressed' && f.data.scan?.state === 'running');
    const counted = running.find((f) => f.data.scan?.files_expected != null);

    console.log(
      [
        `SRV-044: ${FILES} files added at t=0.`,
        `first library.items_changed on the page's channel: ${firstItems!.at - added} ms;`,
        `first item from the items API: ${apiAt - added} ms;`,
        `first item on the open Home: ${onScreen - added} ms`,
        before?.data.scan ? `(the scan had done ${before.data.scan.files_done} of ${FILES} files then);` : ';',
        counted?.data.scan ? `"about ${counted.data.scan.files_expected}" known at ${counted.at - added} ms, at file ${counted.data.scan.files_done};` : 'the total was not known while it ran;',
        `scan finished at ${finished.at - added} ms.`,
      ].join(' '),
    );
    expect(onScreen - added).toBeLessThan(LIMIT_MS);
    expect(apiAt - added).toBeLessThan(LIMIT_MS);
    expect(finished.data.scan).toMatchObject({ state: 'finished', files_seen: FILES, files_done: FILES, files_expected: FILES });
    // Live, not at the end: the first item showed while the scan still had files to go.
    expect(firstItems!.at).toBeLessThan(finished.at);
    expect(before?.data.scan?.state).toBe('running');
    // The total came while the scan ran, so the page could say "of about 300".
    expect(counted?.data.scan?.files_expected).toBe(FILES);
    await context.close();
  });
});
