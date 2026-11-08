import { describe, expect, it } from 'vitest';
import type { PlayerEvent } from './adapter';
import { createEventChannel, MIN_POSITION_GAP_MS } from './events';

function channel() {
  let clock = 0;
  const errors: unknown[] = [];
  const ch = createEventChannel(() => clock, (e) => errors.push(e));
  const seen: PlayerEvent[] = [];
  ch.subscribe((e) => seen.push(e));
  return { ch, seen, errors, advance: (ms: number) => (clock += ms) };
}

const position = (positionMs: number): PlayerEvent => ({ type: 'position', positionMs, durationMs: null });

describe('createEventChannel', () => {
  it('drops positions closer together than 4 Hz', () => {
    const { ch, seen, advance } = channel();
    ch.emit(position(0));
    advance(MIN_POSITION_GAP_MS - 1);
    ch.emit(position(100));
    advance(1);
    ch.emit(position(250));
    expect(seen).toEqual([position(0), position(250)]);
  });

  it('caps position at 4 Hz: 249 ms apart is dropped, 250 ms is sent', () => {
    // Written as numbers on purpose, so changing the constant in events.ts fails here.
    expect(MIN_POSITION_GAP_MS).toBe(250);
    const { ch, seen, advance } = channel();
    ch.emit(position(0));
    advance(249);
    ch.emit(position(1));
    advance(1);
    ch.emit(position(2));
    advance(250);
    ch.emit(position(3));
    expect(seen).toEqual([position(0), position(2), position(3)]);
  });

  it('lets a position through straight after a seek', () => {
    const { ch, seen, advance } = channel();
    ch.emit(position(0));
    advance(10);
    ch.emitPositionNow(5000, 8000);
    expect(seen).toEqual([position(0), { type: 'position', positionMs: 5000, durationMs: 8000 }]);
  });

  it('sends ended once until reset', () => {
    const { ch, seen } = channel();
    ch.emit({ type: 'ended' });
    ch.emit({ type: 'ended' });
    ch.reset();
    ch.emit({ type: 'ended' });
    expect(seen.filter((e) => e.type === 'ended')).toHaveLength(2);
  });

  it('drops a repeated state and keeps the current one', () => {
    const { ch, seen } = channel();
    ch.emit({ type: 'state', state: 'playing' });
    ch.emit({ type: 'state', state: 'playing' });
    ch.emit({ type: 'state', state: 'paused' });
    expect(seen).toEqual([
      { type: 'state', state: 'playing' },
      { type: 'state', state: 'paused' },
    ]);
    expect(ch.state).toBe('paused');
  });

  it('does not repeat idle at the start', () => {
    const { ch, seen } = channel();
    ch.emit({ type: 'state', state: 'idle' });
    expect(seen).toEqual([]);
  });

  it("keeps delivering when one listener throws, and reports the error", () => {
    const { ch, seen, errors } = channel();
    ch.subscribe(() => {
      throw new Error('bad listener');
    });
    const after: PlayerEvent[] = [];
    ch.subscribe((e) => after.push(e));
    ch.emit({ type: 'ended' });
    expect(seen).toHaveLength(1);
    expect(after).toHaveLength(1);
    expect(errors).toHaveLength(1);
  });

  it('passes other events through untouched', () => {
    const { ch, seen } = channel();
    const events: PlayerEvent[] = [
      { type: 'buffered', ranges: [[0, 1000]] },
      { type: 'tracks', tracks: [] },
      { type: 'error', error: { code: 'NETWORK.SEGMENT', message: 'x', fatal: false } },
    ];
    for (const e of events) ch.emit(e);
    expect(seen).toEqual(events);
  });
});
