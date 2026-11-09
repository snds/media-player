// WEB-036 with SRV-037, end to end: PINs, leaving and entering a kids profile, a wrong PIN, the lockout and
// viewing hours, against the real server in headless Chromium. Everything a parent does goes through the
// app (Profiles and PINs); only the server's time zone is set through its admin API, as an admin would.
//
// Viewing hours are read on the server's clock in `server.time_zone`, and that can be changed live, so the
// test needs no fake clock: a window for "today in Kiritimati" (UTC+14) is open there and closed in Pago
// Pago (UTC-11), which is never the same day.
//
// Needs the server binary and Playwright's Chromium, as browse-to-play.e2e.test.ts says; no library or
// FFmpeg run, though startServer still wants an ffprobe path.
//   pnpm --filter @web/e2e exec vitest run --config vitest.e2e.config.ts src/profile-pins.e2e.test.ts
import { rmSync, writeFileSync } from 'node:fs';
import { chromium, type Browser, type Page } from 'playwright-core';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { ApiClient, components } from '@web/api';
import { startFront, type Front } from './front';
import { buildApp, claim, ffmpegTools, OWNER, serverBinary, startServer, type RunningServer } from './server';

type Profile = components['schemas']['Profile'];

/** Synthetic PINs. Not anyone's real PIN. */
const MIA_PIN = '4071';
const LEO_PIN = '8642';

let server: RunningServer;
let front: Front;
let browser: Browser;
let appDir: string;
let owner: ApiClient;
let ownerProfile: Profile;
let mia: Profile;
let leo: Profile;

beforeAll(async () => {
  const bin = serverBinary();
  const { ffprobe } = ffmpegTools();
  appDir = await buildApp('mp-e2e-pins-');
  // PIN tries count under the password rate limits too (SRV-026), 10 a minute per account by default. This
  // file makes more than that on one account within a minute, so the limits are raised; the PIN's own
  // lockout (5 wrong per profile and address) is what the last test checks, and it isn't a setting.
  server = await startServer(bin, ffprobe, appDir, { MP_SERVER_LIMITS__PASSWORD_PER_ACCOUNT: '1000', MP_SERVER_LIMITS__PASSWORD_PER_ADDRESS: '1000' });
  try {
    owner = (await claim(server)).client;
    const me = await owner.GET('/api/v1/auth/session');
    if (!me.data) throw new Error(`No session: ${JSON.stringify(me.error)}`);
    ownerProfile = me.data.profile;
    const userId = me.data.user_id;
    // Two children on the owner's account. Leo is only for the lockout, so Mia's PIN stays usable.
    for (const name of ['Mia', 'Leo']) {
      const made = await owner.POST('/api/v1/users/{user_id}/profiles', { params: { path: { user_id: userId } }, body: { name, is_child: true, rating_ceiling_age: 10 } });
      if (!made.data) throw new Error(`Could not create ${name}: ${JSON.stringify(made.error)}`);
      if (name === 'Mia') mia = made.data;
      else leo = made.data;
    }
    await setZone('Pacific/Kiritimati');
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

/** Sets `server.time_zone` through the admin API, as an admin would. */
async function setZone(zone: string) {
  const { response, error } = await owner.PATCH('/api/v1/admin/config', { body: { settings: { 'server.time_zone': zone } } });
  if (response.status !== 200) throw new Error(`Could not set the time zone: ${JSON.stringify(error)}`);
}

/** The weekday in a zone now, as the server names it. */
function todayIn(zone: string): string {
  return new Intl.DateTimeFormat('en-GB', { weekday: 'long', timeZone: zone }).format(new Date());
}

const idle = (page: Page) => page.locator('.app__status').waitFor({ state: 'detached' });
const focused = (page: Page) => page.evaluate(() => document.activeElement?.getAttribute('aria-label') ?? document.activeElement?.textContent);
/** The profile switch requests the browser sent since `from`, with what the server answered. */
const switchesSince = (from: number) =>
  front.seen.slice(from).filter((s) => s.url === '/api/v1/auth/session/profile').map((s) => ({ status: s.status, body: JSON.parse(s.body!) as { profile_id: string; pin?: string } }));

async function signInAsOwner(page: Page) {
  await page.goto(`${front.origin}/`);
  await page.getByLabel('Username').fill(OWNER.username);
  await page.getByLabel('Password').fill(OWNER.password);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await page.getByRole('heading', { name: "Who's watching?" }).waitFor();
}

async function pick(page: Page, name: RegExp, watching: string) {
  await page.getByRole('button', { name }).click();
  await page.getByText(`Watching as ${watching}`, { exact: true }).waitFor();
  await idle(page);
}

async function enterPin(page: Page, pin: string) {
  await page.getByLabel('PIN', { exact: true }).fill(pin);
  await page.getByRole('button', { name: 'Continue' }).click();
}

describe("WEB-036: PINs and kids' profiles, against the real server", () => {
  it('a grown-up sets PINs in Profiles and PINs; the server keeps only that there is one', async () => {
    const context = await browser.newContext();
    const page = await context.newPage();
    await signInAsOwner(page);
    await pick(page, new RegExp(`^${ownerProfile.name}, profile`), ownerProfile.name);
    await page.getByRole('button', { name: 'Profiles and PINs' }).click();
    await page.getByRole('heading', { name: 'Your profiles' }).waitFor();
    expect(await page.getByText("Times are on the server's clock, in the Pacific/Kiritimati time zone, never this device's.").count()).toBe(1);
    for (const [who, pin] of [['Mia', MIA_PIN], ['Leo', LEO_PIN]] as const) {
      await page.getByRole('button', { name: `Edit ${who}'s PIN and viewing hours` }).click();
      await page.getByRole('heading', { name: `${who}, kids profile` }).waitFor();
      // Letters never reach the field.
      await page.getByLabel('PIN', { exact: true }).fill(`${pin.slice(0, 2)}x${pin.slice(2)}`);
      expect(await page.getByLabel('PIN', { exact: true }).inputValue()).toBe(pin);
      await page.getByRole('button', { name: 'Save PIN' }).click();
      await page.getByText(`${who}'s PIN is saved.`).waitFor();
    }
    const listed = await owner.GET('/api/v1/users/{user_id}/profiles', { params: { path: { user_id: ownerProfile.user_id } } });
    const byName = new Map((listed.data?.items ?? []).map((p) => [p.name, p]));
    expect(byName.get('Mia')?.has_pin).toBe(true);
    expect(byName.get('Leo')?.has_pin).toBe(true);
    expect(JSON.stringify(listed.data)).not.toContain(MIA_PIN);
    await context.close();
  });

  it("enters a kids profile with no PIN, refuses a wrong PIN to leave it, and leaves with the right one, on one device", async () => {
    const context = await browser.newContext();
    const page = await context.newPage();
    const from = front.seen.length;
    await signInAsOwner(page);
    // Into Mia's profile by keyboard: no PIN asked for going in.
    await page.getByRole('button', { name: /^Mia, kids profile/ }).focus();
    await page.keyboard.press('Enter');
    await page.getByText('Watching as Mia', { exact: true }).waitFor();
    await idle(page);
    // Focus is on the new Home's heading.
    expect(await page.evaluate(() => document.activeElement?.tagName)).toBe('H1');

    // Leaving asks for Mia's PIN, in a dialog that names nobody else.
    await page.getByRole('button', { name: 'Switch profile' }).click();
    const dialog = page.getByRole('dialog', { name: "Enter Mia's PIN" });
    await dialog.waitFor();
    expect(await page.locator('body').innerText()).not.toContain(ownerProfile.name);
    expect(await page.getByLabel('PIN', { exact: true }).getAttribute('type')).toBe('password');
    expect(await page.getByLabel('PIN', { exact: true }).getAttribute('inputmode')).toBe('numeric');

    // A wrong PIN: said beside the field, and the server kept the device on Mia.
    await enterPin(page, '1111');
    await page.getByText("That PIN didn't match. Try again.").waitFor();
    expect(await page.getByLabel('PIN', { exact: true }).getAttribute('aria-invalid')).toBe('true');
    expect(await page.getByLabel('PIN', { exact: true }).inputValue()).toBe('');
    // The right PIN: the picker shows everyone again, focused on Mia.
    await enterPin(page, MIA_PIN);
    await page.getByRole('heading', { name: "Who's watching?" }).waitFor();
    expect(await focused(page)).toMatch(/^Mia, kids profile, \d of 3, used last time$/);
    await pick(page, new RegExp(`^${ownerProfile.name}, profile`), ownerProfile.name);

    // One sign-in only; the device moved with the switch route, kept its tokens, and nobody was signed out.
    const seen = front.seen.slice(from);
    expect(seen.filter((s) => s.url === '/api/v1/auth/password').map((s) => s.status)).toEqual([200]);
    expect(seen.filter((s) => s.url === '/api/v1/auth/sign-out')).toHaveLength(0);
    expect(switchesSince(from)).toEqual([
      { status: 200, body: { profile_id: mia.id } },
      { status: 403, body: { profile_id: ownerProfile.id, pin: '1111' } },
      { status: 200, body: { profile_id: ownerProfile.id, pin: MIA_PIN } },
    ]);
    await context.close();
  });

  it('outside viewing hours: a calm screen with the hours, set in the app and read in the server time zone; Check again once they open', async () => {
    const context = await browser.newContext();
    const page = await context.newPage();
    const today = todayIn('Pacific/Kiritimati');
    expect(today).not.toBe(todayIn('Pacific/Pago_Pago'));

    // The grown-up sets Mia's hours to all of today in Kiritimati, in the app.
    await signInAsOwner(page);
    await pick(page, new RegExp(`^${ownerProfile.name}, profile`), ownerProfile.name);
    await page.getByRole('button', { name: 'Profiles and PINs' }).click();
    await page.getByRole('button', { name: "Edit Mia's PIN and viewing hours" }).click();
    await page.getByLabel('When can Mia watch?').selectOption('windows');
    const times = page.getByRole('group', { name: 'Times 1' });
    for (const day of ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday']) {
      if (day !== today) await times.getByLabel(day).uncheck();
    }
    await times.getByLabel('From').fill('00:00');
    await times.getByLabel('Until').fill('24:00');
    await page.getByRole('button', { name: 'Save viewing hours' }).click();
    await page.getByText("Mia's viewing hours are saved.").waitFor();
    const listed = await owner.GET('/api/v1/users/{user_id}/profiles', { params: { path: { user_id: ownerProfile.user_id } } });
    expect(listed.data?.items.find((p) => p.id === mia.id)?.time_windows).toEqual([{ days: [today.toLowerCase()], from: '00:00', until: '24:00' }]);

    // In Pago Pago it isn't that day: Mia's profile is outside its hours.
    await setZone('Pacific/Pago_Pago');
    await page.getByRole('button', { name: 'Back to Home' }).click();
    await idle(page);
    await page.getByRole('button', { name: 'Switch profile' }).click();
    await page.getByRole('heading', { name: "Who's watching?" }).waitFor();
    const from = front.seen.length;
    await page.getByRole('button', { name: /^Mia, kids profile/ }).click();
    await page.getByRole('heading', { name: "It's outside viewing hours" }).waitFor();
    expect(await page.getByRole('listitem').allInnerTexts()).toEqual([`${today}, 00:00 to midnight`]);
    expect(await page.getByRole('alert').count()).toBe(0);
    // The session said so, so the app asked the content routes nothing as Mia.
    const session = front.seen.slice(from).filter((s) => s.url === '/api/v1/auth/session');
    expect(session.map((s) => s.status)).toContain(200);
    expect(front.seen.slice(from).filter((s) => ['/api/v1/libraries', '/api/v1/home'].includes(s.url.split('?')[0]!))).toEqual([]);

    // Back in Kiritimati the hours are open: Check again goes Home.
    await setZone('Pacific/Kiritimati');
    await page.getByRole('button', { name: 'Check again' }).click();
    await page.getByRole('heading', { level: 1, name: 'Home' }).waitFor();

    // Closed again: the next read is refused with POLICY.OUTSIDE_TIME_WINDOW, and the app shows the screen.
    await setZone('Pacific/Pago_Pago');
    await page.getByRole('button', { name: 'Settings' }).click();
    await page.getByRole('button', { name: 'Back to Home' }).click();
    await page.getByRole('heading', { name: "It's outside viewing hours" }).waitFor();
    const refused = front.seen.filter((s) => s.url === '/api/v1/libraries').at(-1);
    expect(refused?.status).toBe(403);

    // Switch profile from there asks for the PIN, and leaves even outside the hours.
    await page.getByRole('region', { name: "It's outside viewing hours" }).getByRole('button', { name: 'Switch profile' }).click();
    await enterPin(page, MIA_PIN);
    await page.getByRole('heading', { name: "Who's watching?" }).waitFor();
    await setZone('Pacific/Kiritimati');
    await context.close();
  });

  it('five wrong PINs lock it: the sixth, even the right one, is refused, and the lock is said with when it ends', async () => {
    const context = await browser.newContext();
    const page = await context.newPage();
    await signInAsOwner(page);
    await pick(page, new RegExp(`^${leo.name}, kids profile`), leo.name);
    await page.getByRole('button', { name: 'Switch profile' }).click();
    await page.getByRole('dialog', { name: "Enter Leo's PIN" }).waitFor();
    const from = front.seen.length;
    for (let i = 0; i < 5; i++) {
      await enterPin(page, '0000');
      await expect.poll(() => switchesSince(from).length).toBe(i + 1);
      await page.getByText("That PIN didn't match. Try again.").waitFor();
    }
    await enterPin(page, LEO_PIN);
    const lock = page.getByText(/^Too many wrong PINs, so Leo's PIN is locked for now\./);
    await lock.waitFor();
    expect(await lock.innerText()).toMatch(/Try again in 1[45] minutes, at .+\.$/);
    expect(await page.getByRole('button', { name: 'Continue' }).isDisabled()).toBe(true);
    const statuses = switchesSince(from).map((s) => s.status);
    expect(statuses).toEqual([403, 403, 403, 403, 403, 429]);
    const locked = front.seen.filter((s) => s.url === '/api/v1/auth/session/profile').at(-1)!;
    expect(locked.status).toBe(429);
    // Still Leo's: nothing moved.
    await page.getByRole('button', { name: 'Cancel' }).click();
    await page.getByText('Watching as Leo', { exact: true }).waitFor();
    await context.close();
  });
});
