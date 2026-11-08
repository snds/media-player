// SRV-048 on the web, in headless Chromium: the health card on the admin overview when Linux refused to watch
// a folder, and when its limit is low. The real server can't be made to report either (it reads the
// system's own limits, and on macOS there are none), so the built app signs in to a stand-in API (the app's
// own fake server), as the scroll test does, which answers `GET /api/v1/admin/health` as the route's types
// say. What the real server says on the machine running the tests is checked in admin-overview.e2e.test.ts.
//
// The stand-in has no event channel, so the card's live update on `server.health_changed` is covered by
// App.health.test.tsx, not here. Needs only Playwright's Chromium:
//   pnpm --filter @web/e2e exec vitest run --config vitest.e2e.config.ts src/server-health.e2e.test.ts
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, type Browser, type BrowserContext, type Page } from 'playwright-core';
import { build } from 'vite';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { components } from '@web/api';
import { cookieServer, discovery, films, json, profile, rails, session } from '../../apps/browser/src/fake-server';
import { startMockFront, type MockFront } from './mock-front';

const here = path.dirname(fileURLToPath(import.meta.url));
const appRoot = path.resolve(here, '../../apps/browser');

type Watching = components['schemas']['FileWatchingHealth'];
const FILE = '/etc/sysctl.d/60-media-server-inotify.conf';
const APPLY = `sudo sysctl -p ${FILE}`;

/** What the real route says for a refused watch in a container (the route's own example, filled in). */
const REFUSED: Watching = {
  status: 'refused',
  summary:
    "Linux refused to watch 1 library folder, because its watch limit was reached. Changes there are found by the full scan every 15 minutes until it's raised.",
  backend: 'inotify',
  max_user_watches: 8_192,
  max_user_instances: 128,
  folders: 9_100,
  watches_needed: 11_375,
  refused_folders: 1,
  refusal: 'watches',
  in_container: true,
  reconcile: { every_secs: 900, covering: true },
  fix: {
    on_host: true,
    file_path: FILE,
    file_lines: ['fs.inotify.max_user_watches = 524288'],
    apply_command: APPLY,
    steps: [
      "This server runs in a container. The limit belongs to the host, the machine that runs Docker, and can't be changed from inside the container. Do these steps on the host.",
      `Create the file ${FILE} with this text: fs.inotify.max_user_watches = 524288`,
      `Apply it now, with no restart, by running: ${APPLY}. The file keeps it after a restart.`,
      "The server sees the new limit within a minute and watches the folders it couldn't. Until then, the full scan finds their changes.",
    ],
  },
};

const LOW: Watching = {
  ...REFUSED,
  status: 'low',
  summary: 'Linux allows 8,192 folder watches, but the libraries need about 11,375, so some folders may not be watched.',
  refused_folders: 0,
  refusal: null,
  in_container: false,
  reconcile: { every_secs: 900, covering: false },
  fix: { ...REFUSED.fix!, on_host: false, steps: REFUSED.fix!.steps.slice(1) },
};

const state: { health: Watching } = { health: REFUSED };
const api = cookieServer({
  'GET /.well-known/server': () => json(200, discovery),
  'GET /api/v1/auth/session': () => json(200, { ...session(), permissions: ['browse_libraries', 'manage_playback', 'manage_server'] }),
  'GET /api/v1/users/usr_1/profiles': () => json(200, { items: [profile()], next_cursor: null }),
  'GET /api/v1/libraries': () => json(200, { items: [films], next_cursor: null }),
  'GET /api/v1/home': () => json(200, rails()),
  'GET /api/v1/admin/playback-sessions': () => json(200, { items: [], next_cursor: null }),
  'GET /api/v1/admin/health': () => json(200, { file_watching: state.health }),
});

let front: MockFront;
let browser: Browser;
let context: BrowserContext;
let page: Page;
let appDir: string;
/** The refused card's leading edge, in pixels, for the low card to be quieter than. */
let urgentEdge = 0;

beforeAll(async () => {
  appDir = mkdtempSync(path.join(tmpdir(), 'mp-health-app-'));
  await build({ root: appRoot, configFile: path.join(appRoot, 'vite.config.ts'), logLevel: 'silent', build: { outDir: appDir, emptyOutDir: true } });
  front = await startMockFront(appDir, (request) => api.fetch(request));
  const executablePath = process.env['E2E_CHROMIUM'];
  browser = await chromium.launch({ headless: true, ...(executablePath ? { executablePath } : {}) });
  context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
  await context.grantPermissions(['clipboard-read', 'clipboard-write'], { origin: front.origin });
  page = await context.newPage();
});

afterAll(async () => {
  await browser?.close();
  await front?.close();
  if (appDir) rmSync(appDir, { recursive: true, force: true });
});

const card = () => page.getByRole('region', { name: 'File watching' });
const tone = () => card().getAttribute('data-tone');

async function openOverview() {
  await page.getByRole('button', { name: 'Server overview' }).click();
  await page.getByRole('heading', { level: 1, name: 'Server overview' }).waitFor();
  await card().getByRole('status').first().filter({ hasNotText: 'Reading' }).waitFor();
}

describe('SRV-048: the health card in a real browser', () => {
  it('a refusal comes first on the overview, prominent, with the steps for the host', async () => {
    await page.goto(`${front.origin}/`);
    await page.getByLabel('Username').fill('owner');
    await page.getByLabel('Password').fill('a passphrase');
    await page.getByRole('button', { name: 'Sign in' }).click();
    await page.getByRole('heading', { name: 'Libraries' }).waitFor();
    await openOverview();
    expect(await tone()).toBe('urgent');
    expect((await page.getByRole('heading', { level: 2 }).allInnerTexts())[0]).toBe('File watching');
    expect(await card().getByRole('status').first().innerText()).toBe(`Needs a fix: some folders aren’t watched. ${REFUSED.summary}`);
    expect(await card().getByRole('heading', { level: 3 }).innerText()).toBe('How to fix it, on the host');
    expect(await card().getByRole('listitem').allInnerTexts()).toEqual(REFUSED.fix!.steps);
    // Drawn louder than a calm card: a thicker leading edge than its other sides.
    const edges = await card().evaluate((el) => {
      const s = getComputedStyle(el);
      return { start: parseFloat(s.borderInlineStartWidth), end: parseFloat(s.borderInlineEndWidth) };
    });
    expect(edges.start).toBeGreaterThan(edges.end);
    urgentEdge = edges.start;
    // Nothing on the page is wider than the window.
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  });

  it('copies the file’s text and the command, pressed by keyboard', async () => {
    const copyFile = card().getByRole('button', { name: "Copy the file's text" });
    await copyFile.focus();
    await page.keyboard.press('Enter');
    await card().getByText('Copied.').first().waitFor();
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe('fs.inotify.max_user_watches = 524288');
    await page.keyboard.press('Tab');
    const copyCommand = card().getByRole('button', { name: 'Copy the command' });
    expect(await copyCommand.evaluate((el) => el === document.activeElement)).toBe(true);
    await page.keyboard.press('Space');
    await page.waitForFunction(async (want) => (await navigator.clipboard.readText()) === want, APPLY);
  });

  it('a low limit is plain, not alarming: an ordinary frame and no alert, with the fix to follow', async () => {
    state.health = LOW;
    await page.getByRole('button', { name: 'Back to Home' }).click();
    await page.getByRole('heading', { name: 'Libraries' }).waitFor();
    await openOverview();
    expect(await tone()).toBe('attention');
    expect(await card().getByRole('status').first().innerText()).toBe(`Worth fixing: the limit is low. ${LOW.summary}`);
    expect(await card().getByRole('alert').count()).toBe(0);
    expect(await card().getByRole('heading', { level: 3 }).innerText()).toBe('How to fix it');
    const edge = await card().evaluate((el) => parseFloat(getComputedStyle(el).borderInlineStartWidth));
    expect(edge).toBeLessThan(urgentEdge);
  });
});
