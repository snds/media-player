// WEB-072: the rules of "Add a library", without a DOM. The server is fakeFetch.
import { describe, expect, it } from 'vitest';
import { ApiProblem, createApiClient, type Problem } from '@web/api';
import { addLibrary, checkForm, CONTENT_CHOICES, sayAddError } from './add-library';
import { fakeFetch, films, json, problem } from './fake-server';

const ORIGIN = 'http://127.0.0.1:8096';
const clientFor = (routes: Parameters<typeof fakeFetch>[0]) => {
  const server = fakeFetch(routes);
  return { client: createApiClient({ baseUrl: ORIGIN, fetch: server.fetch, accessToken: () => 'tok' }), calls: server.calls };
};

/** A refusal as the server words one for a bad field (`ApiError::invalid_field`). */
const fieldProblem = (field: string, code: string, title = 'The folder doesn’t exist or can’t be read.'): ApiProblem =>
  new ApiProblem(400, {
    type: 'urn:x',
    title,
    status: 400,
    code: 'REQUEST.INVALID',
    retryable: false,
    correlation_id: 'req_1',
    errors: [{ field, code }],
  } as Problem);

describe('checkForm', () => {
  it('asks for a name and a folder before asking the server', () => {
    expect(checkForm({ name: ' ', folder: '', type: '' })).toEqual({
      name: 'Give the library a name, such as Films.',
      folder: "Type the folder's full path on the server, such as /mnt/media/films.",
    });
    expect(checkForm({ name: 'Films', folder: '/mnt/media/films', type: '' })).toEqual({});
  });
});

describe('addLibrary', () => {
  it('sends the name and folder trimmed, and lets the server decide the type when none is picked', async () => {
    const { client, calls } = clientFor({ 'POST /api/v1/libraries': () => json(201, films) });
    expect(await addLibrary(client, { name: ' Films ', folder: ' /mnt/media/films ', type: '' })).toEqual(films);
    expect(calls[0]!.body).toEqual({ name: 'Films', folders: ['/mnt/media/films'] });
  });

  it('sends the type picked', async () => {
    const { client, calls } = clientFor({ 'POST /api/v1/libraries': () => json(201, films) });
    await addLibrary(client, { name: 'Shows', folder: '/tv', type: 'shows' });
    expect(calls[0]!.body).toEqual({ name: 'Shows', folders: ['/tv'], content_type: 'shows' });
    // Only the server's own types are ever sent.
    await addLibrary(client, { name: 'Odd', folder: '/odd', type: 'holograms' });
    expect(calls[1]!.body).toEqual({ name: 'Odd', folders: ['/odd'] });
  });

  it('throws the server refusal for sayAddError', async () => {
    const { client } = clientFor({ 'POST /api/v1/libraries': () => problem(409, 'LIBRARY.FOLDER_IN_USE', 'In use') });
    await expect(addLibrary(client, { name: 'Films', folder: '/f', type: '' })).rejects.toMatchObject({ status: 409 });
  });

  it("offers detection first, then the server's types", () => {
    expect(CONTENT_CHOICES.map((c) => c.value)).toEqual(['', 'movies', 'shows', 'music', 'photos']);
  });
});

describe('sayAddError: the server refusal, beside its field', () => {
  it('a folder that does not exist or cannot be read', () => {
    expect(sayAddError(fieldProblem('folders[0]', 'LIBRARY.FOLDER_UNREADABLE'))).toEqual({
      folder:
        "The server can't find that folder, or isn't allowed to read it. Check the path is typed exactly as the server sees it, and that the server's account may read the folder.",
    });
  });

  it('a file, a relative path, and a path that is not text', () => {
    expect(sayAddError(fieldProblem('folders[0]', 'LIBRARY.NOT_A_FOLDER')).folder).toBe('That path is a file, not a folder. Type the folder that holds the files.');
    expect(sayAddError(fieldProblem('folders[0]', 'LIBRARY.FOLDER_NOT_ABSOLUTE')).folder).toMatch(/^Type the full path, from the top/);
    expect(sayAddError(fieldProblem('folders[0]', 'LIBRARY.FOLDER_NOT_UNICODE')).folder).toMatch(/can't store that folder's path/);
    // A code added later still lands on the field, in the server's own words.
    expect(sayAddError(fieldProblem('folders[0]', 'LIBRARY.SOMETHING_NEW', 'A new reason.')).folder).toBe('A new reason.');
  });

  it('a folder already in a library, a name too long, and a refusal', () => {
    expect(sayAddError(new ApiProblem(409, undefined)).folder).toBe('That folder already belongs to a library. Each folder can be in one library only.');
    expect(sayAddError(fieldProblem('name', 'REQUEST.OUT_OF_RANGE'))).toEqual({ name: 'Give the library a shorter name.' });
    expect(sayAddError(new ApiProblem(403, undefined)).form).toMatch(/can't add libraries/);
  });

  it('anything else is said for the whole form', () => {
    expect(sayAddError(new ApiProblem(500, undefined)).form).toBe("The server couldn't add the library (500). Try again.");
    expect(sayAddError(new TypeError('Failed to fetch')).form).toBe("Couldn't reach the server. Check the connection and try again.");
  });
});
