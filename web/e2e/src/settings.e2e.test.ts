// WEB-037, end to end: Settings against the real server (SRV-294), in headless Chromium. A save reaches
// another device (another browser, by the server's `profile.settings_changed`) and another tab of the same
// browser (one device, so the saving tab tells it) while their Settings screens are open, with no reload;
// the preview draws each choice; settings an older version kept in localStorage move to the server once;
// a shared computer writes nothing to localStorage; and a child's profile shows quality and languages
// locked, saves its subtitle style, and the server refuses the rest (403).
//
// Needs the server binary built from this branch and Playwright's Chromium, as browse-to-play.e2e.test.ts
// says; no library or FFmpeg run, though startServer still wants an ffprobe path.
//   pnpm --filter @web/e2e exec vitest run --config vitest.e2e.config.ts src/settings.e2e.test.ts
import { rmSync, writeFileSync } from 'node:fs';
import { chromium, type Browser, type Page } from 'playwright-core';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { createApiClient, type ApiClient } from '@web/api';
import { startFront, type Front } from './front';
import { buildApp, claim, ffmpegTools, OWNER, serverBinary, startServer, type RunningServer } from './server';

/** A second, made-up account. */
const SAM = { username: 'sam', password: 'e2e sam passphrase' };

let server: RunningServer;
let front: Front;
let browser: Browser;
let appDir: string;
let owner: ApiClient;
let serverId: string;
let ownerProfileId: string;
let samUserId: string;

beforeAll(async () => {
  const bin = serverBinary();
  const { ffprobe } = ffmpegTools();
  appDir = await buildApp('mp-e2e-settings-');
  server = await startServer(bin, ffprobe, appDir);
  try {
    owner = (await claim(server)).client;
    const user = await owner.POST('/api/v1/users', { body: { ...SAM, display_name: 'Sam', role: 'member' } });
    if (!user.data) throw new Error(`Could not create Sam: ${JSON.stringify(user.error)}`);
    samUserId = user.data.id;
    serverId = (await owner.GET('/.well-known/server')).data!.server_id;
    ownerProfileId = (await owner.GET('/api/v1/auth/session')).data!.profile.id;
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
  await page.goto(`${front.origin}/`);
  await page.getByLabel('Username').fill(who.username);
  await page.getByLabel('Password').fill(who.password);
  if (shared) await page.getByLabel('This is a shared computer').check();
  await page.getByRole('button', { name: 'Sign in' }).click();
}

async function openSettings(page: Page) {
  await page.getByRole('button', { name: 'Settings' }).click();
  await page.getByRole('heading', { level: 1, name: /^Settings for / }).waitFor();
  await page.getByRole('button', { name: 'Save settings' }).waitFor();
}

/** Every text frame the server sends this page on its WebSockets. */
function watchSockets(page: Page) {
  const frames: string[] = [];
  page.on('websocket', (ws) => ws.on('framereceived', (frame) => frames.push(typeof frame.payload === 'string' ? frame.payload : frame.payload.toString('utf8'))));
  return frames;
}
const hasType = (frames: string[], type: string) => frames.some((f) => (JSON.parse(f) as { type: string }).type === type);

/** The keys this site holds settings under in localStorage. */
const settingsKeys = (page: Page) => page.evaluate(() => Object.keys(localStorage).filter((k) => k.startsWith('mp-settings:')));

/** The preview's words as Chromium draws them. */
const drawn = (page: Page) =>
  page.getByTestId('subtitle-sample').evaluate((el) => {
    const s = getComputedStyle(el);
    return { fontSize: parseFloat(s.fontSize), color: s.color, background: s.backgroundColor, shadow: s.textShadow };
  });

const value = (page: Page, label: string) => page.getByLabel(label, { exact: true }).inputValue();

const ownerSettings = async () => (await owner.GET('/api/v1/profiles/{profile_id}/settings', { params: { path: { profile_id: ownerProfileId } } })).data!;

describe('WEB-037: Settings sync through the real server', () => {
  it('a save on one tab shows on another tab and on another device, live, with no reload', async () => {
    // Device A: one browser, two tabs. Device B: another browser.
    const deviceA = await browser.newContext();
    const deviceB = await browser.newContext();
    const tab1 = await deviceA.newPage();
    const framesA = watchSockets(tab1);
    await signIn(tab1, OWNER);
    await tab1.getByRole('heading', { name: 'Libraries' }).waitFor();
    await expect.poll(() => hasType(framesA, 'connection.ready'), { timeout: 10_000 }).toBe(true);
    const tab2 = await deviceA.newPage();
    await tab2.goto(`${front.origin}/`);
    await tab2.getByRole('heading', { name: 'Libraries' }).waitFor();
    const phone = await deviceB.newPage();
    const framesB = watchSockets(phone);
    await signIn(phone, OWNER);
    await phone.getByRole('heading', { name: 'Libraries' }).waitFor();
    await expect.poll(() => hasType(framesB, 'connection.ready'), { timeout: 10_000 }).toBe(true);
    for (const page of [tab1, tab2, phone]) await openSettings(page);
    await tab1.getByText('kept on the server for this profile, so your other devices have them too').waitFor();
    expect(await tab1.getByText('kept on this browser').count()).toBe(0);

    // The preview draws each choice before saving.
    const before = await drawn(tab2);
    await tab2.getByLabel('Text size').selectOption('largest');
    await tab2.getByLabel('Text colour').selectOption('yellow');
    await tab2.getByLabel('Background').selectOption('solid');
    await tab2.getByLabel('Edge').selectOption('outline');
    const after = await drawn(tab2);
    // Drawn with Cinema's tokens on the picture (WEB-055): the type scale's title-1 step against title-3's,
    // yellow as Cinema's warning, solid black as its surface-0.
    expect(before.fontSize).toBe(20);
    expect(after.fontSize).toBe(32);
    expect(after.color).toBe('rgb(234, 211, 122)');
    expect(after.background).toBe('rgb(21, 16, 12)');
    expect(after.shadow).not.toBe('none');
    // The browser's "see-through" is the server's "see_through".
    await tab2.getByLabel('Background').selectOption('see-through');
    await tab2.getByLabel('Quality', { exact: true }).selectOption('4000');
    await tab2.getByLabel('Audio language', { exact: true }).selectOption('ja');
    await tab2.getByLabel('Subtitle language', { exact: true }).selectOption('other');
    await tab2.getByLabel('Subtitle language code').fill('PT-br');
    await tab2.keyboard.press('Enter');
    await tab2.getByText('Saved. Your other devices get them too.').waitFor();

    // On the server, in its words.
    expect(await ownerSettings()).toEqual({
      version: 1,
      subtitles: { size: 'largest', colour: 'yellow', background: 'see_through', edge: 'outline' },
      quality_cap_kbps: 4000,
      audio_language: 'ja',
      subtitle_language: 'pt-BR',
    });

    // The other device hears from the server, and the other tab from the saving tab.
    const focusedOnPhone = await phone.getByLabel('Edge').evaluate((el) => {
      (el as HTMLElement).focus();
      return document.activeElement === el;
    });
    expect(focusedOnPhone).toBe(true);
    await expect.poll(() => hasType(framesB, 'profile.settings_changed'), { timeout: 10_000 }).toBe(true);
    for (const page of [phone, tab1]) {
      await expect.poll(() => value(page, 'Text size'), { timeout: 10_000 }).toBe('largest');
      expect(await value(page, 'Quality')).toBe('4000');
      expect(await value(page, 'Audio language')).toBe('ja');
      expect(await page.getByLabel('Subtitle language code').inputValue()).toBe('pt-BR');
      expect((await drawn(page)).color).toBe('rgb(234, 211, 122)');
      await page.getByText('Updated with changes from another device.').waitFor();
    }
    // Focus stayed where it was.
    expect(await phone.evaluate(() => document.activeElement?.id)).toBe('settings-edge');

    // And back: the phone saves, both tabs of device A show it.
    await phone.getByLabel('Text colour').selectOption('cyan');
    await phone.getByRole('button', { name: 'Save settings' }).click();
    await phone.getByText('Saved. Your other devices get them too.').waitFor();
    for (const page of [tab1, tab2]) await expect.poll(() => value(page, 'Text colour'), { timeout: 10_000 }).toBe('cyan');

    // Nothing of them in either browser's storage.
    for (const page of [tab1, phone]) expect(await settingsKeys(page)).toEqual([]);
    await deviceA.close();
    await deviceB.close();
  });

  it('moves settings an older version kept in localStorage to the server once, then deletes them', async () => {
    const context = await browser.newContext();
    const page = await context.newPage();
    await page.goto(`${front.origin}/`);
    const samProfile = (
      await owner.GET('/api/v1/users/{user_id}/profiles', { params: { path: { user_id: samUserId } } })
    ).data!.items[0]!;
    const key = `mp-settings:${serverId}:${samUserId}:${samProfile.id}`;
    await page.evaluate(
      ([k, v]) => localStorage.setItem(k!, v!),
      [key, JSON.stringify({ subtitles: { size: 'small', colour: 'cyan', background: 'none', edge: 'shadow' }, quality: '1500', audioLanguage: 'nl', subtitleLanguage: '' })],
    );
    await signIn(page, SAM);
    await page.getByRole('heading', { name: 'Libraries' }).waitFor();
    await openSettings(page);
    expect(await value(page, 'Text size')).toBe('small');
    expect(await value(page, 'Quality')).toBe('1500');
    expect(await value(page, 'Audio language')).toBe('nl');
    expect(await settingsKeys(page)).toEqual([]);
    const stored = await owner.GET('/api/v1/profiles/{profile_id}/settings', { params: { path: { profile_id: samProfile.id } } });
    expect(stored.data).toMatchObject({ subtitles: { size: 'small', colour: 'cyan', background: 'none', edge: 'shadow' }, quality_cap_kbps: 1500, audio_language: 'nl' });
    await context.close();
  });

  it('on a shared computer, writes nothing to localStorage, and the server keeps the save', async () => {
    const shared = await browser.newContext();
    const page = await shared.newPage();
    await signIn(page, SAM, true);
    await page.getByRole('heading', { name: 'Libraries' }).waitFor();
    await openSettings(page);
    await page.getByText("Nothing about them is kept in this shared computer's browser.").waitFor();
    // What the last test moved is there: it's the server's.
    expect(await value(page, 'Quality')).toBe('1500');
    await page.getByLabel('Quality', { exact: true }).selectOption('8000');
    await page.getByRole('button', { name: 'Save settings' }).click();
    await page.getByText('Saved. Your other devices get them too.').waitFor();
    expect(await settingsKeys(page)).toEqual([]);
    expect(await page.evaluate(() => Object.keys(localStorage))).toEqual([]);
    await page.reload();
    await page.getByRole('heading', { name: 'Libraries' }).waitFor();
    await openSettings(page);
    expect(await value(page, 'Quality')).toBe('8000');
    await shared.close();
  });

  it("on a child's profile, quality and languages are locked and say why; the subtitle style saves, and the server refuses the rest", async () => {
    // A kids profile on Sam's account, with a ceiling set by a grown-up.
    const made = await owner.POST('/api/v1/users/{user_id}/profiles', { params: { path: { user_id: samUserId } }, body: { name: 'Mia', is_child: true, rating_ceiling_age: 10 } });
    if (!made.data) throw new Error(`Could not create Mia: ${JSON.stringify(made.error)}`);
    const mia = made.data;
    const set = await owner.PUT('/api/v1/profiles/{profile_id}/settings', {
      params: { path: { profile_id: mia.id } },
      body: { version: 1, subtitles: { size: 'medium', colour: 'white', background: 'see_through', edge: 'none' }, quality_cap_kbps: 1500, audio_language: 'fr', subtitle_language: null },
    });
    expect(set.response.status).toBe(200);

    const context = await browser.newContext();
    const page = await context.newPage();
    await signIn(page, SAM);
    await page.getByRole('heading', { name: "Who's watching?" }).waitFor();
    await page.getByRole('button', { name: /^Mia, kids profile/ }).click();
    await page.getByText('Watching as Mia', { exact: true }).waitFor();
    await openSettings(page);
    await page.getByText('On a kids profile, only how subtitles look can be changed here.').waitFor();
    for (const label of ['Quality', 'Audio language', 'Subtitle language']) {
      expect(await page.getByLabel(label, { exact: true }).isDisabled(), label).toBe(true);
    }
    expect(await page.getByLabel('Text size').isDisabled()).toBe(false);
    expect(await value(page, 'Quality')).toBe('1500');
    expect(await value(page, 'Audio language')).toBe('fr');
    await page.getByLabel('Text size').selectOption('large');
    await page.getByRole('button', { name: 'Save settings' }).click();
    await page.getByText('Saved. Your other devices get them too.').waitFor();
    const after = await owner.GET('/api/v1/profiles/{profile_id}/settings', { params: { path: { profile_id: mia.id } } });
    expect(after.data).toMatchObject({ subtitles: { size: 'large' }, quality_cap_kbps: 1500, audio_language: 'fr' });

    // What the disabled controls stand for: a device on Mia's profile changing her quality is refused.
    const open = createApiClient({ baseUrl: server.origin });
    const signedIn = await open.POST('/api/v1/auth/password', {
      body: { ...SAM, device_name: 'e2e kid tablet', platform: 'test', profile_id: mia.id },
    });
    if (!signedIn.data) throw new Error(`Could not sign in to Mia's profile: ${JSON.stringify(signedIn.error)}`);
    const token = signedIn.data.access_token;
    const asMia = createApiClient({ baseUrl: server.origin, accessToken: () => token });
    const refused = await asMia.PUT('/api/v1/profiles/{profile_id}/settings', {
      params: { path: { profile_id: mia.id } },
      body: { ...after.data!, quality_cap_kbps: null },
    });
    expect([refused.response.status, refused.error?.code]).toEqual([403, 'PROFILE.SETTING_LOCKED']);
    await context.close();
  });

  it("DS-005: the appearance is kept by the real server as `appearance`, drawn at once, and on the profile's next start", async () => {
    // A light system: Automatic draws matinee until the profile's own choice is read.
    const context = await browser.newContext({ colorScheme: 'light' });
    const page = await context.newPage();
    const theme = () => page.evaluate(() => document.documentElement.dataset['theme']);
    await page.goto(`${front.origin}/`);
    expect(await theme()).toBe('matinee');
    await signIn(page, OWNER);
    await page.getByRole('heading', { name: 'Libraries' }).waitFor();
    await openSettings(page);
    await page.getByLabel('Look').selectOption('projector');
    await page.getByRole('button', { name: 'Save settings' }).click();
    await page.getByText('Saved. Your other devices get them too.').waitFor();
    expect(await theme()).toBe('projector');
    expect((await ownerSettings()) as Record<string, unknown>).toMatchObject({ appearance: 'projector' });
    // Projector's ground, as Chromium draws it: tokens.css switched with the attribute.
    expect(await page.evaluate(() => getComputedStyle(document.body).backgroundColor)).toBe('rgb(10, 7, 5)');
    // The next start of the app reads it back from the server.
    await page.reload();
    await page.getByRole('heading', { name: 'Libraries' }).waitFor();
    await expect.poll(theme, { timeout: 10_000 }).toBe('projector');
    // Set back to Automatic, so other tests see the defaults' look.
    await openSettings(page);
    await page.getByLabel('Look').selectOption('auto');
    await page.getByRole('button', { name: 'Save settings' }).click();
    await page.getByText('Saved. Your other devices get them too.').waitFor();
    expect(await theme()).toBe('matinee');
    await context.close();
  });
});
