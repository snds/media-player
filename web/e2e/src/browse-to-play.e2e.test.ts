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
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, type Browser, type Page } from 'playwright-core';
import { build } from 'vite';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { createApiClient, speaksOurDocument, type ApiClient, type components, type Library, type PlaybackAnswer } from '@web/api';
import type { DeviceCaps } from '@web/capabilities';
import { connect, listFiles, listLibraries, signIn, start, stopSession } from '../../apps/browser/src/server';
import { watchCsp } from './csp';
import { startFront, type Front, type Seen } from './front';
import type { Played } from './harness';
import { addLibrary, buildApp, claim, ffmpegTools, makeClip, OWNER, SECRET_TITLE, serverBinary, startServer, type RunningServer } from './server';

const here = path.dirname(fileURLToPath(import.meta.url));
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

let server: RunningServer;
let front: Front;
let browser: Browser;
let appDir: string;
let library: Library;
let ownerClient: ApiClient;
let ffmpegPath: string;

beforeAll(async () => {
  const bin = serverBinary();
  const { ffmpeg, ffprobe } = ffmpegTools();
  ffmpegPath = ffmpeg;
  // The harness page sits in the app's build, so the server serves it on the same origin as its API.
  const [harness, built] = await Promise.all([bundleHarness(), buildApp('mp-e2e-app-')]);
  appDir = built;
  writeFileSync(path.join(appDir, 'harness.html'), '<!doctype html><body><script src="/harness.js"></script></body>');
  writeFileSync(path.join(appDir, 'harness.js'), harness);
  server = await startServer(bin, ffprobe, appDir);
  try {
    ownerClient = (await claim(server)).client;
    makeClip(ffmpeg, path.join(server.mediaDir, 'clip.mkv'));
    library = await addLibrary(ownerClient, 'Films', server.mediaDir);
    front = await startFront(server.origin);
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
  it('signs in, opens the library, opens the film, plays it, explains the stream, and stops', async () => {
    // The film's title as the scan matched it, read the way the app reads it: through the items route.
    const listed = await ownerClient.GET('/api/v1/libraries/{library_id}/items', { params: { path: { library_id: library.id } } });
    expect(listed.data?.items).toHaveLength(1);
    const title = listed.data!.items[0]!.title;
    const page = await browser.newPage();
    const from = front.seen.length;
    await page.goto(`${front.origin}/`);
    await page.getByLabel('Username').fill(OWNER.username);
    await page.getByLabel('Password').fill(OWNER.password);
    await page.getByRole('button', { name: 'Sign in' }).click();
    await page.getByRole('heading', { name: 'Libraries' }).waitFor();
    await page.getByRole('list', { name: 'Libraries' }).getByRole('button', { name: 'Films' }).click();
    await page.getByRole('list', { name: 'Films' }).getByRole('button', { name: `${title}, film` }).click();
    await page.getByRole('heading', { name: title, exact: true }).waitFor();
    // An admin's version names its file, which tells copies apart; the picture is known before Play.
    expect(await page.getByRole('group', { name: 'Version' }).innerText()).toContain('clip.mkv');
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
    await page.getByRole('heading', { name: title, exact: true }).waitFor();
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

  /** How many answers the cache holds in IndexedDB, or 0 when its database or store isn't there. */
  const savedAnswers = (page: Page) =>
    page.evaluate(async () => {
      if (!(await indexedDB.databases()).some((d) => d.name === 'mp-cache')) return 0;
      return new Promise<number>((resolve, reject) => {
        const open = indexedDB.open('mp-cache');
        open.onerror = () => reject(open.error);
        open.onsuccess = () => {
          const db = open.result;
          if (!db.objectStoreNames.contains('entries')) {
            db.close();
            resolve(0);
            return;
          }
          const count = db.transaction('entries').objectStore('entries').count();
          count.onsuccess = () => {
            db.close();
            resolve(count.result);
          };
        };
      });
    });

  /** Signs in, opens Films and the film, goes back Home, reloads, and waits for Home again. */
  const browseAndReload = async (page: Page, shared: boolean) => {
    await page.goto(`${front.origin}/`);
    await signInOn(page, shared);
    await page.getByRole('button', { name: 'Films' }).click();
    await page.getByRole('list', { name: 'Films' }).getByRole('button').first().click();
    await page.getByRole('button', { name: 'Play' }).waitFor();
    await page.getByRole('status').waitFor({ state: 'detached' });
    await page.getByRole('button', { name: 'Back to Films' }).click();
    await page.getByRole('list', { name: 'Films' }).waitFor();
    await page.getByRole('status').waitFor({ state: 'detached' });
    await page.reload();
    await page.getByRole('button', { name: 'Films' }).waitFor();
    await page.getByRole('status').waitFor({ state: 'detached' });
  };

  it("WEB-105, WEB-011: on the server's word that it's a shared computer, nothing is saved in IndexedDB and no profile is remembered, even after a reload; without the box, the cache is used", async () => {
    const context = await browser.newContext();
    const page = await context.newPage();
    // Something saved and a profile remembered here before, by an ordinary sign-in.
    await page.goto(`${front.origin}/`);
    await signInOn(page);
    await page.getByRole('button', { name: 'Films' }).waitFor();
    await page.getByRole('status').waitFor({ state: 'detached' });
    expect(await savedAnswers(page)).toBeGreaterThan(0);
    // Leave without signing out: the cookie is cleared, but the saved answers and the profile stay.
    await context.clearCookies();
    expect(await page.evaluate(() => localStorage.getItem('mp-last-profile'))).not.toBeNull();

    const from = front.seen.length;
    await browseAndReload(page, true);
    // The reload knew from the server alone: the refresh asked nothing about shared computers.
    const refreshes = front.seen.slice(from).filter((s) => s.url === '/api/v1/auth/refresh');
    expect(refreshes.map((s) => s.status)).toEqual([401, 200]);
    expect(refreshes[1]!.headers['x-token-transport']).toBe('cookie');
    expect(await savedAnswers(page)).toBe(0);
    expect(await page.evaluate(() => localStorage.getItem('mp-last-profile'))).toBeNull();
    expect(await page.evaluate(() => localStorage.length)).toBe(0);
    expect(await readableStorage(page)).not.toMatch(/mp[ar]_/);
    await page.getByRole('button', { name: 'Sign out' }).click();
    await page.getByRole('heading', { name: 'Sign in' }).waitFor();
    await context.close();

    // The same without the box: the answers are saved, the profile remembered, and the reload shows them.
    const ordinaryContext = await browser.newContext();
    const ordinary = await ordinaryContext.newPage();
    await browseAndReload(ordinary, false);
    expect(await savedAnswers(ordinary)).toBeGreaterThanOrEqual(3);
    expect(JSON.parse((await ordinary.evaluate(() => localStorage.getItem('mp-last-profile')))!)).toMatchObject({ username: OWNER.username.toLowerCase() });
    await ordinary.getByRole('button', { name: 'Sign out' }).click();
    await ordinary.getByRole('heading', { name: 'Sign in' }).waitFor();
    await ordinaryContext.close();
  });
});

describe("WEB-036: who's watching, against the real server", () => {
  /** Synthetic member account. Not a real account anywhere. */
  const SAM = { username: 'sam', password: 'e2e member passphrase' };
  let family: Library;
  let samProfile: components['schemas']['Profile'];
  let miaProfile: components['schemas']['Profile'];

  // A second library with two rated films: a 4-second one rated US:G, and a 3-second one rated US:R, each
  // with its own NFO. Sam is a member with all libraries; Mia is Sam's child profile, ceiling 10, given
  // only this library. The owner sets it up, through the API, as a person would.
  beforeAll(async () => {
    const folder = path.join(path.dirname(server.mediaDir), 'family');
    mkdirSync(folder, { recursive: true });
    makeClip(ffmpegPath, path.join(folder, 'kids.mkv'), 4);
    writeFileSync(path.join(folder, 'kids.nfo'), '<movie><title>E2E kids film</title><mpaa>US:G</mpaa></movie>');
    makeClip(ffmpegPath, path.join(folder, 'grown.mkv'), 3);
    writeFileSync(path.join(folder, 'grown.nfo'), '<movie><title>E2E grown-up film</title><mpaa>US:R</mpaa></movie>');
    family = await addLibrary(ownerClient, 'Family', folder);
    const user = await ownerClient.POST('/api/v1/users', { body: { ...SAM, display_name: 'Sam', role: 'member' } });
    if (!user.data) throw new Error(`Could not create Sam: ${JSON.stringify(user.error)}`);
    const userId = user.data.id;
    const child = await ownerClient.POST('/api/v1/users/{user_id}/profiles', {
      params: { path: { user_id: userId } },
      body: { name: 'Mia', is_child: true, rating_ceiling_age: 10 },
    });
    if (!child.data) throw new Error(`Could not create Mia: ${JSON.stringify(child.error)}`);
    miaProfile = child.data;
    const access = await ownerClient.PUT('/api/v1/profiles/{profile_id}/library-access', {
      params: { path: { profile_id: miaProfile.id } },
      body: { all_libraries: false, library_ids: [family.id] },
    });
    if (access.response.status >= 300) throw new Error(`Could not give Mia the library: ${JSON.stringify(access.error)}`);
    const listed = await ownerClient.GET('/api/v1/users/{user_id}/profiles', { params: { path: { user_id: userId } } });
    samProfile = listed.data!.items.find((p) => p.is_primary)!;
  });

  const focused = (page: Page) => page.evaluate(() => document.activeElement?.getAttribute('aria-label'));
  const libraryButtons = (page: Page) => page.getByRole('list', { name: 'Libraries' }).getByRole('button').allInnerTexts();

  /** The titles in Family for a sign-in made the way the picker makes it: Sam's password, naming a profile. */
  async function familyTitlesAs(profileId: string | undefined): Promise<string[]> {
    const conn = connect(server.origin);
    const tokens = await signIn(conn.client, SAM.username, SAM.password, {}, profileId);
    expect(tokens.profile_id).toBe(profileId ?? samProfile.id);
    conn.setToken(tokens.access_token);
    const items = await conn.client.GET('/api/v1/libraries/{library_id}/items', { params: { path: { library_id: family.id } } });
    await conn.client.POST('/api/v1/auth/sign-out');
    return (items.data?.items ?? []).map((i) => i.title).sort();
  }

  it("J10: a sign-in that names the kids profile reaches only the film under its ceiling; the main profile reaches both", async () => {
    expect(await familyTitlesAs(miaProfile.id)).toEqual(['E2E kids film']);
    expect(await familyTitlesAs(undefined)).toEqual(['E2E grown-up film', 'E2E kids film']);
  });

  it('asks who is watching, picks the kids profile by keyboard, keeps it after a reload, and with no PIN switches back only with the password', async () => {
    const context = await browser.newContext();
    const page = await context.newPage();
    const from = front.seen.length;
    await page.goto(`${front.origin}/`);
    await page.getByLabel('Username').fill(SAM.username);
    await page.getByLabel('Password').fill(SAM.password);
    await page.getByRole('button', { name: 'Sign in' }).click();

    // One row, focus on the first, arrows move along it, Enter picks.
    await page.getByRole('heading', { name: "Who's watching?" }).waitFor();
    expect(samProfile.name).toBe('Sam');
    expect(await focused(page)).toBe('Sam, profile, 1 of 2');
    await page.keyboard.press('ArrowRight');
    expect(await focused(page)).toBe('Mia, kids profile, 2 of 2');
    await page.keyboard.press('Enter');
    await page.getByText('Watching as Mia').waitFor();

    // One sign-in, bound to the main profile; the device then moved to Mia with the switch route
    // (SRV-037), with no PIN for going into a kids profile, and nobody was signed out.
    const signIns = front.seen.slice(from).filter((s) => s.url === '/api/v1/auth/password');
    expect(signIns.map((s) => s.status)).toEqual([200]);
    expect((JSON.parse(signIns[0]!.body!) as { profile_id?: string }).profile_id).toBeUndefined();
    const moves = front.seen.slice(from).filter((s) => s.url === '/api/v1/auth/session/profile');
    expect(moves.map((s) => [s.status, JSON.parse(s.body!)])).toEqual([[200, { profile_id: miaProfile.id }]]);
    expect(front.seen.slice(from).filter((s) => s.url === '/api/v1/auth/sign-out')).toHaveLength(0);

    // J10: in the app, Mia reaches only the library she was given. Her films are checked in the next test.
    await page.getByRole('status').waitFor({ state: 'detached' });
    expect(await libraryButtons(page)).toEqual(['Family']);

    // Remembered here: IDs and the name only. A reload stays on Mia, with no picker and no password.
    const memory = await page.evaluate(() => localStorage.getItem('mp-last-profile'));
    expect(JSON.parse(memory!)).toEqual({ username: 'sam', userId: samProfile.user_id, profileId: miaProfile.id });
    const beforeReload = front.seen.length;
    await page.reload();
    await page.getByText('Watching as Mia').waitFor();
    expect(await page.getByRole('heading', { name: "Who's watching?" }).count()).toBe(0);
    expect(front.seen.slice(beforeReload).some((s) => s.url === '/api/v1/auth/password')).toBe(false);
    await page.getByRole('status').waitFor({ state: 'detached' });

    // Mia has no PIN, so her profile can't be left with one: the account password is the way out, and
    // no other profile is named.
    await page.getByRole('button', { name: 'Switch profile' }).click();
    await page.getByRole('heading', { name: 'This profile has no PIN' }).waitFor();
    expect(await page.locator('main').innerText()).not.toContain('Sam');
    await page.getByRole('button', { name: 'Use the account password' }).click();
    await page.getByRole('heading', { name: 'Switch profile' }).waitFor();
    expect(await page.locator('main').innerText()).not.toContain('Sam');
    await page.getByLabel('Password').fill('a wrong passphrase');
    await page.getByRole('button', { name: 'Continue' }).click();
    expect(await page.getByRole('alert').innerText()).toBeTruthy();
    expect(await page.getByRole('heading', { name: "Who's watching?" }).count()).toBe(0);
    await page.getByLabel('Password').fill(SAM.password);
    await page.getByRole('button', { name: 'Continue' }).click();
    await page.getByRole('heading', { name: "Who's watching?" }).waitFor();
    expect(await focused(page)).toBe('Mia, kids profile, 2 of 2, used last time');
    await page.getByRole('button', { name: /^Sam/ }).click();
    await page.getByText('Watching as Sam').waitFor();
    await page.getByRole('status').waitFor({ state: 'detached' });

    // Sam sees both libraries. Mia's saved answers are gone from the browser.
    expect((await libraryButtons(page)).sort()).toEqual(['Family', 'Films']);
    const entries = await page.evaluate(
      () =>
        new Promise<{ scope: string }[]>((resolve, reject) => {
          const open = indexedDB.open('mp-cache');
          open.onerror = () => reject(open.error);
          open.onsuccess = () => {
            const all = open.result.transaction('entries').objectStore('entries').getAll();
            all.onsuccess = () => resolve(all.result as { scope: string }[]);
          };
        }),
    );
    expect(entries.length).toBeGreaterThan(0);
    for (const entry of entries) expect(entry.scope).not.toContain(miaProfile.id);
    expect(entries.some((e) => e.scope.includes(samProfile.id))).toBe(true);
    // No token anywhere script can read, after all that.
    const storage = await page.evaluate(() => JSON.stringify([Object.entries(localStorage), Object.entries(sessionStorage)]));
    expect(JSON.stringify(entries) + storage).not.toMatch(/mp[ar]_/);

    // Signing out forgets the remembered profile too.
    await page.getByRole('button', { name: 'Sign out' }).click();
    await page.getByRole('heading', { name: 'Sign in' }).waitFor();
    expect(await page.evaluate(() => localStorage.length)).toBe(0);
    await context.close();
  });

  it('J10, WEB-032, WEB-033, WEB-034: the kids profile browses and plays the G film, and never sees the R film: not on Home, in search, in the library, nor in any answer', async () => {
    const context = await browser.newContext();
    // The server's Content-Security-Policy (SRV-228) holds while the app browses and plays: hls.js's
    // Media Source and worker, the event channel, the lot.
    const violations = await watchCsp(context);
    const page = await context.newPage();
    // Every answer from the server's API this page receives, to check none mentions the R film.
    const bodies: Promise<string>[] = [];
    page.on('response', (response) => {
      if (new URL(response.url()).pathname.startsWith('/api/')) bodies.push(response.text().catch(() => ''));
    });
    const R = 'E2E grown-up film';
    const G = 'E2E kids film';
    await page.goto(`${front.origin}/`);
    await page.getByLabel('Username').fill(SAM.username);
    await page.getByLabel('Password').fill(SAM.password);
    await page.getByRole('button', { name: 'Sign in' }).click();
    await page.getByRole('button', { name: /^Mia, kids profile/ }).click();
    await page.getByText('Watching as Mia').waitFor();

    // Home: her one library, and the G film in Recently added; the R film nowhere.
    const recent = page.getByRole('list', { name: 'Recently added' });
    await recent.getByRole('button', { name: `${G}, film` }).waitFor();
    await page.getByRole('status').waitFor({ state: 'detached' });
    expect(await libraryButtons(page)).toEqual(['Family']);
    expect(await recent.getByRole('button').count()).toBe(1);
    expect(await page.locator('main').innerText()).not.toContain(R);

    // Search for what both titles share: only the G film comes back.
    const fromSearch = front.seen.length;
    const search = page.getByRole('combobox', { name: 'Search' });
    await search.fill('E2E');
    await search.press('Enter');
    const films = page.getByRole('group', { name: 'Films, 1 result' });
    await films.waitFor();
    expect(await films.getByRole('option').allInnerTexts()).toEqual([expect.stringContaining(G)]);
    expect(await page.locator('main').innerText()).not.toContain(R);
    expect(front.seen.slice(fromSearch).some((s) => s.url.startsWith('/api/v1/search?q=E2E'))).toBe(true);
    await search.press('Escape');
    await films.waitFor({ state: 'detached' });
    await recent.waitFor();

    // The library: one card, the G film. Arrow keys and Enter open it, as a TV remote would.
    await page.getByRole('list', { name: 'Libraries' }).getByRole('button', { name: 'Family' }).click();
    const grid = page.getByRole('list', { name: 'Family' });
    await grid.waitFor();
    expect(await grid.getByRole('button').count()).toBe(1);
    expect(await page.locator('main').innerText()).not.toContain(R);
    await grid.getByRole('button').focus();
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('Enter');

    // Details: the version's picture and sound before Play, then real pictures from her own sign-in.
    await page.getByRole('heading', { name: G, exact: true }).waitFor();
    const version = await page.getByRole('group', { name: 'Version' }).innerText();
    expect(version).toContain('h264, 320 × 180');
    expect(version).toContain('aac, stereo');
    // No path for someone who isn't an admin.
    expect(version).not.toContain('.mkv');
    const fromPlay = front.seen.length;
    await page.getByRole('button', { name: 'Play' }).click();
    await page.waitForFunction(
      () => {
        const v = document.querySelector('video');
        return !!v && v.currentTime > 1.5 && v.getVideoPlaybackQuality().totalVideoFrames > 24 && !v.paused;
      },
      undefined,
      { timeout: 90_000 },
    );
    const started = front.seen.slice(fromPlay).filter((s) => s.method === 'POST' && s.url === '/api/v1/playback/sessions');
    expect(started.map((s) => s.status)).toEqual([201]);
    await page.getByRole('button', { name: 'Stop and go back' }).click();
    await page.getByRole('heading', { name: G, exact: true }).waitFor();

    // Asked directly for the R film's page, as a deep link would, Mia's sign-in gets "no such item".
    const conn = connect(server.origin);
    const owner = await signIn(conn.client, OWNER.username, OWNER.password);
    conn.setToken(owner.access_token);
    const all = await conn.client.GET('/api/v1/libraries/{library_id}/items', { params: { path: { library_id: family.id } } });
    const rFilm = all.data!.items.find((i) => i.title === R)!;
    expect(rFilm).toBeTruthy();
    const kid = connect(server.origin);
    kid.setToken((await signIn(kid.client, SAM.username, SAM.password, {}, miaProfile.id)).access_token);
    const deep = await kid.client.GET('/api/v1/items/{item_id}', { params: { path: { item_id: rFilm.id } } });
    expect(deep.response.status).toBe(404);
    await kid.client.POST('/api/v1/auth/sign-out');
    await conn.client.POST('/api/v1/auth/sign-out');

    // Not one answer the app was given mentions the R film.
    const texts = await Promise.all(bodies);
    expect(texts.length).toBeGreaterThan(5);
    for (const text of texts) expect(text).not.toContain(R);
    expect(violations).toEqual([]);
    await context.close();
  });
});
