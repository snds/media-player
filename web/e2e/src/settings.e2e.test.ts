// WEB-037, end to end: Settings against the real server, in headless Chromium. The server has no route to
// store a profile's settings yet, so what this checks is that the screen works on a real sign-in and a real
// page load, and that it keeps its word: the preview draws each choice, saved settings come back after a
// reload under the real server's, account's and profile's IDs, another account's profile in the same browser
// starts from the defaults, a shared computer writes nothing to localStorage, and no request carries the
// settings to the server. When the server can store them, this is where "they reach another device" goes.
//
// Needs the server binary and Playwright's Chromium, as browse-to-play.e2e.test.ts says; no library or FFmpeg
// run, though startServer still wants an ffprobe path.
//   pnpm --filter @web/e2e exec vitest run --config vitest.e2e.config.ts src/settings.e2e.test.ts
import { rmSync, writeFileSync } from 'node:fs';
import { chromium, type Browser, type BrowserContext, type Page } from 'playwright-core';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { ApiClient } from '@web/api';
import { startFront, type Front } from './front';
import { buildApp, claim, ffmpegTools, OWNER, serverBinary, startServer, type RunningServer } from './server';

/** A second, made-up account. */
const SAM = { username: 'sam', password: 'e2e sam passphrase' };

let server: RunningServer;
let front: Front;
let browser: Browser;
let appDir: string;
let owner: ApiClient;

beforeAll(async () => {
  const bin = serverBinary();
  const { ffprobe } = ffmpegTools();
  appDir = await buildApp('mp-e2e-settings-');
  server = await startServer(bin, ffprobe, appDir);
  try {
    owner = (await claim(server)).client;
    const user = await owner.POST('/api/v1/users', { body: { ...SAM, display_name: 'Sam', role: 'member' } });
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

async function signIn(page: Page, who: { username: string; password: string }, shared = false) {
  await page.getByLabel('Username').fill(who.username);
  await page.getByLabel('Password').fill(who.password);
  if (shared) await page.getByLabel('This is a shared computer').check();
  await page.getByRole('button', { name: 'Sign in' }).click();
  await page.getByRole('heading', { name: 'Libraries' }).waitFor();
}

async function openSettings(page: Page) {
  await page.getByRole('button', { name: 'Settings' }).click();
  await page.getByRole('heading', { level: 1, name: /^Settings for / }).waitFor();
}

/** The keys this site holds settings under in localStorage. */
const settingsKeys = (page: Page) => page.evaluate(() => Object.keys(localStorage).filter((k) => k.startsWith('mp-settings:')));

/** The preview's words as Chromium draws them. */
const drawn = (page: Page) =>
  page.getByTestId('subtitle-sample').evaluate((el) => {
    const s = getComputedStyle(el);
    return { fontSize: parseFloat(s.fontSize), color: s.color, background: s.backgroundColor, shadow: s.textShadow };
  });

/**
 * Requests other than reads, sign-in and the event channel's ticket (asked for again after a reload), since
 * `from` in the front's log.
 */
const writesSince = (from: number) =>
  front.seen.slice(from).filter((s) => s.method !== 'GET' && !s.url.startsWith('/api/v1/auth/') && s.url !== '/api/v1/events/tickets');

describe('WEB-037: Settings, on a real sign-in', () => {
  let context: BrowserContext;

  it('draws each choice in the preview, keeps saved settings through a reload, and sends none of it to the server', async () => {
    context = await browser.newContext();
    const page = await context.newPage();
    await page.goto(`${front.origin}/`);
    await signIn(page, OWNER);
    const from = front.seen.length;
    await openSettings(page);
    await page.getByText("The server can't store them yet").waitFor();

    const before = await drawn(page);
    await page.getByLabel('Text size').selectOption('largest');
    await page.getByLabel('Text colour').selectOption('yellow');
    await page.getByLabel('Background').selectOption('solid');
    await page.getByLabel('Edge').selectOption('outline');
    const after = await drawn(page);
    expect(after.fontSize).toBeCloseTo(before.fontSize * 2, 1);
    expect(after.color).toBe('rgb(255, 255, 0)');
    expect(after.background).toBe('rgb(0, 0, 0)');
    expect(after.shadow).not.toBe('none');

    await page.getByLabel('Quality', { exact: true }).selectOption('4000');
    await page.getByLabel('Audio language', { exact: true }).selectOption('ja');
    await page.getByLabel('Subtitle language', { exact: true }).selectOption('other');
    // A wrong code is said beside its field, and nothing is kept.
    await page.getByLabel('Subtitle language code').fill('portuguese');
    await page.getByRole('button', { name: 'Save settings' }).click();
    await expect.poll(() => page.getByLabel('Subtitle language code').getAttribute('aria-invalid')).toBe('true');
    expect(await page.evaluate(() => document.activeElement?.id)).toBe('settings-subtitles-code');
    expect(await settingsKeys(page)).toEqual([]);
    // Typed in the keyboard's own way, and sent with Enter.
    await page.getByLabel('Subtitle language code').fill('');
    await page.keyboard.type('PT-br');
    await page.keyboard.press('Enter');
    await page.getByText('Saved on this browser.').waitFor();

    // Kept under this server's, account's and profile's own IDs.
    const session = await page.evaluate(async () => {
      const keys = Object.keys(localStorage).filter((k) => k.startsWith('mp-settings:'));
      return { keys, value: JSON.parse(localStorage.getItem(keys[0]!) ?? 'null') };
    });
    const discovery = await owner.GET('/.well-known/server');
    const ownerProfiles = await owner.GET('/api/v1/auth/session');
    expect(session.keys).toEqual([`mp-settings:${discovery.data!.server_id}:${ownerProfiles.data!.user_id}:${ownerProfiles.data!.profile.id}`]);
    expect(session.value).toEqual({
      subtitles: { size: 'largest', colour: 'yellow', background: 'solid', edge: 'outline' },
      quality: '4000',
      audioLanguage: 'ja',
      subtitleLanguage: 'pt-BR',
    });

    await page.reload();
    await page.getByRole('heading', { name: 'Libraries' }).waitFor();
    await openSettings(page);
    expect(await page.getByLabel('Text size').inputValue()).toBe('largest');
    expect(await page.getByLabel('Edge').inputValue()).toBe('outline');
    expect(await page.getByLabel('Quality', { exact: true }).inputValue()).toBe('4000');
    expect(await page.getByLabel('Audio language', { exact: true }).inputValue()).toBe('ja');
    expect(await page.getByLabel('Subtitle language code').inputValue()).toBe('pt-BR');
    expect((await drawn(page)).color).toBe('rgb(255, 255, 0)');

    // The server was never asked to store anything.
    expect(writesSince(from)).toEqual([]);
  });

  it("gives another account's profile in the same browser its own settings, and keeps the first one's", async () => {
    const page = context.pages()[0]!;
    await page.getByRole('button', { name: 'Back to Home' }).click();
    await page.getByRole('button', { name: 'Sign out' }).click();
    await signIn(page, SAM);
    await openSettings(page);
    await page.getByRole('heading', { level: 1, name: 'Settings for Sam' }).waitFor();
    expect(await page.getByLabel('Text size').inputValue()).toBe('medium');
    expect(await page.getByLabel('Quality', { exact: true }).inputValue()).toBe('auto');
    await page.getByLabel('Text size').selectOption('small');
    await page.getByRole('button', { name: 'Save settings' }).click();
    await page.getByText('Saved on this browser.').waitFor();
    expect(await settingsKeys(page)).toHaveLength(2);

    await page.getByRole('button', { name: 'Back to Home' }).click();
    await page.getByRole('button', { name: 'Sign out' }).click();
    await signIn(page, OWNER);
    await openSettings(page);
    expect(await page.getByLabel('Text size').inputValue()).toBe('largest');
    await context.close();
  });

  it("on a shared computer, writes nothing to localStorage, and a reload starts from the defaults", async () => {
    const shared = await browser.newContext();
    const page = await shared.newPage();
    await page.goto(`${front.origin}/`);
    await signIn(page, SAM, true);
    await openSettings(page);
    await page.getByText('kept only until this tab closes').waitFor();
    await page.getByLabel('Quality', { exact: true }).selectOption('1500');
    await page.getByRole('button', { name: 'Save settings' }).click();
    await page.getByText('Saved for as long as this tab stays open.').waitFor();
    expect(await settingsKeys(page)).toEqual([]);

    await page.reload();
    await page.getByRole('heading', { name: 'Libraries' }).waitFor();
    await openSettings(page);
    expect(await page.getByLabel('Quality', { exact: true }).inputValue()).toBe('auto');
    await shared.close();
  });
});
