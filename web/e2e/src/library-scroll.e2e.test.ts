// WEB-033's acceptance, "10k-item library scrolls at 60 fps (virtualised)", measured in headless Chromium.
// The built app signs in to a stand-in API (the app's own fake server) that holds one library of 10,000
// synthetic titles, served 200 a page with cursors as the real items route serves them. No server binary
// and no FFmpeg are needed, only Playwright's Chromium:
//   pnpm --filter @web/e2e exec playwright-core install chromium-headless-shell
//   pnpm --filter @web/e2e run test:scroll
// E2E_CHROMIUM names a Chromium already on this computer. The numbers are printed, labelled with the
// machine they ran on.
//
// Pass thresholds, from "60 fps": while the grid scrolls end to end, no task blocks the page for 50 ms or
// more (a "long task"), the median frame is no longer than a 60 Hz frame (16.7 ms, with 1 ms for timer
// jitter), and at most 5% of frames take longer than 25 ms (one or more 60 Hz frames missed). The page
// never holds more cards than a screenful and the overscan, so the cost of a frame doesn't grow with the
// library.
import { mkdtempSync, rmSync } from 'node:fs';
import { cpus, tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, type Browser, type Page } from 'playwright-core';
import { build } from 'vite';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { components } from '@web/api';
import { cookieServer, discovery, films, item, json, profile, rails, session } from '../../apps/browser/src/fake-server';
import { startMockFront, type MockFront } from './mock-front';

type Item = components['schemas']['Item'];

const here = path.dirname(fileURLToPath(import.meta.url));
const appRoot = path.resolve(here, '../../apps/browser');

const TOTAL = 10_000;
/** The page the stand-in holds back until the test has looked at the grid: the tenth. */
const HOLD_FROM = 1800;

const ADJECTIVES = ['Amber', 'Brave', 'Copper', 'Distant', 'Early', 'Frozen', 'Golden', 'Hidden', 'Idle', 'Jade', 'Kind', 'Lunar', 'Molten', 'Narrow', 'Open', 'Pale', 'Quiet', 'Rapid', 'Silent', 'Tidal', 'Upper', 'Velvet', 'Woven', 'Young', 'Zealous'];
const NOUNS = ['Harbour', 'Lantern', 'Meadow', 'Orchard', 'Signal', 'Valley', 'Window', 'Bridge', 'Canyon', 'Garden'];

/**
 * 10,000 made-up titles. Most are "Adjective Noun n"; every 50th starts with a digit, every 97th with an
 * accented letter, and every 11th has "The" in front, which its sort title drops. Every 7th is a show.
 */
function makeLibrary(): Item[] {
  return Array.from({ length: TOTAL }, (_, i) => {
    const words = `${ADJECTIVES[i % ADJECTIVES.length]} ${NOUNS[Math.floor(i / ADJECTIVES.length) % NOUNS.length]} ${i + 1}`;
    const base = i % 50 === 0 ? `${(i % 9) + 1} ${words}` : i % 97 === 0 ? `Été ${words}` : words;
    const title = i % 11 === 0 ? `The ${base}` : base;
    return item({
      id: `itm_${String(i).padStart(5, '0')}`,
      kind: i % 7 === 0 ? 'show' : 'movie',
      title,
      sort_title: base.toLowerCase(),
      year: 1950 + (i % 75),
      created_at: new Date(Date.UTC(2026, 0, 1) + i * 60_000).toISOString(),
    });
  });
}

const library = makeLibrary();
const pages: number[] = [];
let releaseHeld!: () => void;
const held = new Promise<void>((resolve) => (releaseHeld = resolve));

const api = cookieServer({
  'GET /.well-known/server': () => json(200, discovery),
  'GET /api/v1/auth/session': () => json(200, session()),
  'GET /api/v1/users/usr_1/profiles': () => json(200, { items: [profile()], next_cursor: null }),
  'GET /api/v1/libraries': () => json(200, { items: [films], next_cursor: null }),
  'GET /api/v1/home': () => json(200, rails()),
  'GET /api/v1/libraries/lib_1/items': async (request) => {
    const url = new URL(request.url);
    // As the real route: 50 by default, at most 200, and the cursor from the last page.
    const limit = Math.min(200, Number(url.searchParams.get('limit') ?? 50));
    const from = Number(url.searchParams.get('cursor') ?? 0);
    pages.push(from);
    if (from === HOLD_FROM) await held;
    const next = from + limit < TOTAL ? String(from + limit) : null;
    return json(200, { items: library.slice(from, from + limit), next_cursor: next });
  },
});

let front: MockFront;
let browser: Browser;
let page: Page;
let appDir: string;

beforeAll(async () => {
  appDir = mkdtempSync(path.join(tmpdir(), 'mp-scroll-app-'));
  await build({ root: appRoot, configFile: path.join(appRoot, 'vite.config.ts'), logLevel: 'silent', build: { outDir: appDir, emptyOutDir: true } });
  front = await startMockFront(appDir, (request) => api.fetch(request));
  const executablePath = process.env['E2E_CHROMIUM'];
  browser = await chromium.launch({ headless: true, ...(executablePath ? { executablePath } : {}) });
  page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
});

afterAll(async () => {
  await browser?.close();
  await front?.close();
  if (appDir) rmSync(appDir, { recursive: true, force: true });
});

const grid = () => page.getByRole('list', { name: 'Films' });
const focusedLabel = () => page.evaluate(() => document.activeElement?.getAttribute('aria-label') ?? '');
/** The position a card's label ends with: "…, 37 of 10000" gives 37. */
const placeOf = (label: string) => Number(/, (\d+) of \d+( so far)?$/.exec(label)?.[1]);
/** How many cards sit on the first row, as laid out, with the grid scrolled to the top. */
const columnsAtTop = () =>
  page.evaluate(() => {
    const tops = [...document.querySelectorAll<HTMLElement>('.app__vgrid li')].map((li) => li.offsetTop).sort((a, b) => a - b);
    return tops.filter((t) => t === tops[0]).length;
  });
/** Cards across at the first window size, for the narrower window to compare with. */
let wideColumns = 0;

interface Measured {
  frames: number;
  medianMs: number;
  p95Ms: number;
  slowFrames: number;
  longTasks: number[];
  maxCards: number;
  columns: number;
  rowHeight: number;
  viewport: number;
  scrolledPx: number;
  seconds: number;
}

/** Scrolls the grid from top to bottom in `steps` frames, one step a frame, and measures. */
function scrollEndToEnd(steps: number): Promise<Measured> {
  return page.evaluate(async (steps) => {
    const box = document.querySelector<HTMLElement>('.app__vgrid-scroll')!;
    const list = box.querySelector('ul')!;
    box.scrollTop = 0;
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    // The layout at the top: cards on the first row share its top; the next row's top is a row down.
    const tops = [...list.querySelectorAll('li')].map((li) => li.offsetTop).sort((a, b) => a - b);
    const columns = tops.filter((t) => t === tops[0]).length;
    const rowHeight = (tops.find((t) => t > tops[0]!) ?? 0) - tops[0]!;
    const longTasks: number[] = [];
    const observer = new PerformanceObserver((entries) => longTasks.push(...entries.getEntries().map((e) => e.duration)));
    observer.observe({ type: 'longtask', buffered: false });
    const end = box.scrollHeight - box.clientHeight;
    const step = end / steps;
    const intervals: number[] = [];
    let maxCards = 0;
    const started = performance.now();
    await new Promise<void>((resolve) => {
      let last = 0;
      const frame = (t: number) => {
        if (last) intervals.push(t - last);
        last = t;
        maxCards = Math.max(maxCards, list.childElementCount);
        if (box.scrollTop >= end - 1) return resolve();
        box.scrollTop = Math.min(end, box.scrollTop + step);
        requestAnimationFrame(frame);
      };
      requestAnimationFrame(frame);
    });
    const seconds = (performance.now() - started) / 1000;
    // Let the observer hear about anything still running.
    await new Promise((r) => setTimeout(r, 100));
    observer.disconnect();
    const sorted = [...intervals].sort((a, b) => a - b);
    const at = (q: number) => sorted[Math.min(sorted.length - 1, Math.floor(q * sorted.length))]!;
    return {
      frames: intervals.length,
      medianMs: at(0.5),
      p95Ms: at(0.95),
      slowFrames: intervals.filter((d) => d > 25).length,
      longTasks,
      maxCards,
      columns,
      rowHeight,
      viewport: box.clientHeight,
      scrolledPx: end,
      seconds,
    };
  }, steps);
}

const report = (label: string, m: Measured) =>
  console.log(
    `[WEB-033 scroll] ${label} on ${cpus()[0]?.model ?? 'unknown CPU'} (${process.platform}), headless Chromium: ` +
      `${m.frames} frames over ${m.scrolledPx.toFixed(0)} px in ${m.seconds.toFixed(2)} s; median ${m.medianMs.toFixed(1)} ms, p95 ${m.p95Ms.toFixed(1)} ms, ` +
      `${m.slowFrames} over 25 ms (${((100 * m.slowFrames) / m.frames).toFixed(1)}%); long tasks: ${m.longTasks.length ? m.longTasks.map((d) => d.toFixed(0)).join(', ') + ' ms' : 'none'}; ` +
      `most cards in the page at once: ${m.maxCards} (${m.columns} across, rows ${m.rowHeight} px, screen ${m.viewport} px)`,
  );

describe('WEB-033: a library of 10,000 titles', () => {
  it('signs in and shows the grid from the first pages, before the rest has arrived', async () => {
    await page.goto(front.origin);
    await page.getByLabel('Username').fill('owner');
    await page.getByLabel('Password').fill('a passphrase');
    await page.getByRole('button', { name: 'Sign in' }).click();
    await page.getByRole('button', { name: 'Films' }).click();
    await grid().waitFor();
    // The tenth page is held back: the grid already shows the 1,800 titles before it.
    await page.getByText('Loading the library: 1,800 titles so far.').waitFor();
    expect(pages).toEqual(Array.from({ length: 10 }, (_, i) => i * 200));
    expect(await grid().getAttribute('aria-busy')).toBe('true');
    expect(await grid().getByRole('button').first().getAttribute('aria-label')).toMatch(/, 1 of 1800 so far$/);
    releaseHeld();
    await page.getByText(/^Loading the library/).waitFor({ state: 'detached', timeout: 60_000 });
    expect(pages).toHaveLength(TOTAL / 200);
    expect(await grid().getAttribute('aria-busy')).toBeNull();
    expect(await grid().getByRole('button').first().getAttribute('aria-label')).toMatch(/, 1 of 10000$/);
  });

  it('keeps only a window of cards in the page, however long the library', async () => {
    const counts = await page.evaluate(() => ({
      cards: document.querySelectorAll('.app__vgrid li').length,
      elements: document.querySelectorAll('*').length,
    }));
    console.log(`[WEB-033 scroll] at rest: ${counts.cards} cards and ${counts.elements} elements in the page, for ${TOTAL} titles`);
    expect(counts.cards).toBeLessThan(150);
    expect(counts.elements).toBeLessThan(1000);
  });

  it('scrolls end to end at 60 fps, with no long tasks, and never more than a window of cards', async () => {
    // Let the save to the cache, which follows the last page, finish first.
    await page.waitForTimeout(500);
    const m = await scrollEndToEnd(600);
    report('10,000 titles, 600 steps', m);
    const bound = (Math.ceil(m.viewport / m.rowHeight) + 1 + 2 * 3) * m.columns + 1;
    expect(m.columns).toBeGreaterThanOrEqual(2);
    expect(m.maxCards).toBeLessThanOrEqual(bound);
    expect(m.longTasks).toEqual([]);
    expect(m.medianMs).toBeLessThanOrEqual(17.7);
    expect(m.slowFrames / m.frames).toBeLessThanOrEqual(0.05);
  });

  it('measures the same scroll with the processor slowed four times, as on a cheap TV (reported, not judged)', async () => {
    const cdp = await page.context().newCDPSession(page);
    await cdp.send('Emulation.setCPUThrottlingRate', { rate: 4 });
    try {
      report('10,000 titles, 600 steps, processor slowed 4×', await scrollEndToEnd(600));
    } finally {
      await cdp.send('Emulation.setCPUThrottlingRate', { rate: 1 });
      await cdp.detach();
    }
  });

  it('the A–Z jump scrolls to and focuses the first title under a letter, however far down', async () => {
    const box = page.locator('.app__vgrid-scroll');
    await box.evaluate((el) => (el.scrollTop = 0));
    await page.getByRole('button', { name: 'Jump to W' }).click();
    const label = await focusedLabel();
    // "Woven …" sorts after all the V titles: well past the halfway mark.
    expect(label).toMatch(/^(The )?Woven /);
    expect(placeOf(label)).toBeGreaterThan(TOTAL * 0.8);
    expect(await box.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
    await page.getByRole('button', { name: 'Jump to numbers and symbols' }).click();
    expect(placeOf(await focusedLabel())).toBe(1);
    expect(await box.evaluate((el) => el.scrollTop)).toBe(0);
  });

  it('keyboard: End reaches the last title, Up and Down move a row, Page Down a screenful, Home the first', async () => {
    await page.getByRole('button', { name: 'Jump to numbers and symbols' }).click();
    const columns = await columnsAtTop();
    wideColumns = columns;
    await page.keyboard.press('ArrowDown');
    expect(placeOf(await focusedLabel())).toBe(1 + columns);
    await page.keyboard.press('PageDown');
    expect(placeOf(await focusedLabel())).toBeGreaterThan(1 + 2 * columns);
    await page.keyboard.press('End');
    expect(await focusedLabel()).toMatch(/, 10000 of 10000$/);
    await page.keyboard.press('ArrowUp');
    expect(placeOf(await focusedLabel())).toBe(TOTAL - columns);
    await page.keyboard.press('Home');
    expect(placeOf(await focusedLabel())).toBe(1);
  });

  it('keeps focus on its card when the wheel scrolls far away, and the next arrow brings it back into view', async () => {
    const box = page.locator('.app__vgrid-scroll');
    await page.getByRole('button', { name: 'Jump to numbers and symbols' }).click();
    await box.hover();
    for (let i = 0; i < 10; i++) await page.mouse.wheel(0, 4000);
    await page.waitForTimeout(200);
    expect(await box.evaluate((el) => el.scrollTop)).toBeGreaterThan(10_000);
    expect(placeOf(await focusedLabel())).toBe(1);
    await page.keyboard.press('ArrowRight');
    expect(placeOf(await focusedLabel())).toBe(2);
    expect(await box.evaluate((el) => el.scrollTop)).toBe(0);
  });

  it('fits fewer cards across in a narrower window, and rows still move by what fits', async () => {
    await page.setViewportSize({ width: 560, height: 800 });
    await page.waitForTimeout(200);
    await page.getByRole('button', { name: 'Jump to numbers and symbols' }).click();
    const columns = await columnsAtTop();
    console.log(`[WEB-033 scroll] ${wideColumns} cards across at 1280 px wide, ${columns} at 560 px`);
    expect(columns).toBeGreaterThanOrEqual(1);
    expect(columns).toBeLessThan(wideColumns);
    await page.keyboard.press('ArrowDown');
    expect(placeOf(await focusedLabel())).toBe(1 + columns);
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth);
    expect(overflow).toBe(false);
  });
});
