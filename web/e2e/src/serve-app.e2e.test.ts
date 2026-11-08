// SRV-228 (first slice), end to end: the server serves the web app itself, on the same origin as its API,
// so the address it gives a TV opens the app as it is. In headless Chromium, with nothing in front of the
// server: a fresh browser opens the TV's `/link?code=…` address, signs in, and lands on the pairing page
// with the code filled in, with no Content-Security-Policy violation on the way, the event channel
// included. The app's files carry their cache and security headers. A server with no build still starts,
// and says so.
//
// Needs the server binary, the LGPL FFmpeg's ffprobe and Playwright's Chromium, as browse-to-play does:
//   pnpm --filter @web/e2e exec vitest run --config vitest.e2e.config.ts src/serve-app.e2e.test.ts
import { rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { chromium, type Browser } from 'playwright-core';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { createApiClient } from '@web/api';
import { watchCsp } from './csp';
import { buildApp, claim, ffmpegTools, OWNER, serverBinary, startServer, type RunningServer } from './server';

let server: RunningServer;
let browser: Browser;
let appDir: string;

beforeAll(async () => {
  const bin = serverBinary();
  const { ffprobe } = ffmpegTools();
  appDir = await buildApp('mp-e2e-serve-');
  server = await startServer(bin, ffprobe, appDir);
  try {
    await claim(server);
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
  await server?.stop();
  if (appDir) rmSync(appDir, { recursive: true, force: true });
});

describe('SRV-228: the server serves the web app on its own origin', () => {
  it("a fresh browser opens the TV's address as given, signs in, and lands on the pairing page, with no CSP violation", async () => {
    // A TV with no way to find the server starts pairing, and is told the address to show.
    const tv = createApiClient({ baseUrl: server.origin });
    const { data: started } = await tv.POST('/api/v1/device-codes', { body: { device_name: 'Den TV', platform: 'androidtv' } });
    if (!started) throw new Error('The TV could not start pairing');
    expect(new URL(started.verification_uri_complete).origin).toBe(server.origin);

    const context = await browser.newContext();
    const violations = await watchCsp(context);
    const page = await context.newPage();
    const sockets: string[] = [];
    page.on('websocket', (ws) => sockets.push(ws.url()));
    const answer = await page.goto(started.verification_uri_complete);
    expect(answer?.status()).toBe(200);
    const headers = answer!.headers();
    expect(headers['content-security-policy']).toContain("frame-ancestors 'none'");
    expect(headers['x-content-type-options']).toBe('nosniff');
    expect(headers['referrer-policy']).toBe('no-referrer');
    expect(headers['cache-control']).toBe('no-cache');

    await page.getByText('Sign in to pair your TV or other device.').waitFor();
    await page.getByLabel('Username').fill(OWNER.username);
    await page.getByLabel('Password').fill(OWNER.password);
    await page.getByRole('button', { name: 'Sign in' }).click();
    const field = page.getByLabel('Code on the device');
    await field.waitFor();
    expect(await field.inputValue()).toBe(started.user_code);
    expect(new URL(page.url()).pathname).toBe('/link');

    // The component library's dialog (WEB-018, on Ark UI) opens and closes under the policy too: Ark sets
    // styles and focus from script, which must all be allowed. Escape closes it without turning the TV away.
    await page.getByRole('button', { name: 'Find device' }).click();
    await page.getByRole('heading', { level: 2, name: '“Den TV” wants to join' }).waitFor();
    await page.getByRole('button', { name: 'Turn away…' }).click();
    const dialog = page.getByRole('dialog', { name: 'Turn away “Den TV”?' });
    await dialog.waitFor();
    await page.keyboard.press('Escape');
    await dialog.waitFor({ state: 'detached' });
    await expect.poll(() => page.evaluate(() => document.activeElement?.textContent)).toBe('Turn away…');

    // Home, on the same sign-in, opens the event channel to the same server, under the policy.
    await page.goto(`${server.origin}/`);
    await expect.poll(() => sockets.length, { timeout: 10_000 }).toBeGreaterThan(0);
    expect(sockets[0]).toMatch(new RegExp(`^ws://${new URL(server.origin).host.replace(/\./g, '\\.')}/api/v1/events\\?ticket=`));
    await page.waitForTimeout(500);
    expect(violations).toEqual([]);

    // The policy is in force, and a violation would have been seen: a call to any other origin is refused.
    const refused = await page.evaluate(() => fetch('http://localhost:9/').then(() => 'sent', () => 'refused'));
    expect(refused).toBe('refused');
    await expect.poll(() => violations.join('\n')).toContain('connect-src');
    await context.close();
  });

  it("the app's hashed files are kept for a year, and an unknown API path is the API's 404, not the app", async () => {
    const page = await (await browser.newContext()).newPage();
    const scripts: { url: string; cache: string | undefined; type: string | undefined }[] = [];
    page.on('response', (r) => {
      if (r.request().resourceType() === 'script') scripts.push({ url: r.url(), cache: r.headers()['cache-control'], type: r.headers()['content-type'] });
    });
    await page.goto(`${server.origin}/`);
    await page.getByLabel('Username').waitFor();
    expect(scripts.length).toBeGreaterThan(0);
    for (const s of scripts) {
      expect(new URL(s.url).pathname).toMatch(/^\/assets\//);
      expect(s.cache).toBe('public, max-age=31536000, immutable');
      expect(s.type).toContain('text/javascript');
    }
    const unknown = await page.goto(`${server.origin}/api/v1/no-such-route`);
    expect(unknown?.status()).toBe(404);
    expect(unknown?.headers()['content-type']).toContain('application/problem+json');
    expect(await page.locator('body').innerText()).toContain('REQUEST.NOT_FOUND');
    await page.context().close();
  });

  it('a server with no build of the app still starts, and its front page says so plainly', async () => {
    const { ffprobe } = ffmpegTools();
    const bare = await startServer(serverBinary(), ffprobe, path.join(appDir, 'no-such-build'));
    try {
      const page = await (await browser.newContext()).newPage();
      const answer = await page.goto(`${bare.origin}/`);
      expect(answer?.status()).toBe(503);
      expect(await page.locator('h1').innerText()).toBe("The web app isn't installed on this server");
      const discovery = await page.goto(`${bare.origin}/.well-known/server`);
      expect(discovery?.status()).toBe(200);
      await page.context().close();
    } finally {
      await bare.stop();
    }
  });
});
