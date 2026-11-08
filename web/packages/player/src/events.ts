// The event channel every adapter sends through. It enforces the rules that are easy to get wrong in each
// adapter, so they hold everywhere: no position faster than 4 Hz, `ended` once per load, no repeated state,
// and one listener's exception never stops the others.
import type { PlayerEvent, PlayerListener, PlayerState } from './adapter';

/** 4 Hz at most. */
export const MIN_POSITION_GAP_MS = 250;

export interface EventChannel {
  emit(event: PlayerEvent): void;
  /** Sends a position even inside the 4 Hz gap, as after a seek. */
  emitPositionNow(positionMs: number, durationMs: number | null): void;
  subscribe(listener: PlayerListener): () => void;
  /** Call at each load: `ended` may be sent once more. */
  reset(): void;
  readonly state: PlayerState;
}

export function createEventChannel(
  now: () => number = () => performance.now(),
  onListenerError: (error: unknown) => void = (error) => console.error(error),
): EventChannel {
  const listeners = new Set<PlayerListener>();
  let state: PlayerState = 'idle';
  let ended = false;
  let lastPositionAt = Number.NEGATIVE_INFINITY;

  const send = (event: PlayerEvent) => {
    for (const listener of [...listeners]) {
      try {
        listener(event);
      } catch (error) {
        onListenerError(error);
      }
    }
  };

  const emit = (event: PlayerEvent) => {
    switch (event.type) {
      case 'state':
        if (event.state === state) return;
        state = event.state;
        break;
      case 'ended':
        if (ended) return;
        ended = true;
        break;
      case 'position': {
        const at = now();
        if (at - lastPositionAt < MIN_POSITION_GAP_MS) return;
        lastPositionAt = at;
        break;
      }
      default:
        break;
    }
    send(event);
  };

  return {
    emit,
    emitPositionNow(positionMs, durationMs) {
      lastPositionAt = Number.NEGATIVE_INFINITY;
      emit({ type: 'position', positionMs, durationMs });
    },
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    reset() {
      ended = false;
      lastPositionAt = Number.NEGATIVE_INFINITY;
    },
    get state() {
      return state;
    },
  };
}
