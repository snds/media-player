// WEB-012: one connection to the server's event channel (SRV-022), kept open for as long as this tab
// leads (see live-tabs.ts).
//
// - A browser can't put a header on a WebSocket, so each connection starts with a one-time ticket from
//   `POST /api/v1/events/tickets` (30 seconds, one use, this device only). The access token never goes
//   into the URL; the ticket does, and is never logged.
// - A dropped connection is opened again after a wait that doubles from 1 second up to 30, with jitter,
//   so a restarted server isn't hit by every browser at the same moment. A connection that reached
//   `connection.ready` starts the count again.
// - 4001 (signed out): the device was signed out or its account disabled. Never opened again: the app
//   goes to the signed-out state.
// - 4002 (replaced): the same device opened another connection somewhere. Opening again at once would
//   knock that one off, and the two would take turns forever, so this waits a minute, then longer each
//   time it happens again.
// - After any reconnection the app fetches what it shows again (`onResync`): events sent while the
//   connection was down are lost, and the REST API is the truth.
import { decodeEvent, type CloseReason, type LiveEvent } from './live-events';

/** The close codes the server uses (CloseReasonView), and the one browsers report for a dropped connection. */
export const CLOSE_CODES = {
  signedOut: 4001,
  replaced: 4002,
  tooSlow: 4003,
  idle: 4004,
  serverStopping: 1001,
  /** No close frame at all: the network dropped, or the server went away. Browsers report 1006. */
  dropped: 1006,
} as const;

export const BACKOFF_BASE_MS = 1_000;
export const BACKOFF_CAP_MS = 30_000;
/** How long to wait after being replaced, the first time. Doubles each time after, up to REPLACED_CAP_MS. */
export const REPLACED_BASE_MS = 60_000;
export const REPLACED_CAP_MS = 10 * 60_000;
/** A connection open this long counts as settled: the next replacement waits only REPLACED_BASE_MS again. */
export const SETTLED_MS = 5 * 60_000;

/**
 * How long to wait before attempt `attempt` (0 for the first retry): half the doubled wait, plus up to
 * the other half at random, never more than `cap`. `random` gives a number in [0, 1).
 */
export function backoffDelay(attempt: number, random: () => number, base = BACKOFF_BASE_MS, cap = BACKOFF_CAP_MS): number {
  const full = Math.min(cap, base * 2 ** Math.max(0, Math.min(attempt, 30)));
  return Math.round(full / 2 + random() * (full / 2));
}

/** What to do after a connection closed, from its close code, or the reason `connection.closing` gave first. */
export function afterClose(code: number, said: CloseReason | undefined): 'signed-out' | 'replaced' | 'retry' {
  if (code === CLOSE_CODES.signedOut || said === 'signed_out') return 'signed-out';
  if (code === CLOSE_CODES.replaced || said === 'replaced') return 'replaced';
  return 'retry';
}

/** The part of a WebSocket this uses. */
export interface SocketLike {
  onopen: ((event: unknown) => void) | null;
  onmessage: ((event: { data: unknown }) => void) | null;
  onclose: ((event: { code: number }) => void) | null;
  onerror: ((event: unknown) => void) | null;
  close(code?: number, reason?: string): void;
}

/** The ticket answer said this device may not open the channel (403): trying again won't help. */
export class ChannelRefused extends Error {
  constructor() {
    super('This device may not open the event channel.');
    this.name = 'ChannelRefused';
  }
}

export type ChannelState = 'idle' | 'connecting' | 'open' | 'waiting' | 'stopped';

export interface ChannelOptions {
  /** A new ticket, as the full ws:// or wss:// URL to open. Throws ChannelRefused when retrying is pointless. */
  ticketUrl(): Promise<string>;
  /** Opens a WebSocket. */
  open(url: string): SocketLike;
  /** Each event other than the connection's own (ready and closing). */
  onEvent(event: LiveEvent): void;
  /** The server closed the channel because the device was signed out. Nothing is opened again. */
  onSignedOut(): void;
  /** Connected again after a gap: fetch what is on screen again. */
  onResync(): void;
  /** Also call onResync at the first `connection.ready`, for a tab taking over from another. */
  resyncFirst?: boolean;
  /**
   * The channel opened (`connection.ready`) or closed. A screen that would otherwise read again on a timer
   * (the admin overview) waits for events while it's open, and reads on its timer only while it's closed.
   */
  onOpenChange?: (open: boolean) => void;
  setTimer?: (fn: () => void, ms: number) => () => void;
  random?: () => number;
  now?: () => number;
}

export class EventChannel {
  private socket: SocketLike | undefined;
  private cancelWait: (() => void) | undefined;
  private attempt = 0;
  private replaced = 0;
  private readyOnce = false;
  private openedAt: number | undefined;
  private closing: CloseReason | undefined;
  private current: ChannelState = 'idle';
  private readonly setTimer: (fn: () => void, ms: number) => () => void;
  private readonly random: () => number;
  private readonly now: () => number;

  constructor(private readonly options: ChannelOptions) {
    this.setTimer =
      options.setTimer ??
      ((fn, ms) => {
        const id = setTimeout(fn, ms);
        return () => clearTimeout(id);
      });
    this.random = options.random ?? Math.random;
    this.now = options.now ?? Date.now;
  }

  get state(): ChannelState {
    return this.current;
  }

  /** Opens the channel, unless it's already open, opening, or stopped for good. */
  start(): void {
    if (this.current !== 'idle') return;
    void this.connect();
  }

  /** Closes the channel for good. Nothing is opened again, and nothing more is reported. */
  stop(): void {
    this.current = 'stopped';
    this.cancelWait?.();
    this.cancelWait = undefined;
    const socket = this.socket;
    this.socket = undefined;
    // Its handlers stay, but answer only while it is `this.socket`, so nothing more is reported.
    if (socket) {
      try {
        socket.close(1000, 'leaving');
      } catch {
        // Already closed.
      }
    }
  }

  /** The network is back, or the page is in view again: stop waiting and connect now. */
  wake(): void {
    if (this.current !== 'waiting') return;
    this.cancelWait?.();
    this.cancelWait = undefined;
    this.attempt = 0;
    this.replaced = 0;
    void this.connect();
  }

  private async connect(): Promise<void> {
    this.current = 'connecting';
    this.closing = undefined;
    let url: string;
    try {
      url = await this.options.ticketUrl();
    } catch (error) {
      if (this.stoppedMeanwhile()) return;
      if (error instanceof ChannelRefused) {
        this.stop();
        return;
      }
      this.retry(backoffDelay(this.attempt++, this.random));
      return;
    }
    if (this.stoppedMeanwhile()) return;
    let socket: SocketLike;
    try {
      socket = this.options.open(url);
    } catch {
      this.retry(backoffDelay(this.attempt++, this.random));
      return;
    }
    this.socket = socket;
    socket.onmessage = (message) => {
      if (this.socket !== socket) return;
      const event = decodeEvent(message.data);
      if (!event) return;
      if (event.type === 'connection.ready') {
        this.current = 'open';
        this.openedAt = this.now();
        this.attempt = 0;
        const again = this.readyOnce || this.options.resyncFirst === true;
        this.readyOnce = true;
        this.options.onOpenChange?.(true);
        if (again) this.options.onResync();
        return;
      }
      if (event.type === 'connection.closing') {
        this.closing = event.reason;
        return;
      }
      this.options.onEvent(event);
    };
    socket.onclose = (closed) => {
      if (this.socket !== socket) return;
      this.socket = undefined;
      this.closed(closed.code);
    };
    // A failure is always followed by a close, which decides what happens next.
    socket.onerror = () => {};
  }

  /** Whether stop() ran while this was waiting for something. */
  private stoppedMeanwhile(): boolean {
    return this.current === 'stopped';
  }

  private closed(code: number): void {
    const wasOpen = this.openedAt !== undefined;
    const settled = wasOpen && this.now() - this.openedAt! >= SETTLED_MS;
    this.openedAt = undefined;
    if (wasOpen) this.options.onOpenChange?.(false);
    switch (afterClose(code, this.closing)) {
      case 'signed-out':
        this.stop();
        this.options.onSignedOut();
        return;
      case 'replaced': {
        if (settled) this.replaced = 0;
        this.retry(backoffDelay(this.replaced++, this.random, REPLACED_BASE_MS * 2, REPLACED_CAP_MS));
        return;
      }
      default:
        this.retry(backoffDelay(this.attempt++, this.random));
    }
  }

  private retry(ms: number): void {
    if (this.current === 'stopped') return;
    this.current = 'waiting';
    this.cancelWait = this.setTimer(() => {
      this.cancelWait = undefined;
      if (this.current === 'waiting') void this.connect();
    }, ms);
  }
}
