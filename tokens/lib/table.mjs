// Turns the DTCG source into a neutral table that the generators read.
// Terrazzo is used only in this file (tokens/docs/resolver-decision.md), so replacing it means changing this file.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { parse, defineConfig, Logger } from '@terrazzo/parser';
import { durationToMs, normaliseColor } from './units.mjs';

export const TOKENS_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
export const DEFAULT_SRC = path.join(TOKENS_ROOT, 'src');
export const RESOLVER_FILE = 'tokens.resolver.json';

/**
 * The resolver format can't say a combination isn't allowed, so the rule lives here.
 * TV is dark only (plans/07 section 4.3). Light on TV falls back to dark rather than failing, because a
 * setting synced from a phone must not break a TV. Every generated output applies this same rule.
 */
export const THEME_FALLBACKS = [{ when: { form: 'tv', theme: 'light' }, use: { theme: 'dark' } }];

export const normaliseMode = (mode) => {
  for (const r of THEME_FALLBACKS) {
    if (Object.entries(r.when).every(([k, v]) => mode[k] === v)) return { ...mode, ...r.use };
  }
  return mode;
};
const isFallback = (mode) => normaliseMode(mode) !== mode;

export async function parseResolver(srcDir = DEFAULT_SRC, { level = 'error' } = {}) {
  const cwd = pathToFileURL(srcDir.endsWith(path.sep) ? srcDir : srcDir + path.sep);
  const url = new URL(RESOLVER_FILE, cwd);
  const config = defineConfig(
    // The plan's own names, such as posterCard, are camelCase.
    { lint: { rules: { 'core/consistent-naming': 'off' } } },
    { cwd },
  );
  return parse([{ src: fs.readFileSync(url, 'utf8'), filename: url }], {
    config,
    logger: new Logger({ level }),
  });
}

export function tokenFilesOf(doc) {
  const out = { sets: {}, modifiers: {} };
  for (const [name, s] of Object.entries(doc.sets)) out.sets[name] = s.sources.map((x) => x.$ref);
  for (const [name, m] of Object.entries(doc.modifiers)) {
    out.modifiers[name] = Object.fromEntries(Object.entries(m.contexts).map(([c, l]) => [c, l.map((x) => x.$ref)]));
  }
  return out;
}

export const allTokenFiles = (doc) => {
  const f = tokenFilesOf(doc);
  return [
    ...Object.values(f.sets).flat(),
    ...Object.values(f.modifiers).flatMap((m) => Object.values(m).flat()),
  ];
};

/** Lists token paths in one DTCG file. Group properties start with $. */
export function tokenPathsIn(obj, prefix = []) {
  const out = [];
  for (const [k, v] of Object.entries(obj)) {
    if (k.startsWith('$') || typeof v !== 'object' || v === null) continue;
    if ('$value' in v) out.push({ path: [...prefix, k], token: v });
    else out.push(...tokenPathsIn(v, [...prefix, k]));
  }
  return out;
}

const camelName = (segs) =>
  segs
    .flatMap((s) => s.split(/[-_]/))
    .map((s, i) => (i === 0 ? s : s[0].toUpperCase() + s.slice(1)))
    .join('');
const cssName = (segs) => '--' + segs.join('-').replace(/([a-z0-9])([A-Z])/g, '$1-$2').toLowerCase();

function normaliseValue(type, v, id) {
  switch (type) {
    case 'color':
      return normaliseColor(v, id);
    case 'dimension':
      return { value: v.value, unit: v.unit };
    case 'duration':
      return durationToMs(v);
    case 'cubicBezier':
    case 'number':
    case 'fontWeight':
      return v;
    case 'fontFamily':
      return Array.isArray(v) ? v : [v];
    case 'transition':
      return {
        durationMs: durationToMs(v.duration),
        delayMs: durationToMs(v.delay),
        easing: v.timingFunction,
      };
    case 'typography':
      return {
        fontFamily: Array.isArray(v.fontFamily) ? v.fontFamily : [v.fontFamily],
        fontSize: { value: v.fontSize.value, unit: v.fontSize.unit },
        fontWeight: v.fontWeight,
        lineHeight: v.lineHeight,
        letterSpacing: { value: v.letterSpacing.value, unit: v.letterSpacing.unit },
      };
    default:
      throw new Error(`${id}: no generator handles token type "${type}" yet.`);
  }
}

export const modeKey = (axes, mode) => axes.map((a) => mode[a]).join('|');

/**
 * Builds { axes, defaults, contexts, modes, tokens }.
 * Reference tokens feed aliases but are left out of the table, because components must never use them
 * (plans/07 section 4.2). Generated outputs therefore can't expose a reference token.
 */
export async function buildTable(srcDir = DEFAULT_SRC) {
  const doc = JSON.parse(fs.readFileSync(path.join(srcDir, RESOLVER_FILE), 'utf8'));
  const { resolver } = await parseResolver(srcDir);
  const axes = doc.resolutionOrder
    .map((r) => r.$ref.replace('#/', '').split('/'))
    .filter(([k]) => k === 'modifiers')
    .map(([, n]) => n);
  const defaults = Object.fromEntries(axes.map((a) => [a, doc.modifiers[a].default]));
  const contexts = Object.fromEntries(axes.map((a) => [a, Object.keys(doc.modifiers[a].contexts)]));
  const allModes = axes.reduce((acc, a) => acc.flatMap((m) => contexts[a].map((c) => ({ ...m, [a]: c }))), [{}]);
  const modes = allModes.filter((m) => !isFallback(m));

  const files = tokenFilesOf(doc);
  const tierOf = new Map();
  for (const [tier, list] of Object.entries(files.sets)) {
    for (const f of list) {
      const parsed = JSON.parse(fs.readFileSync(path.join(srcDir, f), 'utf8'));
      for (const { path: p, token } of tokenPathsIn(parsed)) {
        tierOf.set(p.join('.'), { tier, description: token.$description });
      }
    }
  }

  const tokens = new Map();
  for (const mode of modes) {
    const set = resolver.apply(mode);
    for (const [id, t] of Object.entries(set)) {
      const info = tierOf.get(id);
      if (!info) throw new Error(`${id} appears only in a mode file. Every token must exist in a base set.`);
      if (info.tier === 'reference') continue;
      const segs = id.split('.');
      if (!tokens.has(id)) {
        tokens.set(id, {
          id,
          name: camelName(segs),
          cssName: cssName(segs),
          type: t.$type,
          tier: segs[0] === 'color' && segs[1] === 'dynamic' ? 'dynamic' : info.tier,
          description: info.description,
          values: {},
        });
      }
      tokens.get(id).values[modeKey(axes, mode)] = normaliseValue(t.$type, t.$value, id);
    }
  }

  const list = [...tokens.values()].sort((a, b) => a.id.localeCompare(b.id));
  const names = new Set();
  for (const t of list) {
    if (names.has(t.name)) throw new Error(`Two tokens generate the name ${t.name}.`);
    names.add(t.name);
    t.deps = dependsOn(t, axes, modes);
  }
  return { axes, defaults, contexts, modes, tokens: list };
}

// An axis counts only if changing that axis alone changes the value in an allowed combination.
function dependsOn(t, axes, modes) {
  const same = (a, b) => JSON.stringify(t.values[modeKey(axes, a)]) === JSON.stringify(t.values[modeKey(axes, b)]);
  return axes.filter((axis) =>
    modes.some((p) =>
      modes.some((q) => q[axis] !== p[axis] && axes.every((b) => b === axis || q[b] === p[b]) && !same(p, q)),
    ),
  );
}

/** A token's value in any combination, including one the fallback rule redirects. */
export function valueIn(table, token, mode) {
  return token.values[modeKey(table.axes, normaliseMode({ ...table.defaults, ...mode }))];
}

/** Every combination of a token's dependency axes, as a nested tree in axis order. */
export function dependencyTree(table, token, leaf, partial = {}, axes = token.deps) {
  if (!axes.length) return leaf(valueIn(table, token, partial), partial);
  const [axis, ...rest] = axes;
  return {
    axis,
    cases: table.contexts[axis].map((c) => [c, dependencyTree(table, token, leaf, { ...partial, [axis]: c }, rest)]),
  };
}

export const pascal = (s) => camelName(s.split('-')).replace(/^./, (c) => c.toUpperCase());
export const camel = (s) => camelName(s.split('-'));
export const constant = (s) => s.toUpperCase().replace(/-/g, '_');

export const GENERATED_NOTE = [
  'GENERATED FILE. Do not edit by hand.',
  'Source: tokens/src. Rebuild with: pnpm --dir tokens run build',
  'PLACEHOLDER VALUES. Neutral stand-ins until DS-003 to DS-006 settle the visual direction.',
];
