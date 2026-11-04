// Fails when a generated file doesn't match tokens/src. Generated files are committed, so this is the
// guard against hand edits and against a source change that forgot to rebuild.
import { findDrift } from '../lib/drift.mjs';

const drifted = await findDrift();
if (drifted.length) {
  console.error('Generated token files differ from tokens/src:');
  for (const f of drifted) console.error(`  tokens/${f}`);
  console.error('Generated files must not be edited by hand. Change tokens/src, then run: pnpm --dir tokens run build');
  process.exit(1);
}
console.log('Generated token files match tokens/src.');
