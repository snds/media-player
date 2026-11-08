// Live progress for the admin view (SRV-292, CORE-060): the web player tells the server where it is in its
// playback session, with `PUT /api/v1/playback/sessions/{id}/progress`. The shared core does this for the
// native apps; its WebAssembly build has no threads to send from, so the browser sends its own, by the
// same rules (core/docs/sync-rules.md section 13, core/bindings/api/src/report.rs):
//
// - Only for a session the server started, and only while online. With no session id nothing is sent;
//   offline, a report is dropped, not queued.
// - A change of state (playing, paused, buffering) goes at once. A new position on its own goes at most
//   every REPORT_EVERY_MS, counted from the last report queued.
// - One request at a time. A report made while one is on its way waits, and a newer one replaces it: only
//   the latest is ever sent.
// - A failure waits FIRST_BACKOFF_MS before the next try, doubling to MAX_BACKOFF_MS; a success starts
//   again from nothing. A 404 means the session has ended or isn't this profile's: nothing more goes to it.
// - Leaving the player sends the last position once, as `paused` (the server has no stopped state; ending
//   the session is the app's DELETE). Hiding the page sends it with `keepalive`, so it outlives the page.
//
// This is only for the admin's live list. Nothing here touches watch history or resume points. Playback
// never waits on it: every failure is swallowed, and nothing about it shows on a screen.

/** A new position on its own is reported at most this often, as in the core. */
export const REPORT_EVERY_MS = 10_000;
/** The wait after the first failure in a row. Each failure after it doubles the wait. */
export const FIRST_BACKOFF_MS = 5_000;
/** The longest wait between tries. */
export const MAX_BACKOFF_MS = 300_000;
/** Each request gets this long before it counts as a failure, as the core's client does. */
export const REQUEST_LIMIT_MS = 5_000;

/** What the player is doing, as the server takes it. */
export type PlayState = 'playing' | 'paused' | 'buffering';

export interface Update {
  positionMs: number;
  state: PlayState;
}

/** How a request went: taken, `404` (gone), or anything else. */
export type Outcome = 'taken' | 'gone' | 'failed';

/** The wait after `failures` failures in a row. */
export function backoffMs(failures: number): number {
  const doublings = Math.min(Math.max(failures - 1, 0), 16);
  return Math.min(FIRST_BACKOFF_MS * 2 ** doublings, MAX_BACKOFF_MS);
}

/** The rules alone, with no network or timers, so they can be tested on their own. A port of the core's `Plan`. */
export class ProgressPlan {
  private last: { positionMs: number; state: PlayState; at: number } | undefined;
  /** The session answered 404: nothing more goes to it. */
  gone = false;
  /** The next request, if one is due. A newer report replaces it. */
  private pending: Update | undefined;
  inFlight = false;
  private failures = 0;
  /** No request before this time, after a failure. */
  private waitUntil = 0;
  /** Reports replaced before they were sent. */
  superseded = 0;

  /** Where the player is now. `last` is the end of the session, which always goes. */
  report(update: Update, now: number, last = false): void {
    if (this.gone) return;
    const q = this.last;
    const due =
      !q ||
      last ||
      q.state !== update.state ||
      // A clock that went back counts as time enough.
      (q.positionMs !== update.positionMs && (now < q.at || now - q.at >= REPORT_EVERY_MS));
    if (!due) return;
    this.last = { ...update, at: now };
    if (this.pending) this.superseded++;
    this.pending = { ...update };
  }

  /** What to do next: send this, wait this long, or nothing (idle, or one already on its way). */
  next(now: number): { send: Update } | { waitMs: number } | undefined {
    if (this.inFlight || !this.pending) return undefined;
    if (now < this.waitUntil) return { waitMs: this.waitUntil - now };
    this.inFlight = true;
    const send = this.pending;
    this.pending = undefined;
    return { send };
  }

  done(sent: Update, outcome: Outcome, now: number): void {
    this.inFlight = false;
    if (outcome === 'taken') {
      this.failures = 0;
      this.waitUntil = 0;
    } else if (outcome === 'gone') {
      this.failures = 0;
      this.waitUntil = 0;
      this.pending = undefined;
      this.gone = true;
    } else {
      this.failures++;
      this.waitUntil = now + backoffMs(this.failures);
      // Try again with the latest: this one, unless a newer one is waiting.
      this.pending ??= sent;
    }
  }

  /** Forget the wait after a failure: the page is going, so the last report gets its one try now. */
  skipWait(): void {
    this.waitUntil = 0;
  }

  /** The request on its way will never answer (it was abandoned): stop waiting for it. */
  abandon(): void {
    this.inFlight = false;
  }

  get idle(): boolean {
    return !this.inFlight && !this.pending;
  }
}

export interface ProgressOptions {
  /** The server playback session's id. Empty: nothing is ever sent. */
  sessionId: string | undefined;
  origin: string;
  /** Adds the sign-in and sends. The app passes its SessionKeeper's, which swaps the token when needed. */
  fetch: (input: string, init: RequestInit) => Promise<Response>;
  now: () => number;
  /** Runs `fn` after `ms`; returns a cancel. */
  setTimer: (fn: () => void, ms: number) => () => void;
  /** False when the browser knows it's offline. */
  online?: () => boolean;
}

/** Sends one session's reports, one request at a time. */
export class ProgressReporter {
  readonly plan = new ProgressPlan();
  private cancelWait: (() => void) | undefined;
  /** Moves on when a request is abandoned, so its late answer is ignored. */
  private generation = 0;
  private abortInFlight: (() => void) | undefined;
  private closed = false;
  private finishing: (() => void) | undefined;

  constructor(private readonly options: ProgressOptions) {}

  private get usable(): boolean {
    return !this.closed && !!this.options.sessionId && !this.plan.gone;
  }

  private online(): boolean {
    try {
      return this.options.online?.() ?? true;
    } catch {
      return true;
    }
  }

  /**
   * The player changed state, or moved. A change of state goes at once; a position at most every 10 s.
   * `last` (the film ended) always goes.
   */
  report(state: PlayState, positionMs: number, last = false): void {
    if (!this.usable || this.finishing || !this.online()) return;
    this.plan.report({ state, positionMs: clean(positionMs) }, this.options.now(), last);
    this.pump(false);
  }

  /**
   * Leaving the player: the last position once, as `paused`, after the one already on its way. It gets one
   * try now, whatever wait a failure left, since the session is about to end. Resolves when it has been
   * answered or given up; nothing is sent after it.
   */
  finish(positionMs: number): Promise<void> {
    if (!this.usable || !this.online()) {
      this.close();
      return Promise.resolve();
    }
    return new Promise((resolve) => {
      this.finishing = () => {
        this.close();
        resolve();
      };
      this.plan.report({ state: 'paused', positionMs: clean(positionMs) }, this.options.now(), true);
      this.plan.skipWait();
      this.cancelWait?.();
      this.cancelWait = undefined;
      this.pump(false);
      if (this.plan.idle) this.finishing?.();
    });
  }

  /**
   * The page is being hidden or unloaded: send the last position as `paused` now, with `keepalive` so the
   * browser delivers it after the page has gone. A request still on its way is abandoned first, so the
   * last word is this one. If the page comes back (the back-forward cache), reporting carries on.
   */
  pageHide(positionMs: number): void {
    if (!this.usable || !this.online()) return;
    if (this.plan.inFlight) {
      this.abortInFlight?.();
      this.generation++;
      this.plan.abandon();
    }
    this.plan.report({ state: 'paused', positionMs: clean(positionMs) }, this.options.now(), true);
    this.plan.skipWait();
    this.cancelWait?.();
    this.cancelWait = undefined;
    this.pump(true);
  }

  /** Stop: nothing more is sent, and any wait is cancelled. A request on its way is left to finish. */
  close(): void {
    this.closed = true;
    this.finishing = undefined;
    this.cancelWait?.();
    this.cancelWait = undefined;
  }

  private pump(keepalive: boolean): void {
    if (this.closed && !this.finishing) return;
    if (!this.options.sessionId) return;
    const step = this.plan.next(this.options.now());
    if (!step) return;
    if ('waitMs' in step) {
      // While finishing the wait was skipped, so this happens only while playing.
      this.cancelWait?.();
      this.cancelWait = this.options.setTimer(() => {
        this.cancelWait = undefined;
        this.pump(false);
      }, step.waitMs);
      return;
    }
    const generation = this.generation;
    // Once finishing, nothing new is reported, so the next request made is the last report.
    const final = !!this.finishing;
    void this.send(step.send, keepalive).then((outcome) => {
      if (generation !== this.generation) return;
      this.plan.done(step.send, outcome, this.options.now());
      if (this.finishing) {
        // The last report gets one try: answered, gone or failed, it's over.
        if (final || outcome === 'gone' || this.plan.idle) return this.finishing();
        // The one before it failed: the last report still goes now, not after a wait.
        this.plan.skipWait();
      }
      this.pump(false);
    });
  }

  private async send(update: Update, keepalive: boolean): Promise<Outcome> {
    const controller = typeof AbortController === 'function' ? new AbortController() : undefined;
    let cancelLimit: (() => void) | undefined;
    const abort = () => controller?.abort();
    // A keepalive request must be left to outlive the page, so it has no limit of its own.
    if (controller && !keepalive) {
      cancelLimit = this.options.setTimer(abort, REQUEST_LIMIT_MS);
      this.abortInFlight = abort;
    }
    try {
      const url = `${this.options.origin}/api/v1/playback/sessions/${encodeURIComponent(this.options.sessionId!)}/progress`;
      const response = await this.options.fetch(url, {
        method: 'PUT',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ position_ms: update.positionMs, state: update.state }),
        ...(keepalive ? { keepalive: true } : {}),
        ...(controller && !keepalive ? { signal: controller.signal } : {}),
      });
      if (response.ok) return 'taken';
      return response.status === 404 ? 'gone' : 'failed';
    } catch {
      return 'failed';
    } finally {
      cancelLimit?.();
      if (this.abortInFlight === abort) this.abortInFlight = undefined;
    }
  }
}

/** A whole, non-negative number of milliseconds, whatever the element said. */
function clean(positionMs: number): number {
  return Number.isFinite(positionMs) && positionMs > 0 ? Math.round(positionMs) : 0;
}

/** The parts of a video element the reports read. */
export type MediaLike = Pick<HTMLMediaElement, 'currentTime' | 'paused' | 'addEventListener' | 'removeEventListener'>;
/** Where `pagehide` is heard: the window. */
export type PageLike = Pick<Window, 'addEventListener' | 'removeEventListener'>;

/**
 * Hooks a reporter to a video element and the page. `playing` reports playing; `pause` paused; `waiting` and
 * `stalled` buffering; `timeupdate` and `seeked` a new position in the state already reported; `ended`
 * paused at the end, as the last word; `pagehide` the last word with keepalive. Before the first change
 * of state, positions say nothing. Returns a stop that removes every listener.
 */
export function watchPlayback(video: MediaLike, reporter: ProgressReporter, page: PageLike | undefined): () => void {
  let state: PlayState | undefined;
  const at = () => video.currentTime * 1000;
  const guard = (fn: () => void) => () => {
    // Never let a report disturb playback.
    try {
      fn();
    } catch {
      // Nothing to do: reports are best effort.
    }
  };
  let bufferingAt = 0;
  const to = (next: PlayState) =>
    guard(() => {
      if (next === 'buffering') bufferingAt = at();
      state = next;
      reporter.report(next, at());
    });
  const moved = guard(() => {
    // `stalled` can come while the picture carries on from what it has. Once it moves on its own again
    // with no `playing` event, it's playing.
    if (state === 'buffering' && !video.paused && at() > bufferingAt) state = 'playing';
    if (state) reporter.report(state, at());
  });
  const ended = guard(() => {
    state = 'paused';
    reporter.report('paused', at(), true);
  });
  const hide = guard(() => reporter.pageHide(at()));
  const listeners: [string, () => void][] = [
    ['playing', to('playing')],
    ['pause', to('paused')],
    ['waiting', to('buffering')],
    ['stalled', to('buffering')],
    ['timeupdate', moved],
    ['seeked', moved],
    ['ended', ended],
  ];
  for (const [name, fn] of listeners) video.addEventListener(name, fn);
  page?.addEventListener('pagehide', hide);
  return () => {
    for (const [name, fn] of listeners) video.removeEventListener(name, fn);
    page?.removeEventListener('pagehide', hide);
  };
}
