// Fallback check: does Terrazzo read the same resolver natively, and does it agree with our pre-build for every combination?
import { parse, defineConfig } from '@terrazzo/parser';
import fs from 'node:fs';
const cwd = new URL('../tokens/', import.meta.url);
const config = defineConfig({}, { cwd });
const url = new URL('tokens.resolver.json', cwd);
const out = await parse([{ src: fs.readFileSync(url, 'utf8'), filename: url }], { config, logger: undefined });
console.log('parse keys:', Object.keys(out).join(', '));
const { resolver, tokens } = out;
const exp = JSON.parse(fs.readFileSync('build/generated/expected.json', 'utf8'));
console.log('resolver API:', Object.keys(resolver ?? {}).join(', '));
console.log('permutations listed by Terrazzo:', resolver.listPermutations().length);
const simplify = (t, v) => {
  if (t.type === 'color') return { h: (v.hex ?? '').toLowerCase(), a: v.alpha ?? 1 };
  if (t.type === 'dimension' || t.type === 'duration') return [v.value, v.unit];
  if (t.type === 'transition') return [v.duration.value, v.delay.value, v.timingFunction];
  return v;
};
let n = 0, bad = 0, missing = 0;
for (const p of exp.perms) {
  const set = resolver.apply(p);
  const k = exp.axes.map((a) => p[a]).join('|');
  for (const t of exp.tokens) {
    n++;
    const got = set[t.path];
    if (!got) { missing++; continue; }
    const a = JSON.stringify(simplify(t, t.values[k])); const b = JSON.stringify(simplify(t, got.$value));
    if (a !== b) { bad++; console.log('DIFF', k, t.path, 'prebuild', a, 'terrazzo', b); }
  }
}
console.log(`compared ${n} values across ${exp.perms.length} combinations: ${bad} differ, ${missing} missing`);
