// WEB-007: the browser app's download budgets (engineering/surfaces/web.md, "Initial JS (gzipped) ≤ 180 KB").
// The app is built here, in memory, and the test fails when the first download grows past its budget, when
// hls.js or the capability probe slips into it, or when Vite reports a dynamic import that splits nothing.
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';
import { build, createLogger, type Rollup } from 'vite';
import { beforeAll, describe, expect, it } from 'vitest';

const WEB = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const APP = path.join(WEB, 'apps/browser');

/** Bytes, gzipped. 1 KB is counted as 1,000 bytes, the stricter reading. */
export const BUDGETS = {
  /** Every script the page loads before anything is pressed: the entry and what it imports. */
  initialJs: 180_000,
  /** Any one chunk loaded later, such as hls.js on the first play. */
  lazyChunk: 200_000,
} as const;
// The TV budget (220 KB) waits for the TV build target (TVW-005); there is no TV build to measure yet.

/** Code that must load only when needed, never in the first download. */
const LAZY_ONLY = [
  { name: 'hls.js', test: /[\\/]node_modules[\\/](\.pnpm[\\/]hls\.js@[^\\/]+[\\/]node_modules[\\/])?hls\.js[\\/]/ },
  { name: '@web/capabilities', test: /[\\/]packages[\\/]capabilities[\\/]src[\\/]/ },
  // Search (WEB-035) is fetched after sign-in, so the sign-in page doesn't carry it.
  { name: 'search', test: /[\\/]apps[\\/]browser[\\/]src[\\/](SearchBox\.tsx|search\.ts)$/ },
  // WEB-018: the component library is used only by screens fetched when opened (pairing, the code page,
  // the admin screens), so Ark UI, its Zag.js machines and our components on them stay out of sign-in.
  { name: 'Ark UI', test: /[\\/]@ark-ui[\\/]solid[\\/]/ },
  { name: 'Zag.js', test: /[\\/]@zag-js[\\/]/ },
  { name: 'the Dialog component', test: /[\\/]packages[\\/]ui[\\/]src[\\/]Dialog\.tsx$/ },
  { name: 'the form field components', test: /[\\/]packages[\\/]ui[\\/]src[\\/]Field\.tsx$/ },
  // WEB-037: Settings is fetched when opened, with its rules and style sheet.
  { name: 'the Settings screen', test: /[\\/]apps[\\/]browser[\\/]src[\\/](SettingsScreen\.tsx|settings\.ts)$/ },
  // WEB-036: PIN entry, the outside-viewing-hours screen and Profiles and PINs are each fetched when needed.
  { name: 'PIN entry', test: /[\\/]apps[\\/]browser[\\/]src[\\/](PinDialog\.tsx|pin-entry\.ts)$/ },
  { name: 'the outside-viewing-hours screen', test: /[\\/]apps[\\/]browser[\\/]src[\\/](OutsideHoursScreen\.tsx|viewing-hours\.ts)$/ },
  { name: 'Profiles and PINs', test: /[\\/]apps[\\/]browser[\\/]src[\\/](ProfilesAdminScreen\.tsx|profile-admin\.ts)$/ },
  // WEB-054, WEB-055: the player's subtitle menu is fetched only when a film with subtitles starts.
  { name: 'the subtitle menu', test: /[\\/]apps[\\/]browser[\\/]src[\\/](SubtitleMenu\.tsx|subtitles\.ts|subtitle-style\.css)$/ },
  // WEB-080: Fix match is for admins, fetched when its dialog opens on a details page.
  { name: 'Fix match', test: /[\\/]apps[\\/]browser[\\/]src[\\/](FixMatchDialog\.tsx|fix-match\.ts|fix-match\.css)$/ },
];

type Chunk = Rollup.OutputChunk;

let chunks: Chunk[];
let assets: Rollup.OutputAsset[];
let html: string;
let warnings: string[];

beforeAll(async () => {
  warnings = [];
  const logger = createLogger('warn', { allowClearScreen: false });
  const warn = logger.warn.bind(logger);
  logger.warn = (msg, options) => {
    warnings.push(msg);
    warn(msg, options);
  };
  const result = await build({
    root: APP,
    configFile: path.join(APP, 'vite.config.ts'),
    customLogger: logger,
    logLevel: 'warn',
    build: { write: false },
  });
  const outputs = (Array.isArray(result) ? result : [result]) as Rollup.RollupOutput[];
  const files = outputs.flatMap((o) => o.output);
  assets = files.filter((f): f is Rollup.OutputAsset => f.type === 'asset');
  chunks = files.filter((f): f is Chunk => f.type === 'chunk');
  const page = files.find((f) => f.fileName === 'index.html');
  if (!page || page.type !== 'asset') throw new Error('The build made no index.html.');
  html = String(page.source);
}, 120_000);

const gz = (chunk: Chunk) => gzipSync(chunk.code, { level: 9 }).length;

/** The scripts index.html loads, and everything they import statically. */
function initialChunks(): Chunk[] {
  const byName = new Map(chunks.map((c) => [c.fileName, c]));
  const named = [...html.matchAll(/<(?:script[^>]*\bsrc|link[^>]*\brel="modulepreload"[^>]*\bhref)="\/?([^"]+\.js)"/g)].map((m) => m[1]!);
  const seen = new Set<string>();
  const visit = (name: string) => {
    if (seen.has(name)) return;
    const chunk = byName.get(name);
    if (!chunk) throw new Error(`index.html loads ${name}, which the build didn't make.`);
    seen.add(name);
    chunk.imports.forEach(visit);
  };
  named.forEach(visit);
  return [...seen].map((n) => byName.get(n)!);
}

describe('WEB-007: download budgets for the browser app', () => {
  it('finds the entry script in index.html', () => {
    const initial = initialChunks();
    expect(initial.some((c) => c.isEntry)).toBe(true);
  });

  it(`keeps the first download within ${BUDGETS.initialJs / 1000} KB gzipped`, () => {
    const initial = initialChunks();
    const total = initial.reduce((sum, c) => sum + gz(c), 0);
    const detail = initial.map((c) => `${c.fileName}: ${gz(c)} B`).join(', ');
    expect(total, `Initial JS is ${total} B gzipped (${detail}).`).toBeLessThanOrEqual(BUDGETS.initialJs);
  });

  it(`keeps each chunk loaded later within ${BUDGETS.lazyChunk / 1000} KB gzipped`, () => {
    const initial = new Set(initialChunks().map((c) => c.fileName));
    const later = chunks.filter((c) => !initial.has(c.fileName));
    expect(later.length).toBeGreaterThan(0);
    for (const c of later) expect(gz(c), `${c.fileName} is ${gz(c)} B gzipped.`).toBeLessThanOrEqual(BUDGETS.lazyChunk);
  });

  for (const lazy of LAZY_ONLY) {
    it(`leaves ${lazy.name} out of the first download, for a later chunk`, () => {
      const inFirst = initialChunks().filter((c) => c.moduleIds.some((id) => lazy.test.test(id)));
      expect(inFirst.map((c) => c.fileName)).toEqual([]);
      expect(chunks.some((c) => c.moduleIds.some((id) => lazy.test.test(id)))).toBe(true);
    });
  }

  it('has no dynamic import that splits nothing, because the same module is also imported statically', () => {
    expect(warnings.filter((w) => w.includes('INEFFECTIVE_DYNAMIC_IMPORT') || /dynamic import will not move/i.test(w))).toEqual([]);
  });
});

describe("DS-005: Warm Cinema's fonts are our own files, fetched only when text needs them", () => {
  const css = () => assets.filter((a) => a.fileName.endsWith('.css')).map((a) => String(a.source)).join('\n');
  const fonts = () => assets.filter((a) => /\.woff2$/.test(a.fileName));

  it('declares the three families from files the build wrote', () => {
    for (const family of ['DM Serif Display', 'DM Sans', 'DM Mono']) expect(css()).toContain(family);
    const urls = [...css().matchAll(/url\(\s*["']?\/?([^"')]+\.woff2)/g)].map((m) => m[1]!);
    expect(urls.length).toBeGreaterThan(5);
    const written = new Set(fonts().map((f) => f.fileName));
    for (const u of urls) expect(written, u).toContain(u);
  });

  it('never loads a font from another site, and never inlines one (the server allows font-src self only)', () => {
    expect(css()).not.toMatch(/fonts\.(googleapis|gstatic)\.com|@import\s+url\(\s*["']?https?:/);
    expect(css()).not.toMatch(/url\(\s*["']?(https?:|data:)[^)]*\)\s*format\(\s*["']?woff/);
  });

  it('carries only the weights the system uses', () => {
    const faces = [...css().matchAll(/@font-face\s*\{([^}]*)\}/g)].map((m) => m[1]!);
    const weights = (family: string) =>
      [...new Set(faces.filter((f) => f.includes(family)).map((f) => /font-weight:\s*(\d+)/.exec(f)?.[1]))].sort();
    expect(weights('DM Serif Display')).toEqual(['400']);
    expect(weights('DM Sans')).toEqual(['400', '500', '700']);
    expect(weights('DM Mono')).toEqual(['400', '500']);
    expect(faces.some((f) => /font-style:\s*italic/.test(f))).toBe(false);
  });

  it("doesn't preload a font, so none is in the first download before text asks for it", () => {
    expect(html).not.toMatch(/rel="preload"[^>]*\bas="font"|\.woff2/);
  });
});
