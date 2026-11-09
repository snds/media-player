// Regenerates generated/tokens.css and generated/tokens.ts from warm-cinema/tokens.json.
/* global console */
import { writeAll } from '../lib/generate.mjs';

for (const rel of writeAll()) console.log(`wrote ${rel}`);
