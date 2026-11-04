// DS-050 step 3: run Material Color Utilities (MCU) on each poster: quantise, score, tonal palette.
// Then measure contrast and write results/palettes.json, media/contact-sheet.html (uses the posters; ignored by git)
// and results/swatches.html (colours and titles only; safe for git).
import fs from 'node:fs';
import sharp from 'sharp';
// The package's main entry fails under plain Node ESM (an import with no file extension) and blocks subpaths, so import each file by path.
import { QuantizerCelebi } from '../node_modules/@material/material-color-utilities/quantize/quantizer_celebi.js';
import { Score } from '../node_modules/@material/material-color-utilities/score/score.js';
import { Hct } from '../node_modules/@material/material-color-utilities/hct/hct.js';
import { TonalPalette } from '../node_modules/@material/material-color-utilities/palettes/tonal_palette.js';
import { argbFromRgb } from '../node_modules/@material/material-color-utilities/utils/color_utils.js';
import { hexFromArgb } from '../node_modules/@material/material-color-utilities/utils/string_utils.js';

const manifest = JSON.parse(fs.readFileSync('results/manifest.json', 'utf8'));
const BRAND = 0xffe56a2c; // Sample brand accent, from the DS-011 token sample. Not a final colour.
const SURFACES = { base: 0xff14110f, raised: 0xff1f1b18 };

const lin = (c) => { c /= 255; return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; };
const lumOf = (r, g, b) => 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
const lum = (argb) => lumOf((argb >> 16) & 255, (argb >> 8) & 255, argb & 255);
const contrast = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
const r2 = (x) => Math.round(x * 100) / 100;
const WHITE = 0xffffffff, BLACK = 0xff000000;

async function analyse(p) {
  const { data, info } = await sharp('media/posters/' + p.local).removeAlpha().resize(128, 128, { fit: 'inside' }).raw().toBuffer({ resolveWithObject: true });
  const pixels = [];
  let satSum = 0;
  for (let i = 0; i < data.length; i += 3) {
    pixels.push(argbFromRgb(data[i], data[i + 1], data[i + 2]));
    const mx = Math.max(data[i], data[i + 1], data[i + 2]), mn = Math.min(data[i], data[i + 1], data[i + 2]);
    satSum += mx - mn;
  }
  const quant = QuantizerCelebi.quantize(pixels, 128);
  const total = [...quant.values()].reduce((a, b) => a + b, 0);
  const ranked = Score.score(quant, { desired: 4, filter: true, fallbackColorARGB: BRAND });
  const usedFallback = ranked.length === 1 && ranked[0] === BRAND;
  const seed = ranked[0];
  const seedHct = Hct.fromInt(seed);
  const pal = TonalPalette.fromInt(seed);
  const t = Object.fromEntries([10, 20, 30, 40, 80, 90].map((n) => [n, pal.tone(n)]));

  // Share of the poster close to the seed (same hue family). Low share means the colour is a small detail.
  let near = 0; for (const [c, n] of quant) { const h = Hct.fromInt(c); const d = Math.abs(((h.hue - seedHct.hue + 540) % 360) - 180); if (d < 20 && h.chroma > 5) near += n; }

  // Text over the artwork: the lightest 5% of the bottom third, under a scrim made from tone 10.
  const { data: bottom, info: bi } = await sharp('media/posters/' + p.local).removeAlpha().resize(128, 128, { fit: 'inside' }).extract({ left: 0, top: Math.floor(info.height * 2 / 3), width: info.width, height: info.height - Math.floor(info.height * 2 / 3) }).raw().toBuffer({ resolveWithObject: true });
  const lums = []; for (let i = 0; i < bottom.length; i += 3) lums.push([lumOf(bottom[i], bottom[i + 1], bottom[i + 2]), bottom[i], bottom[i + 1], bottom[i + 2]]);
  lums.sort((a, b) => b[0] - a[0]);
  const [, br, bg, bb] = lums[Math.floor(lums.length * 0.05)];
  const scrim = t[10]; const sr = (scrim >> 16) & 255, sg = (scrim >> 8) & 255, sb = scrim & 255;
  const whiteOverScrim = (alpha) => (1.05) / (lumOf(sr * alpha + br * (1 - alpha), sg * alpha + bg * (1 - alpha), sb * alpha + bb * (1 - alpha)) + 0.05);
  let minAlpha = 0; while (minAlpha < 1 && whiteOverScrim(minAlpha) < 4.5) minAlpha = r2(minAlpha + 0.02);

  const rawOnDark = contrast(seed, SURFACES.raised);
  const bestOn = Math.max(contrast(seed, WHITE), contrast(seed, BLACK));
  return {
    id: p.id, title: p.title, era: p.era, date: p.date,
    fallback: usedFallback,
    seed: hexFromArgb(seed), hue: Math.round(seedHct.hue), chroma: Math.round(seedHct.chroma), tone: Math.round(seedHct.tone),
    others: ranked.slice(1).map(hexFromArgb),
    avgSat: Math.round(satSum / (data.length / 3)),
    seedShare: r2(near / total),
    tones: Object.fromEntries(Object.entries(t).map(([k, v]) => [k, hexFromArgb(v)])),
    t80Chroma: Math.round(Hct.fromInt(t[80]).chroma),
    contrast: {
      rawOnRaised: r2(rawOnDark), rawBestText: r2(bestOn),
      t80OnBase: r2(contrast(t[80], SURFACES.base)), t80OnRaised: r2(contrast(t[80], SURFACES.raised)), t20OnT80: r2(contrast(t[20], t[80])),
      t90OnT30: r2(contrast(t[90], t[30])),
      whiteOverScrim72: r2(whiteOverScrim(0.72)), minScrimAlpha: minAlpha,
    },
  };
}

const rows = [];
for (const p of manifest.posters) rows.push(await analyse(p));

// Mechanical flags. These only point at cases to review. Hand review is in RESULT.md.
for (const r of rows) {
  r.flags = [];
  if (r.fallback) r.flags.push('no-colour');
  if (!r.fallback && r.chroma < 16) r.flags.push('muddy-low-chroma');
  if (!r.fallback && r.chroma >= 16 && r.chroma < 30 && r.hue >= 30 && r.hue <= 110) r.flags.push('muddy-brown');
  if (r.chroma >= 80) r.flags.push('garish-high-chroma');
  if (r.seedShare < 0.05) r.flags.push('small-detail');
  if (r.contrast.rawOnRaised < 3) r.flags.push('raw-seed-fails-3-to-1');
}

fs.writeFileSync('results/palettes.json', JSON.stringify(rows, null, 1));

const sw = (hex, label = '') => `<i style="background:${hex}" title="${hex}">${label}</i>`;
const card = (r, withImage) => {
  const p = manifest.posters.find((x) => x.id === r.id);
  return `<figure class="${r.flags.length ? 'fl' : ''}">${withImage ? `<img src="posters/${p.local}" alt="" loading="lazy">` : ''}
<div class="chips">${sw(r.seed, 'seed')}${sw(r.tones[80], '80')}${sw(r.tones[40], '40')}${sw(r.tones[20], '20')}${r.others.map((o) => sw(o)).join('')}</div>
<div class="demo" style="background:#1f1b18;color:${r.tones[80]}">Accent text<span style="background:${r.tones[80]};color:${r.tones[20]}">Play</span></div>
<figcaption><b>${r.id}</b> ${r.title.slice(0, 44)} (${r.era})<br>C${r.chroma} T${r.tone} H${r.hue} share ${r.seedShare}<br>raw/raised ${r.contrast.rawOnRaised}, 80/raised ${r.contrast.t80OnRaised}, scrim α ${r.contrast.minScrimAlpha}<br><em>${r.flags.join(', ')}</em></figcaption></figure>`;
};
const page = (title, body) => `<!doctype html><meta charset="utf-8"><title>${title}</title><style>
body{margin:0;padding:16px;background:#14110f;color:#eee;font:12px system-ui}h1{font-size:18px}
main{display:grid;grid-template-columns:repeat(auto-fill,minmax(190px,1fr));gap:12px}
figure{margin:0;padding:8px;background:#1f1b18;border-radius:6px;border:1px solid #333}figure.fl{border-color:#b94e1a}
img{width:100%;aspect-ratio:2/3;object-fit:cover;display:block}
.chips{display:flex;margin:6px 0}.chips i{flex:1;height:30px;font-style:normal;font-size:9px;color:#fff;mix-blend-mode:normal;text-shadow:0 0 2px #000;padding:2px;overflow:hidden}
.demo{display:flex;justify-content:space-between;align-items:center;padding:6px;font-size:13px;font-weight:600}.demo span{padding:3px 10px;border-radius:12px}
figcaption{line-height:1.35;color:#bbb}em{color:#f2884b;font-style:normal}
</style><h1>${title}</h1><main>${body}</main>`;
fs.writeFileSync('media/contact-sheet.html', page('DS-050 contact sheet (posters; not in git)', rows.map((r) => card(r, true)).join('\n')));
fs.writeFileSync('results/swatches.html', page('DS-050 derived colours (no poster images)', rows.map((r) => card(r, false)).join('\n')));

// Summary.
const stat = (xs) => { const s = [...xs].sort((a, b) => a - b); return { min: s[0], median: s[Math.floor(s.length / 2)], max: s[s.length - 1] }; };
const by = (era) => rows.filter((r) => !era || r.era === era);
const summary = {
  count: rows.length,
  flags: Object.fromEntries(['no-colour', 'muddy-low-chroma', 'muddy-brown', 'garish-high-chroma', 'small-detail', 'raw-seed-fails-3-to-1'].map((f) => [f, { all: rows.filter((r) => r.flags.includes(f)).length, older: by('older').filter((r) => r.flags.includes(f)).length, modern: by('modern').filter((r) => r.flags.includes(f)).length }])),
  chroma: { older: stat(by('older').map((r) => r.chroma)), modern: stat(by('modern').map((r) => r.chroma)) },
  contrast: Object.fromEntries(Object.keys(rows[0].contrast).map((k) => [k, stat(rows.map((r) => r.contrast[k]))])),
  rawSeedBelow3: rows.filter((r) => r.contrast.rawOnRaised < 3).length,
  rawSeedBelow45: rows.filter((r) => r.contrast.rawOnRaised < 4.5).length,
  t80Below45OnRaised: rows.filter((r) => r.contrast.t80OnRaised < 4.5).length,
  t80Below45OnBase: rows.filter((r) => r.contrast.t80OnBase < 4.5).length,
  t20onT80Below45: rows.filter((r) => r.contrast.t20OnT80 < 4.5).length,
  whiteOverScrim72Below45: rows.filter((r) => r.contrast.whiteOverScrim72 < 4.5).length,
};
fs.writeFileSync('results/summary.json', JSON.stringify(summary, null, 1));
console.log(JSON.stringify(summary));
for (const r of rows) console.log(r.id, r.era.padEnd(6), r.seed, `C${r.chroma} T${r.tone} H${r.hue}`.padEnd(14), 'sh', r.seedShare, 'raw', r.contrast.rawOnRaised, 'a', r.contrast.minScrimAlpha, r.flags.join(','), '|', r.title.slice(0, 26));
// Montage for hand review, not for git.
const W = 170, H = 330, cols = 10; const composites = [];
for (const [i, r] of rows.entries()) {
  const p = manifest.posters.find((x) => x.id === r.id);
  const x = (i % cols) * W, y = Math.floor(i / cols) * H;
  composites.push({ input: await sharp('media/posters/' + p.local).removeAlpha().resize(W - 6, 240, { fit: 'cover', position: 'top' }).toBuffer(), left: x + 3, top: y + 3 });
  const chip = (hex, cw) => sharp({ create: { width: cw, height: 60, channels: 3, background: hex } }).png().toBuffer();
  composites.push({ input: await chip(r.seed, 54), left: x + 3, top: y + 246 });
  composites.push({ input: await chip(r.tones[80], 54), left: x + 58, top: y + 246 });
  composites.push({ input: await chip(r.tones[40], 54), left: x + 113, top: y + 246 });
  composites.push({ input: Buffer.from(`<svg width="${W}" height="20"><text x="3" y="14" font-family="Helvetica" font-size="12" fill="white">${r.id} C${r.chroma} T${r.tone} ${r.era === 'older' ? 'old' : 'new'}</text></svg>`), left: x, top: y + 308 });
}
await sharp({ create: { width: W * cols, height: H * Math.ceil(rows.length / cols), channels: 3, background: '#1f1b18' } }).composite(composites).png().toFile('media/montage.png');
