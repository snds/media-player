// WEB-011: cache first, then the network ("stale while revalidate"). A screen gets what was saved at once,
// then the server's answer when it comes, and the answer is saved for next time.
import type { CacheStore } from './store';

/** Who the cached answers belong to. Profiles never see each other's, nor do servers or accounts. */
export interface CacheScope {
  /** The server's stable ID, from `/.well-known/server`. */
  serverId: string;
  /** The account, from `/api/v1/auth/session`. */
  userId: string;
  /** The profile this device is bound to. */
  profileId: string;
}

/** One string per scope. JSON, so no ID can contain a separator that makes two scopes look alike. */
export function scopeKey(scope: CacheScope): string {
  return JSON.stringify([scope.serverId, scope.userId, scope.profileId]);
}

export type From = 'cache' | 'network';

/** The reads for one signed-in scope. Make a new one after each sign-in. */
export class CachedReads {
  readonly scope: string;
  private forgotten = false;

  constructor(
    private readonly store: CacheStore,
    scope: CacheScope,
  ) {
    this.scope = scopeKey(scope);
  }

  /**
   * Shows the saved value, if there is one and the network hasn't already answered with a value, then the
   * network's.
   * Resolves with the network's value once saved. Rejects with the network's error, after the saved
   * value (if any) has been shown, so the screen can keep it and say it couldn't refresh.
   */
  async read<T>(key: string, fetchFresh: () => Promise<T>, show: (value: T, from: From) => void): Promise<T> {
    // Set once the network has answered with a value. A failure doesn't count: then the saved value is
    // still the best there is.
    let answered = false;
    const fresh = fetchFresh().then((value) => {
      answered = true;
      return value;
    });
    // Handled below, after the cache is read; this stops it counting as unhandled in the meantime.
    fresh.catch(() => {});
    const cached = this.forgotten ? undefined : await this.store.get<T>(this.scope, key);
    if (cached !== undefined && !answered && !this.forgotten) show(cached, 'cache');
    const value = await fresh;
    if (this.forgotten) return value;
    show(value, 'network');
    await this.store.put(this.scope, key, value);
    return value;
  }

  /**
   * Sign-out: deletes this scope's saved answers. Reads still in flight finish, but save and show nothing,
   * so nothing of this account is left behind.
   */
  async forget(): Promise<void> {
    this.forgotten = true;
    await this.store.clearScope(this.scope);
  }
}
