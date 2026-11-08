import { readFile } from 'node:fs/promises';
import { describe, expect, it } from 'vitest';
import { SOURCE, TARGET, render } from '../scripts/generate.mjs';

const read = (url: URL) => readFile(url, 'utf8');

describe('WEB-010: the generated client matches the server document', () => {
  it('src/generated/schema.ts is what the generator makes from server/openapi/openapi.json', async () => {
    const expected = await render(await read(SOURCE));
    // On failure: pnpm --filter @web/api run generate
    expect(await read(TARGET)).toBe(expected);
  });

  it('notices a change in the server document', async () => {
    const document = JSON.parse(await read(SOURCE));
    document.paths['/api/v1/made-up'] = {
      get: { operationId: 'made_up', responses: { '204': { description: 'Nothing' } } },
    };
    const changed = await render(JSON.stringify(document));
    expect(changed).not.toBe(await read(TARGET));
    expect(changed).toContain('"/api/v1/made-up"');
  });

  it('covers every operation the server lists', async () => {
    const document = JSON.parse(await read(SOURCE));
    const generated = await read(TARGET);
    const ids = Object.values(document.paths).flatMap((item) =>
      Object.values(item as Record<string, { operationId?: string }>)
        .map((op) => op.operationId)
        .filter((id): id is string => typeof id === 'string'),
    );
    expect(ids.length).toBeGreaterThan(40);
    for (const id of ids) expect(generated).toContain(`operations["${id}"]`);
  });

  it('records the document version a server reports as spec_version', async () => {
    const document = JSON.parse(await read(SOURCE));
    const { specVersion } = await import('./generated/schema');
    expect(specVersion).toBe(document.info.version);
  });
});
