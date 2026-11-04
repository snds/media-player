import { createRequire } from 'node:module';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { cssVars, dsTokens } from '@ds/tokens';
import { describe, expect, it } from 'vitest';

const here = path.dirname(fileURLToPath(import.meta.url));
const hello = fs.readFileSync(path.join(here, 'hello.css'), 'utf8');
const tokensCss = fs.readFileSync(createRequire(import.meta.url).resolve('@ds/tokens/tokens.css'), 'utf8');

describe('hello.css', () => {
  it('uses tokens, and each one exists in the generated tokens.css', () => {
    const used = [...hello.matchAll(/var\((--[\w-]+)\)/g)].map((m) => m[1] as string);
    expect(used.length).toBeGreaterThan(5);
    for (const name of used) expect(tokensCss, name).toContain(`${name}:`);
  });

  it('has no raw colour, duration or font value', () => {
    expect(hello).not.toMatch(/#[0-9a-f]{3,8}\b|rgba?\(|hsla?\(|\b\d+m?s\b/i);
    const fontLines = hello.split('\n').filter((l) => /^\s*(font|color|background|letter-spacing|padding|border-radius)/.test(l));
    for (const line of fontLines) expect(line).toContain('var(--');
  });
});

describe('tokens package', () => {
  it('exports typed values for code, such as motion', () => {
    const t = dsTokens({ form: 'tv', motion: 'reduced' });
    expect(t.motionFocusEnter.durationMs).toBe(0);
    expect(t.focusScale).toBe(1.08);
    expect(cssVars.motionFocusEnter).toBe('--motion-focus-enter');
  });
});
