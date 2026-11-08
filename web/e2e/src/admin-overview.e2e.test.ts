// WEB-076, end to end: the admin overview against the real server, in headless Chromium. A member plays a
// film in one browser; the owner's open overview shows the session as soon as the server's
// `playback.session_changed` event arrives (SRV-292), by the film's title and the member's profile, and drops
// it once it stops. While the event channel is open it reads nothing on a timer. Its own server and
// synthetic library, apart from the other e2e files'.
//
// Needs what browse-to-play.e2e.test.ts needs: the server binary, the LGPL FFmpeg and Playwright's Chromium.
//   pnpm --filter @web/e2e exec vitest run --config vitest.e2e.config.ts src/admin-overview.e2e.test.ts
import { rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { chromium, type Browser, type Page } from 'playwright-core';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { ApiClient } from '@web/api';
import { startFront, type Front } from './front';
import { addLibrary, buildApp, claim, ffmpegTools, makeClip, OWNER, serverBinary, startServer, type RunningServer } from './server';

/** Synthetic member account. Not a real account anywhere. */
const SAM = { username: 'sam', password: 'e2e member passphrase' };
const FILM = 'E2E overview film';

let server: RunningServer;
let front: Front;
let browser: Browser;
let appDir: string;
let ownerClient: ApiClient;

beforeAll(async () => {
  const bin = serverBinary();
  const { ffmpeg, ffprobe } = ffmpegTools();
  appDir = await buildApp('mp-e2e-overview-');
  server = await startServer(bin, ffprobe, appDir);
  try {
    ownerClient = (await claim(server)).client;
    makeClip(ffmpeg, path.join(server.mediaDir, 'overview.mkv'), 60);
    writeFileSync(path.join(server.mediaDir, 'overview.nfo'), `<movie><title>${FILM}</title><mpaa>US:G</mpaa></movie>`);
    await addLibrary(ownerClient, 'Films', server.mediaDir);
    const user = await ownerClient.POST('/api/v1/users', { body: { ...SAM, display_name: 'Sam', role: 'member' } });
    if (!user.data) throw new Error(`Could not create Sam: ${JSON.stringify(user.error)}`);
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

async function signInAs(page: Page, who: { username: string; password: string }) {
  await page.goto(`${front.origin}/`);
  await page.getByLabel('Username').fill(who.username);
  await page.getByLabel('Password').fill(who.password);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await page.getByRole('heading', { name: 'Libraries' }).waitFor();
}

/** Waits until `check` passes, and says how long it took. */
async function timeUntil(check: () => Promise<boolean>, timeoutMs = 10_000): Promise<number> {
  const start = Date.now();
  for (;;) {
    if (await check()) return Date.now() - start;
    if (Date.now() - start > timeoutMs) throw new Error(`Not seen within ${timeoutMs} ms`);
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
}

const reads = () => front.seen.filter((s) => s.url.startsWith('/api/v1/admin/playback-sessions')).length;

describe('WEB-076: the admin overview against the real server', () => {
  let owner: Page;
  let sam: Page;

  it('a member is not offered the overview', async () => {
    sam = await (await browser.newContext()).newPage();
    await signInAs(sam, SAM);
    await sam.getByRole('button', { name: 'Sign out' }).waitFor();
    expect(await sam.getByRole('button', { name: 'Server overview' }).count()).toBe(0);
  });

  it('the owner opens it by keyboard alone, and with the event channel open it reads nothing on a timer', async () => {
    owner = await (await browser.newContext()).newPage();
    await signInAs(owner, OWNER);
    // Tab from the top of the page to the account bar's button, then Enter.
    const target = owner.getByRole('button', { name: 'Server overview' });
    await target.waitFor();
    for (let i = 0; i < 30 && !(await target.evaluate((el) => el === document.activeElement)); i++) await owner.keyboard.press('Tab');
    expect(await target.evaluate((el) => el === document.activeElement)).toBe(true);
    await owner.keyboard.press('Enter');
    await owner.getByRole('heading', { level: 1, name: 'Server overview' }).waitFor();
    await owner.getByText('Nothing is playing.').waitFor();
    // The summary is a polite status line; each section has a heading to jump by.
    expect(await owner.getByRole('status').filter({ hasText: 'Nothing is playing.' }).count()).toBe(1);
    expect(await owner.getByRole('heading', { level: 2 }).allInnerTexts()).toEqual([
      'File watching',
      'Playing now',
      'Conversions',
      'Processor and graphics',
      'Segment space',
    ]);
    // SRV-048: the owner manages the server, so the health card is first, in the real route's own words
    // (on macOS "nothing to check"; on Linux CI the runner's real limit).
    const health = await ownerClient.GET('/api/v1/admin/health');
    if (!health.data) throw new Error(`Could not read the health checks: ${JSON.stringify(health.error)}`);
    const card = owner.getByRole('region', { name: 'File watching' });
    await card.getByRole('status').first().filter({ hasText: health.data.file_watching.summary }).waitFor();
    console.log(`SRV-048: the real server says ${health.data.file_watching.status}: ${health.data.file_watching.summary}`);
    // The server reports the processor on every page (SRV-293).
    await owner.getByText(/^Processor/).first().waitFor();

    // The channel is open, so the list waits for events: no reads on a timer.
    await owner.getByText(/Updates as sessions start, stop or move\./).waitFor({ timeout: 10_000 });
    const before = reads();
    await new Promise((resolve) => setTimeout(resolve, 6_500));
    const made = reads() - before;
    console.log(`WEB-076: ${made} reads of the session list in 6.5 s with nothing happening.`);
    expect(made).toBe(0);
  });

  it("a member's film appears in the owner's open overview at its start event, by title and profile, and goes when it stops", async () => {
    await sam.getByRole('list', { name: 'Libraries' }).getByRole('button', { name: 'Films' }).click();
    await sam.getByRole('list', { name: 'Films' }).getByRole('button', { name: new RegExp(`^${FILM}, film`) }).click();
    await sam.getByRole('button', { name: 'Play' }).click();
    const started = Date.now();
    const table = owner.getByRole('table', { name: 'Playback sessions running now' });
    const samRow = table.getByRole('row').filter({ has: owner.getByRole('rowheader', { name: 'Sam' }) });
    await samRow.waitFor({ timeout: 15_000 });
    // Counted from the Play click, so it includes the probe and the server starting the session; then the
    // start event and one read of the list.
    const showed = Date.now() - started;
    console.log(`WEB-076: the session showed in the overview ${showed} ms after Play.`);
    expect(showed).toBeLessThan(4_000);
    const cells = await samRow.getByRole('cell').allInnerTexts();
    // The film's own title and the device's name come with the session (SRV-292), not the file's name.
    expect(cells[0]).toBe(FILM);
    expect(cells[1]).toBe('Web browser');
    // Where the player is, or that it hasn't said yet; never a guess.
    expect(cells[2]).toMatch(/^Position not reported yet$| of /);
    expect(cells[3]).toMatch(/^Direct play$|^Converting|^Repackaging/);
    expect(await owner.getByRole('status').filter({ hasText: /^1 playing now/ }).count()).toBe(1);
    // The server has FFmpeg here, so it says how full the segment space is.
    expect(await owner.getByText(/ of .* used \(\d+%\)\./).count()).toBe(1);
    expect(await owner.getByRole('meter', { name: 'Segment space' }).count()).toBe(1);

    await sam.getByRole('button', { name: 'Stop and go back' }).click();
    const took = await timeUntil(async () => (await owner.getByText('Nothing is playing.').count()) > 0);
    console.log(`WEB-076: the stopped session left the overview after ${took} ms.`);
    expect(took).toBeLessThan(3_000);
  });
});
