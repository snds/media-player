// Stand-ins for the browser pieces live updates use (WEB-012), for tests: WebSockets the test speaks for
// the server on, and a BroadcastChannel shared between "tabs".
import type { SocketLike } from './live-channel';
import type { BroadcastLike } from './live-tabs';

/** One WebSocket. The test plays the server: `send` a message, `drop` or `closeWith` a code. */
export class FakeSocket implements SocketLike {
  onopen: SocketLike['onopen'] = null;
  onmessage: SocketLike['onmessage'] = null;
  onclose: SocketLike['onclose'] = null;
  onerror: SocketLike['onerror'] = null;
  /** The code the app closed it with, if it did. */
  closedByApp: number | undefined;
  constructor(readonly url: string) {}

  send(message: unknown): void {
    this.onmessage?.({ data: typeof message === 'string' ? message : JSON.stringify(message) });
  }

  closeWith(code: number): void {
    this.onclose?.({ code });
  }

  /** The network went: an error, then a close with no frame. */
  drop(): void {
    this.onerror?.({});
    this.onclose?.({ code: 1006 });
  }

  close(code?: number): void {
    this.closedByApp = code ?? 1005;
  }
}

/** Opens FakeSockets and keeps every one, in order. */
export function fakeSockets() {
  const opened: FakeSocket[] = [];
  return {
    opened,
    open: (url: string) => {
      const socket = new FakeSocket(url);
      opened.push(socket);
      return socket;
    },
    last: () => opened.at(-1)!,
  };
}

/** BroadcastChannels on one bus: a message reaches every other open one, a moment later, as in a browser. */
export function fakeBroadcastBus() {
  const open = new Set<BroadcastLike>();
  return {
    channel(): BroadcastLike {
      const channel: BroadcastLike = {
        onmessage: null,
        postMessage(message) {
          // Structured clone, like the real one: nothing shared by reference.
          const copy = JSON.parse(JSON.stringify(message)) as unknown;
          for (const other of open) if (other !== channel) queueMicrotask(() => other.onmessage?.({ data: copy }));
        },
        close() {
          open.delete(channel);
        },
      };
      open.add(channel);
      return channel;
    },
    get size() {
      return open.size;
    },
  };
}

// Messages as the server sends them (SRV-022).
const wrap = (type: string, data: Record<string, unknown>) => ({ type, version: 1, id: `evt_${type}`, occurred_at_ms: 1_800_000_000_000, data });
export const ready = (deviceId = 'dev_1') => wrap('connection.ready', { ready: { device_id: deviceId, heartbeat_secs: 30, idle_timeout_secs: 75 } });
export const closing = (reason: string) => wrap('connection.closing', { closing: { reason } });
export const watchChanged = (profileId = 'prf_1', byDeviceId = 'dev_2') => wrap('watch_state.changed', { watch_state: { profile_id: profileId, by_device_id: byDeviceId } });
export const itemsChanged = (libraryId: string, items: { id: string; kind?: string; parent_id?: string | null; change?: string }[]) =>
  wrap('library.items_changed', {
    items: { library_id: libraryId, items: items.map((i) => ({ kind: 'movie', parent_id: null, change: 'added', ...i })) },
  });
export const libraryChanged = (libraryId: string, change: string) => wrap('library.changed', { library: { library_id: libraryId, change } });
export const scanProgress = (libraryId: string, state: string, filesSeen: number, filesDone: number, filesExpected: number | null = null) =>
  wrap('library.scan_progressed', {
    scan: { library_id: libraryId, job_id: 'job_1', state, files_seen: filesSeen, files_done: filesDone, files_expected: filesExpected },
  });
export const healthChanged = (status: string, check = 'file_watching') => wrap('server.health_changed', { health: { check, status } });
export const sessionChanged = (sessionId: string, change: string, playState = 'playing', positionMs = 0) =>
  wrap('playback.session_changed', {
    playback_session: {
      session_id: sessionId,
      user_id: 'usr_1',
      profile_id: 'prf_1',
      device_id: 'dev_2',
      change,
      play_state: playState,
      position_ms: positionMs,
    },
  });
export const settingsChanged = (profileId = 'prf_1', byDeviceId = 'dev_2') =>
  wrap('profile.settings_changed', { profile_settings: { profile_id: profileId, by_device_id: byDeviceId } });
