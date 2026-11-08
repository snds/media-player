import { IDBFactory } from 'fake-indexeddb';
import { describe, expect, it } from 'vitest';
import { ENTRY_FORMAT, memoryCache, noCache, openCache, UPGRADES, type Upgrade } from './store';

const A = '["srv","usr","prf_a"]';
const B = '["srv","usr","prf_b"]';

function clock(start = 1_000_000) {
  let t = start;
  return { now: () => t, tick: (ms = 1) => (t += ms) };
}

/** Reads every raw entry, bypassing the store, to see what is really on disk. */
async function rawEntries(idb: IDBFactory, name = 'mp-cache'): Promise<{ scope: string; key: string; format: number }[]> {
  const db = await new Promise<IDBDatabase>((resolve, reject) => {
    const r = idb.open(name);
    r.onsuccess = () => resolve(r.result);
    r.onerror = () => reject(r.error);
  });
  const all = await new Promise<unknown[]>((resolve) => {
    const r = db.transaction('entries').objectStore('entries').getAll();
    r.onsuccess = () => resolve(r.result);
  });
  db.close();
  return all as { scope: string; key: string; format: number }[];
}

describe('the cache store', () => {
  it('gives back what was saved, per scope and key', async () => {
    const store = await openCache({ indexedDB: new IDBFactory() });
    expect(store.persistent).toBe(true);
    await store.put(A, 'libraries', [{ id: 'lib_1' }]);
    expect(await store.get(A, 'libraries')).toEqual([{ id: 'lib_1' }]);
    expect(await store.get(A, 'other')).toBeUndefined();
    store.close();
  });

  it("keeps profiles apart: one profile never reads another's answers", async () => {
    const store = await openCache({ indexedDB: new IDBFactory() });
    await store.put(A, 'libraries', ['a']);
    expect(await store.get(B, 'libraries')).toBeUndefined();
    await store.put(B, 'libraries', ['b']);
    expect(await store.get(A, 'libraries')).toEqual(['a']);
    expect(await store.get(B, 'libraries')).toEqual(['b']);
    store.close();
  });

  it('clears one scope and leaves the others', async () => {
    const idb = new IDBFactory();
    const store = await openCache({ indexedDB: idb });
    await store.put(A, 'libraries', ['a']);
    await store.put(A, 'files:lib_1', ['f']);
    await store.put(B, 'libraries', ['b']);
    await store.clearScope(A);
    expect(await store.get(A, 'libraries')).toBeUndefined();
    expect(await store.get(A, 'files:lib_1')).toBeUndefined();
    expect(await store.get(B, 'libraries')).toEqual(['b']);
    store.close();
    expect((await rawEntries(idb)).map((e) => e.scope)).toEqual([B]);
  });

  it('clears every scope at once, for a sign-in that ended with nobody known', async () => {
    const idb = new IDBFactory();
    const store = await openCache({ indexedDB: idb });
    await store.put(A, 'libraries', ['a']);
    await store.put(B, 'libraries', ['b']);
    await store.clearAll();
    store.close();
    expect(await rawEntries(idb)).toEqual([]);
    await expect(noCache.clearAll()).resolves.toBeUndefined();
  });

  it('the memory store for a shared computer keeps scopes apart, clears them, and says it keeps nothing on disk', async () => {
    const store = memoryCache();
    expect(store.persistent).toBe(false);
    await store.put(A, 'libraries', ['a']);
    await store.put(B, 'libraries', ['b']);
    expect(await store.get(A, 'libraries')).toEqual(['a']);
    expect(await store.get(B, 'other')).toBeUndefined();
    await store.clearScope(A);
    expect(await store.get(A, 'libraries')).toBeUndefined();
    expect(await store.get(B, 'libraries')).toEqual(['b']);
    await store.clearAll();
    expect(await store.get(B, 'libraries')).toBeUndefined();
    // A second one shares nothing with the first, as a reload shares nothing with the tab before it.
    await store.put(A, 'libraries', ['a']);
    expect(await memoryCache().get(A, 'libraries')).toBeUndefined();
  });

  it('survives closing and opening again, as across a reload', async () => {
    const idb = new IDBFactory();
    const first = await openCache({ indexedDB: idb });
    await first.put(A, 'libraries', ['a']);
    first.close();
    const second = await openCache({ indexedDB: idb });
    expect(await second.get(A, 'libraries')).toEqual(['a']);
    second.close();
  });

  describe('stays within its limits', () => {
    it('drops the least recently used entry past the entry limit', async () => {
      const c = clock();
      const store = await openCache({ indexedDB: new IDBFactory(), limits: { maxEntries: 2 }, now: c.now });
      await store.put(A, 'one', 1);
      c.tick();
      await store.put(A, 'two', 2);
      c.tick();
      // Reading "one" makes it the most recently used, so "two" goes when "three" arrives.
      expect(await store.get(A, 'one')).toBe(1);
      c.tick();
      await store.put(A, 'three', 3);
      expect(await store.get(A, 'two')).toBeUndefined();
      expect(await store.get(A, 'one')).toBe(1);
      expect(await store.get(A, 'three')).toBe(3);
      store.close();
    });

    it('drops old entries past the byte limit, across every scope', async () => {
      const c = clock();
      const big = 'x'.repeat(400);
      const store = await openCache({ indexedDB: new IDBFactory(), limits: { maxBytes: 1000 }, now: c.now });
      await store.put(A, 'one', big);
      c.tick();
      await store.put(B, 'two', big);
      c.tick();
      await store.put(A, 'three', big);
      expect(await store.get(A, 'one')).toBeUndefined();
      expect(await store.get(B, 'two')).toBe(big);
      expect(await store.get(A, 'three')).toBe(big);
      store.close();
    });

    it("doesn't keep a value bigger than the whole cache, and keeps what was there", async () => {
      const store = await openCache({ indexedDB: new IDBFactory(), limits: { maxBytes: 100 } });
      await store.put(A, 'small', 'ok');
      await store.put(A, 'huge', 'x'.repeat(200));
      expect(await store.get(A, 'huge')).toBeUndefined();
      expect(await store.get(A, 'small')).toBe('ok');
      store.close();
    });

    it('treats an entry past its age as missing, and deletes it', async () => {
      const c = clock();
      const idb = new IDBFactory();
      const store = await openCache({ indexedDB: idb, limits: { maxAgeMs: 1000 }, now: c.now });
      await store.put(A, 'libraries', ['a']);
      c.tick(1001);
      expect(await store.get(A, 'libraries')).toBeUndefined();
      store.close();
      expect(await rawEntries(idb)).toEqual([]);
    });
  });

  describe('versions', () => {
    it('is at the version its steps make, and builds the database from nothing', async () => {
      const idb = new IDBFactory();
      (await openCache({ indexedDB: idb })).close();
      const dbs = await idb.databases();
      expect(dbs).toEqual([{ name: 'mp-cache', version: UPGRADES.length }]);
    });

    it('runs only the steps a browser missed, and keeps its entries through them', async () => {
      const idb = new IDBFactory();
      const ran: number[] = [];
      const v1: Upgrade = (db, tx) => {
        ran.push(1);
        UPGRADES[0]!(db, tx);
      };
      const v2: Upgrade = (_db, tx) => {
        ran.push(2);
        tx.objectStore('entries').createIndex('saved', 'savedAt');
      };
      const old = await openCache({ indexedDB: idb, upgrades: [v1] });
      await old.put(A, 'libraries', ['a']);
      old.close();
      expect(ran).toEqual([1]);
      const newer = await openCache({ indexedDB: idb, upgrades: [v1, v2] });
      expect(ran).toEqual([1, 2]);
      expect(await newer.get(A, 'libraries')).toEqual(['a']);
      newer.close();
    });

    it('lets a newer build in another tab upgrade, and this tab goes on without a cache', async () => {
      const idb = new IDBFactory();
      const older = await openCache({ indexedDB: idb });
      await older.put(A, 'libraries', ['a']);
      const step: Upgrade = () => {};
      const newer = await openCache({ indexedDB: idb, upgrades: [...UPGRADES, step] });
      expect(newer.persistent).toBe(true);
      expect(await newer.get(A, 'libraries')).toEqual(['a']);
      // The older tab let go, so it reads and writes nothing, and doesn't throw.
      expect(await older.get(A, 'libraries')).toBeUndefined();
      await older.put(A, 'x', 1);
      await older.clearScope(A);
      newer.close();
    });

    it('goes without a cache when a newer build has already moved the database on', async () => {
      const idb = new IDBFactory();
      (await openCache({ indexedDB: idb, upgrades: [...UPGRADES, () => {}] })).close();
      const store = await openCache({ indexedDB: idb });
      expect(store).toBe(noCache);
    });

    it('skips and deletes an entry written in another shape', async () => {
      const idb = new IDBFactory();
      const store = await openCache({ indexedDB: idb });
      store.close();
      const db = await new Promise<IDBDatabase>((resolve) => {
        const r = idb.open('mp-cache');
        r.onsuccess = () => resolve(r.result);
      });
      await new Promise<void>((resolve) => {
        const tx = db.transaction('entries', 'readwrite');
        tx.objectStore('entries').put({ scope: A, key: 'libraries', value: ['old'], size: 7, savedAt: Date.now(), touchedAt: Date.now(), format: ENTRY_FORMAT + 1 });
        tx.oncomplete = () => resolve();
      });
      db.close();
      const again = await openCache({ indexedDB: idb });
      expect(await again.get(A, 'libraries')).toBeUndefined();
      again.close();
      expect(await rawEntries(idb)).toEqual([]);
    });
  });

  describe('never fails', () => {
    it('keeps nothing when there is no IndexedDB', async () => {
      const store = await openCache({ indexedDB: undefined });
      expect(store).toBe(noCache);
      await store.put(A, 'k', 1);
      expect(await store.get(A, 'k')).toBeUndefined();
    });

    it('keeps nothing when IndexedDB refuses to open, as in some private windows', async () => {
      const refusing = {
        open: () => {
          const request = {} as IDBOpenDBRequest & { error: DOMException };
          setTimeout(() => {
            Object.assign(request, { error: new DOMException('refused', 'InvalidStateError') });
            request.onerror?.(new Event('error'));
          });
          return request;
        },
      } as unknown as IDBFactory;
      expect(await openCache({ indexedDB: refusing })).toBe(noCache);
    });

    it("doesn't keep a value that can't be measured, and doesn't throw", async () => {
      const store = await openCache({ indexedDB: new IDBFactory() });
      const loop: Record<string, unknown> = {};
      loop['self'] = loop;
      await store.put(A, 'loop', loop);
      expect(await store.get(A, 'loop')).toBeUndefined();
      store.close();
    });
  });
});
