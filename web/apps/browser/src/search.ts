// Search (WEB-035, GP-5, J14): the rules behind the search field in the account bar, kept apart from the
// screen so they test without a DOM. The server does the searching (SRV-046): it groups results by kind,
// forgives one typo per word, matches the start of the last word, and leaves out whatever the profile may
// not see. Nothing here filters results: the server's word on what this profile may see is the only one.
import { ApiProblem, type components } from '@web/api';
import { itemName, type Item } from './items';

type SearchResults = components['schemas']['SearchResults'];
type SearchGroup = components['schemas']['SearchGroup'];

/** A kind the server can page through on its own (`kind` on the search route). */
export type SearchKind = 'movie' | 'show' | 'episode';

/**
 * How long typing must pause before a search goes out. The first letter after a pause goes at once,
 * so results start to come while typing; the letters after it wait for the pause.
 */
export const SEARCH_PAUSE_MS = 120;
/** Results per group asked for at first. A group with more says "more than 50". */
export const FIRST_PAGE = 50;
/** Results per group in the grouped list, before "Show all". */
export const PREVIEW = 5;
/** Results per page when a group is shown in full. */
export const MORE_PAGE = 200;
/** The most the server gives for one kind, however many pages are asked for (SRV-046). */
export const MOST_PER_KIND = 500;
/** The longest search the server takes. Letters and digits count; the rest only separates words. */
export const MAX_QUERY = 200;

/** What the field says before anything is typed. The server searches titles, original titles and years. */
export const EMPTY_HINT = 'Type a title or a year.';

/** A search worth sending: trimmed, cut to the server's limit, and with at least one letter or digit. */
export function cleanQuery(raw: string): string | undefined {
  const q = raw.trim().slice(0, MAX_QUERY);
  return /[\p{L}\p{N}]/u.test(q) ? q : undefined;
}

// ---- Groups --------------------------------------------------------------------------------------------

export interface ResultGroup {
  /** The group's name in the server's answer, such as `movies`. */
  key: string;
  /** The kind to page through it with; undefined for a group this app doesn't know yet, which can't page. */
  kind: SearchKind | undefined;
  title: string;
  /** What one result is called, and more than one: "film", "films". */
  one: string;
  many: string;
  items: Item[];
  /** The server's cursor for the next page, while it has more. */
  cursor: string | undefined;
}

interface Known {
  key: string;
  kind: SearchKind;
  title: string;
  one: string;
  many: string;
}

/** The groups this app knows, in GP-5's order. */
const KNOWN: readonly Known[] = [
  { key: 'movies', kind: 'movie', title: 'Films', one: 'film', many: 'films' },
  { key: 'shows', kind: 'show', title: 'Shows', one: 'show', many: 'shows' },
  { key: 'episodes', kind: 'episode', title: 'Episodes', one: 'episode', many: 'episodes' },
];

const isGroup = (value: unknown): value is SearchGroup =>
  !!value && typeof value === 'object' && Array.isArray((value as { items?: unknown }).items);

/**
 * The answer's groups: Films, Shows and Episodes in that order, then any group a newer server sends
 * that this app doesn't know yet, named after its key. Empty groups are left out.
 */
export function searchGroups(results: SearchResults): ResultGroup[] {
  const all = results as unknown as Record<string, unknown>;
  const known = new Set(KNOWN.map((k) => k.key));
  const groups: ResultGroup[] = [];
  for (const k of KNOWN) {
    const g = all[k.key];
    if (isGroup(g)) groups.push({ ...k, items: g.items, cursor: g.next_cursor ?? undefined });
  }
  for (const [key, g] of Object.entries(all)) {
    if (known.has(key) || !isGroup(g)) continue;
    const word = key.replace(/[_-]+/g, ' ').trim().toLowerCase();
    groups.push({ key, kind: undefined, title: word.charAt(0).toUpperCase() + word.slice(1), one: 'result', many: 'results', items: g.items, cursor: undefined });
  }
  return groups.filter((g) => g.items.length > 0);
}

/** Whether the server has more of a group than the app holds. */
export const hasMore = (group: ResultGroup) => group.cursor !== undefined && group.kind !== undefined;

/** The count, in words: "12 results", "1 result", or "more than 50 results" while the server has more. */
export function countWords(group: ResultGroup): string {
  const n = group.items.length;
  if (hasMore(group)) return `more than ${n.toLocaleString('en')} results`;
  return `${n.toLocaleString('en')} ${n === 1 ? 'result' : 'results'}`;
}

/** "Films, 3 results" (GP-5: results announce group and count). */
export function groupLabel(group: ResultGroup): string {
  return `${group.title}, ${countWords(group)}`;
}

/** The option that opens a group in full: "Show all 12 films", or "Show all films" when the count isn't known. */
export function showAllLabel(group: ResultGroup): string {
  return hasMore(group) ? `Show all ${group.many}` : `Show all ${group.items.length.toLocaleString('en')} ${group.many}`;
}

/** Whether a group has more than the grouped list shows, so it gets a "Show all". */
export const needsShowAll = (group: ResultGroup) => group.items.length > PREVIEW || hasMore(group);

/** What a screen reader hears when results land: each group and its count, or GP-5's "nothing called". */
export function summary(query: string, groups: readonly ResultGroup[]): string {
  if (groups.length === 0) return `Nothing called "${query}" in your library.`;
  return `${groups.map(groupLabel).join('. ')}.`;
}

/**
 * A failed search in plain words. Offline is said as such; so is a server that can't be reached, and one
 * asking for a pause. Anything else gives the server's title, never its detail, which is for admins.
 */
export function problemWords(error: unknown, online: boolean): string {
  if (!online) return "You're offline. Search works again when you're back online.";
  if (error instanceof ApiProblem) {
    if (error.status === 429) return 'Too many searches at once. Wait a moment, then try again.';
    return `Search didn't work: ${error.message.replace(/\.$/, '')}. Try again.`;
  }
  // fetch rejects with a TypeError when the server can't be reached at all.
  if (error instanceof TypeError) return "Can't reach the server. Check the connection, then try again.";
  return "Search didn't work. Try again.";
}

const KIND_WORD: Record<Item['kind'], string> = { movie: 'film', show: 'show', season: 'season', episode: 'episode' };

/** What a screen reader hears for one result: its name, what it is, and a film's or show's year. */
export function optionLabel(item: Item): string {
  const year = item.year != null && item.kind !== 'episode' && item.kind !== 'season' ? String(item.year) : '';
  return [itemName(item), KIND_WORD[item.kind] ?? '', year].filter(Boolean).join(', ');
}

// ---- Keyboard ------------------------------------------------------------------------------------------

/**
 * Whether a key press lands in something that takes typing, so "/" types a slash there instead of
 * moving to search: a text field, a text area, a list box, or anything editable.
 */
export function takesTyping(target: EventTarget | null): boolean {
  if (!target || typeof (target as Element).tagName !== 'string') return false;
  const el = target as HTMLElement;
  if (el.isContentEditable) return true;
  const tag = el.tagName.toLowerCase();
  if (tag === 'textarea' || tag === 'select') return true;
  if (tag !== 'input') return false;
  const type = ((el as HTMLInputElement).type || 'text').toLowerCase();
  return !['button', 'checkbox', 'radio', 'submit', 'reset', 'range', 'color', 'file', 'image'].includes(type);
}

/** Whether a key press is the "/" that moves to search (J14: "/" focuses search on desktops). */
export function isSearchShortcut(event: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'altKey' | 'target' | 'defaultPrevented'>): boolean {
  return event.key === '/' && !event.ctrlKey && !event.metaKey && !event.altKey && !event.defaultPrevented && !takesTyping(event.target);
}

/**
 * Where Up and Down move the highlight among `count` options, from the field (-1). Down from the field
 * goes to the first; Up from the field to the last. They stop at the ends, as on a TV. Home and End stay
 * with the field, where they move the caret.
 */
export function moveHighlight(key: string, index: number, count: number): number | undefined {
  if (count === 0) return undefined;
  if (key === 'ArrowDown') return index < 0 ? 0 : Math.min(count - 1, index + 1);
  if (key === 'ArrowUp') return index < 0 ? count - 1 : Math.max(0, index - 1);
  return undefined;
}

// ---- Runner: pause, cancel, and never an older answer ---------------------------------------------------

/** What the screen shows. */
export interface SearchView {
  /** The search the results on screen answer. */
  query: string | undefined;
  /** The results on screen. They stay while the next search is on its way. */
  groups: ResultGroup[] | undefined;
  /** A search on its way, newer than what's on screen. */
  pending: string | undefined;
  /** The latest search failed: why, in plain words. Nothing older is on screen then. */
  problem: string | undefined;
  /** A group shown in full ("Show all"), by key. */
  expanded: string | undefined;
  /** The expanded group's later pages are still arriving. */
  loadingMore: boolean;
  /** For the latest results: milliseconds from the typing that asked for them to their arrival. */
  tookMs: number | undefined;
}

export const EMPTY_VIEW: SearchView = {
  query: undefined,
  groups: undefined,
  pending: undefined,
  problem: undefined,
  expanded: undefined,
  loadingMore: false,
  tookMs: undefined,
};

export interface RunnerDeps {
  /** The first page of every group. `signal` aborts it. */
  search(q: string, signal: AbortSignal): Promise<SearchResults>;
  /** The next page of one group. */
  more(q: string, kind: SearchKind, cursor: string, signal: AbortSignal): Promise<SearchGroup>;
  /** Called with each new view. */
  onView(view: SearchView): void;
  /** Whether the browser thinks it's online. Defaults to yes. */
  online?: () => boolean;
  now?: () => number;
  setTimer?: (fn: () => void, ms: number) => () => void;
}

const aborted = (error: unknown) => error instanceof DOMException && error.name === 'AbortError';

/**
 * Runs searches as the field changes. The first change after a pause searches at once; changes after it
 * wait until typing pauses for SEARCH_PAUSE_MS. Each new search aborts the one before (AbortController),
 * and an answer to anything but the latest search is dropped, even one that arrives after a newer one.
 * The results on screen stay until the next arrive, so the list doesn't flash empty while typing.
 */
export class SearchRunner {
  private readonly deps: RunnerDeps;
  private readonly now: () => number;
  private readonly setTimer: (fn: () => void, ms: number) => () => void;
  private view: SearchView = EMPTY_VIEW;
  private controller: AbortController | undefined;
  private cancelTimer: (() => void) | undefined;
  /** When the field last changed; -Infinity before the first change. */
  private lastChange = -Infinity;
  /** When the change that the coming search answers was made. */
  private askedAt = 0;
  /** Counts searches, so only the latest one's answer lands. */
  private seq = 0;
  private stopped = false;

  constructor(deps: RunnerDeps) {
    this.deps = deps;
    this.now = deps.now ?? (() => performance.now());
    this.setTimer =
      deps.setTimer ??
      ((fn, ms) => {
        const id = setTimeout(fn, ms);
        return () => clearTimeout(id);
      });
  }

  get current(): SearchView {
    return this.view;
  }

  /** The field changed to `raw`. */
  input(raw: string): void {
    if (this.stopped) return;
    const at = this.now();
    const sincePause = at - this.lastChange;
    this.lastChange = at;
    const q = cleanQuery(raw);
    if (!q) {
      this.clear();
      return;
    }
    // Asked already, or answered: nothing to do (a space typed at the end, say).
    const latest = this.view.pending ?? this.view.query;
    if (q === latest && !this.view.problem) {
      this.cancelTimer?.();
      this.cancelTimer = undefined;
      return;
    }
    this.askedAt = at;
    const waiting = this.cancelTimer !== undefined;
    this.cancelTimer?.();
    this.cancelTimer = undefined;
    if (!waiting && sincePause >= SEARCH_PAUSE_MS) {
      this.run(q);
      return;
    }
    this.cancelTimer = this.setTimer(() => {
      this.cancelTimer = undefined;
      this.run(q);
    }, SEARCH_PAUSE_MS);
  }

  /** Enter: search now, without waiting for the pause. */
  submit(raw: string): void {
    if (this.stopped) return;
    this.cancelTimer?.();
    this.cancelTimer = undefined;
    const q = cleanQuery(raw);
    if (!q) {
      this.clear();
      return;
    }
    // Already on its way, or already on screen: Enter adds nothing.
    if (q === this.view.pending || (q === this.view.query && !this.view.pending && !this.view.problem)) return;
    this.askedAt = this.now();
    this.run(q);
  }

  /** Escape, or an emptied field: nothing on its way, nothing on screen. */
  clear(): void {
    this.cancelTimer?.();
    this.cancelTimer = undefined;
    this.abort();
    this.seq++;
    this.set(EMPTY_VIEW);
  }

  /** The field is gone: nothing more is asked or shown. */
  stop(): void {
    this.clear();
    this.stopped = true;
  }

  /** Back from a group shown in full to every group. */
  collapse(): void {
    if (!this.view.expanded) return;
    // Pages still arriving for the expanded group stop, but what has come stays.
    if (this.view.loadingMore) {
      this.abort();
      this.seq++;
    }
    this.set({ ...this.view, expanded: undefined, loadingMore: false });
  }

  /**
   * "Show all": the group in full. The server's later pages for it are fetched one after another, each
   * shown as it lands, up to the most it gives for one kind.
   */
  expand(key: string): void {
    const q = this.view.query;
    const group = this.view.groups?.find((g) => g.key === key);
    if (this.stopped || !q || !group || this.view.pending) return;
    if (!hasMore(group)) {
      this.set({ ...this.view, expanded: key });
      return;
    }
    const seq = ++this.seq;
    const controller = this.renew();
    this.set({ ...this.view, expanded: key, loadingMore: true });
    void (async () => {
      let g = group;
      try {
        while (g.cursor !== undefined && g.kind !== undefined && g.items.length < MOST_PER_KIND) {
          const page = await this.deps.more(q, g.kind, g.cursor, controller.signal);
          if (seq !== this.seq) return;
          g = { ...g, items: [...g.items, ...page.items], cursor: page.next_cursor ?? undefined };
          const groups = (this.view.groups ?? []).map((x) => (x.key === key ? g : x));
          this.set({ ...this.view, groups });
        }
        if (seq === this.seq) this.set({ ...this.view, loadingMore: false });
      } catch (error) {
        if (seq !== this.seq || aborted(error)) return;
        this.set({ ...this.view, loadingMore: false, problem: problemWords(error, this.online()) });
      }
    })();
  }

  private online(): boolean {
    return this.deps.online?.() ?? true;
  }

  private abort(): void {
    this.controller?.abort();
    this.controller = undefined;
  }

  private renew(): AbortController {
    this.abort();
    const controller = new AbortController();
    this.controller = controller;
    return controller;
  }

  private set(view: SearchView): void {
    this.view = view;
    if (!this.stopped) this.deps.onView(view);
  }

  private run(q: string): void {
    const seq = ++this.seq;
    const askedAt = this.askedAt;
    if (!this.online()) {
      this.abort();
      this.set({ ...EMPTY_VIEW, problem: problemWords(undefined, false) });
      return;
    }
    const controller = this.renew();
    // What's on screen stays, but a full group belongs to the old search.
    this.set({ ...this.view, pending: q, expanded: undefined, loadingMore: false });
    void this.deps.search(q, controller.signal).then(
      (results) => {
        if (seq !== this.seq || controller.signal.aborted) return;
        this.controller = undefined;
        this.set({ ...EMPTY_VIEW, query: q, groups: searchGroups(results), tookMs: this.now() - askedAt });
      },
      (error: unknown) => {
        if (seq !== this.seq || controller.signal.aborted || aborted(error)) return;
        this.controller = undefined;
        this.set({ ...EMPTY_VIEW, problem: problemWords(error, this.online()) });
      },
    );
  }
}
