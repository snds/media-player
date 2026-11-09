// WEB-054, WEB-055 end to end: the player's subtitle menu against the real server (SRV-100), in headless
// Chromium. A film with English subtitles in a file beside it, and a French file that can't be read. The
// owner plays it, picks English and sees a cue on the video in the style saved on the server; picks French
// and is told in plain words why it can't be shown; sees the style change when another device saves one;
// then turns subtitles off.
//
// Needs what browse-to-play.e2e.test.ts needs: the server binary, the LGPL FFmpeg and Playwright's Chromium.
//   pnpm --filter @web/e2e exec vitest run --config vitest.e2e.config.ts src/subtitles.e2e.test.ts
import { rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { chromium, type Browser, type Page } from 'playwright-core';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { ApiClient } from '@web/api';
import { startFront, type Front } from './front';
import { addLibrary, buildApp, claim, ffmpegTools, makeClip, OWNER, serverBinary, startServer, type RunningServer } from './server';

const FILM = 'E2E subtitles film';
const CUE = 'A line to read.';

let server: RunningServer;
let front: Front;
let browser: Browser;
let appDir: string;
let owner: ApiClient;
let profileId: string;

beforeAll(async () => {
  const { ffmpeg, ffprobe } = ffmpegTools();
  appDir = await buildApp('mp-e2e-subtitles-');
  server = await startServer(serverBinary(), ffprobe, appDir);
  try {
    owner = (await claim(server)).client;
    profileId = (await owner.GET('/api/v1/auth/session')).data!.profile.id;
    makeClip(ffmpeg, path.join(server.mediaDir, 'subs.mkv'), 120);
    writeFileSync(path.join(server.mediaDir, 'subs.nfo'), `<movie><title>${FILM}</title><mpaa>US:G</mpaa></movie>`);
    writeFileSync(path.join(server.mediaDir, 'subs.en.srt'), `1\n00:00:00,200 --> 00:01:59,000\n${CUE}\n`);
    // A WebVTT file with no WEBVTT line: the server can't read it, and answers 409 SUBTITLE.UNREADABLE.
    writeFileSync(path.join(server.mediaDir, 'subs.fr.vtt'), 'These are not subtitles.\n');
    await addLibrary(owner, 'Films', server.mediaDir);
    // The owner's saved style, as Settings on any device would keep it.
    const saved = await owner.PUT('/api/v1/profiles/{profile_id}/settings', {
      params: { path: { profile_id: profileId } },
      body: { version: 1, subtitles: { size: 'large', colour: 'yellow', background: 'solid', edge: 'outline' } } as never,
    });
    if (!saved.data) throw new Error(`Could not save the style: ${JSON.stringify(saved.error)}`);
    front = await startFront(server.origin);
    const executablePath = process.env['E2E_CHROMIUM'];
    browser = await chromium.launch({ headless: true, args: ['--autoplay-policy=no-user-gesture-required'], ...(executablePath ? { executablePath } : {}) });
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

/** What the video shows now: the text of each showing track's active cues, and how many tracks show. */
const onScreen = (page: Page) =>
  page.locator('video').evaluate((v: HTMLVideoElement) => {
    const showing = [...v.textTracks].filter((t) => t.mode === 'showing');
    return {
      showing: showing.length,
      cues: showing.flatMap((t) => [...(t.activeCues ?? [])].map((c) => (c as VTTCue).text)),
    };
  });

const dataset = (page: Page) => page.locator('video').evaluate((v: HTMLVideoElement) => ({ ...v.dataset }));

describe('WEB-054, WEB-055: subtitles in the web player, against the real server', () => {
  let page: Page;

  it('lists the tracks by name, and a pick shows its cue on the video in the saved style', async () => {
    page = await (await browser.newContext()).newPage();
    await page.goto(`${front.origin}/`);
    await page.getByLabel('Username').fill(OWNER.username);
    await page.getByLabel('Password').fill(OWNER.password);
    await page.getByRole('button', { name: 'Sign in' }).click();
    await page.getByRole('list', { name: 'Libraries' }).getByRole('button', { name: 'Films' }).click();
    await page.getByRole('list', { name: 'Films' }).getByRole('button', { name: new RegExp(`^${FILM}, film`) }).click();
    await page.getByRole('button', { name: 'Play' }).click();
    await page.waitForFunction(() => {
      const v = document.querySelector('video');
      return !!v && !v.paused && v.currentTime > 0.5;
    }, undefined, { timeout: 30_000 });

    const menu = page.getByLabel('Subtitles', { exact: true });
    // No subtitle language saved, and neither is forced: nothing shows at first.
    expect(await menu.inputValue()).toBe('off');
    expect(await menu.locator('option').allTextContents()).toEqual(['Off', 'English', 'French']);
    expect(await onScreen(page)).toEqual({ showing: 0, cues: [] });

    await menu.selectOption({ label: 'English' });
    await expect.poll(() => onScreen(page), { timeout: 10_000 }).toEqual({ showing: 1, cues: [CUE] });
    // The saved style, on the video for ::cue, drawn with Cinema's tokens.
    expect(await dataset(page)).toMatchObject({ theme: 'cinema', cueSize: 'large', cueColour: 'yellow', cueBackground: 'solid', cueEdge: 'outline' });
    // The page follows this headless browser's light setting (Matinee), but the video, which the cues take
    // their tokens from, has Cinema's: yellow is Cinema's warning, not Matinee's dark olive.
    const tokens = await page.locator('video').evaluate((v) => ({
      page: getComputedStyle(document.documentElement).getPropertyValue('--warning').trim(),
      video: getComputedStyle(v).getPropertyValue('--warning').trim(),
    }));
    expect(tokens).toEqual({ page: '#76601a', video: '#ead37a' });
  });

  it("says in plain words beside the menu why a track can't be shown", async () => {
    const menu = page.getByLabel('Subtitles', { exact: true });
    await menu.selectOption({ label: 'French' });
    const said = page.getByRole('alert').filter({ hasText: "These subtitles couldn't be read on the server, so they can't be shown." });
    await said.waitFor();
    expect(await menu.getAttribute('aria-describedby')).toContain((await said.getAttribute('id'))!);
    expect(await onScreen(page)).toEqual({ showing: 0, cues: [] });
  });

  it("takes another device's saved style at once, through profile.settings_changed", async () => {
    await page.getByLabel('Subtitles', { exact: true }).selectOption({ label: 'English' });
    await expect.poll(() => onScreen(page), { timeout: 10_000 }).toEqual({ showing: 1, cues: [CUE] });
    // Another device (the setup device's sign-in) saves a new style, moving them to the top.
    const current = (await owner.GET('/api/v1/profiles/{profile_id}/settings', { params: { path: { profile_id: profileId } } })).data!;
    const saved = await owner.PUT('/api/v1/profiles/{profile_id}/settings', {
      params: { path: { profile_id: profileId } },
      body: { ...current, subtitles: { size: 'small', colour: 'cyan', background: 'none', edge: 'none', position: 'top' } } as never,
    });
    expect(saved.response.status).toBe(200);
    await expect.poll(() => dataset(page), { timeout: 10_000 }).toMatchObject({ cueSize: 'small', cueColour: 'cyan', cuePosition: 'top' });
    // The cue moved to the first line from the top.
    const line = await page.locator('video').evaluate((v: HTMLVideoElement) => {
      const track = [...v.textTracks].find((t) => t.mode === 'showing')!;
      return (track.cues![0] as VTTCue).line;
    });
    expect(line).toBe(0);
  });

  it('turns subtitles off', async () => {
    await page.getByLabel('Subtitles', { exact: true }).selectOption('off');
    await expect.poll(() => onScreen(page), { timeout: 5_000 }).toEqual({ showing: 0, cues: [] });
    expect(await page.locator('video track').count()).toBe(0);
  });
});
