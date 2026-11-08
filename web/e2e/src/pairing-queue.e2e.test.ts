// WEB-039 (LAN part), end to end: "Devices asking to join" against the real server, in headless Chromium. The
// server runs with `discovery.advertise` on, so it takes requests from the local network; this test asks from
// 127.0.0.1, which counts (loopback). The owner's open screen shows each request by the event channel alone,
// with its code and a warning for a second device of the same name. Approving gives the device its tokens on
// the chosen profile; turning one away makes its polls say so. Its own server, apart from the other e2e files'.
//
// Needs the server binary, the LGPL FFmpeg's ffprobe and Playwright's Chromium, as browse-to-play does:
//   pnpm --filter @web/e2e exec vitest run --config vitest.e2e.config.ts src/pairing-queue.e2e.test.ts
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, type Browser, type Page } from 'playwright-core';
import { build } from 'vite';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { createApiClient, type ApiClient } from '@web/api';
import { startFront, type Front } from './front';
import { claim, ffmpegTools, OWNER, serverBinary, startServer, type RunningServer } from './server';

const here = path.dirname(fileURLToPath(import.meta.url));
const appRoot = path.resolve(here, '../../apps/browser');

/** Synthetic member account. Not a real account anywhere. */
const SAM = { username: 'sam', password: 'e2e member passphrase' };

let server: RunningServer;
let front: Front;
let browser: Browser;
let appDir: string;
let ownerClient: ApiClient;
/** A client with no token, as a TV on the network is before it pairs. */
let tv: ApiClient;

beforeAll(async () => {
  const bin = serverBinary();
  const { ffprobe } = ffmpegTools();
  server = await startServer(bin, ffprobe, { MP_SERVER_DISCOVERY__ADVERTISE: 'true' });
  try {
    ownerClient = (await claim(server)).client;
    tv = createApiClient({ baseUrl: server.origin });
    const user = await ownerClient.POST('/api/v1/users', { body: { ...SAM, display_name: 'Sam', role: 'member' } });
    if (!user.data) throw new Error(`Could not create Sam: ${JSON.stringify(user.error)}`);

    appDir = mkdtempSync(path.join(tmpdir(), 'mp-e2e-pairing-'));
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

async function signInAs(page: Page, who: { username: string; password: string }) {
  await page.goto(`${front.origin}/`);
  await page.getByLabel('Username').fill(who.username);
  await page.getByLabel('Password').fill(who.password);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await page.getByRole('button', { name: 'Sign out' }).waitFor();
}

/** A TV asking to join, as one that found the server on the network does. */
async function ask(name: string) {
  const { data, error } = await tv.POST('/api/v1/device-codes/local-requests', { body: { device_name: name, platform: 'tvos', model: 'Apple TV 4K' } });
  if (!data) throw new Error(`The request was refused: ${JSON.stringify(error)}`);
  return data;
}

async function poll(deviceCode: string) {
  const { data, error } = await tv.POST('/api/v1/device-codes/token', { body: { device_code: deviceCode } });
  return { data, code: (error as { code?: string } | undefined)?.code };
}

const reads = () => front.seen.filter((s) => s.url.startsWith('/api/v1/pairing-requests?')).length;

describe('WEB-039: devices asking to join, against the real server', () => {
  let owner: Page;
  let first: Awaited<ReturnType<typeof ask>>;
  let second: Awaited<ReturnType<typeof ask>>;

  it('a member is not offered the queue', async () => {
    const sam = await (await browser.newContext()).newPage();
    await signInAs(sam, SAM);
    expect(await sam.getByRole('button', { name: 'Devices asking to join' }).count()).toBe(0);
    await sam.context().close();
  });

  it('the owner opens it by keyboard, next to Server overview, and sees nobody asking', async () => {
    owner = await (await browser.newContext()).newPage();
    await signInAs(owner, OWNER);
    const target = owner.getByRole('button', { name: 'Devices asking to join' });
    await target.waitFor();
    for (let i = 0; i < 30 && !(await target.evaluate((el) => el === document.activeElement)); i++) await owner.keyboard.press('Tab');
    expect(await target.evaluate((el) => el === document.activeElement)).toBe(true);
    await owner.keyboard.press('Enter');
    await owner.getByRole('heading', { level: 1, name: 'Devices asking to join' }).waitFor();
    await owner.getByRole('status').filter({ hasText: 'No devices are asking to join.' }).waitFor();
  });

  it('a TV asking from the local network appears by the event channel alone, with its code', async () => {
    const before = reads();
    const started = Date.now();
    first = await ask('Living Room TV');
    const card = owner.getByRole('listitem').filter({ has: owner.getByRole('heading', { name: 'Living Room TV' }) });
    await card.waitFor({ timeout: 5_000 });
    const showed = Date.now() - started;
    console.log(`WEB-039: the request showed ${showed} ms after the TV asked.`);
    expect(showed).toBeLessThan(2_000);
    // Read once more because of the event: the screen doesn't poll.
    expect(reads()).toBe(before + 1);
    expect(await card.getByText(first.user_code, { exact: true }).count()).toBe(1);
    expect(await card.locator('dd').allInnerTexts()).toEqual(expect.arrayContaining(['Apple TV', 'Apple TV 4K', '127.0.0.1', 'just now']));
    expect(await card.getByText('Warning:').count()).toBe(0);
    expect(await owner.getByRole('status').filter({ hasText: '1 device is asking to join.' }).count()).toBe(1);
  });

  it('a second device with the same name is warned about, on its own row only', async () => {
    second = await ask('Living Room TV');
    const cards = owner.getByRole('list', { name: 'Devices asking to join' }).getByRole('listitem');
    await owner.getByRole('status').filter({ hasText: '2 devices are asking to join.' }).waitFor();
    // Each counts the other, so both carry the warning now.
    expect(await cards.filter({ hasText: second.user_code }).getByText(/Another device already uses the name “Living Room TV”/).count()).toBe(1);
    expect(await cards.filter({ hasText: first.user_code }).getByText(/Another device already uses the name “Living Room TV”/).count()).toBe(1);
  });

  it("approving one asks for a profile, and the device gets tokens on that profile at its next poll", async () => {
    const approve = owner.getByRole('button', { name: `Approve Living Room TV, code ${first.user_code}` });
    await approve.click();
    const dialog = owner.getByRole('dialog', { name: 'Approve “Living Room TV”?' });
    await dialog.waitFor();
    const select = dialog.getByLabel('Profile it will use');
    expect(await select.evaluate((el) => el === document.activeElement)).toBe(true);
    const labels = await select.locator('optgroup').evaluateAll((gs) => gs.map((g) => (g as HTMLOptGroupElement).label));
    expect(labels).toEqual(['Your profiles', 'Sam']);
    await select.selectOption({ label: 'Sam' });
    await dialog.getByRole('button', { name: 'Approve' }).click();
    await owner.getByRole('status').filter({ hasText: 'Approved “Living Room TV”.' }).waitFor();
    await owner.getByRole('status').filter({ hasText: '1 device is asking to join.' }).waitFor();
    // Focus went to the heading, since the button that opened the dialog went with its row.
    expect(await owner.getByRole('heading', { level: 1 }).evaluate((el) => el === document.activeElement)).toBe(true);

    const answer = await poll(first.device_code);
    expect(answer.data?.access_token).toBeTruthy();
    const device = createApiClient({ baseUrl: server.origin, accessToken: () => answer.data!.access_token });
    const who = await device.GET('/api/v1/auth/session');
    expect(who.data?.profile.name).toBe('Sam');
    // The device got none of the owner's rights.
    expect(who.data?.permissions).not.toContain('manage_devices');
  });

  it('turning the other away asks first, and its polls then say it was denied', async () => {
    await owner.getByRole('button', { name: `Turn away Living Room TV, code ${second.user_code}` }).click();
    const dialog = owner.getByRole('dialog', { name: 'Turn away “Living Room TV”?' });
    await dialog.waitFor();
    // Escape leaves it, with focus back on the button.
    await owner.keyboard.press('Escape');
    await dialog.waitFor({ state: 'detached' });
    const opener = owner.getByRole('button', { name: `Turn away Living Room TV, code ${second.user_code}` });
    expect(await opener.evaluate((el) => el === document.activeElement)).toBe(true);
    await opener.click();
    await dialog.getByRole('button', { name: 'Turn away', exact: true }).click();
    await owner.getByRole('status').filter({ hasText: 'No devices are asking to join.' }).waitFor();
    expect((await poll(second.device_code)).code).toBe('DEVICE.ACCESS_DENIED');
  });
});
