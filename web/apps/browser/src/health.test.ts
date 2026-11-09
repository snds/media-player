// SRV-048 on the web: how loud the health card is for each file watching status, the numbers behind it,
// and the fix laid out to copy. The server writes the words; these rules only arrange them.
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { watchingView, type FileWatching } from './health';

const base: FileWatching = {
  status: 'ok',
  summary: 'Linux allows 524,288 folder watches, and the libraries need about 11,375.',
  backend: 'inotify',
  max_user_watches: 524_288,
  max_user_instances: 128,
  folders: 9_100,
  watches_needed: 11_375,
  refused_folders: 0,
  in_container: false,
  reconcile: { every_secs: 900, covering: false },
  checked_at_ms: 1_800_000_000_000,
};

const fix = {
  on_host: true,
  file_path: '/etc/sysctl.d/60-media-server-inotify.conf',
  file_lines: ['fs.inotify.max_user_watches = 524288', 'fs.inotify.max_user_instances = 512'],
  apply_command: 'sudo sysctl -p /etc/sysctl.d/60-media-server-inotify.conf',
  steps: ['This server runs in a container. Do these steps on the host.', 'Create the file.', 'Apply it now.', 'The server sees it.'],
};

describe('SRV-048: the file watching card', () => {
  it.each([
    ['ok', 'calm', 'Working'],
    ['not_applicable', 'calm', 'Nothing to check on this system'],
    ['off', 'calm', 'Turned off'],
    ['not_checked', 'calm', 'Not checked yet'],
    ['low', 'attention', 'Worth fixing: the limit is low'],
    ['refused', 'urgent', 'Needs a fix: some folders aren’t watched'],
  ] as const)('%s is %s, and says "%s" above the server’s own summary', (status, tone, state) => {
    const view = watchingView({ ...base, status, summary: `Summary for ${status}.` });
    expect(view).toMatchObject({ tone, state, summary: `Summary for ${status}.` });
  });

  it('a status added after this code is calm, in the server’s words', () => {
    const view = watchingView({ ...base, status: 'melting' as FileWatching['status'] });
    expect(view.tone).toBe('calm');
    expect(view.summary).toBe(base.summary);
  });

  it('gives the numbers behind it only where the server has them', () => {
    expect(watchingView(base).numbers).toBe('Limit: 524,288 watches. Needed: about 11,375 for 9,100 folders.');
    expect(watchingView({ ...base, status: 'refused', max_user_watches: 8_192, refused_folders: 1 }).numbers).toBe(
      'Limit: 8,192 watches. Needed: about 11,375 for 9,100 folders. Not watched: 1 library folder.',
    );
    expect(watchingView({ ...base, refused_folders: 3 }).numbers).toContain('Not watched: 3 library folders.');
    expect(watchingView({ ...base, folders: null }).numbers).toBe('Limit: 524,288 watches. Needed: about 11,375.');
    // macOS and Windows: nothing to count.
    const mac: FileWatching = { status: 'not_applicable', summary: 'No limit.', backend: 'fsevents', refused_folders: 0, in_container: false };
    expect(watchingView(mac).numbers).toBeUndefined();
  });

  it('lays out the fix: the file’s lines as one text to copy, the command, the steps in order, and whether it’s for the host', () => {
    const view = watchingView({ ...base, status: 'refused', fix });
    expect(view.fix).toEqual({
      onHost: true,
      filePath: fix.file_path,
      fileText: 'fs.inotify.max_user_watches = 524288\nfs.inotify.max_user_instances = 512',
      applyCommand: fix.apply_command,
      steps: fix.steps,
    });
    expect(watchingView(base).fix).toBeUndefined();
  });
});

describe('health.css', () => {
  const here = path.dirname(fileURLToPath(import.meta.url));
  const css = fs.readFileSync(path.join(here, 'health.css'), 'utf8');
  const tokens = fs.readFileSync(createRequire(import.meta.url).resolve('@web/tokens/tokens.css'), 'utf8');

  it('uses tokens only, each of which exists', () => {
    const used = [...css.matchAll(/var\((--[\w-]+)\)/g)].map((m) => m[1]!);
    expect(used.length).toBeGreaterThan(5);
    for (const name of used) expect(tokens, name).toContain(`${name}:`);
    expect(css).not.toMatch(/#[0-9a-f]{3,8}\b|rgba?\(|hsla?\(|\b\d+m?s\b/i);
    for (const line of css.split('\n').filter((l) => /^\s*(font|color|background|letter-spacing|padding|border-radius|gap)\b/.test(l))) {
      expect(line).toContain('var(--');
    }
  });
});
