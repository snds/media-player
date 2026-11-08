// WEB-035, end to end: search from the account bar against the real server (SRV-046), in headless
// Chromium. Its own server, and a synthetic library of 300 files: one short test pattern made by FFmpeg,
// copied under made-up names (never real film names), as 240 films and 6 shows of 2 seasons of 5 episodes.
// It checks the grouped results with their counts, "Show all", a typo, the keyboard, opening a result, and
// it measures the time to first results (J14's target: 150 ms or less on a LAN).
//
// Needs what browse-to-play.e2e.test.ts needs: the server binary, the LGPL FFmpeg and Playwright's Chromium.
//   pnpm --filter @web/e2e exec vitest run --config vitest.e2e.config.ts src/search.e2e.test.ts
import { spawnSync } from 'node:child_process';
import { appendFileSync, copyFileSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { chromium, type Browser, type Page } from 'playwright-core';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { ApiClient, components } from '@web/api';
import { startFront, type Front } from './front';
import { buildApp, claim, ffmpegTools, OWNER, serverBinary, startServer, type RunningServer } from './server';

/** The word 60 films, one show and 10 episodes share. Made up. */
const SHARED = 'Velquor';
/** Films with the shared word: more than the first page of 50, so the group says "more than 50". */
const SHARED_FILMS = 60;
const FILMS = 240;
/** J14's target for the first results, in milliseconds. */
const TARGET_MS = 150;

const SYLLABLES = ['zor', 'vak', 'plin', 'teth', 'mur', 'quo', 'lix', 'dran', 'fel', 'nob', 'kar', 'rin', 'tov', 'sel', 'gry', 'bex'];

/** A made-up word for `n`: two or three syllables, capitalised. Different `n`s give different words. */
function word(n: number): string {
  const a = SYLLABLES[n % 16]!;
  const b = SYLLABLES[Math.floor(n / 16) % 16]!;
  const c = n >= 256 ? SYLLABLES[Math.floor(n / 256) % 16]! : '';
  const w = a + b + c;
  return w.charAt(0).toUpperCase() + w.slice(1);
}

/** The films' titles: the first 60 start with the shared word, the rest are two made-up words. */
const filmTitle = (i: number) => (i < SHARED_FILMS ? `${SHARED} ${word(i + 300)}` : `${word(i)} ${word(i + 40)}`);
/** The shows: the first is named with the shared word; the second's episodes are. */
const SHOWS: [string, ...string[]] = [`${SHARED} Tides`, `${word(7)} Fields`, `${word(9)} Lantern`, `${word(11)} Orchard`, `${word(13)} Quarry`, `${word(15)} Meadow`];

let server: RunningServer;
let front: Front;
let browser: Browser;
let appDir: string;
let owner: ApiClient;
const timings: { what: string; ms: number }[] = [];

/** Three seconds of FFmpeg's test pattern and a tone. Each copy gets bytes of its own, so none share a fingerprint. */
function makeLibrary(ffmpeg: string, root: string): { films: string; shows: string } {
  mkdirSync(root, { recursive: true });
  const clip = path.join(root, 'pattern.mkv');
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
  let n = 0;
  const copy = (file: string) => {
    mkdirSync(path.dirname(file), { recursive: true });
    copyFileSync(clip, file);
    appendFileSync(file, `e2e-search-${n++}`);
  };
  const films = path.join(root, 'films');
  for (let i = 0; i < FILMS; i++) copy(path.join(films, `${filmTitle(i)} (${1990 + (i % 30)}).mkv`));
  const shows = path.join(root, 'shows');
  SHOWS.forEach((show, s) => {
    for (let season = 1; season <= 2; season++) {
      for (let e = 1; e <= 5; e++) {
        const title = s === 1 ? `The ${SHARED} Signal ${word(season * 10 + e)}` : word(s * 100 + season * 10 + e);
        copy(path.join(shows, show, `Season ${season}`, `${show} - S0${season}E0${e} - ${title}.mkv`));
      }
    }
  });
  rmSync(clip);
  return { films, shows };
}

type ContentType = components['schemas']['LibraryContentType'];

/** Creates a library of one type on a folder, asks for a scan, and waits for that scan to finish. */
async function addTyped(client: ApiClient, name: string, folder: string, contentType: ContentType): Promise<void> {
  const created = await client.POST('/api/v1/libraries', { body: { name, folders: [folder], content_type: contentType } });
  if (!created.data) throw new Error(`Could not create ${name}: ${JSON.stringify(created.error)}`);
  const scan = await client.POST('/api/v1/libraries/{library_id}/scan', { params: { path: { library_id: created.data.id } } });
  if (!scan.data) throw new Error(`Could not scan ${name}: ${JSON.stringify(scan.error)}`);
  const deadline = Date.now() + 120_000;
  for (;;) {
    const job = await client.GET('/api/v1/jobs/{job_id}', { params: { path: { job_id: scan.data.id } } });
    const state = job.data?.state;
    if (state === 'succeeded') return;
    if (state === 'failed' || state === 'unknown' || Date.now() > deadline) {
      throw new Error(`The scan of ${name} ended ${state ?? 'unread'}: ${JSON.stringify(job.data ?? job.error)}`);
    }
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
}

beforeAll(async () => {
  const bin = serverBinary();
  const { ffmpeg, ffprobe } = ffmpegTools();
  appDir = await buildApp('mp-e2e-search-');
  server = await startServer(bin, ffprobe, appDir);
  try {
    owner = (await claim(server)).client;
    const { films, shows } = makeLibrary(ffmpeg, path.join(path.dirname(server.mediaDir), 'search'));
    await addTyped(owner, 'Synthetic films', films, 'movies');
    await addTyped(owner, 'Synthetic shows', shows, 'shows');
    front = await startFront(server.origin);
    const executablePath = process.env['E2E_CHROMIUM'];
    browser = await chromium.launch({ headless: true, ...(executablePath ? { executablePath } : {}) });
  } catch (error) {
    console.error(server.logs());
    throw error;
  }
}, 300_000);

afterAll(async () => {
  if (timings.length) console.info(`WEB-035 search timings (ms): ${JSON.stringify(timings)}`);
  if (process.env['E2E_SERVER_LOG'] && server) writeFileSync(process.env['E2E_SERVER_LOG'], server.logs());
  await browser?.close();
  await front?.close();
  await server?.stop();
  if (appDir) rmSync(appDir, { recursive: true, force: true });
});

async function signedIn(): Promise<Page> {
  const page = await (await browser.newContext()).newPage();
  await page.goto(`${front.origin}/`);
  await page.getByLabel('Username').fill(OWNER.username);
  await page.getByLabel('Password').fill(OWNER.password);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await page.getByRole('heading', { name: 'Libraries' }).waitFor();
  await page.getByRole('combobox', { name: 'Search' }).waitFor();
  return page;
}

/**
 * Starts a clock in the page at the next change to the field, and stops it at the first frame after a
 * result whose name contains `expected` is on screen. Await the returned function after typing.
 */
async function startClock(page: Page, expected: string): Promise<() => Promise<number>> {
  await page.evaluate((expected) => {
    const w = window as unknown as { searchClock?: Promise<number> };
    w.searchClock = new Promise<number>((resolve, reject) => {
      const box = document.querySelector<HTMLInputElement>('[role="combobox"]')!;
      let typedAt = 0;
      // Every change: the clock runs from the last one, as when typing goes on.
      box.addEventListener('input', () => (typedAt = performance.now()), { capture: true });
      const landed = () => {
        const panel = document.querySelector<HTMLElement>('.app__search-panel');
        if (!panel || panel.hidden) return false;
        const list = document.getElementById('search-results');
        if (list?.getAttribute('aria-busy') === 'true') return false;
        return [...document.querySelectorAll('#search-results [role="option"]')].some((o) => (o.getAttribute('aria-label') ?? '').includes(expected));
      };
      const observer = new MutationObserver(() => {
        if (!typedAt || !landed()) return;
        observer.disconnect();
        requestAnimationFrame(() => resolve(performance.now() - typedAt));
      });
      observer.observe(document.body, { subtree: true, childList: true, attributes: true, characterData: true });
      setTimeout(() => {
        observer.disconnect();
        reject(new Error(`No result naming "${expected}" within 5 s`));
      }, 5_000);
    });
  }, expected);
  return () => page.evaluate(() => (window as unknown as { searchClock: Promise<number> }).searchClock);
}

const median = (xs: number[]) => {
  const s = [...xs].sort((a, b) => a - b);
  return s.length % 2 ? s[(s.length - 1) / 2]! : (s[s.length / 2 - 1]! + s[s.length / 2]!) / 2;
};

describe('WEB-035: search with grouped results, against the real server', () => {
  it('groups films, shows and episodes with their counts, shows a group in full, and opens a result', async () => {
    const page = await signedIn();
    const box = page.getByRole('combobox', { name: 'Search' });
    const fromSearch = front.seen.length;
    await box.fill(SHARED.toLowerCase());
    const list = page.getByRole('listbox', { name: 'Search results' });
    await list.getByRole('group', { name: 'Films, more than 50 results' }).waitFor();
    await list.getByRole('group', { name: 'Shows, 1 result' }).waitFor();
    await list.getByRole('group', { name: 'Episodes, 10 results' }).waitFor();
    // The polite line a screen reader hears, and the same words drawn at the top of the results.
    await expect.poll(() => page.locator('#search-said').textContent()).toBe('Films, more than 50 results. Shows, 1 result. Episodes, 10 results.');
    expect(await page.locator('.app__search-said').innerText()).toBe('Films, more than 50 results. Shows, 1 result. Episodes, 10 results.');
    // Nothing but the server's answer: every request went to the search route as typed.
    expect(front.seen.slice(fromSearch).filter((s) => s.url.startsWith('/api/v1/search')).map((s) => s.status)).toEqual([200]);

    // Show all: the films' second page comes from the server, by its cursor.
    await list.getByRole('option', { name: 'Show all films' }).click();
    const allFilms = list.getByRole('group', { name: `Films, ${SHARED_FILMS} results` });
    await allFilms.waitFor();
    expect(await allFilms.getByRole('option').count()).toBe(SHARED_FILMS + 1);
    expect(front.seen.some((s) => s.url.startsWith(`/api/v1/search?q=${SHARED.toLowerCase()}&kind=movie&cursor=`))).toBe(true);
    await list.getByRole('option', { name: 'Back to all results' }).click();
    await list.getByRole('group', { name: 'Shows, 1 result' }).waitFor();

    // The keyboard alone: down to the show (after five films and Show all), and Enter opens its page.
    await box.focus();
    for (let i = 0; i < 7; i++) await box.press('ArrowDown');
    const active = await box.getAttribute('aria-activedescendant');
    expect(await page.locator(`[id="${active}"]`).getAttribute('aria-label')).toBe(`${SHOWS[0]}, show`);
    await box.press('Enter');
    await page.getByRole('heading', { name: SHOWS[0], exact: true }).waitFor();
    await page.getByRole('heading', { name: 'Seasons' }).waitFor();
    await page.context().close();
  });

  it('forgives a typo, and says plainly when nothing matches', async () => {
    const page = await signedIn();
    const box = page.getByRole('combobox', { name: 'Search' });
    // Two letters swapped.
    await box.fill('velqour');
    await page.getByRole('group', { name: 'Films, more than 50 results' }).waitFor();
    await box.press('Escape');
    expect(await box.inputValue()).toBe('');
    await box.fill('qqqqzzzz');
    await page.locator('.app__search-said').getByText('Nothing called "qqqqzzzz" in your library.').waitFor();
    expect(await page.locator('#search-said').textContent()).toBe('Nothing called "qqqqzzzz" in your library.');
    await page.context().close();
  });

  it(`"/" moves to the field, and the first results arrive within ${TARGET_MS} ms`, async () => {
    const page = await signedIn();
    const box = page.getByRole('combobox', { name: 'Search' });
    await page.locator('body').click();
    await page.keyboard.press('/');
    expect(await box.evaluate((el) => el === document.activeElement)).toBe(true);
    expect(await box.inputValue()).toBe('');

    // Warm up once, as a person's first search after the page has loaded.
    let stop = await startClock(page, `${SHARED} `);
    await box.fill(SHARED);
    await stop();

    // A fresh search each time: a film's own second word, typed into an empty field after a pause.
    const first: number[] = [];
    for (let i = SHARED_FILMS; i < SHARED_FILMS + 15; i++) {
      await box.press('Escape');
      await page.waitForTimeout(200);
      const target = filmTitle(i).split(' ')[0]!;
      stop = await startClock(page, target);
      await box.fill(target.toLowerCase());
      first.push(await stop());
    }

    // Typed a letter at a time, quickly: results for the whole word, timed from the last letter. This one
    // waits for the 120 ms pause, by design.
    const typed: number[] = [];
    for (const i of [SHARED_FILMS + 20, SHARED_FILMS + 21, SHARED_FILMS + 22]) {
      await box.press('Escape');
      await page.waitForTimeout(200);
      const target = filmTitle(i).split(' ')[0]!;
      stop = await startClock(page, target);
      await box.pressSequentially(target.toLowerCase(), { delay: 40 });
      typed.push(await stop());
    }

    timings.push({ what: 'first results, median', ms: Math.round(median(first)) });
    timings.push({ what: 'first results, slowest of 15', ms: Math.round(Math.max(...first)) });
    timings.push({ what: 'typed a letter at a time, from the last letter, median', ms: Math.round(median(typed)) });
    expect(median(first)).toBeLessThanOrEqual(TARGET_MS);
    await page.context().close();
  });
});
