// WEB-072: the rules of "Manage libraries", without a DOM.
import { ApiProblem, createApiClient } from '@web/api';
import { describe, expect, it } from 'vitest';
import { fakeFetch, films, json } from './fake-server';
import { detectedLine, foldersCount, readLibraries, sayListError, sayScanError, scanNow, scanStarted, typeName } from './libraries';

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
