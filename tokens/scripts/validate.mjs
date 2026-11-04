// Validates tokens/src against the DTCG 2025.10 schemas, Terrazzo's parser and our rules.
import { validateTokens } from '../lib/validate.mjs';

const { errors, fileCount } = await validateTokens();
if (errors.length) {
  console.error(`Token validation failed with ${errors.length} error(s):`);
  for (const e of errors) console.error(`  ${e}`);
  process.exit(1);
}
console.log(`${fileCount} files valid (DTCG 2025.10 schemas, Terrazzo parser, our rules).`);
