// WEB-072, end to end: changing a library from Manage libraries, against the real server in headless
// Chromium (SRV-040's routes). The owner adds a library by browsing the server's folders to it, renames it,
// adds a second folder (browsed to as well), takes it out again, is told in plain words that the last
// folder can't be taken out, and deletes the library after a confirmation with Cancel focused. A second tab
// of the same sign-in sits on Home throughout, and follows each change there with no reload. Its own
// server, with the folder browser limited to one folder of synthetic test patterns made by FFmpeg, with
// made-up titles. No real films.
//
// Needs what browse-to-play.e2e.test.ts needs: the server binary, the LGPL FFmpeg and Playwright's Chromium.
//   pnpm --filter @web/e2e exec vitest run --config vitest.e2e.config.ts src/library-editing.e2e.test.ts
import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { chromium, type Browser } from 'playwright-core';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { startFront, type Front } from './front';
import { buildApp, claim, ffmpegTools, makeClip, OWNER, serverBinary, startServer, type RunningServer } from './server';

const FIRST = 'E2E Shelf Film One';
const SECOND = 'E2E Shelf Film Two';
const NAME = 'Shelf films';
const RENAMED = 'Renamed shelf';

let server: RunningServer;
let front: Front;
let browser: Browser;
let appDir: string;
// The one place the server's folder browser may show, with links resolved as the server shows it.
let shelf: string;

beforeAll(async () => {
  const bin = serverBinary();
  const tools = ffmpegTools();
  appDir = await buildApp('mp-e2e-library-editing-');
  shelf = realpathSync(mkdtempSync(path.join(tmpdir(), 'mp-e2e-shelf-')));
  // Different names and lengths. With the same file name in both folders (clip.mkv and clip.nfo), the
  // server on this Mac kept one film for the two once the second folder was added (reported for SRV-040).
  for (const [folder, title, seconds] of [
    ['Films A', FIRST, 2],
    ['Films B', SECOND, 3],
  ] as const) {
    mkdirSync(path.join(shelf, folder));
    makeClip(tools.ffmpeg, path.join(shelf, folder, `${title}.mkv`), seconds);
    writeFileSync(path.join(shelf, folder, `${title}.nfo`), `<movie><title>${title}</title><year>2003</year></movie>`);
  }
  server = await startServer(bin, tools.ffprobe, appDir, { MP_SERVER_LIBRARY__BROWSE_ROOTS: shelf });
  try {
    await claim(server);
    front = await startFront(server.origin);
    const executablePath = process.env['E2E_CHROMIUM'];
    browser = await chromium.launch({ headless: true, ...(executablePath ? { executablePath } : {}) });
  } catch (error) {
    console.error(server.logs());
    throw error;
  }
});

afterAll(async () => {
  if (process.env['E2E_SERVER_LOG'] && server) writeFileSync(process.env['E2E_SERVER_LOG'], server.logs());
  await browser?.close();
  await front?.close();
  await server?.stop();
  if (appDir) rmSync(appDir, { recursive: true, force: true });
  if (shelf) rmSync(shelf, { recursive: true, force: true });
});

describe('WEB-072: changing a library', () => {
  it('adds one by browsing, renames it, adds and takes out a folder, and deletes it, with Home following along', async () => {
    const context = await browser.newContext();
    const page = await context.newPage();
    await page.goto(`${front.origin}/`);
    await page.getByLabel('Username').fill(OWNER.username);
    await page.getByLabel('Password').fill(OWNER.password);
    await page.getByRole('button', { name: 'Sign in' }).click();
    await page.getByRole('heading', { name: 'Libraries' }).waitFor();

    // A second tab of the same sign-in, left on Home: it hears the changes through the first tab's channel.
    const home = await context.newPage();
    await home.goto(`${front.origin}/`);
    const homeLibraries = home.getByRole('list', { name: 'Libraries' });
    const homeRecent = home.getByRole('list', { name: 'Recently added' });
    await home.getByRole('heading', { name: 'Libraries' }).waitFor();

    // Add a library, browsing to its folder: the starting place the server gives, then Films A in it.
    await page.getByRole('button', { name: 'Manage libraries' }).click();
    await page.getByRole('button', { name: 'Add a library' }).click();
    await page.getByLabel('Name').fill(NAME);
    await page.getByRole('button', { name: "Browse the server's folders" }).click();
    const places = page.getByRole('list', { name: "Folders in The server's starting places" });
    // Only what the server returns: the one starting place it's set to show.
    await expect.poll(() => places.getByRole('button').allInnerTexts()).toEqual([shelf]);
    // Keyboard: Enter on the focused folder opens it, the arrow keys move along, Enter opens Films A.
    await page.keyboard.press('Enter');
    const inShelf = page.getByRole('list', { name: `Folders in ${shelf}` });
    await expect.poll(() => inShelf.getByRole('button').allInnerTexts()).toEqual(['Films A', 'Films B']);
    await page.keyboard.press('End');
    await page.keyboard.press('ArrowUp');
    await page.keyboard.press('Enter');
    const folderA = path.join(shelf, 'Films A');
    await page.getByRole('button', { name: `Use ${folderA}` }).click();
    expect(await page.getByLabel('Folder on the server').inputValue()).toBe(folderA);
    await page.getByRole('button', { name: 'Add library' }).click();
    const recent = page.getByRole('list', { name: 'Recently added' });
    await recent.getByRole('button', { name: new RegExp(`^${FIRST}`) }).waitFor({ timeout: 30_000 });
    await homeLibraries.getByRole('button', { name: NAME }).waitFor({ timeout: 30_000 });
    await homeRecent.getByRole('button', { name: new RegExp(`^${FIRST}`) }).waitFor({ timeout: 30_000 });

    // Listed with its count and last scan.
    await page.getByRole('button', { name: 'Manage libraries' }).click();
    const list = page.getByRole('list', { name: 'Your libraries' });
    const card = list.getByRole('listitem', { name: NAME });
    await expect.poll(() => card.innerText(), { timeout: 30_000 }).toMatch(/Films · 1 folder · 1 film/);
    expect(await card.innerText()).toMatch(/Last scan finished|A scan is running/);

    // Rename it.
    await page.getByRole('button', { name: `Rename or change type of ${NAME}` }).click();
    const dialog = page.getByRole('dialog');
    await dialog.getByLabel('Name').fill(RENAMED);
    await dialog.getByRole('button', { name: 'Save' }).click();
    await page.getByRole('status').filter({ hasText: `Renamed ${NAME} to ${RENAMED}.` }).waitFor();
    const renamed = list.getByRole('listitem', { name: RENAMED });
    await renamed.waitFor();
    await homeLibraries.getByRole('button', { name: RENAMED }).waitFor({ timeout: 30_000 });

    // Add a second folder, browsed to.
    await page.getByRole('button', { name: `Add a folder to ${RENAMED}` }).click();
    await dialog.getByRole('button', { name: "Browse the server's folders" }).click();
    await dialog.getByRole('list', { name: "Folders in The server's starting places" }).getByRole('button', { name: shelf }).click();
    const shelfList = dialog.getByRole('list', { name: `Folders in ${shelf}` });
    // Films A is already in this library, and says so.
    const aButton = shelfList.getByRole('button', { name: 'Films A' });
    await aButton.waitFor();
    const noteId = await aButton.getAttribute('aria-describedby');
    expect(await page.locator(`#${noteId}`).innerText()).toBe(`Already in ${RENAMED}`);
    await shelfList.getByRole('button', { name: 'Films B' }).click();
    const folderB = path.join(shelf, 'Films B');
    await dialog.getByRole('button', { name: `Use ${folderB}` }).click();
    await dialog.getByRole('button', { name: 'Add folder' }).click();
    await page.getByRole('status').filter({ hasText: `Added ${folderB} to ${RENAMED}.` }).waitFor();
    const folders = renamed.getByRole('list', { name: `Folders of ${RENAMED}` });
    await expect.poll(() => folders.innerText()).toContain(folderB);
    // Its film arrives on Home, in the other tab, with no reload.
    await homeRecent.getByRole('button', { name: new RegExp(`^${SECOND}`) }).waitFor({ timeout: 30_000 });
    await expect.poll(() => renamed.innerText(), { timeout: 30_000 }).toMatch(/2 folders · 2 films/);

    // Take Films B out again, after asking.
    await page.getByRole('button', { name: `Take out ${folderB} from ${RENAMED}` }).click();
    await expect.poll(() => page.evaluate(() => document.activeElement?.textContent)).toBe('Cancel');
    expect(await dialog.innerText()).toContain('their films and episodes stay, with their details and watch history');
    await dialog.getByRole('button', { name: 'Take it out' }).click();
    await page.getByRole('status').filter({ hasText: `Took ${folderB} out of ${RENAMED}.` }).waitFor();
    await expect.poll(() => folders.innerText()).not.toContain(folderB);

    // The last folder can't be taken out: the server's 409, said in plain words beside the button.
    await page.getByRole('button', { name: `Take out ${folderA} from ${RENAMED}` }).click();
    await dialog.getByRole('button', { name: 'Take it out' }).click();
    await expect.poll(() => dialog.getByRole('alert').innerText()).toBe(
      "This is the library's only folder, and a library keeps at least one. Add another folder first, or delete the whole library instead.",
    );
    await dialog.getByRole('button', { name: 'Cancel' }).click();
    await dialog.waitFor({ state: 'detached' });

    // Delete it, after a confirmation that says watch history is kept, with Cancel focused.
    await page.getByRole('button', { name: `Delete ${RENAMED}` }).click();
    await expect.poll(() => page.evaluate(() => document.activeElement?.textContent)).toBe('Cancel');
    const asked = await dialog.innerText();
    expect(asked).toContain('Nothing on disk is touched');
    expect(asked).toContain('Watch history is kept.');
    await dialog.getByRole('button', { name: 'Delete library' }).click();
    await page.getByRole('status').filter({ hasText: `Deleted ${RENAMED}.` }).waitFor();
    await list.getByRole('listitem', { name: RENAMED }).waitFor({ state: 'detached' });

    // Home, in the other tab, drops it with no reload; and on this tab after going back.
    await expect.poll(() => homeLibraries.getByRole('button', { name: RENAMED }).count(), { timeout: 30_000 }).toBe(0);
    await expect.poll(() => homeRecent.getByRole('button', { name: new RegExp(`^${FIRST}`) }).count(), { timeout: 30_000 }).toBe(0);
    await page.getByRole('button', { name: 'Back to Home' }).click();
    await page.getByRole('heading', { name: 'Libraries' }).waitFor();
    await expect.poll(() => page.getByRole('list', { name: 'Libraries' }).getByRole('button', { name: RENAMED }).count()).toBe(0);
  });
});
