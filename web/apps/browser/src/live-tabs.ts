// WEB-012: one event connection for all of this browser's tabs on one device. The server keeps one
// connection per device, and every tab of this site shares the device (one sign-in cookie), so a second
// tab opening its own would knock the first one's off. Instead the tabs elect a leader:
//
// - The leader is whichever tab holds a Web Lock named after the device. The others wait in the lock's
//   queue, so when the leader closes or signs out the next one takes over at once, with no timers.
// - The leader passes everything it hears to the other tabs on a BroadcastChannel, tagged with the
//   device, and a tab ignores messages for any other device (another profile, after a switch).
// - Without Web Locks, each tab leads alone. Without BroadcastChannel, only the leader hears events.
//
// Nothing here is stored: locks and broadcasts live only while the tabs are open.
import type { LiveEvent } from './live-events';
import type { LocksLike } from './session';

/** The Web Lock's name for one device's event connection. */
export const lockName = (deviceId: string) => `mp-events:${deviceId}`;
/** The BroadcastChannel the leader speaks on. */
export const BROADCAST_NAME = 'mp-events';

/**
 * What the leader tells the other tabs. `open` says the leader's connection opened or closed. A tab that
 * joins later hears no `open` until the next change, so any event also counts as the channel being open.
 */
export type LiveMessage = { kind: 'event'; event: LiveEvent } | { kind: 'signed-out' } | { kind: 'resync' } | { kind: 'open'; open: boolean };

/** The part of a BroadcastChannel this uses. */
export interface BroadcastLike {
  postMessage(message: unknown): void;
  onmessage: ((event: { data: unknown }) => void) | null;
  close(): void;
}

/** A leader's handle on its connection: it gets `say` to report through, and gives back how to stop. */
export type Lead = (say: (message: LiveMessage) => void, takingOver: boolean) => { stop(): void };

export interface LiveTabsOptions {
  deviceId: string;
  locks?: LocksLike | undefined;
  broadcast?: BroadcastLike | undefined;
  /** Starts this tab's connection when it becomes the leader. */
  lead: Lead;
  /** Every message, whether this tab heard it itself or from the leader. */
  onMessage(message: LiveMessage): void;
}

const isMessage = (v: unknown): v is { device: string; message: LiveMessage; fromTab?: true } =>
  typeof v === 'object' && v !== null && typeof (v as { device?: unknown }).device === 'string' && typeof (v as { message?: unknown }).message === 'object';

export class LiveTabs {
  readonly deviceId: string;
  private stopped = false;
  private leading: { stop(): void } | undefined;
  private release: (() => void) | undefined;
  private readonly abort = new AbortController();

  constructor(private readonly options: LiveTabsOptions) {
    this.deviceId = options.deviceId;
  }

  /** Whether this tab holds the connection now. */
  get isLeader(): boolean {
    return this.leading !== undefined;
  }

  start(): void {
    const { broadcast, locks } = this.options;
    if (broadcast) {
      broadcast.onmessage = (event) => {
        if (this.stopped || !isMessage(event.data) || event.data.device !== this.deviceId) return;
        // The leader hears the server itself, so of the broadcasts it takes only what another tab did.
        if (this.leading && !(event.data.fromTab === true && event.data.message.kind === 'event')) return;
        this.options.onMessage(event.data.message);
      };
    }
    if (!locks) {
      this.becomeLeader(false);
      return;
    }
    const name = lockName(this.deviceId);
    // First without waiting, to know whether this tab leads from the start or takes over later: a tab
    // that takes over has missed whatever happened between, so it fetches its screens again.
    void locks
      .request(name, { ifAvailable: true }, (lock) => (lock ? this.hold(false) : undefined))
      .then(() => {
        if (this.stopped || this.leading || this.release) return;
        return locks.request(name, { signal: this.abort.signal }, () => this.hold(true));
      })
      .catch(() => {
        // Aborted by stop(), or the lock manager went away: nothing more to do.
      });
  }

  /** Leaves: closes the connection if this tab holds it, which hands it to the next tab, or leaves the queue. */
  stop(): void {
    if (this.stopped) return;
    this.stopped = true;
    this.abort.abort();
    this.leading?.stop();
    this.leading = undefined;
    this.release?.();
    this.release = undefined;
    if (this.options.broadcast) {
      this.options.broadcast.onmessage = null;
      this.options.broadcast.close();
    }
  }

  /**
   * Tells this device's other tabs, leader or not, of something this tab did that the server won't tell
   * them: it doesn't send an event back to the device that caused it (a settings save, SRV-294), and every
   * tab here is that device.
   */
  tell(event: LiveEvent): void {
    if (this.stopped) return;
    try {
      this.options.broadcast?.postMessage({ device: this.deviceId, message: { kind: 'event', event }, fromTab: true });
    } catch {
      // A closed channel: the other tabs read it again when they next open it.
    }
  }

    /** Holds the lock, leading, until stop(). */
  private hold(takingOver: boolean): Promise<void> | undefined {
    if (this.stopped) return undefined;
    return new Promise<void>((resolve) => {
      this.release = resolve;
      this.becomeLeader(takingOver);
    });
  }

  private becomeLeader(takingOver: boolean): void {
    if (this.stopped) return;
    this.leading = this.options.lead((message) => {
      if (this.stopped) return;
      try {
        this.options.broadcast?.postMessage({ device: this.deviceId, message });
      } catch {
        // A closed channel: the other tabs fetch again when they next take over.
      }
      this.options.onMessage(message);
    }, takingOver);
  }
}
