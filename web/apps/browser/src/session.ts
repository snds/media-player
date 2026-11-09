// Staying signed in: the browser's side of the server's access and refresh tokens (SRV-035, WEB-105).
//
// - The refresh token is never seen by this code. The app asks for it as a cookie (`X-Token-Transport`),
//   so the server sets `mp_refresh` as `HttpOnly; Secure; SameSite=Strict`, sent only to the refresh and
//   sign-out paths, and leaves it out of the JSON. Script can't read it, which is what the threat model
//   asks for (TOK-3). An answer that still carries a refresh token is refused, so it is never kept.
// - The access token lives in memory only. It lasts 15 minutes; it is swapped before it runs out, and
//   again if the server still says AUTH.TOKEN_EXPIRED. Calls made while a swap is running wait for that
//   one swap, so there is never more than one at a time in a tab.
// - A reload, a new tab or a duplicated tab picks the sign-in up by asking for a swap: the cookie rides
//   along. Nothing about the sign-in is kept in sessionStorage, localStorage or IndexedDB.
// - A refresh token works once (the server rotates it), and every tab of this site shares the one
//   cookie. Two tabs swapping at the same moment would both send the same cookie, which looks like theft
//   and revokes the device. So every swap and every sign-out runs under one Web Lock for the whole site:
//   the next tab's swap starts only after the last one's new cookie has landed.
// - "This is a shared computer" asks for `session-cookie`: the browser drops the cookie when it closes.
//   The server says which kind a sign-in is in `shared_computer` on every sign-in and refresh answer, read
//   from the cookie itself, so even a reload knows. The app then keeps nothing on disk (WEB-011).
// - A token never goes into a URL, a log or storage.
import { ApiProblem, createApiClient, type ApiClient, type components } from '@web/api';
import type { CacheScope } from '@web/data';
import { signIn as signInWithPassword } from './server';

type TokenSet = components['schemas']['TokenSet'];

/** The request header that asks for the refresh token as a cookie, and lets refresh and sign-out read it. */
export const TRANSPORT_HEADER = 'X-Token-Transport';
/** How the browser keeps the cookie: for the refresh token's life, or until it closes (a shared computer). */
export type Keep = 'cookie' | 'session-cookie';
/** The Web Lock every swap and sign-out holds, across all of this site's tabs. */
export const REFRESH_LOCK = 'mp-refresh';
/** Where the stopgap kept the refresh token before the cookie (until 2026-11-07). Deleted on load. */
export const OLD_STORAGE_KEY = 'mp-session';
/** How long before the access token runs out it is swapped. */
export const REFRESH_EARLY_MS = 60_000;

/** Why a sign-in ended: signed out here, signed out from elsewhere, or the server no longer knows it. */
export type EndReason = 'signed-out' | 'revoked' | 'ended';

export type StorageLike = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;
export type LocksLike = Pick<LockManager, 'request'>;

export interface KeeperOptions {
  origin: string;
  fetch?: typeof globalThis.fetch | undefined;
  /** This tab's sessionStorage, only so the stopgap's old copy of a refresh token can be deleted. */
  storage?: StorageLike | undefined;
  /** navigator.locks. Without it, swaps in different tabs aren't kept apart. */
  locks?: LocksLike | undefined;
  now?: (() => number) | undefined;
  /** Runs `fn` after `ms`; returns a cancel. Defaults to setTimeout. */
  setTimer?: ((fn: () => void, ms: number) => () => void) | undefined;
  /**
   * Called once when a sign-in ends by anything other than `signOut()`: the device was revoked, or the
   * refresh token stopped working. `scope` is whose cache to delete.
   */
  onEnded?: (reason: EndReason, scope: CacheScope | undefined) => void;
  /**
   * Called after every sign-in and every refresh of a shared-computer sign-in (`sharedComputer` true),
   * including the refresh that picks a sign-in up after a reload. The app
   * deletes anything saved on disk, and saves nothing more.
   */
  onSharedComputer?: () => void;
}

/** The problem code of a 401, if the body says one. */
async function codeOf(response: Response): Promise<string | undefined> {
  try {
    const body = (await response.clone().json()) as { code?: unknown };
    return typeof body.code === 'string' ? body.code : undefined;
  } catch {
    return undefined;
  }
}

/** A refresh answer meaning the sign-in is over (as opposed to a server that's down or unreachable). */
function endReasonFor(problem: ApiProblem): EndReason | undefined {
  if (problem.status !== 401) return undefined;
  return problem.problem?.code === 'AUTH.TOKEN_REVOKED' ? 'revoked' : 'ended';
}

/** What the server says when it refuses this page the cookie: its origin checks failed. */
export class CookieRefused extends Error {
  constructor() {
    super("This page couldn't use its sign-in. Reload the page to try again.");
    this.name = 'CookieRefused';
  }
}

export class SessionKeeper {
  /** For routes that need a sign-in. Adds the bearer header, swaps the token when needed, retries once. */
  readonly client: ApiClient;
  /** For sign-in, refresh and sign-out, which take no bearer header. */
  readonly plain: ApiClient;
  readonly origin: string;

  private access: { token: string; expiresAt: number } | undefined;
  /** Who is signed in. Kept in memory only; a reload gets it again from a swap. */
  private current: { deviceId: string; scope?: CacheScope; keep?: Keep; shared?: boolean } | undefined;
  /** Moves on at every sign-in and every forgetting, so an answer for an older one is dropped. */
  private generation = 0;
  private refreshing: Promise<TokenSet> | undefined;
  private cancelTimer: (() => void) | undefined;
  private signingOut = false;
  private readonly fetchFn: typeof globalThis.fetch;
  private readonly now: () => number;
  private readonly setTimer: (fn: () => void, ms: number) => () => void;

  constructor(private readonly options: KeeperOptions) {
    this.origin = options.origin;
    this.fetchFn = options.fetch ?? ((input, init) => globalThis.fetch(input, init));
    this.now = options.now ?? Date.now;
    this.setTimer =
      options.setTimer ??
      ((fn, ms) => {
        const id = setTimeout(fn, ms);
        return () => clearTimeout(id);
      });
    this.plain = createApiClient({ baseUrl: options.origin, fetch: this.fetchFn });
    this.client = createApiClient({ baseUrl: options.origin, fetch: (input, init) => this.authFetch(input, init) });
    // The stopgap kept a refresh token here. Script could read it, so it goes, used or not.
    try {
      options.storage?.removeItem(OLD_STORAGE_KEY);
    } catch {
      // Storage refused: then nothing could have been saved there either.
    }
  }

  /** The current access token, for hls.js's header. Read it at each request: it changes. */
  token(): string | undefined {
    return this.access?.token;
  }

  /**
   * A fetch with this sign-in's bearer token, swapped when needed, just as `client` sends. For requests the
   * typed client doesn't make, such as a progress report with `keepalive` as the page goes (progress.ts).
   */
  authorizedFetch(input: RequestInfo | URL, init?: RequestInit): Promise<Response> {
    return this.authFetch(input, init);
  }

  get signedIn(): boolean {
    return this.current !== undefined;
  }

  get scope(): CacheScope | undefined {
    return this.current?.scope;
  }

  /** The device this sign-in is, while signed in. Not a secret: it names the event connection (WEB-012). */
  get deviceId(): string | undefined {
    return this.current?.deviceId;
  }

  /**
   * The server said, on the event channel, that this device was signed out (WEB-012): forget the sign-in
   * here and say so, as when a call is refused with AUTH.TOKEN_REVOKED. Nothing is sent: the server has
   * already ended it.
   */
  endedByServer(): void {
    if (this.current) this.end('revoked', true);
  }

  /** How this tab's sign-in keeps its cookie, if it signed in here. A reload doesn't know. */
  get keep(): Keep | undefined {
    return this.current?.keep;
  }

  /**
   * Whether this is a shared-computer sign-in. The server's word (`shared_computer`) when its last answer
   * gave one, which it does whenever the refresh token is in the cookie, even after a reload. Without it
   * (an older server), what this tab asked for at sign-in. Undefined when neither is known.
   */
  get sharedComputer(): boolean | undefined {
    return this.current?.shared;
  }

  /**
   * Signs in. `shared` is the shared-computer choice: the sign-in ends when the browser closes. `profileId`
   * binds one of the account's profiles; without it, the server binds the main one.
   *
   * Signing in while already signed in happens when a kids profile is left with the account password
   * instead of a PIN (WEB-036): the new sign-in makes a new device, and the old one is signed out once the
   * new one works. That sign-out carries the old device's bearer token and no transport header, so the
   * server leaves the cookie, which now holds the new refresh token, alone. Other switches move the device
   * with `switchProfile` and keep its tokens.
   */
  async signIn(username: string, password: string, shared = false, profileId?: string): Promise<TokenSet> {
    const keep: Keep = shared ? 'session-cookie' : 'cookie';
    const previous = this.current ? this.access?.token : undefined;
    // Under the lock, so a swap in another tab can't cross the new cookie being set.
    const data = await this.underLock(() => signInWithPassword(this.plain, username, password, { [TRANSPORT_HEADER]: keep }, profileId));
    this.forgetLocal();
    this.adopt(data, undefined, keep);
    if (previous) {
      // Best effort: if it fails, the old device's refresh token is in no cookie any more, so nobody can
      // use it, and it runs out by itself.
      await this.plain
        .POST('/api/v1/auth/sign-out', { headers: { authorization: `Bearer ${previous}` } })
        .catch(() => undefined);
    }
    return data;
  }

  /**
   * Picks up a sign-in after a reload or in a new tab, by swapping the cookie for a new pair. `none`: this
   * browser has no sign-in here. `ended`: it had one, but the server refused it (revoked, or run out).
   * Network failures, and a server that's down, throw, for a retry.
   */
  async resume(): Promise<{ result: 'resumed'; tokens: TokenSet } | { result: 'none' } | { result: 'ended'; reason: EndReason }> {
    try {
      return { result: 'resumed', tokens: await this.refreshNow(false) };
    } catch (error) {
      if (!(error instanceof ApiProblem)) throw error;
      const reason = endReasonFor(error);
      if (!reason) throw error;
      // No cookie at all, or one the server doesn't know: nobody was signed in, so there's nothing to say.
      if (error.problem?.code === 'AUTH.TOKEN_INVALID') return { result: 'none' };
      return { result: 'ended', reason };
    }
  }

  /** Remembers whose cache this sign-in uses, so every refresh keeps the same one. Memory only. */
  setScope(scope: CacheScope): void {
    if (!this.current) return;
    this.current = { ...this.current, scope };
  }

  /** Swaps the cookie for a new pair. Calls made meanwhile share this one swap. */
  refresh(): Promise<void> {
    return this.refreshNow(true).then(() => undefined);
  }

  /** Signs this device out on the server, which clears the cookie, then forgets it here. Best effort. */
  async signOut(): Promise<void> {
    this.signingOut = true;
    try {
      if (this.current) {
        // With the header and no bearer token, so the server reads the cookie and clears it too.
        await this.underLock(() => this.plain.POST('/api/v1/auth/sign-out', { headers: { [TRANSPORT_HEADER]: 'cookie' } })).catch(
          () => undefined,
        );
      }
    } finally {
      this.signingOut = false;
      this.forgetLocal();
    }
  }

  private refreshNow(notify: boolean): Promise<TokenSet> {
    this.refreshing ??= this.swap(notify).finally(() => (this.refreshing = undefined));
    return this.refreshing;
  }

  private async swap(notify: boolean): Promise<TokenSet> {
    const generation = this.generation;
    // No body: the cookie holds the token. The header lets the server read it; how the cookie is kept
    // was fixed at sign-in, whatever this says.
    const { data, error, response } = await this.underLock(() =>
      this.plain.POST('/api/v1/auth/refresh', { headers: { [TRANSPORT_HEADER]: 'cookie' } }),
    );
    // Signed out, or signed in again, while this was running: the answer is stale.
    if (this.generation !== generation) throw new ApiProblem(401, undefined);
    if (data) {
      this.adopt(data, this.current?.scope);
      return data;
    }
    const problem = new ApiProblem(response.status, error as ApiProblem['problem']);
    if (problem.status === 403 && problem.problem?.code === 'AUTH.COOKIE_REFUSED') throw new CookieRefused();
    const reason = endReasonFor(problem);
    // The server has already cleared the cookie. Forget the rest here.
    if (reason && this.current) this.end(reason, notify);
    throw problem;
  }

  private adopt(tokens: TokenSet, scope: CacheScope | undefined, keep: Keep | undefined = this.current?.keep): void {
    // The server leaves the refresh token out of the answer when it sets the cookie. One in the answer
    // means it didn't, and script would be holding it: refuse it and keep nothing.
    if (tokens.refresh_token !== undefined) {
      this.forgetLocal();
      throw new Error('The server sent the refresh token where this page can read it, so it was not used. The server may need updating.');
    }
    this.access = { token: tokens.access_token, expiresAt: this.now() + tokens.access_expires_in_secs * 1000 };
    // The server's answer beats this tab's own memory of what it asked for, or of an earlier answer.
    const shared =
      typeof tokens.shared_computer === 'boolean' ? tokens.shared_computer : keep ? keep === 'session-cookie' : this.current?.shared;
    this.current = { deviceId: tokens.device_id, ...(scope ? { scope } : {}), ...(keep ? { keep } : {}), ...(shared !== undefined ? { shared } : {}) };
    this.cancelTimer?.();
    const wait = Math.max(0, this.access.expiresAt - REFRESH_EARLY_MS - this.now());
    // A failure here is handled where it matters: the next call tries again, or ends the sign-in.
    this.cancelTimer = this.setTimer(() => void this.refresh().catch(() => undefined), wait);
    if (shared) this.options.onSharedComputer?.();
  }

  /** The sign-in is over for a reason other than signing out here: forget it, and say so once. */
  private end(reason: EndReason, notify: boolean): void {
    const scope = this.current?.scope;
    this.forgetLocal();
    // Signing out here already leads back to the form; it needs no second message.
    if (notify && !this.signingOut) this.options.onEnded?.(reason, scope);
  }

  private forgetLocal(): void {
    this.generation++;
    this.access = undefined;
    this.current = undefined;
    this.cancelTimer?.();
    this.cancelTimer = undefined;
  }

  /** Runs `task` holding the site-wide lock, so no two tabs ever send the same cookie. */
  private underLock<T>(task: () => Promise<T>): Promise<T> {
    const locks = this.options.locks;
    if (!locks) return task();
    return locks.request(REFRESH_LOCK, () => task()) as Promise<T>;
  }

  private async authFetch(input: RequestInfo | URL, init?: RequestInit): Promise<Response> {
    const request = new Request(input, init);
    if (!this.current) return this.fetchFn(request);
    if (this.access && this.now() >= this.access.expiresAt - REFRESH_EARLY_MS) {
      // Swap before sending. If the swap fails for a passing reason, send with the old token anyway: the
      // server decides, and a 401 below tries once more.
      await this.refresh().catch(() => undefined);
    }
    const generation = this.generation;
    const used = this.access?.token;
    const retry = request.clone();
    const response = await this.send(request, used);
    if (response.status !== 401 || !used) return response;
    const code = await codeOf(response);
    if (code === 'AUTH.TOKEN_REVOKED') {
      // Only if it's still the sign-in this call was made for.
      if (this.generation === generation && this.access?.token === used) this.end('revoked', true);
      return response;
    }
    // AUTH.TOKEN_INVALID for a token this tab was given: another tab of this site swapped the shared
    // cookie, and the server drops every older access token of the device at a swap. This tab swaps too,
    // and sends again (WEB-012 found it: the tab holding the event connection kept being refused).
    if (code !== 'AUTH.TOKEN_EXPIRED' && code !== 'AUTH.TOKEN_INVALID') return response;
    // Another call may have swapped it already while this one was out; then just use the new one.
    if (this.access?.token === used) {
      try {
        await this.refresh();
      } catch {
        return response;
      }
    }
    const fresh = this.access?.token;
    if (!fresh || fresh === used) return response;
    return this.send(retry, fresh);
  }

  private send(request: Request, token: string | undefined): Promise<Response> {
    if (token) request.headers.set('authorization', `Bearer ${token}`);
    return this.fetchFn(request);
  }
}
