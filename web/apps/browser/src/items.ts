// Home, library and details (WEB-032, WEB-033, WEB-034): the rules behind those screens, kept apart from
// them so they test without a DOM. They follow GP-4, GP-5 and GP-6 in experience/01-golden-path-tv.md as
// far as the server's items route reaches today. The look waits for the visual direction (DS-005).
import type { components, MediaFile } from '@web/api';

export type Item = components['schemas']['Item'];
export type ItemDetail = components['schemas']['ItemDetail'];
export type HomeRails = components['schemas']['Home'];
export type ContinueEntry = components['schemas']['ContinueEntry'];
export type SearchResults = components['schemas']['SearchResults'];
type Stream = MediaFile['streams'][number];

/** "S1 E2" for an episode, "Season 1" for a season, or nothing. */
function episodeCode(item: Pick<Item, 'kind' | 'season_number' | 'episode_number'>): string | undefined {
  if (item.kind === 'season') return item.season_number != null ? `Season ${item.season_number}` : undefined;
  if (item.kind !== 'episode') return undefined;
  const parts = [item.season_number != null ? `S${item.season_number}` : '', item.episode_number != null ? `E${item.episode_number}` : ''];
  const code = parts.filter(Boolean).join(' ');
  return code || undefined;
}

/**
 * What an item is called on a card. A season is "Season 2" when it has no title of its own; an episode
 * leads with its number ("S1 E2 · Title"). A film or show is its title.
 */
export function itemName(item: Pick<Item, 'kind' | 'title' | 'season_number' | 'episode_number'>): string {
  const code = episodeCode(item);
  if (!code) return item.title;
  if (item.kind === 'season') return item.title.trim() && item.title !== code ? item.title : code;
  return `${code} · ${item.title}`;
}

const KIND_WORD: Record<Item['kind'], string> = { movie: 'film', show: 'show', season: 'season', episode: 'episode' };

/**
 * What a screen reader says for one card, as GP-4 asks: title, what it is, the year, and its place in
 * the row ("The Quiet Hill, film, 1998, 1 of 12"). An episode says "Season 1 Episode 2". While a long
 * library is still arriving page by page, the total isn't known yet: "1 of 200 so far".
 */
export function cardLabel(item: Item, index: number, total: number, extra?: string, soFar = false): string {
  const spoken =
    item.kind === 'episode'
      ? [item.title, [item.season_number != null ? `Season ${item.season_number}` : '', item.episode_number != null ? `Episode ${item.episode_number}` : ''].filter(Boolean).join(' ')]
      : [itemName(item), KIND_WORD[item.kind]];
  const place = `${index + 1} of ${total}${soFar ? ' so far' : ''}`;
  return [...spoken, item.year != null ? String(item.year) : '', extra ?? '', place].filter(Boolean).join(', ');
}

/** The line under a library's tools while its pages arrive (GP-4: "1,240 items so far"). */
export function loadingLine(count: number): string {
  return `Loading the library: ${count.toLocaleString('en')} ${count === 1 ? 'title' : 'titles'} so far.`;
}

/** "38 min left" for a part-watched item (GP-4), or nothing when its length isn't known. */
export function timeLeft(entry: Pick<ContinueEntry, 'position_secs' | 'duration_ms'>): string | undefined {
  if (entry.duration_ms == null) return undefined;
  const left = Math.max(0, Math.round((entry.duration_ms / 1000 - entry.position_secs) / 60));
  if (left >= 60) return `${Math.floor(left / 60)} h ${left % 60} min left`;
  return left < 1 ? 'Less than a minute left' : `${left} min left`;
}

/** A running time in words: "1 h 52 min", "6 min", "Under a minute". */
export function runtime(ms: number | null | undefined): string | undefined {
  if (ms == null) return undefined;
  const min = Math.round(ms / 60_000);
  if (min < 1) return 'Under a minute';
  return min >= 60 ? `${Math.floor(min / 60)} h ${min % 60} min` : `${min} min`;
}

/** The one line of facts under a title (GP-6): year · rating · running time, read as one sentence. */
export function factsLine(item: Pick<Item, 'year' | 'content_rating'>, durationMs?: number | null): string {
  return [item.year != null ? String(item.year) : '', item.content_rating ?? '', runtime(durationMs) ?? ''].filter(Boolean).join(' · ');
}

// ---- Rails (WEB-032) -----------------------------------------------------------------------------------

export interface Rail {
  id: 'continue' | 'next' | 'recent';
  title: string;
  cards: { item: Item; extra?: string | undefined }[];
}

/**
 * The home rails in the core rail order (GP-4, CORE-062): Continue watching, Next up, then Recently
 * added. An empty rail is left out, so a new profile's Home starts with what it has; no "nothing here".
 */
export function railsOf(home: HomeRails): Rail[] {
  const rails: Rail[] = [
    { id: 'continue', title: 'Continue watching', cards: home.continue_watching.map((e) => ({ item: e.item, extra: timeLeft(e) })) },
    { id: 'next', title: 'Next up', cards: home.next_up.map((item) => ({ item })) },
    { id: 'recent', title: 'Recently added', cards: home.recently_added.map((item) => ({ item })) },
  ];
  return rails.filter((r) => r.cards.length > 0);
}

// ---- Search (GP-5) -------------------------------------------------------------------------------------

export interface ResultGroup {
  title: string;
  items: Item[];
}

/** The search's groups in GP-5's order, Films, Shows, Episodes, leaving out empty ones. */
export function resultGroups(results: SearchResults): ResultGroup[] {
  return [
    { title: 'Films', items: results.movies.items },
    { title: 'Shows', items: results.shows.items },
    { title: 'Episodes', items: results.episodes.items },
  ].filter((g) => g.items.length > 0);
}

/** "Films, 3 results" (GP-5: results announce group and count). */
export function groupLabel(group: ResultGroup): string {
  return `${group.title}, ${group.items.length} ${group.items.length === 1 ? 'result' : 'results'}`;
}

/** The longest search the server takes. Letters and digits count; the rest only separates words. */
export const MAX_QUERY = 200;

/** A search worth sending: trimmed, cut to the server's limit, and with at least one letter or digit. */
export function cleanQuery(raw: string): string | undefined {
  const q = raw.trim().slice(0, MAX_QUERY);
  return /[\p{L}\p{N}]/u.test(q) ? q : undefined;
}

// ---- Library grid (WEB-033) ----------------------------------------------------------------------------

export type SortKey = 'title' | 'year' | 'added';
export const SORTS: { key: SortKey; label: string }[] = [
  { key: 'title', label: 'Title' },
  { key: 'year', label: 'Year, newest first' },
  { key: 'added', label: 'Recently added' },
];

export type KindFilter = 'all' | 'movie' | 'show';

const collator = new Intl.Collator(undefined, { sensitivity: 'base', numeric: true });

function byTitle(a: Item, b: Item): number {
  return collator.compare(a.sort_title || a.title, b.sort_title || b.title) || collator.compare(a.title, b.title) || (a.id < b.id ? -1 : 1);
}

/**
 * The grid's order. Title uses the server's sort title ("quiet hill" for "The Quiet Hill"). Year puts
 * the newest first and unknown years last. Recently added puts the newest first. Ties go by title.
 */
export function sortItems(items: readonly Item[], key: SortKey): Item[] {
  const copy = [...items];
  switch (key) {
    case 'title':
      return copy.sort(byTitle);
    case 'year':
      return copy.sort((a, b) => (b.year ?? -Infinity) - (a.year ?? -Infinity) || byTitle(a, b));
    case 'added':
      return copy.sort((a, b) => (a.created_at < b.created_at ? 1 : a.created_at > b.created_at ? -1 : byTitle(a, b)));
  }
}

/** Films only, shows only, or both. */
export function filterItems(items: readonly Item[], kind: KindFilter): Item[] {
  return kind === 'all' ? [...items] : items.filter((i) => i.kind === kind);
}

/** Whether a kind filter is worth showing: only when a library holds both films and shows. */
export function hasMixedKinds(items: readonly Item[]): boolean {
  return items.some((i) => i.kind === 'movie') && items.some((i) => i.kind === 'show');
}

/** The letter an item files under in the A–Z jump: its sort title's first letter, or `#`. */
export function letterOf(item: Pick<Item, 'sort_title' | 'title'>): string {
  const first = Array.from((item.sort_title || item.title).trim())[0] ?? '';
  const base = first.normalize('NFD').replace(/\p{M}/gu, '').toUpperCase();
  return /^[A-Z]$/.test(base) ? base : '#';
}

/** The letters the A–Z jump offers: those some item files under, in order, `#` first. */
export function jumpLetters(items: readonly Item[]): string[] {
  const seen = new Set(items.map(letterOf));
  return ['#', ...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'].filter((l) => seen.has(l));
}

/** Where a letter jumps to in a title-sorted grid: the first item under it, or under the next letter after it. */
export function jumpIndex(sorted: readonly Item[], letter: string): number | undefined {
  const order = (l: string) => (l === '#' ? 0 : l.charCodeAt(0));
  const i = sorted.findIndex((item) => order(letterOf(item)) >= order(letter));
  return i < 0 ? undefined : i;
}

// ---- Keyboard and TV remote ----------------------------------------------------------------------------

/**
 * How many cards fit across the grid, from each card's top edge as laid out: those on the first row
 * share its top. With no layout (all tops equal), every card counts as one row.
 */
export function columnsOf(tops: readonly number[]): number {
  if (tops.length === 0) return 1;
  const first = tops[0]!;
  const n = tops.findIndex((t) => Math.abs(t - first) > 1);
  return n < 0 ? tops.length : Math.max(1, n);
}

/**
 * Where an arrow key moves focus in a grid of `count` cards, `columns` across, for a keyboard or a TV
 * remote's D-pad. Left and Right move along a row and stop at its ends; Up and Down move a row, and stop
 * at the top and bottom rather than wrapping, as on TV. Home and End go to the first and last card. Any
 * other key: undefined, so the browser keeps it. A one-row rail is a grid with `count` columns.
 *
 * With `pageRows` (how many rows fit on screen), Page Up and Page Down move that many rows in the same
 * column, stopping at the first and last rows; a long library grid is too tall to walk a row at a time.
 */
export function gridMove(key: string, index: number, count: number, columns: number, pageRows?: number): number | undefined {
  if (count === 0) return undefined;
  const cols = Math.max(1, columns);
  const col = index % cols;
  const page = pageRows !== undefined ? Math.max(1, pageRows) * cols : undefined;
  switch (key) {
    case 'PageDown': {
      if (page === undefined) return undefined;
      let to = index + page;
      while (to >= count) to -= cols;
      return Math.max(index, to);
    }
    case 'PageUp':
      if (page === undefined) return undefined;
      return index - page >= 0 ? index - page : col;
    case 'ArrowLeft':
      return col === 0 ? index : index - 1;
    case 'ArrowRight':
      return col === cols - 1 || index === count - 1 ? index : index + 1;
    case 'ArrowUp':
      return index - cols >= 0 ? index - cols : index;
    case 'ArrowDown':
      return index + cols < count ? index + cols : index;
    case 'Home':
      return 0;
    case 'End':
      return count - 1;
    default:
      return undefined;
  }
}

// ---- Versions and languages (WEB-034) ------------------------------------------------------------------

/** Whether a version can be asked for at all: on disk at the last scan, and readable. */
export const isPlayable = (file: Pick<MediaFile, 'is_missing' | 'probe_status'>) => !file.is_missing && file.probe_status === 'ok';

/**
 * The version Play starts with: the playable one with the largest picture, then the longest, then the
 * first the server listed. Asking the server to choose per device (core decision engine) is later work;
 * this is a plain, stable choice the viewer can change before pressing Play.
 */
export function defaultVersion(files: readonly MediaFile[]): MediaFile | undefined {
  const pixels = (f: MediaFile) => {
    const v = f.streams.find((s) => s.kind === 'video');
    return (v?.width ?? 0) * (v?.height ?? 0);
  };
  let best: MediaFile | undefined;
  for (const f of files) {
    if (!isPlayable(f)) continue;
    if (!best || pixels(f) > pixels(best) || (pixels(f) === pixels(best) && (f.duration_ms ?? 0) > (best.duration_ms ?? 0))) best = f;
  }
  return best;
}

let displayNames: Intl.DisplayNames | undefined;
try {
  displayNames = new Intl.DisplayNames(['en'], { type: 'language' });
} catch {
  displayNames = undefined;
}

/**
 * A language tag as words: "eng" or "en" as "English". Tags the browser can't name stay as found, and an
 * unset or `und` tag is "Unknown language".
 */
export function languageName(tag: string | null | undefined): string {
  const t = tag?.trim();
  if (!t || t.toLowerCase() === 'und') return 'Unknown language';
  const iso2: Record<string, string> = { eng: 'en', fre: 'fr', fra: 'fr', ger: 'de', deu: 'de', spa: 'es', ita: 'it', jpn: 'ja', chi: 'zh', zho: 'zh', kor: 'ko', por: 'pt', rus: 'ru', dut: 'nl', nld: 'nl', swe: 'sv', nor: 'no', dan: 'da', fin: 'fi', pol: 'pl' };
  const code = iso2[t.toLowerCase()] ?? t;
  try {
    const name = displayNames?.of(code);
    return name && name.toLowerCase() !== code.toLowerCase() ? name : t;
  } catch {
    return t;
  }
}

function channelWords(channels: number | null | undefined): string | undefined {
  if (!channels) return undefined;
  if (channels === 1) return 'mono';
  if (channels === 2) return 'stereo';
  if (channels === 6) return '5.1';
  if (channels === 8) return '7.1';
  return `${channels} channels`;
}

function trackLine(s: Stream): string {
  const parts = [languageName(s.language)];
  if (s.kind === 'audio') parts.push(...[s.codec ?? '', channelWords(s.channels) ?? ''].filter(Boolean));
  if (s.kind === 'subtitle' && s.is_forced) parts.push('forced');
  if (s.title?.trim()) parts.push(s.title.trim());
  return parts.join(', ');
}

/** One version's facts, for the details page before Play (WEB-034: versions and languages visible first). */
export interface VersionFacts {
  /** What tells this version apart: its edition, or its picture size, or "Version 2". */
  name: string;
  picture: string;
  sound: string[];
  subtitles: string[];
  length: string | undefined;
}

export function versionFacts(file: MediaFile, index: number): VersionFacts {
  const video = file.streams.find((s) => s.kind === 'video');
  const size = video?.width && video.height ? `${video.width} × ${video.height}` : undefined;
  const picture = video ? [video.codec ?? 'unknown codec', size ?? ''].filter(Boolean).join(', ') : 'No picture';
  const sound = file.streams.filter((s) => s.kind === 'audio').map(trackLine);
  const subtitles = file.streams.filter((s) => s.kind === 'subtitle').map(trackLine);
  return {
    name: file.edition?.trim() || size || `Version ${index + 1}`,
    picture,
    sound: sound.length ? sound : ['No sound'],
    subtitles,
    length: runtime(file.duration_ms),
  };
}
