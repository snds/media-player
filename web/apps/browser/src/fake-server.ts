// A stand-in for the server's HTTP API, for tests of the app without a server. Answers are shaped as the
// generated types say. The real server is in the e2e test (web/e2e).
import type { components, Library, MediaFile, PlaybackAnswer } from '@web/api';

type Handler = (request: Request, body: unknown) => Response | Promise<Response>;

export const json = (status: number, body: unknown, headers: Record<string, string> = {}) =>
  new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json', ...headers } });

export const problem = (status: number, code: string, title: string) =>
  new Response(JSON.stringify({ type: `urn:mp:problem:${code}`, status, code, title, detail: 'for admins only', correlation_id: 'req_1' }), {
    status,
    headers: { 'content-type': 'application/problem+json' },
  });

export const tokens: components['schemas']['TokenSet'] = {
  access_token: 'tok-1',
  refresh_token: 'ref-1',
  token_type: 'bearer',
  access_expires_in_secs: 900,
  refresh_expires_in_secs: 86400,
  device_id: 'dev_1',
  sync_device_id: 1,
  profile_id: 'prf_1',
  profile_sync_id: 1,
};

export const discovery: components['schemas']['ServerDiscovery'] = {
  server_id: 'srv_1',
  name: 'Media server',
  version: '0.1',
  api_versions: ['v1'],
  spec_version: '1.0.0',
  auth_methods: ['password'],
};

/** The session for a sign-in bound to `profileId`. Only the fields the app reads are filled in properly. */
export const session = (profileId = 'prf_1', userId = 'usr_1') =>
  ({
    user_id: userId,
    account_role: 'owner',
    effective_role: 'owner',
    device_id: 'dev_1',
    device_access: 'full',
    sync_device_ids: [1],
    permissions: [],
    profile: { id: profileId },
  }) as unknown as components['schemas']['Session'];

export const films: Library = { id: 'lib_1', name: 'Films', content_type: 'movies', created_at: '2026-11-07T00:00:00Z', folders: [] };

export const clip: MediaFile = {
  id: 'file_1',
  folder_id: 'fld_1',
  relative_path: 'sub/clip.mkv',
  size_bytes: 1000,
  modified_at: '2026-11-07T00:00:00Z',
  probe_status: 'ok',
  is_missing: false,
  duration_ms: 6000,
  container: 'matroska,webm',
  streams: [
    { stream_index: 0, kind: 'video', codec: 'h264', width: 320, height: 180, is_default: true, is_forced: false },
    { stream_index: 1, kind: 'audio', codec: 'aac', channels: 2, is_default: true, is_forced: false },
  ],
};

export function answer(overrides: Partial<PlaybackAnswer> = {}): PlaybackAnswer {
  return {
    status: 'ready',
    session_id: 'ses_1',
    mode: 'direct_stream',
    plan: {
      delivery: 'DirectStream',
      video: 'Copy',
      audio: 'Copy',
      subtitles: 'Off',
      engine: 'mse',
      ladder_step: 2,
      expected: { picture: 'sdr', channels: 2, has_atmos: false },
    } as unknown as PlaybackAnswer['plan'],
    reasons: [],
    alternatives: [],
    decision_rules_version: 1,
    urls: {
      kind: 'hls',
      play: '/media/sessions/ses_1/master.m3u8',
      signed_play: '/media/sessions/ses_1/master.m3u8?sig=mps_A.B.C',
      signed_until_ms: 1,
      stop: '/api/v1/playback/sessions/ses_1',
    },
    ...overrides,
  } as PlaybackAnswer;
}

/** A fetch that answers from `routes`, keyed `METHOD /path`, and records every request. */
export function fakeFetch(routes: Record<string, Handler>) {
  const calls: { method: string; path: string; authorization: string | null; body: unknown }[] = [];
  const fetchFn = async (input: RequestInfo | URL, init?: RequestInit): Promise<Response> => {
    const request = input instanceof Request ? input : new Request(input, init);
    const url = new URL(request.url);
    const text = request.method === 'GET' || request.method === 'DELETE' ? '' : await request.text();
    const body = text ? JSON.parse(text) : undefined;
    calls.push({ method: request.method, path: url.pathname + url.search, authorization: request.headers.get('authorization'), body });
    const handler = routes[`${request.method} ${url.pathname}`];
    return handler ? handler(request, body) : problem(404, 'NOT_FOUND', 'Not found');
  };
  return { fetch: fetchFn as typeof globalThis.fetch, calls };
}
