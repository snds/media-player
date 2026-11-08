// WEB-072: the rules of "Manage libraries", without a DOM.
import { ApiProblem, createApiClient } from '@web/api';
import { describe, expect, it } from 'vitest';
import { fakeFetch, films, json } from './fake-server';
import { browseFolders, inUseNote, placeName, sayBrowseError, upLabel } from './folder-browser';
import {
  addFolder,
  checkName,
  DELETE_GOES,
  DELETE_KEPT,
  deleteLibrary,
  detectedLine,
  foldersCount,
  itemCountLine,
  lastScanLine,
  readLibraries,
  removeFolder,
  sayAddFolderError,
  sayDeleteError,
  sayEditError,
  sayListError,
  sayRemoveFolderError,
  sayScanError,
  scanNow,
  scanStarted,
  TAKE_OUT_NOTE,
  TYPE_CHANGE_NOTE,
  typeName,
  updateLibrary,
  when,
} from './libraries';

const client = (routes: Parameters<typeof fakeFetch>[0]) => {
  const server = fakeFetch(routes);
  return { client: createApiClient({ baseUrl: 'http://127.0.0.1:8096', accessToken: () => 'tok', fetch: server.fetch }), calls: server.calls };
};

describe('WEB-072: Manage libraries rules', () => {
  it('reads every page of libraries, not only the first', async () => {
    let page = 0;
    const t = client({
      'GET /api/v1/libraries': () =>
        ++page === 1 ? json(200, { items: [films], next_cursor: 'c1' }) : json(200, { items: [{ ...films, id: 'lib_2', name: 'Shows' }], next_cursor: null }),
    });
    expect((await readLibraries(t.client)).map((l) => l.name)).toEqual(['Films', 'Shows']);
    expect(t.calls.map((c) => c.path)).toEqual(['/api/v1/libraries?limit=200', '/api/v1/libraries?limit=200&cursor=c1']);
  });

  it('Scan now posts to that library’s scan route, and throws the server’s refusal', async () => {
    const t = client({
      'POST /api/v1/libraries/lib_1/scan': () =>
        json(202, { id: 'job_1', kind: 'library.scan', state: 'queued', attempts: 0, created_at: '2026-11-08T00:00:00Z' }),
    });
    await scanNow(t.client, 'lib_1');
    expect(t.calls).toMatchObject([{ method: 'POST', path: '/api/v1/libraries/lib_1/scan' }]);
    const gone = client({});
    await expect(scanNow(gone.client, 'lib_x')).rejects.toBeInstanceOf(ApiProblem);
  });

  it('names each type in words, and a type it does not know as not worked out', () => {
    expect(['movies', 'shows', 'music', 'photos', 'unknown', 'holograms'].map(typeName)).toEqual([
      'Films',
      'TV shows',
      'Music',
      'Photos',
      'Not worked out',
      'Not worked out',
    ]);
  });

  it('says what the server found in a folder, how sure it is, and when part of it looks different', () => {
    expect(detectedLine({ detected_content_type: 'movies', detected_confidence_pct: 96, is_mixed: false })).toBe('Looks like films (96% sure).');
    expect(detectedLine({ detected_content_type: 'shows', detected_confidence_pct: 61, is_mixed: true })).toBe(
      'Looks like tv shows (61% sure). Some of it looks like something else.',
    );
    expect(detectedLine({ detected_content_type: 'unknown', detected_confidence_pct: 0, is_mixed: false })).toBe("The server couldn't tell what this folder holds.");
    expect(detectedLine({ detected_content_type: 'photos', detected_confidence_pct: 140, is_mixed: false })).toBe('Looks like photos (100% sure).');
  });

  it('counts folders in words', () => {
    expect([0, 1, 2, 1200].map(foldersCount)).toEqual(['0 folders', '1 folder', '2 folders', '1,200 folders']);
  });

  it('says a scan started, by name', () => {
    expect(scanStarted('Films')).toBe('Scanning Films now. Progress shows under it.');
  });

  it('says why Scan now did not start, in words that say what to do', () => {
    expect(sayScanError(new TypeError('fetch failed'))).toBe("Couldn't reach the server. Check the connection and try again.");
    expect(sayScanError(new ApiProblem(404, undefined))).toBe("This library isn't on the server any more. It may have been removed elsewhere.");
    expect(sayScanError(new ApiProblem(403, undefined))).toBe("This account can't scan libraries. Ask the person who runs this server.");
    expect(sayScanError(new ApiProblem(429, undefined))).toBe('The server is busy. Wait a moment and try again.');
    expect(sayScanError(new ApiProblem(500, undefined))).toBe("The server couldn't start the scan (500). Try again.");
    expect(sayListError(new ApiProblem(500, undefined))).toBe("The server couldn't list the libraries (500). Try again.");
    expect(sayListError(new TypeError('x'))).toMatch(/^Couldn't reach the server/);
  });
});

const problemWith = (status: number, errors: { field: string; code: string }[] = [], code = 'REQUEST.INVALID') =>
  new ApiProblem(status, { type: 'urn:x', title: 'A field is invalid.', status, code, retryable: false, correlation_id: 'req_1', errors });

describe('WEB-072: changing a library (SRV-040), the rules', () => {
  it('rename or new type is a PATCH with only what changes', async () => {
    const t = client({ 'PATCH /api/v1/libraries/lib_1': (_r, body) => json(200, { ...films, ...(body as object) }) });
    expect((await updateLibrary(t.client, 'lib_1', { name: 'Movies' })).name).toBe('Movies');
    await updateLibrary(t.client, 'lib_1', { content_type: 'shows' });
    expect(t.calls.map((c) => [c.method, c.path, c.body])).toEqual([
      ['PATCH', '/api/v1/libraries/lib_1', { name: 'Movies' }],
      ['PATCH', '/api/v1/libraries/lib_1', { content_type: 'shows' }],
    ]);
  });

  it('adds a folder by its trimmed path, takes one out by its ID, and deletes a library', async () => {
    const t = client({
      'POST /api/v1/libraries/lib_1/folders': () => json(201, films),
      'DELETE /api/v1/libraries/lib_1/folders/fld_2': () => json(200, films),
      'DELETE /api/v1/libraries/lib_1': () => new Response(null, { status: 204 }),
    });
    await addFolder(t.client, 'lib_1', '  /srv/more ');
    await removeFolder(t.client, 'lib_1', 'fld_2');
    await deleteLibrary(t.client, 'lib_1');
    expect(t.calls.map((c) => [c.method, c.path, c.body])).toEqual([
      ['POST', '/api/v1/libraries/lib_1/folders', { path: '/srv/more' }],
      ['DELETE', '/api/v1/libraries/lib_1/folders/fld_2', undefined],
      ['DELETE', '/api/v1/libraries/lib_1', undefined],
    ]);
    // A refusal is thrown, for the screen to word.
    const gone = client({});
    await expect(deleteLibrary(gone.client, 'lib_x')).rejects.toMatchObject({ status: 404 });
    await expect(removeFolder(gone.client, 'lib_x', 'fld_1')).rejects.toBeInstanceOf(ApiProblem);
  });

  it('checks a name before asking', () => {
    expect(checkName('  ')).toBe('Give the library a name, such as Films.');
    expect(checkName('x'.repeat(201))).toBe('Give the library a shorter name: 200 characters at most.');
    expect(checkName(' Films ')).toBeUndefined();
  });

  it('words each refusal, beside the control it is about', () => {
    expect(sayEditError(problemWith(400, [{ field: 'name', code: 'REQUEST.OUT_OF_RANGE' }]))).toEqual({ name: 'Give the library a name of 1 to 200 characters.' });
    expect(sayEditError(new ApiProblem(404, undefined))).toEqual({ form: "This library isn't on the server any more. It may have been deleted elsewhere." });
    expect(sayEditError(new TypeError('x')).form).toMatch(/^Couldn't reach the server/);

    expect(sayAddFolderError(problemWith(409, [], 'LIBRARY.FOLDER_IN_USE'))).toEqual({
      folder: 'That folder already belongs to a library. Each folder can be in one library only.',
    });
    expect(sayAddFolderError(problemWith(400, [{ field: 'path', code: 'LIBRARY.FOLDER_UNREADABLE' }])).folder).toMatch(/^The server can't find that folder/);
    expect(sayAddFolderError(problemWith(400, [{ field: 'path', code: 'REQUEST.OUT_OF_RANGE' }]))).toEqual({
      folder: 'This library has as many folders as it can hold. Take one out first.',
    });
    expect(sayAddFolderError(new ApiProblem(404, undefined)).form).toMatch(/isn't on the server any more/);

    // The last folder: the server's 409, in plain words that say what to do instead.
    expect(sayRemoveFolderError(problemWith(409, [], 'REQUEST.NOT_ALLOWED'))).toBe(
      "This is the library's only folder, and a library keeps at least one. Add another folder first, or delete the whole library instead.",
    );
    expect(sayRemoveFolderError(new ApiProblem(404, undefined))).toBe("This folder isn't in the library any more. It may have been taken out elsewhere.");
    expect(sayDeleteError(new ApiProblem(404, undefined))).toBe("This library isn't on the server any more. It may have been deleted elsewhere.");
    expect(sayDeleteError(new ApiProblem(403, undefined))).toBe("This account can't delete libraries. Ask the person who runs this server.");
    expect(sayDeleteError(new ApiProblem(500, undefined))).toBe("The server couldn't delete the library (500). Try again.");
  });

  it('the confirmations say what the routes say: nothing on disk is touched, and watch history is kept', () => {
    expect(DELETE_GOES).toContain('Nothing on disk is touched');
    expect(DELETE_KEPT).toMatch(/^Watch history is kept\./);
    expect(DELETE_KEPT).toContain("Details typed by hand and locks don't come back.");
    expect(TAKE_OUT_NOTE).toContain('their films and episodes stay, with their details and watch history');
    expect(TYPE_CHANGE_NOTE).toContain('with a scan that starts at once');
  });

  it('counts films and shows in words for the type, and shows nothing when the server gave no count', () => {
    expect(itemCountLine(120, 'movies')).toBe('120 films');
    expect(itemCountLine(1, 'movies')).toBe('1 film');
    expect(itemCountLine(0, 'shows')).toBe('No shows yet');
    expect(itemCountLine(1200, 'unknown')).toBe('1,200 films and shows');
    expect(itemCountLine(undefined, 'movies')).toBeUndefined();
    expect(itemCountLine(null, 'movies')).toBeUndefined();
  });

  it("says how a library's newest scan went, and when", () => {
    const now = Date.parse('2026-11-08T12:00:00Z');
    const job = { id: 'job_1', kind: 'library.scan', attempts: 1, created_at: '2026-11-08T10:00:00Z' };
    expect(lastScanLine(undefined, now)).toBe('Not scanned yet.');
    expect(lastScanLine({ ...job, state: 'queued' }, now)).toBe('A scan is waiting to start.');
    expect(lastScanLine({ ...job, state: 'running', started_at: '2026-11-08T11:59:30Z' }, now)).toBe('A scan is running, started just now.');
    expect(lastScanLine({ ...job, state: 'succeeded', finished_at: '2026-11-08T11:48:00Z' }, now)).toBe('Last scan finished 12 min ago.');
    expect(lastScanLine({ ...job, state: 'failed', finished_at: '2026-11-08T09:00:00Z' }, now)).toBe('The last scan failed 3 h ago. Scan now to try again.');
    expect(lastScanLine({ ...job, state: 'succeeded', finished_at: '2026-11-01T12:00:00Z' }, now)).toBe('Last scan finished on 1 Nov 2026.');
    expect(lastScanLine({ ...job, state: 'unknown' }, now)).toBe("The server doesn't know how the last scan went.");
    expect(when('not a time', now)).toBe("at a time the server didn't give");
  });
});

describe('WEB-072: the server folder browser, the rules', () => {
  it('asks for the starting places with no path, and for a folder by its path', async () => {
    const t = client({ 'GET /api/v1/admin/folders': () => json(200, { folders: [], truncated: false }) });
    await browseFolders(t.client);
    await browseFolders(t.client, '/srv/media films');
    expect(t.calls.map((c) => c.path)).toEqual(['/api/v1/admin/folders', '/api/v1/admin/folders?path=%2Fsrv%2Fmedia%20films']);
  });

  it('names where it is, where Up goes, and which library a folder is in', () => {
    expect(placeName({})).toBe("The server's starting places");
    expect(placeName({ path: '/srv/media' })).toBe('/srv/media');
    expect(upLabel({})).toBeUndefined();
    expect(upLabel({ path: '/srv/media' })).toBe('Up to the starting places');
    expect(upLabel({ path: '/srv/media/Films', parent: '/srv/media' })).toBe('Up to /srv/media');
    expect(inUseNote({}, () => 'Films')).toBeUndefined();
    expect(inUseNote({ library_id: 'lib_1' }, () => 'Films')).toBe('Already in Films');
    expect(inUseNote({ library_id: 'lib_1' }, () => undefined)).toBe('Already in a library');
  });

  it("words the server's refusals", () => {
    expect(sayBrowseError(problemWith(400, [{ field: 'path', code: 'REQUEST.NOT_ALLOWED' }]))).toMatch(/^The server only shows folders inside the places/);
    expect(sayBrowseError(problemWith(400, [{ field: 'path', code: 'LIBRARY.FOLDER_UNREADABLE' }]))).toBe("The server can't open that folder, or isn't allowed to read it.");
    expect(sayBrowseError(new ApiProblem(403, undefined))).toMatch(/^This account can't browse/);
    expect(sayBrowseError(new TypeError('x'))).toMatch(/^Couldn't reach the server/);
    expect(sayBrowseError(new ApiProblem(500, undefined))).toBe("The server couldn't list its folders (500). Try again.");
  });
});
