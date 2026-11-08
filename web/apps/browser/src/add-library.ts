// WEB-072: the rules of "Add a library", kept apart from the screen so they test without a DOM. An admin
// names the library, types a folder's full path as the server sees it, and either picks what it holds or
// lets the server work it out from the files (`POST /api/v1/libraries`). The folder is typed, or picked by
// browsing the server's folders (`GET /api/v1/admin/folders`, in folder-browser.ts). Adding it starts its
// first scan (SRV-044), and Home fills in live.
import { ApiProblem, type ApiClient, type components, type Library } from '@web/api';
import { fail } from './server';

export type ContentType = components['schemas']['LibraryContentType'];

/** The permission the server lists for a sign-in that may add libraries. */
export const ADD_LIBRARY_PERMISSION = 'manage_libraries';

/** The choices for what a library holds. The empty value lets the server detect it from the files. */
export const CONTENT_CHOICES: readonly { value: ContentType | ''; label: string }[] = [
  { value: '', label: 'Let the server work it out from the files' },
  { value: 'movies', label: 'Films' },
  { value: 'shows', label: 'TV shows' },
  { value: 'music', label: 'Music' },
  { value: 'photos', label: 'Photos' },
];

export interface NewLibrary {
  name: string;
  folder: string;
  /** Empty to let the server decide. */
  type: string;
}

/** What's wrong with the form, per field, in plain words. `form` is for what belongs to no one field. */
export interface FormErrors {
  name?: string;
  folder?: string;
  form?: string;
}

/** Checks what can be checked here, before asking the server. Empty when there's nothing to say. */
export function checkForm(form: NewLibrary): FormErrors {
  const errors: FormErrors = {};
  if (form.name.trim() === '') errors.name = 'Give the library a name, such as Films.';
  if (form.folder.trim() === '') errors.folder = "Type the folder's full path on the server, such as /mnt/media/films.";
  return errors;
}

const isContentType = (v: string): v is ContentType => CONTENT_CHOICES.some((c) => c.value === v && v !== '');

/** Adds the library. Throws the server's problem as an ApiProblem, for `sayAddError`. */
export async function addLibrary(client: ApiClient, form: NewLibrary): Promise<Library> {
  const type = form.type;
  const { data, error, response } = await client.POST('/api/v1/libraries', {
    body: { name: form.name.trim(), folders: [form.folder.trim()], ...(isContentType(type) ? { content_type: type } : {}) },
  });
  if (!data) return fail(response, error);
  return data;
}

/** What the server said about a folder, by its field code, in words that say what to do. */
export const FOLDER_CODES: Record<string, string> = {
  'LIBRARY.FOLDER_UNREADABLE':
    "The server can't find that folder, or isn't allowed to read it. Check the path is typed exactly as the server sees it, and that the server's account may read the folder.",
  'LIBRARY.NOT_A_FOLDER': 'That path is a file, not a folder. Type the folder that holds the files.',
  'LIBRARY.FOLDER_NOT_ABSOLUTE': 'Type the full path, from the top: starting with / (or a drive letter such as D:\\ on Windows), without "..".',
  'LIBRARY.FOLDER_NOT_UNICODE': "The server can't store that folder's path as text. Rename the folder, or choose another.",
};

/** The server's refusal, as words beside the field it's about. */
export function sayAddError(error: unknown): FormErrors {
  if (!(error instanceof ApiProblem)) return { form: "Couldn't reach the server. Check the connection and try again." };
  const problem = error.problem;
  if (error.status === 409 || problem?.code === 'LIBRARY.FOLDER_IN_USE') {
    return { folder: 'That folder already belongs to a library. Each folder can be in one library only.' };
  }
  if (error.status === 403) return { form: "This account can't add libraries. Ask the person who runs this server." };
  const out: FormErrors = {};
  for (const field of problem?.errors ?? []) {
    // `folders[0]` when a library is made; `path` when a folder is added to one.
    if (field.field.startsWith('folders') || field.field === 'path') {
      out.folder ??= FOLDER_CODES[field.code] ?? problem?.title ?? "The server didn't accept that folder.";
    } else if (field.field === 'name') {
      out.name ??= 'Give the library a shorter name.';
    }
  }
  if (out.folder || out.name) return out;
  return { form: problem?.title ?? `The server couldn't add the library (${error.status}). Try again.` };
}
