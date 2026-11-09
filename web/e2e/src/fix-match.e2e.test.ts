// WEB-080, end to end: Fix match on a details page, against the real server (SRV-055) in headless Chromium.
// Two films whose files share a name, `Harbor Light (2001).mkv`, in two folders, with NFO files naming
// different films. Since #68 and #72 a scan keeps them apart, so the test joins them the way an old server
// would have left them, with a move through the API. Then the owner, in the app: opens the joined film, finds
// that the second file is a film of its own (no suggestion fits), says the first film keeps the watch
// history, previews (each film before and after, and the file that moves) and applies. The page and the
// library follow `library.items_changed` with no reload, and the split-out film takes its own NFO's title.
// Then the owner moves that file back from the second film's page with a suggestion, and the app opens the
// film it moved to, since the second one went. Its own server, on short test patterns made by FFmpeg, with
// made-up titles. No real films.
//
// Needs what browse-to-play.e2e.test.ts needs: the server binary, the LGPL FFmpeg and Playwright's Chromium.
//   pnpm --filter @web/e2e exec vitest run --config vitest.e2e.config.ts src/fix-match.e2e.test.ts
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import type { ApiClient } from '@web/api';
import { chromium, type Browser } from 'playwright-core';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { startFront, type Front } from './front';
import { addLibrary, buildApp, claim, ffmpegTools, makeClip, OWNER, serverBinary, startServer, type RunningServer } from './server';

const LIGHT = 'E2E Harbor Light';
const NIGHT = 'E2E Harbor Night';
const NAME = 'Harbor films';
const FILE = 'Harbor Light (2001)';

let server: RunningServer;
let front: Front;
let browser: Browser;
let appDir: string;
let client: ApiClient;
let libraryId: string;

const nfo = (title: string, year: number, tmdb: string) =>
  `<movie><title>${title}</title><year>${year}</year><uniqueid type="tmdb" default="true">${tmdb}</uniqueid></movie>`;

/** The library's films, with their files. */
async function films(): Promise<{ id: string; title: string; files: string[] }[]> {
  const list = await client.GET('/api/v1/libraries/{library_id}/items', { params: { path: { library_id: libraryId }, query: { limit: 200 } } });
  if (!list.data) throw new Error(JSON.stringify(list.error));
  return Promise.all(
    list.data.items.map(async (i) => {
      const d = await client.GET('/api/v1/items/{item_id}', { params: { path: { item_id: i.id } } });
      if (!d.data) throw new Error(JSON.stringify(d.error));
      return { id: i.id, title: d.data.title, files: d.data.files.map((f) => f.relative_path ?? '').sort() };
    }),
  );
}

/** Waits for a job to finish. */
async function settled(jobId: string | null | undefined) {
  if (!jobId) return;
  const deadline = Date.now() + 30_000;
  for (;;) {
    const state = (await client.GET('/api/v1/jobs/{job_id}', { params: { path: { job_id: jobId } } })).data?.state;
    if (state === 'succeeded') return;
    if (state === 'failed' || Date.now() > deadline) throw new Error(`The scan ended ${state ?? 'unread'}.`);
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
}

beforeAll(async () => {
  const bin = serverBinary();
  const tools = ffmpegTools();
  appDir = await buildApp('mp-e2e-fix-match-');
  server = await startServer(bin, tools.ffprobe, appDir);
  try {
    ({ client } = await claim(server));
    for (const [folder, title, year, tmdb] of [
      ['A', LIGHT, 2001, '900101'],
      ['B', NIGHT, 2003, '900102'],
    ] as const) {
      mkdirSync(path.join(server.mediaDir, folder));
      makeClip(tools.ffmpeg, path.join(server.mediaDir, folder, `${FILE}.mkv`), 2);
      writeFileSync(path.join(server.mediaDir, folder, `${FILE}.nfo`), nfo(title, year, tmdb));
    }
    libraryId = (await addLibrary(client, NAME, server.mediaDir)).id;
    // Two films after the scan: the server keeps them apart.
    const two = await films();
    expect(two.map((f) => f.title).sort()).toEqual([LIGHT, NIGHT]);
    // Joined as an old server would have left them: the second film's file moved into the first.
    const light = two.find((f) => f.title === LIGHT)!;
    const night = two.find((f) => f.title === NIGHT)!;
    const nightDetail = await client.GET('/api/v1/items/{item_id}', { params: { path: { item_id: night.id } } });
    const moved = await client.POST('/api/v1/items/{item_id}/fix-match', {
      params: { path: { item_id: night.id } },
      body: { action: 'move', file_ids: nightDetail.data!.files.map((f) => f.id), target_item_id: light.id },
    });
    if (!moved.data) throw new Error(JSON.stringify(moved.error));
    await settled(moved.data.scan_job_id);
    expect(await films()).toEqual([{ id: light.id, title: LIGHT, files: [`A/${FILE}.mkv`, `B/${FILE}.mkv`] }]);
    front = await startFront(server.origin);
    const executablePath = process.env['E2E_CHROMIUM'];
    browser = await chromium.launch({ headless: true, ...(executablePath ? { executablePath } : {}) });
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

describe('WEB-080: fixing a match', () => {
  it('splits two films joined as one, then moves the file back, with the page and library following along', async () => {
    const context = await browser.newContext();
    const page = await context.newPage();
    await page.goto(`${front.origin}/`);
    await page.getByLabel('Username').fill(OWNER.username);
    await page.getByLabel('Password').fill(OWNER.password);
    await page.getByRole('button', { name: 'Sign in' }).click();
    await page.getByRole('list', { name: 'Libraries' }).getByRole('button', { name: NAME }).click();
    const grid = page.getByRole('list', { name: NAME });
    await grid.getByRole('button', { name: new RegExp(`^${LIGHT}, film`) }).click();
    await page.getByRole('heading', { level: 1, name: LIGHT }).waitFor();
    await page.getByRole('group', { name: 'Versions' }).waitFor();

    // Fix match, by keyboard to open it.
    await page.getByRole('button', { name: 'Fix match' }).focus();
    await page.keyboard.press('Enter');
    const dialog = page.getByRole('dialog', { name: `Fix the match for ${LIGHT} (2001)` });
    await dialog.waitFor();

    // 1. Find: tick the second file; its name suggests nothing else in the library, so it's a film of its own.
    await dialog.getByRole('checkbox', { name: `B/${FILE}.mkv` }).check();
    await expect.poll(() => dialog.locator('#fix-searched').innerText()).toMatch(/^Looked for “Harbor Light”, 2001: nothing found in this library\.$/);
    await dialog.getByRole('radio', { name: 'None of these: make the ticked files a film of their own' }).check();
    const history = dialog.getByRole('group', { name: 'Which one keeps the watch history?' });
    await history.getByRole('radio', { name: `${LIGHT} (2001), with the files left here` }).check();

    // 2. Preview: nothing changes yet.
    await dialog.getByRole('button', { name: 'Preview' }).click();
    await dialog.getByRole('heading', { name: 'Check what changes. Nothing has changed yet.' }).waitFor();
    const thisOne = dialog.getByRole('table', { name: `${LIGHT} (2001): this film, changed` });
    const filesRow = thisOne.getByRole('row').filter({ hasText: /^Files/ });
    expect(await filesRow.getByRole('cell').allInnerTexts()).toEqual([`${FILE}.mkv, ${FILE}.mkv`, `${FILE}.mkv`]);
    expect(await thisOne.getByRole('row').filter({ hasText: /^Watch history/ }).innerText()).toContain('No watch history');
    await dialog.getByRole('table', { name: /: a new film$/ }).waitFor();
    expect(await dialog.innerText()).toContain(`${FILE}.mkv moves from ${LIGHT} (2001) to the new film`);
    expect((await films()).length).toBe(1);

    // 3. Apply. Focus stays on Fix match; the page shows one version once the server says it changed.
    await dialog.getByRole('button', { name: 'Apply' }).click();
    await dialog.waitFor({ state: 'detached' });
    await page.getByRole('status').filter({ hasText: /^Done\. 1 file changed item/ }).waitFor();
    await page.getByRole('group', { name: 'Version' }).waitFor({ timeout: 30_000 });
    expect(await page.evaluate(() => document.activeElement?.textContent)).toBe('Fix match');

    // The library follows, and the split-out film takes its own NFO file's title when the server reads it again.
    await page.getByRole('button', { name: `Back to ${NAME}` }).click();
    await grid.getByRole('button', { name: new RegExp(`^${NIGHT}, film`) }).waitFor({ timeout: 30_000 });
    await expect
      .poll(async () => (await films()).map((f) => [f.title, f.files]).sort(), { timeout: 30_000 })
      .toEqual([
        [LIGHT, [`A/${FILE}.mkv`]],
        [NIGHT, [`B/${FILE}.mkv`]],
      ]);

    // Then move the file back, from the second film's page, with the suggestion its name gives.
    await grid.getByRole('button', { name: new RegExp(`^${NIGHT}, film`) }).click();
    await page.getByRole('heading', { level: 1, name: NIGHT }).waitFor();
    await page.getByRole('button', { name: 'Fix match' }).click();
    const again = page.getByRole('dialog', { name: `Fix the match for ${NIGHT} (2003)` });
    expect(await again.getByRole('checkbox', { name: `B/${FILE}.mkv` }).isChecked()).toBe(true);
    await again.getByRole('radio', { name: `Move the ticked files to ${LIGHT} (2001)` }).check();
    await again.getByRole('button', { name: 'Preview' }).click();
    await again.getByRole('table', { name: `${NIGHT} (2003): goes, as it has no files left` }).waitFor();
    expect(await again.innerText()).toContain(`${FILE}.mkv moves from ${NIGHT} (2003) to ${LIGHT} (2001).`);
    await again.getByRole('button', { name: 'Apply' }).click();
    // The second film went, so the film the file moved to opens, with both versions.
    await page.getByRole('heading', { level: 1, name: LIGHT }).waitFor();
    await page.getByRole('group', { name: 'Versions' }).waitFor({ timeout: 30_000 });
    await expect
      .poll(async () => (await films()).map((f) => [f.title, f.files]), { timeout: 30_000 })
      .toEqual([[LIGHT, [`A/${FILE}.mkv`, `B/${FILE}.mkv`]]]);
    await context.close();
  });
});
