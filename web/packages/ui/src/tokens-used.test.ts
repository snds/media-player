// WEB-018, DS-005: every style sheet in the component library and the browser app paints with Warm Cinema's
// semantic tokens only. A ramp step (`--neutral-900`, `--amber-400`), an old placeholder token
// (`--color-surface-base`) or a raw colour, duration or font fails here.
import { createRequire } from 'node:module';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { sharedValues, themeValues } from '@web/tokens';
import { describe, expect, it } from 'vitest';

const here = path.dirname(fileURLToPath(import.meta.url));
const app = path.resolve(here, '../../../apps/browser/src');
const tokensCss = fs.readFileSync(createRequire(import.meta.url).resolve('@web/tokens/tokens.css'), 'utf8');
const sheets = [
  ...fs.readdirSync(here).filter((f) => f.endsWith('.css')).map((f) => path.join(here, f)),
  ...fs.readdirSync(app).filter((f) => f.endsWith('.css')).map((f) => path.join(app, f)),
];

/** The custom properties the app may use: Warm Cinema's semantic colours and shadows, and the shared values. */
const allowed = new Set([...Object.keys(themeValues.cinema), ...Object.keys(sharedValues)]);

/** Every `var(--name)` in a sheet, with `\.` in a name (`--space-2\.5`) kept. */
const varsIn =(css: string) => [...css.matchAll(/var\((--[\w-]+(?:\\\.[\w-]+)*)\)/g)].map((m) => m[1] as string);

const COLOUR_PROPS = /^\s*(color|background(-color)?|border(-[a-z]+)*-color|outline-color|accent-color|fill|stroke|box-shadow|text-decoration-color|caret-color)\s*:/;
const COLOUR_KEYWORDS = /:\s*(transparent|none|inherit|currentcolor|0)\s*;/i;
const SPACE_PROPS = /^\s*(padding|padding-[a-z-]+|gap|row-gap|column-gap|border-radius)\s*:/;
const FONT_PROPS = /^\s*(font|font-family|font-size|line-height|letter-spacing)\s*:/;

it('checks every style sheet in the package and the app', () => {
  const names = sheets.map((f) => path.basename(f));
  expect(names).toEqual(
    expect.arrayContaining(['hello.css', 'stream-details.css', 'button.css', 'dialog.css', 'field.css', 'feedback.css', 'poster-card.css', 'rail.css', 'details-header.css']),
  );
  expect(names).toEqual(expect.arrayContaining(['app.css', 'settings.css', 'health.css', 'fix-match.css', 'pins.css', 'profiles-admin.css']));
});

it('allows only semantic tokens: no ramp step, art stand-ins aside', () => {
  expect([...allowed].filter((n) => /^--(neutral|amber|success|warning|danger|reserved)-\d|^--reserved-/.test(n))).toEqual([]);
  expect(allowed.has('--surface-0')).toBe(true);
  expect(allowed.has('--media-1')).toBe(true);
  expect(tokensCss).not.toContain('--neutral-950:');
  expect(tokensCss).not.toContain('--amber-400:');
});

describe.each(sheets.map((f) => [path.relative(path.resolve(here, '../../..'), f), f] as const))('%s', (_name, file) => {
  const css = fs.readFileSync(file, 'utf8');

  it("uses Warm Cinema's semantic tokens, and only those", () => {
    const used = varsIn(css);
    expect(used.length).toBeGreaterThan(3);
    for (const name of used) expect(allowed.has(name), `${name} isn't a Warm Cinema semantic token`).toBe(true);
  });

  it('has no raw colour, duration or font value', () => {
    expect(css).not.toMatch(/#[0-9a-f]{3,8}\b|rgba?\(|hsla?\(|\b\d+m?s\b/i);
    const lines = css.split('\n');
    for (const line of lines.filter((l) => FONT_PROPS.test(l))) expect(line, line).toContain('var(--');
    for (const line of lines.filter((l) => COLOUR_PROPS.test(l) && !COLOUR_KEYWORDS.test(l))) expect(line, line).toContain('var(--');
    // A zero needs no token.
    for (const line of lines.filter((l) => SPACE_PROPS.test(l) && !/:\s*0\s*;/.test(l))) expect(line, line).toContain('var(--');
  });

  it('draws a focus ring only as Warm Cinema does: 3px solid focus-ring, 3px out', () => {
    for (const line of css.split('\n').filter((l) => /^\s*outline\s*:/.test(l) && !/:\s*none\s*;/.test(l))) {
      expect(line.trim()).toBe('outline: var(--focus-width) solid var(--focus-ring);');
    }
  });

  it('has no gradient', () => {
    expect(css).not.toMatch(/gradient\(/i);
  });
});
