// WEB-080: the rules of Fix match, without a DOM. What's typed is read as the server reads it, a request is
// built only when it's complete (a split names which side keeps the watch history), refusals are said in
// plain words in the right place, and a preview reads as before and after.
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { ApiProblem } from '@web/api';
import {
  appliedLine,
  buildRequest,
  candidateNote,
  factsRows,
  fileNames,
  filesWords,
  historyWords,
  idWords,
  itemHeading,
  locksWords,
  movedLine,
  readId,
  readIds,
  readSearch,
  readYear,
  sayCandidatesError,
  sayFixError,
  searchedLine,
  type FixMatchResult,
} from './fix-match';

const problem = (status: number, title: string, extra: Record<string, unknown> = {}) =>
  new ApiProblem(status, { type: 'urn:x', status, title, code: 'X', correlation_id: 'c', retryable: false, ...extra });

describe('what a person types', () => {
  it('reads IDs as the server does', () => {
    expect(readId('tmdb:900101')).toEqual({ provider: 'tmdb', value: '900101' });
    expect(readId(' TVDB : 700001 ')).toEqual({ provider: 'tvdb', value: '700001' });
    expect(readId('imdb:tt9000101')).toEqual({ provider: 'imdb', value: 'tt9000101' });
    expect(readId('tt9000101')).toEqual({ provider: 'imdb', value: 'tt9000101' });
    expect(readId('imdb:9000101')).toBeUndefined();
    expect(readId('tmdb:abc')).toBeUndefined();
    expect(readId('anidb:12')).toBeUndefined();
    expect(readId('tmdb:1234567890123')).toBeUndefined();
  });

  it('reads the search box as an ID, a title and year, a year, or a title', () => {
    expect(readSearch('tmdb:900101')).toEqual({ id: 'tmdb:900101' });
    expect(readSearch('tt9000101')).toEqual({ id: 'imdb:tt9000101' });
    expect(readSearch('Harbor Light 2001')).toEqual({ title: 'Harbor Light', year: 2001 });
    expect(readSearch('Harbor Light (2001)')).toEqual({ title: 'Harbor Light', year: 2001 });
    expect(readSearch('Harbor.Light.2001')).toEqual({ title: 'Harbor.Light', year: 2001 });
    expect(readSearch('2001')).toEqual({ year: 2001 });
    expect(readSearch('Harbor Light')).toEqual({ title: 'Harbor Light' });
    expect(readSearch('  ')).toHaveProperty('error');
    expect(readSearch('tmdb:abc')).toHaveProperty('error');
    expect(readSearch('x'.repeat(501))).toHaveProperty('error');
  });

  it('reads the year and IDs fields, empty meaning none', () => {
    expect(readYear('')).toEqual({});
    expect(readYear('2001')).toEqual({ year: 2001 });
    expect(readYear('1799')).toHaveProperty('error');
    expect(readYear('20o1')).toHaveProperty('error');
    expect(readIds('')).toEqual({ ids: [] });
    expect(readIds('tmdb:1, imdb:tt2')).toEqual({ ids: [{ provider: 'tmdb', value: '1' }, { provider: 'imdb', value: 'tt2' }] });
    expect(readIds('tmdb:1 tmdb:2')).toEqual({ error: 'Give one TMDB ID only.' });
    expect(readIds('tmdb:x')).toHaveProperty('error');
  });
});

describe('building a request', () => {
  it('a move sends the ticked files and the item chosen, and nothing set by hand', () => {
    expect(buildRequest({ kind: 'move', targetId: 'itm_2' }, ['file_b'], { title: 'ignored' }, 2)).toEqual({
      request: { action: 'move', file_ids: ['file_b'], target_item_id: 'itm_2' },
    });
    expect(buildRequest({ kind: 'move', targetId: 'itm_2' }, [], {}, 2)).toMatchObject({ field: 'files' });
  });

  it('a split must say which side keeps the watch history, and leave a file behind', () => {
    expect(buildRequest({ kind: 'split', history: undefined }, ['file_b'], {}, 2)).toEqual({ field: 'history', error: 'Choose which one keeps the watch history.' });
    expect(buildRequest({ kind: 'split', history: 'stays' }, ['file_a', 'file_b'], {}, 2)).toMatchObject({ field: 'files' });
    expect(buildRequest({ kind: 'split', history: 'stays' }, [], {}, 2)).toMatchObject({ field: 'files' });
    expect(buildRequest({ kind: 'split', history: 'moves' }, ['file_b'], { title: ' Harbor Night ', year: 2003, ids: [{ provider: 'tmdb', value: '9' }] }, 2)).toEqual({
      request: { action: 'split', file_ids: ['file_b'], watch_history: 'moves', title: 'Harbor Night', year: 2003, external_ids: [{ provider: 'tmdb', value: '9' }] },
    });
    expect(buildRequest({ kind: 'split', history: 'stays' }, ['file_b'], { title: '  ' }, 2)).toEqual({
      request: { action: 'split', file_ids: ['file_b'], watch_history: 'stays' },
    });
  });

  it('an edit sends what was set, and needs something to set', () => {
    expect(buildRequest({ kind: 'edit' }, ['file_a'], { title: 'Harbor Light', year: 2001 }, 1)).toEqual({ request: { action: 'edit', title: 'Harbor Light', year: 2001 } });
    expect(buildRequest({ kind: 'edit' }, [], {}, 1)).toMatchObject({ field: 'title' });
  });

  it('nothing chosen is said beside the choices', () => {
    expect(buildRequest(undefined, ['file_a'], {}, 2)).toMatchObject({ field: 'choice' });
  });
});

describe('refusals in plain words', () => {
  it('the 409 for a move that would hide history names how many profiles, beside the button', () => {
    const said = sayFixError(
      problem(409, 'This would leave an item with watch history and no files.', { code: 'REQUEST.NOT_ALLOWED', detail: '2 profile(s) have watch history on this item, and …' }),
      'Clip film (2001)',
    );
    expect(said.field).toBe('form');
    expect(said.error).toBe(
      "Not allowed: 2 profiles have watch history on Clip film (2001), and moving its last file would leave that history with nothing to play. Move the other item's files here instead, or set this item's title, year and IDs by hand.",
    );
    expect(sayFixError(problem(409, 'This would leave an item with watch history and no files.'), 'X').error).toMatch(/^Not allowed: X has watch history/);
  });

  it('the other 409s, and field errors, go where they belong', () => {
    expect(sayFixError(problem(409, 'A split must leave the item at least one file.'), 'X')).toMatchObject({ field: 'files' });
    expect(sayFixError(problem(409, "A file holding several episodes can't be split or moved yet."), 'X').error).toMatch(/several episodes/);
    expect(sayFixError(problem(400, 'Bad', { errors: [{ field: 'year', code: 'REQUEST.OUT_OF_RANGE' }] }), 'X')).toMatchObject({ field: 'year' });
    expect(sayFixError(problem(400, 'Bad', { errors: [{ field: 'external_ids', code: 'REQUEST.INVALID' }] }), 'X')).toMatchObject({ field: 'ids' });
    expect(sayFixError(problem(400, 'Bad', { errors: [{ field: 'watch_history', code: 'REQUEST.MISSING' }] }), 'X')).toMatchObject({ field: 'history' });
    expect(sayFixError(problem(400, 'Bad', { errors: [{ field: 'target_item_id', code: 'REQUEST.INVALID' }] }), 'X').error).toMatch(/same kind, in the same library/);
    expect(sayFixError(problem(400, 'Bad', { errors: [{ field: 'target_item_id', code: 'ITEM.NOT_FOUND' }] }), 'X').error).toMatch(/isn’t on the server any more/);
    expect(sayFixError(problem(403, 'No'), 'X').error).toBe("This account can't fix matches. Ask the person who runs this server.");
    expect(sayFixError(new TypeError('fetch failed'), 'X').error).toMatch(/Couldn't reach the server/);
    expect(sayCandidatesError(problem(400, 'Bad'))).toMatchObject({ field: 'search' });
    expect(sayCandidatesError(problem(500, 'Bad'))).toMatchObject({ field: 'form' });
  });
});

const split: FixMatchResult = {
  applied: false,
  read_again: true,
  items: [
    {
      id: 'itm_1',
      kind: 'movie',
      outcome: 'updated',
      before: { title: 'Harbor Light', year: 2001, external_ids: [{ provider: 'tmdb', value: '900101', is_locked: false }], locked_fields: [], file_ids: ['file_a', 'file_b'], watch_history_profiles: 2 },
      after: { title: 'Harbor Light', year: 2001, external_ids: [{ provider: 'tmdb', value: '900101', is_locked: false }], locked_fields: [], file_ids: ['file_a'], watch_history_profiles: 2 },
    },
    {
      kind: 'movie',
      outcome: 'created',
      after: { title: 'Harbor Night', year: 2003, external_ids: [], locked_fields: ['title', 'year'], file_ids: ['file_b'], watch_history_profiles: 0 },
    },
  ],
  moved_files: [{ file_id: 'file_b', relative_path: 'b/Harbor Night.mkv', from_item_id: 'itm_1' }],
};

describe('a preview, before and after', () => {
  const names = fileNames([{ id: 'file_a', relative_path: 'a/Harbor Light.mkv' }], split.moved_files);

  it('names each file, the item’s and the moved ones', () => {
    expect(names.get('file_a')).toBe('Harbor Light.mkv');
    expect(names.get('file_b')).toBe('Harbor Night.mkv');
    expect(filesWords(['file_a', 'file_x', 'file_y'], names)).toBe('Harbor Light.mkv and 2 other files');
    expect(filesWords(['file_x'], names)).toBe('1 file');
    expect(filesWords([], names)).toBe('No files');
  });

  it('this item: files and history before and after, with what changes marked', () => {
    const rows = factsRows(split.items[0]!, names);
    expect(rows.map((r) => [r.label, r.before, r.after, r.changed])).toEqual([
      ['Title', 'Harbor Light', 'Harbor Light', false],
      ['Year', '2001', '2001', false],
      ['IDs', 'TMDB 900101', 'TMDB 900101', false],
      ['Files', 'Harbor Light.mkv, Harbor Night.mkv', 'Harbor Light.mkv', true],
      ['Watch history', '2 profiles have watch history', '2 profiles have watch history', false],
      ['Locked against scans', 'Nothing', 'Nothing', false],
    ]);
    expect(itemHeading(split.items[0]!, true)).toBe('Harbor Light (2001): this film, changed');
  });

  it('a new item has no before; one that goes has no after', () => {
    const rows = factsRows(split.items[1]!, names);
    expect(rows[0]).toEqual({ label: 'Title', before: 'Doesn’t exist yet', after: 'Harbor Night', changed: true });
    expect(rows[4]!.after).toBe('No watch history');
    expect(rows[5]!.after).toBe('title, year');
    expect(itemHeading(split.items[1]!, false)).toBe('Harbor Night (2003): a new film');
    const removed = { ...split.items[0]!, outcome: 'removed' as const, after: null };
    expect(factsRows(removed, names)[0]!.after).toBe('Goes');
    expect(itemHeading(removed, true)).toBe('Harbor Light (2001): goes, as it has no files left');
  });

  it('says which files move, and where', () => {
    expect(movedLine(split.moved_files[0]!, names, split)).toBe('Harbor Night.mkv moves from Harbor Light (2001) to the new film, Harbor Night (2003).');
    const move: FixMatchResult = {
      ...split,
      items: [split.items[0]!, { ...split.items[0]!, id: 'itm_2', before: { ...split.items[0]!.before!, title: 'Harbor Night', year: 2003 } }],
      moved_files: [{ ...split.moved_files[0]!, to_item_id: 'itm_2' }],
    };
    expect(movedLine(move.moved_files[0]!, names, move)).toBe('Harbor Night.mkv moves from Harbor Light (2001) to Harbor Night (2003).');
    expect(appliedLine({ ...move, applied: true }, names)).toBe('Done. 1 file changed item: Harbor Night.mkv. The server is reading the files again, so titles may still change.');
    expect(appliedLine({ ...move, applied: true, moved_files: [], read_again: false }, names)).toBe('Saved. The title, year and IDs you set are locked.');
  });

  it('words for history, IDs, locks and candidates', () => {
    expect(historyWords(0)).toBe('No watch history');
    expect(historyWords(1)).toBe('1 profile has watch history');
    expect(idWords([])).toBe('None');
    expect(idWords([{ provider: 'imdb', value: 'tt1', is_locked: true }], true)).toBe('IMDb tt1 (locked)');
    expect(locksWords({ locked_fields: ['title'], external_ids: [{ provider: 'tmdb', value: '1', is_locked: true }] })).toBe('title, IDs');
    const candidate = { item: { ...split.items[0]!.before!, id: 'itm_2', kind: 'movie' } as never, reasons: ['same_id', 'same_year'] as never, title_score_pct: 0, file_count: 1 };
    expect(candidateNote(candidate)).toBe('Film · 1 file · Listed because: same ID, same year');
    expect(searchedLine({ searched: { title: 'Harbor', year: 2001, external_ids: [] }, candidates: [] })).toBe('Looked for “Harbor”, 2001: nothing found in this library.');
    expect(searchedLine({ searched: { external_ids: [{ provider: 'tmdb', value: '9', is_locked: false }] }, candidates: [candidate, candidate] })).toBe('Looked for TMDB 9: 2 matches found.');
  });
});

describe('fix-match.css', () => {
  const here = path.dirname(fileURLToPath(import.meta.url));
  const css = fs.readFileSync(path.join(here, 'fix-match.css'), 'utf8');
  const tokens = fs.readFileSync(createRequire(import.meta.url).resolve('@web/tokens/tokens.css'), 'utf8');

  it('uses tokens only, each of which exists', () => {
    const used = [...css.matchAll(/var\((--[\w-]+)\)/g)].map((m) => m[1]!);
    expect(used.length).toBeGreaterThan(5);
    for (const name of used) expect(tokens, name).toContain(`${name}:`);
    expect(css).not.toMatch(/#[0-9a-f]{3,8}\b|rgba?\(|hsla?\(|\b\d+m?s\b/i);
    // A zero needs no token.
    for (const line of css.split('\n').filter((l) => /^\s*(font|color|background|letter-spacing|padding|border-radius|gap)\b/.test(l) && !/:\s*0;/.test(l))) {
      expect(line).toContain('var(--');
    }
  });
});
