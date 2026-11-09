// The app's side of the server, kept apart from the screens so its rules test without a DOM: signing in,
// reading libraries and files, starting playback with this browser's report, and choosing what the player
// opens from the answer.
import {
  ApiProblem,
  createApiClient,
  startPlayback,
  type ApiClient,
  type components,
  type Library,
  type MediaFile,
  type PlaybackAnswer,
  type StartPlaybackResult,
} from '@web/api';
import type { DeviceCaps } from '@web/capabilities';
import type { CacheScope } from '@web/data';
import type { MediaRef } from '@web/player';
import { ChannelRefused } from './live-channel';

type TokenSet = components['schemas']['TokenSet'];
export type Profile = components['schemas']['Profile'];

/** How the app names itself in the server's device list. */
export const DEVICE_NAME = 'Web browser';
export const PLATFORM = 'web';

/**
 * How often a start is tried while the server is still testing what it can do, a second apart. The
 * client doesn't see the `Retry-After` header, so it asks every second for up to a minute.
 */
export const STILL_TESTING_TRIES = 60;
const WAIT_MS = 1000;

export interface Connection {
  /** The server's origin. The app is served from it, so this is the page's own origin. */
  origin: string;
  client: ApiClient;
  token: () => string | undefined;
}

/** A client for this origin with a token set by hand, for the e2e's own calls. The app uses SessionKeeper. */
export function connect(origin: string, fetchFn?: typeof globalThis.fetch): Connection & { setToken(t: string | undefined): void } {
  let token: string | undefined;
  const client = createApiClient({ baseUrl: origin, accessToken: () => token, ...(fetchFn ? { fetch: fetchFn } : {}) });
  return { origin, client, token: () => token, setToken: (t) => (token = t) };
}

/** Throws the server's problem as an ApiProblem, so callers can branch on its status and code. */
export function fail(response: Response, error: unknown): never {
  const problem = error && typeof error === 'object' && 'title' in error ? (error as ApiProblem['problem']) : undefined;
  throw new ApiProblem(response.status, problem);
}

/**
 * Signs in with a password. `headers` is for the app's `X-Token-Transport` (see session.ts). `profileId`
 * binds this device to one of the account's profiles; without it the server binds the main one. Moving a
 * signed-in device to another profile is `switchProfile` (SRV-037), not a new sign-in.
 */
export async function signIn(
  client: ApiClient,
  username: string,
  password: string,
  headers: Record<string, string> = {},
  profileId?: string,
): Promise<TokenSet> {
  const { data, error, response } = await client.POST('/api/v1/auth/password', {
    body: { username, password, device_name: DEVICE_NAME, platform: PLATFORM, ...(profileId ? { profile_id: profileId } : {}) },
    headers,
  });
  if (data) return data;
  return fail(response, error);
}

/**
 * Who this sign-in is, for the cache (WEB-011): the server's stable ID, the account and the profile. Saved
 * answers are kept apart by all three, so profiles never see each other's.
 */
export async function readScope(client: ApiClient): Promise<CacheScope> {
  return (await whoAmI(client)).scope;
}

/**
 * Who this sign-in is: its cache scope (see readScope), the profile the device is bound to, and what the
 * server says it may do here. Screens hide what isn't listed; the server refuses it anyway.
 */
export async function whoAmI(client: ApiClient): Promise<Who> {
  const [discovery, session] = await Promise.all([client.GET('/.well-known/server'), client.GET('/api/v1/auth/session')]);
  if (!discovery.data) return fail(discovery.response, discovery.error);
  if (!session.data) return fail(session.response, session.error);
  const profile = session.data.profile;
  return {
    scope: { serverId: discovery.data.server_id, userId: session.data.user_id, profileId: profile.id },
    profile,
    permissions: session.data.permissions,
    // An older server leaves it out: then nothing is known to be closed, and the routes still say so.
    outsideTimeWindow: session.data.outside_time_window === true,
  };
}

/** Who this sign-in is, as `whoAmI` reads it. */
export interface Who {
  scope: CacheScope;
  profile: Profile;
  permissions: string[];
  /** The profile is outside its viewing hours now (SRV-037): its content routes answer POLICY.OUTSIDE_TIME_WINDOW. */
  outsideTimeWindow: boolean;
}

/** The problem code a child's profile gets outside its viewing hours, on every content route (SRV-037). */
export const OUTSIDE_TIME_WINDOW = 'POLICY.OUTSIDE_TIME_WINDOW';

/** Whether a failure is the server saying the profile is outside its viewing hours. */
export function isOutsideHours(error: unknown): boolean {
  return error instanceof ApiProblem && error.status === 403 && error.problem?.code === OUTSIDE_TIME_WINDOW;
}

/**
 * How a profile switch ended (SRV-037). `wrong`: the PIN didn't match, or none was sent where one is needed.
 * `blocked`: a child's profile with no PIN, which can't be left this way. `locked`: too many wrong PINs;
 * `retryAfterSecs` is when the lock ends, if the server says. `busy`: the server's rate limit. `gone`: the
 * profile isn't on this account any more.
 */
export type SwitchOutcome =
  | { ok: true; profile: Profile }
  | { ok: false; why: 'wrong' | 'blocked' | 'gone' }
  | { ok: false; why: 'locked' | 'busy'; retryAfterSecs: number | undefined };

/**
 * Moves this device to another profile of its account, with a PIN where one is needed (SRV-037). The
 * device keeps its tokens, which name the new profile from the next request. Refusals a person can act on
 * come back as a `SwitchOutcome`; anything else throws, as every call does.
 */
export async function switchProfile(client: ApiClient, profileId: string, pin?: string): Promise<SwitchOutcome> {
  const { data, error, response } = await client.PUT('/api/v1/auth/session/profile', {
    body: { profile_id: profileId, ...(pin !== undefined ? { pin } : {}) },
  });
  if (data) return { ok: true, profile: data.profile };
  const code = error && typeof error === 'object' && 'code' in error ? (error as { code?: unknown }).code : undefined;
  if (response.status === 403 && code === 'AUTH.BAD_CREDENTIALS') return { ok: false, why: 'wrong' };
  if (response.status === 403 && code === 'AUTH.FORBIDDEN') return { ok: false, why: 'blocked' };
  if (response.status === 404) return { ok: false, why: 'gone' };
  if (response.status === 429) {
    const wait = Number(response.headers.get('retry-after'));
    const retryAfterSecs = Number.isFinite(wait) && wait > 0 ? wait : undefined;
    return { ok: false, why: code === 'AUTH.LOCKED' ? 'locked' : 'busy', retryAfterSecs };
  }
  return fail(response, error);
}

/**
 * The account's profiles this sign-in may see, page by page. The server decides: a child profile, or a
 * device bound to one profile, sees only its own, so a child never learns the other profiles' names.
 */
export async function listProfiles(client: ApiClient, userId: string): Promise<Profile[]> {
  const profiles: Profile[] = [];
  let cursor: string | undefined;
  for (;;) {
    const { data, error, response } = await client.GET('/api/v1/users/{user_id}/profiles', {
      params: { path: { user_id: userId }, query: { limit: 200, ...(cursor ? { cursor } : {}) } },
    });
    if (!data) return fail(response, error);
    profiles.push(...data.items);
    if (!data.next_cursor) return profiles;
    cursor = data.next_cursor;
  }
}

export async function listLibraries(client: ApiClient): Promise<Library[]> {
  const { data, error, response } = await client.GET('/api/v1/libraries');
  if (data) return data.items;
  return fail(response, error);
}

/** Every file in a library, page by page. */
/** One library's name, for a scan of a library this browser hasn't listed yet. Undefined when it can't be read. */
export async function libraryName(client: ApiClient, libraryId: string): Promise<string | undefined> {
  try {
    const { data } = await client.GET('/api/v1/libraries/{library_id}', { params: { path: { library_id: libraryId } } });
    return data?.name || undefined;
  } catch {
    return undefined;
  }
}

export async function listFiles(client: ApiClient, libraryId: string): Promise<MediaFile[]> {
  const files: MediaFile[] = [];
  let cursor: string | undefined;
  for (;;) {
    const { data, error, response } = await client.GET('/api/v1/libraries/{library_id}/files', {
      params: { path: { library_id: libraryId }, query: { limit: 200, ...(cursor ? { cursor } : {}) } },
    });
    if (!data) return fail(response, error);
    files.push(...data.items);
    if (!data.next_cursor) return files;
    cursor = data.next_cursor;
  }
}

type Item = components['schemas']['Item'];
type ItemDetail = components['schemas']['ItemDetail'];
type HomeRails = components['schemas']['Home'];
type SearchResults = components['schemas']['SearchResults'];
type SearchGroup = components['schemas']['SearchGroup'];
type SearchKind = 'movie' | 'show' | 'episode';

/**
 * A library's films and shows, or with `parentId` a show's seasons or a season's episodes, page by page.
 * Open to every signed-in profile: the server leaves out what its libraries and rating ceiling don't
 * allow, and a library it can't reach is a 404 (SRV-291).
 *
 * `onPage` hears what has come so far after each page but the last, so a long library can be shown while
 * the rest arrives. The route has no order but its own and no count, so a grid sorted by title needs
 * every page; the server sorting and counting would let the app ask only for what's on screen.
 */
export async function listItems(client: ApiClient, libraryId: string, parentId?: string, onPage?: (soFar: Item[]) => void): Promise<Item[]> {
  const items: Item[] = [];
  let cursor: string | undefined;
  for (;;) {
    const { data, error, response } = await client.GET('/api/v1/libraries/{library_id}/items', {
      params: { path: { library_id: libraryId }, query: { limit: 200, ...(parentId ? { parent_id: parentId } : {}), ...(cursor ? { cursor } : {}) } },
    });
    if (!data) return fail(response, error);
    items.push(...data.items);
    if (!data.next_cursor) return items;
    onPage?.([...items]);
    cursor = data.next_cursor;
  }
}

/** One item with its versions (the files that hold it). One the caller can't reach is a 404. */
export async function getItem(client: ApiClient, itemId: string): Promise<ItemDetail> {
  const { data, error, response } = await client.GET('/api/v1/items/{item_id}', { params: { path: { item_id: itemId } } });
  if (data) return data;
  return fail(response, error);
}

/** The home rails for this profile: continue watching, next up, recently added. */
export async function getHome(client: ApiClient): Promise<HomeRails> {
  const { data, error, response } = await client.GET('/api/v1/home', { params: { query: { per_rail: 20 } } });
  if (data) return data;
  return fail(response, error);
}

/**
 * A one-time ticket for the event channel (SRV-022, WEB-012), as the ws:// or wss:// URL to open on
 * `origin`. A 403 means this device may never open it, so ChannelRefused tells the caller to stop trying.
 * The URL carries the ticket: it is opened, never logged or kept.
 */
export async function eventTicketUrl(client: ApiClient, origin: string): Promise<string> {
  const { data, error, response } = await client.POST('/api/v1/events/tickets');
  if (!data) {
    if (response.status === 403) throw new ChannelRefused();
    return fail(response, error);
  }
  const url = new URL(data.url, origin);
  url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:';
  return url.toString();
}

/**
 * The first page of each group of results: films, shows and episodes this profile may see. The server
 * leaves out what the profile's libraries and rating ceiling don't allow (SRV-046); nothing is filtered
 * here. `signal` cancels the request when a newer search replaces it.
 */
export async function searchItems(client: ApiClient, q: string, signal?: AbortSignal, limit = 50): Promise<SearchResults> {
  const { data, error, response } = await client.GET('/api/v1/search', { params: { query: { q, limit } }, ...(signal ? { signal } : {}) });
  if (data) return data;
  return fail(response, error);
}

/** The next page of one group of results, from that group's `next_cursor`. */
export async function searchMore(
  client: ApiClient,
  q: string,
  kind: SearchKind,
  cursor: string,
  signal?: AbortSignal,
  limit = 200,
): Promise<SearchGroup> {
  const { data, error, response } = await client.GET('/api/v1/search', {
    params: { query: { q, kind, cursor, limit } },
    ...(signal ? { signal } : {}),
  });
  if (!data) return fail(response, error);
  const key = kind === 'movie' ? 'movies' : kind === 'show' ? 'shows' : 'episodes';
  return data[key];
}

/** A running time as `h:mm:ss`, or `m:ss` under an hour. */
function runningTime(ms: number): string {
  const total = Math.max(0, Math.round(ms / 1000));
  const [h, m, s] = [Math.floor(total / 3600), Math.floor((total % 3600) / 60), total % 60];
  const two = (n: number) => String(n).padStart(2, '0');
  return h > 0 ? `${h}:${two(m)}:${two(s)}` : `${m}:${two(s)}`;
}

/**
 * What to call a file on screen. Its name without its folders, for an admin, who gets its path. Anyone
 * else gets no path (SRV-291), so it's the item's title when the caller has one, or else a neutral label
 * from the container and running time. Nothing is made up to look like a path.
 */
export function fileName(
  file: Pick<MediaFile, 'relative_path'> & Partial<Pick<MediaFile, 'container' | 'duration_ms'>>,
  title?: string,
): string {
  const path = file.relative_path;
  if (path) return path.split(/[\\/]/).pop() || path;
  if (title) return title;
  const container = file.container?.split(',')[0];
  const details = [container, file.duration_ms != null ? runningTime(file.duration_ms) : undefined].filter(Boolean);
  return details.length ? `Video file (${details.join(', ')})` : 'Video file';
}

/**
 * Starts playback, sending this browser's report. A server that has only just started is still testing
 * what it can do, and says so with a 503 and `PLAYBACK.STILL_TESTING`; that is waited out.
 */
export async function start(
  client: ApiClient,
  fileId: string,
  capabilities: DeviceCaps,
  options: { sleep?: (ms: number) => Promise<void>; onWaiting?: () => void } = {},
): Promise<StartPlaybackResult> {
  const sleep = options.sleep ?? ((ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms)));
  for (let attempt = 1; ; attempt++) {
    try {
      return await startPlayback(client, { file_id: fileId, capabilities: capabilities as unknown as Record<string, never> });
    } catch (error) {
      const testing = error instanceof ApiProblem && error.status === 503 && error.problem?.code === 'PLAYBACK.STILL_TESTING';
      if (!testing || attempt >= STILL_TESTING_TRIES) throw error;
      options.onWaiting?.();
      await sleep(WAIT_MS);
    }
  }
}

/**
 * What the player opens. hls.js can send the bearer token with each request, so it gets `urls.play`.
 * Anything the element fetches by itself, native HLS or a plain file, can't send a header, so it gets
 * `urls.signed_play`, which needs none (SRV-223). The token never goes into a URL.
 *
 * Pass the token as a function and the header follows it: the access token is swapped every 15 minutes,
 * mid-film too, and hls.js reads the headers afresh for each request.
 */
export function mediaRefFor(
  answer: PlaybackAnswer,
  origin: string,
  engine: string,
  token: string | undefined | (() => string | undefined),
): MediaRef {
  const urls = answer.urls;
  if (!urls) throw new Error('This answer started nothing, so there is nothing to open.');
  const kind = urls.kind === 'hls' ? 'hls' : 'file';
  const absolute = (path: string) => new URL(path, origin).toString();
  const current = typeof token === 'function' ? token : () => token;
  if (kind === 'hls' && engine === 'mse' && current()) {
    const headers = {
      get authorization() {
        return `Bearer ${current() ?? ''}`;
      },
    };
    return { url: absolute(urls.play), kind, headers };
  }
  return { url: absolute(urls.signed_play), kind };
}

/** Stops the session on the server. Best effort: the server stops idle sessions by itself. */
export async function stopSession(client: ApiClient, answer: PlaybackAnswer): Promise<void> {
  const id = answer.session_id;
  if (!id) return;
  await client.DELETE('/api/v1/playback/sessions/{session_id}', { params: { path: { session_id: id } } }).catch(() => undefined);
}

/** Plain words for an error, for the screen: the problem's title, never its detail, which is for admins. */
export function sayError(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
