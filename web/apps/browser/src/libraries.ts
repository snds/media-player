// WEB-072: the rules of "Manage libraries", kept apart from the screen so they test without a DOM. The list
// comes from `GET /api/v1/libraries` (admins get each library's folders and what the server detected in
// them), and "Scan now" is `POST /api/v1/libraries/{library_id}/scan`. The server has no route yet to rename
// a library, change its type or folders, or remove it, so none of that is offered here.
import { ApiProblem, type ApiClient, type Library } from '@web/api';
import type { ContentType } from './add-library';
import { fail } from './server';

export type LibraryFolder = Library['folders'][number];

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
