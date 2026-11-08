// WEB-072: the rules of the server folder browser, kept apart from the field so they test without a DOM.
// `GET /api/v1/admin/folders` lists the folders in one folder on the server, or with no path the starting
// places the server is set to show (SRV-040). It lists folders only, never files, and refuses anything
// outside its starting places. The browser shows exactly what it returns; typing a path stays possible.
import { ApiProblem, type ApiClient, type components } from '@web/api';
import { fail } from './server';

export type FolderList = components['schemas']['ServerFolderList'];
export type ServerFolder = components['schemas']['ServerFolder'];

/** The folders in `path`, or the starting places when it's left out. */
export async function browseFolders(client: ApiClient, path?: string): Promise<FolderList> {
  const { data, error, response } = await client.GET('/api/v1/admin/folders', { params: { query: path === undefined ? {} : { path } } });
  if (!data) return fail(response, error);
  return data;
}

/** Where the browser is, as a heading for its list. */
export const placeName = (list: Pick<FolderList, 'path'>) => (list.path ? list.path : "The server's starting places");

/** Where Up goes, in words for its label. Undefined at the starting places, where there's no up. */
export function upLabel(list: Pick<FolderList, 'path' | 'parent'>): string | undefined {
  if (!list.path) return undefined;
  return list.parent ? `Up to ${list.parent}` : 'Up to the starting places';
}

/** A note beside a folder another library already has. */
export function inUseNote(folder: Pick<ServerFolder, 'library_id'>, libraryName: (id: string) => string | undefined): string | undefined {
  if (!folder.library_id) return undefined;
  const name = libraryName(folder.library_id);
  return name ? `Already in ${name}` : 'Already in a library';
}

/** Why the server wouldn't list a folder, in words that say what to do. */
export function sayBrowseError(error: unknown): string {
  if (!(error instanceof ApiProblem)) return "Couldn't reach the server to list its folders. Check the connection and try again.";
  if (error.status === 403) return "This account can't browse the server's folders. Ask the person who runs this server.";
  const code = error.problem?.errors?.find((f) => f.field === 'path')?.code ?? error.problem?.code;
  if (code === 'REQUEST.NOT_ALLOWED') {
    return "The server only shows folders inside the places it's set to share. Type the path instead, or go back to the starting places.";
  }
  if (code === 'LIBRARY.FOLDER_UNREADABLE') return "The server can't open that folder, or isn't allowed to read it.";
  if (code === 'LIBRARY.NOT_A_FOLDER') return "That's a file, not a folder.";
  if (code === 'LIBRARY.FOLDER_NOT_UNICODE') return "The server can't show that folder's path as text.";
  if (error.status === 429) return 'The server is busy. Wait a moment and try again.';
  return `The server couldn't list its folders (${error.status}). Try again.`;
}
