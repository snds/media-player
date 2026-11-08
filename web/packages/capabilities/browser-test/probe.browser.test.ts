// WEB-014 in a real browser: the probe runs in headless Chromium, through the real browserEnv().
// Run with `pnpm --filter @web/capabilities run test:browser`. It needs a Playwright Chromium:
//   pnpm --filter @web/capabilities exec playwright-core install chromium-headless-shell
// Set PROBE_REPORT_OUT to a folder to also save the report there, for checking against the Rust type.
import { writeFileSync } from 'node:fs';
import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import { chromium, type Browser } from 'playwright-core';
import { build } from 'vite';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { DeviceCaps } from '../src/caps';
import * as caps from '../src/caps';

async function bundle(): Promise<string> {
  const result = await build({
    configFile: false,
    logLevel: 'silent',
    build: {
      write: false,
      minify: false,
      lib: { entry: new URL('../src/index.ts', import.meta.url).pathname, formats: ['iife'], name: 'WebCaps' },
    },
  });
  const outputs = (Array.isArray(result) ? result : [result]) as { output: { type: string; code?: string }[] }[];
  const chunk = outputs.flatMap((o) => o.output).find((o) => o.type === 'chunk');
  if (!chunk?.code) throw new Error('no bundle');
  return chunk.code;
}

let server: Server;
let browser: Browser;
let report: DeviceCaps;

beforeAll(async () => {
  const code = await bundle();
  server = createServer((req, res) => {
    if (req.url === '/caps.js') {
      res.writeHead(200, { 'content-type': 'text/javascript' }).end(code);
    } else {
      res.writeHead(200, { 'content-type': 'text/html' }).end('<!doctype html><script src="/caps.js"></script>');
    }
  });
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address() as AddressInfo;
  browser = await chromium.launch({ headless: true });
  const page = await browser.newPage();
  await page.goto(`http://127.0.0.1:${port}/`);
  report = (await page.evaluate(async () => {
    const lib = (window as unknown as { WebCaps: typeof import('../src/index') }).WebCaps;
    return lib.probeBrowser(await lib.browserEnv());
  })) as DeviceCaps;
  if (process.env.PROBE_REPORT_OUT) {
    writeFileSync(`${process.env.PROBE_REPORT_OUT}/headless-chromium.json`, JSON.stringify(report, null, 2));
  }
}, 120_000);

afterAll(async () => {
  await browser?.close();
  await new Promise((resolve) => server?.close(resolve));
});

describe('probeBrowser in headless Chromium', () => {
  it('reports a web app with an MSE engine first', () => {
    expect(report.schema_version).toBe(caps.CAPS_SCHEMA_VERSION);
    expect(report.surface).toBe('web');
    expect(report.device_class).toBe('App');
    expect(report.engines.length).toBeGreaterThanOrEqual(1);
    expect(report.engines.length).toBeLessThanOrEqual(8);
    expect(report.engines[0]!.engine).toBe('mse');
  });

  it('finds the codecs every Chromium build has: VP8, VP9 and Opus', () => {
    const mse = report.engines[0]!;
    const codecs = mse.video.filter((f) => f.state === 'Yes').map((f) => f.codec);
    expect(codecs).toEqual(expect.arrayContaining(['Vp8', 'Vp9']));
    expect(mse.audio_decode.map((f) => f.value)).toContain('Opus');
    expect(mse.containers.map((c) => c.value)).toEqual(expect.arrayContaining(['FragmentedMp4Hls', 'WebM']));
  });

  it('claims nothing a browser cannot do', () => {
    for (const engine of report.engines) {
      expect(engine.containers.map((c) => c.value)).not.toContain('Matroska');
      expect(engine.matroska_stream.reads.state).toBe('No');
      expect(engine.client_tone_map).toEqual([]);
      for (const a of engine.audio_decode) expect(['TrueHd', 'Dts']).not.toContain(a.value);
    }
    expect(report.audio_out.passthrough).toEqual([]);
    expect(report.display.converts_hdr_for_sdr.state).toBe('Unknown');
  });

  it('uses only values the Rust enums have', () => {
    const allowed = new Set<string>([...caps.CONTAINER, ...caps.VIDEO_CODEC, ...caps.AUDIO_CODEC, ...caps.SUB_FORMAT]);
    for (const engine of report.engines) {
      for (const v of [...engine.containers, ...engine.audio_decode, ...engine.subtitle_render]) {
        expect(allowed.has(v.value)).toBe(true);
        expect(caps.TRI).toContain(v.state);
      }
      for (const f of engine.video) expect(caps.DECODE_PATH).toContain(f.path);
    }
    expect(report.display.current.width).toBeGreaterThan(0);
    expect(Number.isInteger(report.display.current.refresh.num)).toBe(true);
  });
});
