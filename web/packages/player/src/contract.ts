// The PlayerAdapter contract suite (engineering/core/05 section 5). Every adapter runs it from its own test
// file with a harness that can play a short synthetic clip:
//
//   adapterContract('mse', async () => ({ adapter, source, durationMs, wait, now }));
//
// The fake adapter runs it on fake timers. A real engine runs it in a browser, waiting in real time.
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { MediaRef, PlayerAdapter, PlayerEvent } from './adapter';

export interface ContractHarness {
  adapter: PlayerAdapter;
  /** A clip the adapter can play, at least 6 seconds long. */
  source: MediaRef;
  durationMs: number;
  /** Lets this much playback time pass. */
  wait(ms: number): Promise<void>;
  /** The clock events are timed by. */
  now(): number;
  dispose?(): void | Promise<void>;
}

/** A real engine changes state on the element's own events, so checks after a call wait this long. */
const SETTLE_MS = 300;

/** The contract's rate limits, written out rather than read from events.ts, so changing one there fails. */
const MAX_HZ = 4;
const MIN_GAP_MS = 250;

interface Seen {
  at: number;
  event: PlayerEvent;
}

export function adapterContract(name: string, make: () => ContractHarness | Promise<ContractHarness>): void {
  describe(`PlayerAdapter contract: ${name}`, () => {
    let h: ContractHarness;
    let seen: Seen[];
    let unsubscribe: () => void;

    beforeEach(async () => {
      h = await make();
      seen = [];
      unsubscribe = h.adapter.subscribe((event) => seen.push({ at: h.now(), event }));
    });

    afterEach(async () => {
      unsubscribe();
      h.adapter.stop();
      await h.dispose?.();
    });

    const of = <T extends PlayerEvent['type']>(type: T, from = 0) =>
      seen.slice(from).filter((s) => s.event.type === type) as { at: number; event: Extract<PlayerEvent, { type: T }> }[];
    const states = () => of('state').map((s) => s.event.state);

    it('load goes loading, then ready, at the start position', async () => {
      await h.adapter.load(h.source, 2000);
      expect(states()).toEqual(['loading', 'ready']);
      const first = of('position')[0];
      expect(first, 'a position is sent once ready').toBeDefined();
      expect(Math.abs(first!.event.positionMs - 2000)).toBeLessThanOrEqual(1000);
    });

    it('sends position 1 to 4 times a second while playing, moving forward', async () => {
      await h.adapter.load(h.source, 0);
      await h.adapter.play();
      const from = seen.length;
      const start = h.now();
      await h.wait(3000);
      const positions = of('position', from);
      const seconds = (h.now() - start) / 1000;
      expect(positions.length).toBeGreaterThanOrEqual(Math.floor(seconds));
      expect(positions.length).toBeLessThanOrEqual(Math.ceil(seconds * MAX_HZ));
      for (let i = 1; i < positions.length; i++) {
        expect(positions[i]!.at - positions[i - 1]!.at).toBeGreaterThanOrEqual(MIN_GAP_MS);
        expect(positions[i]!.event.positionMs).toBeGreaterThan(positions[i - 1]!.event.positionMs);
      }
    });

    it('stops sending position when paused', async () => {
      await h.adapter.load(h.source, 0);
      await h.adapter.play();
      await h.wait(1000);
      h.adapter.pause();
      await h.wait(SETTLE_MS);
      expect(states().at(-1)).toBe('paused');
      const from = seen.length;
      await h.wait(1500);
      expect(of('position', from)).toEqual([]);
    });

    it('sends a position near the target straight after a seek', async () => {
      await h.adapter.load(h.source, 0);
      const from = seen.length;
      h.adapter.seek(4000);
      await h.wait(300);
      const after = of('position', from);
      expect(after.length).toBeGreaterThanOrEqual(1);
      expect(Math.abs(after[0]!.event.positionMs - 4000)).toBeLessThanOrEqual(1000);
    });

    it('sends ended exactly once, and once more after a new load', async () => {
      await h.adapter.load(h.source, Math.max(0, h.durationMs - 1500));
      await h.adapter.play();
      await h.wait(4000);
      expect(of('ended')).toHaveLength(1);
      expect(states().at(-1)).toBe('ended');
      await h.adapter.load(h.source, Math.max(0, h.durationMs - 1500));
      await h.adapter.play();
      await h.wait(4000);
      expect(of('ended')).toHaveLength(2);
    });

    it('goes idle on stop, sends nothing more, and takes a second stop', async () => {
      await h.adapter.load(h.source, 0);
      await h.adapter.play();
      await h.wait(600);
      h.adapter.stop();
      await h.wait(SETTLE_MS);
      expect(states().at(-1)).toBe('idle');
      const from = seen.length;
      await h.wait(1500);
      expect(seen.slice(from)).toEqual([]);
      expect(() => h.adapter.stop()).not.toThrow();
    });

    it('never sends the same state twice in a row', async () => {
      await h.adapter.load(h.source, 0);
      await h.adapter.play();
      await h.adapter.play();
      h.adapter.pause();
      h.adapter.pause();
      await h.wait(SETTLE_MS);
      const list = states();
      for (let i = 1; i < list.length; i++) expect(list[i]).not.toBe(list[i - 1]);
    });

    it('stops delivering to a listener that unsubscribed', async () => {
      const late: PlayerEvent[] = [];
      const off = h.adapter.subscribe((event) => late.push(event));
      off();
      await h.adapter.load(h.source, 0);
      expect(late).toEqual([]);
      expect(seen.length).toBeGreaterThan(0);
    });
  });
}
