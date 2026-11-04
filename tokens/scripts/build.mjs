// Generates every output from tokens/src.
import { renderAll, writeAll } from '../lib/drift.mjs';

const { table, files } = await renderAll();
writeAll(files);
console.log(`${table.tokens.length} tokens, ${table.modes.length} allowed mode combinations.`);
for (const [rel, body] of Object.entries(files)) console.log(`  ${rel} (${(body.length / 1024).toFixed(1)} KB)`);
