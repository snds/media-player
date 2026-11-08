// WEB-039 (code part), end to end: "Pair a device" against the real server, in headless Chromium. A TV starts the
// device code flow (RFC 8628) as one would, and is given a short code and the address to type it at. A member
// opens the address with the code in it (the TV's QR code) and signs in: the code only fills the field, and
// nothing reaches the device-code routes until Find device is pressed. They see what asked and approve it. The
// owner types a second code by hand, any case and with spaces, and gives that TV a member's profile; a third is
// turned away through its confirmation. Each approved TV polls the token endpoint and gets tokens for the chosen
// profile; the one turned away is told so.
// Its own server, apart from the other e2e files'.
//
// The server doesn't serve the web app yet, so the address it gives the TV is on its own port. This test opens
// the same path and query on the web host instead, which serves the app's page at `/link`, as the server or a
// proxy in front of it must.
//
// Needs the server binary, the LGPL FFmpeg's ffprobe and Playwright's Chromium, as browse-to-play does:
//   pnpm --filter @web/e2e exec vitest run --config vitest.e2e.config.ts src/device-code.e2e.test.ts
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, type Browser, type Page } from 'playwright-core';
import { build } from 'vite';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { createApiClient, type ApiClient, type components } from '@web/api';
import { startFront, type Front } from './front';
import { claim, ffmpegTools, OWNER, serverBinary, startServer, type RunningServer } from './server';

const here = path.dirname(fileURLToPath(import.meta.url));
const appRoot = path.resolve(here, '../../apps/browser');

/** Synthetic member account. Not a real account anywhere. */
const SAM = { username: 'sam', password: 'e2e member passphrase' };

type Started = components['schemas']['StartedDeviceCode'];

let server: RunningServer;
let front: Front;
let browser: Browser;
let appDir: string;
let ownerClient: ApiClient;
/** A client with no token, as a TV is before it pairs. */
let tv: ApiClient;
let samProfileId: string;

beforeAll(async () => {
  const bin = serverBinary();
  const { ffprobe } = ffmpegTools();
  server = await startServer(bin, ffprobe);
  try {
    ownerClient = (await claim(server)).client;
    tv = createApiClient({ baseUrl: server.origin });
    const user = await ownerClient.POST('/api/v1/users', { body: { ...SAM, display_name: 'Sam', role: 'member' } });
    if (!user.data) throw new Error(`Could not create Sam: ${JSON.stringify(user.error)}`);
    const profiles = await ownerClient.GET('/api/v1/users/{user_id}/profiles', { params: { path: { user_id: user.data.id } } });
    const first = profiles.data?.items[0];
    if (!first) throw new Error(`Sam has no profile: ${JSON.stringify(profiles.error)}`);
    samProfileId = first.id;

    appDir = mkdtempSync(path.join(tmpdir(), 'mp-e2e-link-'));
    await build({ root: appRoot, configFile: path.join(appRoot, 'vite.config.ts'), logLevel: 'silent', build: { outDir: appDir, emptyOutDir: true } });
    front = await startFront(server.origin, appDir, {});
    const executablePath = process.env['E2E_CHROMIUM'];
    browser = await chromium.launch({ headless: true, ...(executablePath ? { executablePath } : {}) });
  } catch (error) {
    console.error(server?.logs());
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

/** A TV starting to pair, as one with no way to find the server on its own does. */
async function startPairing(name: string): Promise<Started> {
  const { data, error } = await tv.POST('/api/v1/device-codes', { body: { device_name: name, platform: 'androidtv' } });
  if (!data) throw new Error(`The TV could not start pairing: ${JSON.stringify(error)}`);
  return data;
}

async function poll(deviceCode: string) {
  const { data, error } = await tv.POST('/api/v1/device-codes/token', { body: { device_code: deviceCode } });
  return { data, code: (error as { code?: string } | undefined)?.code };
}

/** The address the server told the TV to show, on the web host that serves the app. */
const onWebHost = (address: string) => {
  const url = new URL(address);
  return `${front.origin}${url.pathname}${url.search}`;
};

const focused = (page: Page) => page.evaluate(() => document.activeElement?.textContent ?? document.activeElement?.getAttribute('aria-label') ?? '');

describe('WEB-039: pairing a TV by its code, against the real server', () => {
  it('a member opens the QR address, signs in, and approves it only by pressing Approve', async () => {
    const started = await startPairing('Den TV');
    expect(new URL(started.verification_uri).pathname).toBe('/link');
    expect(new URL(started.verification_uri_complete).searchParams.get('code')).toBe(started.user_code);

    const page = await (await browser.newContext()).newPage();
    await page.goto(onWebHost(started.verification_uri_complete));
    await page.getByText('Sign in to pair your TV or other device.').waitFor();
    await page.getByLabel('Username').fill(SAM.username);
    await page.getByLabel('Password').fill(SAM.password);
    await page.getByRole('button', { name: 'Sign in' }).click();

    // Signed in, it lands on the page with the code in the field, and has sent nothing about it.
    const field = page.getByLabel('Code on the device');
    await field.waitFor();
    expect(await field.inputValue()).toBe(started.user_code);
    await page.waitForTimeout(500);
    expect(front.seen.filter((s) => s.url.startsWith('/api/v1/device-codes'))).toEqual([]);
    expect((await poll(started.device_code)).code).toBe('DEVICE.AUTHORIZATION_PENDING');

    // Find device looks it up, shows what asked, and moves focus there.
    await page.getByRole('button', { name: 'Find device' }).click();
    const heading = page.getByRole('heading', { level: 2, name: '“Den TV” wants to join' });
    await heading.waitFor();
    expect(await heading.evaluate((el) => el === document.activeElement)).toBe(true);
    expect(await page.getByText(started.user_code, { exact: true }).count()).toBe(1);
    expect(await page.locator('dd').allInnerTexts()).toEqual(expect.arrayContaining(['Android TV', 'just now']));

    // Found, still nothing approved by itself. (The TV already polled once; it waits its interval first.)
    expect(front.seen.filter((s) => s.url.startsWith('/api/v1/device-codes')).map((s) => s.url)).toEqual(['/api/v1/device-codes/lookup']);
    await new Promise((r) => setTimeout(r, (started.interval_secs + 1) * 1000));
    expect((await poll(started.device_code)).code).toBe('DEVICE.AUTHORIZATION_PENDING');
    // A member is offered their own profile, and only it, chosen for them since there's one.
    const select = page.getByLabel('Profile it will use');
    expect(await select.locator('optgroup').evaluateAll((gs) => gs.map((g) => (g as HTMLOptGroupElement).label))).toEqual(['Your profiles']);
    expect(await select.inputValue()).toBe(samProfileId);
    await page.getByRole('button', { name: 'Approve' }).click();
    const done = page.getByRole('heading', { level: 2, name: '“Den TV” is paired' });
    await done.waitFor();
    expect(await done.evaluate((el) => el === document.activeElement)).toBe(true);

    // The TV waits its interval, as it must, and then gets tokens for Sam's profile.
    await new Promise((r) => setTimeout(r, (started.interval_secs + 1) * 1000));
    const answer = await poll(started.device_code);
    expect(answer.data?.access_token).toBeTruthy();
    expect(answer.data?.profile_id).toBe(samProfileId);
    const device = createApiClient({ baseUrl: server.origin, accessToken: () => answer.data!.access_token });
    const who = await device.GET('/api/v1/auth/session');
    expect(who.data?.profile.id).toBe(samProfileId);
    expect(who.data?.permissions).not.toContain('approve_devices');
    await page.context().close();
  });

  it("the owner types a code by hand, gets wrong ones said plainly, and gives the TV a member's profile", async () => {
    const started = await startPairing('Kitchen TV');
    const page = await (await browser.newContext()).newPage();
    await page.goto(`${front.origin}/`);
    await page.getByLabel('Username').fill(OWNER.username);
    await page.getByLabel('Password').fill(OWNER.password);
    await page.getByRole('button', { name: 'Sign in' }).click();
    // Opened from the account bar, by keyboard.
    const open = page.getByRole('button', { name: 'Pair a device' });
    await open.waitFor();
    for (let i = 0; i < 30 && !(await open.evaluate((el) => el === document.activeElement)); i++) await page.keyboard.press('Tab');
    await page.keyboard.press('Enter');
    const field = page.getByLabel('Code on the device');
    await field.waitFor();
    expect(await field.evaluate((el) => el === document.activeElement)).toBe(true);

    // A letter codes never use is caught before anything is sent.
    const lookups = () => front.seen.filter((s) => s.url === '/api/v1/device-codes/lookup').length;
    const before = lookups();
    await page.keyboard.type('bcdf-ghj0');
    await page.keyboard.press('Enter');
    const error = page.getByRole('alert');
    await error.filter({ hasText: 'Codes never use the number 0.' }).waitFor();
    expect(await field.getAttribute('aria-invalid')).toBe('true');
    expect((await field.getAttribute('aria-describedby'))?.split(' ')).toContain(await error.getAttribute('id'));
    expect(lookups()).toBe(before);

    // A well-formed code nobody is waiting with: the server's 404, said plainly.
    const wrong = started.user_code.replace(/-/g, '') === 'BBBBBBBB' ? 'CCCC CCCC' : 'bbbb bbbb';
    await field.fill(wrong);
    await page.keyboard.press('Enter');
    await page.getByRole('alert').filter({ hasText: 'No device is waiting with that code.' }).waitFor();
    expect(lookups()).toBe(before + 1);

    // The real one, typed in small letters with a space instead of the dash.
    await field.fill(started.user_code.toLowerCase().replace('-', ' '));
    await page.keyboard.press('Enter');
    await page.getByRole('heading', { level: 2, name: '“Kitchen TV” wants to join' }).waitFor();
    expect(await focused(page)).toBe('“Kitchen TV” wants to join');
    const select = page.getByLabel('Profile it will use');
    expect(await select.locator('optgroup').evaluateAll((gs) => gs.map((g) => (g as HTMLOptGroupElement).label))).toEqual(['Your profiles', 'Sam']);
    await select.selectOption(samProfileId);
    await page.getByRole('button', { name: 'Approve' }).click();
    await page.getByRole('heading', { level: 2, name: '“Kitchen TV” is paired' }).waitFor();

    const answer = await poll(started.device_code);
    expect(answer.data?.profile_id).toBe(samProfileId);
    const device = createApiClient({ baseUrl: server.origin, accessToken: () => answer.data!.access_token });
    expect((await device.GET('/api/v1/auth/session')).data?.profile.id).toBe(samProfileId);
    // The code worked once: typing it again finds nothing.
    await page.getByRole('button', { name: 'Pair another device' }).click();
    await field.fill(started.user_code);
    await page.keyboard.press('Enter');
    await page.getByRole('alert').filter({ hasText: 'No device is waiting with that code.' }).waitFor();

    // A third TV is turned away, only after its confirmation, which opens on Cancel.
    const third = await startPairing('Garage TV');
    await field.fill(third.user_code);
    await page.keyboard.press('Enter');
    await page.getByRole('heading', { level: 2, name: '“Garage TV” wants to join' }).waitFor();
    await page.getByRole('button', { name: 'Turn away…' }).click();
    const dialog = page.getByRole('dialog', { name: 'Turn away “Garage TV”?' });
    await dialog.waitFor();
    expect(await dialog.getByRole('button', { name: 'Cancel' }).evaluate((el) => el === document.activeElement)).toBe(true);
    expect(front.seen.filter((s) => s.url === '/api/v1/device-codes/deny')).toHaveLength(0);
    await dialog.getByRole('button', { name: 'Turn away', exact: true }).click();
    await page.getByRole('heading', { level: 2, name: 'Turned away “Garage TV”' }).waitFor();
    expect((await poll(third.device_code)).code).toBe('DEVICE.ACCESS_DENIED');
    await page.context().close();
  });
});
