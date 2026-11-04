import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { findDrift } from '@ds/tokens/drift';
import { describe, expect, it } from 'vitest';

const WEB = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const TOKENS = path.resolve(WEB, '../tokens');

describe('WEB-006: generated tokens reach the web build', () => {
  it('the generated CSS and TS match tokens/src (this fails on drift)', async () => {
    expect(await findDrift(), 'Run: pnpm --dir tokens run build').toEqual([]);
  });

  it('a change to one source token reaches the built CSS, with no hand edits', () => {
    const tmp = fs.mkdtempSync(path.join(process.env['TMPDIR'] ?? os.tmpdir(), 'token-flow-'));
    try {
      // Build output is left behind; packages inside node_modules keep their own dist folders.
      const skip = /(^|\/)(dist|\.tool-build|\.build)(\/|$)/;
      const keep = (rel: string) => rel.includes('node_modules') || !skip.test(rel);
      const copy = (from: string, to: string) =>
        fs.cpSync(from, to, { recursive: true, verbatimSymlinks: true, filter: (f) => keep(path.relative(from, f)) });
      copy(TOKENS, path.join(tmp, 'tokens'));
      copy(WEB, path.join(tmp, 'web'));

      const OLD = '--focus-ring-width: 2px';
      const NEW = '--focus-ring-width: 7px';
      const src = path.join(tmp, 'tokens/src/system/focus.tokens.json');
      const json = JSON.parse(fs.readFileSync(src, 'utf8')) as { focus: { ring: { width: { $value: { value: number } } } } };
      expect(json.focus.ring.width.$value.value).toBe(2);
      json.focus.ring.width.$value.value = 7;
      fs.writeFileSync(src, JSON.stringify(json));

      execFileSync('pnpm', ['run', 'build'], { cwd: path.join(tmp, 'web'), stdio: 'pipe' });

      const assets = path.join(tmp, 'web/apps/browser/dist/assets');
      const css = fs.readdirSync(assets).filter((f) => f.endsWith('.css')).map((f) => fs.readFileSync(path.join(assets, f), 'utf8')).join('\n');
      const squeeze = (s: string) => s.replace(/\s+/g, '').replace(/;$/, '');
      expect(squeeze(css)).toContain(squeeze(NEW));
      expect(squeeze(css)).not.toContain(squeeze(OLD));
    } finally {
      fs.rmSync(tmp, { recursive: true, force: true });
    }
  });
});
