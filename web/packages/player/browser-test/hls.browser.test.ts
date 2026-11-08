// WEB-051 in a real browser: HlsAdapter in headless Chromium, held to the PlayerAdapter contract while it
// plays a synthetic 8 s HLS clip (fixtures/clip, made by make-clip.sh). hls.js runs over MSE here.
// Run with `pnpm --filter @web/player run test:browser`, after installing Playwright's Chromium:
//   pnpm --filter @web/player exec playwright-core install chromium-headless-shell
import { readFileSync } from 'node:fs';
import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import { chromium, type Browser, type Page } from 'playwright-core';
import { build } from 'vite';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { MediaRef, PlayerAdapter, PlayerEvent, PlayerListener } from '../src/adapter';
import { adapterContract } from '../src/contract';

const CLIP = new URL('./fixtures/clip/', import.meta.url);
const TYPES: Record<string, string> = {
  m3u8: 'application/vnd.apple.mpegurl',
  mp4: 'video/mp4',
  m4s: 'video/iso.segment',
};

async function bundle(): Promise<string> {
  const result = await build({
    configFile: false,
    logLevel: 'silent',
    build: {
      write: false,
      minify: false,
      lib: { entry: new URL('./page.ts', import.meta.url).pathname, formats: ['iife'], name: 'PlayerPage' },
    },
  });
  const outputs = (Array.isArray(result) ? result : [result]) as { output: { type: string; code?: string }[] }[];
  const chunk = outputs.flatMap((o) => o.output).find((o) => o.type === 'chunk');
  if (!chunk?.code) throw new Error('no bundle');
  return chunk.code;
}

let server: Server;
let base: string;
let browser: Browser;
let page: Page;
const listeners = new Map<number, Set<PlayerListener>>();
/** Segment requests seen, for checking headers. */
const requests: { url: string; headers: Record<string, string | string[] | undefined> }[] = [];

beforeAll(async () => {
  const code = await bundle();
  server = createServer((req, res) => {
    const url = req.url ?? '/';
    if (url === '/page.js') return res.writeHead(200, { 'content-type': 'text/javascript' }).end(code);
    if (url.startsWith('/clip/')) {
      requests.push({ url, headers: req.headers });
      const name = url.slice('/clip/'.length);
      if (!/^[\w.]+$/.test(name)) return res.writeHead(404).end();
      try {
        const body = readFileSync(new URL(name, CLIP));
        return res.writeHead(200, { 'content-type': TYPES[name.split('.').pop()!] ?? 'application/octet-stream' }).end(body);
      } catch {
        return res.writeHead(404).end();
      }
    }
    res.writeHead(200, { 'content-type': 'text/html' }).end('<!doctype html><body><script src="/page.js"></script></body>');
  });
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  base = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
  browser = await chromium.launch({ headless: true, args: ['--autoplay-policy=no-user-gesture-required'] });
  page = await browser.newPage();
  await page.exposeFunction('__playerEvent', (id: number, event: PlayerEvent) => {
    for (const l of listeners.get(id) ?? []) l(event);
  });
  await page.goto(`${base}/`);
}, 120_000);

afterAll(async () => {
  await browser?.close();
  await new Promise((resolve) => server?.close(resolve));
});

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/** A PlayerAdapter in Node whose every call runs on the HlsAdapter in the page, in order. */
class RemoteAdapter implements PlayerAdapter {
  pending: Promise<unknown> = Promise.resolve();
  constructor(
    readonly id: string,
    readonly pageId: number,
  ) {}
  private run(method: string, args: unknown[]) {
    const call = this.pending.then(() =>
      page.evaluate(([id, m, a]) => window.P.call(id, m, a), [this.pageId, method, args] as const),
    );
    this.pending = call.catch(() => undefined);
    return call;
  }
  async capabilities(): Promise<never> {
    throw new Error('not used here');
  }
  load(...args: Parameters<PlayerAdapter['load']>) {
    return this.run('load', args.filter((a) => a !== undefined)) as Promise<void>;
  }
  play() {
    return this.run('play', []) as Promise<void>;
  }
  pause() { void this.run('pause', []); }
  seek(toMs: number) { void this.run('seek', [toMs]); }
  selectAudio(t: string) { void this.run('selectAudio', [t]); }
  selectSubtitle(t: string | null) { void this.run('selectSubtitle', [t]); }
  setSubtitleOffset(ms: number) { void this.run('setSubtitleOffset', [ms]); }
  setRate(r: number) { void this.run('setRate', [r]); }
  setAudioDelay(ms: number) { void this.run('setAudioDelay', [ms]); }
  stop() { void this.run('stop', []); }
  subscribe(listener: PlayerListener) {
    const set = listeners.get(this.pageId) ?? new Set();
    listeners.set(this.pageId, set);
    set.add(listener);
    return () => set.delete(listener);
  }
}

async function remote(): Promise<RemoteAdapter> {
  const { id, mode } = await page.evaluate(() => window.P.create(false));
  return new RemoteAdapter(mode, id);
}

const clip = (headers?: Record<string, string>): MediaRef => ({
  url: `${base}/clip/master.m3u8`,
  kind: 'hls',
  ...(headers ? { headers } : {}),
});

adapterContract('HlsAdapter (hls.js) in headless Chromium', async () => {
  const adapter = await remote();
  return {
    adapter,
    source: clip(),
    durationMs: 8000,
    wait: async (ms) => {
      await adapter.pending;
      await sleep(ms);
    },
    now: () => Date.now(),
    dispose: async () => {
      await adapter.pending;
      await page.evaluate((id) => window.P.dispose(id), adapter.pageId);
    },
  };
});

describe('HlsAdapter in headless Chromium', () => {
  it('uses hls.js over MSE outside Safari', async () => {
    const adapter = await remote();
    expect(adapter.id).toBe('mse');
    await page.evaluate((id) => window.P.dispose(id), adapter.pageId);
  });

  it('decodes real pictures and reports them in stats', async () => {
    const adapter = await remote();
    const stats: PlayerEvent[] = [];
    adapter.subscribe((e) => e.type === 'stats' && stats.push(e));
    await adapter.load(clip(), 0);
    await adapter.play();
    await sleep(2600);
    const video = await page.evaluate((id) => window.P.video(id), adapter.pageId);
    expect(video).toMatchObject({ width: 192, height: 108, paused: false });
    expect(video.time).toBeGreaterThan(1.5);
    expect(video.decoded).toBeGreaterThan(24);
    const last = stats.at(-1);
    expect(last?.type === 'stats' && last.stats).toMatchObject({ width: 192, height: 108 });
    adapter.stop();
    await adapter.pending;
    await page.evaluate((id) => window.P.dispose(id), adapter.pageId);
  });

  it('sends the given headers with every playlist and segment request', async () => {
    const adapter = await remote();
    const from = requests.length;
    await adapter.load(clip({ authorization: 'Bearer test-token-1' }), 0);
    const seen = requests.slice(from);
    expect(seen.map((r) => r.url)).toEqual(expect.arrayContaining(['/clip/master.m3u8', '/clip/media.m3u8', '/clip/init.mp4']));
    for (const r of seen) expect(r.headers.authorization).toBe('Bearer test-token-1');
    await page.evaluate((id) => window.P.dispose(id), adapter.pageId);
  });

  it('rejects a load of a missing playlist, with a fatal error event and the error state', async () => {
    const adapter = await remote();
    const events: PlayerEvent[] = [];
    adapter.subscribe((e) => events.push(e));
    const missing: MediaRef = { url: `${base}/clip/missing.m3u8`, kind: 'hls' };
    await expect(adapter.load(missing, 0)).rejects.toThrow(/HLS\.NETWORKERROR\.MANIFESTLOADERROR/);
    expect(events).toContainEqual(expect.objectContaining({ type: 'error', error: expect.objectContaining({ fatal: true }) }));
    expect(events.filter((e) => e.type === 'state').at(-1)).toEqual({ type: 'state', state: 'error' });
    await page.evaluate((id) => window.P.dispose(id), adapter.pageId);
  });
});
