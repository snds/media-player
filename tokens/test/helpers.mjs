import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { DEFAULT_SRC } from '../lib/table.mjs';

/** Copies tokens/src to a temp folder, applies a change and returns the folder. */
export function tempSrc(change = () => {}) {
  const dir = fs.mkdtempSync(path.join(process.env.TMPDIR || os.tmpdir(), 'ds-tokens-'));
  fs.cpSync(DEFAULT_SRC, dir, { recursive: true });
  change({
    dir,
    edit(rel, fn) {
      const f = path.join(dir, rel);
      const json = JSON.parse(fs.readFileSync(f, 'utf8'));
      fn(json);
      fs.writeFileSync(f, JSON.stringify(json));
    },
  });
  return dir;
}

/** Parses generated CSS into [{ selector, attrs, decls }]. Handles only what generateCss writes. */
export function parseCss(css) {
  const clean = css.replace(/\/\*[\s\S]*?\*\//g, '');
  const rules = [];
  for (const m of clean.matchAll(/([^{}]+)\{([^}]*)\}/g)) {
    const selector = m[1].trim();
    const attrs = Object.fromEntries([...selector.matchAll(/\[data-(\w+)="([^"]+)"\]/g)].map((a) => [a[1], a[2]]));
    const decls = Object.fromEntries(
      m[2].split(';').map((d) => d.trim()).filter(Boolean).map((d) => {
        const i = d.indexOf(':');
        return [d.slice(0, i).trim(), d.slice(i + 1).trim()];
      }),
    );
    rules.push({ selector, attrs, decls });
  }
  return rules;
}

/**
 * Works out a custom property the way a browser's cascade does: a rule applies when all its attributes
 * match, higher specificity wins, and later wins a tie. This is our own model, not a real browser.
 */
export function computed(rules, mode, name) {
  let best = null;
  rules.forEach((r, i) => {
    if (!(name in r.decls)) return;
    if (!Object.entries(r.attrs).every(([k, v]) => mode[k] === v)) return;
    const spec = Object.keys(r.attrs).length;
    if (!best || spec > best.spec || (spec === best.spec && i > best.i)) best = { spec, i, value: r.decls[name] };
  });
  return best?.value;
}

export function contrast(a, b) {
  const lum = ({ r, g, b: bl }) => {
    const f = (x) => {
      const c = x / 255;
      return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
    };
    return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(bl);
  };
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}
