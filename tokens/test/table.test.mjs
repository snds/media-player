import test from 'node:test';
import assert from 'node:assert/strict';
import { buildTable, normaliseMode, valueIn } from '../lib/table.mjs';
import { dimensionToPoints } from '../lib/units.mjs';
import { contrast, tempSrc } from './helpers.mjs';

const table = await buildTable();
const token = (id) => {
  const t = table.tokens.find((x) => x.id === id);
  assert.ok(t, `missing ${id}`);
  return t;
};

test('three axes give 18 combinations, of which light on TV (3 x 1 x 2 = 2) are not allowed', () => {
  assert.deepEqual(table.axes, ['form', 'theme', 'motion']);
  assert.equal(table.modes.length, 16);
  assert.ok(!table.modes.some((m) => m.form === 'tv' && m.theme === 'light'));
});

test('holds tokens from the system, dynamic and component tiers, and no reference tokens', () => {
  const tiers = new Set(table.tokens.map((t) => t.tier));
  assert.deepEqual([...tiers].sort(), ['component', 'dynamic', 'system']);
  assert.ok(!table.tokens.some((t) => /palette|scale\./.test(t.id) && !t.id.startsWith('posterCard') && t.id !== 'focus.scale'));
});

test('every token has a value in every allowed mode', () => {
  for (const t of table.tokens) assert.equal(Object.keys(t.values).length, 16, t.id);
});

test('aliases resolve through modes, including inside composite tokens', () => {
  const tvBody = valueIn(table, token('type.body'), { form: 'tv' });
  assert.deepEqual(tvBody.fontSize, { value: 1.875, unit: 'rem' });
  assert.equal(tvBody.fontWeight, 400);
  assert.deepEqual(tvBody.fontFamily, ['system-ui', 'sans-serif']);
  assert.equal(valueIn(table, token('posterCard.focus.scale'), { form: 'tv' }), 1.08);
  assert.equal(valueIn(table, token('color.dynamic.accent'), { theme: 'light' }).hex, valueIn(table, token('color.accent'), { theme: 'light' }).hex);
});

test('a token lists only the axes it depends on', () => {
  assert.deepEqual(token('color.text.primary').deps, ['theme']);
  assert.deepEqual(token('size.type.body').deps, ['form']);
  assert.deepEqual(token('focus.ring.width').deps, ['form', 'theme']);
  assert.deepEqual(token('motion.rail.distance').deps, ['form', 'motion']);
  assert.deepEqual(token('scrubber.track.height').deps, []);
});

test('reduced motion makes every motion instant or a short crossfade, and removes travel', () => {
  for (const m of table.modes.filter((x) => x.motion === 'reduced')) {
    assert.equal(valueIn(table, token('motion.focus.enter'), m).durationMs, 0);
    assert.equal(valueIn(table, token('motion.duration.base'), m), 0);
    assert.ok(valueIn(table, token('motion.hero.crossfade'), m).durationMs <= 120);
    assert.equal(valueIn(table, token('motion.rail.distance'), m).value, 0);
  }
});

test('light on TV falls back to dark', () => {
  assert.deepEqual(normaliseMode({ form: 'tv', theme: 'light', motion: 'full' }), { form: 'tv', theme: 'dark', motion: 'full' });
  assert.deepEqual(
    valueIn(table, token('color.surface.base'), { form: 'tv', theme: 'light' }),
    valueIn(table, token('color.surface.base'), { form: 'tv', theme: 'dark' }),
  );
});

test('high contrast never thins the focus ring, whatever the resolution order', () => {
  for (const form of table.contexts.form) {
    const normal = valueIn(table, token('focus.ring.width'), { form, theme: 'dark' }).value;
    const high = valueIn(table, token('focus.ring.width'), { form, theme: 'high-contrast' }).value;
    assert.ok(high > normal, `${form}: ${high} should exceed ${normal}`);
  }
});

test('rules from plans/07 hold even with placeholder values', () => {
  const textSizes = table.tokens.filter((t) => t.id.startsWith('size.type.'));
  for (const t of textSizes) assert.ok(dimensionToPoints(valueIn(table, t, { form: 'tv' })) >= 24, `${t.id} is under 24 px on TV`);
  const body = dimensionToPoints(valueIn(table, token('size.type.body'), { form: 'tv' }));
  assert.ok(body >= 28 && body <= 32, `TV body ${body} is outside 28 to 32 px`);
  assert.ok(dimensionToPoints(valueIn(table, token('size.hit.min'), { form: 'handheld' })) >= 48);
  assert.ok(dimensionToPoints(valueIn(table, token('size.hit.min'), { form: 'desktop' })) >= 24);
  const scale = valueIn(table, token('focus.scale'), { form: 'tv' });
  assert.ok(scale >= 1.05 && scale <= 1.1);
  // 5% of the 1920 x 1080 design canvas.
  assert.equal(dimensionToPoints(valueIn(table, token('size.safeArea.inline'), { form: 'tv' })), 96);
  assert.equal(dimensionToPoints(valueIn(table, token('size.safeArea.block'), { form: 'tv' })), 54);
});

test('text meets 4.5:1 on every surface in every allowed mode', () => {
  const texts = ['color.text.primary', 'color.text.secondary'];
  const surfaces = ['color.surface.base', 'color.surface.raised', 'color.surface.overlay'];
  for (const m of table.modes) {
    for (const text of texts) {
      for (const surface of surfaces) {
        const ratio = contrast(token(text).values[`${m.form}|${m.theme}|${m.motion}`], token(surface).values[`${m.form}|${m.theme}|${m.motion}`]);
        assert.ok(ratio >= 4.5, `${text} on ${surface} in ${JSON.stringify(m)} is ${ratio.toFixed(2)}:1`);
      }
    }
    const k = `${m.form}|${m.theme}|${m.motion}`;
    assert.ok(contrast(token('color.text.onAccent').values[k], token('color.accent').values[k]) >= 4.5, `onAccent in ${k}`);
  }
});

test('a token defined only in a mode file is refused', async () => {
  const dir = tempSrc(({ edit }) => edit('modes/form/tv.tokens.json', (j) => {
    j.size.onlyOnTv = { $value: { value: 1, unit: 'px' } };
  }));
  await assert.rejects(buildTable(dir), /only in a mode file/);
});
