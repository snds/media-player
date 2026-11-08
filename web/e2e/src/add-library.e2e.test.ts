// WEB-072, end to end: the owner adds a library through the "Add a library" screen, opened from Manage
// libraries, against the real server in headless Chromium, and sees its first item on Home with no reload.
// A folder that doesn't exist is refused first, in plain words beside the folder field. Its own server and a synthetic folder of a few
// short test patterns made by FFmpeg, with made-up titles. No real films.
//
// Needs what browse-to-play.e2e.test.ts needs: the server binary, the LGPL FFmpeg and Playwright's Chromium.
//   pnpm --filter @web/e2e exec vitest run --config vitest.e2e.config.ts src/add-library.e2e.test.ts
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { chromium, type Browser } from 'playwright-core';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { startFront, type Front } from './front';
import { buildApp, claim, ffmpegTools, makeClip, OWNER, serverBinary, startServer, type RunningServer } from './server';

/** Made-up titles, one per file. */
const TITLES = ['E2E Added Film One', 'E2E Added Film Two', 'E2E Added Film Three'];

let server: RunningServer;
let front: Front;
let browser: Browser;
let appDir: string;
let folder: string;

beforeAll(async () => {
  const bin = serverBinary();
  const { ffmpeg, ffprobe } = ffmpegTools();
  appDir = await buildApp('mp-e2e-add-library-');
  server = await startServer(bin, ffprobe, appDir);
  try {
    await claim(server);
    folder = path.join(path.dirname(server.mediaDir), 'added');
    mkdirSync(folder, { recursive: true });
    TITLES.forEach((title, n) => {
      makeClip(ffmpeg, path.join(folder, `added-${n}.mkv`), 2);
      writeFileSync(path.join(folder, `added-${n}.nfo`), `<movie><title>${title}</title><year>2001</year></movie>`);
    });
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

describe('WEB-072: add a library through the screen', () => {
  it('refuses a folder that does not exist, then adds a real one, and its first item shows on Home', async () => {
    const page = await (await browser.newContext()).newPage();
    await page.goto(`${front.origin}/`);
    await page.getByLabel('Username').fill(OWNER.username);
    await page.getByLabel('Password').fill(OWNER.password);
    await page.getByRole('button', { name: 'Sign in' }).click();
    await page.getByRole('heading', { name: 'Libraries' }).waitFor();

    // Through Manage libraries, the one place libraries are managed.
    await page.getByRole('button', { name: 'Manage libraries' }).click();
    await page.getByRole('heading', { level: 1, name: 'Manage libraries' }).waitFor();
    await page.getByRole('button', { name: 'Add a library' }).click();
    await page.getByRole('heading', { level: 1, name: 'Add a library' }).waitFor();
    const name = page.getByLabel('Name');
    const field = page.getByLabel('Folder on the server');
    await name.fill('Added films');
    await field.fill(path.join(folder, 'not-there'));
    await page.getByRole('button', { name: 'Add library' }).click();

    // The server's refusal, in plain words, tied to the field, with focus on it.
    await expect.poll(() => field.getAttribute('aria-invalid')).toBe('true');
    const describedBy = (await field.getAttribute('aria-describedby'))!.split(' ');
    const said = await Promise.all(describedBy.map((id) => page.locator(`#${id}`).innerText()));
    expect(said.join(' ')).toContain("The server can't find that folder, or isn't allowed to read it.");
    expect(await field.evaluate((el) => el === document.activeElement)).toBe(true);

    // The real folder, with the type left to the server.
    await field.fill(folder);
    const added = Date.now();
    await page.getByRole('button', { name: 'Add library' }).click();

    // Home, with the new library listed and a polite line, and the first item without a reload.
    await page.getByRole('list', { name: 'Libraries' }).getByRole('button', { name: 'Added films' }).waitFor({ timeout: 10_000 });
    // The polite line comes once Home's rails have also been read, which can be a moment after the list of
    // libraries shows, so wait for it rather than counting at once (that raced on CI).
    const addedLine = page.getByRole('status').filter({ hasText: /^Added Added films\./ });
    await addedLine.waitFor();
    expect(await addedLine.count()).toBe(1);
    const recent = page.getByRole('list', { name: 'Recently added' });
    await recent.getByRole('button', { name: /^E2E Added Film/ }).first().waitFor({ timeout: 30_000 });
    console.log(`WEB-072: the first item showed on Home ${Date.now() - added} ms after Add library was pressed.`);

    // The scan line, polite, names the library, and says it's being added.
    const scans = page.getByLabel('Library scans');
    expect(await scans.getAttribute('aria-live')).toBe('polite');
    await expect.poll(() => scans.innerText(), { timeout: 30_000 }).toMatch(/Adding Added films|Finished adding Added films\./);

    // Every title comes in.
    await expect.poll(() => recent.getByRole('button', { name: /^E2E Added Film/ }).count(), { timeout: 30_000 }).toBe(TITLES.length);
  });
});
