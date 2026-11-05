import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { TOKENS_ROOT, buildTable, modeKey, valueIn } from '../lib/table.mjs';
import { cssDeclarations, generateCss } from '../lib/gen-web.mjs';
import { OUTPUTS, findDrift, renderAll, writeAll } from '../lib/drift.mjs';
import { dimensionToPoints } from '../lib/units.mjs';
import { colorToCss } from '../lib/units.mjs';
import { computed, parseCss, tempSrc } from './helpers.mjs';

const table = await buildTable();
const rules = parseCss(generateCss(table));
const allCombos = table.contexts.form.flatMap((form) =>
  table.contexts.theme.flatMap((theme) => table.contexts.motion.map((motion) => ({ form, theme, motion }))),
);

test('CSS: every custom property is right in all 18 attribute combinations (cascade model, not a browser)', () => {
  let checks = 0;
  for (const mode of allCombos) {
    for (const t of table.tokens) {
      for (const [name, want] of cssDeclarations(t, valueIn(table, t, mode))) {
        assert.equal(computed(rules, mode, name), want, `${name} in ${JSON.stringify(mode)}`);
        checks++;
      }
    }
  }
  assert.ok(checks >= 18 * table.tokens.length);
  console.log(`  ${checks} CSS values checked`);
});

test('CSS: leaving attributes off gives the defaults', () => {
  const name = '--color-surface-base';
  assert.equal(computed(rules, {}, name), computed(rules, table.defaults, name));
});

test('CSS: switches by data-theme and data-form', () => {
  assert.ok(rules.some((r) => r.selector === ':root[data-theme="light"]'));
  assert.ok(rules.some((r) => r.selector === ':root[data-form="tv"]'));
  assert.notEqual(computed(rules, { theme: 'light' }, '--color-surface-base'), computed(rules, { theme: 'dark' }, '--color-surface-base'));
  assert.notEqual(computed(rules, { form: 'tv' }, '--size-type-body'), computed(rules, { form: 'handheld' }, '--size-type-body'));
});

test('CSS: leaves out reference tokens', () => {
  const css = generateCss(table);
  assert.doesNotMatch(css, /--color-palette|--size-scale|--motion-scale/);
});

test('TS: dsTokens matches the table in all 18 combinations', async () => {
  const ts = await import(path.join(TOKENS_ROOT, OUTPUTS.ts));
  let checks = 0;
  for (const mode of allCombos) {
    const got = ts.dsTokens(mode);
    for (const t of table.tokens) {
      const v = valueIn(table, t, mode);
      const want = {
        color: () => colorToCss(v),
        dimension: () => dimensionToPoints(v),
        typography: () => ({
          fontFamily: v.fontFamily,
          fontSizePx: dimensionToPoints(v.fontSize),
          fontWeight: v.fontWeight,
          lineHeight: v.lineHeight,
          letterSpacingPx: dimensionToPoints(v.letterSpacing),
        }),
      }[t.type]?.() ?? v;
      assert.deepEqual(got[t.name], want, `${t.name} in ${modeKey(table.axes, mode)}`);
      checks++;
    }
  }
  assert.equal(checks, 18 * table.tokens.length);
});

test('TS: exports custom property names and applies the TV rule', async () => {
  const ts = await import(path.join(TOKENS_ROOT, OUTPUTS.ts));
  assert.equal(ts.cssVars.colorSurfaceBase, '--color-surface-base');
  assert.deepEqual(ts.normaliseMode({ form: 'tv', theme: 'light' }), { form: 'tv', theme: 'dark', motion: 'full' });
});

test('every generated file says it is generated and holds placeholder values', () => {
  for (const rel of [OUTPUTS.css, OUTPUTS.ts, OUTPUTS.swift, OUTPUTS.kotlin]) {
    const head = fs.readFileSync(path.join(TOKENS_ROOT, rel), 'utf8').slice(0, 400);
    assert.match(head, /GENERATED FILE/, rel);
    assert.match(head, /PLACEHOLDER VALUES/, rel);
  }
});

test('committed generated files match the source', async () => {
  assert.deepEqual(await findDrift(), []);
});

test('a hand edit to a generated file is caught', async () => {
  const { files } = await renderAll();
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'ds-out-'));
  writeAll(files, root);
  assert.deepEqual(await findDrift({ root }), []);
  const swift = path.join(root, OUTPUTS.swift);
  fs.appendFileSync(swift, '// hand edit\n');
  assert.deepEqual(await findDrift({ root }), [OUTPUTS.swift]);
});

test('a source change with no rebuild is caught, and reaches every output after a build', async () => {
  const dir = tempSrc(({ edit }) => edit('system/focus.tokens.json', (j) => {
    j.focus.ring.width.$value = { value: 3, unit: 'px' };
  }));
  const drifted = await findDrift({ srcDir: dir });
  assert.deepEqual(drifted.sort(), Object.values(OUTPUTS).sort());
  const { files } = await renderAll(dir);
  assert.match(files[OUTPUTS.css], /--focus-ring-width: 3px;/);
  assert.match(files[OUTPUTS.ts], /"handheld": \{ "dark": 3,/);
  assert.match(files[OUTPUTS.swift], /case \.dark:\n\s+return 3\n/);
  assert.match(files[OUTPUTS.kotlin], /DSTheme\.DARK -> 3f\.dp/);
});
