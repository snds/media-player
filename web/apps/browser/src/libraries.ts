// WEB-072: the rules of "Manage libraries", kept apart from the screen so they test without a DOM. The list
// comes from `GET /api/v1/libraries` (admins get each library's folders and what the server detected in
// them, how many films and shows it holds and its newest scan), and "Scan now" is
// `POST /api/v1/libraries/{library_id}/scan`. Since SRV-040 a library can be renamed or given another type
// (`PATCH`), given a folder or relieved of one (`POST`/`DELETE …/folders`), and deleted (`DELETE`). What the
// confirmations say about watch history is worded from those routes' descriptions in the API.
import { ApiProblem, type ApiClient, type components, type Library } from '@web/api';
import { FOLDER_CODES, type ContentType } from './add-library';
import { fail } from './server';

export type LibraryFolder = Library['folders'][number];
export type Job = components['schemas']['Job'];

/** What the open Manage libraries screen hears of a library event: which library, and what kind. */
export interface LibraryNote {
  libraryId: string;
  /** `changed`: made, renamed, retyped, its folders changed, or deleted. `items`: items added or brought up to date. `scan`: a scan's progress. */
  kind: 'changed' | 'items' | 'scan';
  /** For `scan`: the scan has ended. */
  ended?: boolean;
}

/** Every library this sign-in can reach, page by page. */
export async function readLibraries(client: ApiClient): Promise<Library[]> {
  const all: Library[] = [];
  let cursor: string | undefined;
  for (;;) {
    const { data, error, response } = await client.GET('/api/v1/libraries', { params: { query: { limit: 200, ...(cursor ? { cursor } : {}) } } });
    if (!data) return fail(response, error);
    all.push(...data.items);
    if (!data.next_cursor) return all;
    cursor = data.next_cursor;
  }
}

/** Asks the server to scan a library. If one is queued or running already, the server returns that one. */
export async function scanNow(client: ApiClient, libraryId: string): Promise<void> {
  const { data, error, response } = await client.POST('/api/v1/libraries/{library_id}/scan', { params: { path: { library_id: libraryId } } });
  if (!data) fail(response, error);
}

const TYPE_NAMES: Record<ContentType, string> = {
  movies: 'Films',
  shows: 'TV shows',
  music: 'Music',
  photos: 'Photos',
  unknown: 'Not worked out',
};

/** What a library holds, in words. A type added to the server later reads as not worked out. */
export function typeName(type: string): string {
  return TYPE_NAMES[type as ContentType] ?? TYPE_NAMES.unknown;
}

/** What the server found in one folder when it was added, in words. */
export function detectedLine(folder: Pick<LibraryFolder, 'detected_content_type' | 'detected_confidence_pct' | 'is_mixed'>): string {
  if (folder.detected_content_type === 'unknown' || !(folder.detected_content_type in TYPE_NAMES)) {
    return "The server couldn't tell what this folder holds.";
  }
  const pct = Math.min(100, Math.max(0, Math.round(folder.detected_confidence_pct)));
  const what = TYPE_NAMES[folder.detected_content_type as ContentType].toLowerCase();
  const mixed = folder.is_mixed ? ' Some of it looks like something else.' : '';
  return `Looks like ${what} (${pct}% sure).${mixed}`;
}

/** How many folders, for the line under a library's name. */
export const foldersCount = (n: number) => (n === 1 ? '1 folder' : `${n.toLocaleString('en')} folders`);

/** What the screen says when "Scan now" was accepted. */
export const scanStarted = (name: string) => `Scanning ${name} now. Progress shows under it.`;

/** Why "Scan now" didn't start, in words that say what to do. Shown beside that library's button. */
export function sayScanError(error: unknown): string {
  if (!(error instanceof ApiProblem)) return "Couldn't reach the server. Check the connection and try again.";
  if (error.status === 404) return "This library isn't on the server any more. It may have been removed elsewhere.";
  if (error.status === 403) return "This account can't scan libraries. Ask the person who runs this server.";
  if (error.status === 429) return 'The server is busy. Wait a moment and try again.';
  return `The server couldn't start the scan (${error.status}). Try again.`;
}

/** Why the list couldn't be read. */
export function sayListError(error: unknown): string {
  if (!(error instanceof ApiProblem)) return "Couldn't reach the server to read the libraries. Check the connection and try again.";
  return `The server couldn't list the libraries (${error.status}). Try again.`;
}

/** Whether the server refused because this sign-in may not do it. */
export const isForbidden = (error: unknown) => error instanceof ApiProblem && error.status === 403;

// ---- Changing a library (SRV-040) ----

/** Renames a library and/or gives it another type. Leave out what stays the same. Returns it as it is now. */
export async function updateLibrary(client: ApiClient, libraryId: string, change: { name?: string; content_type?: ContentType }): Promise<Library> {
  const { data, error, response } = await client.PATCH('/api/v1/libraries/{library_id}', { params: { path: { library_id: libraryId } }, body: change });
  if (!data) return fail(response, error);
  return data;
}

/** Adds a folder to a library. Returns the library as it is now. */
export async function addFolder(client: ApiClient, libraryId: string, path: string): Promise<Library> {
  const { data, error, response } = await client.POST('/api/v1/libraries/{library_id}/folders', {
    params: { path: { library_id: libraryId } },
    body: { path: path.trim() },
  });
  if (!data) return fail(response, error);
  return data;
}

/** Takes a folder out of a library. Returns the library as it is now. */
export async function removeFolder(client: ApiClient, libraryId: string, folderId: string): Promise<Library> {
  const { data, error, response } = await client.DELETE('/api/v1/libraries/{library_id}/folders/{folder_id}', {
    params: { path: { library_id: libraryId, folder_id: folderId } },
  });
  if (!data) return fail(response, error);
  return data;
}

/** Deletes a library. Nothing on disk is touched. */
export async function deleteLibrary(client: ApiClient, libraryId: string): Promise<void> {
  const { error, response } = await client.DELETE('/api/v1/libraries/{library_id}', { params: { path: { library_id: libraryId } } });
  if (!response.ok) fail(response, error);
}

/** Said under the type field, and before a new type is saved: it starts a scan, and what happens to watch history. */
export const TYPE_CHANGE_NOTE =
  'Changing what it holds makes the server match every file in this library again, with a scan that starts at once. ' +
  'Films and episodes read the same way as before keep their watch history. Any that now read as another kind come back as new items, ' +
  "and their old watch history isn't shown with them.";

/** What the delete confirmation says goes, worded from `DELETE /api/v1/libraries/{library_id}`'s description. */
export const DELETE_GOES =
  "The library goes from the server, with its folders, its films, shows and episodes, their details and locks, and every profile's access to it. " +
  'Scans of it still waiting are dropped. Nothing on disk is touched: the files stay where they are.';
/** What it says is kept. */
export const DELETE_KEPT =
  'Watch history is kept. If the same files are added again, to a new library or another one, each film and episode the server recognises ' +
  'comes back with its watch history and its place in Continue watching. Files the server never took a fingerprint of, or that changed since, ' +
  "come back as new. Details typed by hand and locks don't come back.";

/** What the take-out confirmation says, worded from `DELETE …/folders/{folder_id}`'s description. */
export const TAKE_OUT_NOTE =
  "Nothing on disk is touched. The server treats this folder's files as gone: their films and episodes stay, with their details and watch history, " +
  "but can't be played. If the files turn up in another folder of this library, they keep their items. Adding the folder back brings them back.";

/** Errors from the rename and type dialog, by field. */
export interface EditErrors {
  name?: string;
  form?: string;
}

const LIBRARY_GONE = "This library isn't on the server any more. It may have been deleted elsewhere.";
const NO_REACH = "Couldn't reach the server. Check the connection and try again.";
const MAY_NOT_CHANGE = "This account can't change libraries. Ask the person who runs this server.";

/** Checks a new name before asking the server. */
export function checkName(name: string): string | undefined {
  const trimmed = name.trim();
  if (trimmed === '') return 'Give the library a name, such as Films.';
  if ([...trimmed].length > 200) return 'Give the library a shorter name: 200 characters at most.';
  return undefined;
}

/** Why a rename or a new type was refused. */
export function sayEditError(error: unknown): EditErrors {
  if (!(error instanceof ApiProblem)) return { form: NO_REACH };
  if (error.status === 404) return { form: LIBRARY_GONE };
  if (error.status === 403) return { form: MAY_NOT_CHANGE };
  if (error.problem?.errors?.some((f) => f.field === 'name')) return { name: 'Give the library a name of 1 to 200 characters.' };
  return { form: `The server couldn't change the library (${error.status}). Try again.` };
}

/** Why a folder couldn't be added: beside the path field, or for the whole dialog. */
export function sayAddFolderError(error: unknown): { folder?: string; form?: string } {
  if (!(error instanceof ApiProblem)) return { form: NO_REACH };
  const problem = error.problem;
  if (error.status === 409 || problem?.code === 'LIBRARY.FOLDER_IN_USE') {
    return { folder: 'That folder already belongs to a library. Each folder can be in one library only.' };
  }
  if (error.status === 404) return { form: LIBRARY_GONE };
  if (error.status === 403) return { form: MAY_NOT_CHANGE };
  const field = problem?.errors?.find((f) => f.field === 'path');
  if (field?.code === 'REQUEST.OUT_OF_RANGE') return { folder: 'This library has as many folders as it can hold. Take one out first.' };
  if (field) return { folder: FOLDER_CODES[field.code] ?? "The server didn't accept that folder." };
  return { form: `The server couldn't add the folder (${error.status}). Try again.` };
}

/** Why a folder couldn't be taken out. The last folder is refused with 409. */
export function sayRemoveFolderError(error: unknown): string {
  if (!(error instanceof ApiProblem)) return NO_REACH;
  if (error.status === 409) {
    return "This is the library's only folder, and a library keeps at least one. Add another folder first, or delete the whole library instead.";
  }
  if (error.status === 404) return "This folder isn't in the library any more. It may have been taken out elsewhere.";
  if (error.status === 403) return MAY_NOT_CHANGE;
  return `The server couldn't take the folder out (${error.status}). Try again.`;
}

/** Why a library couldn't be deleted. */
export function sayDeleteError(error: unknown): string {
  if (!(error instanceof ApiProblem)) return NO_REACH;
  if (error.status === 404) return LIBRARY_GONE;
  if (error.status === 403) return "This account can't delete libraries. Ask the person who runs this server.";
  return `The server couldn't delete the library (${error.status}). Try again.`;
}

// ---- What the list shows of each library ----

const plural = (n: number, one: string, many: string) => `${n.toLocaleString('en')} ${n === 1 ? one : many}`;

/** How many films and shows a library holds, in words for its type. Undefined when the server didn't say. */
export function itemCountLine(count: number | null | undefined, type: string): string | undefined {
  if (count === null || count === undefined || !Number.isFinite(count) || count < 0) return undefined;
  if (type === 'movies') return count === 0 ? 'No films yet' : plural(count, 'film', 'films');
  if (type === 'shows') return count === 0 ? 'No shows yet' : plural(count, 'show', 'shows');
  return count === 0 ? 'No films or shows yet' : plural(count, 'film or show', 'films and shows');
}

/** "just now", "5 min ago", "3 h ago", or the day for anything older than a day. */
export function when(atIso: string | null | undefined, nowMs: number): string {
  const at = atIso ? Date.parse(atIso) : NaN;
  if (Number.isNaN(at)) return "at a time the server didn't give";
  const minutes = Math.floor(Math.max(0, nowMs - at) / 60_000);
  if (minutes < 1) return 'just now';
  if (minutes < 60) return `${minutes} min ago`;
  if (minutes < 24 * 60) return `${Math.floor(minutes / 60)} h ago`;
  return `on ${new Date(at).toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric' })}`;
}

/** A library's newest scan, in words. */
export function lastScanLine(job: Job | null | undefined, nowMs: number): string {
  if (!job) return 'Not scanned yet.';
  switch (job.state) {
    case 'queued':
      return 'A scan is waiting to start.';
    case 'running':
      return `A scan is running, started ${when(job.started_at ?? job.created_at, nowMs)}.`;
    case 'succeeded':
      return `Last scan finished ${when(job.finished_at ?? job.created_at, nowMs)}.`;
    case 'failed':
      return `The last scan failed ${when(job.finished_at ?? job.created_at, nowMs)}. Scan now to try again.`;
    default:
      return "The server doesn't know how the last scan went.";
  }
}
