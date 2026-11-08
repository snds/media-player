// Stand-ins for the browser pieces a sign-in uses, for tests: sessionStorage (where the old stopgap kept a
// refresh token), the clock and timers, and Web Locks shared between "tabs".
import type { LocksLike, StorageLike } from './session';

/** sessionStorage as a Map, readable by the test. */
export function memoryStorage(): StorageLike & { map: Map<string, string> } {
  const map = new Map<string, string>();
  return {
    map,
    getItem: (k) => map.get(k) ?? null,
    setItem: (k, v) => void map.set(k, v),
    removeItem: (k) => void map.delete(k),
  };
}

/** A clock and timers the test moves by hand. */
export function manualTime() {
  let now = 1_000_000;
  let timers: { at: number; fn: () => void; live: boolean }[] = [];
  return {
    now: () => now,
    setTimer: (fn: () => void, ms: number) => {
      const t = { at: now + ms, fn, live: true };
      timers.push(t);
      return () => (t.live = false);
    },
    /** Moves the clock, firing every timer that comes due. */
    advance(ms: number) {
      now += ms;
      const due = timers.filter((t) => t.live && t.at <= now);
      timers = timers.filter((t) => !due.includes(t));
      for (const t of due) t.fn();
    },
    pending: () => timers.filter((t) => t.live).map((t) => t.at - now),
  };
}

/** Web Locks shared by every "tab" made with the same instance: exclusive, queued, abortable. */
export function fakeLocks(): LocksLike & { held: Set<string> } {
  const held = new Set<string>();
  const queues = new Map<string, (() => void)[]>();
  const request = ((name: string, second: LockOptions | LockGrantedCallback<unknown>, third?: LockGrantedCallback<unknown>) =>
    new Promise<unknown>((resolve, reject) => {
      // Like the real one: (name, callback) or (name, options, callback).
      const options: LockOptions = typeof second === 'function' ? {} : second;
      const callback = (typeof second === 'function' ? second : third)!;
      const grant = () => {
        held.add(name);
        Promise.resolve(callback({ name, mode: 'exclusive' } as Lock))
          .then(resolve, reject)
          .finally(() => {
            held.delete(name);
            queues.get(name)?.shift()?.();
          });
      };
      if (!held.has(name)) return grant();
      // Like the real one: with `ifAvailable`, a held lock calls back at once with null instead of waiting.
      if (options.ifAvailable) {
        Promise.resolve(callback(null)).then(resolve, reject);
        return;
      }
      const queue = queues.get(name) ?? [];
      queues.set(name, queue);
      queue.push(grant);
      options.signal?.addEventListener('abort', () => {
        const i = queue.indexOf(grant);
        if (i >= 0) queue.splice(i, 1);
        reject(new DOMException('aborted', 'AbortError'));
      });
    })) as LocksLike['request'];
  return { held, request };
}
