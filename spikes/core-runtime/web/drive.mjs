// usage: node drive.mjs <chromium-path> <url> <results-dir>
// Loads the page in headless Chromium, captures its log, takes screenshots and uses real key events.
import { chromium } from 'playwright-core';
import { writeFileSync } from 'node:fs';
const [exe, url, out] = process.argv.slice(2);
const browser = await chromium.launch({ executablePath: exe, headless: true });
const page = await browser.newPage({ viewport: { width: 1920, height: 1080 } });
const lines = [];
page.on('console', (m) => lines.push(m.text()));
page.on('pageerror', (e) => lines.push(`PAGE-ERROR ${e.message}`));
await page.goto(url);
for (let i = 0; i < 300 && !lines.some((l) => l.startsWith('SPIKE-DONE') || l.startsWith('PAGE-ERROR')); i++) {
  await page.waitForTimeout(500);
}
await page.waitForTimeout(500);
await page.screenshot({ path: `${out}/browser-home.png` });
// Real keys: move to the first card, then select. The core should answer with a banner.
await page.keyboard.press('Tab');
await page.keyboard.press('Tab');
await page.keyboard.press('Enter');
await page.waitForTimeout(300);
lines.push(`BANNER ${await page.evaluate(() => document.querySelector('.banner')?.textContent ?? 'none')}`);
await page.screenshot({ path: `${out}/browser-keyboard.png` });
lines.push(`BROWSER ${browser.version()}`);
writeFileSync(`${out}/browser.txt`, lines.join('\n') + '\n');
await browser.close();
