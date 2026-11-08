import { createRequire } from 'node:module';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { cssVars, dsTokens } from '@ds/tokens';
import { describe, expect, it } from 'vitest';

const here = path.dirname(fileURLToPath(import.meta.url));
const tokensCss = fs.readFileSync(createRequire(import.meta.url).resolve('@ds/tokens/tokens.css'), 'utf8');
const sheets = fs.readdirSync(here).filter((f) => f.endsWith('.css'));

it('checks every style sheet in the package', () => {
  expect(sheets).toEqual(expect.arrayContaining(['hello.css', 'stream-details.css', 'button.css', 'dialog.css', 'field.css', 'feedback.css', 'poster-card.css', 'rail.css', 'details-header.css']));
});

describe.each(sheets)('%s', (file) => {
  const css = fs.readFileSync(path.join(here, file), 'utf8');

  it('uses tokens, and each one exists in the generated tokens.css', () => {
    const used = [...css.matchAll(/var\((--[\w-]+)\)/g)].map((m) => m[1] as string);
    expect(used.length).toBeGreaterThan(5);
    for (const name of used) expect(tokensCss, name).toContain(`${name}:`);
  });

  it('has no raw colour, duration or font value', () => {
    expect(css).not.toMatch(/#[0-9a-f]{3,8}\b|rgba?\(|hsla?\(|\b\d+m?s\b/i);
    const fontLines = css.split('\n').filter((l) => /^\s*(font|color|background|letter-spacing|padding|border-radius|gap)/.test(l));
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
