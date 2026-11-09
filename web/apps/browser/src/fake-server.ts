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

/** A profile as the server shows it. `kids` makes it a child's, with a ceiling of 10. */
export function profile(id = 'prf_1', name = 'Sam', kids = false, userId = 'usr_1'): components['schemas']['Profile'] {
  return {
    id,
    sync_id: 1,
    user_id: userId,
    name,
    is_primary: id === 'prf_1',
    is_child: kids,
    all_libraries: !kids,
    can_download: !kids,
    is_remote_allowed: true,
    has_pin: false,
    created_at: '2026-11-07T00:00:00Z',
    ...(kids ? { rating_ceiling_age: 10 } : {}),
  };
}

/** The session for a sign-in bound to `profileId`. Only the fields the app reads are filled in properly. */
export const session = (profileId = 'prf_1', userId = 'usr_1', bound = profile(profileId, profileId === 'prf_1' ? 'Sam' : profileId)) =>
  ({
    user_id: userId,
    account_role: 'owner',
    effective_role: 'owner',
    device_id: 'dev_1',
    device_access: 'full',
    sync_device_ids: [1],
    permissions: [],
    outside_time_window: false,
    profile: bound,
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

type Item = components['schemas']['Item'];
type ItemDetail = components['schemas']['ItemDetail'];

/** An item as the items route lists it. The clip's film unless told otherwise. */
export function item(overrides: Partial<Item> = {}): Item {
  return {
    id: 'itm_1',
    kind: 'movie',
    library_id: 'lib_1',
    title: 'Clip film',
    sort_title: 'clip film',
    year: 2001,
    content_rating: 'US:G',
    rating_min_age: 0,
    match_source: 'nfo',
    match_confidence_pct: 95,
    created_at: '2026-11-07T00:00:00Z',
    updated_at: '2026-11-07T00:00:00Z',
    ...overrides,
  };
}

/** An item's page: the item, with `files` as its versions. A film with the clip unless told otherwise. */
export function detail(base: Item = item(), files: MediaFile[] = [{ ...clip, item_id: base.id }]): ItemDetail {
  return { ...base, files, fields: [], external_ids: [] };
}

/** Home's rails. Empty unless given. */
export function rails(over: Partial<components['schemas']['Home']> = {}): components['schemas']['Home'] {
  return { continue_watching: [], next_up: [], recently_added: [], ...over };
}

/** Search results: films, shows and episodes. */
export function results(movies: Item[] = [], shows: Item[] = [], episodes: Item[] = []): components['schemas']['SearchResults'] {
  return { movies: { items: movies }, shows: { items: shows }, episodes: { items: episodes } };
}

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

/** A sign-in answer as the server sends it when it sets the cookie: access token `tok-n`, no refresh token. */
export function accessOnly(n: number): components['schemas']['TokenSet'] {
  const set: Partial<components['schemas']['TokenSet']> = { ...tokens, access_token: `tok-${n}` };
  delete set.refresh_token;
  return set as components['schemas']['TokenSet'];
}

/**
 * The server's side of the sign-in cookie (WEB-105), with the browser's cookie jar folded in: `jar` is what
 * the browser would hold. Sign-in with `X-Token-Transport` sets it; a refresh with the header and no body
 * swaps it for the next one; sign-out with the header and no bearer token clears it. Answers hand out
 * `tok-1`, `tok-2`, …, and a refresh numbers on from the cookie it swaps. `refreshes` lists the cookie each
 * refresh used. Pass `routes` to replace any answer; the jar keeps working for the others. Several "tabs"
 * or "reloads" share one by passing the same jar. Like the real server, every cookie answer says
 * `shared_computer`, read from how the cookie is kept; `{ sharedFlag: false }` plays a server from before
 * the field.
 */
export function cookieServer(
  routes: Record<string, Handler> = {},
  jar: { value?: string | undefined; keep?: string | undefined } = {},
  options: { sharedFlag?: boolean } = {},
) {
  const flag = () => (options.sharedFlag === false ? {} : { shared_computer: jar.keep === 'session-cookie' });
  let next = 1;
  const refreshes: string[] = [];
  const server = fakeFetch({
    'POST /api/v1/auth/password': (request) => {
      const keep = request.headers.get('x-token-transport');
      const n = next++;
      if (!keep) return json(200, { ...tokens, access_token: `tok-${n}`, refresh_token: `mpr_${n}` });
      jar.value = `mpr_${n}`;
      jar.keep = keep;
      return json(200, { ...accessOnly(n), ...flag() });
    },
    'POST /api/v1/auth/refresh': (request, body) => {
      if (!request.headers.get('x-token-transport') || body !== undefined) return problem(400, 'REQUEST.INVALID', 'Not a cookie refresh');
      if (!jar.value) return problem(401, 'AUTH.TOKEN_INVALID', 'Not signed in');
      refreshes.push(jar.value);
      // Numbered on from the cookie, so a "reload" with a new fake but the same jar carries on counting.
      const n = Number(jar.value.slice('mpr_'.length)) + 1;
      jar.value = `mpr_${n}`;
      return json(200, { ...accessOnly(n), ...flag() });
    },
    'POST /api/v1/auth/sign-out': (request) => {
      if (request.headers.get('x-token-transport') && !request.headers.get('authorization')) jar.value = undefined;
      return new Response(null, { status: 204 });
    },
    ...routes,
  });
  return { ...server, jar, refreshes };
}

/** A fetch that answers from `routes`, keyed `METHOD /path`, and records every request. */
export function fakeFetch(routes: Record<string, Handler>) {
  const calls: { method: string; path: string; authorization: string | null; transport: string | null; body: unknown }[] = [];
  const fetchFn = async (input: RequestInfo | URL, init?: RequestInit): Promise<Response> => {
    const request = input instanceof Request ? input : new Request(input, init);
    const url = new URL(request.url);
    const text = request.method === 'GET' || request.method === 'DELETE' ? '' : await request.text();
    const body = text ? JSON.parse(text) : undefined;
    calls.push({
      method: request.method,
      path: url.pathname + url.search,
      authorization: request.headers.get('authorization'),
      transport: request.headers.get('x-token-transport'),
      body,
    });
    const handler = routes[`${request.method} ${url.pathname}`];
    return handler ? handler(request, body) : problem(404, 'NOT_FOUND', 'Not found');
  };
  return { fetch: fetchFn as typeof globalThis.fetch, calls };
}

/**
 * A device waiting in the pairing queue (WEB-039, SRV-039): an Apple TV that asked at 11:58 and runs out at
 * 12:08 on 8 November 2026, with no other device of its name, unless told otherwise.
 */
export function pairingRequest(over: Partial<components['schemas']['PairingRequest']> = {}): components['schemas']['PairingRequest'] {
  return {
    id: 'pair_1',
    device_name: 'Living Room TV',
    platform: 'tvos',
    model: 'Apple TV 4K',
    address: '192.168.1.40',
    user_code: 'BCDF-GHJK',
    requested_at: '2026-11-08T11:58:00Z',
    expires_at: '2026-11-08T12:08:00Z',
    same_name_count: 0,
    advice_code: 'DEVICE.ONLY_APPROVE_WHAT_YOU_CAN_SEE',
    ...over,
  };
}

/** A playback session as the admin list shows it (WEB-076): direct play of the clip on another device, unless told otherwise. */
export function sessionSummary(over: Partial<components['schemas']['PlaybackSessionSummary']> = {}): components['schemas']['PlaybackSessionSummary'] {
  return {
    id: 'ses_1',
    user_id: 'usr_1',
    profile_id: 'prf_1',
    device_id: 'dev_2',
    file_id: 'file_1',
    started_at: '2026-11-08T10:00:00Z',
    runs_ffmpeg: false,
    position_ms: 0,
    play_state: 'not_reported',
    ...over,
  };
}
