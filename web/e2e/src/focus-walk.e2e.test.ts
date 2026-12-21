// WEB-016 and WEB-017 in a real browser, where things have places on screen: Norigin's geometry, the rails'
// memory and column, and the walk (plan 03 §5.5) on Home, a library and a film's page. The built app signs
// in to a stand-in API (the app's own fake server), as the scroll test does. No server binary and no
// FFmpeg, only Playwright's Chromium:
//   pnpm --filter @web/e2e exec playwright-core install chromium-headless-shell
//   pnpm --filter @web/e2e exec vitest run --config vitest.e2e.config.ts src/focus-walk.e2e.test.ts
// E2E_CHROMIUM names a Chromium already on this computer.
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, type Browser, type Page } from 'playwright-core';
import { build } from 'vite';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { cookieServer, detail, discovery, films, item, json, profile, rails, session } from '../../apps/browser/src/fake-server';
import { startMockFront, type MockFront } from './mock-front';

const here = path.dirname(fileURLToPath(import.meta.url));
const appRoot = path.resolve(here, '../../apps/browser');

const film = (n: number) => item({ id: `itm_${n}`, title: `Film ${n}`, sort_title: `film ${String(n).padStart(2, '0')}`, year: 1990 + n });
const library = Array.from({ length: 24 }, (_, i) => film(i + 1));
const shows = { ...films, id: 'lib_2', name: 'Shows', content_type: 'shows' as const };

const api = cookieServer({
  'GET /.well-known/server': () => json(200, discovery),
  'GET /api/v1/auth/session': () => json(200, session()),
  'GET /api/v1/users/usr_1/profiles': () => json(200, { items: [profile()], next_cursor: null }),
  'GET /api/v1/libraries': () => json(200, { items: [films, shows], next_cursor: null }),
  'GET /api/v1/home': () => json(200, rails({ next_up: library.slice(0, 6), recently_added: library.slice(6, 14) })),
  'GET /api/v1/libraries/lib_1/items': () => json(200, { items: library, next_cursor: null }),
  'GET /api/v1/items/itm_1': () => json(200, detail(film(1))),
});

let front: MockFront;
let browser: Browser;
let page: Page;
let appDir: string;

beforeAll(async () => {
  appDir = mkdtempSync(path.join(tmpdir(), 'mp-focus-app-'));
  await build({ root: appRoot, configFile: path.join(appRoot, 'vite.config.ts'), logLevel: 'silent', build: { outDir: appDir, emptyOutDir: true } });
  front = await startMockFront(appDir, (request) => api.fetch(request));
  const executablePath = process.env['E2E_CHROMIUM'];
  browser = await chromium.launch({ headless: true, ...(executablePath ? { executablePath } : {}) });
  page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
});

afterAll(async () => {
  await browser?.close();
  await front?.close();
  if (appDir) rmSync(appDir, { recursive: true, force: true });
});

/** What has focus: its name for a screen reader, or its text; "<body>" for nothing. */
const focused = () =>
  page.evaluate(() => {
    const el = document.activeElement;
    if (!el || el === document.body) return '<body>';
    return el.getAttribute('aria-label') ?? el.textContent?.trim() ?? el.tagName;
  });

/** Presses `key` and lets the engine's moves (Norigin's are promises) and the guard's look finish. */
async function press(key: string) {
  await page.keyboard.press(key);
  await page.evaluate(() => new Promise((r) => setTimeout(r, 30)));
}

/** In the page: marks every element that can take focus now, and says how many. */
const mark = () =>
  page.evaluate(() => {
    const all = [...document.querySelectorAll<HTMLElement>('a[href], button, input, select, textarea, summary, [tabindex]')].filter(
      (el) => !el.matches(':disabled') && el.getClientRects().length > 0 && !el.closest('[inert], [aria-hidden="true"]'),
    );
    all.forEach((el, i) => el.setAttribute('data-walk', String(i)));
    return all.length;
  });

/** The walk: from each marked element, each arrow; returns every press that left focus on nothing. */
async function walk(): Promise<{ elements: number; lost: string[] }> {
  const elements = await mark();
  const lost: string[] = [];
  for (let i = 0; i < elements; i++) {
    for (const key of ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight']) {
      const from = await page.evaluate((i) => {
        const el = document.querySelector<HTMLElement>(`[data-walk="${i}"]`);
        el?.focus();
        return el && document.activeElement === el ? (el.getAttribute('aria-label') ?? el.textContent?.trim() ?? el.tagName) : undefined;
      }, i);
      if (from === undefined) break;
      await press(key);
      const now = await focused();
      if (now === '<body>') lost.push(`${key} from ${from}`);
    }
  }
  return { elements, lost };
}

describe('WEB-016 and WEB-017 in headless Chromium', () => {
  it('Home: Down keeps the column the first time, Up comes back to the card last used, and real DOM focus moves', async () => {
    await page.goto(front.origin);
    await page.getByLabel('Username').fill('owner');
    await page.getByLabel('Password').fill('a passphrase');
    await page.getByRole('button', { name: 'Sign in' }).click();
    await page.getByRole('list', { name: 'Recently added' }).waitFor();

    await page.getByRole('list', { name: 'Libraries' }).getByRole('button', { name: 'Films' }).focus();
    await press('ArrowDown');
    expect(await focused()).toMatch(/^Film 1,/);
    for (let i = 0; i < 3; i++) await press('ArrowRight');
    expect(await focused()).toMatch(/^Film 4,/);
    // Into Recently added for the first time: the card under Film 4, the fourth, not the first.
    await press('ArrowDown');
    expect(await focused()).toMatch(/^Film 10,/);
    await press('ArrowRight');
    // Back up: Next up remembers Film 4.
    await press('ArrowUp');
    expect(await focused()).toMatch(/^Film 4,/);
    await press('ArrowDown');
    expect(await focused()).toMatch(/^Film 11,/);
    // It's the real DOM focus a screen reader follows (A10), not a highlight.
    expect(await page.evaluate(() => document.activeElement?.tagName)).toBe('BUTTON');
  });

  it('Home: the walk never leaves focus on nothing', async () => {
    const { elements, lost } = await walk();
    expect(lost).toEqual([]);
    expect(elements).toBeGreaterThanOrEqual(10);
  });

  it('A library: the grid moves by its real columns, and Up from its top line reaches the A–Z jump', async () => {
    await page.getByRole('list', { name: 'Libraries' }).getByRole('button', { name: 'Films' }).click();
    const grid = page.getByRole('list', { name: 'Films' });
    await grid.waitFor();
    const columns = await page.evaluate(() => {
      const tops = [...document.querySelectorAll<HTMLElement>('.app__vgrid li')].map((li) => li.offsetTop);
      return tops.filter((t) => t === Math.min(...tops)).length;
    });
    expect(columns).toBeGreaterThan(1);
    await grid.getByRole('button', { name: /^Film 1,/ }).focus();
    await press('ArrowDown');
    expect(await focused()).toMatch(new RegExp(`^Film ${1 + columns},`));
    await press('ArrowUp');
    await press('ArrowUp');
    expect(await page.evaluate(() => !!document.activeElement?.closest('nav[aria-label="Jump to letter"]'))).toBe(true);
    const { elements, lost } = await walk();
    expect(lost).toEqual([]);
    expect(elements).toBeGreaterThanOrEqual(5);
  });

  it("A film's page: the walk never leaves focus on nothing", async () => {
    await page.getByRole('list', { name: 'Films' }).getByRole('button', { name: /^Film 1,/ }).click();
    await page.getByRole('heading', { level: 1, name: 'Film 1' }).waitFor();
    const { elements, lost } = await walk();
    expect(lost).toEqual([]);
    expect(elements).toBeGreaterThanOrEqual(3);
  });
});
