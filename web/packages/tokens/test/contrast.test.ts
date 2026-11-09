// DS-005: WCAG contrast for every pair README.md lists, in every mode, from the generated values. It fails
// when a token change drops a pair under 4.5:1 for text (7:1 in projector) or 3:1 for edges and focus.
import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { resolve, ROOT } from '../lib/generate.mjs';
import { sharedValues, THEMES, themeValues } from '../generated/tokens';
import { measure, needed, pairs } from './pairs';

const all = pairs();

describe.each(THEMES)('%s', (theme) => {
  const values = { ...sharedValues, ...themeValues[theme] };
  it.each(all.map((p) => [p.what, p] as const))('%s', (_what, pair) => {
    const got = measure(pair, values);
    expect(got, `${pair.what} in ${theme} is ${got.toFixed(2)}:1`).toBeGreaterThanOrEqual(needed(pair, theme));
  });
});

describe('the contrast check itself', () => {
  const source = () => JSON.parse(fs.readFileSync(path.join(ROOT, 'warm-cinema/tokens.json'), 'utf8'));
  const motion = JSON.parse(fs.readFileSync(path.join(ROOT, 'warm-cinema/motion.json'), 'utf8'));
  const failing = (edit: (tokens: { name: string; value: unknown }[]) => void) => {
    const s = source();
    edit(s.color.tokens);
    const { themed, shared } = resolve(s, motion);
    return THEMES.flatMap((th) => all.filter((p) => measure(p, { ...shared, ...themed[th] }) < needed(p, th)).map((p) => `${th}: ${p.what}`));
  };
  const set = (tokens: { name: string; value: unknown }[], name: string, theme: string, value: string) => {
    const t = tokens.find((x) => x.name === name)!;
    (t.value as Record<string, string>)[theme] = value;
  };

  it('passes Sean\'s file as it is', () => {
    expect(failing(() => {})).toEqual([]);
  });

  it('catches muted text made too faint in matinee', () => {
    expect(failing((t) => set(t, 'ink-muted', 'matinee', '{neutral-400}'))).toContain('matinee: --ink-muted on --surface-0');
  });

  it('holds projector to 7:1, so a pair that passes 4.5:1 there still fails', () => {
    // amber-400 on the projector ground is about 9:1, but under the darker surfaces' ink-subtle it's not.
    const failed = failing((t) => set(t, 'ink-subtle', 'projector', '{neutral-500}'));
    expect(failed).toContain('projector: --ink-subtle on --surface-0');
  });

  it('catches a control edge or focus ring that drops under 3:1', () => {
    const failed = failing((t) => {
      set(t, 'border-control', 'cinema', 'rgba(243,233,220,0.2)');
      set(t, 'focus-ring', 'matinee', '{amber-300}');
    });
    expect(failed).toEqual(expect.arrayContaining(['cinema: --border-control on --surface-0', 'matinee: --focus-ring on --surface-0']));
  });

  it('lays a see-through colour over what it sits on', () => {
    // A quiet fill made nearly opaque light changes what the ink is read against.
    expect(failing((t) => set(t, 'fill-quiet', 'cinema', 'rgba(243,233,220,0.8)'))).toContain('cinema: --ink on --fill-quiet over --surface-0');
  });
});
