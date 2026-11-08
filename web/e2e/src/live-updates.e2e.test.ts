// WEB-012, end to end: the real server's event channel (SRV-022) updates the open page in headless
// Chromium, with no reload. Its own server and synthetic library, apart from browse-to-play's.
//
// Needs what browse-to-play.e2e.test.ts needs: the server binary, the LGPL FFmpeg and Playwright's Chromium.
//   pnpm --filter @web/e2e exec vitest run --config vitest.e2e.config.ts src/live-updates.e2e.test.ts
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, type Browser, type BrowserContext, type Page } from 'playwright-core';
import { build } from 'vite';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { ApiClient, components, Library } from '@web/api';
import { connect, signIn } from '../../apps/browser/src/server';
import { startFront, type Front } from './front';
import { addLibrary, claim, ffmpegTools, makeClip, OWNER, serverBinary, startServer, type RunningServer } from './server';

const here = path.dirname(fileURLToPath(import.meta.url));
const appRoot = path.resolve(here, '../../apps/browser');

/** Synthetic member account with a kids profile. Not a real account anywhere. */
const SAM = { username: 'sam', password: 'e2e member passphrase' };
const LONG = 'E2E long film';
const G = 'E2E kids film';
const G2 = 'E2E second kids film';
const R = 'E2E grown-up film';
const ADDED = 'E2E added film';

let server: RunningServer;
let front: Front;
let browser: Browser;
let appDir: string;
let ownerClient: ApiClient;
let ffmpegPath: string;
let films: Library;
let family: Library;
let familyFolder: string;
let longId: string;
let miaProfile: components['schemas']['Profile'];

beforeAll(async () => {
  const bin = serverBinary();
  const { ffmpeg, ffprobe } = ffmpegTools();
  ffmpegPath = ffmpeg;
  server = await startServer(bin, ffprobe);
  try {
    ownerClient = (await claim(server)).client;
    // Five minutes, so part of it counts for Continue watching (60 s in, under 90 %).
    makeClip(ffmpeg, path.join(server.mediaDir, 'long.mkv'), 300);
    writeFileSync(path.join(server.mediaDir, 'long.nfo'), `<movie><title>${LONG}</title><mpaa>US:G</mpaa></movie>`);
    films = await addLibrary(ownerClient, 'Films', server.mediaDir);
    const listed = await ownerClient.GET('/api/v1/libraries/{library_id}/items', { params: { path: { library_id: films.id } } });
    longId = listed.data!.items.find((i) => i.title === LONG)!.id;

    familyFolder = path.join(path.dirname(server.mediaDir), 'family');
    mkdirSync(familyFolder, { recursive: true });
    makeClip(ffmpeg, path.join(familyFolder, 'kids.mkv'), 3);
    writeFileSync(path.join(familyFolder, 'kids.nfo'), `<movie><title>${G}</title><mpaa>US:G</mpaa></movie>`);
    family = await addLibrary(ownerClient, 'Family', familyFolder);
    const user = await ownerClient.POST('/api/v1/users', { body: { ...SAM, display_name: 'Sam', role: 'member' } });
    if (!user.data) throw new Error(`Could not create Sam: ${JSON.stringify(user.error)}`);
    const child = await ownerClient.POST('/api/v1/users/{user_id}/profiles', {
      params: { path: { user_id: user.data.id } },
      body: { name: 'Mia', is_child: true, rating_ceiling_age: 10 },
    });
    if (!child.data) throw new Error(`Could not create Mia: ${JSON.stringify(child.error)}`);
    miaProfile = child.data;
    const access = await ownerClient.PUT('/api/v1/profiles/{profile_id}/library-access', {
      params: { path: { profile_id: miaProfile.id } },
      body: { all_libraries: false, library_ids: [family.id] },
    });
    if (access.response.status >= 300) throw new Error(`Could not give Mia the library: ${JSON.stringify(access.error)}`);

    appDir = mkdtempSync(path.join(tmpdir(), 'mp-e2e-live-'));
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

/** Every text frame the server sends this page on its WebSockets, and how many sockets it opened. */
function watchSockets(page: Page) {
  const frames: string[] = [];
  const sockets: string[] = [];
  page.on('websocket', (ws) => {
    sockets.push(ws.url());
    ws.on('framereceived', (frame) => frames.push(typeof frame.payload === 'string' ? frame.payload : frame.payload.toString('utf8')));
  });
  return { frames, sockets };
}

const ready = (frames: string[]) => frames.map((f) => JSON.parse(f) as { type: string; data: { ready?: { device_id: string } } }).find((m) => m.type === 'connection.ready');

async function signInAs(page: Page, who: { username: string; password: string }) {
  await page.goto(`${front.origin}/`);
  await page.getByLabel('Username').fill(who.username);
  await page.getByLabel('Password').fill(who.password);
  await page.getByRole('button', { name: 'Sign in' }).click();
}

/** Another device of the owner's main profile pushes watch progress, as a phone would (SRV-030). */
async function pushProgress(itemId: string, positionSecs: number): Promise<void> {
  const conn = connect(server.origin);
  const tokens = await signIn(conn.client, OWNER.username, OWNER.password);
  conn.setToken(tokens.access_token);
  const pushed = await conn.client.POST('/api/v1/sync/events', {
    body: {
      events: [
        {
          device_id: tokens.sync_device_id,
          seq: 1,
          time: { wall_ms: Date.now(), counter: 0 },
          profile_sync_id: tokens.profile_sync_id,
          kind: 'progress',
          item_id: itemId,
          position_secs: positionSecs,
        },
      ],
    },
  });
  expect(pushed.response.status).toBe(200);
}

/** Scans a library as the owner and waits for the job to finish. */
async function rescan(library: Library): Promise<void> {
  const scan = await ownerClient.POST('/api/v1/libraries/{library_id}/scan', { params: { path: { library_id: library.id } } });
  if (!scan.data) throw new Error(`Could not start the scan: ${JSON.stringify(scan.error)}`);
  const deadline = Date.now() + 60_000;
  for (;;) {
    const job = await ownerClient.GET('/api/v1/jobs/{job_id}', { params: { path: { job_id: scan.data.id } } });
    if (job.data?.state === 'succeeded') return;
    if (job.data?.state === 'failed' || Date.now() > deadline) throw new Error(`The scan ended ${job.data?.state}`);
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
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

const continueCard = (page: Page) => page.getByRole('list', { name: 'Continue watching' }).getByRole('button', { name: new RegExp(`^${LONG}`) });
const cardText = async (page: Page) => ((await continueCard(page).count()) ? await continueCard(page).innerText() : '');

describe('WEB-012: live updates from the real server', () => {
  let context: BrowserContext;
  afterAll(async () => context?.close());

  it('progress pushed from another device shows in Continue watching within 2 s, with no reload', async () => {
    context = await browser.newContext();
    const page = await context.newPage();
    const ws = watchSockets(page);
    await signInAs(page, OWNER);
    await page.getByRole('list', { name: 'Recently added' }).waitFor();
    await expect.poll(() => ready(ws.frames), { timeout: 10_000 }).toBeTruthy();
    expect(await page.getByRole('list', { name: 'Continue watching' }).count()).toBe(0);
    // The channel opened with a one-time ticket, through the page's own origin, and no token in the URL.
    expect(ws.sockets).toHaveLength(1);
    expect(ws.sockets[0]).toMatch(/^ws:\/\/127\.0\.0\.1:\d+\/api\/v1\/events\?ticket=mpe_/);
    expect(ws.sockets[0]).not.toMatch(/mp[ar]_|token=|Bearer/i);
    const ticket = front.seen.filter((s) => s.url === '/api/v1/events/tickets').at(-1)!;
    expect(ticket).toMatchObject({ method: 'POST', status: 201 });
    expect(ticket.headers.authorization).toMatch(/^Bearer /);
    const navigations = await page.evaluate(() => performance.getEntriesByType('navigation').length);

    await pushProgress(longId, 90);
    const took = await timeUntil(async () => (await cardText(page)).includes('4 min left'));
    console.log(`WEB-012: progress from another device appeared after ${took} ms.`);
    expect(took).toBeLessThan(2000);
    expect(ws.frames.some((f) => f.includes('"watch_state.changed"'))).toBe(true);
    // The same page: no reload happened.
    expect(await page.evaluate(() => performance.getEntriesByType('navigation').length)).toBe(navigations);
    expect(await page.getByLabel('Username').count()).toBe(0);
  });

  it('a second tab opens no second connection, hears the same events, and takes over when the first tab closes', async () => {
    const first = context.pages()[0]!;
    const second = await context.newPage();
    const ws2 = watchSockets(second);
    await second.goto(`${front.origin}/`);
    await second.getByRole('list', { name: 'Continue watching' }).waitFor();
    await second.getByRole('status').waitFor({ state: 'detached' });
    await new Promise((resolve) => setTimeout(resolve, 1000));
    expect(ws2.sockets).toHaveLength(0);

    await pushProgress(longId, 200);
    await expect.poll(() => cardText(first), { timeout: 5000 }).toContain('2 min left');
    await expect.poll(() => cardText(second), { timeout: 5000 }).toContain('2 min left');
    expect(ws2.sockets).toHaveLength(0);

    // The first tab closes: the second opens the device's one connection itself, and keeps updating.
    await first.close();
    await expect.poll(() => ready(ws2.frames), { timeout: 10_000 }).toBeTruthy();
    expect(ws2.sockets).toHaveLength(1);
    await pushProgress(longId, 240);
    await expect.poll(() => cardText(second), { timeout: 5000 }).toContain('1 min left');
  });

  it('a scan that adds a film updates the open library grid, and an admin sees the scan line', async () => {
    const page = context.pages()[0]!;
    await page.getByRole('list', { name: 'Libraries' }).getByRole('button', { name: 'Films' }).click();
    const grid = page.getByRole('list', { name: 'Films' });
    await grid.waitFor();
    expect(await grid.getByRole('button').count()).toBe(1);
    // Every line the scan line shows, recorded as it changes.
    await page.evaluate(() => {
      const seen: string[] = [];
      (window as unknown as { scanLines: string[] }).scanLines = seen;
      const box = document.querySelector('[aria-label="Library scans"]')!;
      new MutationObserver(() => seen.push(box.textContent ?? '')).observe(box, { childList: true, subtree: true, characterData: true });
    });
    makeClip(ffmpegPath, path.join(server.mediaDir, 'added.mkv'), 3);
    writeFileSync(path.join(server.mediaDir, 'added.nfo'), `<movie><title>${ADDED}</title><mpaa>US:G</mpaa></movie>`);
    await rescan(films);
    await grid.getByRole('button', { name: new RegExp(`^${ADDED}`) }).waitFor({ timeout: 10_000 });
    expect(await grid.getByRole('button').count()).toBe(2);
    const lines = await page.evaluate(() => (window as unknown as { scanLines: string[] }).scanLines);
    expect(lines.join('\n')).toContain('Finished scanning Films.');
  });

  it('signing the browser out from elsewhere sends it to the sign-in form at once, and it never reconnects', async () => {
    const page = context.pages()[0]!;
    const ws = watchSockets(page);
    // A fresh page load, to see its connection's ready message and device.
    await page.reload();
    await page.getByRole('heading', { name: 'Libraries' }).waitFor();
    await expect.poll(() => ready(ws.frames), { timeout: 10_000 }).toBeTruthy();
    const deviceId = ready(ws.frames)!.data.ready!.device_id;
    const revoked = await ownerClient.POST('/api/v1/devices/{device_id}/revoke', { params: { path: { device_id: deviceId } } });
    expect(revoked.response.status).toBeLessThan(300);
    const took = await timeUntil(async () => (await page.getByRole('heading', { name: 'Sign in' }).count()) > 0);
    console.log(`WEB-012: signed out from elsewhere, the form showed after ${took} ms.`);
    expect(await page.getByRole('alert').innerText()).toContain('signed out');
    expect(ws.frames.some((f) => f.includes('"signed_out"'))).toBe(true);
    const tickets = front.seen.filter((s) => s.url === '/api/v1/events/tickets').length;
    await new Promise((resolve) => setTimeout(resolve, 3000));
    expect(front.seen.filter((s) => s.url === '/api/v1/events/tickets').length).toBe(tickets);
    expect(ws.sockets).toHaveLength(1);
  });
});

describe('WEB-012, J10: the kids profile hears nothing of the R film', () => {
  it('a scan adding a G film and an R film: her open Home shows the G film, and no frame, answer or screen mentions the R film', async () => {
    const context = await browser.newContext();
    const page = await context.newPage();
    const ws = watchSockets(page);
    const bodies: Promise<string>[] = [];
    page.on('response', (response) => {
      if (new URL(response.url()).pathname.startsWith('/api/')) bodies.push(response.text().catch(() => ''));
    });
    await signInAs(page, SAM);
    await page.getByRole('button', { name: /^Mia, kids profile/ }).click();
    await page.getByText('Watching as Mia').waitFor();
    const recent = page.getByRole('list', { name: 'Recently added' });
    await recent.getByRole('button', { name: new RegExp(`^${G},`) }).waitFor();
    await expect.poll(() => ready(ws.frames), { timeout: 10_000 }).toBeTruthy();

    makeClip(ffmpegPath, path.join(familyFolder, 'kids2.mkv'), 3);
    writeFileSync(path.join(familyFolder, 'kids2.nfo'), `<movie><title>${G2}</title><mpaa>US:G</mpaa></movie>`);
    makeClip(ffmpegPath, path.join(familyFolder, 'grown.mkv'), 3);
    writeFileSync(path.join(familyFolder, 'grown.nfo'), `<movie><title>${R}</title><mpaa>US:R</mpaa></movie>`);
    await rescan(family);
    await recent.getByRole('button', { name: new RegExp(`^${G2}`) }).waitFor({ timeout: 10_000 });
    // Give any later frame time to arrive before checking.
    await new Promise((resolve) => setTimeout(resolve, 1500));

    const all = await ownerClient.GET('/api/v1/libraries/{library_id}/items', { params: { path: { library_id: family.id } } });
    const rFilm = all.data!.items.find((i) => i.title === R)!;
    const g2Film = all.data!.items.find((i) => i.title === G2)!;
    expect(rFilm).toBeTruthy();
    // She heard of the G film by its ID, and never of the R film.
    expect(ws.frames.some((f) => f.includes(g2Film.id))).toBe(true);
    for (const frame of ws.frames) {
      expect(frame).not.toContain(rFilm.id);
      expect(frame).not.toContain(R);
      // No scan progress either: she can't see background work.
      expect(frame).not.toContain('library.scan_progressed');
    }
    expect(await page.locator('main').innerText()).not.toContain(R);
    expect(await page.getByLabel('Library scans').innerText()).toBe('');
    for (const text of await Promise.all(bodies)) {
      expect(text).not.toContain(R);
      expect(text).not.toContain(rFilm.id);
    }
    await context.close();
  });
});
