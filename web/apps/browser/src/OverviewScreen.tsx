// WEB-076: the admin overview (J12, plans/03 §5.3). Who is playing what on which device, how far in, and how
// the server sends it; the conversions running; how busy the machine is; and how full the segment space is.
// The server names everything in the session list itself (SRV-292, SRV-293), so nothing else is read.
//
// While the event channel (WEB-012) is open, the list is read when `playback.session_changed` says a session
// started or ended, a moment after the first such event so a burst costs one read; a position or a change
// of state is applied as it comes, with no read. Between events a playing session's position counts on by
// itself. Only while the channel is closed is the list read again every 2 seconds. Loaded only when an
// admin opens it.
//
// For an account that also manages the server, the server health card (SRV-048, HealthCard.tsx) comes first.
import { ApiProblem, type ApiClient } from '@web/api';
import { Button } from '@web/ui/button';
import { Meter, ProgressBar, Status } from '@web/ui/feedback';
import { createEffect, createSignal, For, on, onCleanup, onMount, Show, untrack, type JSX } from 'solid-js';
import {
  cacheUse,
  OVERVIEW_POLL_MS,
  POSITION_TICK_MS,
  readSessions,
  resourceLines,
  SESSION_EVENT_DELAY_MS,
  sessionRow,
  summaryLine,
  type Resources,
  type SegmentCache,
  type SessionSummary,
} from './admin';
import type { LiveEvent } from './live-events';
import { HealthCard, type HealthEvent } from './HealthCard';
import { NotAllowed } from './NotAllowed';

export type SessionEvent = Extract<LiveEvent, { type: 'playback.session_changed' }>;

export interface OverviewProps {
  client: ApiClient;
  setTimer: (fn: () => void, ms: number) => () => void;
  now: () => number;
  /** Changes when the event channel opens again after a gap, so the list is read at once. */
  resync: () => number;
  /** Whether the event channel is open now. While it isn't, the list is read every 2 seconds. */
  live: () => boolean;
  /** Calls `fn` with each `playback.session_changed` event. Returns a cancel. */
  onSessionEvent: (fn: (event: SessionEvent) => void) => () => void;
  /** Whether the server lets this sign-in read its health checks (`manage_server`): then the health card shows. */
  health?: boolean | undefined;
  /** Calls `fn` with each `server.health_changed` event. Returns a cancel. Needed with `health`. */
  onHealthEvent?: ((fn: (event: HealthEvent) => void) => () => void) | undefined;
  /** Puts text on the clipboard, for the health card's fix. The browser's own by default. */
  copy?: ((text: string) => Promise<void>) | undefined;
  onBack: () => void;
}

/** A session as last read or last told, and when: a playing one counts on from then. */
interface Entry {
  s: SessionSummary;
  since: number;
}

/** A clock time for "Updated at", in the reader's own format. */
const clock = (ms: number) => new Date(ms).toLocaleTimeString();

export function OverviewScreen(props: OverviewProps): JSX.Element {
  // Read once: the screen talks to one server, with one clock, for as long as it's open.
  const { client, now: clockNow, setTimer, live } = untrack(() => ({ client: props.client, now: props.now, setTimer: props.setTimer, live: props.live }));
  const [entries, setEntries] = createSignal<Entry[]>();
  const [cache, setCache] = createSignal<SegmentCache>();
  const [resources, setResources] = createSignal<Resources>();
  const [readAt, setReadAt] = createSignal<number>();
  // The clock the positions are counted against. Moves at each read, event and tick.
  const [nowMs, setNowMs] = createSignal(clockNow());
  const [trouble, setTrouble] = createSignal<string>();
  const [denied, setDenied] = createSignal(false);
  let stopped = false;
  let reading = false;
  let again = false;
  let cancelPoll: (() => void) | undefined;
  let cancelSoon: (() => void) | undefined;
  let cancelTick: (() => void) | undefined;

  /** Moves the positions on once a second, only while something is playing. */
  const scheduleTick = () => {
    cancelTick?.();
    cancelTick = undefined;
    if (stopped || !(untrack(entries) ?? []).some((e) => e.s.play_state === 'playing')) return;
    cancelTick = setTimer(() => {
      cancelTick = undefined;
      setNowMs(clockNow());
      scheduleTick();
    }, POSITION_TICK_MS);
  };

  /** The next read on the 2-second timer: while the channel is closed, or after a read failed. */
  const schedulePoll = () => {
    cancelPoll?.();
    cancelPoll = stopped ? undefined : setTimer(() => void read(), OVERVIEW_POLL_MS);
  };

  /** One read of the whole list. Asked again while one is under way, it reads once more after it. */
  const read = async () => {
    cancelPoll?.();
    cancelPoll = undefined;
    cancelSoon?.();
    cancelSoon = undefined;
    if (stopped) return;
    if (reading) {
      again = true;
      return;
    }
    reading = true;
    let failed = false;
    try {
      const fresh = await readSessions(client);
      if (stopped) return;
      const t = clockNow();
      setEntries(fresh.sessions.map((s) => ({ s, since: t })));
      setCache(fresh.cache);
      setResources(fresh.resources);
      setReadAt(t);
      setNowMs(t);
      setTrouble(undefined);
    } catch (error) {
      if (stopped) return;
      // The server took the right away (or never gave it): the normal not-allowed screen, and no more reads.
      if (error instanceof ApiProblem && error.status === 403) {
        setDenied(true);
        stopped = true;
        return;
      }
      failed = true;
      setTrouble("Couldn't read the sessions from the server. Trying again every 2 seconds.");
    } finally {
      reading = false;
    }
    if (again) {
      again = false;
      void read();
      return;
    }
    if (failed || !untrack(live)) schedulePoll();
    scheduleTick();
  };

  /** A read a moment from now, once for however many events ask for it. */
  const readSoon = () => {
    if (cancelSoon || stopped) return;
    cancelSoon = setTimer(() => {
      cancelSoon = undefined;
      void read();
    }, SESSION_EVENT_DELAY_MS);
  };

  /** A session event: a known session's position or state is applied as it is; anything else reads the list. */
  const heard = (event: SessionEvent) => {
    const list = untrack(entries) ?? [];
    const at = list.findIndex((e) => e.s.id === event.sessionId);
    if ((event.change === 'position' || event.change === 'state_changed') && at >= 0) {
      const t = clockNow();
      const next = [...list];
      next[at] = { s: { ...list[at]!.s, position_ms: event.positionMs, play_state: event.playState }, since: t };
      setEntries(next);
      setNowMs(t);
      scheduleTick();
      return;
    }
    readSoon();
  };

  onMount(() => void read());
  const stopListening = untrack(() => props.onSessionEvent(heard));
  createEffect(on(() => props.resync(), readSoon, { defer: true }));
  // The channel opened: no more reads on the timer, and one now for whatever happened while it was closed.
  // It closed: read on the timer until it's back.
  createEffect(
    on(
      () => props.live(),
      (open) => {
        if (open) {
          cancelPoll?.();
          cancelPoll = undefined;
          readSoon();
        } else if (!reading && !cancelPoll) {
          schedulePoll();
        }
      },
      { defer: true },
    ),
  );
  onCleanup(() => {
    stopped = true;
    stopListening();
    cancelPoll?.();
    cancelSoon?.();
    cancelTick?.();
  });

  const rows = () => (entries() ?? []).map((e) => sessionRow(e.s, e.since, nowMs()));
  const converting = () => rows().filter((r) => r.converting);
  const sessions = () => (entries() ?? []).map((e) => e.s);
  const load = () => resourceLines(resources());

  return (
    <Show when={!denied()} fallback={<NotAllowed onBack={props.onBack} />}>
      <section class="app__card" aria-labelledby="overview-heading">
        <Button onClick={() => props.onBack()}>Back to Home</Button>
        <h1 class="app__title" id="overview-heading">
          Server overview
        </h1>
        {/* Announced only when it changes, which is when someone starts or stops, not at every read. */}
        <Status>{entries() ? summaryLine(sessions()) : 'Reading the sessions…'}</Status>
        <Show when={trouble()}>
          <p class="app__error" role="alert">
            {trouble()}
          </p>
        </Show>

        {/* SRV-048: first, so a fix that's needed is seen; calm and short when nothing is. */}
        <Show when={props.health && props.onHealthEvent}>
          {(onHealthEvent) => <HealthCard client={client} onHealthEvent={onHealthEvent()} resync={props.resync} copy={props.copy} />}
        </Show>

        <section class="app__section" aria-labelledby="overview-playing">
          <h2 class="app__heading" id="overview-playing">
            Playing now
          </h2>
          <Show when={rows().length > 0} fallback={<p class="app__body">{entries() ? 'Nobody is playing anything.' : ''}</p>}>
            <div class="app__table-scroll">
              <table class="app__table">
                <caption class="app__visually-hidden">Playback sessions running now</caption>
                <thead>
                  <tr>
                    <th scope="col">Who</th>
                    <th scope="col">What</th>
                    <th scope="col">Device</th>
                    <th scope="col">How far</th>
                    <th scope="col">How</th>
                  </tr>
                </thead>
                <tbody>
                  <For each={rows()}>
                    {(row) => (
                      <tr>
                        <th scope="row">{row.who}</th>
                        <td>{row.what}</td>
                        <td>{row.device}</td>
                        <td>
                          <span class="app__progress-text">{row.progress.text}</span>
                          <Show when={row.progress.max !== undefined}>
                            <ProgressBar max={row.progress.max} value={row.progress.value} label={`How far into ${row.what}`} />
                          </Show>
                        </td>
                        <td>{row.how}</td>
                      </tr>
                    )}
                  </For>
                </tbody>
              </table>
            </div>
          </Show>
        </section>

        <section class="app__section" aria-labelledby="overview-converting">
          <h2 class="app__heading" id="overview-converting">
            Conversions
          </h2>
          <Show when={converting().length > 0} fallback={<p class="app__body">{entries() ? 'The server is converting nothing.' : ''}</p>}>
            <ul class="app__list" aria-labelledby="overview-converting">
              <For each={converting()}>
                {(row) => (
                  <li class="app__body">
                    {row.what} for {row.who} on {row.device}: {row.how}
                  </li>
                )}
              </For>
            </ul>
          </Show>
        </section>

        <section class="app__section" aria-labelledby="overview-load">
          <h2 class="app__heading" id="overview-load">
            Processor and graphics
          </h2>
          <Show
            when={load()}
            fallback={<p class="app__body">{entries() ? "The server couldn't read its processor or graphics use just now." : ''}</p>}
          >
            {(lines) => (
              <>
                <Show when={lines().cpuPercent !== undefined}>
                  <Meter value={lines().cpuPercent!} label="Processor use" />
                </Show>
                <p class="app__body">{lines().cpu}</p>
                <p class="app__body">{lines().programs}</p>
                <ul class="app__list" aria-label="Graphics">
                  <For each={lines().gpus}>{(line) => <li class="app__body">{line}</li>}</For>
                </ul>
              </>
            )}
          </Show>
        </section>

        <section class="app__section" aria-labelledby="overview-segments">
          <h2 class="app__heading" id="overview-segments">
            Segment space
          </h2>
          <Show when={cache()} fallback={<p class="app__body">{entries() ? "This server can't convert video, so it keeps no segments." : ''}</p>}>
            {(c) => (
              <>
                <Meter value={cacheUse(c()).percent} labelledBy="overview-segments" />
                <p class="app__body">{cacheUse(c()).line}</p>
              </>
            )}
          </Show>
        </section>

        <Show when={readAt()}>
          {(at) => (
            <p class="app__card-note">
              Updated at {clock(at())}.{' '}
              {props.live() ? 'Updates as sessions start, stop or move.' : 'Live updates are off, so it reads again every 2 seconds.'}
            </p>
          )}
        </Show>
      </section>
    </Show>
  );
}
