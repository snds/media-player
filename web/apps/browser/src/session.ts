// Staying signed in: the browser's side of the server's access and refresh tokens (SRV-035).
//
// - The access token lives in memory only. It lasts 15 minutes; it is swapped before it runs out, and
//   again if the server still says AUTH.TOKEN_EXPIRED. Calls made while a swap is running wait for that
//   one swap, so there is never more than one at a time.
// - The refresh token lives in this tab's sessionStorage, so a reload keeps the sign-in, and closing the
//   tab ends it. The server can't set an HttpOnly cookie yet, which the threat model asks for (TOK-3,
//   WEB-105); until it can, this is the narrowest place script can keep it. See the PR and
//   docs/legal-check-list.md.
// - A refresh token works once (the server rotates it). A duplicated tab gets a copy of sessionStorage,
//   and two tabs swapping the same token would look like theft, which revokes the device. So a tab only
//   uses a saved sign-in once it holds that device's lock (Web Locks); a copy whose original tab is still
//   open is dropped, and that tab shows the sign-in form.
// - A token never goes into a URL, a log or IndexedDB.
import { ApiProblem, createApiClient, type ApiClient, type components } from '@web/api';
import type { CacheScope } from '@web/data';
import { signIn as signInWithPassword } from './server';

type TokenSet = components['schemas']['TokenSet'];

/** The sessionStorage key for this tab's saved sign-in. */
export const STORAGE_KEY = 'mp-session';
/** How long before the access token runs out it is swapped. */
export const REFRESH_EARLY_MS = 60_000;
/**
 * How long a reloading tab waits for the page it replaces to let go of the device lock. A duplicated tab
 * waits this long too, then gives up the copy.
 */
export const OWNER_WAIT_MS = 2_000;

/** What a tab keeps between reloads. Only the refresh token is secret. */
export interface SavedSession {
  v: 1;
  refreshToken: string;
  deviceId: string;
  /** Who the cache is for (WEB-011). Set after the first sign-in reads it, and kept across refreshes. */
  scope?: CacheScope;
}

/** Why a sign-in ended: signed out here, signed out from elsewhere, or the server no longer knows it. */
export type EndReason = 'signed-out' | 'revoked' | 'ended';

export type StorageLike = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;
export type LocksLike = Pick<LockManager, 'request'>;

export interface KeeperOptions {
  origin: string;
  fetch?: typeof globalThis.fetch | undefined;
  /** This tab's sessionStorage. Without one, a reload signs out, as before. */
  storage?: StorageLike | undefined;
  /** navigator.locks. Without it, the duplicated-tab check is skipped. */
  locks?: LocksLike | undefined;
  now?: (() => number) | undefined;
  /** Runs `fn` after `ms`; returns a cancel. Defaults to setTimeout. */
  setTimer?: ((fn: () => void, ms: number) => () => void) | undefined;
  ownerWaitMs?: number;
  /**
   * Called once when a sign-in ends by anything other than `signOut()`: the device was revoked, or the
   * refresh token stopped working. `scope` is whose cache to delete.
   */
  onEnded?: (reason: EndReason, scope: CacheScope | undefined) => void;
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

export class SessionKeeper {
  /** For routes that need a sign-in. Adds the bearer header, swaps the token when needed, retries once. */
  readonly client: ApiClient;
  /** For sign-in and refresh, which take no bearer header. */
  readonly plain: ApiClient;
  readonly origin: string;

  private access: { token: string; expiresAt: number } | undefined;
  private saved: SavedSession | undefined;
  private refreshing: Promise<void> | undefined;
  private cancelTimer: (() => void) | undefined;
  private releaseOwner: (() => void) | undefined;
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
  }

  /** The current access token, for hls.js's header. Read it at each request: it changes. */
  token(): string | undefined {
    return this.access?.token;
  }

  get signedIn(): boolean {
    return this.saved !== undefined;
  }

  get scope(): CacheScope | undefined {
    return this.saved?.scope;
  }

  /** Whether this tab has a saved sign-in to try, without touching the network. */
  hasSaved(): boolean {
    return this.read() !== undefined;
  }

  async signIn(username: string, password: string): Promise<TokenSet> {
    const data = await signInWithPassword(this.plain, username, password);
    this.forgetLocal();
    this.adopt(data, undefined);
    // A new device: no other tab can hold its lock, so this doesn't wait.
    await this.holdOwner(data.device_id);
    return data;
  }

  /**
   * Picks up this tab's saved sign-in after a reload. `none`: nothing usable is saved (or it's another open
   * tab's copy). `ended`: it was saved but the server refused it, and `scope` is whose cache to delete.
   * Network failures throw and keep the saved sign-in, for a retry.
   */
  async resume(): Promise<{ result: 'resumed'; tokens: TokenSet } | { result: 'none' } | { result: 'ended'; reason: EndReason; scope: CacheScope | undefined }> {
    const saved = this.read();
    if (!saved) return { result: 'none' };
    if (!(await this.holdOwner(saved.deviceId))) {
      // Another open tab is using this sign-in. Drop this tab's copy, which is all removeItem touches.
      this.options.storage?.removeItem(STORAGE_KEY);
      return { result: 'none' };
    }
    this.saved = saved;
    try {
      return { result: 'resumed', tokens: await this.swap(false) };
    } catch (error) {
      const reason = error instanceof ApiProblem ? endReasonFor(error) : undefined;
      if (!reason) {
        // Keep it for a retry, but let go of the lock so a retry can take it again.
        this.saved = undefined;
        this.dropOwner();
        throw error;
      }
      return { result: 'ended', reason, scope: saved.scope };
    }
  }

  /** Remembers whose cache this sign-in uses, so a reload and every refresh keep the same one. */
  setScope(scope: CacheScope): void {
    if (!this.saved) return;
    this.saved = { ...this.saved, scope };
    this.write();
  }

  /** Swaps the refresh token for a new pair. Calls made meanwhile share this one swap. */
  refresh(): Promise<void> {
    this.refreshing ??= this.swap(true)
      .then(() => undefined)
      .finally(() => (this.refreshing = undefined));
    return this.refreshing;
  }

  /** Signs this device out on the server, then forgets it here. Best effort on the server's side. */
  async signOut(): Promise<void> {
    this.signingOut = true;
    try {
      if (this.saved) await this.client.POST('/api/v1/auth/sign-out').catch(() => undefined);
    } finally {
      this.signingOut = false;
      this.forgetLocal();
    }
  }

  private async swap(notify: boolean): Promise<TokenSet> {
    const saved = this.saved;
    if (!saved) throw new ApiProblem(401, undefined);
    const { data, error, response } = await this.plain.POST('/api/v1/auth/refresh', { body: { refresh_token: saved.refreshToken } });
    // Signed out, or signed in as someone else, while this was running: the answer is stale.
    if (this.saved !== saved) throw new ApiProblem(401, undefined);
    if (data) {
      this.adopt(data, saved.scope);
      return data;
    }
    const problem = new ApiProblem(response.status, error as ApiProblem['problem']);
    const reason = endReasonFor(problem);
    if (reason) this.end(reason, notify);
    throw problem;
  }

  private adopt(tokens: TokenSet, scope: CacheScope | undefined): void {
    // The server leaves the refresh token out only when asked to set it as a cookie (`X-Token-Transport`),
    // which this app doesn't ask for yet. Without it there's nothing to keep, so refuse the answer.
    const refreshToken = tokens.refresh_token;
    if (!refreshToken) throw new Error('The server sent no refresh token.');
    this.access = { token: tokens.access_token, expiresAt: this.now() + tokens.access_expires_in_secs * 1000 };
    this.saved = { v: 1, refreshToken, deviceId: tokens.device_id, ...(scope ? { scope } : {}) };
    // Saved at once: the old refresh token is spent, so losing the new one would mean signing in again.
    this.write();
    this.cancelTimer?.();
    const wait = Math.max(0, this.access.expiresAt - REFRESH_EARLY_MS - this.now());
    // A failure here is handled where it matters: the next call tries again, or ends the sign-in.
    this.cancelTimer = this.setTimer(() => void this.refresh().catch(() => undefined), wait);
  }

  /** The sign-in is over for a reason other than signing out here: forget it, and say so once. */
  private end(reason: EndReason, notify: boolean): void {
    const scope = this.saved?.scope;
    this.forgetLocal();
    // Signing out here already leads back to the form; it needs no second message.
    if (notify && !this.signingOut) this.options.onEnded?.(reason, scope);
  }

  private forgetLocal(): void {
    this.access = undefined;
    this.saved = undefined;
    this.cancelTimer?.();
    this.cancelTimer = undefined;
    this.options.storage?.removeItem(STORAGE_KEY);
    this.dropOwner();
  }

  private async authFetch(input: RequestInfo | URL, init?: RequestInit): Promise<Response> {
    const request = new Request(input, init);
    if (!this.saved) return this.fetchFn(request);
    if (this.access && this.now() >= this.access.expiresAt - REFRESH_EARLY_MS) {
      // Swap before sending. If the swap fails for a passing reason, send with the old token anyway: the
      // server decides, and a 401 below tries once more.
      await this.refresh().catch(() => undefined);
    }
    const saved = this.saved;
    const used = this.access?.token;
    const retry = request.clone();
    const response = await this.send(request, used);
    if (response.status !== 401 || !used) return response;
    const code = await codeOf(response);
    if (code === 'AUTH.TOKEN_REVOKED') {
      // Only if it's still the sign-in this call was made for.
      if (this.saved === saved && this.access?.token === used) this.end('revoked', true);
      return response;
    }
    if (code !== 'AUTH.TOKEN_EXPIRED') return response;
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

  private read(): SavedSession | undefined {
    try {
      const text = this.options.storage?.getItem(STORAGE_KEY);
      if (!text) return undefined;
      const value = JSON.parse(text) as Partial<SavedSession>;
      if (value.v !== 1 || typeof value.refreshToken !== 'string' || typeof value.deviceId !== 'string') return undefined;
      return value as SavedSession;
    } catch {
      return undefined;
    }
  }

  private write(): void {
    if (!this.saved) return;
    try {
      this.options.storage?.setItem(STORAGE_KEY, JSON.stringify(this.saved));
    } catch {
      // Storage full or refused: this tab stays signed in until it reloads.
    }
  }

  /**
   * Takes this device's lock, waiting up to `ownerWaitMs` for a reloading page to let go of it. Resolves
   * false if another tab still holds it then.
   */
  private holdOwner(deviceId: string): Promise<boolean> {
    this.dropOwner();
    const locks = this.options.locks;
    if (!locks) return Promise.resolve(true);
    const controller = new AbortController();
    const cancel = this.setTimer(() => controller.abort(), this.options.ownerWaitMs ?? OWNER_WAIT_MS);
    return new Promise<boolean>((resolve) => {
      locks
        .request(`mp-session:${deviceId}`, { signal: controller.signal }, () => {
          cancel();
          resolve(true);
          return new Promise<void>((release) => (this.releaseOwner = release));
        })
        .catch(() => resolve(false));
    });
  }

  private dropOwner(): void {
    this.releaseOwner?.();
    this.releaseOwner = undefined;
  }
}
