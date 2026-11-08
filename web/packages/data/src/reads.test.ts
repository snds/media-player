import { IDBFactory } from 'fake-indexeddb';
import { describe, expect, it } from 'vitest';
import { CachedReads, scopeKey, type CacheScope, type From } from './reads';
import { noCache, openCache } from './store';

const me: CacheScope = { serverId: 'srv_1', userId: 'usr_1', profileId: 'prf_1' };

function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function recorder<T>() {
  const shown: [T, From][] = [];
  return { shown, show: (value: T, from: From) => shown.push([value, from]) };
}

describe('scopeKey', () => {
  it('names server, account and profile, so none of them can be shared', () => {
    const keys = new Set([
      scopeKey(me),
      scopeKey({ ...me, serverId: 'srv_2' }),
      scopeKey({ ...me, userId: 'usr_2' }),
      scopeKey({ ...me, profileId: 'prf_2' }),
    ]);
    expect(keys.size).toBe(4);
  });

  it("can't be fooled by an ID containing a separator", () => {
    expect(scopeKey({ serverId: 'a|b', userId: 'c', profileId: 'd' })).not.toBe(scopeKey({ serverId: 'a', userId: 'b|c', profileId: 'd' }));
  });
});

describe('cache first, then the network', () => {
  it('shows the saved value before the network answers, then the fresh one, and saves it', async () => {
    const store = await openCache({ indexedDB: new IDBFactory() });
    const reads = new CachedReads(store, me);
    await store.put(reads.scope, 'libraries', ['old']);
    const network = deferred<string[]>();
    const r = recorder<string[]>();
    const done = reads.read('libraries', () => network.promise, r.show);
    await expect.poll(() => r.shown).toEqual([[['old'], 'cache']]);
    network.resolve(['new']);
    await expect(done).resolves.toEqual(['new']);
    expect(r.shown).toEqual([
      [['old'], 'cache'],
      [['new'], 'network'],
    ]);
    expect(await store.get(reads.scope, 'libraries')).toEqual(['new']);
    store.close();
  });

  it('with nothing saved, shows only the network answer', async () => {
    const store = await openCache({ indexedDB: new IDBFactory() });
    const r = recorder<string[]>();
    await new CachedReads(store, me).read('libraries', async () => ['new'], r.show);
    expect(r.shown).toEqual([[['new'], 'network']]);
    store.close();
  });

  it("doesn't show the saved value once the network has already answered", async () => {
    // A store whose read is slower than the network.
    const slow = deferred<void>();
    const store = { ...noCache, get: async () => (await slow.promise, ['old'] as never) };
    const r = recorder<string[]>();
    const done = new CachedReads(store, me).read('libraries', async () => ['new'], r.show);
    await Promise.resolve();
    slow.resolve();
    await done;
    expect(r.shown).toEqual([[['new'], 'network']]);
  });

  it('keeps the saved value on screen when the network fails, and passes the error on', async () => {
    const store = await openCache({ indexedDB: new IDBFactory() });
    const reads = new CachedReads(store, me);
    await store.put(reads.scope, 'libraries', ['old']);
    const r = recorder<string[]>();
    await expect(reads.read('libraries', () => Promise.reject(new Error('offline')), r.show)).rejects.toThrow('offline');
    expect(r.shown).toEqual([[['old'], 'cache']]);
    expect(await store.get(reads.scope, 'libraries')).toEqual(['old']);
    store.close();
  });

  it("never shows one profile another's saved answers", async () => {
    const store = await openCache({ indexedDB: new IDBFactory() });
    await new CachedReads(store, me).read('libraries', async () => ['mine'], () => {});
    const r = recorder<string[]>();
    const network = deferred<string[]>();
    const done = new CachedReads(store, { ...me, profileId: 'prf_child' }).read('libraries', () => network.promise, r.show);
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(r.shown).toEqual([]);
    network.resolve(['theirs']);
    await done;
    expect(r.shown).toEqual([[['theirs'], 'network']]);
    store.close();
  });

  it('works with no cache at all, straight from the network', async () => {
    const r = recorder<number>();
    await expect(new CachedReads(noCache, me).read('k', async () => 1, r.show)).resolves.toBe(1);
    expect(r.shown).toEqual([[1, 'network']]);
  });
});

describe('sign-out', () => {
  it("deletes this scope's answers and leaves other profiles'", async () => {
    const store = await openCache({ indexedDB: new IDBFactory() });
    const mine = new CachedReads(store, me);
    const theirs = new CachedReads(store, { ...me, profileId: 'prf_2' });
    await mine.read('libraries', async () => ['mine'], () => {});
    await theirs.read('libraries', async () => ['theirs'], () => {});
    await mine.forget();
    expect(await store.get(mine.scope, 'libraries')).toBeUndefined();
    expect(await store.get(theirs.scope, 'libraries')).toEqual(['theirs']);
    store.close();
  });

  it('a read still in flight at sign-out saves nothing and shows nothing', async () => {
    const store = await openCache({ indexedDB: new IDBFactory() });
    const reads = new CachedReads(store, me);
    const network = deferred<string[]>();
    const r = recorder<string[]>();
    const done = reads.read('libraries', () => network.promise, r.show);
    await reads.forget();
    network.resolve(['late']);
    await done;
    expect(r.shown).toEqual([]);
    expect(await store.get(reads.scope, 'libraries')).toBeUndefined();
    store.close();
  });
});
