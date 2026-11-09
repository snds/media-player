// WEB-006, DS-005: Warm Cinema's tokens reach the web build with no hand edits. The generated CSS is checked
// in, so this fails when it no longer matches warm-cinema/tokens.json, and a token changed in the source
// shows up in the built app.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { findDrift } from '@web/tokens/generate';
import { describe, expect, it } from 'vitest';

const WEB = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');

describe('WEB-006: generated tokens reach the web build', () => {
  it('the generated CSS and TS match warm-cinema/tokens.json (this fails on drift)', () => {
    expect(findDrift(), 'Run: pnpm --filter @web/tokens run build').toEqual([]);
  });

  it('a hand edit to the generated CSS counts as drift', () => {
    const tmp = fs.mkdtempSync(path.join(process.env['TMPDIR'] ?? os.tmpdir(), 'token-drift-'));
    try {
      const root = path.join(tmp, 'tokens');
      fs.cpSync(path.join(WEB, 'packages/tokens'), root, { recursive: true, filter: (f) => !f.includes('node_modules') });
      const css = path.join(root, 'generated/tokens.css');
      fs.writeFileSync(css, fs.readFileSync(css, 'utf8').replace('--radius-md: 12px;', '--radius-md: 4px;'));
      expect(findDrift(root)).toEqual(['generated/tokens.css']);
    } finally {
      fs.rmSync(tmp, { recursive: true, force: true });
    }
  });

  it('a change to one source token reaches the built CSS, with no hand edits', () => {
    const tmp = fs.mkdtempSync(path.join(process.env['TMPDIR'] ?? os.tmpdir(), 'token-flow-'));
    try {
      // Build output is left behind; packages inside node_modules keep their own dist folders.
      const skip = /(^|\/)(dist|\.tool-build|\.build)(\/|$)/;
      const keep = (rel: string) => rel.includes('node_modules') || !skip.test(rel);
      fs.cpSync(WEB, path.join(tmp, 'web'), { recursive: true, verbatimSymlinks: true, filter: (f) => keep(path.relative(WEB, f)) });

      const OLD = '--radius-md: 12px';
      const NEW = '--radius-md: 7px';
      const src = path.join(tmp, 'web/packages/tokens/warm-cinema/tokens.json');
      const json = JSON.parse(fs.readFileSync(src, 'utf8')) as { radius: { tokens: { name: string; value: string }[] } };
      const md = json.radius.tokens.find((t) => t.name === 'radius-md')!;
      expect(md.value).toBe('12px');
      md.value = '7px';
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
