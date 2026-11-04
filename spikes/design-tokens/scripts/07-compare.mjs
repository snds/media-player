// Compare the Swift and Kotlin run dumps with the neutral table.
import fs from 'node:fs';
const exp = JSON.parse(fs.readFileSync('build/generated/expected.json', 'utf8'));
const tok = (p) => exp.tokens.find((t) => t.path === p);
const pts = (d) => (d.unit === 'rem' ? d.value * 16 : d.value);
const hex = (c) => c.hex.slice(1).toLowerCase();
let n = 0, bad = 0;
const cmp = (a, b, tag) => { n++; if (a !== b) { bad++; console.log('DIFF', tag, a, b); } };
for (const line of fs.readFileSync('build/swift/dump.txt', 'utf8').trim().split('\n')) {
  const [k, ...rest] = line.split(' '); const m = Object.fromEntries(rest.map((s) => s.split('=')));
  const v = (p) => tok(p).values[`${k}`] ;
  const [form, theme, motion] = k.split('|'); const key = exp.axes.map((a) => ({ form, theme, motion }[a])).join('|');
  const V = (p) => tok(p).values[key];
  cmp(m.colorSurfaceRaised, hex(V('color.surface.raised')) + '/1.00', 'swift surface ' + k);
  cmp(+m.focusRingWidth, pts(V('focus.ring.width')), 'swift ring ' + k);
  cmp(+m.focusScale, V('focus.scale'), 'swift scale ' + k);
  cmp(+m.sizeTypeBody, pts(V('size.type.body')), 'swift type ' + k);
  cmp(+m.sizeHitMin, pts(V('size.hit.min')), 'swift hit ' + k);
  cmp(+m.motionRailDistance, pts(V('motion.rail.distance')), 'swift rail ' + k);
  cmp(+m.motionFocusEnter, V('motion.focus.enter').duration.value / 1000, 'swift enter ' + k);
  cmp(+m.posterCardGap, pts(V('posterCard.gap')), 'swift gap ' + k);
}
const unK = (s) => s.toLowerCase().replace(/_/g, '-');
for (const line of fs.readFileSync('build/kotlin/dump.txt', 'utf8').trim().split('\n')) {
  const [k, ...rest] = line.split(' '); const m = Object.fromEntries(rest.map((s) => s.split('=')));
  const [form, theme, motion] = k.split('|').map(unK); const key = exp.axes.map((a) => ({ form, theme, motion }[a])).join('|');
  const V = (p) => tok(p).values[key];
  cmp(m.surface, 'ff' + hex(V('color.surface.raised')), 'kt surface ' + k);
  cmp(m.scrim, 'b8' + hex(V('color.scrim')), 'kt scrim ' + k);
  cmp(+m.ring, pts(V('focus.ring.width')), 'kt ring ' + k);
  cmp(+m.scale, V('focus.scale'), 'kt scale ' + k);
  cmp(+m.rail, pts(V('motion.rail.distance')), 'kt rail ' + k);
  cmp(+m.enter, V('motion.focus.enter').duration.value, 'kt enter ' + k);
  cmp(+m.gap, pts(V('posterCard.gap')), 'kt gap ' + k);
}
console.log(`swift and kotlin run-time checks: ${n}, mismatches: ${bad}`);
