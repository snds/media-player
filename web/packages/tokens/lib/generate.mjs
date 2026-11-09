// DS-005: turns the Warm Cinema design system (warm-cinema/tokens.json, Sean's file, copied unchanged) into
// CSS custom properties for the web app, and the same values resolved for code and tests.
//
// Why our own generator: DS-165's provisional call is Terrazzo's parser with our own generators, but
// tokens.json isn't in the W3C (DTCG) format Terrazzo reads. It's a flat list per family, with a colour's
// modes as an object ({ "cinema": …, "matinee": …, "projector": … }) and aliases written `{neutral-950}`.
// This file reads that shape directly and refuses anything it doesn't understand.
//
// What comes out:
// - `:root` (and `[data-theme="cinema"]`) has cinema, the default; `[data-theme="matinee"]` and
//   `[data-theme="projector"]` have theirs.
// - With no `data-theme` set, `prefers-color-scheme: light` picks matinee and `prefers-contrast: more`
//   picks projector (contrast wins). The app sets `data-theme` once it knows the person's choice.
// - Only semantic colours and the art stand-ins (`media-*`) become custom properties. The ramps
//   (`neutral-*`, `amber-*`, …) don't, so nothing in the app can paint with one: change what a semantic
//   token points at instead, as README.md says.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
export const SOURCE = path.join(ROOT, 'warm-cinema/tokens.json');
export const MOTION = path.join(ROOT, 'warm-cinema/motion.json');
export const OUTPUTS = { css: 'generated/tokens.css', ts: 'generated/tokens.ts' };

export const THEMES = ['cinema', 'matinee', 'projector'];
/** Colours that aren't modal but are painted with directly: artwork and its stand-ins. */
const ART = /^media-(hero|\d+)$/;

const HEADER = [
  'GENERATED FILE. Do not edit by hand.',
  'Source: web/packages/tokens/warm-cinema/tokens.json (Warm Cinema, DS-005) and motion.json.',
  'Rebuild with: pnpm --filter @web/tokens run build',
];

const fail = (msg) => {
  throw new Error(`warm-cinema/tokens.json: ${msg}`);
};

/** A CSS custom property name for a token name. `space-2.5` becomes `--space-2\.5`, as bundle.css writes it. */
export const cssName = (name) => {
  if (!/^[a-z][a-z0-9.-]*$/.test(name)) fail(`"${name}" isn't a token name this generator knows how to write.`);
  return `--${name.replace(/\./g, '\\.')}`;
};

const HEX = /^#(?:[0-9a-f]{6}|[0-9a-f]{8})$/i;
const RGBA = /^rgba\(\s*\d{1,3}\s*,\s*\d{1,3}\s*,\s*\d{1,3}\s*,\s*(?:0|1|0?\.\d+)\s*\)$/i;

/**
 * Reads the source and resolves every alias. Returns, for each theme, the semantic colours and shadows as
 * CSS values, plus the values every theme shares.
 */
export function resolve(source, motion) {
  if (source?.name !== 'Warm Cinema') fail('expected the Warm Cinema design system.');
  const themeIds = (source.color?.themes ?? []).map((t) => t.id);
  if (JSON.stringify(themeIds) !== JSON.stringify(THEMES)) fail(`themes are ${themeIds.join(', ')}, expected ${THEMES.join(', ')}.`);

  const raw = new Map();
  for (const t of source.color.tokens) {
    if (raw.has(t.name)) fail(`colour "${t.name}" is defined twice.`);
    raw.set(t.name, t.value);
  }
  const plain = (name, seen = []) => {
    if (seen.includes(name)) fail(`alias loop: ${[...seen, name].join(' → ')}.`);
    const v = raw.get(name);
    if (v === undefined) fail(`"{${name}}" points at a colour that doesn't exist.`);
    if (typeof v !== 'string') fail(`"{${name}}" points at a colour with modes; aliases must point at a ramp step.`);
    return colour(v, [...seen, name]);
  };
  const colour = (v, seen = []) => {
    const alias = /^\{([a-z0-9-]+)\}$/.exec(v);
    if (alias) return plain(alias[1], seen);
    if (HEX.test(v) || RGBA.test(v)) return v; // Exactly as Sean's file writes it.
    return fail(`"${v}" isn't a colour this generator reads (#rrggbb, #rrggbbaa, rgba() or {alias}).`);
  };

  const themed = Object.fromEntries(THEMES.map((th) => [th, {}]));
  const shared = {};
  for (const [name, v] of raw) {
    if (typeof v === 'object' && v !== null) {
      for (const th of THEMES) {
        if (typeof v[th] !== 'string') fail(`semantic colour "${name}" has no ${th} value.`);
        themed[th][cssName(name)] = colour(v[th]);
      }
      const extra = Object.keys(v).filter((k) => !THEMES.includes(k));
      if (extra.length) fail(`semantic colour "${name}" has unknown modes: ${extra.join(', ')}.`);
    } else if (ART.test(name)) {
      shared[cssName(name)] = colour(v);
    } else {
      colour(v); // A ramp step: checked, not written.
    }
  }

  for (const t of source.shadow.tokens) {
    for (const th of THEMES) {
      const s = t.value[th];
      if (typeof s !== 'string' || !s) fail(`shadow "${t.name}" has no ${th} value.`);
      themed[th][cssName(t.name)] = s;
    }
  }

  const families = source.type.families;
  for (const f of ['serif', 'sans', 'mono']) {
    if (typeof families[f] !== 'string') fail(`type family "${f}" is missing.`);
    shared[`--font-${f}`] = families[f];
  }
  for (const group of source.type.groups) {
    for (const s of group.styles) {
      const family = s.family ?? group.family;
      if (!families[family]) fail(`type style "${s.name}" names family "${family}", which doesn't exist.`);
      if (!/^\d+px$/.test(s.fontSize) || !/^\d+px$/.test(s.lineHeight)) fail(`type style "${s.name}" needs px sizes.`);
      shared[cssName(`type-${s.name}`)] = `${s.fontWeight} ${s.fontSize}/${s.lineHeight} var(--font-${family})`;
      shared[cssName(`type-${s.name}-tracking`)] = s.letterSpacing ?? 'normal';
    }
  }

  const flat = (family, unit) => {
    for (const t of source[family].tokens) {
      if (!unit.test(t.value)) fail(`${family} "${t.name}" is "${t.value}", which isn't the expected unit.`);
      shared[cssName(t.name)] = t.value;
    }
  };
  flat('spacing', /^\d+(\.\d+)?px$/);
  flat('radius', /^\d+px$/);
  flat('size', /^\d+px$/);
  flat('opacity', /^(0|1|0?\.\d+)$/);

  const reduced = {};
  for (const m of motion.tokens) {
    if (!/^\d+ms$/.test(m.duration)) fail(`motion "${m.name}" needs a duration in ms.`);
    shared[cssName(m.name)] = `${m.duration} ${m.easing}`;
    reduced[cssName(m.name)] = parseInt(m.duration, 10) <= parseInt(motion.reduced, 10) ? `${m.duration} ${m.easing}` : motion.reduced;
  }

  return { themed, shared, reduced };
}

const block = (selector, vars, extra = []) =>
  [`${selector} {`, ...extra.map((l) => `  ${l};`), ...Object.entries(vars).map(([k, v]) => `  ${k}: ${v};`), '}'].join('\n');
const indent = (s) => s.replace(/^/gm, '  ');

const SCHEME = { cinema: 'dark', matinee: 'light', projector: 'dark' };

export function generateCss({ themed, shared, reduced }) {
  const theme = (th) => themed[th];
  return [
    `/*\n${HEADER.map((l) => ` * ${l}`).join('\n')}\n *\n * Cinema is the default. Set data-theme="matinee" or "projector" on <html> (or a container) to switch.\n */`,
    block(':root', shared),
    block(':root,\n[data-theme="cinema"]', theme('cinema'), [`color-scheme: ${SCHEME.cinema}`]),
    block('[data-theme="matinee"]', theme('matinee'), [`color-scheme: ${SCHEME.matinee}`]),
    block('[data-theme="projector"]', theme('projector'), [`color-scheme: ${SCHEME.projector}`]),
    '/* Before the app knows the person\'s choice (no data-theme), follow the system. Contrast wins over light. */',
    `@media (prefers-color-scheme: light) {\n${indent(block(':root:not([data-theme])', theme('matinee'), [`color-scheme: ${SCHEME.matinee}`]))}\n}`,
    `@media (prefers-contrast: more) {\n${indent(block(':root:not([data-theme])', theme('projector'), [`color-scheme: ${SCHEME.projector}`]))}\n}`,
    `@media (prefers-reduced-motion: reduce) {\n${indent(block(':root', reduced))}\n}`,
    '',
  ].join('\n\n');
}

export function generateTs({ themed, shared }) {
  const json = (v) => JSON.stringify(v, null, 2);
  return [
    `// ${HEADER.join('\n// ')}`,
    '',
    `export const THEMES = ${JSON.stringify(THEMES)} as const;`,
    'export type Theme = (typeof THEMES)[number];',
    '',
    '/** Each theme\'s semantic colours and shadows, by custom property, with every alias resolved. */',
    `export const themeValues: Record<Theme, Record<string, string>> = ${json(themed)};`,
    '',
    '/** Custom properties that are the same in every theme. */',
    `export const sharedValues: Record<string, string> = ${json(shared)};`,
    '',
  ].join('\n');
}

export function readSource(file = SOURCE, motionFile = MOTION) {
  return { source: JSON.parse(fs.readFileSync(file, 'utf8')), motion: JSON.parse(fs.readFileSync(motionFile, 'utf8')) };
}

export function renderAll(file = SOURCE, motionFile = MOTION) {
  const { source, motion } = readSource(file, motionFile);
  const resolved = resolve(source, motion);
  return { [OUTPUTS.css]: generateCss(resolved), [OUTPUTS.ts]: generateTs(resolved) };
}

/** Generated files that don't match the source. Empty when they're up to date. */
export function findDrift(root = ROOT) {
  const files = renderAll(path.join(root, 'warm-cinema/tokens.json'), path.join(root, 'warm-cinema/motion.json'));
  return Object.entries(files)
    .filter(([rel, body]) => {
      const f = path.join(root, rel);
      return !fs.existsSync(f) || fs.readFileSync(f, 'utf8') !== body;
    })
    .map(([rel]) => rel);
}

export function writeAll(root = ROOT) {
  const files = renderAll(path.join(root, 'warm-cinema/tokens.json'), path.join(root, 'warm-cinema/motion.json'));
  for (const [rel, body] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(root, rel)), { recursive: true });
    fs.writeFileSync(path.join(root, rel), body);
  }
  return Object.keys(files);
}
