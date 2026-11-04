// Unit conversion and number formatting for every generator.
// All conversions live here so they have one set of tests. Stock tool transforms got these wrong
// (spikes/design-tokens/RESULT.md): they multiplied px values by 16 and printed durations as [object Object].

export const REM_BASE_PX = 16;

/** DTCG dimension to device-independent units (CSS px, Apple points, Android dp and sp). */
export function dimensionToPoints(d) {
  if (d.unit === 'px') return d.value;
  if (d.unit === 'rem') return d.value * REM_BASE_PX;
  throw new Error(`Unsupported dimension unit "${d.unit}"; DTCG 2025.10 allows px and rem.`);
}

/** DTCG duration to whole-number-safe milliseconds. */
export function durationToMs(d) {
  if (d.unit === 'ms') return d.value;
  if (d.unit === 's') return roundFloat(d.value * 1000);
  throw new Error(`Unsupported duration unit "${d.unit}"; DTCG 2025.10 allows ms and s.`);
}

export const msToSeconds = (ms) => roundFloat(ms / 1000);

/** Kotlin's tween() takes an Int, so a fractional millisecond can't be represented. */
export function wholeMs(ms) {
  if (!Number.isInteger(ms)) throw new Error(`Duration ${ms} ms isn't a whole number of milliseconds, which Compose requires.`);
  return ms;
}

/** Removes binary-float noise such as 0.30000000000000004 before a value reaches generated code. */
export function roundFloat(n) {
  return Number(n.toFixed(6));
}

/** Canonical colour from DTCG sRGB components. The optional hex is checked, never trusted. */
export function normaliseColor(v, tokenId = 'token') {
  if (v.colorSpace !== 'srgb') throw new Error(`${tokenId}: only srgb colours are supported, got "${v.colorSpace}".`);
  const [r, g, b] = v.components.map((x) => Math.round(x * 255));
  const hex = '#' + [r, g, b].map((x) => x.toString(16).padStart(2, '0')).join('');
  if (v.hex && v.hex.toLowerCase() !== hex) {
    throw new Error(`${tokenId}: hex ${v.hex} disagrees with components, which give ${hex}.`);
  }
  return { r, g, b, a: v.alpha ?? 1, hex };
}

/** #AARRGGBB, Compose's order. */
export function colorToArgbHex(c) {
  const a = Math.round(c.a * 255).toString(16).padStart(2, '0');
  return (a + c.hex.slice(1)).toUpperCase();
}

export function colorToCss(c) {
  return c.a === 1 ? c.hex : `rgb(${c.r} ${c.g} ${c.b} / ${c.a})`;
}
