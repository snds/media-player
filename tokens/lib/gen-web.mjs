// Generates tokens.css and tokens.ts.
import { GENERATED_NOTE, THEME_FALLBACKS, dependencyTree, valueIn } from './table.mjs';
import { colorToCss, dimensionToPoints } from './units.mjs';

const ATTR = { theme: 'data-theme', form: 'data-form', motion: 'data-motion' };

const dimCss = (d) => `${d.value}${d.unit}`;
const bezierCss = (b) => `cubic-bezier(${b.join(', ')})`;
const familyCss = (f) => f.map((x) => (/^[a-z-]+$/.test(x) ? x : `"${x}"`)).join(', ');

/** One token can produce more than one custom property: typography has no single CSS type. */
export function cssDeclarations(t, v) {
  switch (t.type) {
    case 'color':
      return [[t.cssName, colorToCss(v)]];
    case 'dimension':
      return [[t.cssName, dimCss(v)]];
    case 'duration':
      return [[t.cssName, `${v}ms`]];
    case 'cubicBezier':
      return [[t.cssName, bezierCss(v)]];
    case 'number':
    case 'fontWeight':
      return [[t.cssName, String(v)]];
    case 'fontFamily':
      return [[t.cssName, familyCss(v)]];
    case 'transition':
      return [[t.cssName, `${v.durationMs}ms ${bezierCss(v.easing)} ${v.delayMs}ms`]];
    case 'typography':
      return [
        [t.cssName, `${v.fontWeight} ${dimCss(v.fontSize)}/${v.lineHeight} ${familyCss(v.fontFamily)}`],
        [`${t.cssName}-letter-spacing`, dimCss(v.letterSpacing)],
      ];
    default:
      throw new Error(`No CSS output for ${t.type}`);
  }
}

const selectorFor = (table, parts) =>
  ':root' +
  table.axes
    .filter((a) => a in parts)
    .map((a) => `[${ATTR[a]}="${parts[a]}"]`)
    .join('');

export function generateCss(table) {
  const blocks = new Map([[':root', []]]);
  const add = (sel, t, v) => {
    if (!blocks.has(sel)) blocks.set(sel, []);
    for (const [n, val] of cssDeclarations(t, v)) blocks.get(sel).push(`  ${n}: ${val};`);
  };

  for (const t of table.tokens) {
    add(':root', t, valueIn(table, t, table.defaults));
    // A selector names only the non-default values on the axes this token really depends on,
    // so most tokens need one selector and more specific combinations win by specificity.
    const seen = new Set();
    for (const m of table.modes) {
      const parts = Object.fromEntries(t.deps.filter((a) => m[a] !== table.defaults[a]).map((a) => [a, m[a]]));
      if (!Object.keys(parts).length) continue;
      const sel = selectorFor(table, parts);
      if (seen.has(sel)) continue;
      seen.add(sel);
      add(sel, t, valueIn(table, t, m));
    }
    // The fallback rule: for example data-theme="light" on data-form="tv" shows dark values.
    for (const rule of THEME_FALLBACKS) {
      const changed = Object.keys(rule.use);
      if (!t.deps.some((a) => changed.includes(a))) continue;
      const free = t.deps.filter((a) => !(a in rule.when));
      const combos = free.reduce((acc, a) => acc.flatMap((m) => table.contexts[a].map((c) => ({ ...m, [a]: c }))), [{}]);
      for (const combo of combos) {
        const parts = { ...rule.when };
        for (const [a, c] of Object.entries(combo)) if (c !== table.defaults[a]) parts[a] = c;
        add(selectorFor(table, parts), t, valueIn(table, t, { ...rule.when, ...combo }));
      }
    }
  }

  const specificity = (s) => s.split('[').length;
  const order = [...blocks.keys()].sort((a, b) => specificity(a) - specificity(b));
  const header = ['/*', ...GENERATED_NOTE.map((l) => ` * ${l}`), ' *', ' * Set data-theme, data-form and data-motion on <html>.', ' */'].join('\n');
  return header + '\n' + order.map((s) => `${s} {\n${blocks.get(s).join('\n')}\n}`).join('\n\n') + '\n';
}

// --- TypeScript

const q = (s) => JSON.stringify(s);
const num = (n) => String(n);

function tsValue(type, v) {
  switch (type) {
    case 'color':
      return q(colorToCss(v));
    case 'dimension':
      return num(dimensionToPoints(v));
    case 'duration':
    case 'number':
    case 'fontWeight':
      return num(v);
    case 'cubicBezier':
      return `[${v.join(', ')}]`;
    case 'fontFamily':
      return `[${v.map(q).join(', ')}]`;
    case 'transition':
      return `{ durationMs: ${v.durationMs}, delayMs: ${v.delayMs}, easing: [${v.easing.join(', ')}] }`;
    case 'typography':
      return `{ fontFamily: [${v.fontFamily.map(q).join(', ')}], fontSizePx: ${dimensionToPoints(v.fontSize)}, fontWeight: ${v.fontWeight}, lineHeight: ${v.lineHeight}, letterSpacingPx: ${dimensionToPoints(v.letterSpacing)} }`;
    default:
      throw new Error(`No TS output for ${type}`);
  }
}

const TS_TYPE = {
  color: 'string',
  dimension: 'number',
  duration: 'number',
  number: 'number',
  fontWeight: 'number',
  cubicBezier: 'DSCurve',
  fontFamily: 'readonly string[]',
  transition: 'DSTransition',
  typography: 'DSTypography',
};

function tsTree(node, type) {
  if (typeof node === 'string') return node;
  const body = node.cases.map(([c, sub]) => `${q(c)}: ${tsTree(sub, type)}`).join(', ');
  return `{ ${body} }`;
}

function tsInit(table, t) {
  const tree = dependencyTree(table, t, (v) => tsValue(t.type, v));
  if (typeof tree === 'string') return `    ${t.name}: ${tree},`;
  // Nested lookups keep this type-checked: a missing combination is a compile error.
  const index = t.deps.map((a) => `[${a}]`).join('');
  return `    ${t.name}: (${tsTree(tree, t.type)} as const)${index} as ${TS_TYPE[t.type]},`;
}

export function generateTs(table) {
  const union = (a) => table.contexts[a].map(q).join(' | ');
  const pasc = (s) => s[0].toUpperCase() + s.slice(1);
  const lines = [
    ...GENERATED_NOTE.map((l) => `// ${l}`),
    '',
    ...table.axes.map((a) => `export type DS${pasc(a)} = ${union(a)};`),
    '',
    `export interface DSMode {\n${table.axes.map((a) => `  ${a}: DS${pasc(a)};`).join('\n')}\n}`,
    '',
    `export const defaultMode: DSMode = { ${table.axes.map((a) => `${a}: ${q(table.defaults[a])}`).join(', ')} };`,
    '',
    `export const modeValues = { ${table.axes.map((a) => `${a}: [${table.contexts[a].map(q).join(', ')}]`).join(', ')} } as const;`,
    '',
    'export type DSCurve = readonly [number, number, number, number];',
    'export interface DSTransition { readonly durationMs: number; readonly delayMs: number; readonly easing: DSCurve }',
    'export interface DSTypography { readonly fontFamily: readonly string[]; readonly fontSizePx: number; readonly fontWeight: number; readonly lineHeight: number; readonly letterSpacingPx: number }',
    '',
    '/** Colours are CSS strings, dimensions are px, durations are ms. */',
    'export interface DSTokens {',
    ...table.tokens.map((t) => `  readonly ${t.name}: ${TS_TYPE[t.type]};`),
    '}',
    '',
    '/** Applies the shared rule: TV is dark only, so light on TV falls back to dark. */',
    'export function normaliseMode(mode: Partial<DSMode> = {}): DSMode {',
    '  const m: DSMode = { ...defaultMode, ...mode };',
    '  return m.form === "tv" && m.theme === "light" ? { ...m, theme: "dark" } : m;',
    '}',
    '',
    'export function dsTokens(mode: Partial<DSMode> = {}): DSTokens {',
    `  const { ${table.axes.join(', ')} } = normaliseMode(mode);`,
    `  void [${table.axes.join(', ')}];`,
    '  return {',
    ...table.tokens.map((t) => tsInit(table, t)),
    '  };',
    '}',
    '',
    '/** Custom property name for each token, for use with style attributes and var(). */',
    'export const cssVars = {',
    ...table.tokens.map((t) => `  ${t.name}: ${q(t.cssName)},`),
    '} as const;',
    '',
  ];
  return lines.join('\n');
}
