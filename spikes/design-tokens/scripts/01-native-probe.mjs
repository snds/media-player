// DS-011 probe 1: what does stock Style Dictionary do with modes and with 2025.10 values?
import StyleDictionary from 'style-dictionary';
import fs from 'node:fs';
const log = (...a) => console.log(...a);
const OUT = 'build/native';
fs.rmSync(OUT, { recursive: true, force: true });

// A. Hand it the DTCG resolver document as a token source.
log('--- A. resolver document as a source');
try {
  const sd = new StyleDictionary({ source: ['tokens/tokens.resolver.json'], log: { verbosity: 'verbose', warnings: 'warn' }, platforms: {} });
  await sd.hasInitialized;
  const flat = await sd.getPlatformTokens('x').catch(() => null);
  log('tokens found:', sd.allTokens?.length ?? 'n/a', JSON.stringify(Object.keys(sd.tokens ?? {})));
} catch (e) { log('threw:', e.message.split('\n')[0]); }

// B. Is there a mode, theme or resolver key anywhere in the public API?
log('--- B. public API keys');
log(Object.getOwnPropertyNames(StyleDictionary.prototype).filter(k => /mode|theme|resolv|permut|modifier/i.test(k)).join(', ') || '(none matching mode, theme, resolv, permut, modifier)');

// C. Stock order-based merge: base plus two mode files, no pre-build, stock formats and transform groups.
log('--- C. stock merge with one permutation (high-contrast x tv), stock platforms');
const sd = new StyleDictionary({
  source: ['tokens/reference.tokens.json', 'tokens/system.tokens.json', 'tokens/form/tv.tokens.json', 'tokens/theme/high-contrast.tokens.json'],
  log: { verbosity: 'verbose', warnings: 'warn', errors: { brokenReferences: 'console' } },
  platforms: {
    css: { transformGroup: 'css', buildPath: OUT + '/', files: [{ destination: 'tokens.css', format: 'css/variables', options: { outputReferences: false } }] },
    swift: { transformGroup: 'ios-swift', buildPath: OUT + '/', files: [{ destination: 'Tokens.swift', format: 'ios-swift/class.swift', options: { className: 'Tokens' } }] },
    compose: { transformGroup: 'compose', buildPath: OUT + '/', files: [{ destination: 'Tokens.kt', format: 'compose/object', options: { className: 'Tokens', packageName: 'ds' } }] },
  },
});
await sd.buildAllPlatforms();
