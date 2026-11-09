// Fails when a generated file doesn't match warm-cinema/tokens.json.
/* global console, process */
import { findDrift } from '../lib/generate.mjs';

const stale = findDrift();
if (stale.length) {
  console.error(`Stale: ${stale.join(', ')}. Run: pnpm --filter @web/tokens run build`);
  process.exit(1);
}
console.log('Generated tokens match the source.');
