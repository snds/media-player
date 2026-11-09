// WEB-080: the rules of "Fix match", kept apart from the dialog so they test without a DOM. The routes are
// SRV-055's: `GET /api/v1/items/{item_id}/match-candidates` finds the right item among this server's own,
// `POST …/fix-match/preview` shows what a fix would do and changes nothing, and `POST …/fix-match` applies
// it. A fix is a `move` (files to another item), a `split` (files become an item of their own) or an `edit`
// (title, year and IDs set by hand). Whatever a person sets is locked against scans. Watch history stays
// with an item's ID, so a split must say which side keeps it, and a move that would leave history with no
// files is refused with 409. The words about history come from those routes' descriptions.
import { ApiProblem, type ApiClient, type components, type MediaFile } from '@web/api';
import { fail, fileName } from './server';

type Schemas = components['schemas'];
export type MatchCandidate = Schemas['MatchCandidate'];
export type MatchCandidateList = Schemas['MatchCandidateList'];
export type FixMatchRequest = Schemas['FixMatchRequest'];
export type FixMatchResult = Schemas['FixMatchResult'];
export type FixedItem = Schemas['FixedItem'];
export type MatchFacts = Schemas['MatchFacts'];
export type MovedFile = Schemas['MovedFile'];
export type ExternalIdInput = Schemas['ExternalIdInput'];
type ItemKind = Schemas['ItemKindView'];

/** Which side of a split keeps the item's ID, and with it its watch history and locks. */
export type HistoryChoice = Schemas['WatchHistoryChoice'];

/** What to look for. Nothing at all means the item's own title, year and IDs, or a file's name with `fileId`. */
export interface CandidateQuery {
  title?: string | undefined;
  year?: number | undefined;
  id?: string | undefined;
  fileId?: string | undefined;
}

// ---- Calls ----

/** The items this item, or one of its files, might really be. Best first, at most 20. */
export async function listCandidates(client: ApiClient, itemId: string, query: CandidateQuery = {}): Promise<MatchCandidateList> {
  const q: { title?: string; year?: number; id?: string; file_id?: string } = {};
  if (query.title) q.title = query.title;
  if (query.year !== undefined) q.year = query.year;
  if (query.id) q.id = query.id;
  if (query.fileId) q.file_id = query.fileId;
  const { data, error, response } = await client.GET('/api/v1/items/{item_id}/match-candidates', {
    params: { path: { item_id: itemId }, query: q },
  });
  if (!data) return fail(response, error);
  return data;
}

/** What a fix would do. Changes nothing. */
export async function previewFix(client: ApiClient, itemId: string, request: FixMatchRequest): Promise<FixMatchResult> {
  const { data, error, response } = await client.POST('/api/v1/items/{item_id}/fix-match/preview', {
    params: { path: { item_id: itemId } },
    body: request,
  });
  if (!data) return fail(response, error);
  return data;
}

/** Applies a fix. The server sends `library.items_changed`, and queues a scan when files changed item. */
export async function applyFix(client: ApiClient, itemId: string, request: FixMatchRequest): Promise<FixMatchResult> {
  const { data, error, response } = await client.POST('/api/v1/items/{item_id}/fix-match', {
    params: { path: { item_id: itemId } },
    body: request,
  });
  if (!data) return fail(response, error);
  return data;
}

// ---- What a person types ----

const YEAR_MIN = 1800;
const YEAR_MAX = 2200;
const PROVIDERS = ['imdb', 'tmdb', 'tvdb'] as const;

/** One typed ID, as the server reads them: `tmdb:900101`, `tvdb:700001`, `imdb:tt9000101`, or `tt9000101` alone. */
export function readId(text: string): ExternalIdInput | undefined {
  const t = text.trim();
  const [rawProvider, rawValue] = t.includes(':') ? (t.split(':', 2) as [string, string]) : ['imdb', t];
  const provider = rawProvider.trim().toLowerCase();
  const value = rawValue.trim().toLowerCase();
  const digits = (s: string) => /^\d{1,12}$/.test(s);
  if (provider === 'imdb' && value.startsWith('tt') && digits(value.slice(2))) return { provider, value };
  if ((provider === 'tmdb' || provider === 'tvdb') && digits(value)) return { provider, value };
  return undefined;
}

/**
 * What the search box asks for. An ID alone (`tmdb:900101`, `tt9000101`) looks for that ID; otherwise a
 * year at the end (`Harbor Light 2001`, `Harbor Light (2001)`) is the year and the rest the title.
 */
export function readSearch(text: string): { title?: string; year?: number; id?: string } | { error: string } {
  const t = text.trim();
  if (t === '') return { error: 'Type a title, a title and year, or an ID such as tmdb:900101.' };
  if (/^(imdb|tmdb|tvdb):/i.test(t) || /^tt\d+$/i.test(t)) {
    const id = readId(t);
    if (!id) return { error: 'That ID doesn’t read right. Use tmdb: or tvdb: and digits, or imdb:tt and digits.' };
    return { id: `${id.provider}:${id.value}` };
  }
  const m = /^(.*?)[\s.]*\(?((?:18|19|20|21|22)\d\d)\)?$/.exec(t);
  if (m) {
    const year = Number(m[2]);
    const title = m[1]!.trim();
    if (year >= YEAR_MIN && year <= YEAR_MAX) return title ? { title, year } : { year };
  }
  if ([...t].length > 500) return { error: 'That’s too long to look for. Use 500 characters at most.' };
  return { title: t };
}

/** The year field: empty is none; anything else must be a year the server takes. */
export function readYear(text: string): { year?: number } | { error: string } {
  const t = text.trim();
  if (t === '') return {};
  if (!/^\d{4}$/.test(t) || Number(t) < YEAR_MIN || Number(t) > YEAR_MAX) return { error: `Type a year from ${YEAR_MIN} to ${YEAR_MAX}, such as 2001, or leave it empty.` };
  return { year: Number(t) };
}

/** The IDs field: IDs split by spaces or commas, one per catalogue, at most three. Empty is none. */
export function readIds(text: string): { ids: ExternalIdInput[] } | { error: string } {
  const parts = text.split(/[\s,]+/).filter(Boolean);
  const ids: ExternalIdInput[] = [];
  for (const part of parts) {
    const id = readId(part);
    if (!id) return { error: `“${part}” isn’t an ID the server reads. Use tmdb: or tvdb: and digits, or imdb:tt and digits.` };
    if (ids.some((i) => i.provider === id.provider)) return { error: `Give one ${providerName(id.provider)} ID only.` };
    ids.push(id);
  }
  return { ids };
}

// ---- Words ----

const KIND_WORDS: Record<ItemKind, string> = { movie: 'film', show: 'show', season: 'season', episode: 'episode' };

/** "film", "show", "season" or "episode". A kind added to the server later reads as "item". */
export const kindWord = (kind: string) => KIND_WORDS[kind as ItemKind] ?? 'item';

/** A catalogue's name as people write it. */
export function providerName(provider: string): string {
  return provider === 'imdb' ? 'IMDb' : PROVIDERS.includes(provider as (typeof PROVIDERS)[number]) ? provider.toUpperCase() : provider;
}

/** "TMDB 900101, IMDb tt9000101", or "None". With `locks`, a locked one says so. */
export function idWords(ids: readonly { provider: string; value: string; is_locked?: boolean }[], locks = false): string {
  if (ids.length === 0) return 'None';
  return ids.map((i) => `${providerName(i.provider)} ${i.value}${locks && i.is_locked ? ' (locked)' : ''}`).join(', ');
}

/** "Harbor Light (2001)", or the title alone with no year. */
export const titleYear = (title: string, year: number | null | undefined) => (year != null ? `${title} (${year})` : title);

const plural = (n: number, one: string, many: string) => `${n.toLocaleString('en')} ${n === 1 ? one : many}`;

/** How many profiles have watch history on an item, in words. */
export function historyWords(profiles: number): string {
  if (profiles <= 0) return 'No watch history';
  return `${plural(profiles, 'profile has', 'profiles have')} watch history`;
}

const REASON_WORDS: Record<Schemas['CandidateReason'], string> = {
  same_id: 'same ID',
  title_words: 'title fits',
  same_year: 'same year',
};

/** The line under a candidate: what it is, how many files, its IDs if shown, and why it's listed. */
export function candidateNote(candidate: MatchCandidate): string {
  const why = candidate.reasons.map((r) => REASON_WORDS[r]).filter(Boolean);
  const parts = [
    kindWord(candidate.item.kind).replace(/^./, (c) => c.toUpperCase()),
    plural(candidate.file_count, 'file', 'files'),
    why.length ? `Listed because: ${why.join(', ')}` : '',
  ];
  return parts.filter(Boolean).join(' · ');
}

/** What the server looked for, as it read it. */
export function searchedLine(list: MatchCandidateList): string {
  const s = list.searched;
  const parts = [s.title ? `“${s.title}”` : '', s.year != null ? String(s.year) : '', s.external_ids.length ? idWords(s.external_ids) : ''].filter(Boolean);
  const looked = parts.length ? `Looked for ${parts.join(', ')}` : 'Looked for anything like it';
  const n = list.candidates.length;
  return `${looked}: ${n === 0 ? 'nothing found in this library' : plural(n, 'match', 'matches') + ' found'}.`;
}

/** Said beside the history choice: why it's asked, worded from the split's description. */
export const HISTORY_NOTE =
  'The server can’t tell which file was watched, so the watch history, and any title or year locked by hand, stays with one of the two. ' +
  'The other starts with no watch history.';

/** Said under the preview: what happens after applying, worded from `read_again`. */
export const READ_AGAIN_NOTE =
  'After this, the server reads these files again. A title, year or ID that isn’t locked may change to what each file’s own name or NFO file says. ' +
  'What you set by hand is locked, and no scan changes it.';

/** A file's name from what's known: the item's own files, or the moved file's path. */
export type FileNames = ReadonlyMap<string, string>;

/** The names of every file the dialog knows: the item's own, and any the preview moves. */
export function fileNames(files: readonly Pick<MediaFile, 'id' | 'relative_path'>[], moved: readonly MovedFile[] = []): FileNames {
  const names = new Map<string, string>();
  for (const f of files) names.set(f.id, fileName(f));
  for (const m of moved) if (!names.has(m.file_id)) names.set(m.file_id, fileName({ relative_path: m.relative_path }));
  return names;
}

/** An item's files in words: the names known, and how many others. */
export function filesWords(ids: readonly string[], names: FileNames): string {
  if (ids.length === 0) return 'No files';
  const known = ids.flatMap((id) => (names.has(id) ? [names.get(id)!] : []));
  const others = ids.length - known.length;
  const more = others > 0 ? (known.length ? `and ${plural(others, 'other file', 'other files')}` : plural(others, 'file', 'files')) : '';
  return [known.join(', '), more].filter(Boolean).join(' ');
}

const LOCK_NAMES: Record<string, string> = { title: 'title', year: 'year', sort_title: 'sort title', original_title: 'original title', overview: 'summary', content_rating: 'rating' };

/** The fields no scan may change, in words. */
export function locksWords(facts: Pick<MatchFacts, 'locked_fields' | 'external_ids'>): string {
  const fields = facts.locked_fields.map((f) => LOCK_NAMES[f] ?? f.replace(/_/g, ' '));
  if (facts.external_ids.some((i) => i.is_locked)) fields.push('IDs');
  return fields.length ? fields.join(', ') : 'Nothing';
}

/** One row of the before-and-after table. */
export interface FactsRow {
  label: string;
  before: string;
  after: string;
  /** True when the value changes, so the row says so to a screen reader too. */
  changed: boolean;
}

/** The before-and-after rows for one item a fix touches: title, year, IDs, files, watch history and locks. */
export function factsRows(item: FixedItem, names: FileNames): FactsRow[] {
  const none = item.outcome === 'created' ? 'Doesn’t exist yet' : '';
  const gone = item.outcome === 'removed' ? 'Goes' : '';
  const cell = (facts: MatchFacts | null | undefined, read: (f: MatchFacts) => string, empty: string) => (facts ? read(facts) : empty);
  const rows: [string, (f: MatchFacts) => string][] = [
    ['Title', (f) => f.title],
    ['Year', (f) => (f.year != null ? String(f.year) : 'None')],
    ['IDs', (f) => idWords(f.external_ids)],
    ['Files', (f) => filesWords(f.file_ids, names)],
    ['Watch history', (f) => historyWords(f.watch_history_profiles)],
    ['Locked against scans', (f) => locksWords(f)],
  ];
  return rows.map(([label, read]) => {
    const before = cell(item.before, read, none);
    const after = cell(item.after, read, gone);
    return { label, before, after, changed: before !== after };
  });
}

/** An item's heading in the preview: its title, and what happens to it. */
export function itemHeading(item: FixedItem, isThis: boolean): string {
  const facts = item.after ?? item.before;
  const name = facts ? titleYear(facts.title, facts.year) : 'An item';
  const kind = kindWord(item.kind);
  switch (item.outcome) {
    case 'created':
      return `${name}: a new ${kind}`;
    case 'removed':
      return `${titleYear(item.before?.title ?? name, item.before?.year)}: goes, as it has no files left`;
    default:
      return `${titleYear(item.before?.title ?? name, item.before?.year)}: ${isThis ? `this ${kind}, changed` : 'changed'}`;
  }
}

/** One moved file in words: "clip.mkv moves from Clip film to Harbor Light", or "to the new film". */
export function movedLine(moved: MovedFile, names: FileNames, result: FixMatchResult): string {
  const title = (id: string | null | undefined) => {
    const found = result.items.find((i) => i.id === id);
    const f = found?.before ?? found?.after;
    return f ? titleYear(f.title, f.year) : 'another item';
  };
  const created = result.items.find((i) => i.outcome === 'created');
  const to = moved.to_item_id ? title(moved.to_item_id) : created ? `the new ${kindWord(created.kind)}, ${titleYear(created.after?.title ?? '', created.after?.year)}` : 'a new item';
  return `${names.get(moved.file_id) ?? fileName({ relative_path: moved.relative_path })} moves from ${title(moved.from_item_id)} to ${to}.`;
}

/** Said once a fix is applied. */
export function appliedLine(result: FixMatchResult, names: FileNames): string {
  const moved = result.moved_files.length;
  const what =
    moved === 0
      ? 'Saved. The title, year and IDs you set are locked.'
      : `Done. ${plural(moved, 'file', 'files')} changed item: ${result.moved_files.map((m) => names.get(m.file_id) ?? fileName({ relative_path: m.relative_path })).join(', ')}.`;
  const again = result.read_again ? ' The server is reading the files again, so titles may still change.' : '';
  return what + again;
}

// ---- Building a request ----

/** What the dialog has chosen. */
export type FixChoice =
  | { kind: 'move'; targetId: string }
  | { kind: 'split'; history: HistoryChoice | undefined }
  | { kind: 'edit' };

/** What a person set by hand, read from the fields. */
export interface HandSet {
  title?: string | undefined;
  year?: number | undefined;
  ids?: ExternalIdInput[] | undefined;
}

/** Where a problem goes: beside a field, or beside the button that would do it. */
export type FixField = 'files' | 'choice' | 'history' | 'title' | 'year' | 'ids' | 'form';

/** Checks a choice before asking the server, and builds the request. */
export function buildRequest(choice: FixChoice | undefined, fileIds: readonly string[], set: HandSet, allFiles: number): { request: FixMatchRequest } | { field: FixField; error: string } {
  const hand: Pick<FixMatchRequest, 'title' | 'year' | 'external_ids'> = {};
  if (set.title?.trim()) hand.title = set.title.trim();
  if (set.year !== undefined) hand.year = set.year;
  if (set.ids?.length) hand.external_ids = set.ids;
  if (!choice) return { field: 'choice', error: 'Choose the right item, make the files an item of their own, or set the details by hand.' };
  switch (choice.kind) {
    case 'move':
      if (fileIds.length === 0) return { field: 'files', error: 'Tick the files that belong to the item you chose.' };
      return { request: { action: 'move', file_ids: [...fileIds], target_item_id: choice.targetId } };
    case 'split':
      if (fileIds.length === 0) return { field: 'files', error: 'Tick the files that are a different item.' };
      if (fileIds.length >= allFiles) return { field: 'files', error: 'Leave at least one file behind. To change what this whole item is, set its details by hand instead.' };
      if (!choice.history) return { field: 'history', error: 'Choose which one keeps the watch history.' };
      return { request: { action: 'split', file_ids: [...fileIds], watch_history: choice.history, ...hand } };
    case 'edit':
      if (!hand.title && hand.year === undefined && !hand.external_ids) return { field: 'title', error: 'Type a title, a year or an ID to set.' };
      return { request: { action: 'edit', ...hand } };
  }
}

// ---- Errors ----

const NO_REACH = "Couldn't reach the server. Check the connection and try again.";

/** How many profiles a 409's detail names, if it does ("2 profile(s) have watch history…"). */
const profilesIn = (detail: string | null | undefined) => {
  const m = /^(\d+) profile/.exec(detail ?? '');
  return m ? Number(m[1]) : undefined;
};

/**
 * Why a preview or an apply was refused, in plain words, and where it goes. A 409 goes beside the button
 * that was refused, since it's about the whole fix, not one field.
 */
export function sayFixError(error: unknown, itemTitle: string): { field: FixField; error: string } {
  if (!(error instanceof ApiProblem)) return { field: 'form', error: NO_REACH };
  const p = error.problem;
  if (error.status === 403) return { field: 'form', error: "This account can't fix matches. Ask the person who runs this server." };
  if (error.status === 404) return { field: 'form', error: `${itemTitle} isn't on the server any more. It may have been changed or removed elsewhere.` };
  if (error.status === 409) {
    const title = p?.title ?? '';
    if (/watch history/i.test(title)) {
      const n = profilesIn(p?.detail);
      const who = n ? `${plural(n, 'profile has', 'profiles have')} watch history on ${itemTitle}` : `${itemTitle} has watch history`;
      return {
        field: 'form',
        error: `Not allowed: ${who}, and moving its last file would leave that history with nothing to play. Move the other item's files here instead, or set this item's title, year and IDs by hand.`,
      };
    }
    if (/several episodes/i.test(title)) return { field: 'form', error: 'Not allowed yet: a file that holds several episodes can’t be split or moved.' };
    if (/at least one file/i.test(title)) return { field: 'files', error: 'Not allowed: a split must leave at least one file behind. To change what this whole item is, set its details by hand instead.' };
    return { field: 'form', error: `Not allowed: ${title || 'the server refused this fix'}.` };
  }
  const field = p?.errors?.[0]?.field;
  switch (field) {
    case 'title':
      return { field: 'title', error: 'Give a title of 1 to 500 characters.' };
    case 'year':
      return { field: 'year', error: `Type a year from ${YEAR_MIN} to ${YEAR_MAX}.` };
    case 'external_ids':
      return { field: 'ids', error: 'The server didn’t take those IDs. Give one per catalogue: tmdb: or tvdb: and digits, or imdb:tt and digits.' };
    case 'watch_history':
      return { field: 'history', error: 'Choose which one keeps the watch history.' };
    case 'file_ids':
      return { field: 'files', error: 'Those files aren’t all this item’s any more. Close this and open it again to see its files now.' };
    case 'target_item_id':
      return {
        field: 'choice',
        error: p?.errors?.[0]?.code === 'ITEM.NOT_FOUND' ? 'The item you chose isn’t on the server any more. Search again.' : 'The item you chose can’t take these files: it must be the same kind, in the same library.',
      };
    default:
      return { field: 'form', error: `The server couldn't do this (${error.status}). Try again.` };
  }
}

/** Why the candidates couldn't be read: the search box's own error, or the dialog's. */
export function sayCandidatesError(error: unknown): { field: 'search' | 'form'; error: string } {
  if (!(error instanceof ApiProblem)) return { field: 'form', error: NO_REACH };
  if (error.status === 403) return { field: 'form', error: "This account can't fix matches. Ask the person who runs this server." };
  if (error.status === 400) return { field: 'search', error: 'The server couldn’t read that. Type a title, a title and year, or an ID such as tmdb:900101.' };
  return { field: 'form', error: `The server couldn't look for matches (${error.status}). Try again.` };
}
