// Validation has three layers, because the probe in tokens/docs/resolver-decision.md showed no single one
// catches everything: the official JSON schema, Terrazzo's parser, and our own rules.
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { DEFAULT_SRC, RESOLVER_FILE, TOKENS_ROOT, allTokenFiles, parseResolver, tokenFilesOf } from './table.mjs';

const require = createRequire(import.meta.url);
const Ajv = require('ajv').default;
const addFormats = require('ajv-formats').default;

const loadSchema = (name) => JSON.parse(fs.readFileSync(path.join(TOKENS_ROOT, 'schema', name), 'utf8'));
const compile = (schema) => {
  const ajv = new Ajv({ allErrors: true, strict: false });
  addFormats(ajv);
  return ajv.compile(schema);
};
const describe = (errors) => errors.slice(0, 3).map((e) => `${e.instancePath || '/'} ${e.message}`).join('; ');

const RAW_VALUES_BANNED = new Set(['color', 'duration', 'cubicBezier']);
export const PLACEHOLDER_PREFIX = 'PLACEHOLDER';

function inheritedTypes(obj, inherited, out, prefix = []) {
  const type = obj.$type ?? inherited;
  for (const [k, v] of Object.entries(obj)) {
    if (k.startsWith('$') || typeof v !== 'object' || v === null) continue;
    if ('$value' in v) out.push({ id: [...prefix, k].join('.'), type: v.$type ?? type, value: v.$value });
    else inheritedTypes(v, type, out, [...prefix, k]);
  }
  return out;
}

const isAlias = (v) => typeof v === 'string' && /^\{[^}]+\}$/.test(v);

/** Rules DTCG can't express. Returns error strings. */
export function ourRules(srcDir, doc) {
  const errors = [];
  const files = tokenFilesOf(doc);
  const read = (f) => JSON.parse(fs.readFileSync(path.join(srcDir, f), 'utf8'));
  const base = new Map();

  for (const f of allTokenFiles(doc)) {
    const parsed = read(f);
    if (!String(parsed.$description ?? '').startsWith(PLACEHOLDER_PREFIX)) {
      errors.push(`${f}: must say its values are placeholders in the root $description, until DS-003 to DS-006 close.`);
    }
    for (const t of inheritedTypes(parsed, undefined, [])) {
      if (!t.type) errors.push(`${f}: ${t.id} has no $type, on the token or a parent group.`);
    }
  }

  const tierPaths = {};
  for (const [tier, list] of Object.entries(files.sets)) {
    tierPaths[tier] = new Set();
    for (const f of list) {
      for (const t of inheritedTypes(read(f), undefined, [])) {
        if (base.has(t.id)) errors.push(`${f}: ${t.id} is already defined in ${base.get(t.id)}.`);
        base.set(t.id, f);
        tierPaths[tier].add(t.id);
        if (tier === 'reference' && isAlias(t.value)) errors.push(`${f}: ${t.id} is a reference token, so it must hold a raw value.`);
        if (tier !== 'reference' && RAW_VALUES_BANNED.has(t.type) && !isAlias(t.value)) {
          errors.push(`${f}: ${t.id} must alias a reference token; raw ${t.type} values belong in the reference tier.`);
        }
      }
    }
  }

  for (const [axis, contexts] of Object.entries(files.modifiers)) {
    for (const [ctx, list] of Object.entries(contexts)) {
      for (const f of list) {
        for (const t of inheritedTypes(read(f), undefined, [])) {
          if (!base.has(t.id)) errors.push(`${f}: ${axis}/${ctx} overrides ${t.id}, which no base set defines.`);
          if (tierPaths.reference?.has(t.id)) errors.push(`${f}: ${t.id} is a reference token; modes may override system and component tokens only.`);
          if (RAW_VALUES_BANNED.has(t.type) && !isAlias(t.value)) errors.push(`${f}: ${t.id} must alias a reference token.`);
        }
      }
    }
  }
  return errors;
}

/** Runs all three layers. Returns { errors, fileCount }. */
export async function validateTokens(srcDir = DEFAULT_SRC) {
  const errors = [];
  const resolverPath = path.join(srcDir, RESOLVER_FILE);
  const doc = JSON.parse(fs.readFileSync(resolverPath, 'utf8'));

  const checkResolver = compile(loadSchema('dtcg-2025.10-resolver.json'));
  if (!checkResolver(doc)) errors.push(`${RESOLVER_FILE}: ${describe(checkResolver.errors)}`);

  const checkFormat = compile(loadSchema('dtcg-2025.10-format.json'));
  const files = allTokenFiles(doc);
  for (const f of files) {
    const parsed = JSON.parse(fs.readFileSync(path.join(srcDir, f), 'utf8'));
    if (!checkFormat(parsed)) errors.push(`${f}: ${describe(checkFormat.errors)}`);
    // The schema checks a value only when the token states its own $type. Most tokens inherit it from a
    // group, so each one is checked again with its effective type filled in.
    for (const t of inheritedTypes(parsed, undefined, [])) {
      if (t.type && !checkFormat({ t: { $type: t.type, $value: t.value } })) {
        errors.push(`${f}: ${t.id}: ${describe(checkFormat.errors)}`);
      }
    }
  }

  errors.push(...ourRules(srcDir, doc));

  try {
    await parseResolver(srcDir);
  } catch (e) {
    errors.push(`Terrazzo: ${String(e.message).replace(/\s+/g, ' ').slice(0, 300)}`);
  }
  return { errors, fileCount: files.length + 1 };
}
