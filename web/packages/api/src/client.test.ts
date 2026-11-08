import { describe, expect, it } from 'vitest';
import {
  ApiProblem,
  createApiClient,
  speaksOurDocument,
  specVersion,
  startPlayback,
  type PlaybackAnswer,
  type Problem,
} from './index';

/** A fetch that records each request and answers with the next canned response. */
function fakeFetch(...answers: Response[]) {
  const seen: Request[] = [];
  const fetch = async (input: RequestInfo | URL, init?: RequestInit) => {
    seen.push(new Request(input, init));
    const next = answers.shift();
    if (!next) throw new Error('no answer left');
    return next;
  };
  return { fetch: fetch as typeof globalThis.fetch, seen };
}

const json = (status: number, body: unknown, headers: Record<string, string> = {}) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'content-type': 'application/json', ...headers },
  });

const answer = {
  status: 'ready',
  plan: {},
  reasons: [],
  alternatives: [],
  decision_rules_version: 1,
} as unknown as PlaybackAnswer;

const problem: Problem = {
  type: 'about:blank',
  title: "This server doesn't know that version of the capability report.",
  status: 400,
  code: 'PLAYBACK.CAPS_VERSION_UNKNOWN',
  retryable: false,
  correlation_id: 'c1',
};

const body = { file_id: 'file_1', capabilities: { schema_version: 3, surface: 'web' } };

describe('createApiClient', () => {
  it('sends the access token as a bearer header, read fresh each time', async () => {
    let token = 'first';
    const { fetch, seen } = fakeFetch(json(200, { items: [] }), json(200, { items: [] }));
    const client = createApiClient({ baseUrl: 'http://127.0.0.1:1/', fetch, accessToken: () => token });
    await client.GET('/api/v1/libraries');
    token = 'second';
    await client.GET('/api/v1/libraries');
    expect(seen.map((r) => r.url)).toEqual([
      'http://127.0.0.1:1/api/v1/libraries',
      'http://127.0.0.1:1/api/v1/libraries',
    ]);
    expect(seen.map((r) => r.headers.get('authorization'))).toEqual(['Bearer first', 'Bearer second']);
  });

  it('sends no authorization header when there is no token', async () => {
    const { fetch, seen } = fakeFetch(json(200, {}));
    const client = createApiClient({ baseUrl: 'http://127.0.0.1:1', fetch, accessToken: () => undefined });
    await client.GET('/.well-known/server');
    expect(seen[0]?.headers.has('authorization')).toBe(false);
  });

  it('fills path parameters', async () => {
    const { fetch, seen } = fakeFetch(new Response(null, { status: 204 }));
    const client = createApiClient({ baseUrl: 'http://127.0.0.1:1', fetch });
    await client.DELETE('/api/v1/playback/sessions/{session_id}', {
      params: { path: { session_id: 'ses_1' } },
    });
    expect(seen[0]?.method).toBe('DELETE');
    expect(seen[0]?.url).toBe('http://127.0.0.1:1/api/v1/playback/sessions/ses_1');
  });
});

describe('startPlayback', () => {
  it('posts the request as JSON and reads a started session from 201', async () => {
    const { fetch, seen } = fakeFetch(
      json(201, answer, { location: '/api/v1/playback/sessions/ses_1' }),
    );
    const client = createApiClient({ baseUrl: 'http://127.0.0.1:1', fetch });
    const result = await startPlayback(client, body);
    expect(result).toEqual({ started: true, answer, location: '/api/v1/playback/sessions/ses_1' });
    const request = seen[0]!;
    expect(request.method).toBe('POST');
    expect(request.url).toBe('http://127.0.0.1:1/api/v1/playback/sessions');
    expect(request.headers.get('content-type')).toContain('application/json');
    expect(await request.json()).toEqual(body);
  });

  it('reads 200 as "nothing can play", not as an error', async () => {
    const { fetch } = fakeFetch(json(200, answer));
    const client = createApiClient({ baseUrl: 'http://127.0.0.1:1', fetch });
    expect(await startPlayback(client, body)).toEqual({ started: false, answer });
  });

  it('throws the problem document for an error, keeping its code', async () => {
    const { fetch } = fakeFetch(
      new Response(JSON.stringify(problem), {
        status: 400,
        headers: { 'content-type': 'application/problem+json' },
      }),
    );
    const client = createApiClient({ baseUrl: 'http://127.0.0.1:1', fetch });
    const error = await startPlayback(client, body).catch((e: unknown) => e);
    expect(error).toBeInstanceOf(ApiProblem);
    expect((error as ApiProblem).status).toBe(400);
    expect((error as ApiProblem).problem?.code).toBe('PLAYBACK.CAPS_VERSION_UNKNOWN');
  });

  it('throws with no problem when the error has no body', async () => {
    const { fetch } = fakeFetch(new Response('', { status: 502 }));
    const client = createApiClient({ baseUrl: 'http://127.0.0.1:1', fetch });
    const error = await startPlayback(client, body).catch((e: unknown) => e);
    expect(error).toBeInstanceOf(ApiProblem);
    expect((error as ApiProblem).status).toBe(502);
    expect((error as ApiProblem).problem).toBeUndefined();
  });
});

describe('speaksOurDocument', () => {
  it('is true only for the exact document version', () => {
    expect(speaksOurDocument({ spec_version: specVersion })).toBe(true);
    expect(speaksOurDocument({ spec_version: `${specVersion}.1` })).toBe(false);
  });
});
