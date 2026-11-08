import { describe, expect, it } from 'vitest';
import { ApiProblem, type components } from '@web/api';
import { item, results } from './fake-server';
import {
  cleanQuery,
  countWords,
  EMPTY_VIEW,
  groupLabel,
  isSearchShortcut,
  moveHighlight,
  needsShowAll,
  optionLabel,
  problemWords,
  SEARCH_PAUSE_MS,
  SearchRunner,
  searchGroups,
  showAllLabel,
  summary,
  takesTyping,
  type SearchKind,
  type SearchView,
} from './search';

type SearchResults = components['schemas']['SearchResults'];
type SearchGroup = components['schemas']['SearchGroup'];

const films = (n: number, prefix = 'f') => Array.from({ length: n }, (_, i) => item({ id: `${prefix}${i}`, title: `Film ${i}` }));

describe('the query (WEB-035)', () => {
  it('sends only a search with a letter or digit in it, trimmed to the server limit', () => {
    expect(cleanQuery('  quiet hil ')).toBe('quiet hil');
    expect(cleanQuery(' ?! ')).toBeUndefined();
    expect(cleanQuery('')).toBeUndefined();
    expect(cleanQuery('x'.repeat(300))).toHaveLength(200);
    expect(cleanQuery('été')).toBe('été');
  });
});

describe('grouping', () => {
  it('keeps Films, Shows, Episodes in that order, leaves out empty groups, and notes which have more', () => {
    const answer = results([item()], [], [item({ id: 'e', kind: 'episode' }), item({ id: 'f', kind: 'episode' })]);
    answer.movies.next_cursor = 'next';
    const groups = searchGroups(answer);
    expect(groups.map((g) => [g.key, g.kind, g.items.length, g.cursor])).toEqual([
      ['movies', 'movie', 1, 'next'],
      ['episodes', 'episode', 2, undefined],
    ]);
  });

  it('shows a group a newer server sends that this app does not know yet, after the known ones, without paging it', () => {
    const answer = { ...results([item()]), music_videos: { items: [item({ id: 'm' })], next_cursor: 'x' } } as unknown as SearchResults;
    const groups = searchGroups(answer);
    expect(groups.map((g) => g.title)).toEqual(['Films', 'Music videos']);
    expect(groups[1]!.kind).toBeUndefined();
    expect(countWords(groups[1]!)).toBe('1 result');
  });
});

describe('wording', () => {
  const [one] = searchGroups(results([item()]));
  const [many] = searchGroups(results(films(12)));
  const more = searchGroups({ ...results(films(50)), movies: { items: films(50), next_cursor: 'c' } })[0]!;

  it('counts each group, and says "more than" while the server has more', () => {
    expect(groupLabel(one!)).toBe('Films, 1 result');
    expect(groupLabel(many!)).toBe('Films, 12 results');
    expect(groupLabel(more)).toBe('Films, more than 50 results');
  });

  it('offers Show all only for a group longer than its preview, with the count when it is known', () => {
    expect(needsShowAll(one!)).toBe(false);
    expect(needsShowAll(many!)).toBe(true);
    expect(showAllLabel(many!)).toBe('Show all 12 films');
    expect(showAllLabel(more)).toBe('Show all films');
  });

  it('sums up what landed, or says nothing matched in GP-5 words', () => {
    expect(summary('clip', searchGroups(results([item()], [item({ id: 's', kind: 'show' })])))).toBe('Films, 1 result. Shows, 1 result.');
    expect(summary('xyz', [])).toBe('Nothing called "xyz" in your library.');
  });

  it('names a result with what it is and its year', () => {
    expect(optionLabel(item())).toBe('Clip film, film, 2001');
    expect(optionLabel(item({ kind: 'episode', title: 'Low Tide', season_number: 1, episode_number: 2 }))).toBe('S1 E2 · Low Tide, episode');
  });

  it('says offline, unreachable, slow down and other failures in plain words', () => {
    expect(problemWords(new TypeError('Failed to fetch'), false)).toBe("You're offline. Search works again when you're back online.");
    expect(problemWords(new TypeError('Failed to fetch'), true)).toBe("Can't reach the server. Check the connection, then try again.");
    expect(problemWords(new ApiProblem(429, undefined), true)).toBe('Too many searches at once. Wait a moment, then try again.');
    expect(problemWords(new ApiProblem(500, undefined), true)).toBe("Search didn't work: The server answered 500. Try again.");
    expect(problemWords('odd', true)).toBe("Search didn't work. Try again.");
  });
});

describe('keyboard', () => {
  const el = (html: string) => {
    const host = document.createElement('div');
    host.innerHTML = html;
    return host.firstElementChild!;
  };
  const key = (target: EventTarget | null, over: Partial<KeyboardEvent> = {}) =>
    ({ key: '/', ctrlKey: false, metaKey: false, altKey: false, defaultPrevented: false, target, ...over }) as KeyboardEvent;

  it('"/" moves to search from the page, but types a slash in a text field', () => {
    expect(isSearchShortcut(key(document.body))).toBe(true);
    expect(isSearchShortcut(key(el('<button>Play</button>')))).toBe(true);
    expect(isSearchShortcut(key(el('<input type="checkbox">')))).toBe(true);
    expect(isSearchShortcut(key(el('<input>')))).toBe(false);
    expect(isSearchShortcut(key(el('<input type="password">')))).toBe(false);
    expect(isSearchShortcut(key(el('<textarea></textarea>')))).toBe(false);
    expect(isSearchShortcut(key(el('<select></select>')))).toBe(false);
    expect(isSearchShortcut(key(document.body, { ctrlKey: true }))).toBe(false);
    expect(isSearchShortcut(key(document.body, { key: '?' }))).toBe(false);
    expect(isSearchShortcut(key(document.body, { defaultPrevented: true }))).toBe(false);
  });

  it('a contenteditable takes typing', () => {
    const div = el('<div contenteditable="true"></div>') as HTMLElement;
    Object.defineProperty(div, 'isContentEditable', { value: true });
    expect(takesTyping(div)).toBe(true);
  });

  it('Down and Up move the highlight from the field and stop at the ends', () => {
    expect(moveHighlight('ArrowDown', -1, 3)).toBe(0);
    expect(moveHighlight('ArrowDown', 2, 3)).toBe(2);
    expect(moveHighlight('ArrowUp', -1, 3)).toBe(2);
    expect(moveHighlight('ArrowUp', 0, 3)).toBe(0);
    expect(moveHighlight('Home', 1, 3)).toBeUndefined();
    expect(moveHighlight('ArrowDown', -1, 0)).toBeUndefined();
  });
});

/** A runner on a clock the test moves, with every request held until the test answers it. */
function harness(online = true) {
  let clock = 1_000;
  const timers: { at: number; fn: () => void; live: boolean }[] = [];
  const asked: { q: string; signal: AbortSignal; resolve: (r: SearchResults) => void; reject: (e: unknown) => void }[] = [];
  const pages: { q: string; kind: SearchKind; cursor: string; resolve: (g: SearchGroup) => void }[] = [];
  const views: SearchView[] = [];
  const runner = new SearchRunner({
    // Like a server that ignores the abort: the answer still arrives, and the runner must drop it.
    search: (q, signal) => new Promise((resolve, reject) => asked.push({ q, signal, resolve, reject })),
    more: (q, kind, cursor) => new Promise((resolve) => pages.push({ q, kind, cursor, resolve })),
    onView: (v) => views.push(v),
    online: () => online,
    now: () => clock,
    setTimer: (fn, ms) => {
      const t = { at: clock + ms, fn, live: true };
      timers.push(t);
      return () => void (t.live = false);
    },
  });
  const tick = (ms: number) => {
    clock += ms;
    for (const t of timers) {
      if (t.live && t.at <= clock) {
        t.live = false;
        t.fn();
      }
    }
  };
  const settle = () => new Promise((resolve) => setTimeout(resolve, 0));
  return { runner, asked, pages, views, tick, settle, view: () => runner.current };
}

describe('SearchRunner: pause, cancel and order', () => {
  it('searches the first letter at once, then waits for typing to pause', () => {
    const h = harness();
    h.runner.input('q');
    expect(h.asked.map((a) => a.q)).toEqual(['q']);
    h.tick(40);
    h.runner.input('qu');
    h.tick(40);
    h.runner.input('qui');
    h.tick(SEARCH_PAUSE_MS - 1);
    expect(h.asked.map((a) => a.q)).toEqual(['q']);
    h.tick(1);
    expect(h.asked.map((a) => a.q)).toEqual(['q', 'qui']);
    // After a pause, the next letter goes at once again.
    h.tick(500);
    h.runner.input('quie');
    expect(h.asked.map((a) => a.q)).toEqual(['q', 'qui', 'quie']);
  });

  it('Enter searches now, without waiting', () => {
    const h = harness();
    h.runner.input('q');
    h.runner.input('quiet');
    h.runner.submit('quiet');
    expect(h.asked.map((a) => a.q)).toEqual(['q', 'quiet']);
    h.tick(1_000);
    expect(h.asked.map((a) => a.q)).toEqual(['q', 'quiet']);
  });

  it('aborts the search before when a new one starts', () => {
    const h = harness();
    h.runner.submit('quiet');
    h.runner.submit('quiet hill');
    expect(h.asked[0]!.signal.aborted).toBe(true);
    expect(h.asked[1]!.signal.aborted).toBe(false);
  });

  it("never shows an older search's answer, even one that arrives after the newer one", async () => {
    const h = harness();
    h.runner.submit('old');
    h.runner.submit('new');
    h.asked[1]!.resolve(results([item({ id: 'new' })]));
    await h.settle();
    h.asked[0]!.resolve(results([item({ id: 'old' })]));
    await h.settle();
    expect(h.view().query).toBe('new');
    expect(h.view().groups![0]!.items.map((i) => i.id)).toEqual(['new']);
    expect(h.views.some((v) => v.groups?.[0]?.items[0]?.id === 'old')).toBe(false);
  });

  it('keeps the results on screen while the next search is on its way', async () => {
    const h = harness();
    h.runner.submit('quiet');
    h.asked[0]!.resolve(results([item({ id: 'a' })]));
    await h.settle();
    h.runner.submit('quiet h');
    expect(h.view().pending).toBe('quiet h');
    expect(h.view().query).toBe('quiet');
    expect(h.view().groups![0]!.items[0]!.id).toBe('a');
    h.asked[1]!.resolve(results());
    await h.settle();
    expect(h.view()).toMatchObject({ query: 'quiet h', groups: [], pending: undefined });
  });

  it('clearing stops what is on its way and empties the view', async () => {
    const h = harness();
    h.runner.submit('quiet');
    h.runner.input('');
    expect(h.asked[0]!.signal.aborted).toBe(true);
    expect(h.view()).toEqual(EMPTY_VIEW);
    h.asked[0]!.resolve(results([item()]));
    await h.settle();
    expect(h.view()).toEqual(EMPTY_VIEW);
  });

  it('a timer for a search the field has gone back to is dropped', () => {
    const h = harness();
    h.runner.input('quiet');
    h.tick(10);
    h.runner.input('quiet h');
    h.runner.input('quiet');
    h.tick(1_000);
    expect(h.asked.map((a) => a.q)).toEqual(['quiet']);
  });

  it('says why a search failed, and nothing older stays on screen', async () => {
    const h = harness();
    h.runner.submit('a');
    h.asked[0]!.resolve(results([item()]));
    await h.settle();
    h.runner.submit('b');
    h.asked[1]!.reject(new ApiProblem(429, undefined));
    await h.settle();
    expect(h.view()).toMatchObject({ groups: undefined, problem: 'Too many searches at once. Wait a moment, then try again.' });
  });

  it('offline, it asks nothing and says so', () => {
    const h = harness(false);
    h.runner.submit('quiet');
    expect(h.asked).toHaveLength(0);
    expect(h.view().problem).toBe("You're offline. Search works again when you're back online.");
  });

  it('measures from the typing that asked to the results', async () => {
    const h = harness();
    h.runner.input('q');
    h.tick(30);
    h.asked[0]!.resolve(results([item()]));
    await h.settle();
    expect(h.view().tookMs).toBe(30);
  });

  it('Show all fetches the rest of one group page by page, and a new search stops it', async () => {
    const h = harness();
    h.runner.submit('film');
    h.asked[0]!.resolve({ ...results(films(50), [item({ id: 's', kind: 'show' })]), movies: { items: films(50), next_cursor: 'c1' } });
    await h.settle();
    h.runner.expand('movies');
    expect(h.view()).toMatchObject({ expanded: 'movies', loadingMore: true });
    expect(h.pages.map((p) => [p.q, p.kind, p.cursor])).toEqual([['film', 'movie', 'c1']]);
    h.pages[0]!.resolve({ items: films(200, 'g'), next_cursor: 'c2' });
    await h.settle();
    expect(h.view().groups![0]!.items).toHaveLength(250);
    expect(h.pages.map((p) => p.cursor)).toEqual(['c1', 'c2']);
    h.pages[1]!.resolve({ items: films(10, 'h') });
    await h.settle();
    expect(h.view()).toMatchObject({ expanded: 'movies', loadingMore: false });
    expect(h.view().groups![0]!.items).toHaveLength(260);
    expect(h.view().groups![0]!.cursor).toBeUndefined();

    // A new search: the full group belongs to the old one.
    h.runner.submit('films');
    expect(h.view().expanded).toBeUndefined();
  });

  it('pages for an old search are dropped once a new one starts', async () => {
    const h = harness();
    h.runner.submit('film');
    h.asked[0]!.resolve({ ...results(films(50)), movies: { items: films(50), next_cursor: 'c1' } });
    await h.settle();
    h.runner.expand('movies');
    h.runner.submit('other');
    h.pages[0]!.resolve({ items: films(5, 'late') });
    await h.settle();
    expect(h.views.some((v) => v.groups?.[0]?.items.some((i) => i.id.startsWith('late')))).toBe(false);
  });
});
