// Can each browser start inside the command sandbox? Uses only folders under build/.
import { chromium, firefox, webkit } from 'playwright';
import path from 'node:path';
const here = path.resolve('build');
const env = { ...process.env, HOME: here + '/home', TMPDIR: here + '/tmp', PLAYWRIGHT_BROWSERS_PATH: here + '/pw-browsers' };
const tries = [
  ['chromium new headless', () => chromium.launch({ channel: 'chromium', env, args: ['--disable-crashpad', '--disable-breakpad', '--no-sandbox', '--disable-gpu'] })],
  ['chromium persistent', () => chromium.launchPersistentContext(here + '/chrome-profile', { channel: 'chromium', env, args: ['--disable-crashpad', '--disable-breakpad', '--no-sandbox', '--disable-gpu'] })],
  ['firefox', () => firefox.launch({ env })],
  ['webkit', () => webkit.launch({ env })],
];
for (const [name, go] of tries) {
  try {
    const b = await Promise.race([go(), new Promise((_, r) => setTimeout(() => r(new Error('timeout 45s')), 45000))]);
    const page = await b.newPage();
    const ua = await page.evaluate(() => navigator.userAgent);
    console.log(name, 'STARTED', ua);
    await b.close();
  } catch (e) {
    const m = e.message.split('\n'); console.log(name, 'FAILED:', m[0].slice(0, 200));
    console.log(m.filter((l) => /Permission denied|not permitted|denied|Sandbox|sandbox|crash|fatal|abort/i.test(l)).slice(0, 6).map((l) => '   ' + l.slice(0, 200)).join('\n'));
  }
}
process.exit(0);
