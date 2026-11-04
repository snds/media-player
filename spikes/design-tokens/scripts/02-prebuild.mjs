// DS-011 probe 2: our pre-build step.
// Reads the DTCG resolver document, runs Style Dictionary once per mode combination to resolve
// aliases, then writes ONE file per stack holding every combination.
import StyleDictionary from 'style-dictionary';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = 'tokens';
const OUT = 'build/generated';
const doc = JSON.parse(fs.readFileSync(path.join(ROOT, 'tokens.resolver.json'), 'utf8'));
// Rule from plans/07 section 4.3. The resolver format has no way to say a combination is not allowed.
const invalid = (p) => p.theme === 'light' && p.form === 'tv';

const ref = (r) => r.$ref.replace('#/', '').split('/');
const axes = doc.resolutionOrder.map(ref).filter(([k]) => k === 'modifiers').map(([, n]) => n);
const defaults = Object.fromEntries(axes.map((a) => [a, doc.modifiers[a].default]));
const perms = axes.reduce((acc, a) => acc.flatMap((p) => Object.keys(doc.modifiers[a].contexts).map((c) => ({ ...p, [a]: c }))), [{}]).filter((p) => !invalid(p));
const key = (p) => axes.map((a) => p[a]).join('|');

function sourcesFor(p) {
  return doc.resolutionOrder.flatMap((r) => {
    const [kind, name] = ref(r);
    const list = kind === 'sets' ? doc.sets[name].sources : doc.modifiers[name].contexts[p[name]];
    return list.map((s) => path.join(ROOT, s.$ref));
  });
}

const table = new Map(); // token path -> { type, values: { permKey: resolvedValue } }
for (const p of perms) {
  const sd = new StyleDictionary({
    source: sourcesFor(p),
    log: { verbosity: 'silent', warnings: 'disabled' },
    platforms: { ir: { transforms: ['name/camel'] } },
  });
  const { allTokens } = await sd.getPlatformTokens('ir');
  for (const t of allTokens) {
    const id = t.path.join('.');
    if (!table.has(id)) table.set(id, { path: t.path, camel: t.name, type: t.$type, values: {} });
    table.get(id).values[key(p)] = t.$value;
  }
}

// Which axes does each token really depend on?
function dependsOn(t) {
  return axes.filter((a) => perms.some((p) => perms.some((q) =>
    q[a] !== p[a] && axes.every((b) => b === a || q[b] === p[b]) &&
    JSON.stringify(t.values[key(p)]) !== JSON.stringify(t.values[key(q)]))));
}
const tokens = [...table.values()].map((t) => ({ ...t, deps: dependsOn(t) }));
const def = key(defaults);

// Unit helpers. All numbers are normalised here because stock transforms get px wrong (see RESULT.md).
const toHex8 = (c) => {
  const h = (c.hex ?? '#' + c.components.map((x) => Math.round(x * 255).toString(16).padStart(2, '0')).join('')).slice(1).toUpperCase();
  const a = Math.round((c.alpha ?? 1) * 255).toString(16).padStart(2, '0').toUpperCase();
  return { a, h };
};
const rgba = (c) => { const n = parseInt(toHex8(c).h, 16); return [(n >> 16) & 255, (n >> 8) & 255, n & 255, c.alpha ?? 1]; };
const pts = (d) => (d.unit === 'rem' ? d.value * 16 : d.value);
const msOf = (d) => (d.unit === 's' ? d.value * 1000 : d.value);

// --- CSS
function cssValue(type, v) {
  switch (type) {
    case 'color': { const [r, g, b, a] = rgba(v); return a === 1 ? '#' + toHex8(v).h.toLowerCase() : `rgb(${r} ${g} ${b} / ${a})`; }
    case 'dimension': return `${v.value}${v.unit}`;
    case 'duration': return `${msOf(v)}ms`;
    case 'cubicBezier': return `cubic-bezier(${v.join(', ')})`;
    case 'number': return String(v);
    case 'transition': return `${msOf(v.duration)}ms cubic-bezier(${v.timingFunction.join(', ')}) ${msOf(v.delay)}ms`;
    default: throw new Error('no css for ' + type);
  }
}
const cssName = (t) => '--' + t.path.join('-').replace(/([a-z])([A-Z])/g, '$1-$2').toLowerCase();
const blocks = new Map([[':root', []]]);
const attr = { theme: 'data-theme', form: 'data-form', motion: 'data-motion' };
for (const t of tokens) {
  blocks.get(':root').push(`  ${cssName(t)}: ${cssValue(t.type, t.values[def])};`);
  if (!t.deps.length) continue;
  const emitted = new Set();
  for (const p of perms) {
    // The selector names only non-default values on the axes this token cares about.
    const parts = t.deps.filter((a) => p[a] !== defaults[a]);
    if (!parts.length) continue;
    const sel = ':root' + parts.map((a) => `[${attr[a]}="${p[a]}"]`).join('');
    if (emitted.has(sel)) continue;
    emitted.add(sel);
    if (!blocks.has(sel)) blocks.set(sel, []);
    blocks.get(sel).push(`  ${cssName(t)}: ${cssValue(t.type, t.values[key(p)])};`);
  }
}
const cssOrder = [...blocks.keys()].sort((a, b) => a.split('[').length - b.split('[').length);
const css = '/* Generated. Do not edit. */\n' + cssOrder.map((s) => `${s} {\n${blocks.get(s).join('\n')}\n}`).join('\n\n') + '\n';

// --- Shared code-generation helper for Swift and Kotlin
const camel = (s) => s.replace(/-(\w)/g, (_, c) => c.toUpperCase());
const pascal = (s) => camel(s)[0].toUpperCase() + camel(s).slice(1);

// --- Swift
function swiftValue(type, v) {
  switch (type) {
    case 'color': { const [r, g, b, a] = rgba(v); return `Color(.sRGB, red: ${r}/255, green: ${g}/255, blue: ${b}/255, opacity: ${a})`; }
    case 'dimension': return `CGFloat(${pts(v)})`;
    case 'duration': return `TimeInterval(${msOf(v) / 1000})`;
    case 'cubicBezier': return `DSCurve(x1: ${v[0]}, y1: ${v[1]}, x2: ${v[2]}, y2: ${v[3]})`;
    case 'number': return `Double(${v})`;
    case 'transition': return `DSTransition(duration: ${msOf(v.duration) / 1000}, delay: ${msOf(v.delay) / 1000}, curve: ${swiftValue('cubicBezier', v.timingFunction)})`;
    default: throw new Error('no swift for ' + type);
  }
}
const swiftType = { color: 'Color', dimension: 'CGFloat', duration: 'TimeInterval', cubicBezier: 'DSCurve', number: 'Double', transition: 'DSTransition' };
function swiftInit(t) {
  if (!t.deps.length) return `        ${t.camel} = ${swiftValue(t.type, t.values[def])}`;
  const seen = new Set(); const cases = [];
  for (const p of perms) {
    const sig = t.deps.map((a) => '.' + camel(p[a])).join(', ');
    if (seen.has(sig)) continue; seen.add(sig);
    cases.push(`        case (${sig}): ${t.camel} = ${swiftValue(t.type, t.values[key(p)])}`);
  }
  const subject = t.deps.join(', ');
  const needsDefault = t.deps.length > 1 && t.deps.includes('theme') && t.deps.includes('form');
  return `        switch (${subject}) {\n${cases.join('\n')}${needsDefault ? `\n        default: ${t.camel} = ${swiftValue(t.type, t.values[def])}` : ''}\n        }`.replace(/case \((\.[\w]+)\)/g, 'case $1').replace(/switch \((\w+)\)/g, 'switch $1');
}
const swiftEnum = (a) => `public enum DS${pascal(a)}: String, CaseIterable, Sendable {\n${Object.keys(doc.modifiers[a].contexts).map((c) => `    case ${camel(c)}${camel(c) !== c ? ` = "${c}"` : ''}`).join('\n')}\n}`;
const swift = `// Generated. Do not edit.
import SwiftUI

${axes.map(swiftEnum).join('\n\n')}

public struct DSCurve: Sendable, Equatable { public let x1, y1, x2, y2: Double }

public struct DSTransition: Sendable {
    public let duration: TimeInterval, delay: TimeInterval, curve: DSCurve
    public var animation: Animation {
        Animation.timingCurve(curve.x1, curve.y1, curve.x2, curve.y2, duration: duration).delay(delay)
    }
}

public struct DSTokens: Sendable {
    /// Light is not offered on TV (plans/07 section 4.3).
    public static func isAllowed(theme: DSTheme, form: DSForm) -> Bool { !(theme == .light && form == .tv) }

${tokens.map((t) => `    public let ${t.camel}: ${swiftType[t.type]}`).join('\n')}

    public init(form: DSForm = .${camel(defaults.form)}, theme: DSTheme = .${camel(defaults.theme)}, motion: DSMotion = .${camel(defaults.motion)}) {
${tokens.map(swiftInit).join('\n')}
    }
}
`;

// --- Kotlin (Compose)
function kotlinValue(type, v) {
  switch (type) {
    case 'color': { const { a, h } = toHex8(v); return `Color(0x${a}${h})`; }
    case 'dimension': return `${pts(v)}f.dp`;
    case 'duration': return `${msOf(v)}`;
    case 'cubicBezier': return `CubicBezierEasing(${v.map((x) => x + 'f').join(', ')})`;
    case 'number': return `${v}f`;
    case 'transition': return `DSTransition(${msOf(v.duration)}, ${msOf(v.delay)}, ${kotlinValue('cubicBezier', v.timingFunction)})`;
    default: throw new Error('no kotlin for ' + type);
  }
}
const kotlinType = { color: 'Color', dimension: 'Dp', duration: 'Int', cubicBezier: 'Easing', number: 'Float', transition: 'DSTransition' };
const K = (c) => camel(c).replace(/([A-Z])/g, '_$1').toUpperCase();
function kotlinInit(t) {
  if (!t.deps.length) return `    ${t.camel} = ${kotlinValue(t.type, t.values[def])},`;
  const seen = new Set(); const rows = [];
  for (const p of perms) {
    const cond = t.deps.map((a) => `${a} == DS${pascal(a)}.${K(p[a])}`).join(' && ');
    if (seen.has(cond)) continue; seen.add(cond);
    rows.push(`      ${cond} -> ${kotlinValue(t.type, t.values[key(p)])}`);
  }
  return `    ${t.camel} = when {\n${rows.join('\n')}\n      else -> ${kotlinValue(t.type, t.values[def])}\n    },`;
}
const kotlin = `// Generated. Do not edit.
package ds.tokens

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.Easing
import androidx.compose.animation.core.tween
import androidx.compose.animation.core.TweenSpec
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

${axes.map((a) => `enum class DS${pascal(a)} { ${Object.keys(doc.modifiers[a].contexts).map(K).join(', ')} }`).join('\n')}

data class DSTransition(val durationMillis: Int, val delayMillis: Int, val easing: Easing) {
  fun <T> spec(): TweenSpec<T> = tween(durationMillis, delayMillis, easing)
}

data class DSTokens(
${tokens.map((t) => `  val ${t.camel}: ${kotlinType[t.type]},`).join('\n')}
)

/** Light is not offered on TV (plans/07 section 4.3). */
fun isAllowed(theme: DSTheme, form: DSForm): Boolean = !(theme == DSTheme.LIGHT && form == DSForm.TV)

fun dsTokens(
  form: DSForm = DSForm.${K(defaults.form)},
  theme: DSTheme = DSTheme.${K(defaults.theme)},
  motion: DSMotion = DSMotion.${K(defaults.motion)},
): DSTokens = DSTokens(
${tokens.map(kotlinInit).join('\n')}
)
`;

fs.mkdirSync(OUT, { recursive: true });
fs.writeFileSync(path.join(OUT, 'tokens.css'), css);
fs.writeFileSync(path.join(OUT, 'DSTokens.swift'), swift);
fs.writeFileSync(path.join(OUT, 'DSTokens.kt'), kotlin);
// The neutral table is what every check compares against.
const expected = { axes, defaults, perms, tokens: tokens.map((t) => ({ path: t.path.join('.'), camel: t.camel, cssName: cssName(t), type: t.type, deps: t.deps, values: t.values })) };
fs.writeFileSync(path.join(OUT, 'expected.json'), JSON.stringify(expected, null, 1));
console.log(`combinations: ${perms.length} (of ${axes.reduce((n, a) => n * Object.keys(doc.modifiers[a].contexts).length, 1)}; light x tv removed)`);
console.log(`tokens: ${tokens.length}; depend on no mode ${tokens.filter((t) => !t.deps.length).length}, one axis ${tokens.filter((t) => t.deps.length === 1).length}, two or more ${tokens.filter((t) => t.deps.length > 1).length}`);
console.log('multi-axis:', tokens.filter((t) => t.deps.length > 1).map((t) => `${t.path.join('.')}[${t.deps}]`).join(', '));
for (const f of ['tokens.css', 'DSTokens.swift', 'DSTokens.kt']) console.log(f, fs.statSync(path.join(OUT, f)).size, 'bytes');
