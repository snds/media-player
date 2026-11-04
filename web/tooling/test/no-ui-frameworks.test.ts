import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { ESLint } from 'eslint';
import { describe, expect, it } from 'vitest';
import { isBannedPackage } from '../eslint/no-ui-frameworks.js';

const WEB = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
// The real project config, so this proves what `pnpm lint` and CI do, not a test-only setup.
const eslint = new ESLint({ cwd: WEB, overrideConfigFile: path.join(WEB, 'eslint.config.js') });

async function lintRuleHits(code: string, file = 'apps/browser/src/banned-import-probe.ts'): Promise<string[]> {
  const [result] = await eslint.lintText(code, { filePath: path.join(WEB, file) });
  return (result?.messages ?? []).filter((m) => m.ruleId === 'local/no-ui-frameworks').map((m) => m.message);
}

describe('banned imports fail lint', () => {
  const forms: Record<string, string> = {
    'default import': `import React from 'react'; export { React };`,
    'named import': `import { useState } from 'react'; export { useState };`,
    'subpath import': `import { render } from 'react-dom/client'; export { render };`,
    'side-effect import': `import 'jquery';`,
    'type import': `import type { FC } from 'react'; export type X = FC;`,
    're-export': `export { useState } from 'react';`,
    'export all': `export * from 'vue';`,
    'dynamic import': `export const load = () => import('jquery');`,
    'require call': `declare const require: (s: string) => unknown; export const x = require('preact');`,
    'import type expression': `export type X = import('react').FC;`,
    'import equals': `import x = require('svelte'); export { x };`,
  };
  for (const [name, code] of Object.entries(forms)) {
    it(name, async () => {
      expect(await lintRuleHits(code)).toHaveLength(1);
    });
  }

  it('also inside packages and tests', async () => {
    expect(await lintRuleHits(`import 'react';`, 'packages/ui/src/x.test.tsx')).toHaveLength(1);
  });

  it('gives a clear message', async () => {
    const [msg] = await lintRuleHits(`import 'jquery';`);
    expect(msg).toContain('"jquery"');
    expect(msg).toContain('Solid only');
  });

  it.each(['react', 'react-dom', 'react-router', 'preact', 'vue', '@vue/reactivity', 'svelte', '@angular/core', 'jquery', 'lit', 'alpinejs', 'htmx.org', '@ark-ui/react', '@ark-ui/vue', '@tanstack/react-query', 'mithril', '@types/react'])(
    '%s is banned',
    (name) => {
      expect(isBannedPackage(name)).toBe(true);
    },
  );
});

describe('allowed imports pass', () => {
  it.each(['solid-js', 'solid-js/web', '@solidjs/router', '@solidjs/testing-library', '@ark-ui/solid', '@zag-js/dialog', 'vite', './react', '../vue/thing', 'reactive-thing', 'preactivate', 'view-transitions'])(
    '%s is allowed',
    (name) => {
      expect(isBannedPackage(name)).toBe(false);
    },
  );

  it('a Solid file has no rule hits', async () => {
    expect(await lintRuleHits(`import { createSignal } from 'solid-js'; export const s = createSignal(0);`)).toEqual([]);
  });
});

describe('the workspace holds no banned package', () => {
  const manifests = (dir: string): string[] =>
    fs.readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
      if (e.name === 'node_modules' || e.name === 'dist') return [];
      const p = path.join(dir, e.name);
      if (e.isDirectory()) return manifests(p);
      return e.name === 'package.json' ? [p] : [];
    });

  it('in any package.json', () => {
    const found = manifests(WEB).flatMap((f) => {
      const j = JSON.parse(fs.readFileSync(f, 'utf8')) as Record<string, Record<string, string> | undefined>;
      const deps = { ...j['dependencies'], ...j['devDependencies'], ...j['peerDependencies'], ...j['optionalDependencies'] };
      return Object.keys(deps).filter(isBannedPackage).map((d) => `${path.relative(WEB, f)}: ${d}`);
    });
    expect(found).toEqual([]);
  });

  it('in the lockfile, so not as a transitive dependency either', () => {
    const lock = fs.readFileSync(path.join(WEB, 'pnpm-lock.yaml'), 'utf8');
    const section = lock.slice(lock.indexOf('\npackages:'), lock.indexOf('\nsnapshots:'));
    const names = [...section.matchAll(/^ {2}'?(@?[^@'\n]+)@[^:]+:$/gm)].map((m) => m[1] as string);
    expect(names.length).toBeGreaterThan(50);
    // react-is is a small type-checking helper, not a framework. It arrives only through a test library:
    // @testing-library/dom -> pretty-format -> react-is. Nothing in the shipped app uses it, and importing
    // it directly still fails the lint rule. Any other match fails here.
    const allowedTransitive = ['react-is'];
    expect(names.filter(isBannedPackage).filter((n) => !allowedTransitive.includes(n))).toEqual([]);
  });
});
