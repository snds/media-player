// DS-050 step 4: hand review showed paper and background colours beating the designed colour.
// Try one simple guard: remove low-colour clusters before scoring, cap chroma, and fall back when nothing is left.
import fs from 'node:fs';
import sharp from 'sharp';
import { QuantizerCelebi } from '../node_modules/@material/material-color-utilities/quantize/quantizer_celebi.js';
import { Score } from '../node_modules/@material/material-color-utilities/score/score.js';
import { Hct } from '../node_modules/@material/material-color-utilities/hct/hct.js';
import { TonalPalette } from '../node_modules/@material/material-color-utilities/palettes/tonal_palette.js';
import { argbFromRgb } from '../node_modules/@material/material-color-utilities/utils/color_utils.js';
import { hexFromArgb } from '../node_modules/@material/material-color-utilities/utils/string_utils.js';

const manifest = JSON.parse(fs.readFileSync('results/manifest.json', 'utf8'));
const stock = JSON.parse(fs.readFileSync('results/palettes.json', 'utf8'));
const FLOOR = 20, MIN_SHARE = 0, CAP = 48, BRAND = 0xffe56a2c;
const lin = (c) => { c /= 255; return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; };
const lum = (a) => 0.2126 * lin((a >> 16) & 255) + 0.7152 * lin((a >> 8) & 255) + 0.0722 * lin(a & 255);
const contrast = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
const RAISED = 0xff1f1b18, BASE = 0xff14110f;

const rows = [];
for (const p of manifest.posters) {
  const { data } = await sharp('media/posters/' + p.local).removeAlpha().resize(128, 128, { fit: 'inside' }).raw().toBuffer({ resolveWithObject: true });
  const px = []; for (let i = 0; i < data.length; i += 3) px.push(argbFromRgb(data[i], data[i + 1], data[i + 2]));
  const q = QuantizerCelebi.quantize(px, 128);
  const total = [...q.values()].reduce((a, b) => a + b, 0);
  const kept = new Map([...q].filter(([c, n]) => Hct.fromInt(c).chroma >= FLOOR && n / total >= MIN_SHARE));
  const keptShare = [...kept.values()].reduce((a, b) => a + b, 0) / total;
  const fallback = kept.size === 0;
  const seed = fallback ? BRAND : Score.score(kept, { desired: 1, filter: false, fallbackColorARGB: BRAND })[0];
  const h = Hct.fromInt(seed);
  const pal = TonalPalette.fromHueAndChroma(h.hue, Math.min(h.chroma, CAP));
  const t80 = pal.tone(80), t40 = pal.tone(40), t20 = pal.tone(20);
  const s = stock.find((x) => x.id === p.id);
  rows.push({
    id: p.id, era: p.era, title: p.title, fallback, keptShare: Math.round(keptShare * 100) / 100,
    seed: hexFromArgb(seed), chroma: Math.round(h.chroma), tone: Math.round(h.tone), hue: Math.round(h.hue),
    t80: hexFromArgb(t80), t40: hexFromArgb(t40), t20: hexFromArgb(t20), t80Chroma: Math.round(Hct.fromInt(t80).chroma),
    stockSeed: s.seed, changed: hexFromArgb(seed) !== s.seed,
    contrast: { t80OnBase: +contrast(t80, BASE).toFixed(2), t80OnRaised: +contrast(t80, RAISED).toFixed(2), t20OnT80: +contrast(t20, t80).toFixed(2), whiteOnT40: +contrast(0xffffffff, t40).toFixed(2) },
  });
}
fs.writeFileSync('results/palettes-guarded.json', JSON.stringify(rows, null, 1));
const range = (k) => { const v = rows.map((r) => r.contrast[k]).sort((a, b) => a - b); return [v[0], v[v.length - 1]]; };
const summary = { floor: FLOOR, minShare: MIN_SHARE, cap: CAP, count: rows.length, fallback: rows.filter((r) => r.fallback).length, fallbackOlder: rows.filter((r) => r.fallback && r.era === 'older').length, fallbackModern: rows.filter((r) => r.fallback && r.era === 'modern').length, seedChanged: rows.filter((r) => r.changed).length, contrast: Object.fromEntries(Object.keys(rows[0].contrast).map((k) => [k, range(k)])), below45: Object.fromEntries(Object.keys(rows[0].contrast).map((k) => [k, rows.filter((r) => r.contrast[k] < 4.5).length])), pinkish: rows.filter((r) => !r.fallback && (r.hue < 45 || r.hue > 345)).length };
fs.writeFileSync('results/summary-guarded.json', JSON.stringify(summary, null, 1));
console.log(JSON.stringify(summary));
for (const r of rows) console.log(r.id, r.era.padEnd(6), r.stockSeed, '->', r.seed, `C${r.chroma} H${r.hue}`.padEnd(10), 'T80', r.t80, r.fallback ? 'FALLBACK' : '', r.changed ? '' : '(same)', 'kept', r.keptShare);
const W = 170, H = 300, cols = 10; const comps = [];
for (const [i, r] of rows.entries()) {
  const p = manifest.posters.find((x) => x.id === r.id);
  const x = (i % cols) * W, y = Math.floor(i / cols) * H;
  comps.push({ input: await sharp('media/posters/' + p.local).removeAlpha().resize(W - 6, 200, { fit: 'cover', position: 'top' }).toBuffer(), left: x + 3, top: y + 3 });
  for (const [j, hex] of [r.stockSeed, r.seed, r.t80, r.t40].entries()) comps.push({ input: await sharp({ create: { width: 40, height: 60, channels: 3, background: hex } }).png().toBuffer(), left: x + 3 + j * 41, top: y + 206 });
  comps.push({ input: Buffer.from(`<svg width="${W}" height="20"><text x="3" y="14" font-family="Helvetica" font-size="12" fill="white">${r.id} C${r.chroma} ${r.fallback ? 'FALLBACK' : ''}${r.changed ? '' : ' same'}</text></svg>`), left: x, top: y + 270 });
}
await sharp({ create: { width: W * cols, height: H * Math.ceil(rows.length / cols), channels: 3, background: '#1f1b18' } }).composite(comps).jpeg({ quality: 80 }).toFile('media/montage-guarded.jpg');
