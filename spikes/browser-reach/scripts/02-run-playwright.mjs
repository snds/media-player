// Runs the page in Playwright's Chromium, Firefox and WebKit. Needs to run outside the command sandbox.
// Usage: node scripts/02-run-playwright.mjs [--headed]
import { chromium, firefox, webkit } from 'playwright';
import { spawn } from 'node:child_process';
import path from 'node:path';
const headless = !process.argv.includes('--headed');
const mode = headless ? 'headless' : 'headed';
const here = path.resolve('build');
process.env.PLAYWRIGHT_BROWSERS_PATH = here + '/pw-browsers';
const srv = spawn('node', ['scripts/server.mjs'], { stdio: 'inherit' });
await new Promise((r) => setTimeout(r, 800));
const plans = [
  ['chromium', () => chromium.launch({ channel: 'chromium', headless, args: ['--autoplay-policy=no-user-gesture-required'] })],
  ['firefox', () => firefox.launch({ headless, firefoxUserPrefs: { 'media.autoplay.default': 0, 'media.autoplay.blocking_policy': 0 } })],
  ['webkit', () => webkit.launch({ headless })],
];
for (const [name, launch] of plans) {
  try {
    const b = await launch(); const page = await b.newPage();
    await page.goto(`http://127.0.0.1:8830/?auto=1&label=playwright-${name}-${mode}`);
    await page.waitForFunction('window.__done === true', null, { timeout: 300000 });
    console.log(name, 'done:', await page.evaluate(() => document.getElementById('log').textContent));
    await b.close();
  } catch (e) { console.log(name, 'FAILED:', e.message.split('\n')[0]); }
}
srv.kill(); process.exit(0);
