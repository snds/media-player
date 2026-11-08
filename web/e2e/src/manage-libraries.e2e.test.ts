// WEB-072, end to end: Manage libraries against the real server in headless Chromium. The owner adds a
// library from it, sees it listed with its folder and what the server found there, puts one more file in
// the folder, presses Scan now, watches that library's own scan line, and sees the new file's item on Home
// with no reload. Its own server and a synthetic folder of short test patterns made by FFmpeg, with made-up
// titles. No real films. Renaming and removing a library aren't tested: the server has no route for them yet.
//
// Needs what browse-to-play.e2e.test.ts needs: the server binary, the LGPL FFmpeg and Playwright's Chromium.
//   pnpm --filter @web/e2e exec vitest run --config vitest.e2e.config.ts src/manage-libraries.e2e.test.ts
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { chromium, type Browser } from 'playwright-core';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { startFront, type Front } from './front';
import { buildApp, claim, ffmpegTools, makeClip, OWNER, serverBinary, startServer, type RunningServer } from './server';

const FIRST = ['E2E Managed Film One', 'E2E Managed Film Two'];
const LATER = 'E2E Managed Film Later';
const NAME = 'Managed films';

let server: RunningServer;
let front: Front;
let browser: Browser;
let appDir: string;
let folder: string;
let ffmpeg: string;

const addClip = (n: number, title: string) => {
  makeClip(ffmpeg, path.join(folder, `managed-${n}.mkv`), 2);
  writeFileSync(path.join(folder, `managed-${n}.nfo`), `<movie><title>${title}</title><year>2002</year></movie>`);
};

beforeAll(async () => {
  const bin = serverBinary();
  const tools = ffmpegTools();
  ffmpeg = tools.ffmpeg;
  appDir = await buildApp('mp-e2e-manage-libraries-');
  server = await startServer(bin, tools.ffprobe, appDir);
  try {
    await claim(server);
    folder = path.join(path.dirname(server.mediaDir), 'managed');
    mkdirSync(folder, { recursive: true });
    FIRST.forEach((title, n) => addClip(n, title));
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

describe('WEB-072: Manage libraries', () => {
  it('adds a library from it, lists it, scans it on Scan now with a live line, and Home gets the new item', async () => {
    const page = await (await browser.newContext()).newPage();
    await page.goto(`${front.origin}/`);
    await page.getByLabel('Username').fill(OWNER.username);
    await page.getByLabel('Password').fill(OWNER.password);
    await page.getByRole('button', { name: 'Sign in' }).click();
    await page.getByRole('heading', { name: 'Libraries' }).waitFor();

    // Add a library, from Manage libraries.
    await page.getByRole('button', { name: 'Manage libraries' }).click();
    await page.getByRole('heading', { level: 1, name: 'Manage libraries' }).waitFor();
    await page.getByRole('button', { name: 'Add a library' }).click();
    await page.getByLabel('Name').fill(NAME);
    await page.getByLabel('Folder on the server').fill(folder);
    await page.getByRole('button', { name: 'Add library' }).click();
    const recent = page.getByRole('list', { name: 'Recently added' });
    await expect.poll(() => recent.getByRole('button', { name: /^E2E Managed Film (One|Two)/ }).count(), { timeout: 30_000 }).toBe(FIRST.length);

    // Listed, with its folder and what the server found in it.
    await page.getByRole('button', { name: 'Manage libraries' }).click();
    const card = page.getByRole('list', { name: 'Your libraries' }).getByRole('listitem', { name: NAME });
    await card.waitFor();
    const text = await card.innerText();
    expect(text).toContain(folder);
    expect(text).toMatch(/Looks like films \(\d+% sure\)\./);

    // One more file, then Scan now.
    addClip(2, LATER);
    const scan = page.getByRole('button', { name: `Scan ${NAME} now` });
    await scan.click();
    await page.getByRole('status').filter({ hasText: `Scanning ${NAME} now. Progress shows under it.` }).waitFor();
    // That library's own line, polite, tied to its button, from the event channel.
    const lineId = (await scan.getAttribute('aria-describedby'))!.split(' ')[0]!;
    const line = page.locator(`#${lineId}`);
    expect(await line.getAttribute('aria-live')).toBe('polite');
    await expect.poll(() => line.innerText(), { timeout: 30_000 }).toMatch(new RegExp(`(Checking ${NAME}|Finished checking ${NAME}\\.)`));
    console.log(`WEB-072: scan line after Scan now: "${await line.innerText()}"`);

    // Home shows the new file's item, with no reload.
    await page.getByRole('button', { name: 'Back to Home' }).click();
    await recent.getByRole('button', { name: new RegExp(`^${LATER}`) }).waitFor({ timeout: 30_000 });
  });
});
