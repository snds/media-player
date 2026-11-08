// Browse to play, end to end (plan item 7): the real server binary on a temporary data folder, a synthetic
// library made by FFmpeg, and headless Chromium. It covers the typed client against a running server
// (WEB-010), the app sending its capability report (WEB-014), and HlsAdapter on the server's real HLS,
// with the bearer header and with the signed link (WEB-051, SRV-223).
//
// Needs the server binary, the LGPL FFmpeg, and Playwright's Chromium:
//   (cd server && cargo build -p mp-server && scripts/build-ffmpeg-lgpl.sh)
//   pnpm --filter @web/e2e exec playwright-core install chromium-headless-shell
//   pnpm --filter @web/e2e run test:e2e
// MP_SERVER_BIN and MP_TEST_FFMPEG name other builds.
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, type Browser, type Page } from 'playwright-core';
import { build } from 'vite';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { createApiClient, speaksOurDocument, type ApiClient, type Library, type PlaybackAnswer } from '@web/api';
import type { DeviceCaps } from '@web/capabilities';
import { connect, listFiles, listLibraries, signIn, start, stopSession } from '../../apps/browser/src/server';
import { startFront, type Front, type Seen } from './front';
import type { Played } from './harness';
import { addLibrary, claim, ffmpegTools, makeClip, OWNER, SECRET_TITLE, serverBinary, startServer, type RunningServer } from './server';

const here = path.dirname(fileURLToPath(import.meta.url));
const appRoot = path.resolve(here, '../../apps/browser');
const specFile = path.resolve(here, '../../../server/openapi/openapi.json');

async function bundleHarness(): Promise<string> {
  const result = await build({
    configFile: false,
    logLevel: 'silent',
    build: {
      write: false,
      minify: false,
      lib: { entry: path.join(here, 'harness.ts'), formats: ['iife'], name: 'Harness' },
    },
  });
  const outputs = (Array.isArray(result) ? result : [result]) as { output: { type: string; code?: string }[] }[];
  const chunk = outputs.flatMap((o) => o.output).find((o) => o.type === 'chunk');
  if (!chunk?.code) throw new Error('no harness bundle');
  return chunk.code;
}

async function buildApp(outDir: string): Promise<void> {
  await build({ root: appRoot, configFile: path.join(appRoot, 'vite.config.ts'), logLevel: 'silent', build: { outDir, emptyOutDir: true } });
}

let server: RunningServer;
let front: Front;
let browser: Browser;
let appDir: string;
let library: Library;
let ownerClient: ApiClient;

beforeAll(async () => {
  const bin = serverBinary();
  const { ffmpeg, ffprobe } = ffmpegTools();
  server = await startServer(bin, ffprobe);
  try {
    ownerClient = (await claim(server)).client;
    makeClip(ffmpeg, path.join(server.mediaDir, 'clip.mkv'));
    library = await addLibrary(ownerClient, 'Films', server.mediaDir);
    appDir = mkdtempSync(path.join(tmpdir(), 'mp-e2e-app-'));
    const [harness] = await Promise.all([bundleHarness(), buildApp(appDir)]);
    front = await startFront(server.origin, appDir, {
      '/harness.html': { type: 'text/html', body: '<!doctype html><body><script src="/harness.js"></script></body>' },
      '/harness.js': { type: 'text/javascript', body: harness },
    });
    // E2E_CHROMIUM names a Chromium already on this computer, for when Playwright's own build isn't.
    const executablePath = process.env['E2E_CHROMIUM'];
    browser = await chromium.launch({
      headless: true,
      args: ['--autoplay-policy=no-user-gesture-required'],
      ...(executablePath ? { executablePath } : {}),
    });
  } catch (error) {
    console.error(server.logs());
    throw error;
  }
});

afterAll(async () => {
  await browser?.close();
  await front?.close();
  await server?.stop();
  if (appDir) rmSync(appDir, { recursive: true, force: true });
});

async function harnessPage(): Promise<Page> {
  const page = await browser.newPage();
  await page.goto(`${front.origin}/harness.html`);
  await page.waitForFunction(() => 'H' in window);
  return page;
}

/** A new device signed in as the owner, through the app's own calls. */
async function device() {
  const conn = connect(server.origin);
  const tokens = await signIn(conn.client, OWNER.username, OWNER.password);
  conn.setToken(tokens.access_token);
  return { ...conn, accessToken: tokens.access_token };
}

const mediaSince = (from: number): Seen[] => front.seen.slice(from).filter((s) => s.url.startsWith('/media/'));

describe('WEB-010: the typed client against the running server', () => {
  it('speaks the document the client was generated from, and serves that same document', async () => {
    const client = createApiClient({ baseUrl: server.origin });
    const discovery = await client.GET('/.well-known/server');
    expect(discovery.response.status).toBe(200);
    expect(speaksOurDocument(discovery.data!)).toBe(true);
    const served = await (await fetch(`${server.origin}/api/v1/openapi.json`)).json();
    expect(served).toEqual(JSON.parse(readFileSync(specFile, 'utf8')));
  });

  it('gets a problem document for a call with no sign-in', async () => {
    const client = createApiClient({ baseUrl: server.origin });
    const { data, error, response } = await client.GET('/api/v1/libraries');
    expect(data).toBeUndefined();
    expect(response.status).toBe(401);
    expect(response.headers.get('content-type')).toBe('application/problem+json');
    expect(error).toMatchObject({ status: 401, code: expect.any(String), title: expect.any(String) });
  });

  it("lists the library and its file through the app's calls, with the facts the scan read", async () => {
    const { client } = await device();
    const libraries = await listLibraries(client);
    expect(libraries.map((l) => l.name)).toEqual(['Films']);
    const files = await listFiles(client, library.id);
    expect(files).toHaveLength(1);
    const file = files[0]!;
    expect(file).toMatchObject({ relative_path: 'clip.mkv', probe_status: 'ok', is_missing: false });
    expect(file.duration_ms).toBeGreaterThan(5500);
    expect(file.duration_ms).toBeLessThan(6500);
    expect(file.streams).toEqual(
      expect.arrayContaining([
        expect.objectContaining({ kind: 'video', codec: 'h264', width: 320, height: 180 }),
        expect.objectContaining({ kind: 'audio', codec: 'aac', channels: 2 }),
      ]),
    );
  });

  it("starts an HLS session for headless Chromium's own report, and stopping it ends it", async () => {
    const page = await harnessPage();
    const caps = (await page.evaluate(() => window.H.probe())) as DeviceCaps;
    await page.close();
    const { client } = await device();
    const [file] = await listFiles(client, library.id);
    const result = await start(client, file!.id, caps);
    expect(result.started).toBe(true);
    if (!result.started) return;
    const { answer } = result;
    expect(result.location).toContain(answer.session_id);
    // Matroska with H.264 and AAC: the browser reads neither the container nor anything else in it, so the
    // server repackages it as HLS and copies the picture.
    expect(answer).toMatchObject({ status: 'ready', mode: 'direct_stream', urls: { kind: 'hls' } });
    expect(answer.urls!.signed_play).toContain('?sig=');
    expect(JSON.stringify(answer)).not.toContain(SECRET_TITLE);
    const stop = await client.DELETE('/api/v1/playback/sessions/{session_id}', { params: { path: { session_id: answer.session_id! } } });
    expect(stop.response.status).toBe(204);
    const again = await fetch(new URL(answer.urls!.signed_play, server.origin));
    expect(again.status).toBe(404);
  });
});

describe("WEB-051: HlsAdapter plays the server's HLS in headless Chromium", () => {
  async function session(page: Page, token: string): Promise<PlaybackAnswer> {
    const { client } = await device();
    const [file] = await listFiles(client, library.id);
    // The server may still be testing what it can do. The app waits that out, and so does this.
    for (let tries = 0; ; tries++) {
      try {
        const result = await page.evaluate(([id, t]) => window.H.start(id, t), [file!.id, token] as const);
        expect(result.started).toBe(true);
        return result.answer;
      } catch (error) {
        if (tries > 60 || !String(error).includes('still testing')) throw error;
        await new Promise((resolve) => setTimeout(resolve, 1000));
      }
    }
  }

  const expectRealPictures = (played: Played) => {
    expect(played).toMatchObject({ mode: 'mse', width: 320, height: 180, paused: false });
    expect(played.time).toBeGreaterThan(1.5);
    expect(played.decoded).toBeGreaterThan(24);
  };

  it('plays urls.play with the bearer header on every request: real pictures decode and the position moves', async () => {
    const me = await device();
    const page = await harnessPage();
    const answer = await session(page, me.accessToken);
    const from = front.seen.length;
    const played = (await page.evaluate(
      ([url, token]) => window.H.play(url, { authorization: `Bearer ${token}` }, 3000),
      [answer.urls!.play, me.accessToken] as const,
    )) as Played;
    expectRealPictures(played);
    const seen = mediaSince(from);
    expect(seen.map((s) => s.url)).toEqual(expect.arrayContaining([expect.stringMatching(/master\.m3u8$/), expect.stringMatching(/init\.mp4$/)]));
    expect(seen.filter((s) => s.url.includes('/seg/')).length).toBeGreaterThanOrEqual(1);
    for (const s of seen) {
      expect(s.headers.authorization).toBe(`Bearer ${me.accessToken}`);
      expect(s.url).not.toContain('sig=');
      expect(s.status).toBe(200);
    }
    await stopSession(me.client, answer);
    await page.close();
  });

  it('refuses urls.play with no header', async () => {
    const me = await device();
    const page = await harnessPage();
    const answer = await session(page, me.accessToken);
    const status = await page.evaluate(async (url) => (await fetch(url)).status, answer.urls!.play);
    expect(status).toBe(401);
    await stopSession(me.client, answer);
    await page.close();
  });

  it('plays urls.signed_play with no header at all, every URI carrying the signed link', async () => {
    const me = await device();
    const page = await harnessPage();
    const answer = await session(page, me.accessToken);
    const from = front.seen.length;
    const played = (await page.evaluate(([url]) => window.H.play(url, null, 3000), [answer.urls!.signed_play] as const)) as Played;
    expectRealPictures(played);
    const seen = mediaSince(from);
    expect(seen.filter((s) => s.url.includes('/seg/')).length).toBeGreaterThanOrEqual(1);
    for (const s of seen) {
      expect(s.headers.authorization).toBeUndefined();
      expect(s.url).toContain('sig=');
      expect(s.status).toBe(200);
    }
    await stopSession(me.client, answer);
    await page.close();
  });
});

describe('Browse to play in the app', () => {
  it('signs in, lists the library, opens the file, plays it, explains the stream, and stops', async () => {
    const page = await browser.newPage();
    const from = front.seen.length;
    await page.goto(`${front.origin}/`);
    await page.getByLabel('Username').fill(OWNER.username);
    await page.getByLabel('Password').fill(OWNER.password);
    await page.getByRole('button', { name: 'Sign in' }).click();
    await page.getByRole('heading', { name: 'Libraries' }).waitFor();
    await page.getByRole('button', { name: 'Films' }).click();
    await page.getByRole('button', { name: 'clip.mkv' }).click();
    await page.getByRole('heading', { name: 'clip.mkv' }).waitFor();
    expect(await page.locator('.app__facts').innerText()).toContain('h264, 320 × 180');
    await page.getByRole('button', { name: 'Play' }).click();

    // Real pictures, and the position moving.
    await page.waitForFunction(
      () => {
        const v = document.querySelector('video');
        return !!v && v.currentTime > 1.5 && v.getVideoPlaybackQuality().totalVideoFrames > 24 && !v.paused;
      },
      undefined,
      { timeout: 90_000 },
    );
    expect(await page.evaluate(() => [document.querySelector('video')!.videoWidth, document.querySelector('video')!.videoHeight])).toEqual([320, 180]);

    // StreamDetails, from the server's answer.
    const details = page.getByRole('region', { name: 'Stream details' });
    await details.waitFor();
    expect(await details.innerText()).toContain('Direct stream');
    expect(await details.innerText()).toContain('Stereo');
    await expect(page.getByRole('alert').count()).resolves.toBe(0);

    // WEB-014: the app sent this browser's report, measured in this browser.
    const starts = front.seen.slice(from).filter((s) => s.method === 'POST' && s.url === '/api/v1/playback/sessions');
    expect(starts.at(-1)?.status).toBe(201);
    const sent = JSON.parse(starts.at(-1)!.body!) as { file_id: string; capabilities: DeviceCaps };
    expect(sent.capabilities).toMatchObject({ surface: 'web', device_class: 'App' });
    expect(sent.capabilities.engines[0]!.engine).toBe('mse');
    expect(sent.capabilities.engines[0]!.video.map((f) => f.codec)).toContain('H264');

    // hls.js sent the header, and the token never went into a URL.
    const media = mediaSince(from);
    expect(media.length).toBeGreaterThanOrEqual(3);
    const token = starts.at(-1)!.headers.authorization;
    for (const s of media) {
      expect(s.headers.authorization).toBe(token);
      expect(s.url).not.toContain('sig=');
    }
    for (const s of front.seen.slice(from)) expect(s.url).not.toMatch(/token|Bearer/i);

    // Stopping ends the session on the server.
    const before = front.seen.length;
    await page.getByRole('button', { name: 'Stop and go back' }).click();
    await page.getByRole('heading', { name: 'clip.mkv' }).waitFor();
    await expect
      .poll(() => front.seen.slice(before).find((s) => s.method === 'DELETE')?.status, { timeout: 10_000 })
      .toBe(204);
    await page.close();
  });

  /** Everything this page's script can read of storage: sessionStorage, localStorage and every IndexedDB value. */
  const readableStorage = (page: Page) =>
    page.evaluate(async () => {
      const all: unknown[] = [Object.entries(sessionStorage), Object.entries(localStorage)];
      for (const info of await indexedDB.databases()) {
        const db = await new Promise<IDBDatabase>((resolve, reject) => {
          const open = indexedDB.open(info.name!);
          open.onsuccess = () => resolve(open.result);
          open.onerror = () => reject(open.error);
        });
        for (const name of Array.from(db.objectStoreNames)) {
          all.push(
            await new Promise((resolve, reject) => {
              const r = db.transaction(name).objectStore(name).getAll();
              r.onsuccess = () => resolve(r.result);
              r.onerror = () => reject(r.error);
            }),
          );
        }
        db.close();
      }
      return JSON.stringify(all);
    });

  const signInOn = async (page: Page, shared = false) => {
    await page.getByLabel('Username').fill(OWNER.username);
    await page.getByLabel('Password').fill(OWNER.password);
    if (shared) await page.getByLabel('This is a shared computer').check();
    await page.getByRole('button', { name: 'Sign in' }).click();
  };

  it('WEB-011, WEB-105: a reload stays signed in from the HttpOnly cookie and shows the saved libraries before the server answers; sign-out deletes them', async () => {
    const context = await browser.newContext();
    const page = await context.newPage();
    await page.goto(`${front.origin}/`);
    await signInOn(page);
    await page.getByRole('button', { name: 'Films' }).waitFor();
    // Saved once the status line goes: the read finishes after the cache write.
    await page.getByRole('status').waitFor({ state: 'detached' });

    // The refresh token is a cookie script can't see: HttpOnly, Secure, SameSite=Strict, sent only to
    // the refresh and sign-out paths. The sign-in answer had no refresh token in it.
    const signInCall = front.seen.filter((s) => s.url === '/api/v1/auth/password').at(-1)!;
    expect(signInCall.headers['x-token-transport']).toBe('cookie');
    const cookies = (await context.cookies()).filter((c) => c.name === 'mp_refresh');
    expect(cookies.map((c) => c.path).sort()).toEqual(['/api/v1/auth/refresh', '/api/v1/auth/sign-out']);
    for (const c of cookies) {
      expect(c).toMatchObject({ httpOnly: true, secure: true, sameSite: 'Strict' });
      expect(c.value).toMatch(/^mpr_/);
      // Kept for the refresh token's life, not just this browser session.
      expect(c.expires).toBeGreaterThan(Date.now() / 1000 + 86_400);
    }
    expect(await page.evaluate(() => document.cookie)).not.toContain('mp_refresh');

    // A reload keeps the sign-in: the cookie is swapped for a new pair, and the libraries show from the
    // cache with no sign-in form. The libraries answer is held back this time.
    let release!: () => void;
    const gate = new Promise<void>((resolve) => (release = resolve));
    let held = 0;
    await page.route('**/api/v1/libraries', async (route) => {
      held++;
      await gate;
      await route.continue();
    });
    const from = front.seen.length;
    await page.reload();
    await page.getByRole('button', { name: 'Films' }).waitFor();
    expect(await page.getByLabel('Username').count()).toBe(0);
    expect(held).toBe(1);
    expect(await page.getByRole('status').innerText()).toContain('Showing what was saved');
    release();
    await page.getByRole('status').waitFor({ state: 'detached' });
    await page.unroute('**/api/v1/libraries');
    const refreshes = front.seen.slice(from).filter((s) => s.url === '/api/v1/auth/refresh');
    expect(refreshes.map((s) => s.status)).toEqual([200]);
    expect(refreshes[0]!.headers['x-token-transport']).toBe('cookie');
    expect(refreshes[0]!.headers.cookie).toMatch(/mp_refresh=mpr_/);
    expect(refreshes[0]!.body).toBe('');
    expect(front.seen.slice(from).some((s) => s.url === '/api/v1/auth/password')).toBe(false);
    // The cookie goes only where it's needed.
    for (const s of front.seen.slice(from).filter((s) => s.url !== '/api/v1/auth/refresh')) expect(s.headers.cookie ?? '').not.toContain('mp_refresh');
    // No token anywhere script can read: no storage, no IndexedDB, no document.cookie, no URL.
    const readable = await readableStorage(page);
    expect(readable).not.toMatch(/mp[ar]_/);
    expect(await page.evaluate(() => document.cookie)).not.toContain('mp_refresh');
    for (const s of front.seen.slice(from)) expect(s.url).not.toMatch(/mp[ar]_|token=|Bearer/i);

    // A second tab is signed in too, from the same cookie. Then the first tab reloads on the cookie the
    // second one swapped, and nothing looks like a reused token.
    const second = await context.newPage();
    await second.goto(`${front.origin}/`);
    await second.getByRole('button', { name: 'Films' }).waitFor();
    expect(await second.getByLabel('Username').count()).toBe(0);
    await page.reload();
    await page.getByRole('button', { name: 'Films' }).waitFor();
    await second.close();
    expect(front.seen.slice(from).filter((s) => s.url === '/api/v1/auth/refresh').map((s) => s.status)).toEqual([200, 200, 200]);

    // Sign out, and nothing of this account is left in the browser's cache, nor the cookie.
    await page.getByRole('status').waitFor({ state: 'detached' });
    await page.getByRole('button', { name: 'Sign out' }).click();
    await page.getByRole('heading', { name: 'Sign in' }).waitFor();
    await page.getByRole('status').waitFor({ state: 'detached' });
    const left = await page.evaluate(
      () =>
        new Promise<number>((resolve, reject) => {
          const open = indexedDB.open('mp-cache');
          open.onerror = () => reject(open.error);
          open.onsuccess = () => {
            const count = open.result.transaction('entries').objectStore('entries').count();
            count.onsuccess = () => resolve(count.result);
          };
        }),
    );
    expect(left).toBe(0);
    // Signed out on the server, which cleared the cookie, and nothing to pick up after another reload.
    const out = front.seen.filter((s) => s.url === '/api/v1/auth/sign-out').at(-1)!;
    expect(out.status).toBe(204);
    expect(out.headers.authorization).toBeUndefined();
    expect((await context.cookies()).filter((c) => c.name === 'mp_refresh')).toEqual([]);
    expect(await page.evaluate(() => sessionStorage.length + localStorage.length)).toBe(0);
    await page.reload();
    await page.getByRole('heading', { name: 'Sign in' }).waitFor();
    await context.close();
  });

  it('WEB-105: on a shared computer the cookie ends with the browser, and a reload still stays signed in', async () => {
    const context = await browser.newContext();
    const page = await context.newPage();
    await page.goto(`${front.origin}/`);
    await signInOn(page, true);
    await page.getByRole('button', { name: 'Films' }).waitFor();
    expect(front.seen.filter((s) => s.url === '/api/v1/auth/password').at(-1)!.headers['x-token-transport']).toBe('session-cookie');
    const cookies = (await context.cookies()).filter((c) => c.name === 'mp_refresh');
    expect(cookies).toHaveLength(2);
    // -1: a session cookie, which the browser drops when it closes.
    for (const c of cookies) expect(c).toMatchObject({ httpOnly: true, secure: true, sameSite: 'Strict', expires: -1 });
    await page.reload();
    await page.getByRole('button', { name: 'Films' }).waitFor();
    for (const c of (await context.cookies()).filter((c) => c.name === 'mp_refresh')) expect(c.expires).toBe(-1);
    expect(await readableStorage(page)).not.toMatch(/mp[ar]_/);
    await context.close();
  });
});

