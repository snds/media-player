import test from 'node:test';
import assert from 'node:assert/strict';
import { validateTokens } from '../lib/validate.mjs';
import { tempSrc } from './helpers.mjs';

test('the real token files pass', async () => {
  const { errors, fileCount } = await validateTokens();
  assert.deepEqual(errors, []);
  assert.equal(fileCount, 21);
});

// The ten invalid cases from the probe in docs/resolver-decision.md, then six of our own rules.
const FILE = 'system/size.tokens.json';
const put = (token) => ({ edit }) => edit(FILE, (j) => { j.size.broken = token; });
const cases = {
  'broken alias': [put({ $value: '{size.nope}' }), /Terrazzo|nope/],
  'circular alias': [({ edit }) => edit(FILE, (j) => { j.size.a = { $value: '{size.b}' }; j.size.b = { $value: '{size.a}' }; }), /ircular/],
  'unknown dimension unit': [put({ $value: { value: 1, unit: 'em' } }), /size\.tokens\.json/],
  'unknown duration unit': [({ edit }) => edit('reference/motion.tokens.json', (j) => { j.motion.scale.duration.bad = { $value: { value: 1, unit: 'min' } }; }), /motion\.tokens\.json|duration/],
  'string colour': [({ edit }) => edit('reference/color.tokens.json', (j) => { j.color.palette.bad = { $value: '#fff' }; }), /color\.tokens\.json/],
  'two-component colour': [({ edit }) => edit('reference/color.tokens.json', (j) => { j.color.palette.bad = { $value: { colorSpace: 'srgb', components: [1, 1] } }; }), /color\.tokens\.json/],
  'unknown type': [put({ $type: 'wibble', $value: 1 }), /size\.tokens\.json/],
  'alias to the wrong type': [put({ $type: 'dimension', $value: '{color.accent}' }), /Terrazzo|alias/],
  'cubic bezier out of range': [({ edit }) => edit('reference/motion.tokens.json', (j) => { j.motion.scale.easing.bad = { $value: [0, 0, 2, 1] }; }), /motion\.tokens\.json|bezier/],
  'no type anywhere': [({ edit }) => edit('component/scrubber.tokens.json', (j) => { j.scrubber.bad = { $value: { value: 1, unit: 'px' } }; }), /has no \$type/],
  'missing placeholder note': [({ edit }) => edit(FILE, (j) => { delete j.$description; }), /placeholders/],
  'raw colour outside the reference tier': [({ edit }) => edit('system/color.tokens.json', (j) => { j.color.accent = { $value: { colorSpace: 'srgb', components: [1, 0, 0] } }; }), /must alias a reference token/],
  'alias in the reference tier': [({ edit }) => edit('reference/size.tokens.json', (j) => { j.size.scale.bad = { $value: '{size.scale.1}' }; }), /must hold a raw value/],
  'mode overrides a reference token': [({ edit }) => edit('modes/form/tv.tokens.json', (j) => { j.size.scale = { 1: { $value: { value: 99, unit: 'px' } } }; }), /reference token/],
  'mode adds a new token': [({ edit }) => edit('modes/form/tv.tokens.json', (j) => { j.size.brandNew = { $value: { value: 1, unit: 'px' } }; }), /no base set defines/],
  'token defined twice': [({ edit }) => edit('system/focus.tokens.json', (j) => { j.size = { $type: 'dimension', hit: { min: { $value: { value: 1, unit: 'px' } } } }; }), /already defined/],
};

for (const [name, [change, pattern]] of Object.entries(cases)) {
  test(`refuses: ${name}`, async () => {
    const { errors } = await validateTokens(tempSrc(change));
    assert.ok(errors.length > 0, 'expected at least one error');
    assert.match(errors.join('\n'), pattern);
  });
}

test('refuses a resolver file that breaks the resolver schema', async () => {
  const dir = tempSrc(({ edit }) => edit('tokens.resolver.json', (j) => { delete j.resolutionOrder; }));
  await assert.rejects(validateTokens(dir).then((r) => {
    if (r.errors.length) throw new Error(r.errors.join('\n'));
  }), /resolutionOrder/);
});
