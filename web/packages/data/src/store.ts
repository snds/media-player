// WEB-011: the cache on IndexedDB. It keeps the answers the app has already read, so a screen can show
// them at once and then catch up with the server. It is only ever a copy: anything in it can be thrown
// away, and every failure here means "not cached", never an error on screen.

/** The database's name in this origin. */
export const DB_NAME = 'mp-cache';
const STORE = 'entries';

/**
 * The steps that build the database, one per version: step `i` takes it from version `i` to `i + 1`, so
 * the version is always `UPGRADES.length`. A browser that last ran an older build runs only the steps it
 * missed. To change the layout, add a step, and never edit one that has shipped. Because this is a
 * cache, a step may simply delete the store and make it again.
 */
export type Upgrade = (db: IDBDatabase, tx: IDBTransaction) => void;
export const UPGRADES: readonly Upgrade[] = [
  (db) => {
    const store = db.createObjectStore(STORE, { keyPath: ['scope', 'key'] });
    store.createIndex('scope', 'scope');
    store.createIndex('touched', 'touchedAt');
  },
];

/**
 * The shape of one entry. Entries written in another shape are skipped and deleted, so a build can change
 * what it stores without a database version step.
 */
export const ENTRY_FORMAT = 1;

interface Entry {
  scope: string;
  key: string;
  value: unknown;
  /** Rough size: the length of the value as JSON. */
  size: number;
  savedAt: number;
  touchedAt: number;
  format: number;
}

export interface CacheLimits {
  /** Most entries kept across every scope. The least recently used go first. */
  maxEntries: number;
  /** Most bytes kept across every scope, measured roughly as JSON length. A bigger value isn't kept. */
  maxBytes: number;
  /** An entry older than this is treated as missing, and deleted. */
  maxAgeMs: number;
}

export const DEFAULT_LIMITS: CacheLimits = {
  maxEntries: 500,
  maxBytes: 8 * 1024 * 1024,
  maxAgeMs: 30 * 24 * 60 * 60 * 1000,
};

export interface CacheStore {
  /** The value saved under this scope and key, or undefined. Never throws. */
  get<T>(scope: string, key: string): Promise<T | undefined>;
  /** Saves a value, then trims the cache to its limits. Never throws. */
  put(scope: string, key: string, value: unknown): Promise<void>;
  /** Deletes every entry in a scope, as at sign-out. Never throws. */
  clearScope(scope: string): Promise<void>;
  /** Deletes every entry, for a sign-in that ended when nobody knows whose it was. Never throws. */
  clearAll(): Promise<void>;
  /** Whether this store really keeps anything. False when IndexedDB is missing or refused. */
  readonly persistent: boolean;
  close(): void;
}

/** A store that keeps nothing: the app then reads from the network every time, as it did before. */
export const noCache: CacheStore = {
  get: async () => undefined,
  put: async () => {},
  clearScope: async () => {},
  clearAll: async () => {},
  persistent: false,
  close: () => {},
};

/**
 * A store that keeps answers in this tab's memory only, and loses them at a reload or when the tab
 * closes. For a shared computer (WEB-105): screens still show what was read a moment ago, but nothing
 * reaches IndexedDB. No limits: it lives only as long as one sign-in in one tab.
 */
export function memoryCache(): CacheStore {
  const entries = new Map<string, Map<string, unknown>>();
  return {
    get: async <T>(scope: string, key: string) => entries.get(scope)?.get(key) as T | undefined,
    put: async (scope, key, value) => {
      const inScope = entries.get(scope) ?? new Map<string, unknown>();
      entries.set(scope, inScope);
      inScope.set(key, value);
    },
    clearScope: async (scope) => void entries.delete(scope),
    clearAll: async () => entries.clear(),
    persistent: false,
    close: () => entries.clear(),
  };
}

export interface OpenOptions {
  /** IndexedDB itself. Defaults to the global one. Tests pass a fake. */
  indexedDB?: IDBFactory | undefined;
  name?: string;
  limits?: Partial<CacheLimits>;
  /** For tests. Steps must only ever be appended. */
  upgrades?: readonly Upgrade[];
  now?: () => number;
}

const done = (tx: IDBTransaction) =>
  new Promise<void>((resolve, reject) => {
    tx.oncomplete = () => resolve();
    tx.onabort = tx.onerror = () => reject(tx.error ?? new Error('IndexedDB transaction failed.'));
  });

function sizeOf(value: unknown): number | undefined {
  try {
    return JSON.stringify(value)?.length ?? 0;
  } catch {
    return undefined;
  }
}

/**
 * Opens the cache. It never fails: with no IndexedDB, a refusal (some private windows), or a database a
 * newer build has already moved past, it gives `noCache`.
 */
export async function openCache(options: OpenOptions = {}): Promise<CacheStore> {
  const factory = 'indexedDB' in options ? options.indexedDB : (globalThis as { indexedDB?: IDBFactory }).indexedDB;
  if (!factory) return noCache;
  const upgrades = options.upgrades ?? UPGRADES;
  const limits = { ...DEFAULT_LIMITS, ...options.limits };
  const now = options.now ?? Date.now;

  let db: IDBDatabase;
  try {
    db = await new Promise<IDBDatabase>((resolve, reject) => {
      const request = factory.open(options.name ?? DB_NAME, upgrades.length);
      request.onupgradeneeded = (event) => {
        const tx = request.transaction!;
        for (let v = event.oldVersion; v < upgrades.length; v++) upgrades[v]!(request.result, tx);
      };
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(request.error);
      // Another tab holds an older version open and won't let go. Go without a cache rather than wait.
      request.onblocked = () => reject(new Error('The cache is held open by an older tab.'));
    });
  } catch {
    return noCache;
  }

  let open = true;
  // A newer build in another tab wants to upgrade. Let it: this tab carries on without a cache.
  db.onversionchange = () => {
    open = false;
    db.close();
  };
  db.onclose = () => {
    open = false;
  };

  const tx = (mode: IDBTransactionMode): IDBTransaction | undefined => {
    if (!open) return undefined;
    try {
      return db.transaction(STORE, mode);
    } catch {
      return undefined;
    }
  };

  const usable = (entry: Entry | undefined, at: number): entry is Entry =>
    !!entry && entry.format === ENTRY_FORMAT && at - entry.savedAt <= limits.maxAgeMs && entry.savedAt <= at;

  return {
    persistent: true,

    async get<T>(scope: string, key: string): Promise<T | undefined> {
      const t = tx('readwrite');
      if (!t) return undefined;
      const at = now();
      let found: T | undefined;
      try {
        const store = t.objectStore(STORE);
        const request = store.get([scope, key]);
        request.onsuccess = () => {
          const entry = request.result as Entry | undefined;
          if (!entry) return;
          if (!usable(entry, at)) {
            store.delete([scope, key]);
            return;
          }
          found = entry.value as T;
          store.put({ ...entry, touchedAt: at });
        };
        await done(t);
        return found;
      } catch {
        return undefined;
      }
    },

    async put(scope: string, key: string, value: unknown): Promise<void> {
      const size = sizeOf(value);
      if (size === undefined || size > limits.maxBytes) return;
      const t = tx('readwrite');
      if (!t) return;
      const at = now();
      try {
        const store = t.objectStore(STORE);
        const entry: Entry = { scope, key, value, size, savedAt: at, touchedAt: at, format: ENTRY_FORMAT };
        store.put(entry).onsuccess = () => {
          // Trim to the limits, least recently used first, in the same transaction.
          const all: { pk: IDBValidKey; size: number }[] = [];
          const cursor = store.index('touched').openCursor();
          cursor.onsuccess = () => {
            const c = cursor.result;
            if (c) {
              all.push({ pk: c.primaryKey, size: (c.value as Entry).size ?? 0 });
              c.continue();
              return;
            }
            let count = all.length;
            let bytes = all.reduce((sum, e) => sum + e.size, 0);
            for (const e of all) {
              if (count <= limits.maxEntries && bytes <= limits.maxBytes) break;
              const [s, k] = e.pk as [string, string];
              if (s === scope && k === key) continue;
              store.delete(e.pk);
              count--;
              bytes -= e.size;
            }
          };
        };
        await done(t);
      } catch {
        // Full disk, quota, or a value IndexedDB can't clone: then it just isn't cached.
      }
    },

    async clearScope(scope: string): Promise<void> {
      const t = tx('readwrite');
      if (!t) return;
      try {
        const cursor = t.objectStore(STORE).index('scope').openKeyCursor(scope);
        cursor.onsuccess = () => {
          const c = cursor.result;
          if (!c) return;
          t.objectStore(STORE).delete(c.primaryKey);
          c.continue();
        };
        await done(t);
      } catch {
        // Nothing more to do: a scope that can't be cleared also can't be read without signing in.
      }
    },

    async clearAll(): Promise<void> {
      const t = tx('readwrite');
      if (!t) return;
      try {
        t.objectStore(STORE).clear();
        await done(t);
      } catch {
        // As for clearScope.
      }
    },

    close() {
      open = false;
      db.close();
    },
  };
}
