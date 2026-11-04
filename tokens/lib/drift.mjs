// The single list of generated files, and the check that they match the source.
import fs from 'node:fs';
import path from 'node:path';
import { DEFAULT_SRC, TOKENS_ROOT, buildTable } from './table.mjs';
import { generateCss, generateTs } from './gen-web.mjs';
import { generateSwift } from './gen-swift.mjs';
import { generateKotlin } from './gen-kotlin.mjs';

export const OUTPUTS = {
  css: 'generated/web/tokens.css',
  ts: 'generated/web/tokens.ts',
  table: 'generated/table.json',
  swift: 'swift/DSTokens/Sources/DSTokens/DSTokens.swift',
  kotlin: 'kotlin/ds-tokens/src/main/kotlin/ds/tokens/DSTokens.kt',
};

export async function renderAll(srcDir = DEFAULT_SRC) {
  const table = await buildTable(srcDir);
  return {
    table,
    files: {
      [OUTPUTS.css]: generateCss(table),
      [OUTPUTS.ts]: generateTs(table),
      [OUTPUTS.table]: JSON.stringify(table, null, 1) + '\n',
      [OUTPUTS.swift]: generateSwift(table),
      [OUTPUTS.kotlin]: generateKotlin(table),
    },
  };
}

export function writeAll(files, root = TOKENS_ROOT) {
  for (const [rel, body] of Object.entries(files)) {
    const f = path.join(root, rel);
    fs.mkdirSync(path.dirname(f), { recursive: true });
    fs.writeFileSync(f, body);
  }
}

/** Returns the generated files that differ from what the source produces. */
export async function findDrift({ srcDir = DEFAULT_SRC, root = TOKENS_ROOT } = {}) {
  const { files } = await renderAll(srcDir);
  return Object.entries(files)
    .filter(([rel, body]) => {
      const f = path.join(root, rel);
      return !fs.existsSync(f) || fs.readFileSync(f, 'utf8') !== body;
    })
    .map(([rel]) => rel);
}
