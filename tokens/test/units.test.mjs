import test from 'node:test';
import assert from 'node:assert/strict';
import { colorToArgbHex, colorToCss, dimensionToPoints, durationToMs, msToSeconds, normaliseColor, wholeMs } from '../lib/units.mjs';
import { kotlinFamily, kotlinValue } from '../lib/gen-kotlin.mjs';
import { swiftValue } from '../lib/gen-swift.mjs';

// These cases are the exact mistakes stock Style Dictionary made (spikes/design-tokens/RESULT.md).
test('px stays as it is; it is not multiplied by 16', () => {
  assert.equal(dimensionToPoints({ value: 4, unit: 'px' }), 4);
  assert.equal(swiftValue('dimension', { value: 4, unit: 'px' }), '4');
  assert.equal(kotlinValue('dimension', { value: 96, unit: 'px' }), '96f.dp');
});

test('rem is multiplied by 16', () => {
  assert.equal(dimensionToPoints({ value: 1.75, unit: 'rem' }), 28);
  assert.equal(swiftValue('dimension', { value: 1.75, unit: 'rem' }), '28');
  assert.equal(kotlinValue('dimension', { value: 1.75, unit: 'rem' }), '28f.dp');
});

test('other dimension and duration units are refused', () => {
  assert.throws(() => dimensionToPoints({ value: 1, unit: 'em' }), /Unsupported dimension unit/);
  assert.throws(() => durationToMs({ value: 1, unit: 'min' }), /Unsupported duration unit/);
});

test('time converts to ms, then to seconds for Swift and whole ms for Kotlin', () => {
  assert.equal(durationToMs({ value: 120, unit: 'ms' }), 120);
  assert.equal(durationToMs({ value: 0.12, unit: 's' }), 120);
  assert.equal(msToSeconds(120), 0.12);
  assert.equal(swiftValue('duration', 120), '0.12');
  assert.equal(kotlinValue('duration', 120), '120');
  assert.throws(() => wholeMs(0.5), /whole number/);
  assert.throws(() => kotlinValue('duration', 120.5), /whole number/);
});

test('generated code never holds [object Object]', () => {
  const transition = { durationMs: 120, delayMs: 0, easing: [0.2, 0, 0, 1] };
  for (const out of [swiftValue('transition', transition), kotlinValue('transition', transition), swiftValue('cubicBezier', [0.2, 0, 0, 1])]) {
    assert.doesNotMatch(out, /object Object/);
  }
  assert.equal(kotlinValue('transition', transition), 'DSTransition(120, 0, CubicBezierEasing(0.2f, 0f, 0f, 1f))');
  assert.equal(swiftValue('transition', transition), 'DSTransition(duration: 0.12, delay: 0, curve: DSCurve(x1: 0.2, y1: 0, x2: 0, y2: 1))');
});

test('Kotlin font sizes are sp, not dp, and line height is absolute', () => {
  const type = {
    fontFamily: ['system-ui', 'sans-serif'],
    fontSize: { value: 1, unit: 'rem' },
    fontWeight: 400,
    lineHeight: 1.5,
    letterSpacing: { value: 0, unit: 'px' },
  };
  assert.equal(
    kotlinValue('typography', type),
    'TextStyle(fontFamily = FontFamily.Default, fontSize = 16f.sp, fontWeight = FontWeight(400), lineHeight = 24f.sp, letterSpacing = 0f.sp)',
  );
});

test('a named font fails loudly on Kotlin until font resources exist', () => {
  assert.throws(() => kotlinFamily(['Some Face']), /no Kotlin mapping/);
});

test('colour: components win and a disagreeing hex is refused', () => {
  const c = normaliseColor({ colorSpace: 'srgb', components: [1, 0, 0], alpha: 0.5, hex: '#FF0000' });
  assert.deepEqual(c, { r: 255, g: 0, b: 0, a: 0.5, hex: '#ff0000' });
  assert.equal(colorToArgbHex(c), '80FF0000');
  assert.equal(colorToCss(c), 'rgb(255 0 0 / 0.5)');
  assert.equal(kotlinValue('color', c), 'Color(0x80FF0000)');
  assert.throws(() => normaliseColor({ colorSpace: 'srgb', components: [1, 0, 0], hex: '#00ff00' }), /disagrees/);
  assert.throws(() => normaliseColor({ colorSpace: 'p3', components: [1, 0, 0] }), /only srgb/);
});
