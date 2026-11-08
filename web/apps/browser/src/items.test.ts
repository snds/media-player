import { describe, expect, it } from 'vitest';
import { clip, item, rails, results } from './fake-server';
import {
  cardLabel,
  cleanQuery,
  columnsOf,
  defaultVersion,
  factsLine,
  filterItems,
  gridMove,
  groupLabel,
  hasMixedKinds,
  itemName,
  jumpIndex,
  jumpLetters,
  languageName,
  letterOf,
  loadingLine,
  railsOf,
  resultGroups,
  runtime,
  sortItems,
  timeLeft,
  versionFacts,
} from './items';

describe('names and facts', () => {
  it('names a film by its title, a season by its number, and an episode by its number and title', () => {
    expect(itemName(item())).toBe('Clip film');
    expect(itemName(item({ kind: 'season', title: '', season_number: 2 }))).toBe('Season 2');
    expect(itemName(item({ kind: 'season', title: 'Season 2', season_number: 2 }))).toBe('Season 2');
    expect(itemName(item({ kind: 'season', title: 'The Winter', season_number: 2 }))).toBe('The Winter');
    expect(itemName(item({ kind: 'episode', title: 'The Gate', season_number: 1, episode_number: 2 }))).toBe('S1 E2 · The Gate');
    expect(itemName(item({ kind: 'episode', title: 'The Gate' }))).toBe('The Gate');
  });

  it('tells a screen reader the title, kind, year and place in the row', () => {
    expect(cardLabel(item(), 0, 12)).toBe('Clip film, film, 2001, 1 of 12');
    expect(cardLabel(item({ kind: 'episode', title: 'The Gate', season_number: 1, episode_number: 2, year: null }), 3, 4, '38 min left')).toBe(
      'The Gate, Season 1 Episode 2, 38 min left, 4 of 4',
    );
  });

  it('says "so far" while a long library is still arriving, and how many have come', () => {
    expect(cardLabel(item(), 4, 200, undefined, true)).toBe('Clip film, film, 2001, 5 of 200 so far');
    expect(loadingLine(1200)).toBe('Loading the library: 1,200 titles so far.');
    expect(loadingLine(1)).toBe('Loading the library: 1 title so far.');
  });

  it('says the time left in words, and nothing when the length is unknown', () => {
    expect(timeLeft({ position_secs: 600, duration_ms: 48 * 60_000 })).toBe('38 min left');
    expect(timeLeft({ position_secs: 0, duration_ms: 112 * 60_000 })).toBe('1 h 52 min left');
    expect(timeLeft({ position_secs: 590, duration_ms: 600_000 })).toBe('Less than a minute left');
    expect(timeLeft({ position_secs: 60 })).toBeUndefined();
  });

  it('writes the facts line as year · rating · running time, leaving out what is unknown', () => {
    expect(factsLine(item(), 112 * 60_000)).toBe('2001 · US:G · 1 h 52 min');
    expect(factsLine(item({ year: null, content_rating: null }))).toBe('');
    expect(runtime(20_000)).toBe('Under a minute');
    expect(runtime(null)).toBeUndefined();
  });
});

describe('home rails (WEB-032)', () => {
  it('keeps the core order and leaves out empty rails', () => {
    const r = railsOf(rails({ recently_added: [item()], continue_watching: [{ item: item({ id: 'b' }), position_secs: 60, duration_ms: 3_600_000 }] }));
    expect(r.map((x) => x.title)).toEqual(['Continue watching', 'Recently added']);
    expect(r[0]!.cards[0]!.extra).toBe('59 min left');
    expect(railsOf(rails())).toEqual([]);
  });
});

describe('search (GP-5)', () => {
  it('groups films, shows and episodes in that order, leaving out empty groups, and counts them', () => {
    const groups = resultGroups(results([item()], [], [item({ id: 'e', kind: 'episode' }), item({ id: 'f', kind: 'episode' })]));
    expect(groups.map(groupLabel)).toEqual(['Films, 1 result', 'Episodes, 2 results']);
  });

  it('sends only a search with a letter or digit in it, trimmed to the server limit', () => {
    expect(cleanQuery('  quiet hil ')).toBe('quiet hil');
    expect(cleanQuery(' ?! ')).toBeUndefined();
    expect(cleanQuery('')).toBeUndefined();
    expect(cleanQuery('x'.repeat(300))).toHaveLength(200);
    expect(cleanQuery('été')).toBe('été');
  });
});

describe('library grid (WEB-033)', () => {
  const a = item({ id: 'a', title: 'The Apple', sort_title: 'apple', year: 1990, created_at: '2026-01-01T00:00:00Z' });
  const b = item({ id: 'b', title: 'Bridge', sort_title: 'bridge', year: null, created_at: '2026-03-01T00:00:00Z' });
  const c = item({ id: 'c', title: '12 Rooms', sort_title: '12 rooms', year: 2020, created_at: '2026-02-01T00:00:00Z', kind: 'show' });
  const e = item({ id: 'e', title: 'Éclair', sort_title: 'éclair', year: 1990, created_at: '2026-01-01T00:00:00Z' });

  it('sorts by sort title, by year newest first with unknown years last, and by date added newest first', () => {
    expect(sortItems([b, e, a, c], 'title').map((i) => i.id)).toEqual(['c', 'a', 'b', 'e']);
    expect(sortItems([b, e, a, c], 'year').map((i) => i.id)).toEqual(['c', 'a', 'e', 'b']);
    expect(sortItems([a, b, c], 'added').map((i) => i.id)).toEqual(['b', 'c', 'a']);
  });

  it('filters by kind, and offers the filter only when both kinds are there', () => {
    expect(filterItems([a, c], 'show').map((i) => i.id)).toEqual(['c']);
    expect(filterItems([a, c], 'all')).toHaveLength(2);
    expect(hasMixedKinds([a, c])).toBe(true);
    expect(hasMixedKinds([a, b])).toBe(false);
  });

  it('files titles under their first letter, accents folded, and digits under #', () => {
    expect(letterOf(a)).toBe('A');
    expect(letterOf(e)).toBe('E');
    expect(letterOf(c)).toBe('#');
    expect(jumpLetters([b, e, a, c])).toEqual(['#', 'A', 'B', 'E']);
  });

  it('jumps to the first item under a letter, or the next letter after it', () => {
    const sorted = sortItems([b, e, a, c], 'title');
    expect(jumpIndex(sorted, 'B')).toBe(2);
    expect(jumpIndex(sorted, 'C')).toBe(3);
    expect(jumpIndex(sorted, '#')).toBe(0);
    expect(jumpIndex(sorted, 'Z')).toBeUndefined();
  });
});

describe('keyboard and TV remote', () => {
  it('counts the columns from the cards laid out on the first row', () => {
    expect(columnsOf([0, 0, 0, 120, 120])).toBe(3);
    expect(columnsOf([0, 0, 0])).toBe(3);
    expect(columnsOf([])).toBe(1);
  });

  it('moves along a row, a row at a time up and down, and stops at the edges', () => {
    // Three across, seven cards: 0 1 2 / 3 4 5 / 6
    expect(gridMove('ArrowRight', 1, 7, 3)).toBe(2);
    expect(gridMove('ArrowRight', 2, 7, 3)).toBe(2);
    expect(gridMove('ArrowLeft', 3, 7, 3)).toBe(3);
    expect(gridMove('ArrowDown', 1, 7, 3)).toBe(4);
    expect(gridMove('ArrowDown', 4, 7, 3)).toBe(4);
    expect(gridMove('ArrowDown', 3, 7, 3)).toBe(6);
    expect(gridMove('ArrowUp', 1, 7, 3)).toBe(1);
    expect(gridMove('ArrowRight', 6, 7, 3)).toBe(6);
    expect(gridMove('Home', 5, 7, 3)).toBe(0);
    expect(gridMove('End', 0, 7, 3)).toBe(6);
    expect(gridMove('Enter', 0, 7, 3)).toBeUndefined();
    expect(gridMove('ArrowRight', 0, 0, 3)).toBeUndefined();
  });

  it('moves a screenful with Page Up and Page Down in the same column, stopping at the first and last rows', () => {
    // Four across, 30 cards (rows 0 to 7, the last holding 28 and 29), two rows to a screen.
    expect(gridMove('PageDown', 1, 30, 4, 2)).toBe(9);
    expect(gridMove('PageDown', 21, 30, 4, 2)).toBe(29);
    // From column 2 near the end, the last row has no column 2: the row above it.
    expect(gridMove('PageDown', 22, 30, 4, 2)).toBe(26);
    expect(gridMove('PageDown', 29, 30, 4, 2)).toBe(29);
    expect(gridMove('PageUp', 13, 30, 4, 2)).toBe(5);
    expect(gridMove('PageUp', 6, 30, 4, 2)).toBe(2);
    expect(gridMove('PageUp', 2, 30, 4, 2)).toBe(2);
    // A list that doesn't know its screen leaves the keys to the browser.
    expect(gridMove('PageDown', 1, 30, 4)).toBeUndefined();
    expect(gridMove('PageUp', 13, 30, 4)).toBeUndefined();
  });
});

describe('versions and languages (WEB-034)', () => {
  const small = { ...clip, id: 's' };
  const large = { ...clip, id: 'l', streams: [{ ...clip.streams[0]!, width: 1920, height: 1080 }] };
  const longer = { ...clip, id: 'g', duration_ms: 9000 };

  it('starts with the largest picture, then the longest, never one that is missing or unreadable', () => {
    expect(defaultVersion([small, large])?.id).toBe('l');
    expect(defaultVersion([small, longer])?.id).toBe('g');
    expect(defaultVersion([small, { ...large, is_missing: true }])?.id).toBe('s');
    expect(defaultVersion([small, { ...large, probe_status: 'failed' }])?.id).toBe('s');
    expect(defaultVersion([{ ...small, probe_status: 'failed' }])).toBeUndefined();
    expect(defaultVersion([])).toBeUndefined();
  });

  it('names languages in words, and keeps a tag it cannot name', () => {
    expect(languageName('eng')).toBe('English');
    expect(languageName('fr')).toBe('French');
    expect(languageName('und')).toBe('Unknown language');
    expect(languageName(null)).toBe('Unknown language');
    expect(languageName('qaa')).toBe('qaa');
  });

  it("describes a version's picture, sound and subtitles", () => {
    const facts = versionFacts(
      {
        ...clip,
        edition: 'Extended',
        streams: [
          ...clip.streams,
          { stream_index: 2, kind: 'audio', codec: 'ac3', channels: 6, language: 'ger', is_default: false, is_forced: false, title: 'Commentary' },
          { stream_index: 3, kind: 'subtitle', codec: 'subrip', language: 'spa', is_default: false, is_forced: false },
        ],
      },
      0,
    );
    expect(facts).toEqual({
      name: 'Extended',
      picture: 'h264, 320 × 180',
      sound: ['Unknown language, aac, stereo', 'German, ac3, 5.1, Commentary'],
      subtitles: ['Spanish'],
      length: 'Under a minute',
    });
    expect(versionFacts({ ...clip, streams: [] }, 1)).toMatchObject({ name: 'Version 2', picture: 'No picture', sound: ['No sound'] });
  });
});
